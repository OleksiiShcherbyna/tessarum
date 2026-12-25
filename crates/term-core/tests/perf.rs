#![allow(clippy::expect_used)]
#![cfg(unix)]
//! Speed measurements. They need a release build and are skipped in normal test runs:
//! `cargo test --release -p term-core --test perf -- --ignored --nocapture`

use std::time::{Duration, Instant};

use std::sync::Arc;

use term_core::{Session, SessionConfig, SessionEvent};

fn sh(script: &str, cols: u16, rows: u16, scrollback: usize) -> Session {
    Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), script.into()],
        cols,
        rows,
        scrollback,
        ..SessionConfig::default()
    })
    .expect("spawn")
}

fn wait_exit(s: &Session, limit: Duration) {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if let Some(SessionEvent::Exited(_)) = s.wait_event(Duration::from_millis(50)) {
            return;
        }
    }
    panic!("did not finish in {limit:?}");
}

fn resident_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|t| {
            t.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| {
                l.split_whitespace()
                    .nth(1)
                    .and_then(|n| n.parse::<f64>().ok())
            })
        })
        .or_else(|| {
            // Where there is no /proc: `ps` knows too.
            let out = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                .output()
                .ok()?;
            String::from_utf8_lossy(&out.stdout).trim().parse().ok()
        })
        .map_or(f64::NAN, |kb: f64| kb / 1024.0)
}

#[test]
#[ignore = "measurement"]
fn a_hundred_megabytes_of_output() {
    let started = Instant::now();
    let s = sh(
        "yes 'The quick brown fox jumps over the lazy dog 0123456789' | head -c 100000000",
        120,
        40,
        100_000,
    );
    wait_exit(&s, Duration::from_secs(120));
    let secs = started.elapsed().as_secs_f64();
    println!(
        "100 MB through the emulator: {secs:.2} s ({:.0} MB/s), resident {:.0} MB",
        100.0 / secs,
        resident_mb()
    );
    assert!(s.snapshot().is_ok());
}

#[test]
#[ignore = "measurement"]
fn a_key_press_reaches_the_screen_quickly() {
    let s = sh("cat", 80, 24, 1000);
    std::thread::sleep(Duration::from_millis(300));
    let mut worst = Duration::ZERO;
    let mut total = Duration::ZERO;
    let rounds = 50;
    for i in 0..rounds {
        let ch = char::from(b'a' + (i % 26) as u8);
        let before = s.snapshot().expect("snapshot").row_text(0).len();
        let t = Instant::now();
        s.write(ch.to_string().as_bytes()).expect("write");
        loop {
            let snap = s.snapshot().expect("snapshot");
            if snap.row_text(0).len() > before || snap.cursor.is_some_and(|c| c.row > 0) {
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(2), "no echo");
            std::thread::sleep(Duration::from_micros(200));
        }
        let d = t.elapsed();
        total += d;
        worst = worst.max(d);
        if i % 60 == 59 {
            s.write(b"\n").expect("write");
        }
    }
    println!(
        "key to screen: average {:.2} ms, worst {:.2} ms over {rounds} presses",
        total.as_secs_f64() * 1000.0 / f64::from(rounds),
        worst.as_secs_f64() * 1000.0
    );
}

#[test]
#[ignore = "measurement"]
fn memory_with_a_full_scrollback() {
    let before = resident_mb();
    let s = sh("seq 1 400000", 120, 40, 100_000);
    wait_exit(&s, Duration::from_secs(60));
    println!(
        "100k lines of scrollback: resident {:.0} MB (was {before:.0} MB)",
        resident_mb()
    );
    assert!(s.snapshot().is_ok());
}

#[test]
#[ignore = "measurement"]
fn memory_of_a_fresh_session() {
    let before = resident_mb();
    let s = sh("sleep 1", 120, 40, 100_000);
    std::thread::sleep(Duration::from_millis(300));
    println!(
        "one fresh session: resident {:.1} MB (was {before:.1} MB)",
        resident_mb()
    );
    assert!(s.snapshot().is_ok());
}

#[test]
#[ignore = "measurement; needs STREAMS=<dir with files named ascii, sgr, truecolor, unicode, seq>"]
fn big_files_through_a_session() {
    let Ok(dir) = std::env::var("STREAMS") else {
        return;
    };
    for name in ["ascii", "sgr", "truecolor", "unicode", "seq"] {
        let path = format!("{dir}/{name}");
        let mb = std::fs::metadata(&path).map_or(0.0, |m| m.len() as f64 / 1e6);
        let mut best = f64::MAX;
        for _ in 0..3 {
            let started = Instant::now();
            let s = sh(&format!("cat {path}"), 130, 34, 100_000);
            wait_exit(&s, Duration::from_secs(120));
            best = best.min(started.elapsed().as_secs_f64());
        }
        println!(
            "{name:<10} {mb:.0} MB in {best:.2} s = {:.0} MB/s",
            mb / best
        );
    }
}

/// A connection that hands out its data a little at a time, like a pseudo-terminal does.
struct Drip {
    data: std::sync::Mutex<(Vec<u8>, usize)>,
    piece: usize,
}

impl term_api::Transport for Drip {
    fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut g = self.data.lock().expect("lock");
        let (data, at) = &mut *g;
        let n = self.piece.min(buf.len()).min(data.len() - *at);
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

#[test]
#[ignore = "measurement; needs STREAMS=<dir with files named ascii, sgr, truecolor, unicode, seq>"]
fn big_files_in_small_pieces_like_a_mac_pty() {
    let Ok(dir) = std::env::var("STREAMS") else {
        return;
    };
    for name in ["ascii", "sgr", "truecolor", "unicode", "seq"] {
        let raw = std::fs::read(format!("{dir}/{name}")).expect("read");
        // A pseudo-terminal turns line feeds into carriage return and line feed.
        let mut data = Vec::with_capacity(raw.len() * 11 / 10);
        for b in raw {
            if b == b'\n' {
                data.push(b'\r');
            }
            data.push(b);
        }
        let mb = data.len() as f64 / 1e6;
        let mut best = f64::MAX;
        for _ in 0..3 {
            let t = Arc::new(Drip {
                data: std::sync::Mutex::new((data.clone(), 0)),
                piece: std::env::var("PIECE")
                    .ok()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(1024),
            });
            let started = Instant::now();
            let s = Session::with_transport(
                t,
                &SessionConfig {
                    cols: 111,
                    rows: 28,
                    scrollback: 100_000,
                    ..SessionConfig::default()
                },
            )
            .expect("session");
            wait_exit(&s, Duration::from_secs(120));
            best = best.min(started.elapsed().as_secs_f64());
        }
        println!(
            "{name:<10} {mb:.0} MB in {best:.2} s = {:.0} MB/s",
            mb / best
        );
    }
}
