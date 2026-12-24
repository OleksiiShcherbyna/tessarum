//! The terminal side of the `trz` / `tsz` file transfer.
//!
//! A program on the far side (`trz` to take files from us, `tsz` to hand files to us) prints a
//! line that starts with `::TRZSZ:TRANSFER:` and then talks in text lines on the same terminal:
//! `#TYPE:payload`. Payloads are base64 of zlib-compressed bytes, numbers are plain, and every
//! step is confirmed with a `#SUCC:` line; each file ends with an MD5 check. Because it is only
//! text, it works through tmux and SSH, where ZMODEM does not.
//!
//! Only the base64 mode and plain files are supported (no directories, no binary mode); the
//! first line we send says so, and the far side adapts.

#![cfg_attr(test, allow(clippy::expect_used))]

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use data_encoding::BASE64;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
pub use term_zmodem::Progress;

/// The connection a transfer runs over.
pub trait Wire {
    /// Blocks until bytes arrive. `Ok(0)` means the connection ended.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// Sends bytes.
    fn write_all(&mut self, data: &[u8]) -> io::Result<()>;
}

/// Why a transfer stopped.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Reading or writing a file or the connection failed.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// The far side sent something that is not the protocol.
    #[error("unexpected data from the far side: {0}")]
    Protocol(String),
    /// The far side gave up and said why.
    #[error("the far side stopped: {0}")]
    Remote(String),
    /// A check failed (a size or a checksum).
    #[error("check failed: {0}")]
    Check(String),
    /// The person cancelled.
    #[error("cancelled")]
    Cancelled,
    /// The connection ended.
    #[error("the connection ended")]
    Disconnected,
}

/// Result of a transfer step.
pub type Result<T> = std::result::Result<T, Error>;

/// Which way a transfer found in the output goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The far side sends (`tsz`): we receive files.
    Receive,
    /// The far side waits for files (`trz`): we send.
    Send,
}

const MARKER: &[u8] = b"::TRZSZ:TRANSFER:";
/// The marker line is short; anything longer is not one.
const MAX_LINE: usize = 200;
/// The most one line of a transfer may hold. Other implementations send pieces of up to 10 MiB;
/// without a limit the far side could fill the memory.
const MAX_DATA_LINE: usize = 32 << 20;
/// The most one piece may unpack to.
const MAX_DECODED: u64 = 32 << 20;

/// Looks for the start of a transfer in what the far side prints.
#[derive(Debug, Default)]
pub struct Detector {
    tail: Vec<u8>,
}

/// A transfer found in the output.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    /// Which way it goes.
    pub direction: Direction,
    /// Whether the far side asked for a directory transfer, which we do not do.
    pub directory: bool,
    /// How many bytes of the chunk just fed are ordinary screen text before the transfer.
    pub screen_end: usize,
    /// What came after the marker line in the chunk.
    pub transfer: Vec<u8>,
}

impl Detector {
    /// A detector with nothing seen yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds output. On a match, `screen_end` says how much of `data` is ordinary text.
    pub fn feed(&mut self, data: &[u8]) -> Option<Found> {
        let carried = self.tail.len();
        let joined: Vec<u8>;
        let hay: &[u8] = if carried == 0 {
            data
        } else {
            let mut j = std::mem::take(&mut self.tail);
            j.extend_from_slice(data);
            joined = j;
            &joined
        };
        if let Some(at) = find(hay, MARKER) {
            let rest = &hay[at + MARKER.len()..];
            if let Some(nl) = rest.iter().position(|b| *b == b'\n') {
                let line = String::from_utf8_lossy(&rest[..nl]).trim_end().to_string();
                let mut fields = line.split(':');
                let mode = fields.next().unwrap_or("");
                let (direction, directory) = match mode {
                    "S" => (Direction::Receive, false),
                    "R" => (Direction::Send, false),
                    "D" => (Direction::Send, true),
                    _ => return None,
                };
                // The line may be preceded by "save cursor" (ESC 7); that is not text either.
                let start = if at >= 2 && &hay[at - 2..at] == b"\x1b7" {
                    at - 2
                } else {
                    at
                };
                return Some(Found {
                    direction,
                    directory,
                    screen_end: start.saturating_sub(carried),
                    transfer: rest[nl + 1..].to_vec(),
                });
            }
            // The line is not complete yet: keep it for the next chunk.
            if rest.len() < MAX_LINE {
                self.tail = hay[at..].to_vec();
            }
            return None;
        }
        let from = hay.len().saturating_sub(MARKER.len() - 1);
        if let Some(i) = (from..hay.len()).find(|&i| MARKER.starts_with(&hay[i..])) {
            self.tail = hay[i..].to_vec();
        }
        None
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    memchr::memmem::find(hay, needle)
}

/// The lines of the protocol over a wire.
struct Link<'a, W: Wire> {
    wire: &'a mut W,
    buf: Vec<u8>,
}

impl<'a, W: Wire> Link<'a, W> {
    fn new(wire: &'a mut W, first: &[u8]) -> Self {
        Self {
            wire,
            buf: first.to_vec(),
        }
    }

    fn read_line(&mut self) -> Result<String> {
        // What was searched already is not searched again: a long line arrives in many pieces.
        let mut seen = 0;
        loop {
            let found = self.buf.get(seen..).and_then(|b| memchr::memchr(b'\n', b));
            if let Some(nl) = found.map(|at| seen + at) {
                let line: Vec<u8> = self.buf.drain(..=nl).collect();
                let text = String::from_utf8_lossy(&line[..nl]).into_owned();
                return Ok(text.trim_end_matches('\r').trim_matches('\0').to_string());
            }
            seen = self.buf.len();
            if seen > MAX_DATA_LINE {
                return Err(Error::Protocol("a line is too long".into()));
            }
            let mut chunk = [0u8; 32 * 1024];
            let n = self.wire.read(&mut chunk)?;
            if n == 0 {
                return Err(Error::Disconnected);
            }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }

    /// The payload of the next line, which must be of type `expect`.
    fn recv(&mut self, expect: &str) -> Result<String> {
        let line = self.read_line()?;
        // Junk may come before the line (tmux status lines, echoes): the line starts at the
        // last `#TYPE:` in what was read.
        let start = line
            .rfind(&format!("#{expect}:"))
            .or_else(|| line.rfind("#FAIL:"))
            .or_else(|| line.rfind("#fail:"))
            .or_else(|| line.rfind('#'));
        let Some(start) = start else {
            return Err(Error::Protocol(line));
        };
        let line = &line[start..];
        let Some((typ, payload)) = line[1..].split_once(':') else {
            return Err(Error::Protocol(line.to_string()));
        };
        if typ == expect {
            return Ok(payload.to_string());
        }
        if typ.eq_ignore_ascii_case("fail") {
            let why = decode(payload)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_else(|_| payload.to_string());
            return Err(Error::Remote(why));
        }
        Err(Error::Protocol(format!("expected {expect}, got {typ}")))
    }

    fn send(&mut self, typ: &str, payload: &str) -> Result<()> {
        self.wire
            .write_all(format!("#{typ}:{payload}\n").as_bytes())?;
        Ok(())
    }

    fn send_int(&mut self, typ: &str, v: u64) -> Result<()> {
        self.send(typ, &v.to_string())
    }

    fn recv_int(&mut self, typ: &str) -> Result<u64> {
        let p = self.recv(typ)?;
        p.trim()
            .parse()
            .map_err(|_| Error::Protocol(format!("{typ} is not a number: {p}")))
    }

    fn check_int(&mut self, want: u64) -> Result<()> {
        let got = self.recv_int("SUCC")?;
        if got == want {
            Ok(())
        } else {
            Err(Error::Check(format!("{got} instead of {want}")))
        }
    }

    fn send_bytes(&mut self, typ: &str, data: &[u8]) -> Result<()> {
        self.send(typ, &encode(data)?)
    }

    fn recv_bytes(&mut self, typ: &str) -> Result<Vec<u8>> {
        let p = self.recv(typ)?;
        decode(&p)
    }

    fn recv_string(&mut self, typ: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.recv_bytes(typ)?).into_owned())
    }
}

fn encode(data: &[u8]) -> Result<String> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(data)?;
    Ok(BASE64.encode(&z.finish()?))
}

fn decode(text: &str) -> Result<Vec<u8>> {
    let raw = BASE64
        .decode(text.trim().as_bytes())
        .map_err(|e| Error::Protocol(format!("not base64: {e}")))?;
    let mut out = Vec::new();
    ZlibDecoder::new(raw.as_slice())
        .take(MAX_DECODED + 1)
        .read_to_end(&mut out)
        .map_err(|e| Error::Protocol(format!("not compressed data: {e}")))?;
    if out.len() as u64 > MAX_DECODED {
        return Err(Error::Protocol("a piece is too large".into()));
    }
    Ok(out)
}

/// The first line we send: we confirm, and say what we cannot do.
fn hello<W: Wire>(link: &mut Link<'_, W>) -> Result<()> {
    let action = serde_json::json!({
        "lang": "rs",
        "confirm": true,
        "version": env!("CARGO_PKG_VERSION"),
        "support_dir": false,
        "binary": false,
        "protocol": 1,
    });
    link.send_bytes("ACT", action.to_string().as_bytes())?;
    // The far side answers with its settings; none of them changes what we do.
    link.recv_bytes("CFG")?;
    Ok(())
}

fn cancelled<W: Wire>(link: &mut Link<'_, W>) -> Error {
    let _ = link.send_bytes("fail", b"Cancelled");
    Error::Cancelled
}

/// The largest piece of a file sent in one line.
const MAX_CHUNK: usize = 1024 * 1024;

/// Receives the files a `tsz` offers into `dir`. `first` is what was read after the marker line.
/// Returns the paths written.
pub fn receive<W: Wire>(
    wire: &mut W,
    first: &[u8],
    dir: &Path,
    progress: &Progress,
) -> Result<Vec<PathBuf>> {
    let mut link = Link::new(wire, first);
    hello(&mut link)?;
    let count = link.recv_int("NUM")?;
    link.send_int("SUCC", count)?;
    progress.files.store(count, Ordering::Relaxed);
    let mut saved = Vec::new();
    for _ in 0..count {
        let name = link.recv_string("NAME")?;
        let safe = term_zmodem::safe_name(name.as_bytes());
        let path = term_zmodem::free_path(dir, &safe);
        let shown = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(safe);
        // Never over a file that is there, nor through a link.
        let file = File::options().write(true).create_new(true).open(&path)?;
        if let Err(e) = receive_one(&mut link, file, &shown, progress) {
            // A half file is not left under the name of a whole one.
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        saved.push(path);
    }
    let text = format!("Saved {} file(s) to {}", saved.len(), dir.display());
    link.send_bytes("EXIT", text.as_bytes())?;
    Ok(saved)
}

/// The content of one file, after its name was agreed.
fn receive_one<W: Wire>(
    link: &mut Link<'_, W>,
    mut file: File,
    shown: &str,
    progress: &Progress,
) -> Result<()> {
    link.send_bytes("SUCC", shown.as_bytes())?;
    if let Ok(mut n) = progress.name.lock() {
        shown.clone_into(&mut n);
    }
    let size = link.recv_int("SIZE")?;
    link.send_int("SUCC", size)?;
    progress.total.store(size, Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    let mut sum = md5::Context::new();
    let mut got = 0u64;
    while got < size {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(cancelled(link));
        }
        let data = link.recv_bytes("DATA")?;
        file.write_all(&data)?;
        sum.consume(&data);
        got += data.len() as u64;
        progress.done.store(got, Ordering::Relaxed);
        link.send_int("SUCC", data.len() as u64)?;
    }
    let want = link.recv_bytes("MD5")?;
    let have = sum.finalize().0;
    if want != have {
        return Err(Error::Check("the checksum of the file differs".into()));
    }
    link.send_bytes("SUCC", &have)?;
    Ok(())
}

/// Sends `files` to a `trz` that waits for them. `first` is what was read after the marker line.
pub fn send<W: Wire>(
    wire: &mut W,
    first: &[u8],
    files: &[PathBuf],
    progress: &Progress,
) -> Result<()> {
    let mut link = Link::new(wire, first);
    hello(&mut link)?;
    link.send_int("NUM", files.len() as u64)?;
    link.check_int(files.len() as u64)?;
    progress.files.store(files.len() as u64, Ordering::Relaxed);
    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| Error::Protocol("a file without a name".into()))?;
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        link.send_bytes("NAME", name.as_bytes())?;
        link.recv_bytes("SUCC")?;
        if let Ok(mut n) = progress.name.lock() {
            n.clone_from(&name);
        }
        link.send_int("SIZE", size)?;
        link.check_int(size)?;
        progress.total.store(size, Ordering::Relaxed);
        progress.done.store(0, Ordering::Relaxed);
        let mut sum = md5::Context::new();
        let mut sent = 0u64;
        let mut chunk = 4 * 1024usize;
        let mut buf = vec![0u8; MAX_CHUNK];
        while sent < size {
            if progress.cancel.load(Ordering::Relaxed) {
                return Err(cancelled(&mut link));
            }
            let started = Instant::now();
            let n = file.read(&mut buf[..chunk])?;
            if n == 0 {
                return Err(Error::Check(
                    "the file got shorter while it was sent".into(),
                ));
            }
            link.send_bytes("DATA", &buf[..n])?;
            link.check_int(n as u64)?;
            sum.consume(&buf[..n]);
            sent += n as u64;
            progress.done.store(sent, Ordering::Relaxed);
            // Bigger pieces while the line keeps up, smaller when it does not.
            let took = started.elapsed();
            if n == chunk && took < Duration::from_millis(500) && chunk < MAX_CHUNK {
                chunk = (chunk * 2).min(MAX_CHUNK);
            } else if took >= Duration::from_secs(2) && chunk > 4 * 1024 {
                chunk = 4 * 1024;
            }
        }
        let digest = sum.finalize().0;
        link.send_bytes("MD5", &digest)?;
        let back = link.recv_bytes("SUCC")?;
        if back != digest {
            return Err(Error::Check("the far side got different data".into()));
        }
    }
    let text = format!("Sent {} file(s)", files.len());
    link.send_bytes("EXIT", text.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests;
