//! Reading the connection and parsing its output on two threads.
//!
//! A pseudo-terminal hands over only a little per read (1 KB on macOS), and a reader that parses
//! what it read before it reads again leaves the program on the other side waiting with a full
//! buffer. Here one thread does nothing but read and put the bytes in a mailbox; the parser takes
//! from the mailbox in big pieces. Under a flood the pieces get big by themselves, which is also
//! what lets long runs of lines take the direct road into the history; for a keystroke echo
//! nothing waits.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use term_api::Transport;

/// What may pile up before the reading thread waits (the program on the far side then waits too).
const MAX_PENDING: usize = 8 << 20;
/// With this much arriving in a burst, the parser waits briefly for more before taking a piece.
const BURST: usize = 16 << 10;
/// A piece is worth taking at once from this size on.
const GOOD_PIECE: usize = 64 << 10;
/// How long the parser waits for a piece to grow, at most.
const GROW_WAIT: Duration = Duration::from_micros(300);

struct State {
    /// Bytes the reading thread has added and the parser has not taken yet.
    buf: Vec<u8>,
    closed: bool,
    abandoned: bool,
    last_push: Instant,
    burst: usize,
    /// The parser is asleep with nothing to do.
    idle: bool,
    /// The parser is waiting for a small piece to grow.
    growing: bool,
}

/// What the parser has taken and is working through, without any lock being held.
struct Taken {
    buf: Vec<u8>,
    head: usize,
}

/// Where the time goes, in nanoseconds; printed with `TESSARUM_STATS=1`.
#[derive(Default)]
struct Stats {
    /// The reading thread inside `read`.
    reading: AtomicU64,
    /// The reading thread waiting for room in a full mailbox.
    full: AtomicU64,
    /// The parser asleep with nothing pending.
    idle: AtomicU64,
    /// The parser waiting for a small piece to grow.
    growing: AtomicU64,
    reads: AtomicU64,
    bytes: AtomicU64,
    takes: AtomicU64,
}

/// Bytes on their way from the reading thread to the parser.
pub struct Mailbox {
    stats: Stats,
    report: Mutex<(Instant, [u64; 7], u64)>,
    report_on: bool,
    state: Mutex<State>,
    taken: Mutex<Taken>,
    data: Condvar,
    space: Condvar,
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

impl Mailbox {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            stats: Stats::default(),
            report: Mutex::new((Instant::now(), [0; 7], 0)),
            report_on: std::env::var_os("TESSARUM_STATS").is_some(),
            state: Mutex::new(State {
                buf: Vec::new(),
                closed: false,
                abandoned: false,
                last_push: Instant::now(),
                burst: 0,
                idle: false,
                growing: false,
            }),
            taken: Mutex::new(Taken {
                buf: Vec::new(),
                head: 0,
            }),
            data: Condvar::new(),
            space: Condvar::new(),
        })
    }

    /// Adds bytes; waits while too much is pending. False once the parser has gone.
    pub fn push(&self, bytes: &[u8]) -> bool {
        self.stats.reads.fetch_add(1, Relaxed);
        self.stats.bytes.fetch_add(bytes.len() as u64, Relaxed);
        let mut s = guard(&self.state);
        if s.buf.len() > MAX_PENDING && !s.abandoned {
            let t = Instant::now();
            while s.buf.len() > MAX_PENDING && !s.abandoned {
                s = match self.space.wait(s) {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
            }
            self.stats
                .full
                .fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
        }
        if s.abandoned {
            return false;
        }
        let now = Instant::now();
        if now.duration_since(s.last_push) > Duration::from_millis(1) {
            s.burst = 0;
        }
        s.burst += bytes.len();
        s.last_push = now;
        s.buf.extend_from_slice(bytes);
        // Wake the parser only when it can use it: it sleeps with nothing, or it waits for the
        // piece to reach a good size.
        let wake = s.idle || (s.growing && s.buf.len() >= GOOD_PIECE);
        drop(s);
        if wake {
            self.data.notify_one();
        }
        true
    }

    /// The connection ended: what is pending is still delivered, then reads return 0.
    pub fn close(&self) {
        guard(&self.state).closed = true;
        self.data.notify_all();
    }

    /// The parser is gone: nothing more is wanted.
    pub fn abandon(&self) {
        guard(&self.state).abandoned = true;
        self.space.notify_all();
    }

    /// Prints where the time went since the last line, once every 16 MiB.
    fn maybe_report(&self) {
        let now = [
            self.stats.reading.load(Relaxed),
            self.stats.full.load(Relaxed),
            self.stats.idle.load(Relaxed),
            self.stats.growing.load(Relaxed),
            self.stats.reads.load(Relaxed),
            self.stats.bytes.load(Relaxed),
            self.stats.takes.load(Relaxed),
        ];
        let mut r = guard(&self.report);
        if now[5] < r.2 + (16 << 20) {
            return;
        }
        let wall = r.0.elapsed().as_nanos() as f64;
        let d = |i: usize| (now[i] - r.1[i]) as f64;
        let ms = |ns: f64| ns / 1e6;
        let mb = d(5) / 1e6;
        eprintln!(
            "[tessarum stats] {:.0} MB in {:.0} ms = {:.0} MB/s | pty thread: in read {:.0} ms, blocked on a full mailbox {:.0} ms, {:.0} reads of {:.0} B | parser: asleep {:.0} ms, waiting for a piece to grow {:.0} ms, busy {:.0} ms, {:.0} takes of {:.0} KB",
            mb,
            ms(wall),
            mb / (wall / 1e9),
            ms(d(0)),
            ms(d(1)),
            d(4),
            d(5) / d(4).max(1.0),
            ms(d(2)),
            ms(d(3)),
            ms(wall - d(2) - d(3)),
            d(6),
            d(5) / d(6).max(1.0) / 1e3,
        );
        *r = (Instant::now(), now, now[5]);
    }

    /// Copies pending bytes into `out`; blocks until there are some. 0 means the end.
    pub fn pop(&self, out: &mut [u8]) -> usize {
        loop {
            {
                let mut t = guard(&self.taken);
                if t.head < t.buf.len() {
                    let n = (t.buf.len() - t.head).min(out.len());
                    let head = t.head;
                    out[..n].copy_from_slice(&t.buf[head..head + n]);
                    t.head += n;
                    return n;
                }
            }
            // Nothing left of the last take: take everything pending in one move.
            let mut s = guard(&self.state);
            loop {
                if !s.buf.is_empty() {
                    // A burst is under way and the piece is small: let it grow a little.
                    if s.buf.len() < GOOD_PIECE && s.burst >= BURST && !s.closed {
                        let deadline = Instant::now() + GROW_WAIT;
                        s.growing = true;
                        let t = Instant::now();
                        loop {
                            let left = deadline.saturating_duration_since(Instant::now());
                            if left.is_zero() || s.buf.len() >= GOOD_PIECE || s.closed {
                                break;
                            }
                            s = match self.data.wait_timeout(s, left) {
                                Ok((g, _)) => g,
                                Err(p) => p.into_inner().0,
                            };
                        }
                        s.growing = false;
                        self.stats
                            .growing
                            .fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
                    }
                    self.stats.takes.fetch_add(1, Relaxed);
                    let mut t = guard(&self.taken);
                    t.buf.clear();
                    t.head = 0;
                    std::mem::swap(&mut t.buf, &mut s.buf);
                    drop(t);
                    drop(s);
                    self.space.notify_one();
                    break;
                }
                if s.closed {
                    return 0;
                }
                s.idle = true;
                let t = Instant::now();
                s = match self.data.wait(s) {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                s.idle = false;
                self.stats
                    .idle
                    .fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
            }
        }
    }
}

/// The connection as the parser sees it: reads come from the mailbox, everything else goes to
/// the real connection. File transfers read through this too, so they get the bytes in order.
pub struct Mailed {
    pub inner: Arc<dyn Transport>,
    pub mailbox: Arc<Mailbox>,
}

impl Transport for Mailed {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.mailbox.pop(buf);
        if self.mailbox.report_on {
            self.mailbox.maybe_report();
        }
        Ok(n)
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        self.inner.write_all(data)
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        self.inner.resize(cols, rows)
    }

    fn close(&self) {
        self.inner.close();
    }

    fn exit_code(&self) -> Option<u32> {
        self.inner.exit_code()
    }

    fn cwd(&self) -> Option<PathBuf> {
        self.inner.cwd()
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        self.inner.as_any()
    }
}

/// Starts the thread that reads `transport` into the mailbox.
pub fn start_reader(
    transport: Arc<dyn Transport>,
    mailbox: Arc<Mailbox>,
) -> io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("tessarum-pty".into())
        .spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let t = Instant::now();
                let got = transport.read(&mut buf);
                mailbox
                    .stats
                    .reading
                    .fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
                match got {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if !mailbox.push(&buf[..n]) {
                            break;
                        }
                    }
                }
            }
            mailbox.close();
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_come_out_in_order_and_the_end_is_seen() {
        let mb = Mailbox::new();
        let writer = {
            let mb = Arc::clone(&mb);
            std::thread::spawn(move || {
                for i in 0..2000u32 {
                    mb.push(&i.to_le_bytes());
                }
                mb.close();
            })
        };
        let mut got = Vec::new();
        let mut buf = [0u8; 1000];
        loop {
            let n = mb.pop(&mut buf);
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        writer.join().ok();
        let want: Vec<u8> = (0..2000u32).flat_map(u32::to_le_bytes).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn a_lone_small_write_is_not_held_back() {
        let mb = Mailbox::new();
        mb.push(b"x");
        let started = Instant::now();
        let mut buf = [0u8; 16];
        assert_eq!(mb.pop(&mut buf), 1);
        assert!(started.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn a_full_mailbox_lets_go_when_the_parser_is_gone() {
        let mb = Mailbox::new();
        let big = vec![0u8; MAX_PENDING + 10];
        assert!(mb.push(&big));
        let pusher = {
            let mb = Arc::clone(&mb);
            std::thread::spawn(move || mb.push(b"more"))
        };
        std::thread::sleep(Duration::from_millis(50));
        mb.abandon();
        assert!(!pusher.join().unwrap_or(true));
    }
}
