//! Where the pane in front is: its folder, the Git branch there, and which cluster and Docker
//! this computer's tools would talk to. Read from their own files, never by running them. For a
//! pane on a server only what is known of the connection is said: the files here say nothing
//! about it.

use std::path::{Path, PathBuf};

use super::*;

/// What the status bar says beside the profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Context {
    pub folder: Option<String>,
    pub branch: Option<String>,
    pub kube: Option<String>,
    pub docker: Option<String>,
}

/// The branch checked out at `dir` or above it; a short commit when none is.
fn branch(dir: &Path) -> Option<String> {
    let dot = dir
        .ancestors()
        .map(|d| d.join(".git"))
        .find(|p| p.exists())?;
    let git = if dot.is_dir() {
        dot
    } else {
        // A worktree or a submodule: the file says where the real folder is.
        let said = small_file(&dot)?;
        let to = PathBuf::from(said.strip_prefix("gitdir:")?.trim());
        dot.parent()?.join(to)
    };
    let head = small_file(&git.join("HEAD"))?;
    let head = head.trim();
    Some(match head.strip_prefix("ref: refs/heads/") {
        Some(name) => name.to_string(),
        None => head.chars().take(8).collect(),
    })
}

/// A file that should be small; a large one is not read.
fn small_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    (meta.is_file() && meta.len() < 1024 * 1024).then(|| std::fs::read_to_string(path).ok())?
}

/// The namespace the kubeconfig sets for the context `name`.
fn namespace<'a>(kubeconfig: &'a str, name: &str) -> Option<&'a str> {
    let list = kubeconfig.split_once("\ncontexts:")?.1;
    // The list ends at the next key of the top level.
    let end = list
        .match_indices('\n')
        .find(|(i, _)| list[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic()))
        .map_or(list.len(), |(i, _)| i);
    list[..end].split("\n-").find_map(|entry| {
        let value = |key: &str| {
            entry
                .lines()
                .find_map(|l| l.trim_start_matches([' ', '-']).strip_prefix(key))
                .map(|v| v.trim().trim_matches(['"', '\'']))
        };
        (value("name:") == Some(name)).then(|| value("namespace:"))?
    })
}

fn kube() -> Option<String> {
    let file = std::env::var_os("KUBECONFIG")
        .and_then(|all| std::env::split_paths(&all).next())
        .or_else(|| dirs::home_dir().map(|h| h.join(".kube/config")))?;
    let text = small_file(&file)?;
    let current = crate::guard::current_context(&text)?;
    Some(match namespace(&text, current) {
        Some(space) => format!("{current}/{space}"),
        None => current.to_string(),
    })
}

/// The Docker context, when it is not the usual one.
fn docker() -> Option<String> {
    let text = small_file(&dirs::home_dir()?.join(".docker/config.json"))?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let name = json.get("currentContext")?.as_str()?;
    (!name.is_empty() && name != "default").then(|| name.to_string())
}

/// The folder with the home folder written short.
fn short(dir: &Path) -> String {
    match dirs::home_dir().and_then(|h| dir.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => dir.display().to_string(),
    }
}

impl App {
    /// Reads the context of the pane in front again.
    pub(super) fn refresh_context(&mut self) {
        let Some(pane) = self
            .workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
        else {
            self.context = Context::default();
            return;
        };
        let dir = pane.session.cwd();
        self.context = if pane.kind == "local" {
            Context {
                folder: dir.as_deref().map(short),
                branch: dir.as_deref().and_then(branch),
                kube: kube(),
                docker: docker(),
            }
        } else {
            // What the server's shell reported is its folder; nothing else is known of it.
            Context {
                folder: dir.map(|d| d.display().to_string()),
                ..Context::default()
            }
        };
    }
}

impl Context {
    /// The parts that are known, ready for one line.
    pub(super) fn line(&self) -> String {
        let mut parts = Vec::new();
        if let Some(f) = &self.folder {
            parts.push(f.clone());
        }
        if let Some(b) = &self.branch {
            parts.push(format!("git {b}"));
        }
        if let Some(k) = &self.kube {
            parts.push(format!("k8s {k}"));
        }
        if let Some(d) = &self.docker {
            parts.push(format!("docker {d}"));
        }
        parts.join("   ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_namespace_of_the_current_context_is_found() {
        let config = "apiVersion: v1\ncontexts:\n- context:\n    cluster: a\n    namespace: web\n  name: one\n- context:\n    cluster: b\n  name: two\nkind: Config\nusers:\n- name: two\n  namespace: no\n";
        assert_eq!(namespace(config, "one"), Some("web"));
        assert_eq!(namespace(config, "two"), None);
    }

    #[test]
    fn the_branch_is_read_from_the_folder_above_too() {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::create_dir_all(dir.path().join(".git")).expect("git");
        std::fs::create_dir_all(dir.path().join("a/b")).expect("sub");
        std::fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/dev\n").expect("head");
        assert_eq!(branch(&dir.path().join("a/b")), Some("dev".to_string()));
    }
}
