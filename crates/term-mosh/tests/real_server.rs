#![allow(clippy::expect_used)]
//! Talks to a real `mosh-server` when `MOSH_SERVER` names one (a path to the program), and does
//! nothing otherwise.

use std::process::Command;
use std::time::{Duration, Instant};

use term_mosh::{Link, decode_key};

fn read_until(link: &Link, needle: &str, within: Duration) -> String {
    let deadline = Instant::now() + within;
    let mut seen = String::new();
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline && !seen.contains(needle) {
        let n = link.read(&mut buf).expect("read");
        if n == 0 {
            break;
        }
        seen.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    seen
}

#[test]
fn a_real_mosh_server_answers() {
    let Ok(server) = std::env::var("MOSH_SERVER") else {
        return;
    };
    let out = Command::new(server)
        .args([
            "new",
            "-i",
            "127.0.0.1",
            "-c",
            "8",
            "-p",
            "60190",
            "--",
            "sh",
            "-c",
        ])
        .arg("echo MOSH_TEST_OK; read x; echo got:$x; sleep 5")
        .env("LANG", "C.UTF-8")
        .output()
        .expect("run mosh-server");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text
        .lines()
        .find(|l| l.starts_with("MOSH CONNECT"))
        .expect("connect line");
    let mut w = line.split_whitespace().skip(2);
    let port: u16 = w.next().expect("port").parse().expect("number");
    let key = decode_key(w.next().expect("key")).expect("key");

    let link = Link::connect(([127, 0, 0, 1], port).into(), &key, 80, 24).expect("connect");
    let first = read_until(&link, "MOSH_TEST_OK", Duration::from_secs(5));
    assert!(first.contains("MOSH_TEST_OK"), "got {first:?}");
    link.write(b"abc\r").expect("write");
    let second = read_until(&link, "got:abc", Duration::from_secs(5));
    assert!(second.contains("got:abc"), "got {second:?}");
    link.resize(100, 30).expect("resize");
}
