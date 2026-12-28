//! Runbooks: Markdown files whose commands run one at a time, each by its own button, in the
//! terminal in front. The files are the user's: a folder that can be kept in a repository and
//! shared.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::press::button;
use iced::widget::{Column, column, container, rich_text, row, text};
use iced::{Background, Border, Element, Fill, Font, Theme};

use crate::answer::Block;
use crate::icons::{Icon, icon};
use crate::kit;
use crate::tokens::radius;

/// Larger files are not runbooks.
const MAX_BYTES: u64 = 256 * 1024;
/// Most files listed.
const MAX_FILES: usize = 200;

/// What "New runbook" writes.
const EXAMPLE: &str = "# Check a web server\n\nEach command below has its own button. A blank such as `{?service}` is asked for once.\n\n## Is it running?\n\n```bash\nsystemctl is-active {?service}\nsystemctl status {?service} --no-pager\n```\n\n## What did it say?\n\n```bash\njournalctl -u {?service} -n 50 --no-pager\n```\n\n## Disk and load\n\n```bash\ndf -h\nuptime\n```\n";

/// One piece of a runbook.
#[derive(Debug, PartialEq)]
pub enum Part {
    /// Words to read.
    Words(Block),
    /// A command with its button.
    Step(String),
}

/// The commands of a code block, one to a button. A line that ends with `\` goes on; comments
/// are words; a block with a here-document stays whole.
fn steps(code: &str) -> Vec<Part> {
    if code.contains("<<") {
        return vec![Part::Step(code.trim_end().to_string())];
    }
    let mut out = Vec::new();
    let mut command = String::new();
    for line in code.lines() {
        let line = line.trim_end();
        if command.is_empty() {
            if line.trim().is_empty() {
                continue;
            }
            if let Some(note) = line.trim_start().strip_prefix('#') {
                out.push(Part::Words(Block::Para(note.trim().to_string())));
                continue;
            }
        } else {
            command.push('\n');
        }
        command.push_str(line);
        if !line.ends_with('\\') {
            out.push(Part::Step(std::mem::take(&mut command)));
        }
    }
    if !command.is_empty() {
        out.push(Part::Step(command));
    }
    out
}

/// The pieces of a runbook in the order they are written.
pub fn parts(markdown: &str) -> Vec<Part> {
    crate::answer::parse(markdown)
        .into_iter()
        .flat_map(|block| match block {
            Block::Code(code) => steps(&code),
            words => vec![Part::Words(words)],
        })
        .collect()
}

/// The runbook being read.
pub struct Doc {
    pub path: PathBuf,
    pub title: String,
    pub parts: Vec<Part>,
    /// The blanks of all its commands, each once, and what was written in them.
    pub names: Vec<String>,
    pub values: Vec<String>,
    /// The steps already run or typed.
    pub done: BTreeSet<usize>,
}

impl Doc {
    pub fn new(path: PathBuf, markdown: &str) -> Self {
        let parts = parts(markdown);
        let commands: Vec<&str> = parts
            .iter()
            .filter_map(|p| match p {
                Part::Step(c) => Some(c.as_str()),
                Part::Words(_) => None,
            })
            .collect();
        let names = crate::vars::names(&commands.join("\n"));
        Doc {
            title: title_of(&path),
            path,
            values: vec![String::new(); names.len()],
            names,
            parts,
            done: BTreeSet::new(),
        }
    }

    /// The command of a step with its blanks filled; `None` while one of them is empty.
    pub fn command(&self, step: usize) -> Option<String> {
        let Some(Part::Step(command)) = self.parts.get(step) else {
            return None;
        };
        let filled = crate::vars::names(command).iter().all(|wanted| {
            self.names
                .iter()
                .position(|n| n == wanted)
                .is_some_and(|i| !self.values[i].trim().is_empty())
        });
        filled.then(|| crate::vars::fill(command, &self.names, &self.values))
    }
}

fn title_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The Markdown files of the folder, by name.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
                && p.is_file()
        })
        .take(MAX_FILES)
        .collect();
    found.sort_by_key(|p| title_of(p).to_lowercase());
    found
}

/// Writes the example under a name that is free.
pub fn new_file(folder: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let path = (1..)
        .map(|n| match n {
            1 => folder.join("web-server.md"),
            n => folder.join(format!("web-server-{n}.md")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| folder.join("web-server.md"));
    std::fs::write(&path, EXAMPLE)?;
    Ok(path)
}

/// Writes `commands`, oldest first, as a runbook under a name that is free.
pub fn from_session(folder: &Path, commands: &[String]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let path = (1..)
        .map(|n| match n {
            1 => folder.join("session.md"),
            n => folder.join(format!("session-{n}.md")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| folder.join("session.md"));
    let mut text = String::from("# From a session\n\nThe commands that worked, in order.\n");
    for command in commands {
        text.push_str(&format!("\n```sh\n{command}\n```\n"));
    }
    std::fs::write(&path, text)?;
    Ok(path)
}

#[derive(Debug, Clone)]
pub enum Msg {
    Close,
    Pick(usize),
    Back,
    Value(usize, String),
    Run(usize),
    Type(usize),
    New,
    Edit,
    Reload,
    /// Ask before removing a file.
    Delete(PathBuf),
    Confirmed,
    Keep,
}

/// What the window has to do for the panel.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// Send a command to the terminal in front, with Enter or without.
    Send(String, bool),
    /// Open a file in the editor.
    Edit(PathBuf),
    /// Make the example file.
    New,
    /// Read the folder and the open file again.
    Reload,
}

/// The panel.
#[derive(Default)]
pub struct Runbooks {
    pub open: bool,
    pub files: Vec<PathBuf>,
    pub current: Option<Doc>,
    pub message: Option<String>,
    /// The file asked about before it is removed.
    pub removing: Option<PathBuf>,
    /// The keyboard is the panel's, not the terminal's.
    pub focused: bool,
}

impl Runbooks {
    /// Reads the folder again, and the open file, keeping what was written in its blanks.
    pub fn read(&mut self, folder: &Path) {
        self.files = list(folder);
        if let Some(path) = self.current.as_ref().map(|d| d.path.clone()) {
            self.load(path);
        }
    }

    fn load(&mut self, path: PathBuf) {
        let size = std::fs::metadata(&path).map(|m| m.len());
        let text = match size {
            Ok(n) if n <= MAX_BYTES => std::fs::read_to_string(&path),
            Ok(_) => Err(std::io::Error::other(
                crate::i18n::tr("Too large for a runbook").to_string(),
            )),
            Err(e) => Err(e),
        };
        match text {
            Ok(text) => {
                let mut doc = Doc::new(path, &text);
                if let Some(old) = self.current.take().filter(|d| d.path == doc.path) {
                    for (name, value) in old.names.iter().zip(&old.values) {
                        if let Some(i) = doc.names.iter().position(|n| n == name) {
                            doc.values[i].clone_from(value);
                        }
                    }
                }
                self.current = Some(doc);
                self.message = None;
            }
            Err(e) => {
                self.current = None;
                self.message = Some(e.to_string());
            }
        }
    }

    pub fn update(&mut self, msg: Msg) -> Option<Action> {
        match msg {
            Msg::Close => (self.open, self.focused) = (false, false),
            Msg::Pick(i) => {
                if let Some(path) = self.files.get(i).cloned() {
                    self.load(path);
                }
            }
            Msg::Back => (self.current, self.removing) = (None, None),
            Msg::Delete(path) => self.removing = Some(path),
            Msg::Keep => self.removing = None,
            Msg::Confirmed => {
                let path = self.removing.take()?;
                // Only a file of the list is removed.
                if !self.files.contains(&path)
                    && self.current.as_ref().is_none_or(|d| d.path != path)
                {
                    return None;
                }
                if let Err(e) = std::fs::remove_file(&path) {
                    self.message = Some(e.to_string());
                    return None;
                }
                if self.current.as_ref().is_some_and(|d| d.path == path) {
                    self.current = None;
                }
                return Some(Action::Reload);
            }
            Msg::Value(i, value) => {
                if let Some(v) = self.current.as_mut().and_then(|d| d.values.get_mut(i)) {
                    *v = value;
                }
            }
            Msg::Run(step) | Msg::Type(step) => {
                let enter = matches!(msg, Msg::Run(_));
                let doc = self.current.as_mut()?;
                let command = doc.command(step)?;
                doc.done.insert(step);
                // The command may ask something: the terminal takes the keys again.
                self.focused = false;
                return Some(Action::Send(command, enter));
            }
            Msg::New => return Some(Action::New),
            Msg::Edit => return self.current.as_ref().map(|d| Action::Edit(d.path.clone())),
            Msg::Reload => return Some(Action::Reload),
        }
        None
    }

    pub fn view<'a>(&'a self, theme: &Theme, mono: Font) -> Element<'a, Msg> {
        let tk = kit::tk(theme);
        let tool = |glyph: Icon, label: &'static str, msg: Msg| {
            kit::hint(
                button(icon(glyph, 12.0).center())
                    .padding([5, 8])
                    .style(kit::ghost)
                    .on_press(msg),
                label,
                None,
            )
        };
        let mut head = row![].spacing(6).align_y(iced::Center);
        if let Some(doc) = &self.current {
            head = head
                .push(tool(Icon::ArrowUp, "All runbooks", Msg::Back))
                .push(text(doc.title.as_str()).size(14).width(Fill))
                .push(tool(Icon::Refresh, "Read again", Msg::Reload))
                .push(tool(Icon::Pencil, "Edit", Msg::Edit))
                .push(tool(Icon::Trash, "Delete", Msg::Delete(doc.path.clone())));
        } else {
            head = head
                .push(text(crate::i18n::tr("Runbooks")).size(14).width(Fill))
                .push(tool(Icon::Refresh, "Read again", Msg::Reload))
                .push(tool(Icon::Plus, "New runbook", Msg::New));
        }
        head = head.push(tool(Icon::Close, "Close", Msg::Close));

        let mut body = Column::new().spacing(8).width(Fill);
        if let Some(path) = &self.removing {
            body = body.push(
                column![
                    text(crate::i18n::trf(
                        "Delete the file “{}”? This cannot be undone.",
                        &[&title_of(path)]
                    ))
                    .size(12),
                    row![
                        text("").width(Fill),
                        button(text(crate::i18n::tr("Cancel")).size(12))
                            .padding([3, 10])
                            .style(kit::secondary)
                            .on_press(Msg::Keep),
                        button(text(crate::i18n::tr("Delete")).size(12))
                            .padding([3, 10])
                            .style(kit::danger)
                            .on_press(Msg::Confirmed),
                    ]
                    .spacing(8),
                ]
                .spacing(6),
            );
        }
        match &self.current {
            None => {
                for (i, path) in self.files.iter().enumerate() {
                    body = body.push(
                        row![
                            button(
                                row![icon(Icon::Book, 13.0), text(title_of(path)).size(13)]
                                    .spacing(8)
                                    .align_y(iced::Center),
                            )
                            .width(Fill)
                            .padding([6, 8])
                            .style(kit::ghost)
                            .on_press(Msg::Pick(i)),
                            tool(Icon::Trash, "Delete", Msg::Delete(path.clone())),
                        ]
                        .spacing(4)
                        .align_y(iced::Center),
                    );
                }
                if self.files.is_empty() {
                    body = body.push(
                        text(crate::i18n::tr(
                            "A runbook is a Markdown file: its commands run one at a time, each by its button. The plus makes an example.",
                        ))
                        .size(13)
                        .color(tk.text_secondary),
                    );
                }
            }
            Some(doc) => {
                for (i, name) in doc.names.iter().enumerate() {
                    body = body.push(
                        row![
                            text(name.as_str()).size(12).width(90),
                            crate::kit::text_input("", &doc.values[i])
                                .size(13)
                                .padding([4, 8])
                                .on_input(move |v| Msg::Value(i, v)),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    );
                }
                for (i, part) in doc.parts.iter().enumerate() {
                    body = body.push(match part {
                        Part::Words(block) => crate::answer::block_view(
                            block.clone(),
                            0,
                            tk,
                            mono,
                            &|_, _| Msg::Reload,
                            &|_| Msg::Reload,
                            None,
                        ),
                        Part::Step(command) => step_view(doc, i, command, theme, mono),
                    });
                }
            }
        }
        if let Some(message) = &self.message {
            body = body.push(text(message.as_str()).size(12).color(tk.danger));
        }
        container(
            column![head, crate::tokens::vscroll(body).height(Fill)]
                .spacing(8)
                .height(Fill),
        )
        .padding(12)
        .width(Fill)
        .height(Fill)
        // A side panel like the chat: square, from edge to edge.
        .style(move |_| container::Style {
            background: Some(Background::Color(tk.surface_1)),
            border: Border {
                color: tk.border_default,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
    }
}

/// A command, the button that runs it and the one that only types it.
fn step_view<'a>(
    doc: &'a Doc,
    step: usize,
    command: &'a str,
    theme: &Theme,
    mono: Font,
) -> Element<'a, Msg> {
    let tk = kit::tk(theme);
    let shown = doc.command(step);
    let ready = shown.is_some();
    let mut lines = column![].spacing(2);
    for line in shown.as_deref().unwrap_or(command).lines() {
        lines = lines.push(rich_text(crate::answer::shell_spans(line, tk, mono)).size(13));
    }
    let part = |glyph: Icon, label: &'static str| {
        row![icon(glyph, 11.0), text(crate::i18n::tr(label)).size(12)]
            .spacing(6)
            .align_y(iced::Center)
    };
    let mut actions = row![].spacing(8).align_y(iced::Center);
    if doc.done.contains(&step) {
        actions = actions.push(icon(Icon::Check, 12.0).color(tk.accent));
    }
    actions = actions
        .push(container(text("")).width(Fill))
        .push(
            button(part(Icon::Terminal, "Type at prompt"))
                .padding([3, 8])
                .style(kit::ghost)
                .on_press_maybe(ready.then_some(Msg::Type(step))),
        )
        .push(
            button(part(Icon::Play, "Run"))
                .padding([3, 10])
                .style(kit::secondary)
                .on_press_maybe(ready.then_some(Msg::Run(step))),
        );
    container(column![lines, actions].spacing(8))
        .padding(10)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tk.surface_0)),
            border: Border {
                color: tk.border_default,
                width: 1.0,
                radius: radius::MD.into(),
            },
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_command_is_a_step_and_blanks_are_asked_once() {
        let md = "# T\nRead.\n\n```bash\n# first look\nuptime\ndocker logs \\\n  {?name}\n\nrm -r {?dir}/{?name}\n```\n```\ncat <<EOF\nx\nEOF\n```\n";
        let mut doc = Doc::new("a/deploy.md".into(), md);
        assert_eq!(doc.title, "deploy");
        assert_eq!(doc.names, ["name", "dir"]);
        let steps: Vec<usize> = (0..doc.parts.len())
            .filter(|i| matches!(doc.parts[*i], Part::Step(_)))
            .collect();
        assert_eq!(steps.len(), 4);
        assert_eq!(doc.command(steps[0]).as_deref(), Some("uptime"));
        assert_eq!(doc.command(steps[1]), None, "a blank is empty");
        doc.values = vec!["web".into(), "  ".into()];
        assert_eq!(
            doc.command(steps[1]).as_deref(),
            Some("docker logs \\\n  web")
        );
        // An empty folder name must not turn into the root.
        assert_eq!(doc.command(steps[2]), None);
        assert_eq!(doc.command(steps[3]).as_deref(), Some("cat <<EOF\nx\nEOF"));
    }

    #[test]
    fn the_folder_is_listed_and_the_example_never_overwrites() {
        let dir = tempfile::tempdir().expect("dir");
        let first = new_file(dir.path()).expect("write");
        let second = new_file(dir.path()).expect("write");
        assert_ne!(first, second);
        std::fs::write(dir.path().join("notes.txt"), "x").expect("write");
        assert_eq!(list(dir.path()).len(), 2);
        let mut books = Runbooks::default();
        books.read(dir.path());
        books.update(Msg::Pick(0));
        books.update(Msg::Value(0, "nginx".into()));
        books.read(dir.path());
        let doc = books.current.as_ref().expect("open");
        assert_eq!(doc.values, ["nginx"]);
    }

    #[test]
    fn a_runbook_is_removed_only_after_a_yes() {
        let dir = tempfile::tempdir().expect("dir");
        let path = new_file(dir.path()).expect("write");
        let mut books = Runbooks::default();
        books.read(dir.path());
        books.update(Msg::Delete(path.clone()));
        books.update(Msg::Keep);
        assert_eq!(books.update(Msg::Confirmed), None);
        assert!(path.exists());
        books.update(Msg::Delete(path.clone()));
        assert_eq!(books.update(Msg::Confirmed), Some(Action::Reload));
        assert!(!path.exists());
    }
}
