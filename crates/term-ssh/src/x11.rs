//! X11 forwarding (`ssh -X`): windows of programs on the server appear on this computer.
//!
//! The server never learns the real key of the display. It is given a made-up one; each window
//! connection has to show it, and only then is it swapped for the real one and passed on.

use std::io;
use term_api::i18n::{tr, trf};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The only kind of display key handled.
pub(crate) const PROTOCOL: &str = "MIT-MAGIC-COOKIE-1";

/// Which display forwarded windows go to.
#[derive(Debug, Clone)]
pub enum X11 {
    /// The one of this program: `DISPLAY`, with its key from `xauth`.
    Local,
    /// A given display and key.
    At {
        /// As in `DISPLAY`.
        display: String,
        /// The display's key; empty for a display that has none.
        cookie: Vec<u8>,
    },
}

/// Where a display listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Address {
    Socket(String),
    Tcp(String, u16),
}

/// What a `DISPLAY` value names, and its screen number.
pub(crate) fn parse_display(display: &str) -> Option<(Address, u32)> {
    let (host, rest) = display.rsplit_once(':')?;
    let (number, screen) = match rest.split_once('.') {
        Some((n, s)) => (n, s.parse().ok()?),
        None => (rest, 0),
    };
    let number: u16 = number.parse().ok()?;
    let address = if host.starts_with('/') {
        // XQuartz: the socket's file name ends in the display number.
        Address::Socket(format!("{host}:{number}"))
    } else if host.is_empty() || host == "unix" {
        Address::Socket(format!("/tmp/.X11-unix/X{number}"))
    } else {
        Address::Tcp(host.to_string(), 6000u16.checked_add(number)?)
    };
    Some((address, screen))
}

/// The key in the output of `xauth list`.
pub(crate) fn parse_xauth(listing: &str) -> Option<Vec<u8>> {
    listing.lines().find_map(|line| {
        let mut words = line.split_whitespace().skip(1);
        (words.next()? == PROTOCOL)
            .then(|| unhex(words.next()?))
            .flatten()
    })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Forwarding that is set up for a connection.
pub(crate) struct Forwarding {
    pub address: Address,
    pub screen: u32,
    /// What the server is told.
    pub fake: [u8; 16],
    real: Vec<u8>,
}

impl X11 {
    /// Looks up the display and its key and makes up the key for the server.
    pub(crate) fn prepare(&self) -> Result<Forwarding, String> {
        let (display, real) = match self {
            X11::At { display, cookie } => (display.clone(), cookie.clone()),
            X11::Local => {
                let display = std::env::var("DISPLAY")
                    .ok()
                    .filter(|d| !d.is_empty())
                    .ok_or_else(|| {
                        tr("there is no DISPLAY (on macOS, install XQuartz and log in again)")
                    })?;
                // Some displays have no key (XWayland of several Wayland compositors): they let
                // the local user in by itself. The server still has to show the made-up one.
                let cookie = local_cookie(&display).unwrap_or_default();
                (display, cookie)
            }
        };
        let (address, screen) = parse_display(&display)
            .ok_or_else(|| trf("DISPLAY {} not understood", &[&format!("{display:?}")]))?;
        let mut fake = [0u8; 16];
        getrandom::fill(&mut fake).map_err(|e| e.to_string())?;
        Ok(Forwarding {
            address,
            screen,
            fake,
            real,
        })
    }
}

fn local_cookie(display: &str) -> Option<Vec<u8>> {
    // XQuartz's own `xauth` is not on the short PATH of an application.
    let program = ["/opt/X11/bin/xauth", "/usr/bin/xauth"]
        .into_iter()
        .find(|p| std::path::Path::new(p).is_file())
        .unwrap_or("xauth");
    let mut command = std::process::Command::new(program);
    // No console window of its own on Windows.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let out = command
        .args(["list", display])
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    parse_xauth(&String::from_utf8_lossy(&out.stdout))
}

fn refused(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, why)
}

/// Lengths in the setup are padded to four bytes.
fn padded(n: usize) -> usize {
    n.div_ceil(4) * 4
}

/// Reads the opening message of a window connection, checks that it shows `fake`, and writes it
/// to `display` with the real key in its place.
pub(crate) async fn open_setup(
    far: &mut (impl AsyncRead + Unpin),
    display: &mut (impl AsyncWrite + Unpin),
    forwarding: &Forwarding,
) -> io::Result<()> {
    let mut head = [0u8; 12];
    far.read_exact(&mut head).await?;
    let big = match head[0] {
        b'B' => true,
        b'l' => false,
        _ => return Err(refused("not an X11 connection")),
    };
    let get = |a: u8, b: u8| {
        usize::from(if big {
            u16::from_be_bytes([a, b])
        } else {
            u16::from_le_bytes([a, b])
        })
    };
    let (name_len, data_len) = (get(head[6], head[7]), get(head[8], head[9]));
    if name_len > 256 || data_len > 256 {
        return Err(refused("key too long"));
    }
    let mut body = vec![0u8; padded(name_len) + padded(data_len)];
    far.read_exact(&mut body).await?;
    let name = &body[..name_len];
    let data = &body[padded(name_len)..padded(name_len) + data_len];
    if name != PROTOCOL.as_bytes() || data != forwarding.fake {
        return Err(refused("wrong key"));
    }
    let real = &forwarding.real;
    let len = u16::try_from(real.len()).map_err(|_| refused("key too long"))?;
    let mut out = head.to_vec();
    if real.is_empty() {
        // No key: neither its name nor its data is sent.
        out[6..10].fill(0);
        return display.write_all(&out).await;
    }
    out[8..10].copy_from_slice(&if big {
        len.to_be_bytes()
    } else {
        len.to_le_bytes()
    });
    out.extend_from_slice(&body[..padded(name_len)]);
    out.extend_from_slice(real);
    out.resize(out.len() + padded(real.len()) - real.len(), 0);
    display.write_all(&out).await
}

/// Joins one window connection from the server to the display, until either side closes.
pub(crate) async fn pump(
    mut far: impl AsyncRead + AsyncWrite + Unpin,
    forwarding: std::sync::Arc<Forwarding>,
) {
    async fn join(
        far: &mut (impl AsyncRead + AsyncWrite + Unpin),
        mut display: impl AsyncRead + AsyncWrite + Unpin,
        forwarding: &Forwarding,
    ) {
        let open = open_setup(far, &mut display, forwarding);
        if matches!(
            tokio::time::timeout(std::time::Duration::from_secs(10), open).await,
            Ok(Ok(()))
        ) {
            let _ = tokio::io::copy_bidirectional(far, &mut display).await;
        }
    }
    match &forwarding.address {
        Address::Tcp(host, port) => {
            if let Ok(display) = tokio::net::TcpStream::connect((host.as_str(), *port)).await {
                join(&mut far, display, &forwarding).await;
            }
        }
        #[cfg(unix)]
        Address::Socket(path) => {
            if let Ok(display) = tokio::net::UnixStream::connect(path).await {
                join(&mut far, display, &forwarding).await;
            }
        }
        #[cfg(not(unix))]
        Address::Socket(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_are_understood() {
        let socket = |p: &str| Address::Socket(p.to_string());
        assert_eq!(parse_display(":0"), Some((socket("/tmp/.X11-unix/X0"), 0)));
        assert_eq!(
            parse_display("unix:2.1"),
            Some((socket("/tmp/.X11-unix/X2"), 1))
        );
        assert_eq!(
            parse_display("/private/tmp/x/org.xquartz:0"),
            Some((socket("/private/tmp/x/org.xquartz:0"), 0))
        );
        assert_eq!(
            parse_display("localhost:10.0"),
            Some((Address::Tcp("localhost".into(), 6010), 0))
        );
        assert_eq!(parse_display("nonsense"), None);
    }

    #[test]
    fn the_key_is_read_from_xauth() {
        let listing = "box/unix:0  MIT-MAGIC-COOKIE-1  00ff10\n";
        assert_eq!(parse_xauth(listing), Some(vec![0, 255, 16]));
        assert_eq!(parse_xauth("box/unix:0  XDM-AUTHORIZATION-1  00\n"), None);
        assert_eq!(parse_xauth(""), None);
    }

    fn setup(cookie: &[u8]) -> Vec<u8> {
        let mut m = vec![b'l', 0, 11, 0, 0, 0, 18, 0, cookie.len() as u8, 0, 0, 0];
        m.extend_from_slice(PROTOCOL.as_bytes());
        m.extend_from_slice(&[0, 0]);
        m.extend_from_slice(cookie);
        m.resize(12 + 20 + padded(cookie.len()), 0);
        m
    }

    #[tokio::test]
    async fn only_the_made_up_key_is_swapped_for_the_real_one() {
        let forwarding = X11::At {
            display: ":0".into(),
            cookie: vec![7; 16],
        }
        .prepare()
        .expect("prepare");
        let sent = setup(&forwarding.fake);
        let mut out = Vec::new();
        open_setup(&mut sent.as_slice(), &mut out, &forwarding)
            .await
            .expect("setup");
        assert_eq!(out, setup(&[7; 16]));

        let mut out = Vec::new();
        let wrong = setup(&[1; 16]);
        assert!(
            open_setup(&mut wrong.as_slice(), &mut out, &forwarding)
                .await
                .is_err()
        );
        assert!(out.is_empty(), "nothing reaches the display");
    }

    #[tokio::test]
    async fn a_display_without_a_key_gets_none() {
        let forwarding = X11::At {
            display: ":0".into(),
            cookie: Vec::new(),
        }
        .prepare()
        .expect("prepare");
        let sent = setup(&forwarding.fake);
        let mut out = Vec::new();
        open_setup(&mut sent.as_slice(), &mut out, &forwarding)
            .await
            .expect("setup");
        assert_eq!(out, [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
}
