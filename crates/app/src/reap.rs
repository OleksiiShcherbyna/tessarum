//! Programs that are started and left to run: a browser, a file manager, an editor, a new window.
//! Each is waited for on a thread of its own, or it would stay as a zombie until this program ends.

use std::io;
use std::process::Command;

/// Starts `command` and does not wait for it.
pub fn spawn(command: &mut Command) -> io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::Builder::new()
        .name("tessarum-reap".into())
        .spawn(move || {
            let _ = child.wait();
        })
        .map(drop)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_program_that_ended_is_collected() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("pid");
        let mut c = Command::new("sh");
        c.args(["-c", "echo $$ > \"$0\""]).arg(&file);
        spawn(&mut c).expect("spawn");
        let start = Instant::now();
        loop {
            // Gone from the process table altogether: a zombie would still be listed.
            if let Ok(pid) = std::fs::read_to_string(&file)
                && !pid.trim().is_empty()
                && !std::path::Path::new("/proc").join(pid.trim()).exists()
            {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "left as a zombie");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
