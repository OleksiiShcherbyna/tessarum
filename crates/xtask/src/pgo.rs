//! A profile-guided release build: build with counters, run the training, build again with what
//! was counted. The emulator gets markedly faster. It needs `rustup component add llvm-tools`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::Result;

/// Builds Tessarum into `dir` and returns it, as a `CARGO_TARGET_DIR` would be.
pub fn build(root: &Path, dir: &Path) -> Result<PathBuf> {
    let host = host()?;
    let profdata = tool(&host)?;
    // Cargo puts what is built for a named target under the target's name.
    let out = dir.join(&host);
    let raw = dir.join("raw");
    let merged = dir.join("tessarum.profdata");
    let _ = fs::remove_dir_all(&raw);

    cargo(
        root,
        dir,
        &host,
        &format!("-Cprofile-generate={}", raw.display()),
    )?;
    let trained = Command::new(out.join("release/examples/pgo-train")).status()?;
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
    cargo(
        root,
        dir,
        &host,
        &format!("-Cprofile-use={}", merged.display()),
    )?;
    Ok(out)
}

/// The application and the training, always together: built apart, the libraries they share
/// could get different features, and the profile would not fit them. The target is named, though
/// it is this computer, so that the flags stay off what runs during the build (macros and build
/// scripts): counters there only fill the profile with noise and print warnings.
fn cargo(root: &Path, dir: &Path, host: &str, flag: &str) -> Result<()> {
    // Flags given by the person building stay. The encoded form allows spaces in paths.
    let mut flags: Vec<String> = std::env::var("RUSTFLAGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect();
    flags.push(flag.to_string());
    let status = Command::new("cargo")
        .args(["build", "--release", "--locked", "--target", host])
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

/// The target of this computer.
fn host() -> Result<String> {
    rustc(&["-vV"])?
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(String::from)
        .ok_or_else(|| "rustc does not say what it runs on".into())
}

fn rustc(args: &[&str]) -> Result<String> {
    let out = Command::new("rustc").args(args).output()?;
    Ok(String::from_utf8(out.stdout)?)
}

/// `llvm-profdata` of the same LLVM as the compiler: another version cannot read the counts.
fn tool(host: &str) -> Result<PathBuf> {
    let sysroot = rustc(&["--print", "sysroot"])?;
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
