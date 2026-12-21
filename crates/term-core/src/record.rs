//! Recording a session in the asciicast v2 format (one JSON header line, then one JSON line per
//! event). Only what the program prints is recorded, never what is typed, so passwords typed at a
//! prompt do not end up in the file.

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Writes the events of one recording.
pub struct Recorder {
    out: BufWriter<File>,
    started: Instant,
    /// The end of the last chunk when it stopped in the middle of a character.
    carry: Vec<u8>,
}

/// Appends `s` to `out` as the inside of a JSON string.
fn escape(s: &str, out: &mut String) {
    use std::fmt::Write as _;
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
}

impl Recorder {
    /// Creates the file (readable by the owner only) and writes the header.
    pub fn create(path: &Path, cols: u16, rows: u16, title: &str) -> std::io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut out = BufWriter::new(options.open(path)?);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut name = String::new();
        escape(title, &mut name);
        writeln!(
            out,
            "{{\"version\":2,\"width\":{cols},\"height\":{rows},\"timestamp\":{stamp},\"title\":\"{name}\",\"env\":{{\"TERM\":\"xterm-256color\"}}}}"
        )?;
        out.flush()?;
        Ok(Self {
            out,
            started: Instant::now(),
            carry: Vec::new(),
        })
    }

    fn event(&mut self, kind: &str, data: &str) -> bool {
        let mut body = String::with_capacity(data.len() + 8);
        escape(data, &mut body);
        let t = self.started.elapsed().as_secs_f64();
        writeln!(self.out, "[{t:.6},\"{kind}\",\"{body}\"]").is_ok() && self.out.flush().is_ok()
    }

    /// Records output. Returns false when the file can no longer be written.
    pub fn output(&mut self, data: &[u8]) -> bool {
        let mut bytes = std::mem::take(&mut self.carry);
        bytes.extend_from_slice(data);
        let text = match std::str::from_utf8(&bytes) {
            Ok(t) => t.to_string(),
            Err(e) => {
                let good = e.valid_up_to();
                // A character cut at the end waits for the next chunk; real garbage is replaced.
                if e.error_len().is_none() {
                    self.carry = bytes[good..].to_vec();
                    String::from_utf8_lossy(&bytes[..good]).into_owned()
                } else {
                    String::from_utf8_lossy(&bytes).into_owned()
                }
            }
        };
        text.is_empty() || self.event("o", &text)
    }

    /// Records a new window size.
    pub fn resize(&mut self, cols: u16, rows: u16) -> bool {
        self.event("r", &format!("{cols}x{rows}"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    fn read(path: &Path) -> Vec<String> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn a_recording_has_a_header_and_one_line_per_event() {
        let dir = std::env::temp_dir().join(format!("tessarum-rec-{}", std::process::id()));
        let path = dir.join("a.cast");
        let _ = std::fs::remove_file(&path);
        let mut r = Recorder::create(&path, 80, 24, "my \"box\"").expect("create");
        assert!(r.output(b"hi \x1b[31mred\x1b[0m\r\n"));
        assert!(r.resize(100, 30));
        let lines = read(&path);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("{\"version\":2,\"width\":80,\"height\":24,"));
        assert!(lines[0].contains("\"title\":\"my \\\"box\\\"\""));
        assert!(lines[1].ends_with(",\"o\",\"hi \\u001b[31mred\\u001b[0m\\r\\n\"]"));
        assert!(lines[2].ends_with(",\"r\",\"100x30\"]"));
        // A file that exists is never overwritten.
        assert!(Recorder::create(&path, 80, 24, "x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_character_split_between_chunks_is_not_broken() {
        let dir = std::env::temp_dir().join(format!("tessarum-rec2-{}", std::process::id()));
        let path = dir.join("b.cast");
        let _ = std::fs::remove_file(&path);
        let mut r = Recorder::create(&path, 80, 24, "t").expect("create");
        let bytes = "привет".as_bytes();
        assert!(r.output(&bytes[..3]));
        assert!(r.output(&bytes[3..]));
        let lines = read(&path);
        let text: String = lines[1..].join("");
        assert!(!text.contains('\u{fffd}'), "{text}");
        assert!(text.contains("\"п\"") && text.contains("\"ривет\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("tessarum-rec3-{}", std::process::id()));
        let path = dir.join("c.cast");
        let _ = std::fs::remove_file(&path);
        let _r = Recorder::create(&path, 80, 24, "t").expect("create");
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o077, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
