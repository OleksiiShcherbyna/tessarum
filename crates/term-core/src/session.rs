//! A running program on a PTY, its emulator and its event stream.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::{CursorShape as AShape, Processor};
use term_api::Transport;
use term_zmodem::{Detector, Direction, Progress, Wire};

use crate::error::{Error, Result};
use crate::local::{LocalConfig, LocalPty};
use crate::palette::{Palette, Rgb};
use crate::snapshot::{Attrs, Cell, Cursor, CursorShape, Modes, Snapshot, Underline};

/// What to run and how big the screen is.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// Program to run. `None`: `$SHELL`, or `/bin/sh` (`%COMSPEC%` on Windows).
    pub program: Option<String>,
    /// Arguments.
    pub args: Vec<String>,
    /// Working directory. `None`: inherit.
    pub cwd: Option<std::path::PathBuf>,
    /// Extra environment variables.
    pub env: Vec<(String, String)>,
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
    /// Scrollback lines kept.
    pub scrollback: usize,
    /// Colors.
    pub palette: Palette,
    /// Where files sent by the far side with ZMODEM are saved. `None` turns the feature off.
    pub zmodem_dir: Option<std::path::PathBuf>,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            program: None,
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            cols: 80,
            rows: 24,
            scrollback: 100_000,
            palette: Palette::default(),
            zmodem_dir: None,
        }
    }
}

/// Something the UI should react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// The screen changed: draw again. Several are folded into one when the UI is slow.
    Wakeup,
    /// The program set the window title (control characters removed).
    Title(String),
    /// The bell rang.
    Bell,
    /// The program ended; the exit code if known.
    Exited(Option<u32>),
    /// A ZMODEM transfer began, ended or needs files.
    Zmodem(ZmodemEvent),
    /// The program reported progress (OSC 9;4).
    Progress(crate::progress::Progress),
    /// The program asked for a notification (OSC 9 or 777).
    Notify(crate::notify::Note),
    /// A command ended (shell integration): the exit code when the shell said it, and how long
    /// the command ran.
    CommandDone {
        /// The exit code, if the shell reported one.
        code: Option<i32>,
        /// Time from the start of its output to its end.
        took: std::time::Duration,
    },
}

/// The stages of a ZMODEM transfer, for a notice on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZmodemEvent {
    /// Files are arriving; progress is in [`Session::zmodem_progress`].
    Receiving,
    /// The far side waits for files: answer with [`Session::zmodem_send`] or
    /// [`Session::zmodem_cancel`].
    SendWanted,
    /// Files are going out.
    Sending,
    /// The transfer ended: what happened, in a sentence.
    Finished(String),
}

/// The transport as a ZMODEM wire.
struct TransportWire(Arc<dyn Transport>);

impl Wire for TransportWire {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }

    fn write_all(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.0.write_all(data)
    }
}

impl term_trzsz::Wire for TransportWire {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }

    fn write_all(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.0.write_all(data)
    }
}

/// What the UI hands the reader thread while a transfer waits for files.
enum SendAnswer {
    Files(Vec<std::path::PathBuf>),
    Cancel,
}

/// How long a transfer waits for the user to pick files before it gives up.
const SEND_WAIT: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Clone)]
struct Listener {
    transport: Arc<dyn Transport>,
    events: SyncSender<SessionEvent>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        // Called with the emulator locked: never block here.
        match event {
            Event::PtyWrite(text) => {
                let _ = self.transport.write_all(text.as_bytes());
            }
            Event::Wakeup => {
                let _ = self.events.try_send(SessionEvent::Wakeup);
            }
            Event::Bell => {
                let _ = self.events.try_send(SessionEvent::Bell);
            }
            Event::Title(t) => {
                let clean: String = t.chars().filter(|c| !c.is_control()).collect();
                let _ = self.events.try_send(SessionEvent::Title(clean));
            }
            // Untrusted output must not read or write the clipboard, or ask about colors/size.
            other => tracing::debug!(?other, "terminal event ignored"),
        }
    }
}

struct Size {
    cols: usize,
    rows: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// The most matches [`Session::search`] returns.
pub const MAX_MATCHES: usize = 10_000;

/// How [`Session::search_with`] reads the query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchOptions {
    /// Upper and lower case differ.
    pub case_sensitive: bool,
    /// Only whole words match.
    pub whole_word: bool,
    /// The query is a regular expression.
    pub regex: bool,
}

/// A place where search text was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    /// Line: 0 is the top of the live screen, history is negative.
    pub line: i32,
    /// First column.
    pub start_col: usize,
    /// Last column (inclusive).
    pub end_col: usize,
}

/// Runs one ZMODEM transfer on the reader thread, which owns the connection's input. Returns true
/// when the connection ended during it.
fn run_zmodem(
    transport: &Arc<dyn Transport>,
    found: &term_zmodem::Found,
    dir: &std::path::Path,
    slot: &Mutex<Option<Arc<Progress>>>,
    answers: &Receiver<SendAnswer>,
    events: &SyncSender<SessionEvent>,
) -> bool {
    let progress = Progress::new();
    if let Ok(mut s) = slot.lock() {
        *s = Some(Arc::clone(&progress));
    }
    // Answers left from an earlier transfer must not count.
    while answers.try_recv().is_ok() {}
    let mut wire = TransportWire(Arc::clone(transport));
    let result = match found.direction {
        Direction::Receive => {
            let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::Receiving));
            term_zmodem::receive(&mut wire, &found.transfer, dir, &progress).map(
                |saved| match saved.as_slice() {
                    [] => "Nothing was received".to_string(),
                    [one] => format!("Received {}", one.display()),
                    many => format!("Received {} files into {}", many.len(), dir.display()),
                },
            )
        }
        Direction::Send => {
            let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::SendWanted));
            match answers.recv_timeout(SEND_WAIT) {
                Ok(SendAnswer::Files(files)) if !files.is_empty() => {
                    let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::Sending));
                    term_zmodem::send(&mut wire, &found.transfer, &files, &progress)
                        .map(|()| format!("Sent {} file(s)", files.len()))
                }
                Err(RecvTimeoutError::Disconnected) => Err(term_zmodem::Error::Disconnected),
                _ => {
                    // Tell the far side to give up: a run of CAN bytes ends its wait.
                    let _ = transport.write_all(&[0x18; 10]);
                    Err(term_zmodem::Error::Cancelled)
                }
            }
        }
    };
    if let Ok(mut s) = slot.lock() {
        *s = None;
    }
    let ended = matches!(result, Err(term_zmodem::Error::Disconnected));
    let text = match result {
        Ok(text) => text,
        Err(e) => format!("Transfer stopped: {e}"),
    };
    let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::Finished(text)));
    ended
}

/// Runs one trz/tsz transfer on the reader thread, like [`run_zmodem`]. Returns true when the
/// connection ended during it.
fn run_trzsz(
    transport: &Arc<dyn Transport>,
    found: &term_trzsz::Found,
    dir: &std::path::Path,
    slot: &Mutex<Option<Arc<Progress>>>,
    answers: &Receiver<SendAnswer>,
    events: &SyncSender<SessionEvent>,
) -> bool {
    let progress = Progress::new();
    if let Ok(mut s) = slot.lock() {
        *s = Some(Arc::clone(&progress));
    }
    while answers.try_recv().is_ok() {}
    let mut wire = TransportWire(Arc::clone(transport));
    let result = if found.directory {
        // Say so to the far side, which then explains it on its own screen.
        let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::Receiving));
        term_trzsz::send(&mut wire, &found.transfer, &[], &progress)
            .map(|()| "Directories are not supported".to_string())
    } else {
        match found.direction {
            term_trzsz::Direction::Receive => {
                let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::Receiving));
                term_trzsz::receive(&mut wire, &found.transfer, dir, &progress).map(|saved| {
                    match saved.as_slice() {
                        [] => "Nothing was received".to_string(),
                        [one] => format!("Received {}", one.display()),
                        many => format!("Received {} files into {}", many.len(), dir.display()),
                    }
                })
            }
            term_trzsz::Direction::Send => {
                let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::SendWanted));
                match answers.recv_timeout(SEND_WAIT) {
                    Ok(SendAnswer::Files(files)) if !files.is_empty() => {
                        let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::Sending));
                        term_trzsz::send(&mut wire, &found.transfer, &files, &progress)
                            .map(|()| format!("Sent {} file(s)", files.len()))
                    }
                    Err(RecvTimeoutError::Disconnected) => Err(term_trzsz::Error::Disconnected),
                    _ => {
                        // Tell the far side we give up: it reads this as a stop.
                        let _ = transport.write_all(b"#fail:eJxzTs7PLQAADeQDJg==\n");
                        Err(term_trzsz::Error::Cancelled)
                    }
                }
            }
        }
    };
    if let Ok(mut s) = slot.lock() {
        *s = None;
    }
    let ended = matches!(result, Err(term_trzsz::Error::Disconnected));
    let text = match result {
        Ok(text) => text,
        Err(e) => format!("Transfer stopped: {e}"),
    };
    let _ = events.send(SessionEvent::Zmodem(ZmodemEvent::Finished(text)));
    ended
}

/// A terminal session. Dropping it closes the connection (kills a local process).
pub struct Session {
    term: Arc<Mutex<Term<Listener>>>,
    transport: Arc<dyn Transport>,
    events: Mutex<Receiver<SessionEvent>>,
    palette: Mutex<Palette>,
    reader: Option<JoinHandle<()>>,
    zmodem: Arc<Mutex<Option<Arc<Progress>>>>,
    answers: std::sync::mpsc::Sender<SendAnswer>,
    keep_scrollback: Arc<std::sync::atomic::AtomicBool>,
    /// The commands seen through shell integration marks.
    log: Arc<Mutex<crate::shell::Log>>,
    /// The recording in progress, if any.
    recorder: Arc<Mutex<Option<crate::record::Recorder>>>,
    /// The pictures shown in this terminal.
    images: Arc<Mutex<crate::graphics::Registry>>,
    /// Pixels per cell, width in the high half and height in the low half.
    cell_px: Arc<std::sync::atomic::AtomicU32>,
}

/// Handles one picture sequence: stores the picture, answers the program if it asked, and gives
/// back the bytes that put tagged blank cells on the screen.
fn show_picture(
    handler: &mut crate::graphics::Handler,
    gfx: &crate::graphics::Gfx,
    term: &Arc<Mutex<Term<Listener>>>,
    transport: &Arc<dyn Transport>,
    cell_px: &std::sync::atomic::AtomicU32,
) -> Vec<u8> {
    let packed = cell_px.load(std::sync::atomic::Ordering::Relaxed);
    let (screen, line, alt) = {
        let Ok(t) = term.lock() else {
            return Vec::new();
        };
        let cursor = t.grid().cursor.point;
        (
            crate::graphics::Screen {
                cols: t.columns(),
                rows: t.screen_lines(),
                col: cursor.column.0,
                cell: (packed >> 16, packed & 0xffff),
            },
            usize::try_from(cursor.line.0).unwrap_or(0),
            t.mode().contains(TermMode::ALT_SCREEN),
        )
    };
    let outcome = handler.handle(gfx, screen);
    if !outcome.reply.is_empty() {
        let _ = transport.write_all(&outcome.reply);
    }
    match outcome.show {
        Some((id, cols, rows)) => {
            crate::graphics::blank_cells(id, cols, rows, (line, screen.col), screen.rows, !alt)
        }
        None => Vec::new(),
    }
}

/// A command as the window sees it, in the line numbers of now (0 is the top of the live screen,
/// history is negative).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandBlock {
    /// The line where the prompt starts.
    pub prompt: i32,
    /// The first and last line of the output, if the command has produced any place for it.
    pub output: Option<(i32, i32)>,
    /// The exit code; `None` while it runs or when the shell did not say.
    pub exit: Option<i32>,
    /// The command has not ended yet.
    pub running: bool,
}

/// The number of the first line of the screen, counted from the first line the terminal ever
/// had: the marks of commands are kept in such numbers, which scrolling does not change.
fn origin<T: EventListener>(term: &Term<T>) -> i64 {
    (term.grid().dropped() + term.history_size()) as i64
}

/// The part of one command that is in view, for the marks beside the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleBlock {
    /// Its place in [`Session::command_blocks`].
    pub index: usize,
    /// The first and last row of the screen it takes.
    pub rows: (usize, usize),
    /// The exit code; `None` while it runs or when the shell did not say.
    pub exit: Option<i32>,
    /// The command has not ended yet.
    pub running: bool,
    /// The line it was typed on is above the view.
    pub above: bool,
    /// The row of the command itself, if in view: the last one typed, just over the output. A
    /// prompt of several lines begins higher, often with an empty one.
    pub command: Option<usize>,
}

/// The characters of a row, one for each column.
fn chars_of(
    row: &alacritty_terminal::grid::Row<alacritty_terminal::term::cell::Cell>,
    columns: usize,
) -> Vec<char> {
    (0..columns)
        .map(|c| {
            let cell = &row[alacritty_terminal::index::Column(c)];
            // The right half of a wide character and empty cells hold no text of their own.
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                ' '
            } else {
                cell.c
            }
        })
        .collect()
}

/// Notes a mark with the cursor where it is now; a finished command is added to `done`.
fn note_mark<T: EventListener>(
    term: &Term<T>,
    log: &Mutex<crate::shell::Log>,
    mark: crate::shell::Mark,
    done: &mut Vec<(Option<i32>, std::time::Duration)>,
) {
    let cursor = term.grid().cursor.point;
    let at = crate::shell::Spot {
        abs: (origin(term) + i64::from(cursor.line.0)).max(0) as usize,
        col: cursor.column.0,
    };
    if let Ok(mut log) = log.lock()
        && let Some(code) = log.record(mark, at)
    {
        done.push(code);
    }
}

fn lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    m.lock().map_err(|_| Error::Poisoned)
}

impl Session {
    /// Starts a local program on a new PTY.
    pub fn spawn(config: SessionConfig) -> Result<Self> {
        let local = LocalConfig {
            program: config.program.clone(),
            args: config.args.clone(),
            cwd: config.cwd.clone(),
            env: config.env.clone(),
        };
        let transport = LocalPty::spawn(&local, config.cols, config.rows)?;
        Self::with_transport(Arc::new(transport), &config)
    }

    /// Runs the emulator on any connection: local PTY, SSH, serial, telnet. Only the size,
    /// scrollback and palette of `config` are used.
    pub fn with_transport(transport: Arc<dyn Transport>, config: &SessionConfig) -> Result<Self> {
        let (cols, rows) = (config.cols.max(1), config.rows.max(1));
        let (tx, events) = sync_channel(64);
        let term_config = Config {
            scrolling_history: config.scrollback,
            osc52: Osc52::Disabled,
            // Programs that ask for it get keys that cannot be told apart otherwise.
            kitty_keyboard: true,
            ..Config::default()
        };
        let listener = Listener {
            transport: Arc::clone(&transport),
            events: tx.clone(),
        };
        let term = Arc::new(Mutex::new(Term::new(
            term_config,
            &Size {
                cols: usize::from(cols),
                rows: usize::from(rows),
            },
            listener,
        )));

        let reader_term = Arc::clone(&term);
        // One thread reads the connection, this one parses what it read.
        let mailbox = crate::pipe::Mailbox::new();
        crate::pipe::start_reader(Arc::clone(&transport), Arc::clone(&mailbox))
            .map_err(|e| Error::Pty(e.to_string()))?;
        let reader_mailbox = Arc::clone(&mailbox);
        let reader_transport: Arc<dyn Transport> = Arc::new(crate::pipe::Mailed {
            inner: Arc::clone(&transport),
            mailbox,
        });
        let zmodem_dir = config.zmodem_dir.clone();
        let zmodem: Arc<Mutex<Option<Arc<Progress>>>> = Arc::new(Mutex::new(None));
        let reader_zmodem = Arc::clone(&zmodem);
        let (answers, answer_rx) = channel::<SendAnswer>();
        let keep_scrollback = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reader_keep = Arc::clone(&keep_scrollback);
        let log = Arc::new(Mutex::new(crate::shell::Log::new()));
        let reader_log = Arc::clone(&log);
        let recorder: Arc<Mutex<Option<crate::record::Recorder>>> = Arc::new(Mutex::new(None));
        let reader_recorder = Arc::clone(&recorder);
        let images = Arc::new(Mutex::new(crate::graphics::Registry::default()));
        let reader_images = Arc::clone(&images);
        let cell_px = Arc::new(std::sync::atomic::AtomicU32::new((9 << 16) | 18));
        let reader_cell = Arc::clone(&cell_px);
        let handle = std::thread::Builder::new()
            .name("tessarum-reader".into())
            .spawn(move || {
                let mut parser: Processor = Processor::new();
                let mut fast = crate::fast::Fast::new();
                let mut buf = vec![0u8; 256 * 1024];
                let mut detector = zmodem_dir.as_ref().map(|_| Detector::new());
                let mut trz_detector = zmodem_dir.as_ref().map(|_| term_trzsz::Detector::new());
                let mut scanner = crate::progress::Scanner::new();
                let mut note_scanner = crate::notify::Scanner::new();
                let mut shell_scanner = crate::shell::Scanner::new();
                let mut keeper = crate::keep::KeepScrollback::new();
                let mut gfx_scanner = crate::graphics::Scanner::new();
                let mut gfx = crate::graphics::Handler::new(reader_images);
                'read: loop {
                    match reader_transport.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            for seg in gfx_scanner.split(&buf[..n]) {
                                let chunk: &[u8] = match &seg {
                                    crate::graphics::Seg::Plain(r) => &buf[r.clone()],
                                    crate::graphics::Seg::Held(h) => h,
                                    crate::graphics::Seg::Gfx(g) => {
                                        let placed = show_picture(
                                            &mut gfx,
                                            g,
                                            &reader_term,
                                            &reader_transport,
                                            &reader_cell,
                                        );
                                        if !placed.is_empty()
                                            && let Ok(mut term) = reader_term.lock()
                                        {
                                            fast.advance(&mut parser, &mut *term, &placed);
                                            drop(term);
                                            let _ = tx.try_send(SessionEvent::Wakeup);
                                        }
                                        continue;
                                    }
                                };
                                for report in scanner.feed(chunk) {
                                    let _ = tx.try_send(SessionEvent::Progress(report));
                                }
                                for note in note_scanner.feed(chunk) {
                                    let _ = tx.try_send(SessionEvent::Notify(note));
                                }
                                let mut shown = chunk.len();
                                let mut found = None;
                                if let Some(d) = detector.as_mut()
                                    && let Some(f) = d.feed(chunk)
                                {
                                    shown = f.screen_end.min(chunk.len());
                                    found = Some(f);
                                }
                                let mut trz_found = None;
                                if found.is_none()
                                    && let Some(d) = trz_detector.as_mut()
                                    && let Some(f) = d.feed(chunk)
                                {
                                    shown = f.screen_end.min(chunk.len());
                                    trz_found = Some(f);
                                }
                                if let Ok(mut rec) = reader_recorder.lock()
                                    && let Some(r) = rec.as_mut()
                                    && !r.output(&chunk[..shown])
                                {
                                    // The file cannot be written any more (disk full): stop quietly.
                                    *rec = None;
                                }
                                let marks = shell_scanner.feed(&chunk[..shown]);
                                let mut done = Vec::new();
                                let Ok(mut term) = reader_term.lock() else {
                                    break 'read;
                                };
                                if reader_keep.load(std::sync::atomic::Ordering::Relaxed) {
                                    let kept = keeper.filter(&chunk[..shown]);
                                    fast.advance(&mut parser, &mut *term, &kept);
                                    // The bytes were rewritten, so the marks are placed at the end.
                                    for f in &marks {
                                        note_mark(&term, &reader_log, f.mark, &mut done);
                                    }
                                } else {
                                    let held = keeper.flush();
                                    if !held.is_empty() {
                                        fast.advance(&mut parser, &mut *term, &held);
                                    }
                                    // Feed up to each mark and note where the cursor is then.
                                    let mut from = 0;
                                    for f in &marks {
                                        let to = f.end.min(shown);
                                        fast.advance(&mut parser, &mut *term, &chunk[from..to]);
                                        from = to;
                                        note_mark(&term, &reader_log, f.mark, &mut done);
                                    }
                                    fast.advance(&mut parser, &mut *term, &chunk[from..shown]);
                                }
                                drop(term);
                                for (code, took) in done {
                                    let _ = tx.try_send(SessionEvent::CommandDone { code, took });
                                }
                                let _ = tx.try_send(SessionEvent::Wakeup);
                                if let (Some(f), Some(dir)) = (trz_found, zmodem_dir.as_ref()) {
                                    let ended = run_trzsz(
                                        &reader_transport,
                                        &f,
                                        dir,
                                        &reader_zmodem,
                                        &answer_rx,
                                        &tx,
                                    );
                                    if let Some(d) = trz_detector.as_mut() {
                                        *d = term_trzsz::Detector::new();
                                    }
                                    if ended {
                                        break 'read;
                                    }
                                }
                                if let (Some(f), Some(dir)) = (found, zmodem_dir.as_ref()) {
                                    let ended = run_zmodem(
                                        &reader_transport,
                                        &f,
                                        dir,
                                        &reader_zmodem,
                                        &answer_rx,
                                        &tx,
                                    );
                                    if let Some(d) = detector.as_mut() {
                                        *d = Detector::new();
                                    }
                                    if ended {
                                        break 'read;
                                    }
                                }
                            }
                        }
                    }
                }
                reader_mailbox.abandon();
                let code = reader_transport.exit_code();
                let _ = tx.send(SessionEvent::Wakeup);
                let _ = tx.send(SessionEvent::Exited(code));
            })
            .map_err(|e| Error::Pty(e.to_string()))?;

        Ok(Self {
            term,
            transport,
            events: Mutex::new(events),
            palette: Mutex::new(config.palette.clone()),
            reader: Some(handle),
            zmodem,
            answers,
            keep_scrollback,
            log,
            recorder,
            images,
            cell_px,
        })
    }

    /// Tells the session how big a cell is on screen, so pictures get their natural size.
    pub fn set_cell_size(&self, width: u32, height: u32) {
        let (w, h) = (width.clamp(1, 255), height.clamp(1, 255));
        self.cell_px
            .store((w << 16) | h, std::sync::atomic::Ordering::Relaxed);
    }

    /// With this on, `clear` and `reset` no longer erase the history above the screen.
    pub fn set_keep_scrollback(&self, on: bool) {
        self.keep_scrollback
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Progress of the ZMODEM transfer that is running, if any.
    pub fn zmodem_progress(&self) -> Option<Arc<Progress>> {
        self.zmodem.lock().ok().and_then(|p| p.clone())
    }

    /// Answers [`ZmodemEvent::SendWanted`] with the files to send.
    pub fn zmodem_send(&self, files: Vec<std::path::PathBuf>) {
        let _ = self.answers.send(SendAnswer::Files(files));
    }

    /// Stops the transfer that runs, or declines one that waits for files.
    pub fn zmodem_cancel(&self) {
        if let Some(p) = self.zmodem_progress() {
            p.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let _ = self.answers.send(SendAnswer::Cancel);
    }

    /// Sends bytes to the program (keystrokes, pasted text).
    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        self.transport.write_all(bytes)?;
        Ok(())
    }

    /// Resizes the PTY and the emulator.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let (cols, rows) = (cols.max(1), rows.max(1));
        self.transport.resize(cols, rows)?;
        lock(&self.term)?.resize(Size {
            cols: usize::from(cols),
            rows: usize::from(rows),
        });
        if let Ok(mut rec) = self.recorder.lock()
            && let Some(r) = rec.as_mut()
            && !r.resize(cols, rows)
        {
            *rec = None;
        }
        Ok(())
    }

    /// Scrolls the view: positive goes back into history.
    pub fn scroll(&self, lines: i32) -> Result<()> {
        lock(&self.term)?.scroll_display(Scroll::Delta(lines));
        Ok(())
    }

    /// Jumps to the bottom (the live screen).
    pub fn scroll_to_bottom(&self) -> Result<()> {
        lock(&self.term)?.scroll_display(Scroll::Bottom);
        Ok(())
    }

    /// The next pending event, if any.
    pub fn try_event(&self) -> Option<SessionEvent> {
        self.events.lock().ok()?.try_recv().ok()
    }

    /// Waits up to `timeout` for the next event.
    pub fn wait_event(&self, timeout: std::time::Duration) -> Option<SessionEvent> {
        self.events.lock().ok()?.recv_timeout(timeout).ok()
    }

    /// The text between two points, for copying a selection. Points are `(line, column)` where
    /// line 0 is the top of the live screen and history has negative lines; they may come in any
    /// order and are clamped to the grid.
    pub fn text_in_range(&self, a: (i32, usize), b: (i32, usize)) -> Result<String> {
        use alacritty_terminal::index::{Column, Line, Point};
        let term = lock(&self.term)?;
        let lo = -(term.history_size() as i32);
        let hi = term.screen_lines() as i32 - 1;
        let last_col = term.columns().saturating_sub(1);
        let clamp =
            |(l, c): (i32, usize)| Point::new(Line(l.clamp(lo, hi)), Column(c.min(last_col)));
        let (a, b) = (clamp(a), clamp(b));
        let (start, end) = if (a.line.0, a.column.0) <= (b.line.0, b.column.0) {
            (a, b)
        } else {
            (b, a)
        };
        Ok(term.bounds_to_string(start, end))
    }

    /// The commands run in this session, oldest first. Empty unless the shell writes the
    /// integration marks (see [`crate::shell`]).
    pub fn command_blocks(&self) -> Result<Vec<CommandBlock>> {
        let (origin, cursor) = {
            let term = lock(&self.term)?;
            let at = term.grid().cursor.point;
            // The last line a command that still runs has printed on.
            let cursor = at.line.0 - i32::from(at.column.0 == 0);
            (origin(&term), cursor)
        };
        let log = lock(&self.log)?;
        let line = |abs: usize| (abs as i64 - origin) as i32;
        Ok(log
            .blocks()
            .iter()
            .map(|b| CommandBlock {
                prompt: line(b.prompt.abs),
                output: b.output.map(|o| {
                    let first = line(o.abs);
                    let last = b.end.map_or(cursor, |e| {
                        if e.col == 0 {
                            line(e.abs) - 1
                        } else {
                            line(e.abs)
                        }
                    });
                    (first, last.max(first - 1))
                }),
                exit: b.exit,
                running: b.output.is_some() && b.end.is_none(),
            })
            .collect())
    }

    /// The commands that ran and are at least partly in view, when the view is `offset` lines
    /// back and `rows` high.
    pub fn visible_blocks(&self, offset: usize, rows: usize) -> Result<Vec<VisibleBlock>> {
        let blocks = self.command_blocks()?;
        let row = |line: i32| i64::from(line) + offset as i64;
        let mut out: Vec<VisibleBlock> = blocks
            .iter()
            .enumerate()
            // From the newest back, until what is above the view.
            .rev()
            .filter_map(|(index, b)| {
                let (first, last) = b.output?;
                let (top, bottom) = (row(b.prompt), row(last.max(first - 1)));
                (bottom >= 0 && top < rows as i64 && bottom >= top).then(|| VisibleBlock {
                    index,
                    rows: (
                        top.max(0) as usize,
                        bottom.min(rows as i64 - 1).max(0) as usize,
                    ),
                    exit: b.exit,
                    running: b.running,
                    above: top < 0,
                    command: usize::try_from(row(first - 1).max(top))
                        .ok()
                        .filter(|r| *r < rows),
                })
            })
            .collect();
        out.reverse();
        Ok(out)
    }

    /// What has been typed at the prompt so far, when the shell marks its prompts and the cursor
    /// is at the end of the typed text. `None` while a command runs, without shell integration,
    /// and when the cursor is in the middle of the line (editing, not appending).
    pub fn typed_line(&self) -> Result<Option<String>> {
        use alacritty_terminal::index::{Column, Line};
        let start = {
            let log = lock(&self.log)?;
            match log.blocks().last() {
                Some(b) if b.output.is_none() => b.command,
                _ => None,
            }
        };
        let Some(start) = start else {
            return Ok(None);
        };
        let term = lock(&self.term)?;
        let cursor = term.grid().cursor.point;
        let first = (start.abs as i64 - self::origin(&term)) as i32;
        let (line, col) = (cursor.line.0, cursor.column.0);
        if (line, col) < (first, start.col) {
            return Ok(None);
        }
        // Anything to the right of the cursor means the user is editing in the middle.
        let row = &term.grid()[Line(line)];
        if (col..term.columns()).any(|c| {
            let ch = row[Column(c)].c;
            ch != ' ' && ch != '\0'
        }) {
            return Ok(None);
        }
        drop(term);
        if (line, col) == (first, start.col) {
            return Ok(Some(String::new()));
        }
        let end = if col > 0 {
            (line, col - 1)
        } else {
            (line - 1, usize::MAX)
        };
        let text = self.text_in_range((first, start.col), end)?;
        Ok(Some(text.replace('\n', "")))
    }

    /// The text of what was typed for block `index` (as listed by [`Self::command_blocks`]).
    pub fn command_text(&self, index: usize) -> Result<Option<String>> {
        let (start, end) = {
            let log = lock(&self.log)?;
            let Some(b) = log.blocks().get(index) else {
                return Ok(None);
            };
            let (Some(c), Some(o)) = (b.command, b.output) else {
                return Ok(None);
            };
            ((c.abs, c.col), (o.abs, o.col))
        };
        let (origin, kept) = {
            let term = lock(&self.term)?;
            (origin(&term), term.history_size() as i32)
        };
        let line = |abs: usize| (abs as i64 - origin) as i32;
        // Forgotten, or cleared away.
        if line(start.0) < -kept {
            return Ok(None);
        }
        let last = if end.1 == 0 {
            line(end.0) - 1
        } else {
            line(end.0)
        };
        if last < line(start.0) {
            return Ok(None);
        }
        let text = self.text_in_range((line(start.0), start.1), (last, usize::MAX))?;
        let text = text.trim().to_string();
        Ok((!text.is_empty()).then_some(text))
    }

    /// The text of the output of block `index`, as it stands on screen now.
    pub fn output_text(&self, index: usize) -> Result<Option<String>> {
        let blocks = self.command_blocks()?;
        let Some((first, last)) = blocks.get(index).and_then(|b| b.output) else {
            return Ok(None);
        };
        // Output of which nothing is left is not some other command's text.
        if last >= first && last < -(lock(&self.term)?.history_size() as i32) {
            return Ok(None);
        }
        if last < first {
            return Ok(Some(String::new()));
        }
        let text = self.text_in_range((first, 0), (last, usize::MAX))?;
        Ok(Some(text.trim_end().to_string()))
    }

    /// Starts recording what the program prints to `path` (asciicast v2). A file that exists is
    /// not overwritten. What is typed is never recorded.
    pub fn start_recording(&self, path: &std::path::Path, title: &str) -> Result<()> {
        let (cols, rows) = {
            let term = lock(&self.term)?;
            (term.columns() as u16, term.screen_lines() as u16)
        };
        let rec = crate::record::Recorder::create(path, cols, rows, title)
            .map_err(|e| Error::Pty(format!("cannot record: {e}")))?;
        *lock(&self.recorder)? = Some(rec);
        Ok(())
    }

    /// Stops the recording; true when one was running.
    pub fn stop_recording(&self) -> bool {
        self.recorder
            .lock()
            .ok()
            .is_some_and(|mut r| r.take().is_some())
    }

    /// A recording is running.
    pub fn is_recording(&self) -> bool {
        self.recorder.lock().ok().is_some_and(|r| r.is_some())
    }

    /// The link under a cell: an explicit one (OSC 8) or a web address in the text around it.
    /// Only links that are safe to open are returned. `line` is 0 at the top of the live screen,
    /// history is negative.
    pub fn link_at(&self, line: i32, col: usize) -> Result<Option<String>> {
        use alacritty_terminal::index::{Column, Line};
        let term = lock(&self.term)?;
        let lo = -(term.history_size() as i32);
        let hi = term.screen_lines() as i32 - 1;
        if line < lo || line > hi || col >= term.columns() {
            return Ok(None);
        }
        let row = &term.grid()[Line(line)];
        if let Some(h) = row[Column(col)].hyperlink() {
            let uri = h.uri().to_string();
            return Ok(crate::link::is_safe(&uri).then_some(uri));
        }
        let cells = chars_of(row, term.columns());
        Ok(crate::link::find(&cells, col))
    }

    /// The file named under a cell, if the text there looks like one. `line` as in `link_at`.
    pub fn file_at(&self, line: i32, col: usize) -> Result<Option<crate::link::FileRef>> {
        use alacritty_terminal::index::Line;
        let term = lock(&self.term)?;
        let lo = -(term.history_size() as i32);
        let hi = term.screen_lines() as i32 - 1;
        if line < lo || line > hi || col >= term.columns() {
            return Ok(None);
        }
        let cells = chars_of(&term.grid()[Line(line)], term.columns());
        Ok(crate::link::find_file(&cells, col))
    }

    /// Changes the colors (a new scheme, a new minimum contrast); takes effect on the next snapshot.
    pub fn set_palette(&self, palette: Palette) -> Result<()> {
        *lock(&self.palette)? = palette;
        Ok(())
    }

    /// The process on this computer the terminal belongs to.
    pub fn process_id(&self) -> Option<u32> {
        self.transport.process_id()
    }

    /// Where the program is working now (the shell's current directory), if known.
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        self.transport.cwd()
    }

    /// Finds `query` in the scrollback and on screen, top to bottom. Matches never span lines.
    /// At most [`MAX_MATCHES`] are returned.
    pub fn search(&self, query: &str, case_sensitive: bool) -> Result<Vec<Match>> {
        self.search_with(
            query,
            SearchOptions {
                case_sensitive,
                ..SearchOptions::default()
            },
        )
    }

    /// Like [`Session::search`], with whole-word and regular-expression modes. A pattern that
    /// does not compile is an error whose text says why.
    pub fn search_with(&self, query: &str, options: SearchOptions) -> Result<Vec<Match>> {
        use alacritty_terminal::index::{Column, Line};
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let body = if options.regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        let pattern = if options.whole_word {
            format!(r"\b(?:{body})\b")
        } else {
            body
        };
        let re = regex::RegexBuilder::new(&pattern)
            .case_insensitive(!options.case_sensitive)
            .size_limit(1 << 20)
            .build()
            .map_err(|e| {
                Error::Search(
                    e.to_string()
                        .lines()
                        .last()
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                )
            })?;
        let term = lock(&self.term)?;
        let grid = term.grid();
        let lo = -(term.history_size() as i32);
        let hi = term.screen_lines() as i32 - 1;
        let mut found = Vec::new();
        for line in lo..=hi {
            let mut text = String::new();
            // For each char of `text`: the first and last column it covers.
            let mut cols: Vec<(usize, usize)> = Vec::new();
            for col in 0..term.columns() {
                let cell = &grid[Line(line)][Column(col)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                text.push(if cell.c == '\0' { ' ' } else { cell.c });
                cols.push((
                    col,
                    if cell.flags.contains(Flags::WIDE_CHAR) {
                        col + 1
                    } else {
                        col
                    },
                ));
            }
            // Byte offset of each char, to turn regex offsets into columns.
            let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
            for m in re.find_iter(&text) {
                if m.is_empty() {
                    continue;
                }
                let first = starts.partition_point(|&b| b < m.start());
                let last = starts.partition_point(|&b| b < m.end()).saturating_sub(1);
                let (Some(f), Some(l)) = (cols.get(first), cols.get(last)) else {
                    continue;
                };
                found.push(Match {
                    line,
                    start_col: f.0,
                    end_col: l.1,
                });
                if found.len() >= MAX_MATCHES {
                    return Ok(found);
                }
            }
        }
        Ok(found)
    }

    /// The connection under this session.
    pub fn transport(&self) -> Arc<dyn Transport> {
        Arc::clone(&self.transport)
    }

    /// Brings `line` (0 = top of the live screen, history negative) into view: history lines are
    /// centred, as far as the history allows; live lines mean "scroll to the bottom".
    pub fn scroll_to_line(&self, line: i32) -> Result<()> {
        let mut term = lock(&self.term)?;
        let rows = term.screen_lines() as i32;
        let history = term.history_size() as i32;
        // Lines on the live screen are already in view; only history needs scrolling.
        let wanted = if line >= 0 {
            0
        } else {
            (rows / 2 - line).clamp(0, history)
        };
        term.scroll_display(Scroll::Bottom);
        term.scroll_display(Scroll::Delta(wanted));
        Ok(())
    }

    /// Copies the visible screen.
    pub fn snapshot(&self) -> Result<Snapshot> {
        let term = lock(&self.term)?;
        let content = term.renderable_content();
        let (rows, cols) = (term.screen_lines(), term.columns());
        let offset = content.display_offset;
        let palette = lock(&self.palette)?.clone();
        let p = &palette;
        let overrides = |i: usize| {
            content.colors[i].map(|c| Rgb {
                r: c.r,
                g: c.g,
                b: c.b,
            })
        };
        let blank = Cell {
            ch: ' ',
            fg: p.foreground,
            bg: p.background,
            attrs: Attrs::default(),
        };
        let mut cells = vec![blank; rows * cols];
        let mut tiles: Vec<(u32, i32, i32)> = Vec::new();
        for item in content.display_iter {
            let line = item.point.line.0 + offset as i32;
            let (Ok(row), col) = (usize::try_from(line), item.point.column.0) else {
                continue;
            };
            if row >= rows || col >= cols {
                continue;
            }
            let c = item.cell;
            let flags = c.flags;
            if let Some(h) = c.hyperlink()
                && let Some((id, tr, tc)) = crate::graphics::parse_tag(h.uri())
                && !tiles.iter().any(|t| t.0 == id)
            {
                tiles.push((id, row as i32 - i32::from(tr), col as i32 - i32::from(tc)));
            }
            let fg_color = if flags.contains(Flags::BOLD) {
                Palette::brighten(c.fg)
            } else {
                c.fg
            };
            let mut fg = p.resolve(fg_color, &overrides);
            let mut bg = p.resolve(c.bg, &overrides);
            if flags.contains(Flags::DIM) {
                fg = Palette::dim(fg);
            }
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if p.min_contrast > 1.0 && !flags.contains(Flags::HIDDEN) {
                fg = p.readable(fg, bg);
            }
            cells[row * cols + col] = Cell {
                ch: if flags.contains(Flags::HIDDEN) {
                    ' '
                } else {
                    c.c
                },
                fg,
                bg,
                attrs: Attrs {
                    bold: flags.contains(Flags::BOLD),
                    italic: flags.contains(Flags::ITALIC),
                    underline: if flags.contains(Flags::UNDERCURL) {
                        Underline::Curly
                    } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
                        Underline::Double
                    } else if flags.contains(Flags::DOTTED_UNDERLINE) {
                        Underline::Dotted
                    } else if flags.contains(Flags::DASHED_UNDERLINE) {
                        Underline::Dashed
                    } else if flags.contains(Flags::UNDERLINE) {
                        Underline::Single
                    } else {
                        Underline::None
                    },
                    underline_color: flags
                        .intersects(Flags::ALL_UNDERLINES)
                        .then(|| c.underline_color())
                        .flatten()
                        .map(|u| p.resolve(u, &overrides)),
                    strikeout: flags.contains(Flags::STRIKEOUT),
                    wide: flags.contains(Flags::WIDE_CHAR),
                    spacer: flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER),
                },
            };
        }
        let mode = content.mode;
        let cursor_line = content.cursor.point.line.0 + offset as i32;
        let cursor = (mode.contains(TermMode::SHOW_CURSOR)
            && content.cursor.shape != AShape::Hidden)
            .then(|| (usize::try_from(cursor_line), content.cursor.point.column.0))
            .and_then(|(row, col)| Some((row.ok()?, col)))
            .filter(|&(row, col)| row < rows && col < cols)
            .map(|(row, col)| Cursor {
                col,
                row,
                shape: match content.cursor.shape {
                    AShape::Underline => CursorShape::Underline,
                    AShape::Beam => CursorShape::Beam,
                    AShape::HollowBlock => CursorShape::HollowBlock,
                    _ => CursorShape::Block,
                },
            });
        let history = term.history_size();
        let images = if tiles.is_empty() {
            Vec::new()
        } else {
            let reg = lock(&self.images)?;
            tiles
                .into_iter()
                .filter_map(|(id, row, col)| {
                    Some(crate::graphics::ImageSpot {
                        id,
                        col,
                        row,
                        placement: reg.get(id)?.clone(),
                    })
                })
                .collect()
        };
        Ok(Snapshot {
            cols,
            rows,
            cells,
            cursor,
            display_offset: offset,
            history,
            background: p.background,
            modes: Modes {
                alt_screen: mode.contains(TermMode::ALT_SCREEN),
                bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
                app_cursor: mode.contains(TermMode::APP_CURSOR),
                mouse_report: mode.intersects(TermMode::MOUSE_MODE),
                sgr_mouse: mode.contains(TermMode::SGR_MOUSE),
                alternate_scroll: mode.contains(TermMode::ALTERNATE_SCROLL),
                kitty_disambiguate: mode.contains(TermMode::DISAMBIGUATE_ESC_CODES),
                kitty_all_keys: mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC),
            },
            images,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.transport.close();
        // Do not join: the reader ends once the PTY closes, and Drop must not hang.
        drop(self.reader.take());
    }
}
