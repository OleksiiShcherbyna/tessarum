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

/// The whole way in: sign in over SSH, start the server there, switch to UDP. Needs a running
/// `sshd` and a `mosh-server`; named by `MOSH_E2E` as `ssh_port;key_file;known_hosts_line;wrapper`.
#[test]
fn the_whole_start_through_ssh_works() {
    use term_api::{OpenRequest, Registry};
    let Ok(spec) = std::env::var("MOSH_E2E") else {
        return;
    };
    let parts: Vec<&str> = spec.split(';').collect();
    let (port, key_file, host_line, wrapper) = (parts[0], parts[1], parts[2], parts[3]);
    let dir = std::env::temp_dir().join(format!("tessarum-mosh-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let known = dir.join("known_hosts");
    std::fs::write(&known, format!("{host_line}\n")).expect("known hosts");

    let mut registry = Registry::new();
    registry
        .load(&term_mosh::MoshModule::new(known))
        .expect("module");
    let settings = format!(
        "host = \"127.0.0.1\"\nport = {port}\nuser = \"{}\"\nidentity = \"{key_file}\"\nagent = false\nserver = \"{wrapper}\"\nlocale = \"C.UTF-8\"\n",
        std::env::var("USER").expect("user")
    );
    let transport = registry
        .open(
            "mosh",
            &OpenRequest {
                settings: settings.parse().expect("toml"),
                cols: 80,
                rows: 24,
                secrets: Default::default(),
                later: Default::default(),
            },
        )
        .expect("open");
    let read_until = |needle: &str| {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut seen = String::new();
        let mut buf = [0u8; 4096];
        while Instant::now() < deadline && !seen.contains(needle) {
            let n = transport.read(&mut buf).expect("read");
            if n == 0 {
                break;
            }
            seen.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        seen
    };
    let up = read_until("connected over UDP");
    assert!(up.contains("connected over UDP"), "got {up:?}");
    assert!(!up.contains("MOSH CONNECT"), "the connect line is hidden");
    // The remote shell answers over UDP.
    transport.write_all(b"echo e2e-$((6*7))\r").expect("write");
    let out = read_until("e2e-42");
    assert!(out.contains("e2e-42"), "got {out:?}");
    transport.close();
    let _ = std::fs::remove_dir_all(&dir);
}
