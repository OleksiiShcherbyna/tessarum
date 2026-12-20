//! A running program on a PTY, its emulator and its event stream.

use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::{CursorShape as AShape, Processor};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::error::{Error, Result};
use crate::palette::{Palette, Rgb};
use crate::snapshot::{Attrs, Cell, Cursor, CursorShape, Modes, Snapshot};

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
}

type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

#[derive(Clone)]
struct Listener {
    writer: SharedWriter,
    events: SyncSender<SessionEvent>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        // Called with the emulator locked: never block here.
        match event {
            Event::PtyWrite(text) => {
                if let Ok(mut w) = self.writer.lock() {
                    let _ = w.write_all(text.as_bytes());
                    let _ = w.flush();
                }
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

/// A terminal session. Dropping it kills the child process.
pub struct Session {
    term: Arc<Mutex<Term<Listener>>>,
    writer: SharedWriter,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
    events: Mutex<Receiver<SessionEvent>>,
    palette: Palette,
    reader: Option<JoinHandle<()>>,
    pid: Option<u32>,
}

fn default_program() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    } else {
        std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/bin/sh".into())
    }
}

fn lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    m.lock().map_err(|_| Error::Poisoned)
}

impl Session {
    /// Starts the program on a new PTY.
    pub fn spawn(config: SessionConfig) -> Result<Self> {
        let size = PtySize {
            rows: config.rows.max(1),
            cols: config.cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = native_pty_system()
            .openpty(size)
            .map_err(|e| Error::Pty(e.to_string()))?;
        let program = config.program.clone().unwrap_or_else(default_program);
        let mut cmd = CommandBuilder::new(&program);
        cmd.args(&config.args);
        if let Some(dir) = &config.cwd {
            cmd.cwd(dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (k, v) in &config.env {
            cmd.env(k, v);
        }
        let child = pair.slave.spawn_command(cmd).map_err(|e| Error::Spawn {
            program: program.clone(),
            reason: e.to_string(),
        })?;
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| Error::Pty(e.to_string()))?;
        let writer: SharedWriter = Arc::new(Mutex::new(
            pair.master
                .take_writer()
                .map_err(|e| Error::Pty(e.to_string()))?,
        ));

        let (tx, events) = sync_channel(64);
        let term_config = Config {
            scrolling_history: config.scrollback,
            osc52: Osc52::Disabled,
            ..Config::default()
        };
        let listener = Listener {
            writer: Arc::clone(&writer),
            events: tx.clone(),
        };
        let term = Arc::new(Mutex::new(Term::new(
            term_config,
            &Size {
                cols: usize::from(size.cols),
                rows: usize::from(size.rows),
            },
            listener,
        )));
        let pid = child.process_id();
        let child = Arc::new(Mutex::new(child));

        let reader_term = Arc::clone(&term);
        let reader_child = Arc::clone(&child);
        let handle = std::thread::Builder::new()
            .name("tessarum-pty-reader".into())
            .spawn(move || {
                let mut parser: Processor = Processor::new();
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let Ok(mut term) = reader_term.lock() else {
                                break;
                            };
                            parser.advance(&mut *term, &buf[..n]);
                            drop(term);
                            let _ = tx.try_send(SessionEvent::Wakeup);
                        }
                    }
                }
                let code = reader_child
                    .lock()
                    .ok()
                    .and_then(|mut c| c.wait().ok())
                    .map(|s| s.exit_code());
                let _ = tx.send(SessionEvent::Wakeup);
                let _ = tx.send(SessionEvent::Exited(code));
            })
            .map_err(|e| Error::Pty(e.to_string()))?;

        Ok(Self {
            term,
            writer,
            master: Mutex::new(pair.master),
            child,
            events: Mutex::new(events),
            palette: config.palette,
            reader: Some(handle),
            pid,
        })
    }

    /// Sends bytes to the program (keystrokes, pasted text).
    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        let mut w = lock(&self.writer)?;
        w.write_all(bytes)?;
        w.flush()?;
        Ok(())
    }

    /// Resizes the PTY and the emulator.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let (cols, rows) = (cols.max(1), rows.max(1));
        lock(&self.master)?
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| Error::Pty(e.to_string()))?;
        lock(&self.term)?.resize(Size {
            cols: usize::from(cols),
            rows: usize::from(rows),
        });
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

    /// Where the program is working now (the shell's current directory), if the system tells.
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let pid = Pid::from_u32(self.pid?);
        let mut system = System::new().ok()?;
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_cwd(UpdateKind::Always),
        );
        system.process(pid)?.cwd().map(std::path::Path::to_path_buf)
    }

    /// Finds `query` in the scrollback and on screen, top to bottom. Matches never span lines.
    /// At most [`MAX_MATCHES`] are returned.
    pub fn search(&self, query: &str, case_sensitive: bool) -> Result<Vec<Match>> {
        use alacritty_terminal::index::{Column, Line};
        let fold = |c: char| {
            if case_sensitive {
                c
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        };
        let needle: Vec<char> = query.chars().map(fold).collect();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let term = lock(&self.term)?;
        let grid = term.grid();
        let lo = -(term.history_size() as i32);
        let hi = term.screen_lines() as i32 - 1;
        let mut found = Vec::new();
        for line in lo..=hi {
            let mut chars = Vec::new();
            let mut cols = Vec::new();
            for col in 0..term.columns() {
                let cell = &grid[Line(line)][Column(col)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                chars.push(fold(if cell.c == '\0' { ' ' } else { cell.c }));
                cols.push((
                    col,
                    if cell.flags.contains(Flags::WIDE_CHAR) {
                        col + 1
                    } else {
                        col
                    },
                ));
            }
            let mut i = 0;
            while i + needle.len() <= chars.len() {
                if chars[i..i + needle.len()] == needle[..] {
                    found.push(Match {
                        line,
                        start_col: cols[i].0,
                        end_col: cols[i + needle.len() - 1].1,
                    });
                    if found.len() >= MAX_MATCHES {
                        return Ok(found);
                    }
                    i += needle.len();
                } else {
                    i += 1;
                }
            }
        }
        Ok(found)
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
        let p = &self.palette;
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
                    underline: flags.intersects(Flags::ALL_UNDERLINES),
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
            },
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
        // Do not join: the reader ends once the PTY closes, and Drop must not hang.
        drop(self.reader.take());
    }
}
