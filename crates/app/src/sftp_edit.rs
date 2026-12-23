//! Editing a file of the server: a copy is opened in an editor on this computer and every save
//! is sent back.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime};

/// Larger files are downloaded, not edited.
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;

/// How often the copy is looked at.
const LOOK: Duration = Duration::from_millis(700);

/// Size and time of change of a file, to tell one version from another.
pub type Stamp = (u64, Option<u64>);

/// One file open for editing.
pub struct Edited {
    /// Its path on the server.
    pub remote: String,
    /// The copy on this computer.
    pub local: PathBuf,
    /// The server's file as it was last read or written here.
    pub on_server: Stamp,
    /// When the copy was last sent (or made).
    pub sent: SystemTime,
    /// The watcher stops when this is dropped.
    pub alive: Arc<()>,
}

impl Drop for Edited {
    /// The copy goes away with the panel, unless it holds changes that were never sent.
    fn drop(&mut self) {
        if changed(&self.local) == Some(self.sent)
            && let Some(dir) = self.local.parent()
        {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// When the file was last written; `None` while it is not there.
pub fn changed(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Waits until the copy is written after `since`. `None` once nobody is interested.
pub async fn next_save(path: PathBuf, since: SystemTime, alive: Weak<()>) -> Option<SystemTime> {
    loop {
        tokio::time::sleep(LOOK).await;
        alive.upgrade()?;
        if let Some(now) = changed(&path).filter(|now| *now != since) {
            // An editor may still be writing: wait for the time to hold still.
            tokio::time::sleep(LOOK).await;
            if changed(&path) == Some(now) {
                return Some(now);
            }
        }
    }
}

/// A new private folder for one copy, so that two files of one name do not meet.
pub fn private_folder(root: &Path) -> std::io::Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = root
        .join("editing")
        .join(format!("{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

/// The words of a command line; double quotes keep spaces inside a word.
fn words(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(word);
    }
    out
}

/// Opens the copy in the editor of the settings, or in the system's editor for plain text.
/// Never "opens" the file the usual way: a script or a program from a server must not run.
pub fn open(path: &Path, editor: Option<&str>) -> Result<(), String> {
    let chosen = words(editor.unwrap_or_default());
    let mut command = match chosen.split_first() {
        Some((program, args)) => {
            let mut command = Command::new(program);
            command.args(args);
            command
        }
        None => text_editor()?,
    };
    command
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn text_editor() -> Result<Command, String> {
    let mut command = Command::new("open");
    command.arg("-t");
    Ok(command)
}

#[cfg(target_os = "windows")]
fn text_editor() -> Result<Command, String> {
    Ok(Command::new("notepad"))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn text_editor() -> Result<Command, String> {
    let found = Command::new("xdg-mime")
        .args(["query", "default", "text/plain"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|name| !name.is_empty());
    let Some(app) = found else {
        return Err(
            crate::i18n::tr("No text editor found: set one in Settings, under SSH.").into(),
        );
    };
    let mut command = Command::new("gtk-launch");
    command.arg(app);
    Ok(command)
}

/// `644` or `0755` as permission bits.
pub fn parse_mode(text: &str) -> Option<u32> {
    let text = text.trim();
    if !(3..=4).contains(&text.len()) || !text.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    u32::from_str_radix(text, 8).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_keeps_quoted_words_whole() {
        assert_eq!(words("code -w"), ["code", "-w"]);
        assert_eq!(
            words(r#"  open -a "Visual Studio Code" "#),
            ["open", "-a", "Visual Studio Code"]
        );
        assert!(words("   ").is_empty());
    }

    #[test]
    fn modes_are_three_or_four_octal_digits() {
        assert_eq!(parse_mode("644"), Some(0o644));
        assert_eq!(parse_mode(" 1755 "), Some(0o1755));
        for wrong in ["", "6", "888", "rwx", "07550"] {
            assert_eq!(parse_mode(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_copy_with_unsent_changes_is_kept() {
        let root = tempfile::tempdir().expect("dir");
        let make = |unsent: bool| {
            let dir = private_folder(root.path()).expect("folder");
            let local = dir.join("a.conf");
            std::fs::write(&local, "x").expect("write");
            let written = changed(&local).expect("time");
            let sent = if unsent {
                SystemTime::UNIX_EPOCH
            } else {
                written
            };
            drop(Edited {
                remote: "/etc/a.conf".into(),
                local: local.clone(),
                on_server: (1, None),
                sent,
                alive: Arc::new(()),
            });
            local.exists()
        };
        assert!(make(true));
        assert!(!make(false));
    }
}
