//! tmux control mode: a window of tmux becomes a terminal of its own, not a picture of tmux.
//!
//! `tmux -CC` talks in lines instead of drawing a screen. Output of each pane arrives as
//! `%output %<pane> <text>` with control characters written as octal escapes; what to do with
//! the panes goes the other way as commands (`send-keys`, `refresh-client`). [`Control`] reads
//! that stream from any [`Transport`] (a local process or an SSH channel) and hands out one
//! [`Transport`] per tmux pane, so each pane can be an ordinary tab of the window.
//!
//! Closing the transport of the last pane lets go of tmux (it keeps running, detached).
//!
//! [`Control::when_asked`] is for a connection that may turn out to run tmux: until it switches
//! into control mode, what comes and what is typed pass straight through, so a password prompt
//! works and a server without tmux gives an ordinary shell.

#![cfg_attr(test, allow(clippy::expect_used))]

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use term_api::Transport;

/// The most that waits for a pane nobody reads, and the longest line of the stream. The far side
/// chooses how much it sends.
const MOST_WAITING: usize = 16 * 1024 * 1024;
/// The most lines of one reply: more than any screen or list of panes has.
const MOST_LINES: usize = 100_000;

/// What tmux writes as it switches a terminal into control mode.
const CONTROL_MODE: &[u8] = b"\x1bP1000p";
/// What a shell that marks its commands writes before a prompt.
const PROMPT_MARK: &[u8] = b"\x1b]133;A";
/// How much of a session kept on a server is brought back above its screen.
const HISTORY: usize = 5000;

fn holds(data: &[u8], what: &[u8]) -> bool {
    data.windows(what.len()).any(|w| w == what)
}

/// What the next reply block from tmux belongs to; replies come in the order of the commands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reply {
    /// The list of pane ids.
    List,
    /// The text on a pane's screen, to fill it when it is first shown.
    Capture(String),
    /// Where the cursor stands in a pane, asked after its text was brought back.
    Cursor(String),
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
    /// Nothing has switched to control mode: bytes pass through as they are.
    plain: AtomicBool,
    /// Made by [`Control::when_asked`].
    hybrid: bool,
    /// What was typed after the switch and before tmux said which pane it is for.
    typed: Mutex<Vec<u8>>,
    /// Output of panes tmux has not listed yet, in a hybrid connection.
    early: Mutex<HashMap<String, Vec<u8>>>,
    /// Panes that have written a prompt mark: their screen is being drawn as it happens.
    marked: Mutex<HashSet<String>>,
    /// Panes whose kept text was painted, so the cursor is to be put where tmux has it.
    painted: Mutex<HashSet<String>>,
}

impl Control {
    /// Starts reading the control stream of `base`, which must be running `tmux -CC`.
    pub fn start(base: Arc<dyn Transport>) -> Arc<Self> {
        let c = Self::new(base, false);
        c.request_list();
        c
    }

    /// Like [`Control::start`] for a connection that may or may not go into control mode: until
    /// it does, it is an ordinary terminal. For good once a shell marking its commands is seen.
    pub fn when_asked(base: Arc<dyn Transport>) -> Arc<Self> {
        Self::new(base, true)
    }

    fn new(base: Arc<dyn Transport>, hybrid: bool) -> Arc<Self> {
        let c = Arc::new(Self {
            plain: AtomicBool::new(hybrid),
            hybrid,
            typed: Mutex::new(Vec::new()),
            early: Mutex::new(HashMap::new()),
            marked: Mutex::new(HashSet::new()),
            painted: Mutex::new(HashSet::new()),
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

    fn send_keys(&self, id: &str, data: &[u8]) -> io::Result<()> {
        for chunk in data.chunks(200) {
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
            self.send(
                Reply::Ignore,
                &format!("send-keys -t {id} -H {}", hex.join(" ")),
            )?;
        }
        Ok(())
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
        // The start of a switch to control mode that a read ended in.
        let mut held: Vec<u8> = Vec::new();
        let mut may_switch = true;
        loop {
            let n = match self.base.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let mut data = std::mem::take(&mut held);
            data.extend_from_slice(&buf[..n]);
            let mut from = 0;
            if self.plain.load(Ordering::SeqCst) {
                let at = may_switch
                    .then(|| {
                        data.windows(CONTROL_MODE.len())
                            .position(|w| w == CONTROL_MODE)
                    })
                    .flatten();
                match at {
                    Some(at) => {
                        self.pass(&data[..at]);
                        self.switch();
                        from = at + CONTROL_MODE.len();
                    }
                    None => {
                        let half = (1..CONTROL_MODE.len())
                            .rev()
                            .find(|&k| may_switch && data.ends_with(&CONTROL_MODE[..k]))
                            .unwrap_or(0);
                        held = data.split_off(data.len() - half);
                        self.pass(&data);
                        if holds(&data, PROMPT_MARK) {
                            // A shell of its own: nothing it prints is taken for tmux now.
                            may_switch = false;
                        }
                        continue;
                    }
                }
            }
            for &b in &data[from..] {
                if b != b'\n' {
                    if line.len() < MOST_WAITING {
                        line.push(b);
                    }
                    continue;
                }
                let text = String::from_utf8_lossy(&line).into_owned();
                line.clear();
                if self.on_line(text.trim_end_matches('\r'), &mut block) {
                    // The connection may still be saying how it ended.
                    while matches!(self.base.read(&mut buf), Ok(n) if n > 0) {}
                    self.end_all();
                    return;
                }
            }
        }
        self.end_all();
    }

    /// Bytes of a connection that is still an ordinary terminal.
    fn pass(&self, data: &[u8]) {
        if let Some(q) = lock(&self.first).as_ref()
            && !data.is_empty()
        {
            q.push(data);
        }
    }

    fn switch(&self) {
        self.plain.store(false, Ordering::SeqCst);
        self.request_list();
        let (cols, rows) = *lock(&self.size);
        let _ = self.send(Reply::Ignore, &format!("refresh-client -C {cols}x{rows}"));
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
                    let data = unescape(data);
                    let queue = lock(&self.panes).get(pane).cloned();
                    if self.hybrid && holds(&data, PROMPT_MARK) {
                        lock(&self.marked).insert(pane.to_string());
                    }
                    if let Some(q) = queue {
                        q.push(&data);
                    } else if self.hybrid {
                        let mut early = lock(&self.early);
                        let waiting = early.entry(pane.to_string()).or_default();
                        if waiting.len() < MOST_WAITING {
                            waiting.extend_from_slice(&data);
                        }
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
                // A new session is already on screen with its marks, and painting over it would
                // lose where they were; a blank one has nothing to bring back.
                let drawn = self.hybrid
                    && (lock(&self.marked).contains(id)
                        || lines.iter().all(|l| l.trim().is_empty()));
                if let Some(q) = queue
                    && !drawn
                {
                    if self.hybrid {
                        lock(&self.painted).insert(id.clone());
                    }
                    let mut screen = b"\x1b[2J\x1b[H".to_vec();
                    screen.extend_from_slice(lines.join("\r\n").as_bytes());
                    q.push(&screen);
                }
            }
            Reply::Cursor(id) if ok && lock(&self.painted).remove(id) => {
                let at = lines.first().and_then(|l| {
                    let (x, y) = l.trim().split_once(' ')?;
                    Some((x.parse::<u32>().ok()?, y.parse::<u32>().ok()?))
                });
                let queue = lock(&self.panes).get(id).cloned();
                if let (Some((x, y)), Some(q)) = (at, queue) {
                    q.push(format!("\x1b[{};{}H", y + 1, x + 1).as_bytes());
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
                if let Some(early) = lock(&self.early).remove(id)
                    && holds(&early, PROMPT_MARK)
                {
                    queue.push(&early);
                }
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
        let back = if self.hybrid {
            format!(" -S -{HISTORY}")
        } else {
            String::new()
        };
        for id in new {
            let _ = self.send(
                Reply::Capture(id.clone()),
                &format!("capture-pane -p -e -J{back} -t {id}"),
            );
            if self.hybrid {
                let _ = self.send(
                    Reply::Cursor(id.clone()),
                    &format!("display-message -p -t {id} '#{{cursor_x}} #{{cursor_y}}'"),
                );
                let typed = std::mem::take(&mut *lock(&self.typed));
                let _ = self.send_keys(&id, &typed);
            }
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
        if self.control.plain.load(Ordering::SeqCst) {
            return self.control.base.write_all(data);
        }
        let id = lock(&self.queue.id).clone();
        match id {
            Some(id) => self.control.send_keys(&id, data),
            // Kept until tmux has said which pane this is.
            None if self.control.hybrid => {
                lock(&self.control.typed).extend_from_slice(data);
                Ok(())
            }
            None => Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the tmux pane is not ready yet",
            )),
        }
    }

    // The files, readings and exit status of the connection the pane lives in.
    fn exit_code(&self) -> Option<u32> {
        self.control.base.exit_code()
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        self.control.base.as_any()
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let changed = {
            let mut size = lock(&self.control.size);
            let changed = *size != (cols, rows);
            *size = (cols, rows);
            changed
        };
        if self.control.hybrid {
            self.control.base.resize(cols, rows)?;
        }
        if changed && !self.control.plain.load(Ordering::SeqCst) {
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
