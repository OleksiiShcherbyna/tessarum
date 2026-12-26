//! Puts the commit the program is built from where the diagnostics report can read it.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    let said = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output();
    // Built from an archive there is no commit, and the report says so.
    if let Ok(out) = said
        && out.status.success()
    {
        println!(
            "cargo:rustc-env=TESSARUM_COMMIT={}",
            String::from_utf8_lossy(&out.stdout).trim()
        );
    }
}
