//! A program that ends must be seen to end, on every system: a pseudo-console of Windows does not
//! end its output by itself.

#![allow(clippy::expect_used)]

use std::time::{Duration, Instant};

use term_core::{Session, SessionConfig, SessionEvent};

#[test]
fn the_end_of_a_program_is_reported_with_its_code() {
    let (program, args): (&str, [&str; 2]) = if cfg!(windows) {
        ("cmd.exe", ["/c", "exit 7"])
    } else {
        ("/bin/sh", ["-c", "exit 7"])
    };
    let session = Session::spawn(SessionConfig {
        program: Some(program.into()),
        args: args.map(String::from).to_vec(),
        ..SessionConfig::default()
    })
    .expect("spawn");
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(SessionEvent::Exited(code)) = session.wait_event(Duration::from_millis(100)) {
            assert_eq!(code, Some(7));
            return;
        }
        assert!(Instant::now() < end, "the program's end was not seen");
    }
}
