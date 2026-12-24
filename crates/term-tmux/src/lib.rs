//! tmux control mode: a window of tmux becomes a terminal of its own, not a picture of tmux.
//!
//! `tmux -CC` talks in lines instead of drawing a screen. Output of each pane arrives as
//! `%output %<pane> <text>` with control characters written as octal escapes; what to do with
//! the panes goes the other way as commands (`send-keys`, `refresh-client`). [`Control`] reads
//! that stream from any [`Transport`] (a local process or an SSH channel) and hands out one
//! [`Transport`] per tmux pane, so each pane can be an ordinary tab of the window.
//!
//! Closing the transport of the last pane lets go of tmux (it keeps running, detached).

#![cfg_attr(test, allow(clippy::expect_used))]

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use term_api::Transport;

/// The most that waits for a pane nobody reads, and the longest line of the stream. The far side
/// chooses how much it sends.
const MOST_WAITING: usize = 16 * 1024 * 1024;
/// The most lines of one reply: more than any screen or list of panes has.
const MOST_LINES: usize = 100_000;

/// What the next reply block from tmux belongs to; replies come in the order of the commands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reply {
    /// The list of pane ids.
    List,
    /// The text on a pane's screen, to fill it when it is first shown.
    Capture(String),
    /// Nothing to do with it.
    Ignore,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bytes waiting for one pane, and whether it has ended.
#[derive(Default)]
struct Queue {
    id: Mutex<Option<String>>,
    data: Mutex<(VecDeque<u8>, bool)>,
    ready: Condvar,
}

impl Queue {
    fn push(&self, bytes: &[u8]) {
        let mut data = lock(&self.data);
        data.0.extend(bytes);
        // The oldest goes first, as it would from the history.
        let over = data.0.len().saturating_sub(MOST_WAITING);
        data.0.drain(..over);
        drop(data);
        self.ready.notify_all();
    }

    fn end(&self) {
        lock(&self.data).1 = true;
        self.ready.notify_all();
    }
}

/// The tmux side of one connection.
pub struct Control {
    base: Arc<dyn Transport>,
    /// Commands are written one at a time, and in the order their replies are expected.
    commands: Mutex<VecDeque<Reply>>,
    write_order: Mutex<()>,
    panes: Mutex<HashMap<String, Arc<Queue>>>,
    /// The pane transport handed out before its tmux id was known.
    first: Mutex<Option<Arc<Queue>>>,
    fresh: Mutex<Vec<(String, Arc<Queue>)>>,
    open: Mutex<usize>,
    size: Mutex<(u16, u16)>,
}

impl Control {
    /// Starts reading the control stream of `base`, which must be running `tmux -CC`.
    pub fn start(base: Arc<dyn Transport>) -> Arc<Self> {
        let c = Arc::new(Self {
            base,
            commands: Mutex::new(VecDeque::new()),
            write_order: Mutex::new(()),
            panes: Mutex::new(HashMap::new()),
            first: Mutex::new(None),
            fresh: Mutex::new(Vec::new()),
            open: Mutex::new(0),
            size: Mutex::new((80, 24)),
        });
        let reader = Arc::clone(&c);
        let spawned = std::thread::Builder::new()
            .name("tessarum-tmux".into())
            .spawn(move || reader.read_loop());
        if let Err(e) = spawned {
            tracing::warn!(%e, "cannot read the tmux stream");
        }
        c.request_list();
        c
    }

    /// The transport for the first pane. It is ready at once; it gets its tmux pane when tmux
    /// has said which panes there are.
    pub fn first_pane(self: &Arc<Self>) -> Arc<dyn Transport> {
        let queue = Arc::new(Queue::default());
        *lock(&self.first) = Some(Arc::clone(&queue));
        *lock(&self.open) += 1;
        Arc::new(PaneTransport {
            control: Arc::clone(self),
            queue,
            closed: Mutex::new(false),
        })
    }

    /// Transports for panes that appeared since the last call, with their tmux ids.
    pub fn take_fresh(self: &Arc<Self>) -> Vec<(String, Arc<dyn Transport>)> {
        let fresh = std::mem::take(&mut *lock(&self.fresh));
        fresh
            .into_iter()
            .map(|(id, queue)| {
                *lock(&self.open) += 1;
                let t: Arc<dyn Transport> = Arc::new(PaneTransport {
                    control: Arc::clone(self),
                    queue,
                    closed: Mutex::new(false),
                });
                (id, t)
            })
            .collect()
    }

    fn send(&self, kind: Reply, command: &str) -> io::Result<()> {
        let _order = lock(&self.write_order);
        lock(&self.commands).push_back(kind);
        let mut line = command.as_bytes().to_vec();
        line.push(b'\n');
        self.base.write_all(&line)
    }

    fn request_list(&self) {
        // One question in flight is enough: its answer is the state after every change so far.
        if lock(&self.commands).back() == Some(&Reply::List) {
            return;
        }
        let _ = self.send(Reply::List, "list-panes -a -F \"#{pane_id}\"");
    }

    fn read_loop(&self) {
        let mut buf = vec![0u8; 16 * 1024];
        let mut line = Vec::new();
        let mut block: Option<(Reply, Vec<String>)> = None;
        loop {
            let n = match self.base.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            for &b in &buf[..n] {
                if b != b'\n' {
                    if line.len() < MOST_WAITING {
                        line.push(b);
                    }
                    continue;
                }
                let text = String::from_utf8_lossy(&line).into_owned();
                line.clear();
                if self.on_line(text.trim_end_matches('\r'), &mut block) {
                    self.end_all();
                    return;
                }
            }
        }
        self.end_all();
    }

    /// Handles one line of the stream. True when tmux has left.
    fn on_line(&self, line: &str, block: &mut Option<(Reply, Vec<String>)>) -> bool {
        // The stream may open with the sequence that switches a terminal into control mode.
        let line = line.rsplit("\x1bP1000p").next().unwrap_or(line);
        if let Some((kind, lines)) = block {
            if line.starts_with("%end") || line.starts_with("%error") {
                let done = std::mem::take(lines);
                let kind = kind.clone();
                *block = None;
                self.on_reply(&kind, line.starts_with("%end"), done);
            } else if lines.len() < MOST_LINES {
                lines.push(line.to_string());
            }
            return false;
        }
        let Some(rest) = line.strip_prefix('%') else {
            return false;
        };
        let (name, args) = rest.split_once(' ').unwrap_or((rest, ""));
        match name {
            "begin" => {
                let kind = lock(&self.commands).pop_front().unwrap_or(Reply::Ignore);
                *block = Some((kind, Vec::new()));
            }
            "output" => {
                if let Some((pane, data)) = args.split_once(' ') {
                    let queue = lock(&self.panes).get(pane).cloned();
                    if let Some(q) = queue {
                        q.push(&unescape(data));
                    }
                }
            }
            "window-add"
            | "window-close"
            | "unlinked-window-add"
            | "unlinked-window-close"
            | "layout-change"
            | "session-window-changed"
            | "sessions-changed" => {
                self.request_list();
            }
            "exit" => return true,
            _ => {}
        }
        false
    }

    fn on_reply(&self, kind: &Reply, ok: bool, lines: Vec<String>) {
        match kind {
            Reply::List if ok => self.on_list(lines),
            Reply::Capture(id) if ok => {
                let queue = lock(&self.panes).get(id).cloned();
                if let Some(q) = queue {
                    let mut screen = b"\x1b[2J\x1b[H".to_vec();
                    screen.extend_from_slice(lines.join("\r\n").as_bytes());
                    q.push(&screen);
                }
            }
            _ => {}
        }
    }

    fn on_list(&self, lines: Vec<String>) {
        let ids: Vec<String> = lines
            .into_iter()
            .map(|l| l.trim().to_string())
            .filter(|l| l.starts_with('%'))
            .collect();
        let mut new = Vec::new();
        {
            let mut panes = lock(&self.panes);
            for id in &ids {
                if panes.contains_key(id) {
                    continue;
                }
                let first = lock(&self.first).take();
                let queue = match first {
                    Some(q) => q,
                    None => {
                        let q = Arc::new(Queue::default());
                        lock(&self.fresh).push((id.clone(), Arc::clone(&q)));
                        q
                    }
                };
                *lock(&queue.id) = Some(id.clone());
                panes.insert(id.clone(), queue);
                new.push(id.clone());
            }
            // A pane that is no longer listed has ended.
            panes.retain(|id, q| {
                let alive = ids.contains(id);
                if !alive {
                    q.end();
                }
                alive
            });
        }
        for id in new {
            let _ = self.send(
                Reply::Capture(id.clone()),
                &format!("capture-pane -p -e -J -t {id}"),
            );
        }
    }

    fn end_all(&self) {
        for q in lock(&self.panes).values() {
            q.end();
        }
        if let Some(q) = lock(&self.first).as_ref() {
            q.end();
        }
        for (_, q) in lock(&self.fresh).iter() {
            q.end();
        }
    }

    fn pane_closed(&self) {
        let mut open = lock(&self.open);
        *open = open.saturating_sub(1);
        if *open == 0 {
            self.base.close();
        }
    }
}

/// Reads the octal escapes of `%output`: `\ooo` is one byte, everything else stands for itself.
fn unescape(text: &str) -> Vec<u8> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && b[i + 1..i + 4].iter().all(|d| (b'0'..=b'7').contains(d))
        {
            let v = (u32::from(b[i + 1] - b'0') << 6)
                | (u32::from(b[i + 2] - b'0') << 3)
                | u32::from(b[i + 3] - b'0');
            out.push((v & 0xff) as u8);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// One tmux pane as a transport.
struct PaneTransport {
    control: Arc<Control>,
    queue: Arc<Queue>,
    closed: Mutex<bool>,
}

impl Transport for PaneTransport {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut guard = lock(&self.queue.data);
        loop {
            if !guard.0.is_empty() {
                let n = buf.len().min(guard.0.len());
                for (slot, byte) in buf.iter_mut().zip(guard.0.drain(..n)) {
                    *slot = byte;
                }
                return Ok(n);
            }
            if guard.1 {
                return Ok(0);
            }
            guard = self
                .queue
                .ready
                .wait(guard)
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        let id = lock(&self.queue.id).clone().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotConnected,
                "the tmux pane is not ready yet",
            )
        })?;
        for chunk in data.chunks(200) {
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
            self.control.send(
                Reply::Ignore,
                &format!("send-keys -t {id} -H {}", hex.join(" ")),
            )?;
        }
        Ok(())
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let changed = {
            let mut size = lock(&self.control.size);
            let changed = *size != (cols, rows);
            *size = (cols, rows);
            changed
        };
        if changed {
            self.control
                .send(Reply::Ignore, &format!("refresh-client -C {cols}x{rows}"))?;
        }
        Ok(())
    }

    fn close(&self) {
        let mut closed = lock(&self.closed);
        if *closed {
            return;
        }
        *closed = true;
        self.queue.end();
        self.control.pane_closed();
    }
}

impl Drop for PaneTransport {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests;
