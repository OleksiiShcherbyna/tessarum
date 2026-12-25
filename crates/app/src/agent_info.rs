//! What an agent's tab says beside its name: the git branch of its folder, what was changed there
//! since the last commit, and the ports its programs listen on.

use std::path::{Path, PathBuf};

/// The branch of the repository `folder` is in, or the short commit when none is checked out.
/// Read from the files of git: nothing is run.
pub fn branch(folder: &Path) -> Option<String> {
    let dot = folder
        .ancestors()
        .map(|a| a.join(".git"))
        .find(|p| p.exists())?;
    let git = if dot.is_file() {
        // A worktree or a submodule names its folder here.
        let text = std::fs::read_to_string(&dot).ok()?;
        dot.parent()?.join(text.strip_prefix("gitdir:")?.trim())
    } else {
        dot
    };
    let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let head = head.trim();
    let name = match head.strip_prefix("ref: ") {
        Some(full) => full.strip_prefix("refs/heads/").unwrap_or(full),
        None => head.get(..7)?,
    };
    (!name.is_empty()).then(|| name.chars().take(30).collect())
}

/// How much differs from the last commit in `folder`, new files included. Nothing when nothing
/// does, or it is no repository.
pub fn changed(folder: &Path, git: &Path) -> Option<String> {
    let (_, files) = crate::changes::read(folder, git).ok()?;
    if files.is_empty() {
        return None;
    }
    let added: usize = files.iter().map(|f| f.added).sum();
    let removed: usize = files.iter().map(|f| f.removed).sum();
    Some(crate::i18n::trf(
        "files changed: {} (+{} −{})",
        &[
            &files.len().to_string(),
            &added.to_string(),
            &removed.to_string(),
        ],
    ))
}

/// `main  files changed: 2 (+10 −1)  :3000 :5173`, at most three ports.
pub fn words(branch: Option<String>, changed: Option<String>, ports: &[u16]) -> String {
    let mut out = branch.unwrap_or_default();
    if let Some(changed) = changed {
        if !out.is_empty() {
            out.push_str("  ");
        }
        out.push_str(&changed);
    }
    let shown: Vec<String> = ports.iter().take(3).map(|p| format!(":{p}")).collect();
    if !shown.is_empty() {
        if !out.is_empty() {
            out.push_str("  ");
        }
        out.push_str(&shown.join(" "));
        if ports.len() > 3 {
            out.push_str(&format!(" +{}", ports.len() - 3));
        }
    }
    out
}

/// What to write for each pane, from its folder and its process.
pub fn gather(panes: Vec<(u64, Option<PathBuf>, u32)>) -> Vec<(u64, String)> {
    let own = std::env::var_os("PATH");
    let path = term_config::search_path(own.as_deref(), dirs::home_dir().as_deref()).or(own);
    let git = term_config::find_program("git", path.as_deref());
    let roots: Vec<u32> = panes.iter().map(|p| p.2).collect();
    let ports = term_core::listening_ports(&roots);
    panes
        .into_iter()
        .zip(ports)
        .map(|((pane, folder, _), ports)| {
            let branch = folder.as_deref().and_then(branch);
            let changed = folder
                .as_deref()
                .zip(git.as_deref())
                .and_then(|(folder, git)| changed(folder, git));
            (pane, words(branch, changed, &ports))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_branch_is_read_in_a_repository_and_a_worktree() {
        let dir = tempfile::tempdir().expect("dir");
        let git = dir.path().join(".git");
        let inner = dir.path().join("src/deep");
        std::fs::create_dir_all(&git).expect("dir");
        std::fs::create_dir_all(&inner).expect("dir");
        std::fs::write(git.join("HEAD"), "ref: refs/heads/feature/login\n").expect("write");
        assert_eq!(branch(&inner).as_deref(), Some("feature/login"));
        std::fs::write(git.join("HEAD"), "0123456789abcdef\n").expect("write");
        assert_eq!(branch(&inner).as_deref(), Some("0123456"));

        let tree = tempfile::tempdir().expect("dir");
        let link = format!("gitdir: {}\n", git.display());
        std::fs::write(tree.path().join(".git"), link).expect("write");
        assert_eq!(branch(tree.path()).as_deref(), Some("0123456"));
    }

    #[test]
    fn ports_follow_the_branch() {
        assert_eq!(words(Some("main".into()), None, &[]), "main");
        assert_eq!(words(None, None, &[80]), ":80");
        assert_eq!(
            words(Some("main".into()), None, &[1, 2, 3, 4, 5]),
            "main  :1 :2 :3 +2"
        );
    }

    #[test]
    fn what_was_changed_is_counted_with_new_files() {
        let Some(git) = term_config::find_program("git", std::env::var_os("PATH").as_deref())
        else {
            return;
        };
        let dir = tempfile::tempdir().expect("dir");
        let run = |args: &[&str]| {
            let done = std::process::Command::new(&git)
                .current_dir(dir.path())
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .expect("git");
            assert!(done.status.success(), "{args:?}");
        };
        run(&["init", "-q"]);
        std::fs::write(dir.path().join("a"), "one\ntwo\n").expect("write");
        run(&["add", "a"]);
        run(&["commit", "-qm", "a"]);
        assert_eq!(changed(dir.path(), &git), None);
        std::fs::write(dir.path().join("a"), "one\nthree\n").expect("write");
        std::fs::write(dir.path().join("b"), "new\n").expect("write");
        let said = changed(dir.path(), &git).expect("changed");
        assert!(said.ends_with("2 (+2 −1)"), "{said}");
    }
}
