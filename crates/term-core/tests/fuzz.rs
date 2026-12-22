#![allow(clippy::expect_used)]
//! Random and hostile input must never panic, hang or use unbounded memory. These are not
//! clever fuzzers: they feed a lot of byte soup, biased toward the bytes that matter to the
//! parsers, split at random places.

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

/// Bytes that start, end or fill terminal sequences.
const SPICE: &[u8] =
    b"\x1b\x1b\x1b_]P[\\\x07GqF=;:,0123456789abcdefzm!#\"-$~?@\r\n\x00\xff\x9c\x90\x9b";

fn soup(rng: &mut Rng, len: usize) -> Vec<u8> {
    (0..len)
        .map(|_| {
            if rng.below(3) == 0 {
                SPICE[rng.below(SPICE.len())]
            } else {
                rng.next() as u8
            }
        })
        .collect()
}

fn pieces<'a>(rng: &mut Rng, data: &'a [u8]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let n = 1 + rng.below(97);
        let end = (at + n).min(data.len());
        out.push(&data[at..end]);
        at = end;
    }
    out
}

#[test]
fn the_shell_mark_scanner_survives_soup() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut s = term_core::MarkScanner::new();
    for _ in 0..300 {
        let data = soup(&mut rng, 4096);
        for p in pieces(&mut rng, &data) {
            let _ = s.feed(p);
        }
    }
}

#[test]
fn the_transfer_detectors_survive_soup() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let mut z = term_zmodem::Detector::new();
    let mut t = term_trzsz::Detector::new();
    for _ in 0..300 {
        let data = soup(&mut rng, 4096);
        for p in pieces(&mut rng, &data) {
            if let Some(f) = z.feed(p) {
                assert!(f.screen_end <= p.len());
                z = term_zmodem::Detector::new();
            }
            if let Some(f) = t.feed(p) {
                assert!(f.screen_end <= p.len());
                t = term_trzsz::Detector::new();
            }
        }
    }
}

// The soup is made by `/bin/sh`, which Windows does not have.
#[cfg(unix)]
#[test]
fn a_session_survives_soup_with_pictures_in_it() {
    use std::time::{Duration, Instant};
    use term_core::{Session, SessionConfig, SessionEvent};
    // A shell that prints a megabyte of soup (with picture introducers in it) and ends.
    let script = "head -c 3000000 /dev/urandom | tr '\\000-\\037' '\\033_G\\033\\\\]P;[q=0123456789' ; \
                  printf '\\033_Ga=T,f=32,s=1,v=1;/wAA/w==\\033\\\\ok\\n'";
    let s = Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), script.into()],
        cols: 100,
        rows: 30,
        ..SessionConfig::default()
    })
    .expect("spawn");
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        assert!(Instant::now() < end, "the session hung");
        if let Some(SessionEvent::Exited(_)) = s.wait_event(Duration::from_millis(50)) {
            break;
        }
        let _ = s.snapshot().expect("snapshot");
    }
    let snap = s.snapshot().expect("snapshot");
    assert_eq!(snap.cells.len(), snap.cols * snap.rows);
}
