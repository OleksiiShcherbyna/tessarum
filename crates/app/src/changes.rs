//! The panel of changes: what differs from the last commit in the folder of the tab in front,
//! file by file, such as what an assistant has just done there. It only reads.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::press::button;
use iced::widget::{Column, column, container, row, text};
use iced::{Background, Border, Color, Element, Fill, Font, Theme};

use crate::icons::{Icon, icon};
use crate::kit;

/// The panel is wider than the chat: code wants the room.
pub const WIDTH: f32 = 560.0;
/// Most of a diff that is read, and of files and lines that are shown.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 300;
const MAX_LINES: usize = 1500;

pub const NOT_A_REPOSITORY: &str = "This folder is not in a git repository.";
pub const NO_GIT: &str = "Git is not installed.";
pub const NO_FOLDER: &str = "The folder of the shell on the server cannot be told.";
pub const NOT_HERE: &str = "Changes are shown for folders on this computer and over SSH.";

/// Where assistants keep notes and settings of their own.
const AGENT_FOLDERS: [&str; 5] = [".claude", ".codex", ".crush", ".cursor", ".opencode"];

/// A file of an assistant's own that git does not track: not a change to the project.
fn is_agent_file(file: &FileDiff) -> bool {
    file.what == "new" && file.path.split('/').any(|p| AGENT_FOLDERS.contains(&p))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Added,
    Removed,
    Same,
    /// Where in the file the lines that follow are.
    Place,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    /// `new`, `deleted`, `renamed`, `binary`, or nothing for a plain change.
    pub what: &'static str,
    pub lines: Vec<(Kind, String)>,
    /// Lines beyond what is shown.
    pub more: usize,
}

impl FileDiff {
    fn push(&mut self, kind: Kind, line: &str) {
        match kind {
            Kind::Added => self.added += 1,
            Kind::Removed => self.removed += 1,
            Kind::Same | Kind::Place => {}
        }
        if self.lines.len() < MAX_LINES {
            self.lines
                .push((kind, line.chars().take(400).collect::<String>()));
        } else {
            self.more += 1;
        }
    }
}

/// The files of the output of `git diff`.
pub fn parse(diff: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut in_hunk = false;
    for line in diff.lines() {
        if let Some(names) = line.strip_prefix("diff --git ") {
            if files.len() >= MAX_FILES {
                break;
            }
            // Right for every name but one with ` b/` in it, which the later lines correct.
            let path = names.rsplit_once(" b/").map_or(names, |n| n.1);
            files.push(FileDiff {
                path: path.to_string(),
                ..FileDiff::default()
            });
            in_hunk = false;
            continue;
        }
        let Some(file) = files.last_mut() else {
            continue;
        };
        if line.starts_with("@@") {
            in_hunk = true;
            file.push(Kind::Place, line);
        } else if in_hunk {
            match line.split_at_checked(1) {
                Some(("+", rest)) => file.push(Kind::Added, rest),
                Some(("-", rest)) => file.push(Kind::Removed, rest),
                Some((" ", rest)) => file.push(Kind::Same, rest),
                _ => {}
            }
        } else if let Some(name) = line.strip_prefix("+++ b/") {
            file.path = name.trim_end_matches('\t').to_string();
        } else if let Some(name) = line.strip_prefix("rename to ") {
            (file.path, file.what) = (name.to_string(), "renamed");
        } else if line.starts_with("new file") {
            file.what = "new";
        } else if line.starts_with("deleted file") {
            file.what = "deleted";
        } else if line.starts_with("Binary files ") {
            file.what = "binary";
        }
    }
    files
}

/// Git run so that nothing the repository configures is started for it.
fn git(folder: &Path, program: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new(program);
    command
        .arg("-C")
        .arg(folder)
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"])
        // Looking must not take the lock an assistant's own git is about to want.
        .arg("--no-optional-locks")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(pipe) = child.stdout.take() {
        pipe.take(MAX_BYTES)
            .read_to_end(&mut out)
            .map_err(|e| e.to_string())?;
    }
    // Git ends on the closed pipe when there was more than is read.
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() || out.len() as u64 >= MAX_BYTES {
        Ok(out)
    } else {
        Err("git failed".to_string())
    }
}

/// A file git does not know yet, all of it added.
fn untracked(folder: &Path, name: &str) -> FileDiff {
    let mut file = FileDiff {
        path: name.to_string(),
        what: "new",
        ..FileDiff::default()
    };
    let path = folder.join(name);
    // Not through a link: it may point anywhere.
    let small = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() < 512 * 1024);
    match small.then(|| std::fs::read_to_string(&path)) {
        Some(Ok(content)) => {
            for line in content.lines() {
                file.push(Kind::Added, line);
            }
        }
        _ => file.what = "binary",
    }
    file
}

/// What differs from the last commit in the repository of `folder`, files git does not know yet
/// included.
pub fn read(folder: &Path, program: &Path) -> Result<(PathBuf, Vec<FileDiff>), String> {
    let top = git(folder, program, &["rev-parse", "--show-toplevel"])
        .map_err(|_| NOT_A_REPOSITORY.to_string())?;
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim_end());
    let diff = ["diff", "--no-ext-diff", "--no-textconv", "--no-color", "-M"];
    let has_head = git(&top, program, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok();
    // A repository without a commit has only what is staged.
    let against = if has_head { "HEAD" } else { "--cached" };
    let mut args = diff.to_vec();
    args.push(against);
    let mut files = parse(&String::from_utf8_lossy(&git(&top, program, &args)?));
    let others = git(
        &top,
        program,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?;
    for name in others.split(|b| *b == 0).filter(|n| !n.is_empty()) {
        if files.len() >= MAX_FILES {
            break;
        }
        files.push(untracked(&top, &String::from_utf8_lossy(name)));
    }
    Ok((top, files))
}

/// Run on a server over its own channel. It finds the folder of the shell in the tab (the
/// process with a terminal under the same `sshd` or `dropbear` as this command), then asks git there. Nothing
/// the repository configures is started. No single quotes: the whole is quoted with them.
const SCRIPT: &str = r##"
s=${TESSARUM_SESSION:-$$}
while [ -z "$TESSARUM_SESSION" ] && [ "$s" -gt 1 ]; do
  s=$(ps -o ppid= -p "$s" | tr -d " ")
  case $(ps -o comm= -p "$s") in *sshd*|*dropbear*) break ;; esac
done
[ "$s" -gt 1 ] || { echo NOCWD; exit; }
pid=$(ps -A -o pid= -o ppid= -o tty= | while read -r p parent tty; do
  [ "$parent" = "$s" ] && [ "${tty#\?}" = "$tty" ] && echo "$p"
done | tail -n 1)
d=
case $(ps -o comm= -p "${pid:-0}" 2>/dev/null) in
  *tmux*) d=$(tmux display-message -p "#{pane_current_path}" 2>/dev/null) ;;
esac
if [ -z "$d" ] && [ -n "$pid" ]; then
  d=$(readlink "/proc/$pid/cwd" 2>/dev/null)
  [ -n "$d" ] || d=$(lsof -a -d cwd -p "$pid" -Fn 2>/dev/null | sed -n "s/^n//p")
fi
if [ -z "$d" ] || ! cd "$d"; then echo NOCWD; exit; fi
command -v git >/dev/null || { echo NOGIT; exit; }
g() { git -c core.fsmonitor=false -c core.quotePath=false --no-optional-locks "$@"; }
top=$(g rev-parse --show-toplevel 2>/dev/null) || { echo "NOREPO $d"; exit; }
cd "$top" || exit
echo "TOP $top"
a=HEAD
g rev-parse --verify -q HEAD >/dev/null 2>&1 || a=--cached
{
  g diff --no-ext-diff --no-textconv --no-color -M $a
  g ls-files --others --exclude-standard | head -n 100 | while IFS= read -r f; do
    [ -f "$f" ] && [ ! -L "$f" ] && g diff --no-ext-diff --no-textconv --no-color --no-index -- /dev/null "$f"
  done
} 2>/dev/null | head -c 900000
"##;

/// The command line that runs [`SCRIPT`] whatever the login shell of the server is.
pub fn remote_command() -> String {
    format!("sh -c '{SCRIPT}'")
}

/// What [`remote_command`] printed, in the shape [`read`] answers in.
pub fn parse_remote(out: &str) -> Result<(PathBuf, Vec<FileDiff>), String> {
    let (first, rest) = out.split_once('\n').unwrap_or((out, ""));
    if let Some(top) = first.strip_prefix("TOP ") {
        return Ok((PathBuf::from(top), parse(rest)));
    }
    Err(match first.split_once(' ').unwrap_or((first, "")) {
        ("NOREPO", folder) => format!("{}\n{folder}", crate::i18n::tr(NOT_A_REPOSITORY)),
        ("NOGIT", _) => NO_GIT.to_string(),
        _ => NO_FOLDER.to_string(),
    })
}

#[derive(Debug, Clone)]
pub enum Msg {
    Close,
    Refresh,
    /// Unfold or fold a file.
    Toggle(String),
    AgentFiles,
    /// Open a file in the editor.
    Edit(String),
    Read(PathBuf, Result<(PathBuf, Vec<FileDiff>), String>),
}

#[derive(Default)]
pub struct Changes {
    pub open: bool,
    /// The folder asked about last.
    pub folder: Option<PathBuf>,
    pub top: Option<PathBuf>,
    pub files: Vec<FileDiff>,
    /// The folder is on a server: its files cannot be opened here.
    pub remote: bool,
    pub unfolded: BTreeSet<String>,
    /// The assistants' own files are listed too.
    pub agent_files: bool,
    pub message: Option<String>,
    /// Git is being run.
    pub busy: bool,
}

impl Changes {
    /// Takes an answer of [`read`] for `folder`.
    pub fn answer(&mut self, folder: PathBuf, found: Result<(PathBuf, Vec<FileDiff>), String>) {
        self.busy = false;
        if self.folder.as_ref() != Some(&folder) {
            return;
        }
        match found {
            Ok((top, files)) => {
                if self.top.as_ref() != Some(&top) {
                    self.unfolded.clear();
                    if let [only] = files.as_slice() {
                        self.unfolded.insert(only.path.clone());
                    }
                }
                (self.top, self.files, self.message) = (Some(top), files, None);
            }
            Err(why) => (self.top, self.files, self.message) = (None, Vec::new(), Some(why)),
        }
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
        let own = self.files.iter().filter(|f| is_agent_file(f)).count();
        let shown = || {
            self.files
                .iter()
                .filter(|f| self.agent_files || !is_agent_file(f))
        };
        let (added, removed) = shown().fold((0, 0), |a, f| (a.0 + f.added, a.1 + f.removed));
        let mut head = row![text(crate::i18n::tr("Changes")).size(14)]
            .spacing(8)
            .align_y(iced::Center);
        if shown().next().is_some() {
            head = head
                .push(text(format!("+{added}")).size(12).color(tk.success))
                .push(text(format!("-{removed}")).size(12).color(tk.danger));
        }
        head = head
            .push(container(text("")).width(Fill))
            .push(tool(Icon::Refresh, "Read again", Msg::Refresh))
            .push(tool(Icon::Close, "Close", Msg::Close));

        let mut body = Column::new().spacing(4).width(Fill);
        // Which repository it is: on a server there is no other way to tell.
        if let Some(top) = &self.top {
            body = body.push(
                text(top.display().to_string())
                    .size(11)
                    .color(tk.text_secondary),
            );
        }
        for file in shown() {
            let open = self.unfolded.contains(&file.path);
            let chevron = if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            let mut title = row![
                icon(chevron, 11.0),
                container(
                    text(file.path.as_str())
                        .size(12)
                        .wrapping(iced::widget::text::Wrapping::None)
                )
                .width(Fill)
                .clip(true),
            ]
            .spacing(8)
            .align_y(iced::Center);
            if !file.what.is_empty() {
                title = title.push(
                    text(crate::i18n::tr(file.what))
                        .size(11)
                        .color(tk.text_secondary),
                );
            }
            title = title
                .push(text(format!("+{}", file.added)).size(11).color(tk.success))
                .push(text(format!("-{}", file.removed)).size(11).color(tk.danger));
            let mut line = row![
                button(title)
                    .width(Fill)
                    .padding([5, 6])
                    .style(kit::ghost)
                    .on_press(Msg::Toggle(file.path.clone()))
            ]
            .spacing(2)
            .align_y(iced::Center);
            if file.what != "deleted" && !self.remote {
                line = line.push(tool(Icon::Pencil, "Edit", Msg::Edit(file.path.clone())));
            }
            body = body.push(line);
            if open {
                body = body.push(lines_view(file, tk, mono));
            }
        }
        // The messages of our own are translated; what else comes is shown as it is.
        let words = match self.message.as_deref() {
            Some(NOT_A_REPOSITORY) => Some(crate::i18n::tr(NOT_A_REPOSITORY).to_string()),
            Some(known @ (NO_GIT | NO_FOLDER | NOT_HERE)) => Some(tr_known(known)),
            Some(why) => Some(why.to_string()),
            None if shown().next().is_none() && self.top.is_some() => {
                Some(crate::i18n::tr("Nothing has changed since the last commit.").to_string())
            }
            None => None,
        };
        if let Some(words) = words {
            body = body.push(text(words).size(13).color(tk.text_secondary));
        }
        if own > 0 {
            let label = if self.agent_files {
                "Hide the assistants' own files"
            } else {
                "Assistants' own files, not shown: {}"
            };
            body = body.push(
                button(text(crate::i18n::trf(label, &[&own.to_string()])).size(12))
                    .padding([5, 6])
                    .style(kit::ghost)
                    .on_press(Msg::AgentFiles),
            );
        }
        container(
            column![head, crate::tokens::vscroll(body).height(Fill)]
                .spacing(8)
                .height(Fill),
        )
        .padding(12)
        .width(Fill)
        .height(Fill)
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

fn tr_known(message: &str) -> String {
    [NO_GIT, NO_FOLDER, NOT_HERE]
        .into_iter()
        .find(|k| *k == message)
        .map_or_else(|| message.to_string(), |k| crate::i18n::tr(k).to_string())
}

fn lines_view<'a>(file: &'a FileDiff, tk: crate::tokens::Tokens, mono: Font) -> Element<'a, Msg> {
    let mut lines = Column::new().width(Fill);
    for (kind, content) in &file.lines {
        let (mark, colour, under) = match kind {
            Kind::Added => ("+", tk.text_primary, Some(tk.success)),
            Kind::Removed => ("-", tk.text_primary, Some(tk.danger)),
            Kind::Same => (" ", tk.text_secondary, None),
            Kind::Place => ("", tk.accent, None),
        };
        lines = lines.push(
            container(
                text(format!("{mark}{content}"))
                    .size(12)
                    .font(mono)
                    .color(colour)
                    .wrapping(iced::widget::text::Wrapping::Glyph),
            )
            .width(Fill)
            .padding([0, 6])
            .style(move |_| container::Style {
                background: under.map(|c: Color| Color { a: 0.14, ..c }.into()),
                ..container::Style::default()
            }),
        );
    }
    if file.more > 0 {
        lines = lines.push(
            text(crate::i18n::trf(
                "{} more lines are not shown.",
                &[&file.more.to_string()],
            ))
            .size(11)
            .color(tk.text_secondary),
        );
    }
    container(lines)
        .padding([6, 0])
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tk.surface_0)),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_is_read_file_by_file() {
        let diff = "diff --git a/a.txt b/a.txt\nindex 1..2 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n same\n-old\n+new\n+++ not a header\n\\ No newline at end of file\ndiff --git a/old name b/new name\nsimilarity index 100%\nrename from old name\nrename to new name\ndiff --git a/x.png b/x.png\nnew file mode 100644\nBinary files /dev/null and b/x.png differ\n";
        let files = parse(diff);
        assert_eq!(files.len(), 3);
        assert_eq!(
            (files[0].path.as_str(), files[0].added, files[0].removed),
            ("a.txt", 2, 1)
        );
        assert_eq!(
            files[0].lines.last(),
            Some(&(Kind::Added, "++ not a header".into()))
        );
        assert_eq!(
            (files[1].path.as_str(), files[1].what),
            ("new name", "renamed")
        );
        assert_eq!(files[2].what, "binary");
    }

    #[test]
    fn a_repository_shows_its_changes_and_new_files() {
        let Some(program) = term_config::find_program("git", std::env::var_os("PATH").as_deref())
        else {
            return;
        };
        let dir = tempfile::tempdir().expect("dir");
        let root = dir.path();
        let run = |args: &[&str]| {
            let done = Command::new(&program)
                .arg("-C")
                .arg(root)
                .args(["-c", "user.email=a@b", "-c", "user.name=a"])
                .args(args)
                .output()
                .expect("git");
            assert!(done.status.success(), "{args:?}");
        };
        assert!(read(root, &program).is_err(), "not a repository yet");
        run(&["init", "-q"]);
        std::fs::write(root.join("kept.txt"), "one\n").expect("write");
        run(&["add", "."]);
        run(&["commit", "-qm", "first"]);
        std::fs::write(root.join("kept.txt"), "one\ntwo\n").expect("write");
        std::fs::write(root.join("new.txt"), "fresh\n").expect("write");
        let (_, files) = read(root, &program).expect("read");
        let found: Vec<(&str, usize, &str)> = files
            .iter()
            .map(|f| (f.path.as_str(), f.added, f.what))
            .collect();
        assert_eq!(found, [("kept.txt", 1, ""), ("new.txt", 1, "new")]);
    }

    /// The script of the server run here, with this process standing for `sshd`: the shell in a
    /// terminal under it is in a repository.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_script_for_servers_finds_the_folder_of_the_shell() {
        let dir = tempfile::tempdir().expect("dir");
        let root = dir.path().canonicalize().expect("path");
        let git = |args: &[&str]| Command::new("git").arg("-C").arg(&root).args(args).output();
        if git(&["init", "-q"]).is_err() {
            return;
        }
        std::fs::write(root.join("new file.txt"), "fresh\n").expect("write");
        // A program with a terminal of its own, in that folder, as a login shell has.
        let config = term_core::SessionConfig {
            program: Some("sleep".into()),
            args: vec!["30".into()],
            cwd: Some(root.clone()),
            ..term_core::SessionConfig::default()
        };
        let _shell = term_core::Session::spawn(config).expect("shell");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let out = Command::new("sh")
            .args(["-c", &remote_command()])
            .env("TESSARUM_SESSION", std::process::id().to_string())
            .output()
            .expect("sh");
        let out = String::from_utf8_lossy(&out.stdout);
        // The script is quoted with single quotes: it must have none.
        assert_eq!(remote_command().matches('\'').count(), 2);
        // Another test's program may have a terminal under this process too.
        if let Ok((top, files)) = parse_remote(&out)
            && top == root
        {
            assert_eq!(files.len(), 1, "{out}");
            assert_eq!(
                (files[0].path.as_str(), files[0].added),
                ("new file.txt", 1)
            );
        } else {
            assert!(
                out.starts_with("TOP ") || out.starts_with("NOREPO "),
                "{out}"
            );
        }
        assert_eq!(parse_remote("NOCWD\n"), Err(NO_FOLDER.to_string()));
    }

    #[test]
    fn notes_of_assistants_are_not_changes_to_the_project() {
        let file = |path: &str, what| FileDiff {
            path: path.to_string(),
            what,
            ..FileDiff::default()
        };
        assert!(is_agent_file(&file(".claude/skills/a/SKILL.md", "new")));
        assert!(is_agent_file(&file("web/.codex/notes", "new")));
        // A tracked one is part of the project, and so is anything else new.
        assert!(!is_agent_file(&file(".claude/settings.json", "")));
        assert!(!is_agent_file(&file("src/claude.rs", "new")));
    }
}
