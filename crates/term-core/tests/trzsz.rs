//! The trz/tsz transfer against the reference programs, when they are installed (`pip install
//! trzsz`): `tsz` offers a file to the terminal, `trz` waits for one. Skipped without them.

#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use term_core::{Session, SessionConfig, SessionEvent, ZmodemEvent};

fn program(name: &str) -> Option<String> {
    let dirs = std::env::var_os("TRZSZ_BIN")
        .into_iter()
        .chain(std::env::var_os("PATH"))
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>());
    dirs.map(|d| d.join(name))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

fn session(program: String, args: Vec<String>, dir: PathBuf) -> Session {
    Session::spawn(SessionConfig {
        program: Some(program),
        args,
        zmodem_dir: Some(dir),
        cols: 100,
        rows: 30,
        ..SessionConfig::default()
    })
    .expect("spawn")
}

fn sample() -> Vec<u8> {
    // Bytes of every value, long enough to need several lines of the protocol.
    (0..=255u8).cycle().take(300_000).collect()
}

#[test]
fn a_file_offered_by_tsz_is_saved() {
    let Some(tsz) = program("tsz") else {
        eprintln!("skipped: tsz is not installed");
        return;
    };
    let from = tempfile::tempdir().expect("dir");
    let to = tempfile::tempdir().expect("dir");
    let file = from.path().join("offered.bin");
    std::fs::write(&file, sample()).expect("write");
    let s = session(
        tsz,
        vec![file.to_string_lossy().into_owned()],
        to.path().into(),
    );

    let end = Instant::now() + Duration::from_secs(60);
    let mut finished = None;
    while Instant::now() < end && finished.is_none() {
        if let Some(SessionEvent::Zmodem(ZmodemEvent::Finished(t))) =
            s.wait_event(Duration::from_millis(200))
        {
            finished = Some(t);
        }
    }
    let text = finished.expect("the transfer ended");
    assert!(text.starts_with("Received"), "{text}");
    assert_eq!(
        std::fs::read(to.path().join("offered.bin")).expect("saved"),
        sample()
    );
}

#[test]
fn a_file_is_sent_to_trz() {
    let Some(trz) = program("trz") else {
        eprintln!("skipped: trz is not installed");
        return;
    };
    let from = tempfile::tempdir().expect("dir");
    let to = tempfile::tempdir().expect("dir");
    let file = from.path().join("sent.bin");
    std::fs::write(&file, sample()).expect("write");
    let s = session(
        trz,
        vec![to.path().to_string_lossy().into_owned()],
        from.path().into(),
    );

    let end = Instant::now() + Duration::from_secs(60);
    let mut finished = None;
    while Instant::now() < end && finished.is_none() {
        match s.wait_event(Duration::from_millis(200)) {
            Some(SessionEvent::Zmodem(ZmodemEvent::SendWanted)) => {
                s.zmodem_send(vec![file.clone()]);
            }
            Some(SessionEvent::Zmodem(ZmodemEvent::Finished(t))) => finished = Some(t),
            _ => {}
        }
    }
    let text = finished.expect("the transfer ended");
    assert!(text.starts_with("Sent"), "{text}");
    assert_eq!(
        std::fs::read(to.path().join("sent.bin")).expect("saved"),
        sample()
    );
}
