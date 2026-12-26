//! The file panel beside an SSH pane: browse the server, download, upload by dropping files.
//!
//! State and drawing live here; the window runs the transfers on worker threads and feeds the
//! results back through [`Panel`] methods.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use crate::press::button;
use iced::widget::{Column, Row, column, container, row, text, text_input};
use iced::{Background, Border, Color, Element, Fill, Length, Theme};
use term_sftp::{Entry, Progress, SftpClient, human_size};

use crate::icons::{Icon, icon};

/// The panel takes this share of the pane's height, at least `MIN_HEIGHT` points.
pub const HEIGHT_SHARE: f32 = 0.5;
pub const MIN_HEIGHT: f32 = 220.0;

/// What the user can do in the panel.
#[derive(Debug, Clone)]
pub enum Msg {
    Open(String),
    Up,
    /// Show this folder: a part of the path was clicked.
    Go(String),
    Refresh,
    Download(String),
    /// A click on a file's name: ask where to save it.
    Save(String),
    /// Ask which files to send.
    PickFiles,
    /// Ask which folder to send.
    PickFolder,
    AskDelete(String),
    ConfirmDelete(String),
    CancelDelete,
    NewFolderInput(String),
    NewFolder,
    NewFolderToggle,
    FilterToggle,
    FilterInput(String),
    Close,
    /// Open a copy of the file in an editor; saves go back to the server.
    Edit(String),
    /// Show the box for a new name or new permissions of an item.
    Change(String, Field),
    ChangeInput(String),
    ChangeSubmit,
    ChangeCancel,
    /// Forget the transfers that have not started.
    DropQueue,
    /// Show the files of this computer beside those of the server, or hide them.
    LocalToggle,
    LocalOpen(String),
    LocalUp,
    LocalGo(String),
    /// Send a file or folder of this computer to the folder shown of the server.
    Send(String),
    /// What to do with names that are already on the server.
    Resolve(Resolution),
}

/// What the box under an item changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Mode,
}

/// The box open under one item.
pub struct Change {
    pub name: String,
    pub field: Field,
    pub value: String,
}

/// The answer to "that name is already there".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Replace,
    KeepBoth,
    Skip,
    Cancel,
}

/// An upload waiting for that answer.
pub struct Conflict {
    pub paths: Vec<PathBuf>,
    /// The names that are taken.
    pub taken: Vec<String>,
}

/// The files of this computer shown beside those of the server.
pub struct Local {
    pub path: PathBuf,
    pub entries: Vec<Entry>,
    pub error: Option<String>,
}

/// Most entries of a local folder that are listed.
const MOST_LOCAL: usize = 2000;

impl Local {
    /// Reads `path`: folders first, then by name.
    pub fn read(path: PathBuf) -> Self {
        let mut entries = Vec::new();
        let error = match std::fs::read_dir(&path) {
            Ok(found) => {
                for item in found.flatten().take(MOST_LOCAL) {
                    let name = item.file_name().to_string_lossy().into_owned();
                    let Ok(kind) = item.file_type() else { continue };
                    let meta = item.metadata().ok();
                    entries.push(Entry {
                        name,
                        is_dir: kind.is_dir(),
                        is_symlink: kind.is_symlink(),
                        size: meta.as_ref().map_or(0, std::fs::Metadata::len),
                        modified: None,
                        mode: None,
                    });
                }
                None
            }
            Err(e) => Some(e.to_string()),
        };
        entries.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
        Self {
            path,
            entries,
            error,
        }
    }
}

/// How the paths of an upload go to the server, given the answer and the names already there:
/// each with the name it gets. Skipped ones are left out.
pub fn resolved(paths: &[PathBuf], there: &[String], how: Resolution) -> Vec<(PathBuf, String)> {
    let mut used: Vec<String> = there.to_vec();
    let mut out = Vec::new();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mut name = name.to_string();
        if used.contains(&name) {
            match how {
                Resolution::Replace => {}
                Resolution::KeepBoth => name = free_name(&name, &used),
                Resolution::Skip | Resolution::Cancel => continue,
            }
        }
        used.push(name.clone());
        out.push((path.clone(), name));
    }
    out
}

/// `name (1).ext`, `name (2).ext`... the first not in `used`.
fn free_name(name: &str, used: &[String]) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|n| !used.contains(n))
        .unwrap_or_else(|| name.to_string())
}

/// Where the panel is in its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Ready,
    Failed(String),
}

/// A transfer in progress.
pub struct Transfer {
    pub label: String,
    pub progress: Arc<Progress>,
    /// Measures how fast it goes, from what was seen while drawing.
    pub meter: std::cell::RefCell<Meter>,
}

/// What a transfer does on its worker thread.
pub type Job =
    Box<dyn FnOnce(Arc<SftpClient>, Arc<Progress>) -> Result<String, String> + Send + 'static>;

/// How far back the speed is measured.
const WINDOW: std::time::Duration = std::time::Duration::from_secs(3);

/// The speed over the last few seconds.
#[derive(Default)]
pub struct Meter {
    seen: std::collections::VecDeque<(std::time::Instant, u64)>,
}

impl Meter {
    /// Notes that `done` bytes have moved by `now`; bytes a second once there is enough to tell.
    pub fn rate(&mut self, now: std::time::Instant, done: u64) -> Option<u64> {
        if self
            .seen
            .back()
            .is_none_or(|(at, _)| now.duration_since(*at).as_millis() >= 200)
        {
            self.seen.push_back((now, done));
        }
        while self.seen.len() > 2 && now.duration_since(self.seen[1].0) >= WINDOW {
            self.seen.pop_front();
        }
        let (from, was) = *self.seen.front()?;
        let span = now.duration_since(from).as_secs_f64();
        (span >= 0.5).then(|| (done.saturating_sub(was) as f64 / span) as u64)
    }
}

/// `4.2 MB/s, 1:05 left`; empty while the speed is not known or nothing moves.
fn pace(rate: Option<u64>, left: u64) -> String {
    let Some(rate) = rate.filter(|r| *r > 0) else {
        return String::new();
    };
    let speed = format!("{}/s", human_size(rate));
    if left == 0 {
        return speed;
    }
    let secs = left.div_ceil(rate);
    let time = if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    };
    format!("{speed}, {}", crate::i18n::trf("{} left", &[&time]))
}

/// How the last transfer ended, kept on screen for a few seconds.
pub struct Outcome {
    pub label: String,
    pub ok: bool,
    pub text: String,
    pub at: std::time::Instant,
}

/// How long the card of a finished transfer stays: a short time when all went well, longer
/// when something failed so it can be read.
pub fn outcome_lifetime(ok: bool) -> std::time::Duration {
    std::time::Duration::from_secs(if ok { 3 } else { 9 })
}

/// One panel.
pub struct Panel {
    pub client: Option<Arc<SftpClient>>,
    pub status: Status,
    pub path: String,
    pub entries: Vec<Entry>,
    pub transfer: Option<Transfer>,
    /// Transfers that start when the one running ends.
    pub queue: std::collections::VecDeque<(String, Job)>,
    pub outcome: Option<Outcome>,
    pub message: Option<String>,
    pub new_folder: String,
    pub confirm_delete: Option<String>,
    /// The filter box is open.
    pub filter_open: bool,
    /// Only names containing this are listed.
    pub filter: String,
    /// The new folder box is open.
    pub new_folder_open: bool,
    /// The item being renamed or given other permissions.
    pub change: Option<Change>,
    /// Files open in an editor.
    pub editing: Vec<crate::sftp_edit::Edited>,
    pub local: Local,
    /// Show this computer's files too, where there is room.
    pub show_local: bool,
    pub conflict: Option<Conflict>,
}

impl Panel {
    pub fn connecting() -> Self {
        Self {
            client: None,
            status: Status::Connecting,
            path: String::new(),
            entries: Vec::new(),
            transfer: None,
            queue: std::collections::VecDeque::new(),
            outcome: None,
            message: None,
            new_folder: String::new(),
            confirm_delete: None,
            filter_open: false,
            filter: String::new(),
            new_folder_open: false,
            change: None,
            editing: Vec::new(),
            local: Local {
                path: PathBuf::new(),
                entries: Vec::new(),
                error: None,
            },
            show_local: true,
            conflict: None,
        }
    }

    /// Full remote path of an item in the current folder.
    pub fn remote(&self, name: &str) -> String {
        term_sftp::join(&self.path, name)
    }
}

/// Percent done, 0 to 100; 0 while the size is not known.
pub fn percent(p: &Progress) -> u32 {
    let total = p.total.load(Ordering::Relaxed);
    if total == 0 {
        return 0;
    }
    let done = p.done.load(Ordering::Relaxed).min(total);
    (done * 100 / total) as u32
}

/// What the card at the top of the pane shows.
pub enum Card<'a> {
    Running(&'a Transfer),
    Ended(&'a Outcome),
}

impl Panel {
    /// The card to show now: the running transfer, or how the last one ended while that is
    /// still fresh.
    pub fn card(&self) -> Option<Card<'_>> {
        if let Some(t) = &self.transfer {
            return Some(Card::Running(t));
        }
        self.outcome
            .as_ref()
            .filter(|o| o.at.elapsed() < outcome_lifetime(o.ok))
            .map(Card::Ended)
    }
}

/// The card that drops down over the top of the pane while a transfer runs, and after it for a
/// moment: what is moving, how far it is, and a thin bar: soft green, red when it failed.
pub fn toast<'a, M: 'a>(card: &Card<'a>, fg: Color) -> Element<'a, M> {
    // The card is drawn over the pane, so its colours go by the pane's text.
    let look = if crate::tokens::luminance(fg) < 0.5 {
        crate::tokens::DAYLIGHT
    } else {
        crate::tokens::MIDNIGHT
    };
    let (label, detail, shown, fraction, colour) = match card {
        Card::Running(t) => {
            let pct = percent(&t.progress);
            let files = t.progress.files_total.load(Ordering::Relaxed);
            let done = t.progress.done.load(Ordering::Relaxed);
            let total = t.progress.total.load(Ordering::Relaxed);
            let rate = t.meter.borrow_mut().rate(std::time::Instant::now(), done);
            let mut parts = Vec::new();
            if files > 1 {
                parts.push(format!(
                    "{} / {} {}",
                    t.progress.files_done.load(Ordering::Relaxed).min(files),
                    files,
                    crate::i18n::tr("files")
                ));
            }
            parts.push(pace(rate, total.saturating_sub(done)));
            parts.retain(|p| !p.is_empty());
            let detail = parts.join(" · ");
            (
                t.label.clone(),
                detail,
                format!("{pct}%"),
                pct as f32,
                look.success,
            )
        }
        Card::Ended(o) if o.ok => (
            o.label.clone(),
            String::new(),
            crate::i18n::tr("Done").to_string(),
            100.0,
            look.success,
        ),
        Card::Ended(o) => (
            o.label.clone(),
            o.text.clone(),
            crate::i18n::tr("Failed").to_string(),
            100.0,
            look.danger,
        ),
    };
    let mut col = Column::new().spacing(8).push(
        row![
            text(label).size(13).width(Fill),
            text(shown).size(13).color(colour),
        ]
        .spacing(8)
        .align_y(iced::Center),
    );
    if !detail.is_empty() {
        col = col.push(text(detail).size(12).color(muted(fg)));
    }
    let bar = iced::widget::progress_bar(0.0..=100.0, fraction)
        .girth(3)
        .style(move |_: &Theme| iced::widget::progress_bar::Style {
            background: Background::Color(Color { a: 0.14, ..fg }),
            bar: Background::Color(colour),
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
        });
    container(col.push(bar))
        .padding([10, 14])
        .width(Length::Fixed(380.0))
        .style(crate::tokens::raised)
        .into()
}

/// A path in `dir` for `name` that does not exist yet: `a.txt`, then `a (1).txt`, `a (2).txt`...
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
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

fn muted(fg: Color) -> Color {
    Color { a: 0.55, ..fg }
}

fn small_button<'a>(i: Icon, fg: Color, msg: Msg) -> Element<'a, Msg> {
    button(icon(i, 12.0).center())
        .width(26)
        .height(24)
        .padding(0)
        .style(move |_: &Theme, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(Color { a: 0.14, ..fg })),
                button::Status::Pressed => Some(Background::Color(Color { a: 0.22, ..fg })),
                _ => None,
            },
            text_color: Color { a: 0.75, ..fg },
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(msg)
        .into()
}

/// A small button that says what it does when pointed at.
fn hinted<'a>(i: Icon, label: &'static str, fg: Color, msg: Msg) -> Element<'a, Msg> {
    iced::widget::tooltip(
        small_button(i, fg, msg),
        container(text(crate::i18n::tr(label)).size(12))
            .padding([4, 8])
            .style(crate::tokens::raised),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}

/// Each folder of a path with the path that leads to it, from the root down. A path that is not
/// absolute stays in one piece.
fn crumbs(path: &str) -> Vec<(String, String)> {
    let Some(rest) = path.strip_prefix('/') else {
        return vec![(path.to_string(), path.to_string())];
    };
    let mut out = vec![("/".to_string(), "/".to_string())];
    let mut so_far = String::new();
    for name in rest.split('/').filter(|n| !n.is_empty()) {
        so_far.push('/');
        so_far.push_str(name);
        out.push((name.to_string(), so_far.clone()));
    }
    out
}

/// The path of the panel, each folder of it a button.
fn breadcrumbs<'a>(path: &str, fg: Color, go: fn(String) -> Msg) -> Element<'a, Msg> {
    let parts = crumbs(path);
    let last = parts.len().saturating_sub(1);
    // A deep path keeps its end, which says where you are.
    let skip = parts.len().saturating_sub(5);
    let mut line = Row::new().align_y(iced::Center);
    if skip > 0 {
        line = line.push(text("\u{2026} ").size(12).color(muted(fg)));
    }
    for (i, (name, full)) in parts.into_iter().enumerate().skip(skip) {
        // The root is its own slash.
        if i > 1 {
            line = line.push(text("/").size(12).color(muted(fg)));
        }
        let here = i == last;
        line = line.push(
            button(
                text(name)
                    .size(12)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([2, 4])
            .style(move |_: &Theme, status| button::Style {
                background: matches!(status, button::Status::Hovered)
                    .then(|| Background::Color(Color { a: 0.12, ..fg })),
                text_color: if here { fg } else { muted(fg) },
                border: Border {
                    radius: 4.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            })
            .on_press(go(full)),
        );
    }
    line.into()
}

/// The box under an item: its new name, or its new permissions as `644`.
fn change_box<'a>(change: &'a Change, fg: Color) -> Element<'a, Msg> {
    let title = match change.field {
        Field::Name => "New name",
        Field::Mode => "Permissions, for example 644",
    };
    row![
        text(crate::i18n::tr(title)).size(12).color(muted(fg)),
        text_input("", &change.value)
            .id(CHANGE_INPUT)
            .size(13)
            .on_input(Msg::ChangeInput)
            .on_submit(Msg::ChangeSubmit)
            .padding([4, 8])
            .style(crate::kit::input)
            .width(Fill),
        small_button(Icon::Check, fg, Msg::ChangeSubmit),
        small_button(Icon::Close, fg, Msg::ChangeCancel),
    ]
    .spacing(8)
    .padding([2, 8])
    .align_y(iced::Center)
    .into()
}

/// The text box for a new name or new permissions.
pub const CHANGE_INPUT: &str = "sftp-change";

/// A time as `2026-12-20 18:17` (UTC), the way the file list shows it.
pub fn format_time(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from a day count (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60
    )
}

/// Permissions as `drwxr-xr-x`.
pub fn format_mode(is_dir: bool, is_link: bool, mode: u32) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_link {
        'l'
    } else if is_dir {
        'd'
    } else {
        '-'
    });
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        s.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    s
}

fn action<'a>(i: Icon, label: &'static str, words: bool, fg: Color, msg: Msg) -> Element<'a, Msg> {
    let pressed = button(
        row![icon(i, 12.0)]
            .push(words.then(|| text(crate::i18n::tr(label)).size(13)))
            .spacing(6)
            .align_y(iced::Center),
    )
    .padding([4, 8])
    .style(move |_: &Theme, status| button::Style {
        background: matches!(status, button::Status::Hovered)
            .then(|| Background::Color(Color { a: 0.12, ..fg })),
        text_color: Color { a: 0.85, ..fg },
        border: Border {
            radius: 6.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press(msg);
    if words {
        return pressed.into();
    }
    // A picture alone says what it does when pointed at.
    iced::widget::tooltip(
        pressed,
        container(text(crate::i18n::tr(label)).size(12))
            .padding([4, 8])
            .style(crate::tokens::raised),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}

/// Narrower than this the panel shows the server only.
const TWO_SIDES: f32 = 760.0;

/// This computer's side: its path and its files, each with a button that sends it.
fn local_side<'a>(local: &'a Local, fg: Color, density: term_config::Density) -> Element<'a, Msg> {
    let shown = local.path.to_string_lossy().replace('\\', "/");
    let path = row![
        small_button(Icon::ArrowUp, fg, Msg::LocalUp),
        text(crate::i18n::tr("This computer"))
            .size(12)
            .color(muted(fg)),
        container(breadcrumbs(&shown, fg, Msg::LocalGo))
            .width(Fill)
            .clip(true),
    ]
    .spacing(6)
    .align_y(iced::Center);
    let mut list = Column::new().spacing(1);
    for e in &local.entries {
        let kind = if e.is_dir {
            Icon::Folder
        } else if e.is_symlink {
            Icon::Link
        } else {
            Icon::File
        };
        let label = row![
            icon(kind, 14.0).color(muted(fg)).width(22),
            container(
                text(e.name.as_str())
                    .size(14)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(Fill)
            .clip(true),
            text(if e.is_dir {
                String::new()
            } else {
                human_size(e.size)
            })
            .size(12)
            .color(muted(fg))
            .width(70),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let mut open = button(label)
            .width(Fill)
            .padding([density.pick(2, 6, 10), 8])
            .style(row_style(fg));
        if e.is_dir {
            open = open.on_press(Msg::LocalOpen(e.name.clone()));
        }
        let mut line = Row::new().align_y(iced::Center).push(open);
        // Links are not sent, so they get no button.
        line = line.push(if e.is_symlink {
            container(text("")).width(26).into()
        } else {
            hinted(
                Icon::ArrowRight,
                "Send to the server",
                fg,
                Msg::Send(e.name.clone()),
            )
        });
        list = list.push(line);
    }
    if let Some(why) = &local.error {
        list = list.push(text(why.as_str()).size(12).style(crate::kit::danger_text));
    } else if local.entries.is_empty() {
        list = list.push(
            text(crate::i18n::tr("Empty folder"))
                .size(12)
                .color(muted(fg)),
        );
    }
    column![path, crate::tokens::vscroll(list).height(Fill)]
        .spacing(8)
        .into()
}

fn row_style(fg: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered)
            .then(|| Background::Color(Color { a: 0.08, ..fg })),
        text_color: fg,
        border: Border {
            radius: 4.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The question about names that are already on the server.
fn conflict_box<'a>(conflict: &'a Conflict, fg: Color) -> Element<'a, Msg> {
    let title = match conflict.taken.as_slice() {
        [one] => crate::i18n::trf("“{}” is already on the server", &[one]),
        many => crate::i18n::trf(
            "{} names are already on the server",
            &[&many.len().to_string()],
        ),
    };
    let mut names = conflict.taken.iter().take(4).cloned().collect::<Vec<_>>();
    if conflict.taken.len() > names.len() {
        names.push("\u{2026}".to_string());
    }
    let choice = |label: &'static str, how: Resolution| {
        button(text(crate::i18n::tr(label)).size(12))
            .padding([5, 10])
            .style(match how {
                Resolution::Replace => crate::kit::danger,
                Resolution::KeepBoth => crate::kit::primary,
                _ => crate::kit::secondary,
            })
            .on_press(Msg::Resolve(how))
    };
    let mut col = Column::new().spacing(8).push(text(title).size(14));
    if conflict.taken.len() > 1 {
        col = col.push(text(names.join(", ")).size(12).color(muted(fg)));
    }
    col = col
        .push(
            text(crate::i18n::tr(
                "Replace writes over what is on the server. A folder is merged and its files replaced.",
            ))
            .size(12)
            .color(muted(fg)),
        )
        .push(
            row![
                choice("Cancel", Resolution::Cancel),
                choice("Skip", Resolution::Skip),
                choice("Replace", Resolution::Replace),
                choice("Keep both", Resolution::KeepBoth),
            ]
            .spacing(8)
            .wrap(),
        );
    container(col)
        .padding(12)
        .width(Fill)
        .style(crate::tokens::raised)
        .into()
}

/// Draws the panel as a dock along the bottom of the pane.
pub fn view<'a>(
    panel: &'a Panel,
    fg: Color,
    chrome: Color,
    (width, height): (f32, f32),
    density: term_config::Density,
) -> Element<'a, Msg> {
    let two = panel.show_local && width >= TWO_SIDES;
    let room = width;
    // Each side gets half.
    let width = if two { width / 2.0 } else { width };
    // A narrow panel drops the words from its buttons, then the less needed columns.
    let words = room >= 720.0;
    let (show_date, show_mode) = (width >= 520.0, width >= 640.0);
    // Narrower still, the buttons of a file go under its name, which they would leave no room.
    let under = width < 420.0;
    let action = |i, label, fg, msg| action(i, label, words, fg, msg);
    let accent = crate::tokens::Tokens::for_background(chrome).accent;
    let header = row![
        text("SFTP").size(14).color(accent).font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::DEFAULT
        }),
        container(text("")).width(Fill),
    ]
    .push((room >= TWO_SIDES).then(|| {
        action(
            Icon::Window,
            if panel.show_local {
                "Hide this computer"
            } else {
                "Show this computer"
            },
            fg,
            Msg::LocalToggle,
        )
    }))
    .extend([
        action(Icon::Refresh, "Refresh", fg, Msg::Refresh),
        action(Icon::File, "Upload files", fg, Msg::PickFiles),
        action(Icon::Folder, "Upload folder", fg, Msg::PickFolder),
        action(Icon::Filter, "Filter", fg, Msg::FilterToggle),
        action(Icon::Plus, "Create directory", fg, Msg::NewFolderToggle),
        small_button(Icon::Close, fg, Msg::Close),
    ])
    .spacing(6)
    .align_y(iced::Center);
    let path = row![
        small_button(Icon::ArrowUp, fg, Msg::Up),
        // Whose files these are: the panel shows the far side only.
        text(crate::i18n::tr("On the server"))
            .size(12)
            .color(muted(fg)),
        container(breadcrumbs(&panel.path, fg, Msg::Go))
            .width(Fill)
            .clip(true),
    ]
    .spacing(6)
    .align_y(iced::Center);

    let body: Element<'a, Msg> = match &panel.status {
        Status::Connecting => text(crate::i18n::tr("Opening the file service..."))
            .size(13)
            .color(muted(fg))
            .into(),
        Status::Failed(why) => text(crate::i18n::trf("Cannot open files: {}", &[why]))
            .size(13)
            .style(crate::kit::danger_text)
            .into(),
        Status::Ready => {
            let needle = panel.filter.to_lowercase();
            let mut list = Column::new().spacing(1);
            for e in panel
                .entries
                .iter()
                .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
            {
                let kind = if e.is_dir {
                    Icon::Folder
                } else if e.is_symlink {
                    Icon::Link
                } else {
                    Icon::File
                };
                let name = e.name.clone();
                let folder_tint = if e.is_dir { accent } else { muted(fg) };
                let label = row![
                    icon(kind, 14.0).color(folder_tint).width(22),
                    container(
                        text(e.name.as_str())
                            .size(14)
                            .wrapping(iced::widget::text::Wrapping::None),
                    )
                    .width(Fill)
                    .clip(true),
                    text(if e.is_dir {
                        String::new()
                    } else {
                        human_size(e.size)
                    })
                    .size(12)
                    .color(muted(fg))
                    .width(if under { 56 } else { 70 }),
                ]
                .push(show_date.then(|| {
                    text(e.modified.map(format_time).unwrap_or_default())
                        .size(12)
                        .color(muted(fg))
                        .width(130)
                }))
                .push(show_mode.then(|| {
                    text(
                        e.mode
                            .map(|m| format_mode(e.is_dir, e.is_symlink, m))
                            .unwrap_or_default(),
                    )
                    .size(12)
                    .font(iced::Font::MONOSPACE)
                    .color(muted(fg))
                    .width(90)
                }))
                .spacing(8)
                .align_y(iced::Center);
                let open = button(label)
                    .width(Fill)
                    .padding([density.pick(2, 6, 10), 8])
                    .style(row_style(fg))
                    .on_press(if e.is_dir {
                        Msg::Open(name.clone())
                    } else {
                        Msg::Save(name.clone())
                    });
                let mut line = Row::new().align_y(iced::Center);
                if !e.is_symlink {
                    // Folders keep the place, so that the columns of all rows line up.
                    line = line.push(if e.is_dir {
                        container(text("")).width(26).into()
                    } else {
                        hinted(Icon::Pencil, "Edit", fg, Msg::Edit(name.clone()))
                    });
                    line = line.push(hinted(
                        Icon::Rename,
                        "Rename",
                        fg,
                        Msg::Change(name.clone(), Field::Name),
                    ));
                    line = line.push(hinted(
                        Icon::Key,
                        "Permissions",
                        fg,
                        Msg::Change(name.clone(), Field::Mode),
                    ));
                    line = line.push(hinted(
                        Icon::Download,
                        "Download",
                        fg,
                        Msg::Download(name.clone()),
                    ));
                } else {
                    // A link has only the trash button: the same place as the other four.
                    line = line.push(container(text("")).width(26 * 4));
                }
                if panel.confirm_delete.as_deref() == Some(e.name.as_str()) {
                    line = line.push(
                        button(text(crate::i18n::tr("Delete?")).size(11))
                            .padding([3, 6])
                            .style(crate::kit::danger)
                            .on_press(Msg::ConfirmDelete(e.name.clone())),
                    );
                    line = line.push(small_button(Icon::Close, fg, Msg::CancelDelete));
                } else {
                    line = line.push(small_button(
                        Icon::Trash,
                        fg,
                        Msg::AskDelete(e.name.clone()),
                    ));
                }
                list = if under {
                    let buttons = row![container(text("")).width(Fill), line];
                    list.push(open).push(buttons)
                } else {
                    let mut whole = Row::new().align_y(iced::Center).push(open);
                    whole = whole.push(line);
                    list.push(whole)
                };
                if let Some(change) = panel.change.as_ref().filter(|c| c.name == e.name) {
                    list = list.push(change_box(change, fg));
                }
            }
            if panel.entries.is_empty() {
                list = list.push(
                    text(crate::i18n::tr("Empty folder"))
                        .size(12)
                        .color(muted(fg)),
                );
            }
            crate::tokens::vscroll(list).height(Fill).into()
        }
    };

    let status_line: Element<'a, Msg> = match (&panel.transfer, &panel.message) {
        (Some(t), _) => {
            let running = text(format!("{} {}%", t.label, percent(&t.progress))).size(12);
            let mut line = row![running].spacing(8).align_y(iced::Center);
            if !panel.queue.is_empty() {
                let count = panel.queue.len().to_string();
                line = line
                    .push(
                        text(crate::i18n::trf("Waiting: {}", &[&count]))
                            .size(12)
                            .color(muted(fg)),
                    )
                    .push(hinted(
                        Icon::Close,
                        "Do not start the waiting ones",
                        fg,
                        Msg::DropQueue,
                    ));
            }
            line.into()
        }
        (None, Some(m)) => text(m.as_str()).size(12).color(muted(fg)).into(),
        _ => text(crate::i18n::tr("Drop files here to upload"))
            .size(12)
            .color(muted(fg))
            .into(),
    };
    let mut col = Column::new().spacing(8).height(Fill).push(header);
    if panel.filter_open {
        col = col.push(
            text_input(crate::i18n::tr("Filter"), &panel.filter)
                .size(13)
                .on_input(Msg::FilterInput)
                .padding([5, 8])
                .style(crate::kit::input),
        );
    }
    if panel.new_folder_open {
        col = col.push(
            row![
                text_input(crate::i18n::tr("New folder"), &panel.new_folder)
                    .size(13)
                    .on_input(Msg::NewFolderInput)
                    .on_submit(Msg::NewFolder)
                    .padding([5, 8])
                    .style(crate::kit::input)
                    .width(Fill),
                small_button(Icon::Plus, fg, Msg::NewFolder),
            ]
            .spacing(4)
            .align_y(iced::Center),
        );
    }
    if let Some(conflict) = &panel.conflict {
        col = col.push(conflict_box(conflict, fg));
    }
    let server = column![path, body].spacing(8).width(Fill).height(Fill);
    let sides: Element<'a, Msg> = if two {
        row![
            container(local_side(&panel.local, fg, density)).width(Fill),
            crate::kit::vline(),
            server,
        ]
        .spacing(10)
        .height(Fill)
        .into()
    } else {
        server.into()
    };
    col = col.push(sides).push(status_line);

    container(col)
        .padding([10, 16])
        .width(Fill)
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 1.0,
                ..crate::tokens::Tokens::for_background(chrome).surface_0
            })),
            border: Border {
                color: Color { a: 0.15, ..fg },
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_folder_of_a_path_can_be_gone_to() {
        let full: Vec<String> = super::crumbs("/etc/nginx")
            .into_iter()
            .map(|c| c.1)
            .collect();
        assert_eq!(full, ["/", "/etc", "/etc/nginx"]);
        assert_eq!(super::crumbs("/").len(), 1);
        assert_eq!(super::crumbs("."), [(".".to_string(), ".".to_string())]);
    }

    use super::*;

    #[test]
    fn a_taken_name_is_replaced_kept_beside_or_skipped() {
        let paths = [PathBuf::from("/x/a.txt"), PathBuf::from("/x/b")];
        let there = ["a.txt".to_string(), "a (1).txt".to_string()];
        let names = |how| {
            resolved(&paths, &there, how)
                .into_iter()
                .map(|p| p.1)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Resolution::Replace), ["a.txt", "b"]);
        assert_eq!(names(Resolution::KeepBoth), ["a (2).txt", "b"]);
        assert_eq!(names(Resolution::Skip), ["b"]);
    }

    #[test]
    fn the_speed_is_of_the_last_seconds() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut meter = Meter::default();
        assert_eq!(meter.rate(at(0), 0), None);
        assert_eq!(meter.rate(at(1000), 500), Some(500));
        // A stall pulls the figure down once the fast start has left the window.
        for s in 2..=8 {
            meter.rate(at(s * 1000), 500);
        }
        assert_eq!(meter.rate(at(9000), 500), Some(0));
        assert_eq!(pace(Some(0), 10), "");
        assert!(pace(Some(1024), 1024 * 65).contains("1:05"));
    }

    #[test]
    fn percent_handles_unknown_and_overshoot() {
        let p = Progress::default();
        assert_eq!(percent(&p), 0);
        p.total.store(200, Ordering::Relaxed);
        p.done.store(50, Ordering::Relaxed);
        assert_eq!(percent(&p), 25);
        p.done.store(999, Ordering::Relaxed);
        assert_eq!(percent(&p), 100);
    }

    #[test]
    fn downloads_never_overwrite_what_is_there() {
        let dir = tempfile::tempdir().expect("dir");
        let first = unique_path(dir.path(), "a.tar.gz");
        assert_eq!(first, dir.path().join("a.tar.gz"));
        std::fs::write(&first, "x").expect("write");
        let second = unique_path(dir.path(), "a.tar.gz");
        assert_eq!(second, dir.path().join("a.tar (1).gz"));
        std::fs::write(&second, "x").expect("write");
        assert_eq!(
            unique_path(dir.path(), "a.tar.gz"),
            dir.path().join("a.tar (2).gz")
        );
        std::fs::write(dir.path().join("noext"), "x").expect("write");
        assert_eq!(
            unique_path(dir.path(), "noext"),
            dir.path().join("noext (1)")
        );
        std::fs::write(dir.path().join(".hidden"), "x").expect("write");
        assert_eq!(
            unique_path(dir.path(), ".hidden"),
            dir.path().join(".hidden (1)")
        );
    }

    #[test]
    fn times_and_modes_are_shown_like_ls() {
        assert_eq!(format_time(0), "1970-01-01 00:00");
        assert_eq!(format_time(1_766_254_626), "2025-12-20 18:17");
        assert_eq!(format_time(951_782_400), "2000-02-29 00:00");
        assert_eq!(format_mode(true, false, 0o755), "drwxr-xr-x");
        assert_eq!(format_mode(false, false, 0o640), "-rw-r-----");
        assert_eq!(format_mode(false, true, 0o777), "lrwxrwxrwx");
    }

    #[test]
    fn a_finished_transfer_leaves_a_card_that_expires() {
        let mut panel = Panel::connecting();
        assert!(panel.card().is_none());
        panel.outcome = Some(Outcome {
            label: "Uploading a".into(),
            ok: false,
            text: "no space".into(),
            at: std::time::Instant::now(),
        });
        assert!(matches!(panel.card(), Some(Card::Ended(o)) if !o.ok));
        // A good result is shown for less time than a failure.
        assert!(outcome_lifetime(true) < outcome_lifetime(false));
        if let Some(o) = &mut panel.outcome {
            o.at = std::time::Instant::now()
                .checked_sub(outcome_lifetime(false) + std::time::Duration::from_secs(1))
                .expect("a past time");
        }
        assert!(panel.card().is_none());
    }

    #[test]
    fn remote_paths_join_the_current_folder() {
        let mut p = Panel::connecting();
        p.path = "/srv/data".into();
        assert_eq!(p.remote("a.log"), "/srv/data/a.log");
    }
}
