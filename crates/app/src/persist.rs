//! Saving and restoring tabs and panes between runs.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use term_config::Paths;
use term_ui::workspace::{PaneId, Workspace};

/// What is remembered about one pane.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPane {
    /// The directory the shell was in.
    pub cwd: Option<String>,
    /// The profile it was opened from.
    #[serde(default)]
    pub profile: Option<String>,
}

/// The whole saved window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// Tabs and splits.
    pub workspace: Workspace,
    /// Per-pane details, keyed by pane id (TOML keys are text).
    pub panes: BTreeMap<String, SavedPane>,
}

impl Saved {
    /// Builds a record from the live workspace and the directory of each pane.
    pub fn capture(
        workspace: &Workspace,
        cwds: &BTreeMap<PaneId, PathBuf>,
        profiles: &BTreeMap<PaneId, String>,
    ) -> Self {
        let panes = workspace
            .all_panes()
            .into_iter()
            .map(|id| {
                let cwd = cwds.get(&id).map(|p| p.to_string_lossy().into_owned());
                let profile = profiles.get(&id).cloned();
                (id.to_string(), SavedPane { cwd, profile })
            })
            .collect();
        Self {
            workspace: workspace.clone(),
            panes,
        }
    }

    /// The saved directory of a pane, if it still exists on disk.
    pub fn cwd_of(&self, pane: PaneId) -> Option<PathBuf> {
        let dir = PathBuf::from(self.panes.get(&pane.to_string())?.cwd.as_ref()?);
        dir.is_dir().then_some(dir)
    }

    /// The profile a pane was opened from.
    pub fn profile_of(&self, pane: PaneId) -> Option<&str> {
        self.panes.get(&pane.to_string())?.profile.as_deref()
    }

    /// Serializes to TOML.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Parses and validates a saved record.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let saved: Saved = toml::from_str(text).map_err(|e| e.to_string())?;
        // The layout is validated on its own; re-run it so a hand-edited file is checked too.
        Workspace::from_toml(&saved.workspace.to_toml().map_err(|e| e.to_string())?)?;
        if saved.workspace.tabs().is_empty() {
            return Err("no tabs".into());
        }
        Ok(saved)
    }

    /// Loads the saved window. A missing, unsafe or damaged file means a fresh start, never a crash.
    pub fn load(paths: &Paths) -> Option<Self> {
        match term_config::read_private(&paths.session()) {
            Ok(None) => None,
            Ok(Some(text)) => Self::from_toml(&text)
                .inspect_err(|e| tracing::warn!(%e, "saved session ignored"))
                .ok(),
            Err(e) => {
                tracing::warn!(%e, "saved session ignored");
                None
            }
        }
    }

    /// Writes the record (mode 0600).
    pub fn save(&self, paths: &Paths) {
        match self.to_toml() {
            Ok(text) => {
                if let Err(e) = term_config::write_private(&paths.session(), &text) {
                    tracing::warn!(%e, "cannot save the session");
                }
            }
            Err(e) => tracing::warn!(%e, "cannot encode the session"),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use term_ui::workspace::Split;

    fn sample() -> (Workspace, PaneId, PaneId) {
        let mut ws = Workspace::new();
        let (_, a) = ws.open_tab("one");
        let b = ws.split_active(Split::Columns).expect("split");
        ws.open_tab("two");
        (ws, a, b)
    }

    #[test]
    fn round_trip_keeps_layout_and_directories() {
        let (ws, a, b) = sample();
        let dir = tempfile::tempdir().expect("dir");
        let mut cwds = BTreeMap::new();
        cwds.insert(a, dir.path().to_path_buf());
        cwds.insert(b, PathBuf::from("/definitely/not/there"));
        let saved = Saved::capture(&ws, &cwds, &BTreeMap::new());
        let back = Saved::from_toml(&saved.to_toml().expect("encode")).expect("decode");
        assert_eq!(back, saved);
        assert_eq!(back.workspace.tabs().len(), 2);
        assert_eq!(back.cwd_of(a), Some(dir.path().to_path_buf()));
        assert_eq!(back.cwd_of(b), None, "missing directories are dropped");
    }

    #[test]
    fn save_and_load_through_private_files() {
        let (ws, ..) = sample();
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path().join("tw"));
        assert!(Saved::load(&paths).is_none());
        let saved = Saved::capture(&ws, &BTreeMap::new(), &BTreeMap::new());
        saved.save(&paths);
        assert_eq!(Saved::load(&paths), Some(saved));
    }

    #[test]
    fn damaged_or_empty_files_mean_a_fresh_start() {
        assert!(Saved::from_toml("garbage {{").is_err());
        let empty = Saved::capture(&Workspace::new(), &BTreeMap::new(), &BTreeMap::new());
        assert!(Saved::from_toml(&empty.to_toml().expect("encode")).is_err());
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path());
        term_config::write_private(&paths.session(), "not = [valid").expect("write");
        assert!(Saved::load(&paths).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_world_readable_session_file_is_not_trusted() {
        use std::os::unix::fs::PermissionsExt;
        let (ws, ..) = sample();
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path());
        Saved::capture(&ws, &BTreeMap::new(), &BTreeMap::new()).save(&paths);
        std::fs::set_permissions(paths.session(), std::fs::Permissions::from_mode(0o644))
            .expect("chmod");
        assert!(Saved::load(&paths).is_none());
    }
}
