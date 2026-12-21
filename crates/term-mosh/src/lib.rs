//! Mosh for Tessarum: a connection that survives a changing network, written from the protocol
//! up in pure Rust (no `mosh` program is needed on this side).
//!
//! How it starts: Tessarum signs in over SSH (with the keys, agent, password and host key checks
//! of an `ssh` profile) and runs `mosh-server` there, which prints a UDP port and a session key
//! and goes on running by itself. The SSH connection is then closed and the terminal talks to
//! the server over UDP, encrypted with that key (AES-128 OCB). The server must have `mosh-server`
//! installed.
//!
//! The settings of a `mosh` profile are those of an `ssh` profile, plus `server` (the program,
//! default `mosh-server`) and `locale` (default `en_US.UTF-8`, which must exist on the server).
#![cfg_attr(test, allow(clippy::expect_used))]

mod client;
mod link;
mod wire;

use std::io;
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use term_api::{Error, Module, OpenRequest, ProfileKind, Registry, Result, Transport};
use term_ssh::{HostStore, SshTransport};

pub use link::Link;
pub use wire::decode_key;

/// What `mosh-server` prints to say where it listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connect {
    /// UDP port.
    pub port: u16,
    /// Session key, 22 characters.
    pub key: String,
}

/// Cuts the `MOSH CONNECT <port> <key>` line out of the output of the SSH command and passes
/// the rest on, also when the line arrives in pieces.
#[derive(Debug, Default)]
pub struct Scanner {
    /// The start of a line that may still turn out to be the connect line.
    held: Vec<u8>,
    /// At the start of a line.
    fresh: bool,
}

const MARK: &[u8] = b"MOSH CONNECT ";

impl Scanner {
    /// A scanner at the start of the output.
    pub fn new() -> Self {
        Self {
            held: Vec::new(),
            fresh: true,
        }
    }

    /// Feeds output; returns what to show and the connection data once the line is complete.
    pub fn feed(&mut self, data: &[u8]) -> (Vec<u8>, Option<Connect>) {
        let mut show = Vec::new();
        let mut found = None;
        for &b in data {
            if !self.held.is_empty() {
                self.held.push(b);
                let h = &self.held;
                if b == b'\n' {
                    if let Some(c) = parse_connect(h) {
                        found = Some(c);
                    } else {
                        show.extend_from_slice(h);
                    }
                    self.held.clear();
                    self.fresh = true;
                } else if !(MARK.starts_with(h) || h.starts_with(MARK)) || h.len() > 80 {
                    // It is not that line after all.
                    show.append(&mut self.held);
                    self.fresh = false;
                }
                continue;
            }
            if self.fresh && b == MARK[0] {
                self.held.push(b);
                continue;
            }
            show.push(b);
            self.fresh = b == b'\n';
        }
        (show, found)
    }

    /// Anything still held back (the output ended in the middle of a possible line).
    pub fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }
}

fn parse_connect(line: &[u8]) -> Option<Connect> {
    let text = std::str::from_utf8(line).ok()?.trim();
    let mut words = text.strip_prefix("MOSH CONNECT ")?.split_whitespace();
    let port: u16 = words.next()?.parse().ok()?;
    let key = words.next()?.to_string();
    (words.next().is_none() && decode_key(&key).is_some()).then_some(Connect { port, key })
}

/// What the transport and its start-up thread share.
struct Inner {
    /// The SSH connection that starts the server; dropped once the UDP link is up.
    ssh: Mutex<Option<Arc<SshTransport>>>,
    link: Mutex<Option<Arc<Link>>>,
    closed: AtomicBool,
    size: Mutex<(u16, u16)>,
}

/// A Mosh connection as a terminal sees it.
pub struct MoshTransport {
    inner: Arc<Inner>,
    output: Mutex<Receiver<Vec<u8>>>,
    spare: Mutex<Vec<u8>>,
}

/// The command that starts the server on the other side. The values are checked by the caller.
fn server_command(program: &str, locale: &str) -> String {
    format!("{program} new -s -c 256 -l LANG={locale}")
}

/// A program path or locale name that is safe to put into a remote command line.
fn plain(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | '@'))
}

impl MoshTransport {
    fn start(
        mut target: term_ssh::Target,
        store: HostStore,
        program: &str,
        locale: &str,
        cols: u16,
        rows: u16,
    ) -> io::Result<Self> {
        target.command = Some(server_command(program, locale));
        let host = target.host.clone();
        let ssh = Arc::new(SshTransport::connect(target, store, cols, rows)?);
        let inner = Arc::new(Inner {
            ssh: Mutex::new(Some(Arc::clone(&ssh))),
            link: Mutex::new(None),
            closed: AtomicBool::new(false),
            size: Mutex::new((cols, rows)),
        });
        let (tx, rx) = channel();
        let worker = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("tessarum-mosh-start".into())
            .spawn(move || bootstrap(&worker, &ssh, &tx, &host))?;
        Ok(Self {
            inner,
            output: Mutex::new(rx),
            spare: Mutex::new(Vec::new()),
        })
    }
}

/// Reads the SSH output (prompts and all, so they can be answered) until the server says where
/// it listens, then moves over to UDP and carries its output on.
fn bootstrap(inner: &Inner, ssh: &SshTransport, tx: &Sender<Vec<u8>>, host: &str) {
    let note = |text: &str| {
        let _ = tx.send(format!("\r\n[Mosh: {text}]\r\n").into_bytes());
    };
    let mut scanner = Scanner::new();
    let mut buf = vec![0u8; 8192];
    let mut found = None;
    while found.is_none() {
        match ssh.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let (show, c) = scanner.feed(&buf[..n]);
                if !show.is_empty() && tx.send(show).is_err() {
                    return;
                }
                found = c;
            }
        }
    }
    let rest = scanner.finish();
    if !rest.is_empty() {
        let _ = tx.send(rest);
    }
    let Some(connect) = found else {
        note("the server did not start. Is mosh-server installed there?");
        return;
    };
    ssh.close();
    if let Ok(mut s) = inner.ssh.lock() {
        *s = None;
    }
    let (Some(key), Some(addr)) = (
        decode_key(&connect.key),
        (host, connect.port)
            .to_socket_addrs()
            .ok()
            .and_then(|mut a| a.next()),
    ) else {
        note("cannot find the server's address");
        return;
    };
    let (cols, rows) = inner.size.lock().map_or((80, 24), |s| *s);
    let link = match Link::connect(addr, &key, cols, rows) {
        Ok(l) => Arc::new(l),
        Err(e) => {
            note(&format!("cannot open the UDP link: {e}"));
            return;
        }
    };
    if let Ok(mut l) = inner.link.lock() {
        *l = Some(Arc::clone(&link));
    }
    note(&format!("connected over UDP port {}", connect.port));
    let mut buf = vec![0u8; 8192];
    while !inner.closed.load(Ordering::Relaxed) {
        match link.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        }
    }
}

impl Transport for MoshTransport {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut spare = self
            .spare
            .lock()
            .map_err(|_| io::Error::other("poisoned"))?;
        if spare.is_empty() {
            let rx = self
                .output
                .lock()
                .map_err(|_| io::Error::other("poisoned"))?;
            match rx.recv() {
                Ok(bytes) => *spare = bytes,
                Err(_) => return Ok(0),
            }
        }
        let n = spare.len().min(buf.len());
        buf[..n].copy_from_slice(&spare[..n]);
        spare.drain(..n);
        Ok(n)
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        // Typed text goes to the UDP link once there is one; before that it answers the
        // questions of the SSH sign-in (host key, password).
        let link = self.inner.link.lock().ok().and_then(|l| l.clone());
        if let Some(l) = link {
            return l.write(data);
        }
        let ssh = self.inner.ssh.lock().ok().and_then(|s| s.clone());
        match ssh {
            Some(s) => s.write_all(data),
            None => Ok(()),
        }
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        if let Ok(mut s) = self.inner.size.lock() {
            *s = (cols, rows);
        }
        let link = self.inner.link.lock().ok().and_then(|l| l.clone());
        if let Some(l) = link {
            return l.resize(cols, rows);
        }
        let ssh = self.inner.ssh.lock().ok().and_then(|s| s.clone());
        match ssh {
            Some(s) => s.resize(cols, rows),
            None => Ok(()),
        }
    }

    fn close(&self) {
        self.inner.closed.store(true, Ordering::Relaxed);
        if let Some(s) = self.inner.ssh.lock().ok().and_then(|s| s.clone()) {
            s.close();
        }
        if let Some(l) = self.inner.link.lock().ok().and_then(|l| l.clone()) {
            l.close();
        }
    }
}

impl Drop for MoshTransport {
    fn drop(&mut self) {
        self.close();
    }
}

/// Adds `kind = "mosh"` profiles.
pub struct MoshModule {
    store: HostStore,
}

impl MoshModule {
    /// `known_hosts` is where hosts the user accepted are remembered (the same file as SSH).
    pub fn new(known_hosts: PathBuf) -> Self {
        Self {
            store: HostStore::with_default_openssh(known_hosts),
        }
    }
}

fn setting(key: &str, reason: &str) -> Error {
    Error::Setting {
        key: key.into(),
        reason: reason.into(),
    }
}

impl Module for MoshModule {
    fn id(&self) -> &'static str {
        "mosh"
    }

    fn title(&self) -> &'static str {
        "Mosh"
    }

    fn register(&self, registry: &mut Registry) -> Result<()> {
        let store = self.store.clone();
        registry.add_kind(ProfileKind::new(
            "mosh",
            "Mosh connection",
            move |req: &OpenRequest| {
                let target = term_ssh::target_from(req)?;
                let program = req
                    .str("server")?
                    .unwrap_or("mosh-server")
                    .trim()
                    .to_string();
                let locale = req
                    .str("locale")?
                    .unwrap_or("en_US.UTF-8")
                    .trim()
                    .to_string();
                if !plain(&program) {
                    return Err(setting("server", "use a plain program name or path"));
                }
                if !plain(&locale) {
                    return Err(setting("locale", "use a locale name such as en_US.UTF-8"));
                }
                MoshTransport::start(target, store.clone(), &program, &locale, req.cols, req.rows)
                    .map(|t| Arc::new(t) as Arc<dyn Transport>)
                    .map_err(|e| Error::Open {
                        kind: "mosh".into(),
                        reason: e.to_string(),
                    })
            },
        ))?;
        registry.add_command("mosh.new", "New Mosh connection")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connect_line_is_cut_out_and_the_rest_passes() {
        let mut s = Scanner::new();
        let (show, c) = s.feed(b"Welcome\r\nMOSH CONNECT 60001 4h6QAIcE7cv1EQ0G49p1Ng\r\nbye\r\n");
        assert_eq!(show, b"Welcome\r\nbye\r\n");
        assert_eq!(
            c,
            Some(Connect {
                port: 60001,
                key: "4h6QAIcE7cv1EQ0G49p1Ng".into()
            })
        );
    }

    #[test]
    fn a_line_in_pieces_and_prompts_without_a_newline_work() {
        let mut s = Scanner::new();
        let mut shown = Vec::new();
        for piece in [
            &b"Password: "[..],
            b"\r\nMOS",
            b"H CONN",
            b"ECT 61000 4h6QAIcE7cv1EQ0G49p1Ng\n",
        ] {
            let (show, c) = s.feed(piece);
            shown.extend(show);
            if let Some(c) = c {
                assert_eq!(c.port, 61000);
            }
        }
        assert_eq!(shown, b"Password: \r\n");
        // Text that merely starts alike is shown.
        let mut s = Scanner::new();
        let (show, c) = s.feed(b"MOSH is great\nMOSH CONNECT x y\n");
        assert_eq!(c, None);
        assert_eq!(show, b"MOSH is great\nMOSH CONNECT x y\n");
        // Output that ends inside a possible line is given back at the end.
        let mut s = Scanner::new();
        let (show, _) = s.feed(b"MOSH CON");
        assert!(show.is_empty());
        assert_eq!(s.finish(), b"MOSH CON");
    }

    #[test]
    fn only_plain_words_go_into_the_remote_command() {
        assert!(plain("/usr/local/bin/mosh-server"));
        assert!(plain("en_US.UTF-8"));
        assert!(!plain("mosh-server; rm -rf /"));
        assert!(!plain("$(x)"));
        assert!(!plain(""));
        assert_eq!(
            server_command("mosh-server", "en_US.UTF-8"),
            "mosh-server new -s -c 256 -l LANG=en_US.UTF-8"
        );
    }
}
