//! Tests of the trz/tsz transfer protocol.
use super::*;

#[test]
fn a_marker_is_found_with_its_mode() {
    let mut d = Detector::new();
    let f = d
        .feed(b"hello\r\n\x1b7::TRZSZ:TRANSFER:S:1.1.8:0000012345600:1234\r\n#ACT")
        .expect("found");
    assert_eq!(f.direction, Direction::Receive);
    assert_eq!(f.screen_end, 7);
    assert_eq!(f.transfer, b"#ACT");
    let mut d = Detector::new();
    let f = d.feed(b"::TRZSZ:TRANSFER:R:1.1.8:1:2\r\n").expect("found");
    assert_eq!(f.direction, Direction::Send);
    assert!(!f.directory);
    assert_eq!(f.screen_end, 0);
}

#[test]
fn a_marker_cut_in_pieces_is_still_found() {
    let mut d = Detector::new();
    assert!(d.feed(b"text ::TRZSZ:TRAN").is_none());
    assert!(d.feed(b"SFER:R:1.1.8:99").is_none());
    let f = d.feed(b":1\r\nrest").expect("found");
    assert_eq!(f.direction, Direction::Send);
    assert_eq!(f.transfer, b"rest");
}

#[test]
fn ordinary_output_is_left_alone() {
    let mut d = Detector::new();
    assert!(d.feed(b"nothing to see: ::TRZSZ is a word").is_none());
    assert!(d.feed(b"ls -la\r\n").is_none());
}

#[test]
fn payloads_round_trip() {
    let data: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
    assert_eq!(
        decode(&encode(&data).expect("encode")).expect("decode"),
        data
    );
    assert!(decode("!!!").is_err());
}
