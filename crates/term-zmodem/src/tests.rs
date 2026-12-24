//! Tests of the ZMODEM protocol.
#![allow(clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver as Rx, Sender as Tx, channel};
use std::thread;
use std::time::Duration;

use super::*;

/// One end of an in-memory connection.
struct Pipe {
    rx: Rx<Vec<u8>>,
    tx: Tx<Vec<u8>>,
    left: VecDeque<u8>,
}

fn pair() -> (Pipe, Pipe) {
    let (a_tx, b_rx) = channel();
    let (b_tx, a_rx) = channel();
    (
        Pipe {
            rx: a_rx,
            tx: a_tx,
            left: VecDeque::new(),
        },
        Pipe {
            rx: b_rx,
            tx: b_tx,
            left: VecDeque::new(),
        },
    )
}

impl Wire for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left.is_empty() {
            match self.rx.recv_timeout(Duration::from_secs(20)) {
                Ok(v) => self.left.extend(v),
                Err(_) => return Ok(0),
            }
        }
        let n = buf.len().min(self.left.len());
        for b in buf.iter_mut().take(n) {
            *b = self.left.pop_front().unwrap_or(0);
        }
        Ok(n)
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.tx
            .send(data.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "closed"))
    }
}

fn pattern(len: usize) -> Vec<u8> {
    // Includes the bytes ZMODEM has to escape.
    (0..len).map(|i| ((i * 31 + i / 7) % 256) as u8).collect()
}

#[test]
fn files_travel_from_a_sender_to_a_receiver() {
    let src = tempfile::tempdir().expect("dir");
    let dst = tempfile::tempdir().expect("dir");
    let a = src.path().join("a.bin");
    let b = src.path().join("b.txt");
    std::fs::write(&a, pattern(300_000)).expect("write");
    std::fs::write(&b, b"hello\n").expect("write");
    let (mut near, mut far) = pair();
    let files = vec![a.clone(), b.clone()];
    let sender = thread::spawn(move || send(&mut far, &[], &files, &Progress::default()));
    let progress = Progress::default();
    let saved = receive(&mut near, &[], dst.path(), &progress).expect("receive");
    sender.join().expect("join").expect("send");
    assert_eq!(saved.len(), 2);
    assert_eq!(std::fs::read(&saved[0]).expect("read"), pattern(300_000));
    assert_eq!(std::fs::read(&saved[1]).expect("read"), b"hello\n");
    assert_eq!(progress.files.load(Ordering::Relaxed), 2);
    let leftovers: Vec<_> = std::fs::read_dir(dst.path())
        .expect("dir")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn a_receiver_never_overwrites_and_never_leaves_the_folder() {
    let dst = tempfile::tempdir().expect("dir");
    let src = tempfile::tempdir().expect("dir");
    std::fs::write(dst.path().join("x.txt"), b"mine").expect("write");
    let f = src.path().join("x.txt");
    std::fs::write(&f, b"theirs").expect("write");
    let (mut near, mut far) = pair();
    let files = vec![f];
    let sender = thread::spawn(move || send(&mut far, &[], &files, &Progress::default()));
    let saved = receive(&mut near, &[], dst.path(), &Progress::default()).expect("receive");
    sender.join().expect("join").expect("send");
    assert_eq!(
        std::fs::read(dst.path().join("x.txt")).expect("read"),
        b"mine"
    );
    assert_eq!(saved[0], dst.path().join("x (1).txt"));
    assert_eq!(std::fs::read(&saved[0]).expect("read"), b"theirs");
}

#[test]
fn names_from_the_far_side_are_made_safe() {
    assert_eq!(safe_name(b"../../etc/passwd"), "passwd");
    assert_eq!(safe_name(b"C:\\Users\\a\\b.txt"), "b.txt");
    assert_eq!(safe_name(b".bashrc"), "bashrc");
    assert_eq!(safe_name(b""), "received-file");
    assert_eq!(safe_name(b"a\x07b|c"), "a_b_c");
    assert_eq!(safe_name("файл.txt".as_bytes()), "файл.txt");
    assert_eq!(safe_name("a\u{202e}cod.exe".as_bytes()), "a_cod.exe");
    assert_eq!(safe_name(b"con"), "_con");
    assert_eq!(safe_name(b"COM3.txt"), "_COM3.txt");
    assert_eq!(safe_name(b"console.log"), "console.log");
}

#[test]
fn a_cancelled_transfer_leaves_no_part_file() {
    let src = tempfile::tempdir().expect("dir");
    let dst = tempfile::tempdir().expect("dir");
    let f = src.path().join("big.bin");
    std::fs::write(&f, pattern(2_000_000)).expect("write");
    let (mut near, mut far) = pair();
    let files = vec![f];
    let sender = thread::spawn(move || send(&mut far, &[], &files, &Progress::default()));
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);
    let err = receive(&mut near, &[], dst.path(), &progress).expect_err("cancelled");
    assert!(matches!(err, Error::Cancelled));
    drop(near);
    let _ = sender.join();
    assert_eq!(std::fs::read_dir(dst.path()).expect("dir").count(), 0);
}

#[test]
fn a_dropped_connection_is_reported() {
    let dst = tempfile::tempdir().expect("dir");
    let (mut near, far) = pair();
    drop(far);
    let err = receive(&mut near, &[], dst.path(), &Progress::default()).expect_err("ended");
    assert!(matches!(err, Error::Disconnected | Error::Io(_)), "{err}");
}

#[test]
fn the_start_of_a_transfer_is_found_even_when_split() {
    let mut d = Detector::new();
    assert!(d.feed(b"hello world\r\n").is_none());
    assert!(d.feed(b"rz waiting\r\n**\x18B0").is_none());
    let f = d.feed(b"0000000000000").expect("found");
    assert_eq!(f.direction, Direction::Receive);
    assert_eq!(f.screen_end, 0);
    assert!(f.transfer.starts_with(b"**\x18B00"));

    let mut d = Detector::new();
    let f = d.feed(b"ready\r\n**\x18B0100000000").expect("found");
    assert_eq!(f.direction, Direction::Send);
    assert_eq!(f.screen_end, 7);
    assert_eq!(f.transfer, b"**\x18B0100000000");

    let mut d = Detector::new();
    assert!(d.feed(b"**B00 is just text, and so is \x18B00").is_none());
}

#[test]
fn a_detected_header_starts_a_real_receive() {
    // What `sz` prints first is fed to the detector, and the transfer continues from there.
    let src = tempfile::tempdir().expect("dir");
    let dst = tempfile::tempdir().expect("dir");
    let f = src.path().join("n.txt");
    std::fs::write(&f, b"data").expect("write");
    let (mut near, mut far) = pair();
    let files = vec![f];
    let sender = thread::spawn(move || {
        // The far side's first bytes, with a line of ordinary text before them.
        let mut tx = zmodem2::Sender::new().expect("sender");
        let first = match tx.poll() {
            Action::WriteWire(b) => b.to_vec(),
            other => panic!("{other:?}"),
        };
        let mut head = b"sending...\r\n".to_vec();
        head.extend_from_slice(&first);
        far.write_all(&head).expect("write");
        // Hand the rest to the normal sender, which repeats its request: harmless.
        send(&mut far, &[], &files, &Progress::default())
    });
    let mut det = Detector::new();
    let mut buf = [0u8; 4096];
    let found = loop {
        let n = near.read(&mut buf).expect("read");
        if let Some(f) = det.feed(&buf[..n]) {
            break f;
        }
    };
    assert_eq!(found.direction, Direction::Receive);
    let saved =
        receive(&mut near, &found.transfer, dst.path(), &Progress::default()).expect("receive");
    let _ = sender.join();
    assert_eq!(std::fs::read(&saved[0]).expect("read"), b"data");
}
