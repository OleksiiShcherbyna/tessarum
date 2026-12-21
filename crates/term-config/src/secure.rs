//! Private files: created 0600, written atomically, checked when read.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::error::{Error, Result};

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Writes `contents` to `path` with mode 0600 (owner only), creating the directory with mode 0700.
/// The data goes to a temporary file first, so a crash never leaves half a file.
pub fn write_private(path: &Path, contents: &str) -> Result<()> {
    write_private_bytes(path, contents.as_bytes())
}

/// Like [`write_private`] for binary data.
pub fn write_private_bytes(path: &Path, contents: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io(dir))?;
        restrict_dir(dir);
    }
    let tmp = path.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let mut file = open_private(&tmp).map_err(io(&tmp))?;
    file.write_all(contents).map_err(io(&tmp))?;
    file.sync_all().map_err(io(&tmp))?;
    drop(file);
    fs::rename(&tmp, path).map_err(io(path))
}

/// Keeps a dated copy of `file` in the `backups` folder next to it, and removes the oldest copies
/// beyond `keep`. The copy is private like the file. A file that does not exist is skipped.
pub fn backup(file: &Path, unix_seconds: u64, keep: usize) -> Result<()> {
    let Some(dir) = file.parent() else {
        return Ok(());
    };
    let Ok(bytes) = fs::read(file) else {
        return Ok(());
    };
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("settings");
    let ext = file.extension().and_then(|s| s.to_str()).unwrap_or("toml");
    let folder = dir.join("backups");
    let copy = folder.join(format!("{stem}-{unix_seconds:012}.{ext}"));
    if copy.exists() {
        return Ok(());
    }
    // A save that changed nothing does not make another copy.
    let newest = newest_backup(&folder, stem);
    if newest.is_some_and(|p| fs::read(p).is_ok_and(|old| old == bytes)) {
        return Ok(());
    }
    write_private_bytes(&copy, &bytes)?;
    let mut all = backups_of(&folder, stem);
    all.sort();
    while all.len() > keep {
        let oldest = all.remove(0);
        let _ = fs::remove_file(oldest);
    }
    Ok(())
}

fn backups_of(folder: &Path, stem: &str) -> Vec<std::path::PathBuf> {
    let prefix = format!("{stem}-");
    fs::read_dir(folder)
        .map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with(&prefix))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn newest_backup(folder: &Path, stem: &str) -> Option<std::path::PathBuf> {
    backups_of(folder, stem).into_iter().max()
}

#[cfg(unix)]
fn open_private(path: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn open_private(path: &Path) -> std::io::Result<fs::File> {
    // Windows files inherit the user profile's ACL, which is private to the user.
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

#[cfg(unix)]
fn restrict_dir(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    // Only tighten directories we own and that are ours to create; failure is not fatal.
    if let Err(e) = fs::set_permissions(dir, fs::Permissions::from_mode(0o700)) {
        tracing::debug!(%e, dir = %dir.display(), "could not restrict directory");
    }
}

#[cfg(not(unix))]
fn restrict_dir(_dir: &Path) {}

/// Reads a private file. `Ok(None)` when it does not exist. On Unix a file that other users can
/// read or write is refused, so a leaked or tampered file is never trusted silently.
pub fn read_private(path: &Path) -> Result<Option<String>> {
    match read_private_bytes(path)? {
        None => Ok(None),
        Some(bytes) => String::from_utf8(bytes).map(Some).map_err(|e| Error::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        }),
    }
}

/// Like [`read_private`] for binary data.
pub fn read_private_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(path)(e)),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(Error::Insecure {
                path: path.to_path_buf(),
                mode,
            });
        }
    }
    let _ = meta;
    fs::read(path).map(Some).map_err(io(path))
}

#[cfg(test)]
mod tests {
    #[test]
    fn backups_are_dated_deduplicated_and_trimmed() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("config.toml");
        for n in 1..=5u64 {
            fs::write(&file, format!("v = {n}")).expect("write");
            backup(&file, 1000 + n, 3).expect("backup");
        }
        // The same content again makes no new copy.
        backup(&file, 2000, 3).expect("backup");
        let mut names: Vec<String> = fs::read_dir(dir.path().join("backups"))
            .expect("dir")
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "config-000000001003.toml",
                "config-000000001004.toml",
                "config-000000001005.toml"
            ]
        );
    }

    use super::*;

    #[test]
    fn round_trip_and_missing_file() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("sub/a.toml");
        assert_eq!(read_private(&file).expect("read"), None);
        write_private(&file, "x = 1\n").expect("write");
        assert_eq!(
            read_private(&file).expect("read").as_deref(),
            Some("x = 1\n")
        );
        write_private(&file, "x = 2\n").expect("overwrite");
        assert_eq!(
            read_private(&file).expect("read").as_deref(),
            Some("x = 2\n")
        );
        assert!(!file.with_extension("tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn files_are_owner_only_and_loose_files_are_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("cfg/a.toml");
        write_private(&file, "secret").expect("write");
        let mode = |p: &Path| fs::metadata(p).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(file.parent().expect("dir")), 0o700);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("chmod");
        let err = read_private(&file).expect_err("must refuse");
        assert!(matches!(err, Error::Insecure { mode: 0o644, .. }), "{err}");
        assert!(err.to_string().contains("chmod 600"));
    }
}
