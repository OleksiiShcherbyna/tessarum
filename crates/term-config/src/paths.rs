//! Standard locations.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// Directory and file names under the user's config directory.
#[derive(Debug, Clone)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    /// The default location: `~/.config/tessarum` (Linux), `~/Library/Application Support/tessarum`
    /// (macOS), `%APPDATA%\tessarum` (Windows). `TESSARUM_HOME` overrides it.
    pub fn default_location() -> Result<Self> {
        if let Some(dir) = std::env::var_os("TESSARUM_HOME").filter(|d| !d.is_empty()) {
            return Ok(Self::at(dir));
        }
        let base = dirs::config_dir().ok_or(Error::NoHome)?;
        Ok(Self::at(base.join("tessarum")))
    }

    /// A custom root, for tests and portable mode.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Saved tabs and panes.
    pub fn session(&self) -> PathBuf {
        self.root.join("session.toml")
    }

    /// Folder of user color schemes.
    pub fn schemes_dir(&self) -> PathBuf {
        self.root.join("schemes")
    }

    /// Folder with one subfolder per plugin.
    pub fn plugins_dir(&self) -> PathBuf {
        self.root.join("plugins")
    }

    /// The encrypted vault.
    pub fn vault(&self) -> PathBuf {
        self.root.join("vault.bin")
    }

    /// Servers the user has accepted for SSH.
    pub fn known_hosts(&self) -> PathBuf {
        self.root.join("known_hosts")
    }

    /// Where a running window tells agents how to reach it (port and secret).
    pub fn mcp(&self) -> PathBuf {
        self.root.join("mcp.json")
    }

    /// The settings file.
    pub fn config(&self) -> PathBuf {
        self.root.join("config.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_live_under_the_root() {
        let p = Paths::at("/x/tessarum");
        assert_eq!(p.session(), Path::new("/x/tessarum/session.toml"));
        assert_eq!(p.config(), Path::new("/x/tessarum/config.toml"));
    }
}
