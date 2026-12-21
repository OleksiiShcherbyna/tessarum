//! A gate between an agent on another machine and an AI provider.
//!
//! The agent on a remote host is given a throw-away token instead of your API key, and an address
//! that leads back through the SSH connection to this program. For every request the gate checks
//! the token, swaps it for the real key, and passes the request to the provider over TLS. The
//! answer is streamed back untouched. The real key is never sent to the remote host.
//!
//! The gate speaks just enough HTTP/1.1 to do that: it reads the request head, rewrites a few
//! headers, forces one request per connection (`Connection: close`) and then copies bytes in both
//! directions, so streaming answers and any body framing pass through unchanged.
#![cfg_attr(test, allow(clippy::expect_used))]

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use zeroize::Zeroizing;

/// The longest request head accepted.
const MAX_HEAD: usize = 64 * 1024;
/// How long the agent has to send a complete request head.
const HEAD_TIMEOUT: Duration = Duration::from_secs(30);

/// How the provider wants the key presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyHeader {
    /// `x-api-key: <key>`.
    XApiKey,
    /// `authorization: Bearer <key>`.
    Bearer,
    /// `x-goog-api-key: <key>`.
    XGoogApiKey,
}

impl KeyHeader {
    fn name(self) -> &'static str {
        match self {
            KeyHeader::XApiKey => "x-api-key",
            KeyHeader::Bearer => "authorization",
            KeyHeader::XGoogApiKey => "x-goog-api-key",
        }
    }

    fn value(self, secret: &str) -> String {
        match self {
            KeyHeader::Bearer => format!("Bearer {secret}"),
            _ => secret.to_string(),
        }
    }
}

/// Where requests go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Upstream {
    /// A provider over TLS.
    Tls {
        /// Host name, also used for certificate checks and the `Host` header.
        host: String,
        /// Port, normally 443.
        port: u16,
    },
    /// Plain TCP. For tests only; never built from settings.
    Plain {
        /// `host:port` to connect to.
        addr: String,
    },
}

/// Why a request was not passed on.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The agent sent something that is not a usable HTTP request.
    #[error("bad request: {0}")]
    BadRequest(&'static str),
    /// The token was missing or wrong.
    #[error("wrong token")]
    Unauthorized,
    /// The provider could not be reached.
    #[error("cannot reach the provider: {0}")]
    Upstream(String),
    /// The connection broke.
    #[error("connection: {0}")]
    Io(#[from] std::io::Error),
}

/// A throw-away secret for one connection, shown to the remote agent in place of the real key.
pub fn new_token() -> Result<String, getrandom::Error> {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b)?;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("tsr-{hex}"))
}

/// The gate for one provider and one connection.
pub struct Gate {
    token: Zeroizing<String>,
    secret: Zeroizing<String>,
    header: KeyHeader,
    upstream: Upstream,
}

impl Gate {
    /// A gate that accepts requests carrying `token` and sends them on with `secret`.
    pub fn new(
        token: impl Into<String>,
        secret: impl Into<String>,
        header: KeyHeader,
        upstream: Upstream,
    ) -> Self {
        Self {
            token: Zeroizing::new(token.into()),
            secret: Zeroizing::new(secret.into()),
            header,
            upstream,
        }
    }

    /// Handles one connection from the agent until it is done. Errors are answered to the agent
    /// as an HTTP status where that is still possible, and logged without any secret.
    pub async fn serve<S>(&self, mut client: S)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send,
    {
        if let Err(e) = self.handle(&mut client).await {
            let (status, why) = match &e {
                Error::Unauthorized => ("401 Unauthorized", "wrong token"),
                Error::BadRequest(_) => ("400 Bad Request", "bad request"),
                Error::Upstream(_) => ("502 Bad Gateway", "cannot reach the provider"),
                Error::Io(_) => return,
            };
            let body = format!("tessarum gate: {why}\n");
            let reply = format!(
                "HTTP/1.1 {status}\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = client.write_all(reply.as_bytes()).await;
            let _ = client.shutdown().await;
            tracing::debug!(%e, "gate refused a request");
        }
    }

    async fn handle<S>(&self, client: &mut S) -> Result<(), Error>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send,
    {
        let (head, rest) = tokio::time::timeout(HEAD_TIMEOUT, read_head(client))
            .await
            .map_err(|_| Error::BadRequest("no request head in time"))??;
        let rewritten = self.rewrite(&head)?;
        match &self.upstream {
            Upstream::Plain { addr } => {
                let mut up = TcpStream::connect(addr)
                    .await
                    .map_err(|e| Error::Upstream(e.to_string()))?;
                pass(client, &mut up, &rewritten, &rest).await
            }
            Upstream::Tls { host, port } => {
                let tcp = TcpStream::connect((host.as_str(), *port))
                    .await
                    .map_err(|e| Error::Upstream(e.to_string()))?;
                let name = tokio_rustls::rustls::pki_types::ServerName::try_from(host.clone())
                    .map_err(|e| Error::Upstream(e.to_string()))?;
                let mut up = tls_connector()?
                    .connect(name, tcp)
                    .await
                    .map_err(|e| Error::Upstream(e.to_string()))?;
                pass(client, &mut up, &rewritten, &rest).await
            }
        }
    }

    /// Checks the token and builds the head to send to the provider.
    fn rewrite(&self, head: &str) -> Result<Vec<u8>, Error> {
        let mut lines = head.split("\r\n");
        let request_line = lines.next().ok_or(Error::BadRequest("empty request"))?;
        let mut parts = request_line.split(' ');
        let (Some(method), Some(target), Some(version), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(Error::BadRequest("bad request line"));
        };
        if method.eq_ignore_ascii_case("CONNECT") || !target.starts_with('/') {
            return Err(Error::BadRequest("only plain requests are served"));
        }
        if !version.starts_with("HTTP/1.") {
            return Err(Error::BadRequest("only HTTP/1.x is served"));
        }
        let mut out = format!("{method} {target} {version}\r\n");
        let mut authorized = false;
        for line in lines.filter(|l| !l.is_empty()) {
            let (name, value) = line
                .split_once(':')
                .ok_or(Error::BadRequest("bad header"))?;
            let lower = name.trim().to_ascii_lowercase();
            let value = value.trim();
            match lower.as_str() {
                "x-api-key" | "authorization" | "x-goog-api-key" => {
                    let given = value.strip_prefix("Bearer ").unwrap_or(value);
                    if same(given, &self.token) {
                        authorized = true;
                    }
                }
                "host" => {}
                // One request per connection; the framing headers are copied as they are.
                "connection" | "keep-alive" | "proxy-connection" | "upgrade" => {}
                _ => {
                    out.push_str(name.trim());
                    out.push_str(": ");
                    out.push_str(value);
                    out.push_str("\r\n");
                }
            }
        }
        if !authorized {
            return Err(Error::Unauthorized);
        }
        let host = match &self.upstream {
            Upstream::Tls { host, .. } => host.clone(),
            Upstream::Plain { addr } => addr.clone(),
        };
        out.push_str(&format!("host: {host}\r\n"));
        out.push_str(&format!(
            "{}: {}\r\n",
            self.header.name(),
            self.header.value(&self.secret)
        ));
        out.push_str("connection: close\r\n\r\n");
        Ok(out.into_bytes())
    }
}

/// Compares without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

// `default_provider` is deprecated only for lacking post-quantum key exchange; the providers' API
// servers are reached with the classical groups it has.
#[allow(deprecated)]
fn tls_connector() -> Result<tokio_rustls::TlsConnector, Error> {
    let mut roots = tokio_rustls::rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = tokio_rustls::rustls::ClientConfig::builder_with_provider(Arc::new(
        tokio_rustls::rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| Error::Upstream(e.to_string()))?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(tokio_rustls::TlsConnector::from(Arc::new(config)))
}

/// Reads up to the blank line that ends the head. Returns the head and any body bytes that came
/// with it.
async fn read_head<S: AsyncRead + Unpin>(client: &mut S) -> Result<(String, Vec<u8>), Error> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    loop {
        let n = client.read(&mut chunk).await?;
        if n == 0 {
            return Err(Error::BadRequest("closed before a request"));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(at + 4);
            buf.truncate(at);
            let head = String::from_utf8(buf).map_err(|_| Error::BadRequest("not text"))?;
            return Ok((head, rest));
        }
        if buf.len() > MAX_HEAD {
            return Err(Error::BadRequest("head too long"));
        }
    }
}

async fn pass<C, U>(client: &mut C, up: &mut U, head: &[u8], rest: &[u8]) -> Result<(), Error>
where
    C: AsyncRead + AsyncWrite + Unpin,
    U: AsyncRead + AsyncWrite + Unpin,
{
    up.write_all(head).await?;
    up.write_all(rest).await?;
    up.flush().await?;
    let (mut from_client, mut to_client) = tokio::io::split(client);
    let (mut from_up, mut to_up) = tokio::io::split(up);
    // The request body flows up while the answer flows down. The exchange is over when the
    // provider has finished its answer (it closes, because of `Connection: close`); the agent
    // is not waited for, since it may keep its end open.
    {
        let upward = tokio::io::copy(&mut from_client, &mut to_up);
        let downward = tokio::io::copy(&mut from_up, &mut to_client);
        tokio::pin!(upward, downward);
        tokio::select! {
            done = &mut downward => { done?; }
            done = &mut upward => {
                // The agent finished sending; the answer is still coming.
                done?;
                downward.await?;
            }
        }
    }
    let _ = to_client.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests;
