//! Reading asciicast v2 recordings back: the timeline, its text for searching, and a transport
//! that plays it into the emulator.

use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use term_api::Transport;

/// Larger recordings are not read.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Longest sleep of the playing thread at once.
const NAP: f64 = 2.0;
/// Seconds one press of an arrow moves.
const STEP: f64 = 5.0;
/// Clears the screen and the history before playing from the start again.
const RESET: &[u8] = b"\x1bc\x1b[3J";

/// A recording: its header and what was printed, with long pauses cut short.
#[derive(Debug, Default)]
pub struct Cast {
    pub cols: u16,
    pub rows: u16,
    pub title: String,
    /// Seconds since 1970 of its start, 0 when the file does not say.
    pub timestamp: u64,
    /// Seconds from the start of playing, and the bytes printed then.
    pub events: Vec<(f64, String)>,
}

impl Cast {
    /// `longest_pause` is in seconds.
    pub fn read(path: &Path, longest_pause: f64) -> io::Result<Self> {
        if std::fs::metadata(path)?.len() > MAX_BYTES {
            return Err(io::Error::other("the recording is too large"));
        }
        let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
        Self::parse(&text, longest_pause)
            .ok_or_else(|| io::Error::other("not an asciicast v2 recording"))
    }

    /// Lines that cannot be read, such as one cut off by a crash, are skipped.
    pub fn parse(text: &str, longest_pause: f64) -> Option<Self> {
        let mut lines = text.lines();
        let head: serde_json::Value = serde_json::from_str(lines.next()?).ok()?;
        if head.get("version")?.as_u64()? != 2 {
            return None;
        }
        let number = |key: &str| head.get(key).and_then(serde_json::Value::as_u64);
        let mut cast = Cast {
            cols: number("width")
                .and_then(|n| n.try_into().ok())
                .unwrap_or(80),
            rows: number("height")
                .and_then(|n| n.try_into().ok())
                .unwrap_or(24),
            title: head
                .get("title")
                .and_then(|t| t.as_str())
                .unwrap_or_default()
                .to_string(),
            timestamp: number("timestamp").unwrap_or(0),
            events: Vec::new(),
        };
        let (mut before, mut at) = (0.0_f64, 0.0_f64);
        for line in lines {
            let Ok((time, kind, data)) = serde_json::from_str::<(f64, String, String)>(line) else {
                continue;
            };
            at += (time - before).clamp(0.0, longest_pause.max(0.1));
            before = time;
            if kind == "o" {
                cast.events.push((at, data));
            }
        }
        Some(cast)
    }

    /// The length of playing it, in seconds.
    pub fn duration(&self) -> f64 {
        self.events.last().map_or(0.0, |e| e.0)
    }

    /// What was printed as lines of plain text, each with the time it was begun. What full-screen
    /// programs drew (editors, monitors) is left out: it is not lines.
    pub fn lines(&self) -> Vec<(f64, String)> {
        let mut plain = Plain::default();
        for (time, data) in &self.events {
            plain.feed(*time, data);
        }
        plain.end_line();
        plain.lines
    }
}

/// Just enough of a terminal to turn output into lines.
#[derive(Default)]
struct Plain {
    lines: Vec<(f64, String)>,
    line: Vec<char>,
    column: usize,
    since: f64,
    state: Escape,
    args: String,
    full_screen: bool,
}

#[derive(Default, Clone, Copy)]
enum Escape {
    #[default]
    Text,
    Start,
    /// A control sequence: parameters, then one final letter.
    Control,
    /// A string such as a window title, up to BEL or `ESC \`.
    String,
    StringEnd,
    /// One more byte that belongs to the sequence.
    Skip,
}

impl Plain {
    fn end_line(&mut self) {
        let line: String = std::mem::take(&mut self.line).into_iter().collect();
        if !line.trim().is_empty() {
            self.lines.push((self.since, line.trim_end().to_string()));
        }
        self.column = 0;
    }

    fn put(&mut self, time: f64, c: char) {
        if self.full_screen {
            return;
        }
        if self.line.is_empty() {
            self.since = time;
        }
        // A runaway line without an end is cut into pieces.
        if self.column >= 4000 {
            self.end_line();
            self.since = time;
        }
        if self.column < self.line.len() {
            self.line[self.column] = c;
        } else {
            self.line.resize(self.column, ' ');
            self.line.push(c);
        }
        self.column += 1;
    }

    fn feed(&mut self, time: f64, data: &str) {
        for c in data.chars() {
            match self.state {
                Escape::Text => match c {
                    '\x1b' => self.state = Escape::Start,
                    '\n' => self.end_line(),
                    '\r' => self.column = 0,
                    '\x08' => self.column = self.column.saturating_sub(1),
                    '\t' => {
                        for _ in 0..8 - self.column % 8 {
                            self.put(time, ' ');
                        }
                    }
                    c if c.is_control() => {}
                    c => self.put(time, c),
                },
                Escape::Start => {
                    self.args.clear();
                    self.state = match c {
                        '[' => Escape::Control,
                        ']' | 'P' | '_' | '^' => Escape::String,
                        '(' | ')' | '#' => Escape::Skip,
                        _ => Escape::Text,
                    };
                }
                Escape::Control if ('\x40'..='\x7e').contains(&c) => {
                    self.control(c);
                    self.state = Escape::Text;
                }
                Escape::Control => {
                    if self.args.len() < 32 {
                        self.args.push(c);
                    }
                }
                Escape::String => match c {
                    '\x07' => self.state = Escape::Text,
                    '\x1b' => self.state = Escape::StringEnd,
                    _ => {}
                },
                Escape::StringEnd | Escape::Skip => self.state = Escape::Text,
            }
        }
    }

    fn control(&mut self, last: char) {
        let n = self.args.parse::<usize>().unwrap_or(0);
        match last {
            'h' | 'l' if matches!(self.args.as_str(), "?1049" | "?1047" | "?47") => {
                self.end_line();
                self.full_screen = last == 'h';
            }
            'K' if n == 0 => self.line.truncate(self.column),
            'C' => self.column = (self.column + n.max(1)).min(4000),
            'D' => self.column = self.column.saturating_sub(n.max(1)),
            'G' => self.column = n.saturating_sub(1).min(4000),
            'P' if self.column < self.line.len() => {
                let end = (self.column + n.max(1)).min(self.line.len());
                self.line.drain(self.column..end);
            }
            // The cursor was put somewhere else: what follows is another line.
            'H' | 'J' => self.end_line(),
            _ => {}
        }
    }
}

struct State {
    /// Seconds of the recording reached when playing was last started, paused or moved.
    base: f64,
    since: Instant,
    speed: f64,
    playing: bool,
    /// The first event not yet handed out.
    next: usize,
    out: VecDeque<u8>,
    closed: bool,
}

/// Plays a recording: the far side of a terminal that only shows it.
pub struct Replay {
    cast: Arc<Cast>,
    state: Mutex<State>,
    changed: Condvar,
}

impl Replay {
    /// Starts playing from `from` seconds.
    pub fn new(cast: Arc<Cast>, from: f64) -> Self {
        let replay = Replay {
            cast,
            state: Mutex::new(State {
                base: 0.0,
                since: Instant::now(),
                speed: 1.0,
                playing: true,
                next: 0,
                out: VecDeque::new(),
                closed: false,
            }),
            changed: Condvar::new(),
        };
        if from > 0.0 {
            replay.seek(from);
        }
        replay
    }

    pub fn cast(&self) -> &Cast {
        &self.cast
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self, s: &State) -> f64 {
        let passed = if s.playing {
            s.since.elapsed().as_secs_f64() * s.speed
        } else {
            0.0
        };
        (s.base + passed).min(self.cast.duration())
    }

    /// Where playing is, in seconds.
    pub fn position(&self) -> f64 {
        self.now(&self.state())
    }

    /// Whether it is going: not paused and not at the end.
    pub fn playing(&self) -> bool {
        let s = self.state();
        s.playing && (s.next < self.cast.events.len() || !s.out.is_empty())
    }

    pub fn speed(&self) -> f64 {
        self.state().speed
    }

    fn set(&self, change: impl FnOnce(&mut State, f64)) {
        let mut s = self.state();
        let at = self.now(&s);
        change(&mut s, at);
        self.changed.notify_all();
    }

    pub fn set_speed(&self, speed: f64) {
        self.set(|s, at| {
            (s.base, s.since, s.speed) = (at, Instant::now(), speed.clamp(0.25, 64.0));
        });
    }

    /// Pauses or goes on; at the end it starts over.
    pub fn toggle(&self) {
        if !self.playing() && self.position() >= self.cast.duration() {
            self.seek(0.0);
            self.set(|s, _| (s.playing, s.since) = (true, Instant::now()));
            return;
        }
        self.set(|s, at| {
            s.playing = !s.playing;
            (s.base, s.since) = (at, Instant::now());
        });
    }

    /// Moves to `to` seconds. Going back draws everything again from the start.
    pub fn seek(&self, to: f64) {
        let to = to.clamp(0.0, self.cast.duration());
        self.set(|s, _| {
            let reached = self.cast.events.partition_point(|e| e.0 <= to);
            if reached < s.next {
                s.next = 0;
                s.out.clear();
                s.out.extend(RESET);
            }
            for (_, data) in &self.cast.events[s.next..reached] {
                s.out.extend(data.as_bytes());
            }
            s.next = reached;
            (s.base, s.since) = (to, Instant::now());
        });
    }
}

impl Transport for Replay {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut s = self.state();
        loop {
            if s.closed {
                return Ok(0);
            }
            if !s.out.is_empty() {
                let n = buf.len().min(s.out.len());
                for (to, byte) in buf.iter_mut().zip(s.out.drain(..n)) {
                    *to = byte;
                }
                return Ok(n);
            }
            let due = s.playing.then(|| self.cast.events.get(s.next)).flatten();
            let Some((time, data)) = due else {
                // Paused or at the end: wait to be told something.
                s = self.changed.wait(s).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let wait = (time - self.now(&s)) / s.speed;
            if wait <= 0.000_5 {
                s.out.extend(data.as_bytes());
                s.next += 1;
                continue;
            }
            s = self
                .changed
                .wait_timeout(s, Duration::from_secs_f64(wait.min(NAP)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Keys steer the playing: space pauses, the arrows move. Answers of the emulator to what
    /// was recorded go nowhere.
    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        match data {
            b" " => self.toggle(),
            b"\x1b[D" | b"\x1bOD" => self.seek(self.position() - STEP),
            b"\x1b[C" | b"\x1bOC" => self.seek(self.position() + STEP),
            _ => {}
        }
        Ok(())
    }

    fn resize(&self, _cols: u16, _rows: u16) -> io::Result<()> {
        Ok(())
    }

    fn close(&self) {
        self.state().closed = true;
        self.changed.notify_all();
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    const CAST: &str = "{\"version\":2,\"width\":80,\"height\":24,\"title\":\"web\"}\n\
        [0.5,\"o\",\"$ \"]\n\
        [1.0,\"o\",\"lx\\b \\bs\\r\\n\\u001b[32mfile\\u001b[0m\\r\\n\"]\n\
        [100.0,\"o\",\"\\u001b[?1049hjunk\\u001b[?1049l\\u001b]0;t\\u0007done\\r\\n\"]\n\
        [101.0,\"r\",\"10x10\"]\n\
        [101.5,\"o\"";

    #[test]
    fn a_recording_is_read_with_pauses_cut_and_broken_lines_skipped() {
        let cast = Cast::parse(CAST, 2.0).expect("cast");
        assert_eq!((cast.cols, cast.events.len()), (80, 3));
        assert!((cast.duration() - 3.0).abs() < 1e-9);
        let lines: Vec<String> = cast.lines().into_iter().map(|l| l.1).collect();
        assert_eq!(lines, ["$ ls", "file", "done"]);
        assert!(Cast::parse("{\"version\":1}", 2.0).is_none());
    }

    #[test]
    fn playing_moves_both_ways_and_keys_steer_it() {
        let replay = Replay::new(Arc::new(Cast::parse(CAST, 2.0).expect("cast")), 0.0);
        replay.write_all(b" ").expect("pause");
        assert!(!replay.playing());
        replay.seek(1.0);
        let mut buf = [0; 256];
        let n = replay.read(&mut buf).expect("read");
        assert!(buf[..n].starts_with(b"$ lx"));
        replay.seek(0.6);
        let n = replay.read(&mut buf).expect("read");
        assert_eq!(&buf[..n], b"\x1bc\x1b[3J$ ");
        replay.write_all(b"\x1b[C").expect("forward");
        assert!((replay.position() - 3.0).abs() < 1e-9);
        replay.close();
        replay.seek(0.0);
        assert_eq!(replay.read(&mut buf).expect("read"), 0);
    }
}
