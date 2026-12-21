//! Moving the settings between machines through a folder that a file-sync service (Dropbox,
//! iCloud Drive, Syncthing, a network share) keeps in step. Nothing here talks to the network.
//!
//! Only an allow-list of files travels: the settings, your colour schemes and the vault, which is
//! encrypted. Saved tabs, host keys and the file that tells agents how to reach the window stay
//! where they are.

use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::{Config, backup};

/// Backups of a replaced file that are kept.
const KEEP: usize = 10;

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Writes a file for the owner only (the sync folder itself is left as it is).
fn write_owner_only(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io(dir))?;
    }
    fs::write(path, bytes).map_err(io(path))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// The scheme files of the schemes folder, by file name.
fn scheme_files(dir: &Path) -> Vec<String> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .filter_map(std::result::Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        // Only plain names: nothing with a path in it travels.
        .filter(|n| !n.contains(['/', '\\']) && !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// Copies the settings, schemes and vault into `folder`. Returns the names of what was copied.
pub fn push(paths: &Paths, folder: &Path) -> Result<Vec<String>> {
    let mut done = Vec::new();
    let config = paths.config();
    let bytes = fs::read(&config).map_err(io(&config))?;
    write_owner_only(&folder.join("config.toml"), &bytes)?;
    done.push("config.toml".to_string());
    if let Ok(bytes) = fs::read(paths.vault()) {
        write_owner_only(&folder.join("vault.bin"), &bytes)?;
        done.push("vault.bin".to_string());
    }
    for name in scheme_files(&paths.schemes_dir()) {
        let from = paths.schemes_dir().join(&name);
        let bytes = fs::read(&from).map_err(io(&from))?;
        write_owner_only(&folder.join("schemes").join(&name), &bytes)?;
        done.push(format!("schemes/{name}"));
    }
    Ok(done)
}

/// Brings the settings and schemes from `folder` here. The settings are checked first and the
/// file they replace is backed up. The vault is taken only when this machine has none, so a vault
/// that is in use is never replaced under it. Returns the names of what was copied.
pub fn pull(paths: &Paths, folder: &Path, known_schemes: &[&str], now: u64) -> Result<Vec<String>> {
    let mut done = Vec::new();
    let remote = folder.join("config.toml");
    let text = fs::read_to_string(&remote).map_err(io(&remote))?;
    // A broken or newer file must not replace a good one. A scheme that arrives with it counts
    // as known (by its file name without the extension).
    let arriving: Vec<String> = scheme_files(&folder.join("schemes"))
        .iter()
        .filter_map(|n| n.rsplit_once('.').map(|(stem, _)| stem.to_string()))
        .collect();
    let mut known: Vec<&str> = known_schemes.to_vec();
    known.extend(arriving.iter().map(String::as_str));
    Config::parse(&text, "the synced config.toml", &known)?;
    let local = paths.config();
    backup(&local, now, KEEP)?;
    write_owner_only(&local, text.as_bytes())?;
    done.push("config.toml".to_string());
    if !paths.vault().exists()
        && let Ok(bytes) = fs::read(folder.join("vault.bin"))
    {
        write_owner_only(&paths.vault(), &bytes)?;
        done.push("vault.bin".to_string());
    }
    for name in scheme_files(&folder.join("schemes")) {
        let from = folder.join("schemes").join(&name);
        let bytes = fs::read(&from).map_err(io(&from))?;
        write_owner_only(&paths.schemes_dir().join(&name), &bytes)?;
        done.push(format!("schemes/{name}"));
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tessarum-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("dir");
        d
    }

    #[test]
    fn settings_travel_from_one_machine_to_another() {
        let (a, b, shared) = (temp("a"), temp("b"), temp("shared"));
        let (pa, pb) = (Paths::at(&a), Paths::at(&b));
        fs::write(pa.config(), "[terminal]\nscrollback = 7777\n").expect("w");
        fs::write(pa.vault(), b"sealed").expect("w");
        fs::create_dir_all(pa.schemes_dir()).expect("d");
        fs::write(pa.schemes_dir().join("mine.toml"), "name = \"mine\"\n").expect("w");
        fs::write(pa.session(), "secret tabs").expect("w");

        let sent = push(&pa, &shared).expect("push");
        assert_eq!(sent, vec!["config.toml", "vault.bin", "schemes/mine.toml"]);
        assert!(!shared.join("session.toml").exists());

        // The other machine has an older config, no vault.
        fs::write(pb.config(), "[terminal]\nscrollback = 1000\n").expect("w");
        let got = pull(&pb, &shared, &["dark"], 1).expect("pull");
        assert_eq!(got, vec!["config.toml", "vault.bin", "schemes/mine.toml"]);
        assert!(fs::read_to_string(pb.config()).expect("r").contains("7777"));
        assert_eq!(fs::read(pb.vault()).expect("r"), b"sealed");
        // The replaced file is kept.
        assert!(pb.root().join("backups").exists());
        for d in [a, b, shared] {
            let _ = fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_broken_file_and_an_existing_vault_are_left_alone() {
        let (b, shared) = (temp("b2"), temp("shared2"));
        let pb = Paths::at(&b);
        fs::write(pb.config(), "[terminal]\nscrollback = 4242\n").expect("w");
        fs::write(pb.vault(), b"local vault").expect("w");
        fs::write(shared.join("config.toml"), "this is = not [valid").expect("w");
        assert!(pull(&pb, &shared, &["dark"], 1).is_err());
        assert!(fs::read_to_string(pb.config()).expect("r").contains("4242"));

        fs::write(
            shared.join("config.toml"),
            "[terminal]\nscrollback = 9999\n",
        )
        .expect("w");
        fs::write(shared.join("vault.bin"), b"remote vault").expect("w");
        pull(&pb, &shared, &["dark"], 2).expect("pull");
        assert_eq!(fs::read(pb.vault()).expect("r"), b"local vault");
        for d in [b, shared] {
            let _ = fs::remove_dir_all(d);
        }
    }
}
