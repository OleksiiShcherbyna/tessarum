//! Tests of the tmux control mode parser.
use std::time::{Duration, Instant};

use term_core::{LocalConfig, LocalPty};

use super::*;

#[test]
fn octal_escapes_become_bytes() {
    assert_eq!(unescape("hi\\015\\012"), b"hi\r\n");
    assert_eq!(unescape("a\\134b"), b"a\\b");
    assert_eq!(unescape("plain \\x"), b"plain \\x");
}

#[test]
fn a_pane_nobody_reads_keeps_only_the_newest_output() {
    let q = Queue::default();
    q.push(&vec![b'a'; MOST_WAITING]);
    q.push(b"end");
    let data = lock(&q.data);
    assert_eq!(data.0.len(), MOST_WAITING);
    assert_eq!(data.0.back(), Some(&b'd'));
}

/// Reads from a transport until `want` shows up or ten seconds pass.
fn read_until(t: &Arc<dyn Transport>, want: &str) -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = Arc::clone(t);
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut seen = String::new();
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(200)) {
            seen.push_str(&String::from_utf8_lossy(&chunk));
            if seen.contains(want) {
                break;
            }
        }
    }
    seen
}

/// A real tmux, on a socket of its own so that the person's tmux is never touched.
#[test]
fn a_real_tmux_pane_shows_output_and_takes_input() {
    if std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .is_err()
    {
        return;
    }
    let socket = format!("tessarum-test-{}", std::process::id());
    let pty = LocalPty::spawn(
        &LocalConfig {
            program: Some("tmux".into()),
            args: ["-L", &socket, "-CC", "new-session", "-s", "t", "cat"]
                .map(String::from)
                .to_vec(),
            cwd: None,
            env: vec![("TMUX".into(), String::new())],
        },
        80,
        24,
    )
    .expect("tmux starts");
    let control = Control::start(Arc::new(pty));
    let pane = control.first_pane();
    // `cat` echoes what is typed: it comes back as the pane's output.
    let started = Instant::now();
    while pane.write_all(b"hello-tmux\n").is_err() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "pane never got its id"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let seen = read_until(&pane, "hello-tmux");
    pane.close();
    let _ = std::process::Command::new("tmux")
        .args(["-L", &socket, "kill-server"])
        .output();
    assert!(seen.contains("hello-tmux"), "saw: {seen:?}");
}

#[test]
fn a_new_tmux_window_arrives_as_a_fresh_pane() {
    if std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .is_err()
    {
        return;
    }
    let socket = format!("tessarum-test-w-{}", std::process::id());
    let pty = LocalPty::spawn(
        &LocalConfig {
            program: Some("tmux".into()),
            args: ["-L", &socket, "-CC", "new-session", "-s", "t", "cat"]
                .map(String::from)
                .to_vec(),
            cwd: None,
            env: vec![("TMUX".into(), String::new())],
        },
        80,
        24,
    )
    .expect("tmux starts");
    let control = Control::start(Arc::new(pty));
    let first = control.first_pane();
    let started = Instant::now();
    while first.write_all(b"x").is_err() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "pane never got its id"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    control.send(Reply::Ignore, "new-window cat").expect("send");
    let mut got = Vec::new();
    while got.is_empty() && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
        got = control.take_fresh();
    }
    first.close();
    let _ = std::process::Command::new("tmux")
        .args(["-L", &socket, "kill-server"])
        .output();
    assert_eq!(got.len(), 1, "the new window should show up once");
}
