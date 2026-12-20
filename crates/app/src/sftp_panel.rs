//! The file panel beside an SSH pane: browse the server, download, upload by dropping files.
//!
//! State and drawing live here; the window runs the transfers on worker threads and feeds the
//! results back through [`Panel`] methods.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use iced::widget::{Column, Row, button, column, container, row, scrollable, text, text_input};
use iced::{Background, Border, Color, Element, Fill, Length, Theme};
use term_sftp::{Entry, Progress, SftpClient, human_size};

use crate::icons::{Icon, icon};

/// Width of the panel.
pub const WIDTH: f32 = 340.0;

/// What the user can do in the panel.
#[derive(Debug, Clone)]
pub enum Msg {
    Open(String),
    Up,
    Refresh,
    Download(String),
    AskDelete(String),
    ConfirmDelete(String),
    CancelDelete,
    NewFolderInput(String),
    NewFolder,
    Close,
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
}

/// One panel.
pub struct Panel {
    pub client: Option<Arc<SftpClient>>,
    pub status: Status,
    pub path: String,
    pub entries: Vec<Entry>,
    pub transfer: Option<Transfer>,
    pub message: Option<String>,
    pub new_folder: String,
    pub confirm_delete: Option<String>,
}

impl Panel {
    pub fn connecting() -> Self {
        Self {
            client: None,
            status: Status::Connecting,
            path: String::new(),
            entries: Vec::new(),
            transfer: None,
            message: None,
            new_folder: String::new(),
            confirm_delete: None,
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

/// Draws the panel.
pub fn view<'a>(panel: &'a Panel, fg: Color, chrome: Color, height: f32) -> Element<'a, Msg> {
    let header = row![
        small_button(Icon::ArrowUp, fg, Msg::Up),
        small_button(Icon::Refresh, fg, Msg::Refresh),
        text(panel.path.as_str())
            .size(12)
            .width(Fill)
            .wrapping(iced::widget::text::Wrapping::None),
        small_button(Icon::Close, fg, Msg::Close),
    ]
    .spacing(4)
    .align_y(iced::Center);

    let body: Element<'a, Msg> = match &panel.status {
        Status::Connecting => text(crate::i18n::tr("Opening the file service..."))
            .size(13)
            .color(muted(fg))
            .into(),
        Status::Failed(why) => text(format!("Cannot open files: {why}"))
            .size(13)
            .color(Color::from_rgb8(0xd9, 0x53, 0x4f))
            .into(),
        Status::Ready => {
            let mut list = Column::new().spacing(1);
            for e in &panel.entries {
                let kind = if e.is_dir {
                    Icon::Folder
                } else if e.is_symlink {
                    Icon::Link
                } else {
                    Icon::File
                };
                let name = e.name.clone();
                let label = row![
                    icon(kind, 13.0).color(muted(fg)).width(18),
                    text(e.name.as_str())
                        .size(13)
                        .width(Fill)
                        .wrapping(iced::widget::text::Wrapping::None),
                    text(if e.is_dir {
                        String::new()
                    } else {
                        human_size(e.size)
                    })
                    .size(11)
                    .color(muted(fg)),
                ]
                .spacing(8)
                .align_y(iced::Center);
                let open = button(label)
                    .width(Fill)
                    .padding([3, 6])
                    .style(move |_: &Theme, status| button::Style {
                        background: matches!(status, button::Status::Hovered)
                            .then(|| Background::Color(Color { a: 0.08, ..fg })),
                        text_color: fg,
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..button::Style::default()
                    })
                    .on_press_maybe(e.is_dir.then(|| Msg::Open(name.clone())));
                let mut line = Row::new().align_y(iced::Center).push(open);
                if !e.is_dir {
                    line = line.push(small_button(
                        Icon::Download,
                        fg,
                        Msg::Download(e.name.clone()),
                    ));
                }
                if panel.confirm_delete.as_deref() == Some(e.name.as_str()) {
                    line = line.push(
                        button(text("Delete?").size(11))
                            .padding([3, 6])
                            .style(button::danger)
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
                list = list.push(line);
            }
            if panel.entries.is_empty() {
                list = list.push(
                    text(crate::i18n::tr("Empty folder"))
                        .size(12)
                        .color(muted(fg)),
                );
            }
            scrollable(list).height(Fill).into()
        }
    };

    let status_line: Element<'a, Msg> = match (&panel.transfer, &panel.message) {
        (Some(t), _) => text(format!("{} {}%", t.label, percent(&t.progress)))
            .size(12)
            .into(),
        (None, Some(m)) => text(m.as_str()).size(12).color(muted(fg)).into(),
        _ => text(crate::i18n::tr("Drop files here to upload"))
            .size(12)
            .color(muted(fg))
            .into(),
    };
    let new_folder = row![
        text_input(crate::i18n::tr("New folder"), &panel.new_folder)
            .size(12)
            .on_input(Msg::NewFolderInput)
            .on_submit(Msg::NewFolder)
            .width(Fill),
        small_button(Icon::Plus, fg, Msg::NewFolder),
    ]
    .spacing(4)
    .align_y(iced::Center);

    container(
        column![header, body, new_folder, status_line]
            .spacing(8)
            .height(Fill),
    )
    .padding(10)
    .width(Length::Fixed(WIDTH))
    .height(Length::Fixed(height))
    .style(move |_| container::Style {
        background: Some(Background::Color(chrome)),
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
    use super::*;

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
    fn remote_paths_join_the_current_folder() {
        let mut p = Panel::connecting();
        p.path = "/srv/data".into();
        assert_eq!(p.remote("a.log"), "/srv/data/a.log");
    }
}
