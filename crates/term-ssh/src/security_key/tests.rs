#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Mutex;

use russh::keys::ssh_key::private::{SkEcdsaSha2NistP256, SkEd25519};
use russh::keys::ssh_key::public;

use super::test_key::{Secret, VirtualKey};
use super::*;

struct Types {
    pins: Mutex<Vec<&'static str>>,
    told: Mutex<Vec<String>>,
}

impl Types {
    fn new(pins: &[&'static str]) -> Self {
        Self {
            pins: Mutex::new(pins.iter().rev().copied().collect()),
            told: Mutex::default(),
        }
    }
}

impl Person for Types {
    async fn pin(&self, _: &str) -> Option<Zeroizing<String>> {
        let pin = self.pins.lock().unwrap().pop()?;
        Some(Zeroizing::new(pin.to_string()))
    }

    fn tell(&self, text: &str) {
        self.told.lock().unwrap().push(text.to_string());
    }
}

fn ed25519() -> (VirtualKey, PrivateKey) {
    let secret = ed25519_dalek::SigningKey::from_bytes(&[3; 32]);
    let public = public::SkEd25519::new(
        public::Ed25519PublicKey(secret.verifying_key().to_bytes()),
        "ssh:",
    );
    let device = VirtualKey::new(Secret::Ed25519(secret));
    let file = SkEd25519::new(public, WANTS_TOUCH, device.handle.clone()).unwrap();
    let file = PrivateKey::new(KeypairData::SkEd25519(file), "test").unwrap();
    (device, file)
}

fn p256_with_pin() -> (VirtualKey, PrivateKey) {
    let secret = p256::ecdsa::SigningKey::from_slice(&[11; 32]).unwrap();
    let point = secret.verifying_key().to_sec1_point(false);
    let public = public::SkEcdsaSha2NistP256::new(
        russh::keys::ssh_key::sec1::EncodedPoint::from_bytes(point.as_bytes()).unwrap(),
        "ssh:",
    );
    let device = VirtualKey::new(Secret::P256(secret));
    let file =
        SkEcdsaSha2NistP256::new(public, WANTS_TOUCH | WANTS_PIN, device.handle.clone()).unwrap();
    let file = PrivateKey::new(KeypairData::SkEcdsaSha2NistP256(file), "test").unwrap();
    (device, file)
}

#[tokio::test]
async fn a_touch_is_asked_for_and_a_wrong_pin_only_once_more() {
    let (device, file) = ed25519();
    let key = SkKey::of(&file).unwrap();
    let person = Types::new(&[]);
    let data = vec![1u8; 300]; // Longer than one report.
    sign(vec![device.clone()], &key, &person, &data)
        .await
        .unwrap();
    assert_eq!(device.seen.lock().unwrap().touches, 1);
    assert_eq!(*person.told.lock().unwrap(), ["Touch your security key..."]);

    let (device, file) = p256_with_pin();
    let key = SkKey::of(&file).unwrap();
    let person = Types::new(&["0000", "1111", "1234"]);
    let refused = sign(vec![device.clone()], &key, &person, &data).await;
    assert_eq!(refused, Err(Refusal::WrongPin));
    assert_eq!(device.seen.lock().unwrap().wrong_pins, 2);
    assert_eq!(
        person.pins.lock().unwrap().len(),
        1,
        "not asked a third time"
    );
    assert_eq!(device.seen.lock().unwrap().touches, 0);
}

#[tokio::test]
async fn the_key_that_holds_it_is_found_among_several() {
    let (right, file) = ed25519();
    let mut other = right.clone();
    other.handle = vec![1; 80];
    other.seen = Default::default();
    let key = SkKey::of(&file).unwrap();
    sign(
        vec![other.clone(), right.clone()],
        &key,
        &Types::new(&[]),
        b"x",
    )
    .await
    .unwrap();
    assert_eq!(other.seen.lock().unwrap().touches, 0);
    assert_eq!(right.seen.lock().unwrap().touches, 1);
    let alone = sign(vec![other], &key, &Types::new(&[]), b"x").await;
    assert_eq!(alone, Err(Refusal::NotHere));
    let none = sign(Vec::<VirtualKey>::new(), &key, &Types::new(&[]), b"x").await;
    assert!(none.unwrap_err().words().contains("plugged in"));
}

/// Against OpenSSH's own server, which is what judges the signatures out there.
#[cfg(target_os = "linux")]
mod openssh {
    use std::io::Write as _;
    use std::time::{Duration, Instant};

    use russh::keys::ssh_key::LineEnding;

    use super::super::test_key::PLUGGED;
    use super::*;

    struct Sshd(std::process::Child);

    impl Drop for Sshd {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Reads what the terminal shows until `wanted` is in it.
    fn wait_for(rx: &std::sync::mpsc::Receiver<Vec<u8>>, seen: &mut String, wanted: &str) {
        let end = Instant::now() + Duration::from_secs(30);
        while !seen.contains(wanted) {
            let left = end.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok(bytes) => seen.push_str(&String::from_utf8_lossy(&bytes)),
                Err(_) => panic!("no {wanted:?} in: {seen}"),
            }
        }
    }

    /// The whole way against OpenSSH's own server, which judges the signature. Skipped where there
    /// is no sshd to start.
    #[test]
    fn openssh_accepts_what_the_security_key_signed() {
        use term_api::Transport;

        let sshd = std::path::Path::new("/usr/sbin/sshd");
        let user = std::env::var("USER").unwrap_or_default();
        if !sshd.exists() || user.is_empty() {
            eprintln!("skipped: no sshd here");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        let host = PrivateKey::new(
            KeypairData::from(russh::keys::ssh_key::private::Ed25519Keypair::from_seed(
                &[21; 32],
            )),
            "host",
        )
        .unwrap();
        let write_private = |path: &std::path::Path, key: &PrivateKey| {
            use std::os::unix::fs::OpenOptionsExt;
            let text = key.to_openssh(LineEnding::LF).unwrap();
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
        };
        write_private(&at("host"), &host);
        let keys = [("ed25519", ed25519()), ("p256", p256_with_pin())];
        let mut allowed = String::new();
        for (name, (_, file)) in &keys {
            write_private(&at(name), file);
            // The server insists on a PIN having been checked for the second key.
            if *name == "p256" {
                allowed.push_str("verify-required ");
            }
            allowed.push_str(&file.public_key().to_openssh().unwrap());
            allowed.push('\n');
        }
        std::fs::write(at("authorized_keys"), allowed).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\nPidFile {}\n\
             StrictModes no\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n",
            at("host").display(),
            at("authorized_keys").display(),
            at("pid").display()
        );
        std::fs::write(at("sshd_config"), config).unwrap();
        let Ok(child) = std::process::Command::new(sshd)
            .args(["-D", "-e", "-f"])
            .arg(at("sshd_config"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        else {
            eprintln!("skipped: sshd did not start");
            return;
        };
        let mut server = Sshd(child);
        let end = Instant::now() + Duration::from_secs(10);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            if server.0.try_wait().unwrap().is_some() || Instant::now() > end {
                eprintln!("skipped: sshd cannot run unprivileged here");
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        std::fs::write(
            at("known_hosts"),
            format!(
                "[127.0.0.1]:{port} {}\n",
                host.public_key().to_openssh().unwrap()
            ),
        )
        .unwrap();

        for (name, (device, _)) in &keys {
            *PLUGGED.lock().unwrap() = vec![device.clone()];
            let target = crate::Target {
                host: "127.0.0.1".into(),
                port,
                user: user.clone(),
                identities: vec![at(name)],
                use_agent: false,
                command: Some("echo in-$((6*7))".into()),
                identity_agent: None,
                forward_agent: false,
                x11: None,
                forwards: Vec::new(),
                password: None,
                key_passphrase: None,
                password_later: None,
                passphrase_later: None,
                jump: None,
                after_connect: None,
                shell_command: None,
            };
            let store = crate::HostStore::new(at("known_hosts"), None);
            let transport =
                std::sync::Arc::new(crate::SshTransport::connect(target, store, 80, 24).unwrap());
            let (tx, rx) = std::sync::mpsc::channel();
            let reader = std::sync::Arc::clone(&transport);
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            });
            let mut seen = String::new();
            if *name == "p256" {
                wait_for(&rx, &mut seen, "PIN of the security key");
                transport.write_all(b"1234\r").unwrap();
            }
            wait_for(&rx, &mut seen, "Signed in with a security key.");
            wait_for(&rx, &mut seen, "in-42");
            assert!(seen.contains("Touch your security key"), "{seen}");
        }
        PLUGGED.lock().unwrap().clear();
    }
}
