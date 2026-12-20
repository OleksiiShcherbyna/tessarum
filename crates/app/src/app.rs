//! The window: owns the session, turns widget messages into session calls and back.

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Duration;

use iced::futures::{SinkExt, StreamExt, channel::mpsc};
use iced::widget::{Canvas, button, center, column, container, row, stack, text};
use iced::{Element, Fill, Font, Subscription, Task, Theme, clipboard, window};
use term_core::{Rgb, Session, SessionConfig, SessionEvent, Snapshot};
use term_ui::paste_guard::{self, Warning};
use term_ui::{CellMetrics, Message as TermMessage, Selection, TerminalView};

const FONT_SIZE: f32 = 14.0;
const INITIAL_SIZE: (f32, f32) = (900.0, 560.0);

pub fn run() -> iced::Result {
    iced::application(App::boot, App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .theme(|_: &App| Theme::Dark)
        .window_size(INITIAL_SIZE)
        .antialiasing(false)
        .run()
}

#[derive(Debug, Clone)]
enum Msg {
    Term(TermMessage),
    Session(SessionEvent),
    Frame,
    Pasted(Option<String>),
    ConfirmPaste,
    CancelPaste,
}

struct PendingPaste {
    text: String,
    warnings: Vec<Warning>,
}

struct App {
    session: Option<Arc<Session>>,
    snapshot: Snapshot,
    metrics: CellMetrics,
    selection: Option<Selection>,
    title: String,
    dirty: bool,
    pending_paste: Option<PendingPaste>,
    error: Option<String>,
}

impl App {
    fn boot() -> (Self, Task<Msg>) {
        let metrics = CellMetrics::measure(Font::MONOSPACE, FONT_SIZE);
        let (cols, rows) = metrics.grid_for(INITIAL_SIZE.0, INITIAL_SIZE.1);
        let config = SessionConfig {
            cols,
            rows,
            ..SessionConfig::default()
        };
        let (session, error) = match Session::spawn(config) {
            Ok(s) => (Some(Arc::new(s)), None),
            Err(e) => {
                tracing::error!(%e, "cannot start the shell");
                (None, Some(e.to_string()))
            }
        };
        let snapshot = session
            .as_ref()
            .and_then(|s| s.snapshot().ok())
            .unwrap_or_else(|| empty_snapshot(cols, rows));
        (
            Self {
                session,
                snapshot,
                metrics,
                selection: None,
                title: "Tessarum".into(),
                dirty: false,
                pending_paste: None,
                error,
            },
            Task::none(),
        )
    }

    fn title(&self) -> String {
        self.title.clone()
    }

    fn refresh(&mut self) {
        if let Some(Ok(s)) = self.session.as_ref().map(|s| s.snapshot()) {
            self.snapshot = s;
        }
        self.dirty = false;
    }

    fn send(&mut self, bytes: &[u8]) {
        if let Some(s) = &self.session
            && let Err(e) = s.write(bytes)
        {
            tracing::warn!(%e, "write to the shell failed");
        }
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Term(TermMessage::Input(bytes)) => {
                if self.snapshot.display_offset > 0 {
                    if let Some(s) = &self.session {
                        let _ = s.scroll_to_bottom();
                    }
                    self.dirty = true;
                }
                self.selection = None;
                self.send(&bytes);
            }
            Msg::Term(TermMessage::Resize { cols, rows }) => {
                if let Some(s) = &self.session
                    && let Err(e) = s.resize(cols, rows)
                {
                    tracing::warn!(%e, "resize failed");
                }
                self.refresh();
            }
            Msg::Term(TermMessage::Scroll(lines)) => {
                if let Some(s) = &self.session {
                    let _ = s.scroll(lines);
                }
                self.refresh();
            }
            Msg::Term(TermMessage::Select(sel)) => self.selection = sel,
            Msg::Term(TermMessage::Copy) => {
                if let (Some(sel), Some(s)) = (self.selection, &self.session) {
                    let (a, b) = sel.ordered();
                    if let Ok(text) = s.text_in_range(a, b)
                        && !text.is_empty()
                    {
                        return clipboard::write(text);
                    }
                }
            }
            Msg::Term(TermMessage::Paste) => return clipboard::read().map(Msg::Pasted),
            Msg::Pasted(Some(text)) if !text.is_empty() => {
                let verdict = paste_guard::inspect(&text);
                if verdict.needs_confirmation() {
                    self.pending_paste = Some(PendingPaste {
                        text,
                        warnings: verdict.warnings,
                    });
                } else {
                    self.paste(&text);
                }
            }
            Msg::Pasted(_) => {}
            Msg::ConfirmPaste => {
                if let Some(p) = self.pending_paste.take() {
                    self.paste(&p.text);
                }
            }
            Msg::CancelPaste => self.pending_paste = None,
            Msg::Session(SessionEvent::Wakeup) => self.dirty = true,
            Msg::Session(SessionEvent::Title(t)) => {
                self.title = if t.is_empty() { "Tessarum".into() } else { t };
            }
            Msg::Session(SessionEvent::Bell) => {}
            Msg::Session(SessionEvent::Exited(code)) => {
                tracing::info!(?code, "shell exited");
                self.refresh();
                return iced::exit();
            }
            Msg::Frame => {
                if self.dirty {
                    self.refresh();
                }
            }
        }
        Task::none()
    }

    fn paste(&mut self, text: &str) {
        let bracketed = self.snapshot.modes.bracketed_paste;
        let bytes = paste_guard::encode(text, bracketed);
        self.selection = None;
        self.send(&bytes);
    }

    fn view(&self) -> Element<'_, Msg> {
        if let Some(e) = &self.error {
            return center(text(format!("Cannot start the shell: {e}"))).into();
        }
        let terminal = Canvas::new(TerminalView {
            snapshot: &self.snapshot,
            metrics: self.metrics,
            selection: self.selection,
            font: Font::MONOSPACE,
            cursor_color: Rgb::hex(0xc5c8c6),
            selection_color: Rgb::hex(0x81a2be),
        })
        .width(Fill)
        .height(Fill);
        let terminal: Element<'_, TermMessage> = terminal.into();
        let terminal = terminal.map(Msg::Term);
        let Some(p) = &self.pending_paste else {
            return terminal;
        };
        let reasons: Vec<&str> = p
            .warnings
            .iter()
            .map(|w| match w {
                Warning::ControlCharacters => "it contains control characters",
                Warning::MultipleLines => "it contains several lines, which the shell runs at once",
                Warning::PasteEndMarker => "it tries to end the paste early",
            })
            .collect();
        let dialog = container(
            column![
                text("Paste this text?").size(18),
                text(format!("Careful: {}.", reasons.join("; "))),
                container(text(visible(&p.text)).font(Font::MONOSPACE).size(13))
                    .padding(8)
                    .width(Fill)
                    .style(container::dark),
                row![
                    button("Cancel").on_press(Msg::CancelPaste),
                    button("Paste anyway")
                        .on_press(Msg::ConfirmPaste)
                        .style(button::danger),
                ]
                .spacing(10),
            ]
            .spacing(12)
            .max_width(560),
        )
        .padding(20)
        .style(container::rounded_box);
        stack![terminal, center(dialog)].into()
    }

    fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![window::frames().map(|_| Msg::Frame)];
        if let Some(s) = &self.session {
            subs.push(Subscription::run_with(Watch(Arc::clone(s)), watch));
        }
        Subscription::batch(subs)
    }
}

/// Shows control characters in a paste preview instead of acting on them.
fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(600) {
        match c {
            '\n' => out.push_str("↵\n"),
            '\r' => out.push('↵'),
            '\t' => out.push('⇥'),
            c if c.is_control() => out.push_str(&format!("<{:02X}>", c as u32)),
            c => out.push(c),
        }
    }
    if text.chars().count() > 600 {
        out.push('…');
    }
    out
}

struct Watch(Arc<Session>);

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.0) as usize).hash(state);
    }
}

/// Forwards session events from a blocking thread into the iced runtime.
fn watch(w: &Watch) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let session = Arc::clone(&w.0);
    iced::stream::channel(32, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let spawned = std::thread::Builder::new()
            .name("tessarum-events".into())
            .spawn(move || {
                loop {
                    if let Some(e) = session.wait_event(Duration::from_secs(1)) {
                        let done = matches!(e, SessionEvent::Exited(_));
                        if tx.unbounded_send(e).is_err() || done {
                            break;
                        }
                    } else if tx.is_closed() {
                        break;
                    }
                }
            });
        if spawned.is_err() {
            return;
        }
        while let Some(e) = rx.next().await {
            if out.send(Msg::Session(e)).await.is_err() {
                break;
            }
        }
    })
}

fn empty_snapshot(cols: u16, rows: u16) -> Snapshot {
    let p = term_core::Palette::default();
    let blank = term_core::Cell {
        ch: ' ',
        fg: p.foreground,
        bg: p.background,
        attrs: term_core::Attrs::default(),
    };
    Snapshot {
        cols: usize::from(cols),
        rows: usize::from(rows),
        cells: vec![blank; usize::from(cols) * usize::from(rows)],
        cursor: None,
        display_offset: 0,
        history: 0,
        background: p.background,
        modes: term_core::Modes::default(),
    }
}
