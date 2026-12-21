//! Tests of the update check.
use ed25519_dalek::{Signer, SigningKey};

use super::*;

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7u8; 32])
}

const BODY: &str = r#"{"version":"0.2.0","files":[{"platform":"linux-x86_64","url":"https://example.org/t.tar.gz","sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}"#;

fn sign(body: &str) -> Vec<u8> {
    key().sign(body.as_bytes()).to_bytes().to_vec()
}

fn public() -> [u8; 32] {
    key().verifying_key().to_bytes()
}

#[test]
fn a_correctly_signed_newer_manifest_is_accepted() {
    let m = verify_manifest(BODY.as_bytes(), &sign(BODY), &public(), "0.1.9").expect("ok");
    assert_eq!(m.version, "0.2.0");
    assert_eq!(
        m.file_for("linux-x86_64").expect("file").url,
        "https://example.org/t.tar.gz"
    );
    assert_eq!(m.file_for("plan9"), Err(Error::NoFile("plan9".into())));
}

#[test]
fn a_changed_manifest_or_the_wrong_key_is_refused() {
    let sig = sign(BODY);
    let tampered = BODY.replace("example.org", "evil.example");
    assert_eq!(
        verify_manifest(tampered.as_bytes(), &sig, &public(), "0.1.0"),
        Err(Error::BadSignature)
    );
    let other = SigningKey::from_bytes(&[9u8; 32])
        .verifying_key()
        .to_bytes();
    assert_eq!(
        verify_manifest(BODY.as_bytes(), &sig, &other, "0.1.0"),
        Err(Error::BadSignature)
    );
    assert_eq!(
        verify_manifest(BODY.as_bytes(), &sig[..10], &public(), "0.1.0"),
        Err(Error::BadSignature)
    );
    assert_eq!(
        verify_manifest(BODY.as_bytes(), &[], &public(), "0.1.0"),
        Err(Error::BadSignature)
    );
}

#[test]
fn old_or_equal_versions_are_not_updates() {
    // A signed old manifest replayed later must not downgrade anyone.
    assert!(matches!(
        verify_manifest(BODY.as_bytes(), &sign(BODY), &public(), "0.2.0"),
        Err(Error::NotNewer(_))
    ));
    assert!(matches!(
        verify_manifest(BODY.as_bytes(), &sign(BODY), &public(), "1.0.0"),
        Err(Error::NotNewer(_))
    ));
}

#[test]
fn versions_compare_as_numbers() {
    assert!(is_newer("0.9.0", "0.10.0"));
    assert!(is_newer("v1.2.3", "1.2.4"));
    assert!(!is_newer("1.2.3", "1.2.3"));
    assert!(
        is_newer("1.0.0-beta", "1.0.0"),
        "the release follows its pre-release"
    );
    assert!(!is_newer("1.0.0", "1.0.0-beta"));
    assert!(!is_newer("1.0", "1.0.1"), "not a full version: refused");
    assert!(!is_newer("1.0.0", "garbage"));
}

#[test]
fn a_signed_but_malformed_manifest_is_reported() {
    let bad = r#"{"version":"x","files":[]}"#;
    assert!(matches!(
        verify_manifest(bad.as_bytes(), &sign(bad), &public(), "0.0.1"),
        Err(Error::Manifest(_))
    ));
    let junk = "not json";
    assert!(matches!(
        verify_manifest(junk.as_bytes(), &sign(junk), &public(), "0.0.1"),
        Err(Error::Manifest(_))
    ));
}

#[test]
fn the_downloaded_file_must_match_the_checksum() {
    let dir = std::env::temp_dir().join(format!("tessarum-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let f = dir.join("abc.bin");
    std::fs::write(&f, b"abc").expect("write");
    // SHA-256 of "abc".
    assert_eq!(
        verify_file(
            &f,
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        ),
        Ok(())
    );
    assert_eq!(verify_file(&f, "00"), Err(Error::BadChecksum));
    std::fs::write(&f, b"abd").expect("write");
    assert_eq!(
        verify_file(
            &f,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ),
        Err(Error::BadChecksum)
    );
    assert!(matches!(
        verify_file(&dir.join("missing"), "00"),
        Err(Error::Io(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}
