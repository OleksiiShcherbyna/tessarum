//! A profile-guided release build: build with counters, run the training, build again with what
//! was counted. The emulator gets markedly faster. It needs `rustup component add llvm-tools`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::Result;

/// Builds Tessarum into `dir` and returns it, as a `CARGO_TARGET_DIR` would be.
pub fn build(root: &Path, dir: &Path) -> Result<PathBuf> {
    let profdata = tool()?;
    let raw = dir.join("raw");
    let merged = dir.join("tessarum.profdata");
    let _ = fs::remove_dir_all(&raw);

    cargo(root, dir, &format!("-Cprofile-generate={}", raw.display()))?;
    let trained = Command::new(dir.join("release/examples/pgo-train")).status()?;
    if !trained.success() {
        return Err("the training run failed".into());
    }
    let merge = Command::new(profdata)
        .args(["merge", "-o"])
        .arg(&merged)
        .arg(&raw)
        .status()?;
    if !merge.success() {
        return Err("llvm-profdata could not merge the profile".into());
    }
    cargo(root, dir, &format!("-Cprofile-use={}", merged.display()))?;
    Ok(dir.to_path_buf())
}

/// The application and the training, always together: built apart, the libraries they share
/// could get different features, and the profile would not fit them.
fn cargo(root: &Path, dir: &Path, flag: &str) -> Result<()> {
    // Flags given by the person building stay. The encoded form allows spaces in paths.
    let mut flags: Vec<String> = std::env::var("RUSTFLAGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect();
    flags.push(flag.to_string());
    let status = Command::new("cargo")
        .args(["build", "--release", "--locked"])
        .args(["-p", "tessarum", "-p", "term-core"])
        .args(["--bin", "tessarum", "--example", "pgo-train"])
        .env("CARGO_TARGET_DIR", dir)
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .current_dir(root)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err("the build failed".into())
    }
}

/// `llvm-profdata` of the same LLVM as the compiler: another version cannot read the counts.
fn tool() -> Result<PathBuf> {
    let ask = |args: &[&str]| -> Result<String> {
        let out = Command::new("rustc").args(args).output()?;
        Ok(String::from_utf8(out.stdout)?)
    };
    let sysroot = ask(&["--print", "sysroot"])?;
    let version = ask(&["-vV"])?;
    let host = version
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .ok_or("rustc does not say what it runs on")?;
    let path = Path::new(sysroot.trim())
        .join("lib/rustlib")
        .join(host)
        .join("bin/llvm-profdata");
    if path.exists() {
        Ok(path)
    } else {
        Err("llvm-profdata is missing: rustup component add llvm-tools".into())
    }
}
