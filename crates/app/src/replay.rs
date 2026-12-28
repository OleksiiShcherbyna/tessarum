//! Recordings of sessions: the list of them with a search through what they show, and the bar
//! of the tab that plays one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::press::button;
use iced::widget::{Column, column, container, row, slider, text};
use iced::{Color, Element, Fill, Theme};
use term_core::{Cast, Replay};

use crate::icons::{Icon, icon};
use crate::kit;

/// The start of the profile name of a tab that plays a recording; the file follows.
pub const PROFILE: &str = "replay:";
/// Most matches listed.
const MAX_HITS: usize = 100;
/// Most characters of a recording shown to the model: the start and, mostly, the end.
const HEAD: usize = 4_000;
const TAIL: usize = 10_000;

pub const SUMMARY_QUESTION: &str = "This is the text of a recorded terminal session. Say briefly what was done in it: the steps in order, what was changed on the machine, what failed and what was left unfinished.";

/// One recording in the list.
#[derive(Debug, Clone)]
pub struct File {
    pub path: PathBuf,
    pub name: String,
    pub about: String,
}

/// One line of a recording that holds what was searched for.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub path: PathBuf,
    pub name: String,
    pub at: f64,
    pub line: String,
}

/// The window with the recordings.
#[derive(Default)]
pub struct Library {
    pub query: String,
    pub files: Vec<File>,
    pub hits: Vec<Hit>,
    pub searching: bool,
    /// Which search the next answer belongs to.
    pub ticket: u64,
}

/// What a tab that plays a recording keeps.
pub struct Player {
    pub replay: Arc<Replay>,
    pub query: String,
    pub lines: Vec<(f64, String)>,
    pub missing: bool,
}

impl Player {
    pub fn new(replay: Arc<Replay>) -> Self {
        Player {
            lines: replay.cast().lines(),
            replay,
            query: String::new(),
            missing: false,
        }
    }

    /// Goes to the next place after the one shown where the words were printed, from the start
    /// again after the last.
    pub fn find(&mut self) {
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            return;
        }
        let here = self.replay.position();
        let holds = |l: &&(f64, String)| l.1.to_lowercase().contains(&query);
        let next = self
            .lines
            .iter()
            .filter(holds)
            .find(|l| end_of(&self.replay, l.0) > here + 0.001)
            .or_else(|| self.lines.iter().find(holds));
        self.missing = next.is_none();
        if let Some(line) = next {
            let at = end_of(&self.replay, line.0);
            if self.replay.playing() {
                self.replay.toggle();
            }
            self.replay.seek(at);
        }
    }

    /// The text of the recording, cut to what a model is asked about.
    pub fn told(&self) -> String {
        let all: Vec<&str> = self.lines.iter().map(|l| l.1.as_str()).collect();
        cut(&all.join("\n"))
    }
}

/// A line is begun at one moment and finished a little later: show it finished.
fn end_of(replay: &Replay, begun: f64) -> f64 {
    let events = &replay.cast().events;
    let from = events.partition_point(|e| e.0 < begun);
    events[from..]
        .iter()
        .find(|e| e.1.contains('\n'))
        .map_or(begun, |e| e.0)
}

fn cut(text: &str) -> String {
    let count = text.chars().count();
    if count <= HEAD + TAIL {
        return text.to_string();
    }
    let head: String = text.chars().take(HEAD).collect();
    let tail: String = text.chars().skip(count - TAIL).collect();
    format!("{head}\n[...]\n{tail}")
}

/// `1:02:03`, or `2:03` under an hour.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

/// The date and time (UTC) of seconds since 1970.
fn date(stamp: u64) -> String {
    let days = (stamp / 86_400) as i64 + 719_468;
    let era = days / 146_097;
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year}-{month:02}-{day:02} {:02}:{:02} UTC",
        stamp / 3600 % 24,
        stamp / 60 % 60
    )
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The recordings of a folder, newest first.
pub fn list(folder: &Path) -> Vec<File> {
    let mut found: Vec<(std::time::SystemTime, File)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("cast"))
        })
        .filter_map(|path| {
            let meta = std::fs::metadata(&path).ok()?;
            let changed = meta.modified().ok()?;
            let stamp = changed
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let name = stem(&path);
            // The number at the end of the name is the time it began; the date says it better.
            let name = match name.rsplit_once('-') {
                Some((head, tail)) if tail.len() >= 9 && tail.parse::<u64>().is_ok() => {
                    head.to_string()
                }
                _ => name,
            };
            let about = format!("{}, {} KB", date(stamp), meta.len().div_ceil(1024));
            Some((changed, File { path, name, about }))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().map(|f| f.1).collect()
}

/// The lines of the recordings that hold the words, newest recording first.
pub fn search(files: &[File], query: &str, pause: f64) -> Vec<Hit> {
    let query = query.trim().to_lowercase();
    let mut hits = Vec::new();
    if query.is_empty() {
        return hits;
    }
    for file in files {
        let Ok(cast) = Cast::read(&file.path, pause) else {
            continue;
        };
        for (at, line) in cast.lines() {
            if line.to_lowercase().contains(&query) {
                hits.push(Hit {
                    path: file.path.clone(),
                    name: file.name.clone(),
                    at,
                    line: line.chars().take(160).collect(),
                });
                if hits.len() >= MAX_HITS {
                    return hits;
                }
            }
        }
    }
    hits
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The list of recordings was closed.
    Close,
    Query(String),
    Found(u64, Vec<Hit>),
    /// Play a file from a second.
    Open(PathBuf, f64),
    Folder,
    /// The rest come from the bar of a tab, by its pane.
    Toggle(u64),
    Seek(u64, f64),
    Speed(u64),
    PaneQuery(u64, String),
    FindNext(u64),
    Summary(u64),
    List,
}

/// The speed after this one, round and round.
pub fn faster(speed: f64) -> f64 {
    if speed < 2.0 {
        2.0
    } else if speed < 4.0 {
        4.0
    } else if speed < 16.0 {
        16.0
    } else {
        1.0
    }
}

pub fn library_view<'a>(library: &'a Library, theme: &Theme) -> Element<'a, Msg> {
    let tk = kit::tk(theme);
    let entry = |title: String, under: String, message: Msg| {
        button(
            column![
                text(title)
                    .size(13)
                    .wrapping(iced::widget::text::Wrapping::None),
                text(under).size(11).color(tk.text_secondary),
            ]
            .spacing(2)
            .width(Fill)
            .clip(true),
        )
        .width(Fill)
        .padding([6, 8])
        .style(kit::ghost)
        .on_press(message)
    };
    let mut body = Column::new().spacing(2).width(Fill);
    if library.query.trim().is_empty() {
        for file in &library.files {
            body = body.push(entry(
                file.name.clone(),
                file.about.clone(),
                Msg::Open(file.path.clone(), 0.0),
            ));
        }
    } else {
        for hit in &library.hits {
            body = body.push(entry(
                hit.line.clone(),
                format!("{}, {}", hit.name, clock(hit.at)),
                Msg::Open(hit.path.clone(), hit.at),
            ));
        }
    }
    let empty = if library.files.is_empty() {
        Some("No recordings yet. Record a tab from the command palette.")
    } else if library.searching {
        Some("Searching...")
    } else if !library.query.trim().is_empty() && library.hits.is_empty() {
        Some("Nothing found.")
    } else {
        None
    };
    if let Some(words) = empty {
        body = body.push(
            container(
                text(crate::i18n::tr(words))
                    .size(12)
                    .color(tk.text_secondary),
            )
            .padding(8),
        );
    }
    let head = row![
        text(crate::i18n::tr("Recordings")).size(15).width(Fill),
        button(text(crate::i18n::tr("Open folder")).size(12))
            .padding([3, 8])
            .style(kit::ghost)
            .on_press(Msg::Folder),
        button(icon(Icon::Close, 12.0))
            .padding([5, 8])
            .style(kit::ghost)
            .on_press(Msg::Close),
    ]
    .spacing(6)
    .align_y(iced::Center);
    column![
        head,
        crate::kit::text_input(crate::i18n::tr("Search all recordings"), &library.query)
            .id(search_id())
            .size(13)
            .on_input(Msg::Query),
        container(crate::tokens::vscroll(body)).height(360),
    ]
    .spacing(8)
    .into()
}

pub fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("replay-search")
}

/// The bar above a tab that plays a recording.
pub fn bar<'a>(pane: u64, player: &'a Player, width: f32, fg: Color) -> Element<'a, Msg> {
    let replay = &player.replay;
    let (position, length) = (replay.position(), replay.cast().duration());
    let flat = move |_: &Theme, status| {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            text_color: fg,
            background: over.then(|| Color { a: 0.12, ..fg }.into()),
            border: iced::Border {
                radius: 6.0.into(),
                ..iced::Border::default()
            },
            ..button::Style::default()
        }
    };
    let glyph = |g: Icon, label: &'static str, message: Msg| {
        kit::hint(
            button(icon(g, 11.0))
                .padding([4, 8])
                .style(flat)
                .on_press(message),
            label,
            None,
        )
    };
    let play = if replay.playing() {
        glyph(Icon::Pause, "Pause", Msg::Toggle(pane))
    } else {
        glyph(Icon::Play, "Play", Msg::Toggle(pane))
    };
    // A narrow pane keeps what steers the playing and drops the search.
    let wide = width >= 620.0;
    let mut r = row![
        play,
        text(format!("{} / {}", clock(position), clock(length)))
            .size(12)
            .wrapping(iced::widget::text::Wrapping::None),
        slider(0.0..=length.max(0.1), position, move |to| Msg::Seek(
            pane, to
        ))
        .step(0.1)
        .width(Fill),
        button(text(format!("{}x", replay.speed())).size(12))
            .padding([3, 8])
            .style(flat)
            .on_press(Msg::Speed(pane)),
    ]
    .spacing(8)
    .align_y(iced::Center);
    if wide {
        let mut input = crate::kit::text_input(crate::i18n::tr("Find"), &player.query)
            .size(12)
            .padding([2, 8])
            .width(150)
            .on_input(move |q| Msg::PaneQuery(pane, q))
            .on_submit(Msg::FindNext(pane));
        if player.missing {
            input = input.style(|theme: &Theme, status| {
                let mut style = crate::kit::input(theme, status);
                style.border.color = crate::kit::tk(theme).danger;
                style
            });
        }
        r = r.push(input);
    }
    r = r
        .push(glyph(Icon::Agent, "What was done here", Msg::Summary(pane)))
        .push(glyph(Icon::File, "Recordings", Msg::List));
    container(r).width(width).padding([0, 12]).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_dates_are_written_out() {
        assert_eq!(clock(62.9), "1:02");
        assert_eq!(clock(3_723.0), "1:02:03");
        assert_eq!(date(0), "1970-01-01 00:00 UTC");
        assert_eq!(date(1_798_027_500), "2026-12-23 12:05 UTC");
    }

    #[test]
    fn recordings_are_listed_searched_and_stepped_through() {
        let dir = tempfile::tempdir().expect("dir");
        let cast = "{\"version\":2,\"width\":80,\"height\":24}\n[1.0,\"o\",\"apt \"]\n[1.5,\"o\",\"install nginx\\r\\n\"]\n[3.0,\"o\",\"nginx ready\\r\\n\"]\n";
        std::fs::write(dir.path().join("web-1798027500.cast"), cast).expect("write");
        std::fs::write(dir.path().join("notes.txt"), "nginx").expect("write");
        let files = list(dir.path());
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "web");
        let hits = search(&files, "NGINX", 2.0);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line, "apt install nginx");

        let replay = Arc::new(Replay::new(
            Arc::new(Cast::read(&files[0].path, 2.0).expect("read")),
            0.0,
        ));
        replay.toggle();
        let mut player = Player::new(replay);
        player.query = "nginx".into();
        player.find();
        assert!((player.replay.position() - 1.5).abs() < 1e-9);
        player.find();
        assert!((player.replay.position() - 3.0).abs() < 1e-9);
        player.find();
        assert!((player.replay.position() - 1.5).abs() < 1e-9, "round again");
        player.query = "absent".into();
        player.find();
        assert!(player.missing);
    }

    #[test]
    fn a_long_recording_keeps_its_start_and_end() {
        let text = format!("start{}end", "x".repeat(40_000));
        let cut = cut(&text);
        assert!(cut.starts_with("start") && cut.ends_with("end"));
        assert!(cut.chars().count() < 15_000);
    }
}
