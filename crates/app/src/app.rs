//! The window: tabs, split panes, search, paste confirmation and session restore.
//!
//! The window only talks to sessions through `term-api`: every shell is opened from the module
//! registry, so SSH, serial and plugin-provided kinds will plug in the same way.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::futures::{SinkExt, StreamExt, channel::mpsc};
use iced::widget::{
    Canvas, button, center, column, container, mouse_area, pin, responsive, row, stack, text,
    text_input,
};
use iced::{
    Background, Border, Color, Element, Fill, Font, Length, Point, Size, Subscription, Task, Theme,
    clipboard, keyboard, mouse, window,
};
use term_api::{OpenRequest, Registry};
use term_config::Paths;
use term_core::{LocalModule, Match, Rgb, Session, SessionConfig, SessionEvent, Snapshot};
use term_ui::keymap::Command;
use term_ui::paste_guard::{self, Warning};
use term_ui::workspace::{Closed, PaneId, Rect, Split, Workspace};
use term_ui::{CellMetrics, Message as TermMessage, Selection, TerminalView};

use crate::persist::Saved;

const FONT_SIZE: f32 = 14.0;
const INITIAL_SIZE: Size = Size::new(960.0, 600.0);
const TAB_BAR: f32 = 34.0;
const GAP: f32 = 4.0;
const ACCENT: Color = Color::from_rgb(0.506, 0.635, 0.745);
const CHROME: Color = Color::from_rgb(0.086, 0.094, 0.102);
const DIVIDER: Color = Color::from_rgb(0.165, 0.176, 0.192);
const TERMINAL_BG: Color = Color::from_rgb(0.114, 0.122, 0.129);
const MUTED: Color = Color::from_rgb(0.55, 0.57, 0.6);

pub fn run() -> iced::Result {
    iced::application(App::boot, App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .theme(|_: &App| Theme::Dark)
        .window(window::Settings {
            size: INITIAL_SIZE,
            exit_on_close_request: false,
            ..window::Settings::default()
        })
        .antialiasing(false)
        .run()
}

#[derive(Debug, Clone)]
enum Msg {
    Term(PaneId, TermMessage),
    Session(PaneId, SessionEvent),
    Frame,
    Resized(Size),
    Pasted(Option<String>),
    ConfirmPaste,
    CancelPaste,
    // Tabs
    TabPress(usize),
    TabHover(usize),
    CloseTab(usize),
    NewTab,
    // Dividers
    DividerPress(usize),
    PointerMoved(Point),
    PointerReleased,
    // Search
    SearchInput(String),
    SearchNext,
    SearchPrev,
    SearchCase,
    SearchClose,
    Escape,
    // Housekeeping
    Autosave,
    CloseRequested,
}

struct Pane {
    session: Arc<Session>,
    snapshot: Snapshot,
    selection: Option<Selection>,
}

struct PendingPaste {
    text: String,
    warnings: Vec<Warning>,
}

struct Search {
    query: String,
    case_sensitive: bool,
    pane: PaneId,
    matches: Vec<Match>,
    current: Option<usize>,
}

struct DividerDrag {
    path: Vec<bool>,
    split: Split,
    area: Rect,
}

struct App {
    registry: Registry,
    paths: Option<Paths>,
    workspace: Workspace,
    panes: HashMap<PaneId, Pane>,
    metrics: CellMetrics,
    window: Size,
    dirty: HashSet<PaneId>,
    title: String,
    pending_paste: Option<PendingPaste>,
    search: Option<Search>,
    divider_drag: Option<DividerDrag>,
    tab_drag: Option<usize>,
    notice: Option<String>,
}

fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("search")
}

impl App {
    fn boot() -> (Self, Task<Msg>) {
        let mut registry = Registry::new();
        let mut notice = None;
        if let Err(e) = registry.load(&LocalModule) {
            notice = Some(format!("Cannot load the shell module: {e}"));
        }
        let paths = Paths::default_location()
            .inspect_err(
                |e| tracing::warn!(%e, "no config directory; the session will not be saved"),
            )
            .ok();
        let mut app = Self {
            registry,
            paths: paths.clone(),
            workspace: Workspace::new(),
            panes: HashMap::new(),
            metrics: CellMetrics::measure(Font::MONOSPACE, FONT_SIZE),
            window: INITIAL_SIZE,
            dirty: HashSet::new(),
            title: "Tessarum".into(),
            pending_paste: None,
            search: None,
            divider_drag: None,
            tab_drag: None,
            notice,
        };
        let fresh = std::env::args().any(|a| a == "--fresh");
        let saved = paths.as_ref().filter(|_| !fresh).and_then(Saved::load);
        if let Some(saved) = saved {
            app.restore(&saved);
        }
        if app.workspace.tabs().is_empty() {
            app.new_tab(None);
        }
        (app, Task::none())
    }

    fn title(&self) -> String {
        self.title.clone()
    }

    // ---- sessions ---------------------------------------------------------------------------

    fn area(&self) -> Rect {
        Rect::new(
            0.0,
            0.0,
            self.window.width,
            (self.window.height - TAB_BAR).max(1.0),
        )
    }

    fn grid_hint(&self) -> (u16, u16) {
        let a = self.area();
        self.metrics.grid_for(a.w, a.h)
    }

    /// Opens a shell for `pane` through the module registry.
    fn spawn_pane(&mut self, pane: PaneId, cwd: Option<PathBuf>) -> Result<(), String> {
        let (cols, rows) = self.grid_hint();
        let mut settings = toml::Table::new();
        if let Some(dir) = cwd.as_ref().and_then(|d| d.to_str()) {
            settings.insert("cwd".into(), dir.into());
        }
        let transport = self
            .registry
            .open(
                "local",
                &OpenRequest {
                    settings,
                    cols,
                    rows,
                },
            )
            .map_err(|e| e.to_string())?;
        let config = SessionConfig {
            cols,
            rows,
            ..SessionConfig::default()
        };
        let session = Session::with_transport(transport, &config).map_err(|e| e.to_string())?;
        let snapshot = session.snapshot().map_err(|e| e.to_string())?;
        self.panes.insert(
            pane,
            Pane {
                session: Arc::new(session),
                snapshot,
                selection: None,
            },
        );
        Ok(())
    }

    fn active_cwd(&self) -> Option<PathBuf> {
        let id = self.workspace.active_pane()?;
        self.panes.get(&id)?.session.cwd()
    }

    fn new_tab(&mut self, cwd: Option<PathBuf>) {
        let (_, pane) = self.workspace.open_tab("shell");
        if let Err(e) = self.spawn_pane(pane, cwd) {
            self.notice = Some(format!("Cannot open a shell: {e}"));
            self.workspace.close_pane(pane);
        }
        self.search = None;
    }

    fn split(&mut self, split: Split) {
        let cwd = self.active_cwd();
        let Some(pane) = self.workspace.split_active(split) else {
            return;
        };
        if let Err(e) = self.spawn_pane(pane, cwd) {
            self.notice = Some(format!("Cannot open a shell: {e}"));
            self.workspace.close_pane(pane);
        }
        self.search = None;
    }

    /// Removes a pane (and its tab when it was the last one). True when the window should close.
    fn close_pane(&mut self, pane: PaneId) -> bool {
        let result = self.workspace.close_pane(pane);
        self.panes.remove(&pane);
        self.dirty.remove(&pane);
        if self.search.as_ref().is_some_and(|s| s.pane == pane) {
            self.search = None;
        }
        result == Closed::Workspace
    }

    fn restore(&mut self, saved: &Saved) {
        self.workspace = saved.workspace.clone();
        for pane in self.workspace.all_panes() {
            if let Err(e) = self.spawn_pane(pane, saved.cwd_of(pane)) {
                tracing::warn!(pane, %e, "cannot restore a pane");
                self.workspace.close_pane(pane);
            }
        }
    }

    fn save(&self) {
        let Some(paths) = &self.paths else { return };
        let cwds: BTreeMap<PaneId, PathBuf> = self
            .panes
            .iter()
            .filter_map(|(id, p)| Some((*id, p.session.cwd()?)))
            .collect();
        Saved::capture(&self.workspace, &cwds).save(paths);
    }

    fn refresh(&mut self, pane: PaneId) {
        if let Some(p) = self.panes.get_mut(&pane)
            && let Ok(s) = p.session.snapshot()
        {
            p.snapshot = s;
        }
        self.dirty.remove(&pane);
    }

    fn send(&mut self, pane: PaneId, bytes: &[u8]) {
        if let Some(p) = self.panes.get(&pane)
            && let Err(e) = p.session.write(bytes)
        {
            tracing::warn!(%e, "write to the shell failed");
        }
    }

    fn overlay_open(&self) -> bool {
        self.pending_paste.is_some() || self.search.is_some()
    }

    // ---- update -----------------------------------------------------------------------------

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Term(pane, m) => return self.on_term(pane, m),
            Msg::Session(pane, SessionEvent::Wakeup) => {
                self.dirty.insert(pane);
            }
            Msg::Session(pane, SessionEvent::Title(t)) => {
                if !t.is_empty() {
                    self.workspace.set_title(pane, t.clone());
                    if self.workspace.active_pane() == Some(pane) {
                        self.title = t;
                    }
                }
            }
            Msg::Session(_, SessionEvent::Bell) => {}
            Msg::Session(pane, SessionEvent::Exited(code)) => {
                tracing::info!(pane, ?code, "shell exited");
                if self.close_pane(pane) {
                    return self.quit();
                }
                self.save();
            }
            Msg::Frame => {
                let dirty: Vec<PaneId> = self.dirty.iter().copied().collect();
                for pane in dirty {
                    self.refresh(pane);
                }
            }
            Msg::Resized(size) => self.window = size,
            Msg::Pasted(Some(text)) if !text.is_empty() => {
                if let Some(pane) = self.workspace.active_pane() {
                    let verdict = paste_guard::inspect(&text);
                    if verdict.needs_confirmation() {
                        self.pending_paste = Some(PendingPaste {
                            text,
                            warnings: verdict.warnings,
                        });
                    } else {
                        self.paste(pane, &text);
                    }
                }
            }
            Msg::Pasted(_) => {}
            Msg::ConfirmPaste => {
                if let (Some(p), Some(pane)) =
                    (self.pending_paste.take(), self.workspace.active_pane())
                {
                    self.paste(pane, &p.text);
                }
            }
            Msg::CancelPaste => self.pending_paste = None,
            Msg::TabPress(i) => {
                self.workspace.activate(i);
                self.tab_drag = Some(i);
                self.search = None;
                self.sync_title();
            }
            Msg::TabHover(j) => {
                if let Some(i) = self.tab_drag
                    && i != j
                {
                    self.workspace.move_tab(i, j);
                    self.tab_drag = Some(j);
                }
            }
            Msg::CloseTab(i) => {
                for pane in self.workspace.close_tab(i) {
                    self.panes.remove(&pane);
                    self.dirty.remove(&pane);
                }
                self.search = None;
                if self.workspace.tabs().is_empty() {
                    return self.quit();
                }
                self.sync_title();
                self.save();
            }
            Msg::NewTab => {
                let cwd = self.active_cwd();
                self.new_tab(cwd);
                self.save();
            }
            Msg::DividerPress(i) => {
                if let Some(tab) = self.workspace.active_tab()
                    && let Some(d) = tab.root.dividers(self.area(), GAP).into_iter().nth(i)
                {
                    self.divider_drag = Some(DividerDrag {
                        path: d.path,
                        split: d.split,
                        area: d.area,
                    });
                }
            }
            Msg::PointerMoved(p) => self.on_pointer(p),
            Msg::PointerReleased => {
                if self.divider_drag.take().is_some() {
                    self.save();
                }
                self.tab_drag = None;
            }
            Msg::SearchInput(q) => {
                if let Some(s) = &mut self.search {
                    s.query = q;
                }
                self.run_search(true);
            }
            Msg::SearchNext => self.step_search(1),
            Msg::SearchPrev => self.step_search(-1),
            Msg::SearchCase => {
                if let Some(s) = &mut self.search {
                    s.case_sensitive = !s.case_sensitive;
                }
                self.run_search(true);
            }
            Msg::SearchClose => self.search = None,
            Msg::Escape => {
                if self.pending_paste.take().is_none() {
                    self.search = None;
                }
            }
            Msg::Autosave => self.save(),
            Msg::CloseRequested => return self.quit(),
        }
        Task::none()
    }

    fn quit(&mut self) -> Task<Msg> {
        self.save();
        iced::exit()
    }

    fn sync_title(&mut self) {
        self.title = self
            .workspace
            .active_tab()
            .map(|t| t.title.clone())
            .filter(|t| t != "shell")
            .unwrap_or_else(|| "Tessarum".into());
    }

    fn paste(&mut self, pane: PaneId, text: &str) {
        let bracketed = self
            .panes
            .get(&pane)
            .is_some_and(|p| p.snapshot.modes.bracketed_paste);
        let bytes = paste_guard::encode(text, bracketed);
        if let Some(p) = self.panes.get_mut(&pane) {
            p.selection = None;
        }
        self.send(pane, &bytes);
    }

    fn on_pointer(&mut self, p: Point) {
        let Some(d) = &self.divider_drag else { return };
        let (x, y) = (p.x, p.y - TAB_BAR);
        let ratio = match d.split {
            Split::Columns => (x - d.area.x) / (d.area.w - GAP).max(1.0),
            Split::Rows => (y - d.area.y) / (d.area.h - GAP).max(1.0),
        };
        let path = d.path.clone();
        if let Some(tab) = self.workspace.active_tab_mut() {
            tab.root.set_ratio(&path, ratio);
        }
    }

    fn on_term(&mut self, pane: PaneId, m: TermMessage) -> Task<Msg> {
        match m {
            TermMessage::Input(bytes) => {
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection = None;
                    if p.snapshot.display_offset > 0 {
                        let _ = p.session.scroll_to_bottom();
                        self.dirty.insert(pane);
                    }
                }
                self.send(pane, &bytes);
            }
            TermMessage::Resize { cols, rows } => {
                if let Some(p) = self.panes.get(&pane)
                    && let Err(e) = p.session.resize(cols, rows)
                {
                    tracing::warn!(%e, "resize failed");
                }
                self.refresh(pane);
            }
            TermMessage::Scroll(lines) => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll(lines);
                }
                self.refresh(pane);
            }
            TermMessage::Select(sel) => {
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection = sel;
                }
            }
            TermMessage::Focus => {
                self.workspace.focus_pane(pane);
                self.search = None;
                self.sync_title();
            }
            TermMessage::Command(cmd) => return self.command(pane, cmd),
        }
        Task::none()
    }

    fn command(&mut self, pane: PaneId, cmd: Command) -> Task<Msg> {
        match cmd {
            Command::NewTab => {
                let cwd = self.active_cwd();
                self.new_tab(cwd);
                self.save();
            }
            Command::ClosePane => {
                if self.close_pane(pane) {
                    return self.quit();
                }
                self.sync_title();
                self.save();
            }
            Command::SplitColumns => {
                self.split(Split::Columns);
                self.save();
            }
            Command::SplitRows => {
                self.split(Split::Rows);
                self.save();
            }
            Command::NextTab => self.workspace.next_tab(),
            Command::PrevTab => self.workspace.prev_tab(),
            Command::SelectTab(n) => {
                let last = self.workspace.tabs().len().saturating_sub(1);
                // The ninth shortcut means "the last tab", as in browsers.
                self.workspace.activate(if n >= 8 { last } else { n });
            }
            Command::MoveTabLeft => {
                let i = self.workspace.active_index();
                if i > 0 {
                    self.workspace.move_tab(i, i - 1);
                }
            }
            Command::MoveTabRight => {
                let i = self.workspace.active_index();
                self.workspace.move_tab(i, i + 1);
            }
            Command::FocusPane(dir) => {
                let area = self.area();
                self.workspace.focus_direction(dir, area, GAP);
            }
            Command::NextPane => self.workspace.focus_next_pane(),
            Command::Find => {
                self.search = Some(Search {
                    query: String::new(),
                    case_sensitive: false,
                    pane,
                    matches: Vec::new(),
                    current: None,
                });
                return iced::widget::operation::focus(search_id());
            }
            Command::Copy => {
                if let Some(p) = self.panes.get(&pane)
                    && let Some(sel) = p.selection
                {
                    let (a, b) = sel.ordered();
                    if let Ok(text) = p.session.text_in_range(a, b)
                        && !text.is_empty()
                    {
                        return clipboard::write(text);
                    }
                }
            }
            Command::Paste => return clipboard::read().map(Msg::Pasted),
            Command::ScrollPage(dir) => {
                if let Some(p) = self.panes.get(&pane) {
                    let page = p.snapshot.rows.saturating_sub(1).max(1) as i32;
                    let _ = p.session.scroll(dir * page);
                }
                self.refresh(pane);
            }
            Command::ScrollTop => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll(i32::MAX / 2);
                }
                self.refresh(pane);
            }
            Command::ScrollBottom => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll_to_bottom();
                }
                self.refresh(pane);
            }
        }
        self.sync_title();
        Task::none()
    }

    // ---- search -----------------------------------------------------------------------------

    fn run_search(&mut self, jump: bool) {
        let Some(s) = &mut self.search else { return };
        let Some(p) = self.panes.get(&s.pane) else {
            return;
        };
        s.matches = p
            .session
            .search(&s.query, s.case_sensitive)
            .unwrap_or_default();
        // Start from the newest match, the one closest to the bottom.
        s.current = s.matches.len().checked_sub(1);
        let target = s.current.and_then(|i| s.matches.get(i)).map(|m| m.line);
        let pane = s.pane;
        if jump && let Some(line) = target {
            let _ = p.session.scroll_to_line(line);
        }
        self.refresh(pane);
    }

    fn step_search(&mut self, step: i32) {
        let Some(s) = &mut self.search else { return };
        if s.matches.is_empty() {
            return;
        }
        let n = s.matches.len() as i32;
        let next = (s.current.unwrap_or(0) as i32 + step).rem_euclid(n) as usize;
        s.current = Some(next);
        let line = s.matches[next].line;
        let pane = s.pane;
        if let Some(p) = self.panes.get(&pane) {
            let _ = p.session.scroll_to_line(line);
        }
        self.refresh(pane);
    }

    // ---- view -------------------------------------------------------------------------------

    fn view(&self) -> Element<'_, Msg> {
        let body = column![
            self.tab_bar(),
            responsive(move |size| self.panes_view(size))
        ];
        let mut layers: Vec<Element<'_, Msg>> = vec![body.into()];
        if let Some(search) = &self.search {
            layers.push(self.search_bar(search));
        }
        if let Some(p) = &self.pending_paste {
            layers.push(paste_dialog(p));
        }
        if let Some(n) = &self.notice {
            layers.push(
                container(text(n.clone()).size(13))
                    .padding(8)
                    .style(container::rounded_box)
                    .into(),
            );
        }
        stack(layers).into()
    }

    fn tab_bar(&self) -> Element<'_, Msg> {
        let active = self.workspace.active_index();
        let mut tabs = row![].spacing(2).align_y(iced::Center);
        for (i, tab) in self.workspace.tabs().iter().enumerate() {
            let selected = i == active;
            let title: String = tab.title.chars().take(24).collect();
            let label = row![
                text(title)
                    .size(13)
                    .color(if selected { Color::WHITE } else { MUTED }),
                button(text("×").size(13))
                    .padding([0, 5])
                    .style(button::text)
                    .on_press(Msg::CloseTab(i)),
            ]
            .spacing(6)
            .align_y(iced::Center);
            let cell = container(label)
                .padding([6, 12])
                .style(move |_| container::Style {
                    background: Some(Background::Color(if selected {
                        TERMINAL_BG
                    } else {
                        CHROME
                    })),
                    border: Border {
                        color: if selected { ACCENT } else { CHROME },
                        width: 0.0,
                        radius: 0.0.into(),
                    },
                    ..container::Style::default()
                });
            let underline =
                container(text(""))
                    .height(2)
                    .width(Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if selected { ACCENT } else { CHROME })),
                        ..container::Style::default()
                    });
            tabs = tabs.push(
                mouse_area(column![cell, underline])
                    .on_press(Msg::TabPress(i))
                    .on_enter(Msg::TabHover(i)),
            );
        }
        tabs = tabs.push(
            button(text("+").size(15))
                .style(button::text)
                .on_press(Msg::NewTab),
        );
        container(tabs)
            .width(Fill)
            .height(TAB_BAR)
            .style(|_| container::Style {
                background: Some(Background::Color(CHROME)),
                ..container::Style::default()
            })
            .into()
    }

    fn panes_view(&self, size: Size) -> Element<'_, Msg> {
        let Some(tab) = self.workspace.active_tab() else {
            return center(text("No tabs")).into();
        };
        let area = Rect::new(0.0, 0.0, size.width, size.height);
        let overlay = self.overlay_open();
        let mut layers: Vec<Element<'_, Msg>> = Vec::new();
        let many = tab.root.panes().len() > 1;
        for (id, r) in tab.root.layout(area, GAP) {
            let Some(p) = self.panes.get(&id) else {
                continue;
            };
            let (matches, current): (&[Match], Option<usize>) = match &self.search {
                Some(s) if s.pane == id => (&s.matches, s.current),
                _ => (&[], None),
            };
            let view = TerminalView {
                snapshot: &p.snapshot,
                metrics: self.metrics,
                selection: p.selection,
                font: Font::MONOSPACE,
                cursor_color: Rgb::hex(0xc5c8c6),
                selection_color: Rgb::hex(0x81a2be),
                focused: id == tab.active && !overlay,
                matches,
                current_match: current,
            };
            let canvas: Element<'_, TermMessage> = Canvas::new(view)
                .width(Length::Fixed(r.w))
                .height(Length::Fixed(r.h))
                .into();
            layers.push(
                pin(canvas.map(move |m| Msg::Term(id, m)))
                    .x(r.x)
                    .y(r.y)
                    .into(),
            );
            if many && id == tab.active {
                layers.push(
                    pin(container(text(""))
                        .width(Length::Fixed(r.w))
                        .height(Length::Fixed(r.h))
                        .style(|_| container::Style {
                            border: Border {
                                color: Color { a: 0.5, ..ACCENT },
                                width: 1.0,
                                radius: 0.0.into(),
                            },
                            ..container::Style::default()
                        }))
                    .x(r.x)
                    .y(r.y)
                    .into(),
                );
            }
        }
        for (i, d) in tab.root.dividers(area, GAP).into_iter().enumerate() {
            let interaction = match d.split {
                Split::Columns => mouse::Interaction::ResizingHorizontally,
                Split::Rows => mouse::Interaction::ResizingVertically,
            };
            let bar = container(text(""))
                .width(Length::Fixed(d.rect.w))
                .height(Length::Fixed(d.rect.h))
                .style(|_| container::Style {
                    background: Some(Background::Color(DIVIDER)),
                    ..container::Style::default()
                });
            layers.push(
                pin(mouse_area(bar)
                    .on_press(Msg::DividerPress(i))
                    .interaction(interaction))
                .x(d.rect.x)
                .y(d.rect.y)
                .into(),
            );
        }
        container(stack(layers))
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(TERMINAL_BG)),
                ..container::Style::default()
            })
            .into()
    }

    fn search_bar<'a>(&'a self, s: &'a Search) -> Element<'a, Msg> {
        let count = match s.current {
            Some(i) => format!("{}/{}", i + 1, s.matches.len()),
            None if s.query.is_empty() => String::new(),
            None => "no matches".into(),
        };
        let bar = container(
            row![
                text_input("Find in scrollback", &s.query)
                    .id(search_id())
                    .on_input(Msg::SearchInput)
                    .on_submit(Msg::SearchNext)
                    .width(220),
                text(count).size(13).width(70),
                button(text("↑").size(13)).on_press(Msg::SearchPrev),
                button(text("↓").size(13)).on_press(Msg::SearchNext),
                button(text("Aa").size(13))
                    .style(if s.case_sensitive {
                        button::primary
                    } else {
                        button::secondary
                    })
                    .on_press(Msg::SearchCase),
                button(text("×").size(13))
                    .style(button::text)
                    .on_press(Msg::SearchClose),
            ]
            .spacing(6)
            .align_y(iced::Center),
        )
        .padding(8)
        .style(container::rounded_box);
        container(bar)
            .width(Fill)
            .padding([TAB_BAR + 8.0, 12.0])
            .align_right(Fill)
            .align_top(Fill)
            .into()
    }

    fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![
            window::frames().map(|_| Msg::Frame),
            window::resize_events().map(|(_, size)| Msg::Resized(size)),
            window::close_requests().map(|_| Msg::CloseRequested),
            iced::time::every(Duration::from_secs(5)).map(|_| Msg::Autosave),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Msg::Escape),
                _ => None,
            }),
        ];
        if self.divider_drag.is_some() || self.tab_drag.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Msg::PointerMoved(position))
                }
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Msg::PointerReleased)
                }
                _ => None,
            }));
        }
        for (id, pane) in &self.panes {
            subs.push(Subscription::run_with(
                Watch {
                    pane: *id,
                    session: Arc::clone(&pane.session),
                },
                watch,
            ));
        }
        Subscription::batch(subs)
    }
}

fn paste_dialog(p: &PendingPaste) -> Element<'_, Msg> {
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
    center(dialog).into()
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

struct Watch {
    pane: PaneId,
    session: Arc<Session>,
}

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.pane.hash(state);
        (Arc::as_ptr(&self.session) as usize).hash(state);
    }
}

/// Forwards one pane's session events from a blocking thread into the iced runtime.
fn watch(w: &Watch) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let session = Arc::clone(&w.session);
    let pane = w.pane;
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
            if out.send(Msg::Session(pane, e)).await.is_err() {
                break;
            }
        }
    })
}
