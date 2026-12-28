//! Update checks that do not trust the network: an update is used only if its manifest carries a
//! valid Ed25519 signature from the project key, the version is newer, and the downloaded file
//! matches the SHA-256 in the signed manifest.
//!
//! Fetching and installing are in [`install`]; the rest only decides what may be trusted.
#![cfg_attr(test, allow(clippy::expect_used))]

mod install;

use std::path::Path;

use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub use install::{Found, check, clean_up, find, install, platform, put};

/// Why an update was refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The signature is missing, malformed or not made with our key.
    #[error("the update's signature is not valid")]
    BadSignature,
    /// The manifest is not what we expect.
    #[error("the update manifest is malformed: {0}")]
    Manifest(String),
    /// The version is not newer than the running one.
    #[error("{0} is not newer than the running version")]
    NotNewer(String),
    /// The downloaded file does not match the signed checksum.
    #[error("the downloaded file does not match its checksum")]
    BadChecksum,
    /// No file for this platform.
    #[error("the update has no file for {0}")]
    NoFile(String),
    /// The releases page could not be reached.
    #[error("cannot reach the releases page: {0}")]
    Network(String),
    /// This program may not be written over, as one installed from a package.
    #[error("this copy cannot replace itself; download the new version from the releases page")]
    NotWritable,
    /// Putting the new version in place failed.
    #[error("cannot install the update: {0}")]
    Install(String),
    /// Reading the file failed.
    #[error("cannot read the downloaded file: {0}")]
    Io(String),
}

/// One downloadable file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct File {
    /// For example `macos-arm64`, `linux-x86_64`, `windows-x86_64`.
    pub platform: String,
    /// Where to download it.
    pub url: String,
    /// Lowercase hex SHA-256 of the file.
    pub sha256: String,
}

/// The signed description of a release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    /// Version such as `0.2.1`.
    pub version: String,
    /// One file per platform.
    pub files: Vec<File>,
}

/// `1.2.3` as numbers; a leading `v` and a `-pre` suffix are tolerated (a pre-release sorts before
/// the release).
fn parse_version(v: &str) -> Option<(u64, u64, u64, bool)> {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut it = core.split('.');
    let n = |s: Option<&str>| s?.parse::<u64>().ok();
    let parsed = (n(it.next())?, n(it.next())?, n(it.next())?);
    it.next()
        .is_none()
        .then_some((parsed.0, parsed.1, parsed.2, !pre))
}

/// Is `candidate` newer than `current`?
pub fn is_newer(current: &str, candidate: &str) -> bool {
    matches!((parse_version(current), parse_version(candidate)), (Some(a), Some(b)) if b > a)
}

/// Checks the signature over the manifest bytes, then parses and checks them. `public_key` is the
/// project's 32 byte key; `signature` the 64 raw signature bytes.
pub fn verify_manifest(
    manifest: &[u8],
    signature: &[u8],
    public_key: &[u8; 32],
    running: &str,
) -> Result<Manifest, Error> {
    let key = VerifyingKey::from_bytes(public_key).map_err(|_| Error::BadSignature)?;
    let sig: [u8; 64] = signature.try_into().map_err(|_| Error::BadSignature)?;
    key.verify_strict(manifest, &Signature::from_bytes(&sig))
        .map_err(|_| Error::BadSignature)?;
    let parsed: Manifest =
        serde_json::from_slice(manifest).map_err(|e| Error::Manifest(e.to_string()))?;
    if parse_version(&parsed.version).is_none() {
        return Err(Error::Manifest(format!(
            "`{}` is not a version",
            parsed.version
        )));
    }
    if !is_newer(running, &parsed.version) {
        return Err(Error::NotNewer(parsed.version));
    }
    Ok(parsed)
}

impl Manifest {
    /// The entry for a platform.
    pub fn file_for(&self, platform: &str) -> Result<&File, Error> {
        self.files
            .iter()
            .find(|f| f.platform == platform)
            .ok_or_else(|| Error::NoFile(platform.to_string()))
    }
}

/// Does the downloaded file match the checksum from the signed manifest?
pub fn verify_file(path: &Path, expected_sha256: &str) -> Result<(), Error> {
    let bytes = std::fs::read(path).map_err(|e| Error::Io(e.to_string()))?;
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    // Both sides are public values, so a plain comparison is fine.
    if actual.eq_ignore_ascii_case(expected_sha256.trim()) {
        Ok(())
    } else {
        Err(Error::BadChecksum)
    }
}

#[cfg(test)]
mod tests;
