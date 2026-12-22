//! Reading text aloud with the voice the system has, so nothing leaves the computer: `say` on
//! macOS, the speech of .NET on Windows, `espeak-ng`, `espeak` or Speech Dispatcher on Linux.
//! The text goes to the program's input, never into a command line.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// A longer text is cut: nobody listens to a whole log.
const LIMIT: usize = 20_000;

/// The programs that can speak on this system, in the order tried, with their arguments.
fn voices() -> &'static [(&'static str, &'static [&'static str])] {
    if cfg!(target_os = "macos") {
        &[("/usr/bin/say", &["-f", "-"])]
    } else if cfg!(windows) {
        &[(
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName System.Speech; \
                 [Console]::InputEncoding = [Text.Encoding]::UTF8; \
                 (New-Object System.Speech.Synthesis.SpeechSynthesizer)\
                 .Speak([Console]::In.ReadToEnd())",
            ],
        )]
    } else {
        &[
            ("espeak-ng", &["--stdin"]),
            ("espeak", &["--stdin"]),
            ("spd-say", &["--wait", "--pipe-mode"]),
        ]
    }
}

fn find(program: &str) -> Option<PathBuf> {
    // PowerShell is found by the system itself.
    if cfg!(windows) {
        return Some(program.into());
    }
    term_config::find_program(program, std::env::var_os("PATH").as_deref())
}

/// What is being read at the moment. Dropping it stops the voice.
#[derive(Default)]
pub struct Speaker {
    child: Option<Child>,
}

impl Speaker {
    /// Stops what is being read and reads `text`.
    pub fn say(&mut self, text: &str) -> Result<(), &'static str> {
        self.stop();
        let text: String = text.chars().take(LIMIT).collect();
        let (program, args) = voices()
            .iter()
            .find_map(|(p, a)| Some((find(p)?, *a)))
            .ok_or("No speech program found. On Linux install espeak-ng.")?;
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window.
            command.creation_flags(0x0800_0000);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "The speech program could not be started.")?;
        if let Some(mut input) = child.stdin.take() {
            // On its own thread: a voice takes the text as slowly as it speaks.
            std::thread::spawn(move || {
                let _ = input.write_all(text.as_bytes());
            });
        }
        self.child = Some(child);
        Ok(())
    }

    /// Stops the voice, if it is speaking.
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let running = matches!(child.try_wait(), Ok(None));
            let _ = child.kill();
            let _ = child.wait();
            // Speech Dispatcher speaks in a service of its own, which has to be told.
            if running && let Some(spd) = find("spd-say").filter(|_| cfg!(target_os = "linux")) {
                let _ = Command::new(spd).arg("--cancel").status();
            }
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop();
    }
}
