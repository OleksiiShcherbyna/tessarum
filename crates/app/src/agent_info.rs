//! What an agent's tab says beside its name: the git branch of its folder and the ports its
//! programs listen on.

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

/// `main  :3000 :5173`, at most three ports.
pub fn words(branch: Option<String>, ports: &[u16]) -> String {
    let mut out = branch.unwrap_or_default();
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
    let roots: Vec<u32> = panes.iter().map(|p| p.2).collect();
    let ports = term_core::listening_ports(&roots);
    panes
        .into_iter()
        .zip(ports)
        .map(|((pane, folder, _), ports)| {
            let branch = folder.as_deref().and_then(branch);
            (pane, words(branch, &ports))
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
        assert_eq!(words(Some("main".into()), &[]), "main");
        assert_eq!(words(None, &[80]), ":80");
        assert_eq!(
            words(Some("main".into()), &[1, 2, 3, 4, 5]),
            "main  :1 :2 :3 +2"
        );
    }
}
