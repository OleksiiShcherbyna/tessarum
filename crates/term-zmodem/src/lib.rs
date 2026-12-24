//! ZMODEM inside a terminal connection.
//!
//! A program on the far side (`sz`, `rz`, lrzsz) announces a transfer with a fixed byte pattern.
//! [`Detector`] finds it in the output; [`receive`] and [`send`] then run the transfer over the
//! same connection, which the caller lends as a [`Wire`]. The protocol itself is the pure-Rust
//! `zmodem2` crate. Offsets are 32 bits in the protocol, so one file is at most 4 GiB.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use thiserror::Error;
use zmodem2::{Action, Event, FileInfo, Position, Receiver, Sender};

/// What went wrong in a transfer.
#[derive(Debug, Error)]
pub enum Error {
    /// The connection or a file failed.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// The protocol broke down.
    #[error("ZMODEM error: {0}")]
    Protocol(zmodem2::Error),
    /// The other side cancelled.
    #[error("The transfer was cancelled")]
    Cancelled,
    /// The connection ended before the transfer did.
    #[error("The connection ended during the transfer")]
    Disconnected,
    /// A file is larger than the protocol can describe.
    #[error("{0} is larger than 4 GiB, which ZMODEM cannot send")]
    TooLarge(String),
}

impl From<zmodem2::Error> for Error {
    fn from(e: zmodem2::Error) -> Self {
        Error::Protocol(e)
    }
}

/// Result of a transfer call.
pub type Result<T> = std::result::Result<T, Error>;

/// The connection a transfer runs over.
pub trait Wire {
    /// Blocks until bytes arrive. `Ok(0)` means the connection ended.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// Sends bytes.
    fn write_all(&mut self, data: &[u8]) -> io::Result<()>;
}

/// Which way a transfer found in the output goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The far side sends: we receive files.
    Receive,
    /// The far side waits for files: we send.
    Send,
}

/// Looks for the start of a transfer in what the far side prints.
///
/// A sender starts with the hex header `**\x18B00` (ZRQINIT), a receiver with `**\x18B01`
/// (ZRINIT). The pattern may arrive split over reads, so the detector keeps a short tail.
#[derive(Debug, Default)]
pub struct Detector {
    tail: Vec<u8>,
}

const RECEIVE_START: &[u8] = b"**\x18B00";
const SEND_START: &[u8] = b"**\x18B01";

impl Detector {
    /// A detector with nothing seen yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds output. On a match the transfer's bytes are returned: everything from the start of
    /// the pattern to the end of `data`. `screen_end` is how much of `data` is ordinary text
    /// (0 when the pattern began in an earlier chunk, whose few bytes were already shown).
    pub fn feed(&mut self, data: &[u8]) -> Option<Found> {
        // Almost always nothing is carried over: look at the chunk where it is, without copying.
        let mut joined_store;
        let (joined, carried): (&[u8], usize) = if self.tail.is_empty() {
            (data, 0)
        } else {
            joined_store = std::mem::take(&mut self.tail);
            let carried = joined_store.len();
            joined_store.extend_from_slice(data);
            (&joined_store, carried)
        };
        for (pat, dir) in [
            (RECEIVE_START, Direction::Receive),
            (SEND_START, Direction::Send),
        ] {
            if let Some(at) = find(joined, pat) {
                return Some(Found {
                    direction: dir,
                    screen_end: at.saturating_sub(carried),
                    transfer: joined[at..].to_vec(),
                });
            }
        }
        // Keep only an end that could still grow into a pattern.
        let max = RECEIVE_START.len() - 1;
        let from = joined.len().saturating_sub(max);
        let keep = (from..joined.len()).find(|&i| {
            RECEIVE_START.starts_with(&joined[i..]) || SEND_START.starts_with(&joined[i..])
        });
        if let Some(i) = keep {
            self.tail = joined[i..].to_vec();
        }
        None
    }
}

/// A transfer found in the output.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    /// Which way it goes.
    pub direction: Direction,
    /// How many bytes of the chunk just fed are ordinary screen text before the transfer.
    pub screen_end: usize,
    /// The transfer's own bytes so far, from the start of the pattern.
    pub transfer: Vec<u8>,
}

/// Jumps from one first byte to the next (a vectorised search) rather than comparing everywhere.
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    memchr::memmem::find(hay, needle)
}

/// Live numbers for the screen, shared with the thread that runs the transfer.
#[derive(Debug, Default)]
pub struct Progress {
    /// Bytes done of the current file.
    pub done: AtomicU64,
    /// Size of the current file, 0 when unknown.
    pub total: AtomicU64,
    /// Files finished.
    pub files: AtomicU64,
    /// Set by the user to stop.
    pub cancel: AtomicBool,
    /// Name of the current file.
    pub name: std::sync::Mutex<String>,
}

impl Progress {
    /// A fresh counter.
    pub fn new() -> Arc<Progress> {
        Arc::new(Progress::default())
    }

    fn set_name(&self, name: &str) {
        if let Ok(mut n) = self.name.lock() {
            *n = name.to_string();
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// A file name from the far side made safe: no folders, no hidden or odd leading characters, and
/// never empty.
pub fn safe_name(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let last = text.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last
        .chars()
        .map(|c| {
            // The last ones turn the reading order around: "cod.exe" shown as "exe.doc".
            if c.is_control()
                || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_start_matches('.').trim();
    if trimmed.is_empty() {
        "received-file".to_string()
    } else {
        // File systems count bytes: 200 characters of Cyrillic are already too many.
        let mut name = String::new();
        if is_device(trimmed) {
            name.push('_');
        }
        for c in trimmed.chars() {
            if name.len() + c.len_utf8() > 200 {
                break;
            }
            name.push(c);
        }
        name
    }
}

/// `CON`, `NUL`, `COM1` and the like: Windows opens the device, whatever follows the dot.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let stem = stem.to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit() && c != '0'))
}

/// A name in `dir` that does not exist yet: `name`, then `name (1)`, `name (2)`, ...
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Receives the files the far side sends into `dir`. `first` is what was already read from the
/// connection when the transfer was found (starting at the pattern). Returns the files saved.
/// Data goes to `name.part` and is renamed when complete, so a broken transfer never leaves a half
/// file under the real name; existing files are never overwritten.
pub fn receive(
    wire: &mut dyn Wire,
    first: &[u8],
    dir: &Path,
    progress: &Progress,
) -> Result<Vec<PathBuf>> {
    let mut rx = Receiver::new()?;
    let mut pending: Vec<u8> = first.to_vec();
    let mut saved = Vec::new();
    let mut current: Option<(File, PathBuf, PathBuf)> = None;
    let mut buf = vec![0u8; 16 * 1024];
    let result = (|| -> Result<()> {
        loop {
            if progress.cancelled() {
                let _ = rx.abort();
                flush_wire(&mut rx, wire);
                return Err(Error::Cancelled);
            }
            match rx.poll() {
                Action::WriteWire(bytes) => {
                    let n = bytes.len();
                    wire.write_all(bytes)?;
                    rx.wire_written(n);
                }
                Action::WriteFile(bytes) => {
                    let n = bytes.len();
                    if let Some((f, _, _)) = current.as_mut() {
                        f.write_all(bytes)?;
                    }
                    progress.done.fetch_add(n as u64, Ordering::Relaxed);
                    rx.file_written(n)?;
                }
                Action::Event(Event::FileStarted(info)) => {
                    let name = safe_name(info.name);
                    fs::create_dir_all(dir)?;
                    let target = free_path(dir, &name);
                    // A name of its own: a `.part` that is there belongs to someone else.
                    let part = free_path(
                        dir,
                        &format!(
                            "{}.part",
                            target.file_name().unwrap_or_default().to_string_lossy()
                        ),
                    );
                    let file = File::options().write(true).create_new(true).open(&part)?;
                    progress.set_name(&name);
                    progress.done.store(0, Ordering::Relaxed);
                    progress.total.store(
                        info.size.map_or(0, |s| u64::from(s.get())),
                        Ordering::Relaxed,
                    );
                    current = Some((file, part, target));
                }
                Action::Event(Event::FileCompleted) => {
                    if let Some((mut f, part, target)) = current.take() {
                        f.flush()?;
                        drop(f);
                        fs::rename(&part, &target)?;
                        saved.push(target);
                        progress.files.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Action::Event(Event::SessionCompleted) => {
                    flush_wire(&mut rx, wire);
                    return Ok(());
                }
                Action::Event(Event::Aborted) => return Err(Error::Cancelled),
                Action::Idle => {
                    let n = rx.submit_wire(&pending)?;
                    pending.drain(..n);
                    if n == 0 {
                        let got = wire.read(&mut buf)?;
                        if got == 0 {
                            return Err(Error::Disconnected);
                        }
                        pending.extend_from_slice(&buf[..got]);
                    }
                }
                _ => {}
            }
        }
    })();
    if let Err(e) = result {
        if let Some((_, part, _)) = current.take() {
            let _ = fs::remove_file(part);
        }
        return Err(e);
    }
    Ok(saved)
}

/// Writes what the receiver still has queued (the final acknowledgements).
fn flush_wire(rx: &mut Receiver, wire: &mut dyn Wire) {
    while let Action::WriteWire(bytes) = rx.poll() {
        let n = bytes.len();
        if wire.write_all(bytes).is_err() {
            break;
        }
        rx.wire_written(n);
    }
}

/// Sends `files` to the far side. `first` is what was read from the connection when the transfer
/// was found (the far side's ready header, starting at the pattern).
pub fn send(
    wire: &mut dyn Wire,
    first: &[u8],
    files: &[PathBuf],
    progress: &Progress,
) -> Result<()> {
    let mut tx = Sender::new()?;
    let mut queue = files.iter();
    let mut open: Option<File> = None;
    let mut pending: Vec<u8> = first.to_vec();
    let mut buf = vec![0u8; 16 * 1024];
    let mut next = |tx: &mut Sender, open: &mut Option<File>| -> Result<()> {
        match queue.next() {
            Some(path) => {
                let file = File::open(path)?;
                let meta = file.metadata()?;
                let size = u32::try_from(meta.len())
                    .map_err(|_| Error::TooLarge(path.display().to_string()))?;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "file".into());
                let mut info = FileInfo::new(name.as_bytes(), Some(Position::new(size)));
                if let Ok(t) = meta.modified()
                    && let Ok(d) = t.duration_since(std::time::UNIX_EPOCH)
                    && let Ok(secs) = u32::try_from(d.as_secs())
                {
                    info = info.with_modified(secs);
                }
                tx.start_file(info)?;
                progress.set_name(&name);
                progress.done.store(0, Ordering::Relaxed);
                progress.total.store(u64::from(size), Ordering::Relaxed);
                *open = Some(file);
            }
            None => tx.finish()?,
        }
        Ok(())
    };
    next(&mut tx, &mut open)?;
    loop {
        if progress.cancelled() {
            tx.abort();
            if let Action::WriteWire(bytes) = tx.poll() {
                let _ = wire.write_all(bytes);
            }
            return Err(Error::Cancelled);
        }
        match tx.poll() {
            Action::WriteWire(bytes) => {
                let n = bytes.len();
                wire.write_all(bytes)?;
                tx.wire_written(n);
            }
            Action::ReadFile { offset, max_len } => {
                let Some(f) = open.as_mut() else {
                    return Err(Error::Protocol(zmodem2::Error::InvalidState));
                };
                f.seek(SeekFrom::Start(u64::from(offset.get())))?;
                let mut data = vec![0u8; max_len];
                let got = f.read(&mut data)?;
                tx.submit_file(&data[..got])?;
                progress
                    .done
                    .store(u64::from(offset.get()) + got as u64, Ordering::Relaxed);
            }
            Action::Event(Event::FileCompleted) => {
                open = None;
                progress.files.fetch_add(1, Ordering::Relaxed);
                next(&mut tx, &mut open)?;
            }
            Action::Event(Event::SessionCompleted) => return Ok(()),
            Action::Event(Event::Aborted) => return Err(Error::Cancelled),
            Action::Idle => {
                let n = tx.submit_wire(&pending)?;
                pending.drain(..n);
                if n == 0 {
                    let got = wire.read(&mut buf)?;
                    if got == 0 {
                        return Err(Error::Disconnected);
                    }
                    pending.extend_from_slice(&buf[..got]);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
