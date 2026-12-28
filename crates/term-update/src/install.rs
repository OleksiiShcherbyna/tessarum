//! Asking the releases page for a newer version, and putting it in the place of the running one.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{Error, File, verify_file, verify_manifest};

/// Where the releases' files are.
const RELEASES: &str = "https://github.com/OleksiiShcherbyna/tessarum/releases";

/// The public half of the key releases are signed with.
const PUBLIC_KEY: [u8; 32] = [
    128, 98, 218, 204, 14, 74, 101, 185, 170, 120, 24, 77, 34, 252, 250, 122, 196, 87, 74, 101, 48,
    176, 203, 54, 206, 197, 11, 47, 7, 156, 233, 129,
];

/// No file of a release is anywhere near this.
const LIMIT: u64 = 200 * 1024 * 1024;

/// How long each of the small files that describe a release may take: a person who pressed the
/// button is waiting for the answer.
const ASK: Duration = Duration::from_secs(20);

/// The release itself is large and may be on a slow line.
const FETCH: Duration = Duration::from_secs(600);

/// A newer version whose description is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Such as `0.3.0`.
    pub version: String,
    file: File,
}

/// The name releases use for this computer.
pub fn platform() -> String {
    let os = std::env::consts::OS;
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{arch}")
}

fn download(url: &str, limit: u64) -> Result<Vec<u8>, Error> {
    let wait = if limit < LIMIT { ASK } else { FETCH };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(wait))
        .build()
        .into();
    let network = |e: ureq::Error| Error::Network(e.to_string());
    agent
        .get(url)
        .call()
        .map_err(network)?
        .into_body()
        .into_with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(network)
}

/// Is there a version newer than `running` for this computer? Blocks.
pub fn check(running: &str) -> Result<Option<Found>, Error> {
    check_with(&latest(), running, &PUBLIC_KEY, &platform(), download)
}

/// The release to install where there is no program yet: the one of `tag` (such as `v0.7.0`), or
/// the newest. Its description is checked as that of an update is. Blocks.
pub fn find(tag: Option<&str>) -> Result<Found, Error> {
    let from = tag.map_or_else(latest, |tag| format!("{RELEASES}/download/{tag}"));
    check_with(&from, "0.0.0", &PUBLIC_KEY, &platform(), download)?
        .ok_or_else(|| Error::NoFile(platform()))
}

fn latest() -> String {
    format!("{RELEASES}/latest/download")
}

fn check_with(
    from: &str,
    running: &str,
    key: &[u8; 32],
    platform: &str,
    fetch: impl Fn(&str, u64) -> Result<Vec<u8>, Error>,
) -> Result<Option<Found>, Error> {
    let manifest = fetch(&format!("{from}/latest.json"), 64 * 1024)?;
    let signature = fetch(&format!("{from}/latest.json.sig"), 1024)?;
    match verify_manifest(&manifest, &signature, key, running) {
        Ok(m) => Ok(Some(Found {
            file: m.file_for(platform)?.clone(),
            version: m.version,
        })),
        Err(Error::NotNewer(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The application bundle `exe` is inside of, on macOS.
fn bundle(exe: &Path) -> Option<&Path> {
    let app = exe.parent()?.parent()?.parent()?;
    (app.extension()? == "app").then_some(app)
}

/// The name a replaced file or bundle is moved aside to.
fn aside(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".old");
    name.into()
}

/// Removes what an earlier update left behind (Windows cannot delete a running program).
pub fn clean_up(exe: &Path) {
    let _ = std::fs::remove_file(aside(exe));
}

/// Downloads `found` and puts it where `exe` (the running program) is. It takes effect the next
/// time the application starts. Blocks.
pub fn install(found: &Found, exe: &Path) -> Result<(), Error> {
    install_with(found, exe, download)
}

fn install_with(
    found: &Found,
    exe: &Path,
    fetch: impl Fn(&str, u64) -> Result<Vec<u8>, Error>,
) -> Result<(), Error> {
    let app = bundle(exe);
    let target = app.unwrap_or(exe);
    let dir = target.parent().ok_or(Error::NotWritable)?;
    // Beside the target, so that the last step is a rename. Fails at once where this program may
    // not write, such as one installed from a package.
    let work = tempfile::tempdir_in(dir).map_err(|_| Error::NotWritable)?;
    let file = work.path().join("download");
    let io = |e: std::io::Error| Error::Install(e.to_string());
    std::fs::File::create(&file)
        .and_then(|mut f| f.write_all(&fetch(&found.file.url, LIMIT).map_err(io_other)?))
        .map_err(io)?;
    verify_file(&file, &found.file.sha256)?;
    let new = match app {
        Some(app) => unpack(&file, work.path(), app)?,
        None => file,
    };
    #[cfg(unix)]
    if app.is_none() {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).map_err(io)?;
    }
    put(&new, target).map_err(io)
}

/// Puts the program or bundle `new` at `target`, over the one that is there, if any.
pub fn put(new: &Path, target: &Path) -> std::io::Result<()> {
    let move_aside = target.exists() && (target.is_dir() || cfg!(windows));
    swap(new, target, move_aside)
}

fn io_other(e: Error) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

fn unpack(archive: &Path, into: &Path, app: &Path) -> Result<PathBuf, Error> {
    let status = std::process::Command::new("/usr/bin/tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .status()
        .map_err(|e| Error::Install(e.to_string()))?;
    let name = "Tessarum.app";
    let new = into.join(name);
    if !status.success() || !new.join("Contents/MacOS/tessarum").is_file() {
        return Err(Error::Install(format!(
            "the archive has no {name} to replace {}",
            app.display()
        )));
    }
    Ok(new)
}

/// Puts `new` at `target`. A running program (Windows) or a folder cannot be written over, so it
/// is moved aside first, and moved back if the new one cannot take its place.
fn swap(new: &Path, target: &Path, move_aside: bool) -> std::io::Result<()> {
    if !move_aside {
        return std::fs::rename(new, target);
    }
    let old = aside(target);
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(target, &old)?;
    if let Err(e) = std::fs::rename(new, target) {
        std::fs::rename(&old, target)?;
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_file(&old);
    Ok(())
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};
    use sha2::{Digest, Sha256};

    use super::*;

    fn release(version: &str, content: &[u8]) -> impl Fn(&str, u64) -> Result<Vec<u8>, Error> {
        let sha: String = Sha256::digest(content)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let body = format!(
            r#"{{"version":"{version}","files":[{{"platform":"test","url":"file","sha256":"{sha}"}}]}}"#
        );
        let signature = SigningKey::from_bytes(&[7; 32]).sign(body.as_bytes());
        let content = content.to_vec();
        move |url, _| {
            Ok(if url.ends_with(".sig") {
                signature.to_bytes().to_vec()
            } else if url.ends_with(".json") {
                body.clone().into_bytes()
            } else {
                content.clone()
            })
        }
    }

    fn key() -> [u8; 32] {
        SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes()
    }

    #[test]
    fn a_newer_release_is_found_and_replaces_the_program() {
        let fetch = release("1.2.0", b"new program");
        let found = check_with("", "1.1.0", &key(), "test", &fetch)
            .expect("check")
            .expect("newer");
        assert_eq!(found.version, "1.2.0");
        assert_eq!(check_with("", "1.2.0", &key(), "test", &fetch), Ok(None));
        let dir = tempfile::tempdir().expect("dir");
        let exe = dir.path().join("tessarum");
        std::fs::write(&exe, b"old program").expect("write");
        install_with(&found, &exe, &fetch).expect("install");
        assert_eq!(std::fs::read(&exe).expect("read"), b"new program");
        assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 1);
    }

    #[test]
    fn a_file_that_is_not_the_signed_one_is_not_installed() {
        let found = check_with("", "1.1.0", &key(), "test", release("1.2.0", b"signed"))
            .expect("check")
            .expect("newer");
        let dir = tempfile::tempdir().expect("dir");
        let exe = dir.path().join("tessarum");
        std::fs::write(&exe, b"old program").expect("write");
        let other = |_: &str, _: u64| Ok(b"something else".to_vec());
        assert_eq!(install_with(&found, &exe, other), Err(Error::BadChecksum));
        assert_eq!(std::fs::read(&exe).expect("read"), b"old program");
    }

    #[test]
    fn a_program_is_put_where_there_is_none_and_over_one() {
        let dir = tempfile::tempdir().expect("dir");
        let target = dir.path().join("tessarum");
        for content in ["first", "second"] {
            let new = dir.path().join("new");
            std::fs::write(&new, content).expect("write");
            put(&new, &target).expect("put");
            assert_eq!(std::fs::read_to_string(&target).expect("read"), content);
        }
        assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 1);
    }

    #[test]
    fn a_bundle_is_recognised() {
        let inside = Path::new("/Applications/Tessarum.app/Contents/MacOS/tessarum");
        assert_eq!(
            bundle(inside),
            Some(Path::new("/Applications/Tessarum.app"))
        );
        assert_eq!(bundle(Path::new("/usr/local/bin/tessarum")), None);
    }
}
