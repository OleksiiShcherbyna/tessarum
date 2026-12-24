//! Telnet for Tessarum. Telnet sends everything, passwords included, in the clear: use SSH when
//! the other side offers it. This exists for routers, switches and old equipment.
//!
//! The settings of a `telnet` profile: `host` (required) and `port` (default 23).
//!
//! What is negotiated: the server echoes and suppresses go-ahead (the usual "character at a time"
//! mode), the window size is sent and kept up to date (NAWS), and the terminal type is
//! `xterm-256color`. Every other option is refused.
#![cfg_attr(test, allow(clippy::expect_used))]

use std::io::{self, Read};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use term_api::{
    Error, Module, OpenRequest, ProfileKind, QueuedWriter, Registry, Result, Transport,
};

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;

const ECHO: u8 = 1;
const SGA: u8 = 3;
const TTYPE: u8 = 24;
const NAWS: u8 = 31;

const TERM: &[u8] = b"xterm-256color";
/// Longest subnegotiation we keep; anything longer is dropped.
const MAX_SB: usize = 256;

/// Where the parser is in the byte stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Data,
    Iac,
    Verb(u8),
    Sub,
    SubIac,
}

/// Splits the incoming stream into text and protocol, and works out the answers. Pure: no I/O.
#[derive(Debug)]
pub struct Filter {
    state: State,
    sub: Vec<u8>,
    /// Options we have said WILL to.
    we_do: [bool; 256],
    /// Options we have said DO to.
    they_do: [bool; 256],
    size: (u16, u16),
}

impl Filter {
    /// A parser for a terminal of this size.
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            state: State::Data,
            sub: Vec::new(),
            we_do: [false; 256],
            they_do: [false; 256],
            size: (cols, rows),
        }
    }

    /// Records a new window size. Returns the NAWS message to send if the server asked for it.
    pub fn set_size(&mut self, cols: u16, rows: u16) -> Vec<u8> {
        self.size = (cols, rows);
        if self.we_do[usize::from(NAWS)] {
            naws(cols, rows)
        } else {
            Vec::new()
        }
    }

    /// Whether the window size is being reported.
    pub fn reports_size(&self) -> bool {
        self.we_do[usize::from(NAWS)]
    }

    /// Takes bytes from the server. Text goes to `data`; protocol answers to `reply`.
    pub fn feed(&mut self, input: &[u8], data: &mut Vec<u8>, reply: &mut Vec<u8>) {
        for &b in input {
            match self.state {
                State::Data => {
                    if b == IAC {
                        self.state = State::Iac;
                    } else {
                        data.push(b);
                    }
                }
                State::Iac => match b {
                    IAC => {
                        data.push(IAC);
                        self.state = State::Data;
                    }
                    WILL | WONT | DO | DONT => self.state = State::Verb(b),
                    SB => {
                        self.sub.clear();
                        self.state = State::Sub;
                    }
                    // NOP, go ahead, break and the rest need no answer.
                    _ => self.state = State::Data,
                },
                State::Verb(verb) => {
                    self.verb(verb, b, reply);
                    self.state = State::Data;
                }
                State::Sub => {
                    if b == IAC {
                        self.state = State::SubIac;
                    } else if self.sub.len() < MAX_SB {
                        self.sub.push(b);
                    }
                }
                State::SubIac => match b {
                    SE => {
                        self.subnegotiation(reply);
                        self.state = State::Data;
                    }
                    IAC => {
                        if self.sub.len() < MAX_SB {
                            self.sub.push(IAC);
                        }
                        self.state = State::Sub;
                    }
                    _ => self.state = State::Data,
                },
            }
        }
    }

    fn verb(&mut self, verb: u8, opt: u8, reply: &mut Vec<u8>) {
        let i = usize::from(opt);
        match verb {
            // The server offers to do something.
            WILL => {
                let want = matches!(opt, ECHO | SGA);
                if want && !self.they_do[i] {
                    self.they_do[i] = true;
                    reply.extend([IAC, DO, opt]);
                } else if !want {
                    reply.extend([IAC, DONT, opt]);
                }
            }
            WONT => {
                if self.they_do[i] {
                    self.they_do[i] = false;
                    reply.extend([IAC, DONT, opt]);
                }
            }
            // The server asks us to do something.
            DO => {
                let can = matches!(opt, NAWS | TTYPE | SGA);
                if can && !self.we_do[i] {
                    self.we_do[i] = true;
                    reply.extend([IAC, WILL, opt]);
                    if opt == NAWS {
                        reply.extend(naws(self.size.0, self.size.1));
                    }
                } else if !can {
                    reply.extend([IAC, WONT, opt]);
                }
            }
            DONT if self.we_do[i] => {
                self.we_do[i] = false;
                reply.extend([IAC, WONT, opt]);
            }
            _ => {}
        }
    }

    fn subnegotiation(&mut self, reply: &mut Vec<u8>) {
        // TERMINAL-TYPE SEND (1): answer IS (0) with our type.
        if self.sub.first() == Some(&TTYPE)
            && self.sub.get(1) == Some(&1)
            && self.we_do[usize::from(TTYPE)]
        {
            reply.extend([IAC, SB, TTYPE, 0]);
            reply.extend(TERM);
            reply.extend([IAC, SE]);
        }
    }
}

fn escape_into(out: &mut Vec<u8>, byte: u8) {
    out.push(byte);
    if byte == IAC {
        out.push(IAC);
    }
}

fn naws(cols: u16, rows: u16) -> Vec<u8> {
    let mut out = vec![IAC, SB, NAWS];
    for b in cols.to_be_bytes().into_iter().chain(rows.to_be_bytes()) {
        escape_into(&mut out, b);
    }
    out.extend([IAC, SE]);
    out
}

/// Turns what the user typed into what goes on the wire: `IAC` doubled, and a lone carriage return
/// followed by NUL as the protocol asks (a CR LF pair stays as it is).
pub fn encode_input(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 2);
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        escape_into(&mut out, b);
        if b == b'\r' && data.get(i + 1) != Some(&b'\n') {
            out.push(0);
        }
        i += 1;
    }
    out
}

/// An open telnet connection.
pub struct TelnetTransport {
    reader: Mutex<TcpStream>,
    writer: QueuedWriter,
    /// The same socket again, to shut it down.
    socket: TcpStream,
    filter: Mutex<Filter>,
    closed: AtomicBool,
}

impl TelnetTransport {
    /// Connects, giving up after ten seconds.
    pub fn connect(host: &str, port: u16, cols: u16, rows: u16) -> io::Result<Self> {
        let mut last = None;
        for addr in (host, port).to_socket_addrs()? {
            match TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
                Ok(stream) => {
                    stream.set_nodelay(true)?;
                    let writer = QueuedWriter::new("tessarum-telnet", stream.try_clone()?)?;
                    let socket = stream.try_clone()?;
                    return Ok(Self {
                        reader: Mutex::new(stream),
                        writer,
                        socket,
                        filter: Mutex::new(Filter::new(cols, rows)),
                        closed: AtomicBool::new(false),
                    });
                }
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| io::Error::other(format!("{host} has no address"))))
    }

    fn send(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.writer.write_all(bytes)
    }
}

impl Transport for TelnetTransport {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut raw = vec![0u8; buf.len().max(512)];
        loop {
            if self.closed.load(Ordering::Relaxed) {
                return Ok(0);
            }
            let n = {
                let mut r = self
                    .reader
                    .lock()
                    .map_err(|_| io::Error::other("poisoned lock"))?;
                match r.read(&mut raw) {
                    Ok(n) => n,
                    Err(_) => return Ok(0),
                }
            };
            if n == 0 {
                return Ok(0);
            }
            let (mut data, mut reply) = (Vec::new(), Vec::new());
            self.filter
                .lock()
                .map_err(|_| io::Error::other("poisoned lock"))?
                .feed(&raw[..n], &mut data, &mut reply);
            self.send(&reply)?;
            if !data.is_empty() {
                // Extra bytes beyond `buf` are rare (only with a tiny buffer); keep the start.
                let k = data.len().min(buf.len());
                buf[..k].copy_from_slice(&data[..k]);
                return Ok(k);
            }
        }
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        self.send(&encode_input(data))
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let msg = self
            .filter
            .lock()
            .map_err(|_| io::Error::other("poisoned lock"))?
            .set_size(cols, rows);
        self.send(&msg)
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        self.writer.close();
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

/// Registers the `telnet` profile kind.
pub struct TelnetModule;

impl Module for TelnetModule {
    fn id(&self) -> &'static str {
        "telnet"
    }

    fn title(&self) -> &'static str {
        "Telnet"
    }

    fn register(&self, registry: &mut Registry) -> Result<()> {
        registry.add_kind(ProfileKind::new("telnet", "Telnet", |req: &OpenRequest| {
            let (host, port) = target_from(req)?;
            TelnetTransport::connect(&host, port, req.cols, req.rows)
                .map(|t| Arc::new(t) as Arc<dyn Transport>)
                .map_err(|e| Error::Open {
                    kind: "telnet".into(),
                    reason: format!("cannot connect to {host}:{port}: {e}"),
                })
        }))?;
        registry.add_command("telnet.new", "New telnet connection")
    }
}

/// Reads `host` and `port` from the profile.
pub fn target_from(req: &OpenRequest) -> Result<(String, u16)> {
    let bad = |key: &str, reason: &str| Error::Setting {
        key: key.into(),
        reason: reason.into(),
    };
    let host = req
        .str("host")?
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .ok_or_else(|| bad("host", "a host name is required"))?
        .to_string();
    let port = match req.settings.get("port") {
        None => 23,
        Some(toml::Value::Integer(p)) => u16::try_from(*p)
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| bad("port", "must be between 1 and 65535"))?,
        Some(_) => return Err(bad("port", "expected a number")),
    };
    Ok((host, port))
}

#[cfg(test)]
mod tests;
