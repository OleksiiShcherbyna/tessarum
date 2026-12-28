//! Installs Tessarum, or brings it up to date: macOS on Apple silicon, Linux and Windows on
//! x86_64. No administrator is needed. The release is checked as an update of the program is: its
//! signature, then the checksum of the file.
//!
//! - `TESSARUM_DIR`: where to put it. Without it: `/Applications`, else `~/Applications`, on
//!   macOS; `~/.local/bin` on Linux; `%LOCALAPPDATA%\Programs\Tessarum` on Windows.
//! - `TESSARUM_TAG`: a release other than the latest, such as `v0.7.0`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() {
    if let Err(e) = run() {
        eprintln!("Tessarum was not installed: {e}");
        std::process::exit(1);
    }
    println!("If Tessarum is open, quit it and open it again to have this version.");
}

fn set(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

fn run() -> Result<()> {
    let chosen = set("TESSARUM_DIR").map(PathBuf::from);
    system::allowed(chosen.is_some())?;
    let dir = match chosen {
        Some(dir) => dir,
        None => system::folder()?,
    };
    let dir = std::path::absolute(dir)?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot write to {}: {e}", dir.display()))?;
    // Beside the place of the program, so that the last step is a rename and not a copy. Removed
    // when this ends, however it ends.
    let work = tempfile::Builder::new()
        .prefix(".tessarum-install.")
        .tempdir_in(&dir)
        .map_err(|e| format!("cannot write to {}: {e}", dir.display()))?;

    let found = term_update::find(set("TESSARUM_TAG").as_deref())?;
    println!("Downloading Tessarum {}", found.version);
    let new = system::fetch(&found, work.path())?;
    let target = dir.join(system::NAME);
    term_update::put(&new, &target).map_err(|e| {
        format!(
            "cannot replace {} ({e}). If Tessarum is running, quit it and try again.",
            target.display()
        )
    })?;
    system::finish(&target)
}

#[cfg(target_os = "macos")]
mod system {
    use std::process::Command;

    use super::*;

    pub const NAME: &str = "Tessarum.app";

    pub fn allowed(_chosen: bool) -> Result<()> {
        Ok(())
    }

    pub fn folder() -> Result<PathBuf> {
        let all = PathBuf::from("/Applications");
        if tempfile::tempdir_in(&all).is_ok() {
            return Ok(all);
        }
        Ok(dirs::home_dir()
            .ok_or("no home folder")?
            .join("Applications"))
    }

    pub fn fetch(found: &term_update::Found, work: &Path) -> Result<PathBuf> {
        let app = work.join(NAME);
        term_update::install(found, &app.join("Contents/MacOS/tessarum"))?;
        let whole = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&app)
            .status()?
            .success();
        if !whole {
            return Err("the app is not whole".into());
        }
        Ok(app)
    }

    pub fn finish(app: &Path) -> Result<()> {
        println!("Installed: {}", app.display());
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use std::process::{Command, Stdio};

    use super::*;

    pub const NAME: &str = "tessarum";

    pub fn allowed(chosen: bool) -> Result<()> {
        // A second copy beside the one of the package would only confuse.
        let package = !chosen
            && Command::new("dpkg")
                .args(["-s", "tessarum"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        if package {
            return Err(
                "it is here already as a package. Update it with the .deb from \
                 https://github.com/OleksiiShcherbyna/tessarum/releases/latest, or remove it \
                 first: sudo apt remove tessarum"
                    .into(),
            );
        }
        Ok(())
    }

    pub fn folder() -> Result<PathBuf> {
        Ok(dirs::home_dir().ok_or("no home folder")?.join(".local/bin"))
    }

    pub fn fetch(found: &term_update::Found, work: &Path) -> Result<PathBuf> {
        let new = work.join(NAME);
        term_update::install(found, &new)?;
        // An older system may lack a library or have too old a one: better to know before the
        // old version is replaced.
        let out = Command::new(&new).arg("--version").output()?;
        if !out.status.success() {
            let said = String::from_utf8_lossy(&out.stderr);
            return Err(format!("it does not start on this system: {}", said.trim()).into());
        }
        Ok(new)
    }

    pub fn finish(program: &Path) -> Result<()> {
        // The entry of the menu is a convenience: the program is in place without it.
        if let Some(data) = dirs::data_dir() {
            let menu = data.join("applications");
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName=Tessarum\nComment=Terminal with tabs, \
                 SSH, SFTP and serial\nExec=\"{}\"\nIcon=utilities-terminal\nTerminal=false\n\
                 Categories=System;TerminalEmulator;\n",
                program.display()
            );
            let _ = fs::create_dir_all(&menu)
                .and_then(|()| fs::write(menu.join("tessarum.desktop"), entry));
        }
        println!(
            "Installed: {}, and in the menu of applications",
            program.display()
        );
        let on_path = env::var_os("PATH")
            .is_some_and(|p| env::split_paths(&p).any(|d| Some(d.as_path()) == program.parent()));
        if !on_path && let Some(dir) = program.parent() {
            println!(
                "To start it by name, add {} to your PATH, or sign in again if your system does that.",
                dir.display()
            );
        }
        Ok(())
    }
}

#[cfg(windows)]
mod system {
    use super::*;

    pub const NAME: &str = "tessarum.exe";

    pub fn allowed(_chosen: bool) -> Result<()> {
        Ok(())
    }

    pub fn folder() -> Result<PathBuf> {
        Ok(dirs::data_local_dir()
            .ok_or("no folder for local programs")?
            .join(r"Programs\Tessarum"))
    }

    pub fn fetch(found: &term_update::Found, work: &Path) -> Result<PathBuf> {
        let new = work.join(NAME);
        term_update::install(found, &new)?;
        Ok(new)
    }

    pub fn finish(program: &Path) -> Result<()> {
        let menu = dirs::data_dir()
            .ok_or("no Start menu")?
            .join(r"Microsoft\Windows\Start Menu\Programs");
        let mut link = mslnk::ShellLink::new(program)?;
        link.set_working_dir(dirs::home_dir().map(|h| h.display().to_string()));
        link.create_lnk(menu.join("Tessarum.lnk"))?;
        println!("Installed: {}, and in the Start menu", program.display());
        Ok(())
    }
}
