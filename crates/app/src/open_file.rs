//! Opening a file a program named, in an editor, at its line. The name came from the text of a
//! terminal, so the file is only ever shown as text: never handed to whatever would run it.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Editors that take `path:line`, by the name of their command.
const EDITORS: [(&str, &[&str]); 4] = [
    ("code", &["-g"]),
    ("cursor", &["-g"]),
    ("zed", &[]),
    ("subl", &[]),
];

/// The file `name` stands for, seen from the folder `from`; `None` when there is no such file.
pub fn resolve(from: Option<&Path>, name: &str) -> Option<PathBuf> {
    let path = match name.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os("HOME")?).join(rest),
        None => PathBuf::from(name),
    };
    let path = if path.is_absolute() {
        path
    } else {
        from?.join(path)
    };
    path.is_file().then_some(path)
}

/// Where an editor's command is: on the PATH, or where installers put it. A program started
/// from the Dock has almost nothing on its PATH.
fn find(command: &str) -> Option<PathBuf> {
    // Windows editors are `.cmd` scripts, which would read the file name as a command line.
    if cfg!(windows) {
        return None;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/opt/homebrew/bin".into(), "/usr/local/bin".into()])
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(command))
        .find(|p| p.is_file())
}

/// Opens `path` in an editor. False when there is none that only shows it.
pub fn open(path: &Path, line: Option<u32>) -> bool {
    for (name, args) in EDITORS {
        if let Some(editor) = find(name) {
            let mut target = path.as_os_str().to_os_string();
            if let Some(line) = line {
                target.push(format!(":{line}"));
            }
            return crate::reap::spawn(Command::new(editor).args(args).arg(target)).is_ok();
        }
    }
    // `-t` is the text editor, whatever the file is called.
    if cfg!(target_os = "macos") {
        return crate::reap::spawn(Command::new("open").arg("-t").arg(path)).is_ok();
    }
    if cfg!(windows) {
        return crate::reap::spawn(Command::new("notepad").arg(path)).is_ok();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_that_exist_are_opened() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(resolve(Some(here), "Cargo.toml").is_some());
        assert!(resolve(Some(here), "src").is_none(), "a folder");
        assert!(resolve(Some(here), "no/such.rs").is_none());
        assert!(resolve(None, "Cargo.toml").is_none());
    }
}
