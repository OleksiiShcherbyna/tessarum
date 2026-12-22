//! The signed description of a release that the application updates itself from.

use std::fs;
use std::io::Write;
use std::path::Path;

use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const DOWNLOADS: &str = "https://github.com/OleksiiShcherbyna/tessarum/releases/download";

/// The files an installed application replaces itself with, by platform.
const FILES: [(&str, &str); 3] = [
    ("macos-arm64", "macos-arm64.app.tar.gz"),
    ("linux-x86_64", "linux-x86_64.bin"),
    ("windows-x86_64", "windows-x86_64.exe"),
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Makes a new signing key in `path` (which must not exist) and prints its public half.
pub fn new_key(path: &str) -> Result<()> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| e.to_string())?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(hex(&seed).as_bytes())?;
    let public = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
    println!("public key: {public:?}");
    Ok(())
}

/// Writes `latest.json` and `latest.json.sig` into `dir` for the release `tag` of `version`.
/// The key is in `TESSARUM_UPDATE_KEY`.
pub fn manifest(dir: &str, tag: &str, version: &str) -> Result<()> {
    if tag.trim_start_matches('v') != version {
        // Otherwise the new application would offer itself again and again.
        return Err(format!("the tag {tag} and the version {version} in Cargo.toml differ").into());
    }
    let seed = std::env::var("TESSARUM_UPDATE_KEY")
        .ok()
        .and_then(|k| unhex(&k))
        .ok_or("TESSARUM_UPDATE_KEY is not set to a signing key")?;
    let dir = Path::new(dir);
    let mut files = Vec::new();
    for (platform, suffix) in FILES {
        let name = format!("Tessarum-{version}-{suffix}");
        let bytes = fs::read(dir.join(&name)).map_err(|e| format!("{name}: {e}"))?;
        files.push(serde_json::json!({
            "platform": platform,
            "url": format!("{DOWNLOADS}/{tag}/{name}"),
            "sha256": hex(&Sha256::digest(&bytes)),
        }));
    }
    let body = serde_json::json!({ "version": version, "files": files }).to_string();
    let signature = SigningKey::from_bytes(&seed).sign(body.as_bytes());
    fs::write(dir.join("latest.json"), &body)?;
    fs::write(dir.join("latest.json.sig"), signature.to_bytes())?;
    Ok(())
}
