//! A copy of a project for one assistant: a git worktree beside the repository, on a branch of
//! its own, so that two assistants do not write over each other. Nothing is ever removed here:
//! `git worktree remove` is the person's to run, when the work is taken or thrown away.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The new copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub path: PathBuf,
    pub branch: String,
}

/// Whether `dir` is inside a git repository: looked at without starting anything.
pub fn in_repository(dir: &Path) -> bool {
    dir.ancestors().any(|d| d.join(".git").exists())
}

fn git(dir: &Path, args: &[&std::ffi::OsStr]) -> Result<String, String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(dir).args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let out = c.output().map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Makes a copy of the repository that holds `dir`, for the assistant called `who`: the folder
/// `<repository>-<who>-<n>` beside it, on the new branch `agent/<who>-<n>`, from what is
/// committed now.
pub fn make(dir: &Path, who: &str) -> Result<Copy, String> {
    let top = PathBuf::from(git(
        dir,
        &["rev-parse".as_ref(), "--show-toplevel".as_ref()],
    )?);
    let name = top
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("the repository has no folder name")?;
    let parent = top.parent().ok_or("the repository has no parent folder")?;
    let who: String = who
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    for n in 1..1000 {
        let branch = format!("agent/{who}-{n}");
        let path = parent.join(format!("{name}-{who}-{n}"));
        let reference = format!("refs/heads/{branch}");
        let taken = path.exists()
            || git(
                &top,
                &[
                    "show-ref".as_ref(),
                    "--verify".as_ref(),
                    "--quiet".as_ref(),
                    reference.as_ref(),
                ],
            )
            .is_ok();
        if taken {
            continue;
        }
        git(
            &top,
            &[
                "worktree".as_ref(),
                "add".as_ref(),
                "-b".as_ref(),
                branch.as_ref(),
                path.as_os_str(),
            ],
        )?;
        return Ok(Copy { path, branch });
    }
    Err("too many copies of this repository".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_copy_has_its_own_folder_and_branch() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().expect("dir");
        let repo = dir.path().join("shop");
        std::fs::create_dir_all(repo.join("src")).expect("folders");
        assert!(make(&repo, "claude").is_err(), "not a repository yet");
        let run = |args: &[&str]| {
            let done = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .expect("git");
            assert!(done.status.success(), "{args:?}");
        };
        run(&["init", "-q"]);
        std::fs::write(repo.join("src/a.txt"), "a").expect("write");
        run(&["add", "-A"]);
        run(&["commit", "-qm", "first"]);
        assert!(in_repository(&repo.join("src")));
        let one = make(&repo.join("src"), "claude").expect("copy");
        let two = make(&repo, "claude").expect("copy");
        assert_eq!(one.branch, "agent/claude-1");
        assert_eq!(two.branch, "agent/claude-2");
        assert!(one.path.join("src/a.txt").exists());
        assert!(one.path.ends_with("shop-claude-1") && two.path.ends_with("shop-claude-2"));
    }
}
