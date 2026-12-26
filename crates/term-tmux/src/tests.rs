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

/// A session on the screen of a terminal: what the window does with a pane.
#[cfg(unix)]
struct Window {
    session: term_core::Session,
}

#[cfg(unix)]
impl Window {
    /// Runs `line` as a server would for an SSH channel, with a home and a tmux of its own.
    fn open(line: &str, home: &std::path::Path, shell: &str, path: &str) -> Self {
        let text = home.to_string_lossy().into_owned();
        let pty = LocalPty::spawn(
            &LocalConfig {
                program: Some("/bin/sh".into()),
                args: vec!["-c".into(), line.into()],
                cwd: None,
                env: [
                    ("HOME", text.as_str()),
                    ("ZDOTDIR", text.as_str()),
                    ("TMUX_TMPDIR", text.as_str()),
                    ("TMUX", ""),
                    ("SHELL", shell),
                    ("PATH", path),
                ]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .to_vec(),
            },
            80,
            24,
        )
        .expect("shell starts");
        let control = Control::when_asked(Arc::new(pty));
        let session = term_core::Session::with_transport(
            control.first_pane(),
            &term_core::SessionConfig {
                cols: 80,
                rows: 24,
                ..term_core::SessionConfig::default()
            },
        )
        .expect("session");
        Self { session }
    }

    fn screen(&self) -> String {
        let s = self.session.snapshot().expect("snapshot");
        (0..s.rows).map(|r| s.row_text(r) + "\n").collect()
    }

    fn wait(&self, what: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while !self.screen().contains(what) {
            assert!(Instant::now() < end, "no {what:?} in:\n{}", self.screen());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn type_line(&self, line: &str) {
        self.session
            .write(format!("{line}\n").as_bytes())
            .expect("write");
    }

    fn ran(&self) -> Vec<(String, Option<i32>)> {
        let blocks = self.session.command_blocks().expect("blocks");
        (0..blocks.len())
            .filter_map(|i| {
                let text = self.session.command_text(i).ok()??;
                (!text.is_empty()).then_some((text, blocks[i].exit))
            })
            .collect()
    }
}

#[cfg(unix)]
fn kill_tmux(home: &std::path::Path) {
    let _ = std::process::Command::new("tmux")
        .env("TMUX_TMPDIR", home)
        .env("TMUX", "")
        .arg("kill-server")
        .output();
}

#[cfg(unix)]
fn kept_session(after: Option<&str>) {
    if !std::path::Path::new("/bin/zsh").exists()
        || std::process::Command::new("tmux")
            .arg("-V")
            .output()
            .is_err()
    {
        return;
    }
    // Short, so that the path of tmux's socket fits.
    let home = tempfile::Builder::new()
        .prefix("tt")
        .tempdir_in("/tmp")
        .expect("dir");
    std::fs::write(home.path().join(".zshrc"), "PS1='prompt> '\n").expect("write");
    let line =
        term_config::persist_blocks_command("kept", after, &term_core::remote_shell_command());
    let path = std::env::var("PATH").unwrap_or_default();
    let first = Window::open(&line, home.path(), "/bin/zsh", &path);
    first.wait("prompt>");
    first.type_line("false");
    first.type_line("echo one-$((1+1))");
    first.wait("one-2");
    first.type_line("echo ready");
    first.wait("\nready");
    let ran = first.ran();
    assert!(
        ran.contains(&("false".to_string(), Some(1)))
            && ran.contains(&("echo one-$((1+1))".to_string(), Some(0))),
        "{ran:?}\n{}",
        first.screen()
    );
    // The connection drops; the work on the server stays.
    drop(first);
    let again = Window::open(&line, home.path(), "/bin/zsh", &path);
    again.wait("one-2");
    again.type_line("echo two-$((2+2))");
    again.wait("two-4\nprompt>");
    let screen = again.screen();
    assert!(screen.contains("prompt> echo two-"), "{screen}");
    again.type_line("false");
    again.type_line("echo end");
    again.wait("\nend");
    assert!(
        again.ran().contains(&("false".to_string(), Some(1))),
        "{:?}",
        again.ran()
    );
    drop(again);
    kill_tmux(home.path());
}

#[cfg(unix)]
#[test]
fn a_kept_session_has_command_blocks_and_comes_back_with_its_text() {
    kept_session(None);
}

#[cfg(unix)]
#[test]
fn a_kept_session_with_a_line_to_type_has_blocks_too() {
    kept_session(Some("cd /usr"));
}

/// Without tmux or screen, and before either of them, it is an ordinary terminal.
#[cfg(unix)]
#[test]
fn a_server_without_tmux_gives_a_plain_shell_that_still_marks() {
    if !std::path::Path::new("/bin/zsh").exists() {
        return;
    }
    let home = tempfile::tempdir().expect("dir");
    std::fs::write(home.path().join(".zshrc"), "PS1='prompt> '\n").expect("write");
    // What a password prompt looks like, answered before anything else starts.
    let line = format!(
        "printf 'Password: '; read secret; echo got-$secret; {}",
        term_config::persist_blocks_command("none", None, &term_core::remote_shell_command())
    );
    // A PATH with the tools the set-up needs and neither tmux nor screen.
    let tools = home.path().join("bin");
    std::fs::create_dir(&tools).expect("dir");
    for tool in ["sh", "cat", "mktemp", "rm", "rmdir"] {
        let from = ["/bin", "/usr/bin"]
            .iter()
            .map(|d| std::path::Path::new(d).join(tool))
            .find(|p| p.exists())
            .expect("tool");
        std::os::unix::fs::symlink(from, tools.join(tool)).expect("link");
    }
    let window = Window::open(&line, home.path(), "/bin/zsh", &tools.to_string_lossy());
    window.wait("Password:");
    window.type_line("abc");
    window.wait("got-abc");
    window.wait("prompt>");
    window.type_line("echo plain");
    window.wait("\nplain");
    assert!(
        window.ran().contains(&("echo plain".to_string(), Some(0))),
        "{:?}",
        window.ran()
    );
}

/// A server with screen and no tmux keeps the session in screen, as it did without blocks.
#[cfg(unix)]
#[test]
fn without_tmux_screen_still_keeps_the_session() {
    if !std::path::Path::new("/usr/bin/screen").exists()
        || !std::path::Path::new("/bin/zsh").exists()
    {
        return;
    }
    let home = tempfile::Builder::new()
        .prefix("ts")
        .tempdir_in("/tmp")
        .expect("dir");
    std::fs::write(home.path().join(".zshrc"), "PS1='prompt> '\n").expect("write");
    let name = format!("tess-test-{}", std::process::id());
    let line = term_config::persist_blocks_command(&name, None, &term_core::remote_shell_command());
    // No tmux on this PATH.
    let first = Window::open(&line, home.path(), "/bin/zsh", "/usr/bin:/bin");
    first.wait("prompt>");
    first.type_line("echo kept-$((3+3))");
    first.wait("kept-6");
    drop(first);
    // The hangup takes screen a moment on a busy machine: coming back before it has let go
    // of the old terminal draws nothing.
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let listed = std::process::Command::new("/usr/bin/screen")
            .env("HOME", home.path())
            .arg("-ls")
            .output()
            .expect("screen");
        let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
        if listed
            .lines()
            .any(|l| l.contains(&name) && l.contains("(Detached)"))
        {
            break;
        }
        assert!(Instant::now() < end, "never detached: {listed}");
        std::thread::sleep(Duration::from_millis(50));
    }
    let again = Window::open(&line, home.path(), "/bin/zsh", "/usr/bin:/bin");
    // Apple's screen now and then comes back without drawing on a busy machine: it is asked
    // to draw again. Should the text still be missing, say what screen itself holds.
    let screen = |args: &[&str]| {
        let out = std::process::Command::new("/usr/bin/screen")
            .env("HOME", home.path())
            .args(args)
            .output()
            .expect("screen");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let end = Instant::now() + Duration::from_secs(30);
    let mut asked = Instant::now();
    while !again.screen().contains("kept-6") {
        if Instant::now() >= end {
            let copy = home.path().join("hardcopy");
            screen(&[
                "-S",
                &name,
                "-p",
                "0",
                "-X",
                "hardcopy",
                &copy.to_string_lossy(),
            ]);
            std::thread::sleep(Duration::from_millis(500));
            panic!(
                "nothing drawn after coming back\nsessions: {}\nscreen holds: {:?}\nshown: {:?}",
                screen(&["-ls"]),
                std::fs::read_to_string(&copy),
                again.screen().trim()
            );
        }
        if asked.elapsed() >= Duration::from_secs(2) {
            screen(&["-S", &name, "-X", "redisplay"]);
            asked = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = std::process::Command::new("/usr/bin/screen")
        .env("HOME", home.path())
        .args(["-S", &name, "-X", "quit"])
        .output();
}
