//! The work a profile-guided build learns from (`TESSARUM_PGO=1 cargo xtask mac`): the kinds of
//! output a terminal meets in a day, fed through whole sessions in the small pieces a
//! pseudo-terminal hands out. These are deliberately not the streams of `cargo xtask
//! throughput`, so that the profile is not fitted to the measurement.

#![allow(clippy::expect_used)]

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use term_core::{Session, SessionConfig, SessionEvent};

/// A connection that hands out its data a little at a time.
struct Drip {
    data: Mutex<(Vec<u8>, usize)>,
}

impl term_api::Transport for Drip {
    fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut g = self.data.lock().expect("lock");
        let (data, at) = &mut *g;
        let n = 1024.min(buf.len()).min(data.len() - *at);
        buf[..n].copy_from_slice(&data[*at..*at + n]);
        *at += n;
        Ok(n)
    }
    fn write_all(&self, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn resize(&self, _: u16, _: u16) -> std::io::Result<()> {
        Ok(())
    }
    fn close(&self) {}
}

/// Build logs, listings, a diff, text in several scripts and a full-screen program redrawing.
fn stream() -> Vec<u8> {
    let mut out = String::new();
    for i in 0..4000u32 {
        let _ = write!(
            out,
            "   \x1b[1;32mCompiling\x1b[0m crate-{i} v0.{}.{}\r\n",
            i % 7,
            i % 13
        );
        let _ = write!(
            out,
            "2026-01-02T03:04:{:02}Z INFO request id={i} path=/api/v1/items status=200\r\n",
            i % 60
        );
        let _ = write!(
            out,
            "drwxr-xr-x  5 user staff  160 Jan  2 03:04 \x1b[01;34mdir{i}\x1b[0m\r\n"
        );
        let _ = write!(
            out,
            "\x1b[31m-let old = {i};\x1b[m\r\n\x1b[32m+let new = {i};\x1b[m\r\n"
        );
        let _ = write!(
            out,
            "\x1b[38;5;{}mindexed\x1b[0m \x1b[38;2;{};90;200mrgb\x1b[0m\r\n",
            i % 256,
            i % 256
        );
        let _ = write!(
            out,
            "Съешь ещё этих булок 漢字かな │├─┤ ▀▄█ naïve 🚀 e\u{301}\r\n"
        );
        let _ = write!(
            out,
            "{i}\r\n{}\r\n",
            "long line that has to wrap ".repeat(1 + (i % 9) as usize)
        );
        let _ = write!(out, "\rprogress {:3}%\x1b[K", i % 101);
        if i % 200 == 0 {
            out.push_str("\x1b]0;title\x07\x1b[?1049h\x1b[2J");
            for frame in 0..30 {
                for row in 1..30 {
                    let _ = write!(
                        out,
                        "\x1b[{row};1H\x1b[7m{row:3}\x1b[27m value {frame} \x1b[2Kbar ###\x1b[{row};60Hend"
                    );
                }
                out.push_str("\x1b[5;20r\x1b[3S\x1b[2T\x1b[r\x1b[4@\x1b[2P\x1b[L\x1b[M");
            }
            out.push_str("\x1b[?1049l");
        }
    }
    out.into_bytes()
}

/// Long stretches of one kind, as `cat`, `find` or a chatty server print them: a few megabytes
/// with nothing else in between, which is when speed is felt.
fn floods() -> Vec<Vec<u8>> {
    let flood = |line: &dyn Fn(u32) -> String| {
        let mut out = Vec::with_capacity(4_100_000);
        let mut i = 0;
        while out.len() < 4_000_000 {
            out.extend_from_slice(line(i).as_bytes());
            out.extend_from_slice(b"\r\n");
            i += 1;
        }
        out
    };
    vec![
        flood(&|i| {
            format!("node_modules/pkg-{i}/lib/internal/index.js: exports resolved in {i} us")
        }),
        flood(&|i| (i * 3).to_string()),
        flood(&|i| format!("\x1b[36mGET\x1b[0m /health \x1b[1;32m200\x1b[0m {i} ms")),
        flood(&|i| {
            format!(
                "\x1b[38;2;{};{};128mpixel {i}\x1b[48;2;20;20;{}m tile\x1b[m",
                i % 251,
                i % 241,
                i % 239
            )
        }),
        flood(&|i| format!("Запись {i}: всё в порядке — ログ ✓ │ 0x{i:08x}")),
    ]
}

fn main() {
    let mut inputs = vec![stream()];
    inputs.extend(floods());
    for (cols, rows) in [(80, 24), (230, 60)] {
        for data in &inputs {
            let transport = Arc::new(Drip {
                data: Mutex::new((data.clone(), 0)),
            });
            let config = SessionConfig {
                cols,
                rows,
                scrollback: 10_000,
                ..SessionConfig::default()
            };
            let session = Session::with_transport(transport, &config).expect("session");
            let mut events = 0u32;
            loop {
                match session.wait_event(Duration::from_millis(50)) {
                    Some(SessionEvent::Exited(_)) => break,
                    _ => events += 1,
                }
                if events.is_multiple_of(64) {
                    let _ = session.snapshot();
                }
            }
            // Narrower and wider again: the history is wrapped anew.
            let _ = session.resize(cols / 2, rows);
            let _ = session.resize(cols, rows);
            let _ = session.snapshot();
        }
    }
}
