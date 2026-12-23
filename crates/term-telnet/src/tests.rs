//! Tests of the telnet client.
use std::io::{Read, Write};
use std::net::TcpListener;

use super::*;

fn feed(f: &mut Filter, input: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (mut d, mut r) = (Vec::new(), Vec::new());
    f.feed(input, &mut d, &mut r);
    (d, r)
}

#[test]
fn text_passes_and_a_doubled_iac_is_one_byte() {
    let mut f = Filter::new(80, 24);
    let (d, r) = feed(&mut f, &[b'a', IAC, IAC, b'b']);
    assert_eq!(d, [b'a', 255, b'b']);
    assert!(r.is_empty());
}

#[test]
fn commands_split_across_reads_still_work() {
    let mut f = Filter::new(80, 24);
    let (d1, r1) = feed(&mut f, &[b'x', IAC]);
    let (d2, r2) = feed(&mut f, &[DO]);
    let (d3, r3) = feed(&mut f, &[NAWS, b'y']);
    assert_eq!([d1, d2, d3].concat(), b"xy");
    assert!(r1.is_empty() && r2.is_empty());
    assert_eq!(&r3[..3], &[IAC, WILL, NAWS]);
}

#[test]
fn the_server_echo_and_go_ahead_are_accepted_everything_else_refused() {
    let mut f = Filter::new(80, 24);
    let (_, r) = feed(
        &mut f,
        &[IAC, WILL, ECHO, IAC, WILL, SGA, IAC, WILL, 99, IAC, DO, 77],
    );
    assert_eq!(
        r,
        [IAC, DO, ECHO, IAC, DO, SGA, IAC, DONT, 99, IAC, WONT, 77]
    );
    // Saying the same thing again does not start a loop.
    let (_, r) = feed(&mut f, &[IAC, WILL, ECHO]);
    assert!(r.is_empty());
}

#[test]
fn window_size_is_sent_when_asked_and_when_it_changes() {
    let mut f = Filter::new(120, 40);
    let (_, r) = feed(&mut f, &[IAC, DO, NAWS]);
    assert_eq!(r, [IAC, WILL, NAWS, IAC, SB, NAWS, 0, 120, 0, 40, IAC, SE]);
    assert_eq!(
        f.set_size(255, 24),
        [IAC, SB, NAWS, 0, 255, 255, 0, 24, IAC, SE]
    );
    let mut quiet = Filter::new(80, 24);
    assert!(
        quiet.set_size(100, 30).is_empty(),
        "not asked: nothing sent"
    );
}

#[test]
fn the_terminal_type_is_told_on_request() {
    let mut f = Filter::new(80, 24);
    let (_, r) = feed(&mut f, &[IAC, DO, TTYPE]);
    assert_eq!(r, [IAC, WILL, TTYPE]);
    let (_, r) = feed(&mut f, &[IAC, SB, TTYPE, 1, IAC, SE]);
    let mut want = vec![IAC, SB, TTYPE, 0];
    want.extend(b"xterm-256color");
    want.extend([IAC, SE]);
    assert_eq!(r, want);
}

#[test]
fn a_huge_subnegotiation_is_dropped_not_stored() {
    let mut f = Filter::new(80, 24);
    let mut junk = vec![IAC, SB, 200];
    junk.extend(std::iter::repeat_n(7u8, 100_000));
    junk.extend([IAC, SE, b'o', b'k']);
    let (d, _) = feed(&mut f, &junk);
    assert_eq!(d, b"ok");
    assert!(f.sub.len() <= MAX_SB);
}

#[test]
fn what_you_type_is_made_safe_for_the_wire() {
    assert_eq!(encode_input(b"ls\r"), b"ls\r\0");
    assert_eq!(encode_input(b"a\r\nb"), b"a\r\nb");
    assert_eq!(encode_input(&[1, 255, 2]), [1, 255, 255, 2]);
}

#[test]
fn a_real_connection_negotiates_and_carries_text() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().expect("accept");
        s.write_all(&[IAC, DO, NAWS, IAC, WILL, ECHO])
            .expect("write");
        s.write_all(b"login: \xff\xff!").expect("write");
        // Collect what the client says until it has sent the line.
        let mut got = Vec::new();
        let mut buf = [0u8; 256];
        while !got.windows(4).any(|w| w == b"root") || !got.ends_with(&[b'\r', 0]) {
            let n = s.read(&mut buf).expect("read");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        got
    });
    let t = TelnetTransport::connect("127.0.0.1", port, 100, 30).expect("connect");
    let mut text = Vec::new();
    let mut buf = [0u8; 64];
    while !text.ends_with(b"!") {
        let n = t.read(&mut buf).expect("read");
        assert!(n > 0, "closed early: {text:?}");
        text.extend_from_slice(&buf[..n]);
    }
    assert_eq!(text, b"login: \xff!");
    t.write_all(b"root\r").expect("write");
    let got = server.join().expect("server");
    assert!(
        got.starts_with(&[
            IAC, WILL, NAWS, IAC, SB, NAWS, 0, 100, 0, 30, IAC, SE, IAC, DO, ECHO
        ]),
        "{got:?}"
    );
    assert!(got.ends_with(b"root\r\0"));
    t.close();
}

#[test]
fn settings_are_checked() {
    let req = |t: &str| OpenRequest {
        settings: t.parse().expect("toml"),
        cols: 80,
        rows: 24,
        secrets: Default::default(),
        later: Default::default(),
    };
    assert_eq!(
        target_from(&req("host = \"sw1\"")).expect("ok"),
        ("sw1".to_string(), 23)
    );
    assert_eq!(
        target_from(&req("host = \"sw1\"\nport = 2323"))
            .expect("ok")
            .1,
        2323
    );
    for bad in [
        "",
        "host = \"\"",
        "host = \"a\"\nport = 0",
        "host = \"a\"\nport = \"x\"",
    ] {
        assert!(target_from(&req(bad)).is_err(), "{bad}");
    }
}

mod soup {
    use super::super::Filter;

    /// A small deterministic random generator.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    const SPICE: &[u8] = b"\xff\xfa\xfb\xfc\xfd\xfe\x00\x01\x18\x1f\x1b[;0123456789\r\n";

    fn soup(rng: &mut Rng, len: usize) -> Vec<u8> {
        (0..len)
            .map(|_| {
                if rng.below(2) == 0 {
                    SPICE[rng.below(SPICE.len())]
                } else {
                    rng.next() as u8
                }
            })
            .collect()
    }
    #[test]
    fn the_filter_survives_byte_soup_split_anywhere() {
        let mut rng = Rng(0x0bad_cafe_dead_beef);
        let mut f = Filter::new(80, 24);
        for _ in 0..300 {
            let data = soup(&mut rng, 4096);
            let mut at = 0;
            while at < data.len() {
                let end = (at + 1 + rng.below(97)).min(data.len());
                let (mut out, mut reply) = (Vec::new(), Vec::new());
                f.feed(&data[at..end], &mut out, &mut reply);
                assert!(out.len() <= end - at + 8);
                at = end;
            }
        }
    }
}
