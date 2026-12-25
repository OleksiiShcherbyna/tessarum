#![allow(clippy::expect_used)]
#![cfg(unix)]
//! Command blocks in a real zsh that was set up by nobody.

use std::time::{Duration, Instant};

use term_core::{Integration, Session, SessionConfig, shell_integration};

#[test]
fn zsh_marks_its_commands_by_itself_and_keeps_the_persons_settings() {
    if !std::path::Path::new("/bin/zsh").exists() {
        return;
    }
    let ours = tempfile::tempdir().expect("dir");
    let theirs = tempfile::tempdir().expect("dir");
    // A person's files: a variable from .zshenv, and a theme that writes the prompt every time.
    std::fs::write(theirs.path().join(".zshenv"), "export FROM_ZSHENV=yes\n").expect("write");
    std::fs::write(
        theirs.path().join(".zshrc"),
        "theme() { PS1=\"theme[$?]> \" }\nprecmd_functions+=(theme)\n",
    )
    .expect("write");
    let person = vec![(
        "ZDOTDIR".to_string(),
        theirs.path().to_string_lossy().into_owned(),
    )];
    let added = shell_integration(Some("/bin/zsh"), &[], &person, ours.path()).expect("set up");
    let mut env = person;
    for (k, v) in added.env {
        env.retain(|(have, _)| *have != k);
        env.push((k, v));
    }
    let session = Session::spawn(SessionConfig {
        program: Some("/bin/zsh".into()),
        args: vec!["-i".into()],
        env,
        cols: 80,
        rows: 20,
        ..SessionConfig::default()
    })
    .expect("spawn");
    let screen = || {
        let s = session.snapshot().expect("snapshot");
        (0..s.rows)
            .map(|r| s.row_text(r) + "\n")
            .collect::<String>()
    };
    let wait = |what: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while !screen().contains(what) {
            assert!(Instant::now() < end, "no {what:?} in:\n{}", screen());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait("theme[0]>");
    session
        .write(b"echo $FROM_ZSHENV-$ZDOTDIR:t\n")
        .expect("write");
    let dir = theirs.path().file_name().expect("name").to_string_lossy();
    wait(&format!("yes-{dir}"));
    session.write(b"false\n").expect("write");
    // The person's prompt still sees how the command ended.
    wait("theme[1]>");
    session.write(b"echo done\n").expect("write");
    wait("done\ntheme[0]>");

    let blocks = session.command_blocks().expect("blocks");
    let ran: Vec<(Option<String>, Option<i32>)> = (0..blocks.len())
        .map(|i| (session.command_text(i).expect("text"), blocks[i].exit))
        .filter(|(text, _)| text.as_deref().is_some_and(|t| !t.is_empty()))
        .collect();
    assert_eq!(ran.len(), 3, "{ran:?}");
    assert_eq!(ran[1], (Some("false".to_string()), Some(1)));
    assert_eq!(ran[2], (Some("echo done".to_string()), Some(0)));
}

#[test]
fn a_new_bash_marks_its_commands_by_itself() {
    // macOS ships bash 3.2, which cannot; a newer one is where installers put it.
    let Some(bash) = [
        "/opt/homebrew/bin/bash",
        "/usr/local/bin/bash",
        "/usr/bin/bash",
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists()) else {
        return;
    };
    let ours = tempfile::tempdir().expect("dir");
    let home = tempfile::tempdir().expect("dir");
    std::fs::write(
        home.path().join(".bashrc"),
        "theme() { PS1=\"theme[$?]> \"; }\nPROMPT_COMMAND=theme\n",
    )
    .expect("write");
    let added = shell_integration(Some(bash), &[], &[], ours.path()).expect("set up");
    let session = Session::spawn(SessionConfig {
        program: Some(bash.into()),
        args: added.args.into_iter().chain(["-i".to_string()]).collect(),
        env: vec![("HOME".into(), home.path().to_string_lossy().into_owned())],
        cols: 80,
        rows: 20,
        ..SessionConfig::default()
    })
    .expect("spawn");
    let screen = || {
        let s = session.snapshot().expect("snapshot");
        (0..s.rows)
            .map(|r| s.row_text(r) + "\n")
            .collect::<String>()
    };
    let wait = |what: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while !screen().contains(what) {
            assert!(Instant::now() < end, "no {what:?} in:\n{}", screen());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait("theme[0]>");
    session.write(b"false\n").expect("write");
    wait("theme[1]>");
    session.write(b"echo done\n").expect("write");
    wait("done\ntheme[0]>");
    let blocks = session.command_blocks().expect("blocks");
    let ran: Vec<(Option<String>, Option<i32>)> = (0..blocks.len())
        .map(|i| (session.command_text(i).expect("text"), blocks[i].exit))
        .filter(|(text, _)| text.as_deref().is_some_and(|t| !t.is_empty()))
        .collect();
    assert_eq!(
        ran,
        vec![
            (Some("false".to_string()), Some(1)),
            (Some("echo done".to_string()), Some(0))
        ]
    );
}

#[test]
fn only_an_interactive_shell_is_touched() {
    let dir = tempfile::tempdir().expect("dir");
    let none = |program: &str, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        shell_integration(Some(program), &args, &[], dir.path()).expect("ok")
            == Integration::default()
    };
    assert!(!none("/bin/bash", &[]));
    assert!(none("/bin/bash", &["-l"]));
    assert!(none("fish", &[]));
    assert!(none("/bin/zsh", &["-c", "ls"]));
    assert!(none("tmux", &["-CC"]));
    assert!(!none("/opt/homebrew/bin/zsh", &["-l"]));
}

/// What an SSH server is asked to run, run here instead by `/bin/sh` as `sshd` would.
fn a_server_shell_marks_its_commands(shell: &str, startup: &str, login_file: &str) {
    let home = tempfile::tempdir().expect("dir");
    let tmp = tempfile::tempdir().expect("dir");
    std::fs::write(home.path().join(login_file), startup).expect("write");
    let session = Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), term_core::remote_shell_command()],
        env: vec![
            ("HOME".into(), home.path().to_string_lossy().into_owned()),
            ("SHELL".into(), shell.into()),
            ("TMPDIR".into(), tmp.path().to_string_lossy().into_owned()),
            ("ZDOTDIR".into(), home.path().to_string_lossy().into_owned()),
        ],
        cols: 80,
        rows: 40,
        ..SessionConfig::default()
    })
    .expect("spawn");
    let screen = || {
        let s = session.snapshot().expect("snapshot");
        (0..s.rows)
            .map(|r| s.row_text(r) + "\n")
            .collect::<String>()
    };
    let wait = |what: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while !screen().contains(what) {
            assert!(Instant::now() < end, "no {what:?} in:\n{}", screen());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait("theme[0]>");
    session.write(b"false\n").expect("write");
    wait("theme[1]>");
    session.write(b"echo done\n").expect("write");
    wait("done\ntheme[0]>");
    let blocks = session.command_blocks().expect("blocks");
    let ran: Vec<(Option<String>, Option<i32>)> = (0..blocks.len())
        .map(|i| (session.command_text(i).expect("text"), blocks[i].exit))
        .filter(|(text, _)| text.as_deref().is_some_and(|t| !t.is_empty()))
        .collect();
    assert_eq!(
        ran,
        vec![
            (Some("false".to_string()), Some(1)),
            (Some("echo done".to_string()), Some(0))
        ]
    );
    let left: Vec<_> = std::fs::read_dir(tmp.path())
        .expect("read")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("tessarum."))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_servers_zsh_marks_its_commands_and_leaves_nothing_behind() {
    if !std::path::Path::new("/bin/zsh").exists() {
        return;
    }
    a_server_shell_marks_its_commands(
        "/bin/zsh",
        "theme() { PS1=\"theme[$?]> \" }\nprecmd_functions+=(theme)\n",
        ".zshrc",
    );
}

#[test]
fn a_servers_bash_marks_its_commands_and_leaves_nothing_behind() {
    let Some(bash) = [
        "/opt/homebrew/bin/bash",
        "/usr/local/bin/bash",
        "/usr/bin/bash",
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists()) else {
        return;
    };
    a_server_shell_marks_its_commands(
        bash,
        "theme() { PS1=\"theme[$?]> \"; }\nPROMPT_COMMAND=theme\n",
        ".profile",
    );
}
