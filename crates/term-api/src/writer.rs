//! Writing that never holds up the caller.
//!
//! A program that does not read its input (a busy one, a stalled network, a serial line held by
//! flow control) makes a plain write wait, and the caller may be the window itself. Here the bytes
//! are put in a queue and a thread of their own does the waiting.

use std::io::{self, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// What may wait to be written before [`QueuedWriter::write_all`] starts to wait itself, so that
/// a file transfer does not pile the whole file up in memory.
const LIMIT: usize = 8 << 20;

#[derive(Default)]
struct State {
    pending: Vec<u8>,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// Signalled when bytes arrive, when they are taken, and at the end.
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        state.pending = Vec::new();
        drop(state);
        self.changed.notify_all();
    }
}

/// A writer with a queue and a thread in front of it. Dropping it closes it.
pub struct QueuedWriter(Arc<Shared>);

impl QueuedWriter {
    /// Starts the thread (named `name`) that writes to `sink`. The sink is dropped when the
    /// writer is closed or a write fails.
    pub fn new(name: &str, sink: impl Write + Send + 'static) -> io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || drain(&worker, sink))?;
        Ok(Self(shared))
    }

    /// Queues `data`. Fails once the writer is closed or the connection stopped taking bytes.
    pub fn write_all(&self, data: &[u8]) -> io::Result<()> {
        let mut state = self.0.lock();
        while state.pending.len() >= LIMIT && !state.closed {
            state = self.0.wait(state);
        }
        if state.closed {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        state.pending.extend_from_slice(data);
        drop(state);
        self.0.changed.notify_all();
        Ok(())
    }

    /// Stops writing; what still waits is dropped. Safe to call twice.
    pub fn close(&self) {
        self.0.close();
    }
}

impl Drop for QueuedWriter {
    fn drop(&mut self) {
        self.close();
    }
}

fn drain(shared: &Shared, mut sink: impl Write) {
    loop {
        let chunk = {
            let mut state = shared.lock();
            while state.pending.is_empty() && !state.closed {
                state = shared.wait(state);
            }
            if state.closed {
                return;
            }
            std::mem::take(&mut state.pending)
        };
        // Room again for whoever waits to add more.
        shared.changed.notify_all();
        if deliver(shared, &mut sink, &chunk).is_err() {
            shared.close();
            return;
        }
    }
}

fn deliver(shared: &Shared, sink: &mut impl Write, mut rest: &[u8]) -> io::Result<()> {
    while !rest.is_empty() {
        if shared.lock().closed {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        match sink.write(rest) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => rest = rest.get(n..).unwrap_or_default(),
            // A serial line that takes nothing for a while says "timed out": try again.
            Err(e) if retry(&e) => {}
            Err(e) => return Err(e),
        }
    }
    match sink.flush() {
        Err(e) if !retry(&e) => Err(e),
        _ => Ok(()),
    }
}

fn retry(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::Interrupted | io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// Takes a few bytes at a time, and only when told to.
    struct Slow {
        go: mpsc::Receiver<()>,
        got: mpsc::Sender<Vec<u8>>,
    }

    impl Write for Slow {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.go.recv().map_err(|_| io::ErrorKind::BrokenPipe)?;
            let n = buf.len().min(4);
            let _ = self.got.send(buf[..n].to_vec());
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_stalled_far_side_does_not_hold_the_caller_and_bytes_keep_their_order() {
        let (go, gate) = mpsc::channel();
        let (got, out) = mpsc::channel();
        let w = QueuedWriter::new("test", Slow { go: gate, got }).expect("thread");
        let start = Instant::now();
        w.write_all(b"hello ").expect("queued");
        w.write_all(b"world").expect("queued");
        assert!(start.elapsed() < Duration::from_secs(1));
        let mut all = Vec::new();
        while all.len() < 11 {
            go.send(()).expect("writer");
            all.extend(out.recv_timeout(Duration::from_secs(5)).expect("written"));
        }
        assert_eq!(all, b"hello world");
    }

    #[test]
    fn a_closed_writer_refuses_more() {
        let w = QueuedWriter::new("test", io::sink()).expect("thread");
        w.close();
        w.close();
        assert!(w.write_all(b"x").is_err());
    }
}
