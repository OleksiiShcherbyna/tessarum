//! `cargo xtask gui-check <program> <folder>`: starts the real program, types into it and checks
//! what the shell did; pictures and the program's log go into the folder. It drives the desktop
//! with what each system has: `xdotool` on a virtual X display (Linux), System Events (macOS),
//! `SendKeys` through PowerShell (Windows).

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Os {
    Linux,
    Mac,
    Windows,
}

#[derive(Debug, Clone, Copy)]
enum Press {
    NewTab,
    Split,
    Interrupt,
    Paste,
    Enter,
    Palette,
    Escape,
}

/// The X display the Linux check makes for itself.
const DISPLAY: &str = ":9";

/// What `xdotool`, System Events or `SendKeys` call a key press.
fn name(os: Os, press: Press) -> &'static str {
    use Press::*;
    match (os, press) {
        (Os::Linux, NewTab) => "ctrl+shift+t",
        (Os::Linux, Split) => "ctrl+shift+d",
        // By the key's place (54 is C), so that it is pressed in a Russian layout too.
        (Os::Linux, Interrupt) => "ctrl+54",
        (Os::Linux, Paste) => "ctrl+shift+v",
        (Os::Linux, Enter) => "Return",
        (Os::Linux, Palette) => "ctrl+shift+p",
        (Os::Linux, Escape) => "Escape",
        (Os::Mac, NewTab) => "keystroke \"t\" using command down",
        (Os::Mac, Split) => "keystroke \"d\" using command down",
        (Os::Mac, Interrupt) => "keystroke \"c\" using control down",
        (Os::Mac, Paste) => "keystroke \"v\" using command down",
        (Os::Mac, Enter) => "key code 36",
        (Os::Mac, Palette) => "keystroke \"p\" using {command down, shift down}",
        (Os::Mac, Escape) => "key code 53",
        (Os::Windows, NewTab) => "^+t",
        (Os::Windows, Split) => "^+d",
        (Os::Windows, Interrupt) => "^c",
        (Os::Windows, Paste) => "^+v",
        (Os::Windows, Enter) => "{ENTER}",
        (Os::Windows, Palette) => "^+p",
        (Os::Windows, Escape) => "{ESC}",
    }
}

/// Runs a helper and waits for it, but not for ever. True when it succeeded.
fn done(command: &mut Command, limit: Duration) -> bool {
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    wait(&mut child, limit).unwrap_or_else(|| {
        let _ = child.kill();
        let _ = child.wait();
        false
    })
}

/// Waits up to `limit`; `None` if the program still runs, else whether it succeeded.
fn wait(child: &mut Child, limit: Duration) -> Option<bool> {
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if Instant::now() < end => sleep(Duration::from_millis(10)),
            _ => return None,
        }
    }
}

fn pause(seconds: u64) {
    sleep(Duration::from_secs(seconds));
}

struct Desk {
    os: Os,
    out: PathBuf,
    work: PathBuf,
    failed: bool,
    /// The X server and window manager, stopped at the end.
    helpers: Vec<Child>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        for helper in self.helpers.iter_mut().rev() {
            let _ = helper.kill();
            let _ = helper.wait();
        }
    }
}

impl Desk {
    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        if self.os == Os::Linux {
            c.env("DISPLAY", DISPLAY).env("SHELL", "/bin/bash");
        }
        c
    }

    fn tool(&self, program: &str, args: &[&str]) -> bool {
        done(self.command(program).args(args), Duration::from_secs(60))
    }

    fn script(&self, text: &str) -> bool {
        let script = format!("tell application \"System Events\" to {text}");
        self.tool("osascript", &["-e", &script])
    }

    fn powershell(&self, text: &str) -> String {
        let out = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", text])
            .output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    }

    fn start_display(&mut self) -> Result<()> {
        if self.os != Os::Linux {
            return Ok(());
        }
        for (program, args) in [
            ("Xvfb", &[DISPLAY, "-screen", "0", "1280x800x24"][..]),
            ("openbox", &[][..]),
        ] {
            let child = self
                .command(program)
                .args(args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("{program}: {e}"))?;
            self.helpers.push(child);
            pause(2);
        }
        Ok(())
    }

    fn start(&self, app: &Path, args: &[&str], path: Option<&std::ffi::OsStr>) -> Result<Child> {
        let log = File::options()
            .create(true)
            .append(true)
            .open(self.out.join("app.log"))?;
        let mut c = self.command(&app.to_string_lossy());
        c.args(args).stdout(log.try_clone()?).stderr(log);
        if let Some(path) = path {
            c.env("PATH", path);
        }
        Ok(c.spawn()?)
    }

    /// Waits for the window of `pid` and gives it the keyboard.
    fn focus(&self, pid: u32) -> bool {
        match self.os {
            // By process: the shell renames the window ("user@host: ~" on the build servers).
            Os::Linux => {
                let pid = pid.to_string();
                self.tool(
                    "xdotool",
                    &[
                        "search",
                        "--sync",
                        "--onlyvisible",
                        "--all",
                        "--pid",
                        &pid,
                        "--name",
                        ".",
                        "windowactivate",
                        "--sync",
                    ],
                )
            }
            Os::Mac => self.script(&format!(
                "set frontmost of (first process whose unix id is {pid}) to true"
            )),
            Os::Windows => {
                self.powershell(&format!(
                    "$null = (New-Object -ComObject WScript.Shell).AppActivate({pid})"
                ));
                true
            }
        }
    }

    fn press(&self, pid: u32, press: Press) {
        let key = name(self.os, press);
        match self.os {
            Os::Linux => {
                self.tool("xdotool", &["key", "--delay", "80", key]);
            }
            Os::Mac => {
                self.script(key);
            }
            Os::Windows => self.send_keys(pid, key),
        }
        pause(1);
    }

    fn send_keys(&self, pid: u32, keys: &str) {
        let keys = keys.replace('\'', "''");
        self.powershell(&format!(
            "$null = (New-Object -ComObject WScript.Shell).AppActivate({pid}); \
             Start-Sleep -Milliseconds 300; Add-Type -AssemblyName System.Windows.Forms; \
             [System.Windows.Forms.SendKeys]::SendWait('{keys}')"
        ));
    }

    /// Types a line and presses Enter.
    fn line(&self, pid: u32, text: &str) {
        match self.os {
            Os::Linux => {
                self.tool("xdotool", &["type", "--delay", "60", text]);
            }
            Os::Mac => {
                let text = text.replace('\\', "\\\\").replace('"', "\\\"");
                self.script(&format!("keystroke \"{text}\""));
            }
            Os::Windows => self.send_keys(pid, text),
        }
        self.press(pid, Press::Enter);
        pause(1);
    }

    fn copy(&self, text: &str) {
        let (program, args): (&str, &[&str]) = match self.os {
            Os::Linux => ("xclip", &["-selection", "clipboard", "-i"]),
            Os::Mac => ("pbcopy", &[]),
            Os::Windows => {
                let text = text.replace('\'', "''");
                self.powershell(&format!("Set-Clipboard '{text}'"));
                return;
            }
        };
        let child = self
            .command(program)
            .args(args)
            .stdin(Stdio::piped())
            // `xclip` stays behind to serve the selection: it must hold no pipe of ours.
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            if let Some(mut input) = child.stdin.take() {
                let _ = std::io::Write::write_all(&mut input, text.as_bytes());
            }
            let _ = wait(&mut child, Duration::from_secs(10));
        }
    }

    fn shot(&self, name: &str) {
        pause(1);
        let file = self.out.join(format!("{name}.png"));
        let file = file.to_string_lossy();
        match self.os {
            Os::Linux => {
                self.tool("import", &["-window", "root", &file]);
            }
            Os::Mac => {
                self.tool("screencapture", &["-x", &file]);
            }
            Os::Windows => {
                let file = file.replace('\'', "''");
                self.powershell(&format!(
                    "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
                     $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
                     $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height; \
                     $g = [System.Drawing.Graphics]::FromImage($i); \
                     $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); \
                     $i.Save('{file}')"
                ));
            }
        }
    }

    fn report(&mut self, ok: bool, what: &str) {
        println!("{}: {what}", if ok { "ok" } else { "FAILED" });
        self.failed |= !ok;
    }

    /// A line that makes the shell write a file, then a look for the file.
    fn typed(&mut self, pid: u32, file: &str, what: &str) {
        self.line(pid, &format!("echo 1 > {}", self.work.join(file).display()));
        let made = self.work.join(file).is_file();
        self.report(made, what);
    }

    fn session(&mut self, app: &mut Child) {
        let pid = app.id();
        self.typed(pid, "typed", "typing reaches the shell");
        self.shot("1-typed");
        self.press(pid, Press::NewTab);
        pause(2);
        self.typed(pid, "tab", "a new tab takes input");
        self.shot("2-tab");
        self.press(pid, Press::Split);
        pause(2);
        self.typed(pid, "split", "a split pane takes input");
        self.shot("3-split");

        self.line(
            pid,
            if self.os == Os::Windows {
                "ping -n 60 127.0.0.1"
            } else {
                "sleep 60"
            },
        );
        if self.os == Os::Linux {
            self.tool("setxkbmap", &["ru,us"]);
        }
        self.press(pid, Press::Interrupt);
        if self.os == Os::Linux {
            self.tool("setxkbmap", &["us"]);
        }
        pause(2);
        self.typed(pid, "interrupt", "Ctrl+C stops a program");
        self.shot("4-interrupt");

        self.copy(&format!("echo 1 > {}", self.work.join("pasted").display()));
        self.press(pid, Press::Paste);
        self.press(pid, Press::Enter);
        pause(1);
        let pasted = self.work.join("pasted").is_file();
        self.report(pasted, "paste");
        self.shot("5-paste");
        self.press(pid, Press::Palette);
        self.shot("6-palette");
        self.press(pid, Press::Escape);
        let runs = matches!(app.try_wait(), Ok(None));
        self.report(runs, "the program is still running");
        match self.os {
            Os::Linux => {
                self.tool("xdotool", &["key", "alt+F4"]);
            }
            Os::Windows => self.send_keys(pid, "%{F4}"),
            // The red button is tried below.
            Os::Mac => {
                let _ = app.kill();
            }
        }
        let closed = wait(app, Duration::from_secs(8)).is_some();
        self.report(closed, "the window closes");
    }

    /// Closed while the start's background work (the search for containers) still runs: the
    /// window must go at once.
    fn close_at_once(&mut self, app: &Path) -> Result<()> {
        if self.os == Os::Windows {
            return self.close_at_once_windows(app);
        }
        let slow = self.work.join("slow");
        fs::create_dir_all(&slow)?;
        let tool = slow.join("kubectl");
        fs::write(&tool, "#!/bin/sh\nexec sleep 30\n")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755))?;
        }
        let old = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::join_paths(std::iter::once(slow).chain(std::env::split_paths(&old)))?;
        let mut child = self.start(app, &["--fresh"], Some(&path))?;
        let pid = child.id();
        let window = format!("window 1 of (first process whose unix id is {pid})");
        if self.os == Os::Mac {
            let end = Instant::now() + Duration::from_secs(10);
            while !self.script(&format!("get {window}")) && Instant::now() < end {
                sleep(Duration::from_millis(100));
            }
        } else {
            self.focus(pid);
        }
        // A program that already ended would pass for one that closed fast.
        let runs = matches!(child.try_wait(), Ok(None));
        self.report(runs, "started again");
        // Timed from before the press, save on macOS: a script takes long to say it was done.
        let mut start = Instant::now();
        if self.os == Os::Mac {
            self.script(&format!("click button 1 of {window}"));
            start = Instant::now();
        } else {
            self.tool("xdotool", &["key", "alt+F4"]);
        }
        let gone = wait(&mut child, Duration::from_secs(10)).is_some();
        let ms = start.elapsed().as_millis();
        if !gone {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.report(gone && ms < 800, &format!("closes at once ({ms} ms)"));
        Ok(())
    }

    /// Timed inside one PowerShell: starting another to ask would be part of the time.
    fn close_at_once_windows(&mut self, app: &Path) -> Result<()> {
        let mut child = self.start(app, &["--fresh"], None)?;
        let said = self.powershell(&format!(
            "$p = Get-Process -Id {}; \
             for ($i = 0; $i -lt 200 -and $p.MainWindowHandle -eq 0; $i++) \
             {{ Start-Sleep -Milliseconds 50; $p.Refresh() }}; \
             Start-Sleep -Milliseconds 700; $p.Refresh(); \
             $w = [System.Diagnostics.Stopwatch]::StartNew(); \
             $null = $p.CloseMainWindow(); \
             if ($p.WaitForExit(10000)) {{ $w.ElapsedMilliseconds }} else {{ 'no' }}",
            child.id()
        ));
        let ms: Option<u64> = said.trim().parse().ok();
        if ms.is_none() {
            let _ = child.kill();
        }
        let _ = child.wait();
        self.report(
            ms.is_some_and(|ms| ms < 1500),
            &format!("closes at once ({} ms)", said.trim()),
        );
        Ok(())
    }
}

/// The subsystem a Windows program was built for: 2 opens no console window beside it.
fn subsystem(exe: &[u8]) -> Option<u16> {
    let at = |from: usize, n: usize| exe.get(from..from.checked_add(n)?);
    let pe = u32::from_le_bytes(at(0x3c, 4)?.try_into().ok()?) as usize;
    let field = at(pe.checked_add(0x5c)?, 2)?;
    Some(u16::from_le_bytes(field.try_into().ok()?))
}

pub fn command(app: &str, out: &str) -> Result<()> {
    let os = if cfg!(target_os = "macos") {
        Os::Mac
    } else if cfg!(windows) {
        Os::Windows
    } else {
        Os::Linux
    };
    // Not `canonicalize`: on Windows that gives `\\?\` paths, which saving a picture refuses.
    let app = std::path::absolute(app)?;
    fs::create_dir_all(out)?;
    // Short and with no `~` in it: `SendKeys` reads that as Enter.
    let work = PathBuf::from(if os == Os::Windows {
        r"C:\gui"
    } else {
        "/tmp/tessarum-gui"
    });
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;
    let mut desk = Desk {
        os,
        out: std::path::absolute(out)?,
        work,
        failed: false,
        helpers: Vec::new(),
    };
    if os == Os::Windows {
        let console = subsystem(&fs::read(&app)?) != Some(2);
        desk.report(!console, "no console window");
        let version = Command::new(&app).arg("--version").output()?;
        let printed = String::from_utf8_lossy(&version.stdout).contains("Tessarum");
        desk.report(printed, "--version prints");
    }
    desk.start_display()?;
    let mut child = desk.start(&app, &[], None)?;
    pause(if os == Os::Linux { 12 } else { 15 });
    if desk.focus(child.id()) {
        desk.session(&mut child);
        desk.close_at_once(&app)?;
    } else {
        desk.shot("no-window");
        desk.report(false, "the window appears");
    }
    let _ = child.kill();
    let _ = child.wait();
    let log = fs::read_to_string(desk.out.join("app.log")).unwrap_or_default();
    if log.contains("panicked") {
        println!("{log}");
        desk.report(false, "no panic");
    }
    if desk.failed {
        return Err("the window check failed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subsystem_is_read_from_the_header() {
        let mut exe = vec![0u8; 0x100];
        exe[0x3c] = 0x80;
        exe[0x80 + 0x5c] = 2;
        assert_eq!(subsystem(&exe), Some(2));
        assert_eq!(subsystem(&exe[..16]), None);
    }
}
