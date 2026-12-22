//! A security key in software, speaking the same packets as a real one, for the tests.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use ciborium::Value;
use ed25519_dalek::Signer;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

use super::*;

const TOKEN: [u8; 32] = [7; 32];
const CHANNEL: [u8; 4] = [1, 2, 3, 4];

#[derive(Clone)]
pub(crate) enum Secret {
    Ed25519(ed25519_dalek::SigningKey),
    P256(p256::ecdsa::SigningKey),
}

/// What happened to the key, seen from the test.
#[derive(Default)]
pub(crate) struct Seen {
    pub(crate) touches: u32,
    pub(crate) wrong_pins: u32,
}

#[derive(Clone)]
pub(crate) struct VirtualKey {
    pub(crate) secret: Secret,
    pub(crate) handle: Vec<u8>,
    pub(crate) pin: &'static str,
    pub(crate) seen: Arc<Mutex<Seen>>,
    incoming: Vec<u8>,
    wanted: usize,
    command: u8,
    outgoing: VecDeque<[u8; REPORT]>,
    agreement: p256::SecretKey,
}

impl VirtualKey {
    pub(crate) fn new(secret: Secret) -> Self {
        Self {
            secret,
            handle: vec![9; 80],
            pin: "1234",
            seen: Arc::default(),
            incoming: Vec::new(),
            wanted: 0,
            command: 0,
            outgoing: VecDeque::new(),
            agreement: p256::SecretKey::from_slice(&[5; 32]).expect("scalar"),
        }
    }

    fn answer(&mut self, channel: [u8; 4], command: u8, data: &[u8]) {
        let mut report = [0u8; REPORT];
        report[..4].copy_from_slice(&channel);
        report[4] = command;
        report[5..7].copy_from_slice(&u16::try_from(data.len()).unwrap().to_be_bytes());
        let first = data.len().min(REPORT - 7);
        report[7..7 + first].copy_from_slice(&data[..first]);
        self.outgoing.push_back(report);
        for (seq, part) in (0u8..).zip(data[first..].chunks(REPORT - 5)) {
            let mut report = [0u8; REPORT];
            report[..4].copy_from_slice(&channel);
            report[4] = seq;
            report[5..5 + part.len()].copy_from_slice(part);
            self.outgoing.push_back(report);
        }
    }

    fn reply(&mut self, status: u8, map: Option<Vec<(Value, Value)>>) {
        let mut out = vec![status];
        if let Some(map) = map {
            ciborium::into_writer(&Value::Map(map), &mut out).unwrap();
        }
        self.answer(CHANNEL, CBOR, &out);
    }

    fn handle_message(&mut self) {
        let data = std::mem::take(&mut self.incoming);
        if self.command == INIT {
            let mut out = data[..8].to_vec();
            out.extend_from_slice(&CHANNEL);
            out.extend_from_slice(&[2, 1, 0, 0, 0x04]);
            self.answer([0xff; 4], INIT, &out);
            return;
        }
        let parameters: Value = ciborium::from_reader(&data[1..]).unwrap();
        match data[0] {
            GET_ASSERTION => self.assert(&parameters),
            CLIENT_PIN => self.client_pin(&parameters),
            _ => self.reply(0x01, None),
        }
    }

    fn assert(&mut self, p: &Value) {
        let rp = under(p, 1).unwrap().as_text().unwrap().to_string();
        let hash = bytes_under(p, 2).unwrap().to_vec();
        let id = under(p, 3).unwrap().as_array().unwrap()[0]
            .as_map()
            .unwrap()[0]
            .1
            .as_bytes()
            .unwrap()
            .clone();
        if id != self.handle {
            return self.reply(0x2e, None);
        }
        let up = under(p, 5).unwrap().as_map().unwrap()[0].1.as_bool() == Some(true);
        let verified = under(p, 6).and_then(Value::as_bytes).is_some_and(|proof| {
            let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&TOKEN).unwrap();
            mac.update(&hash);
            proof[..] == mac.finalize().into_bytes()[..16]
        });
        if up {
            let mut keepalive = [0u8; REPORT];
            keepalive[..4].copy_from_slice(&CHANNEL);
            keepalive[4] = KEEPALIVE;
            keepalive[6] = 1;
            keepalive[7] = UP_NEEDED;
            self.outgoing.push_back(keepalive);
            self.seen.lock().unwrap().touches += 1;
        }
        let mut auth = Sha256::digest(rp.as_bytes()).to_vec();
        auth.push(u8::from(up) | if verified { 0x04 } else { 0 });
        auth.extend_from_slice(&42u32.to_be_bytes());
        let mut signed = auth.clone();
        signed.extend_from_slice(&hash);
        let signature = match &self.secret {
            Secret::Ed25519(k) => k.sign(&signed).to_bytes().to_vec(),
            Secret::P256(k) => {
                use p256::ecdsa::signature::Signer;
                let s: p256::ecdsa::Signature = k.sign(&signed);
                s.to_der().as_bytes().to_vec()
            }
        };
        self.reply(
            0,
            Some(vec![
                (int(2), Value::Bytes(auth)),
                (int(3), Value::Bytes(signature)),
            ]),
        );
    }

    fn client_pin(&mut self, p: &Value) {
        let what = under(p, 2).unwrap().as_integer().unwrap();
        let ours = self.agreement.public_key().to_sec1_bytes();
        if what == 2.into() {
            let key = Value::Map(vec![
                (int(1), int(2)),
                (int(3), int(-25)),
                (int(-1), int(1)),
                (int(-2), Value::Bytes(ours[1..33].to_vec())),
                (int(-3), Value::Bytes(ours[33..].to_vec())),
            ]);
            return self.reply(0, Some(vec![(int(1), key)]));
        }
        let theirs = under(p, 3).unwrap();
        let mut point = vec![4u8];
        point.extend_from_slice(bytes_under(theirs, -2).unwrap());
        point.extend_from_slice(bytes_under(theirs, -3).unwrap());
        let theirs = p256::PublicKey::from_sec1_bytes(&point).unwrap();
        let shared =
            p256::ecdh::diffie_hellman(self.agreement.to_nonzero_scalar(), theirs.as_affine());
        let shared: [u8; 32] = Sha256::digest(shared.raw_secret_bytes()).into();
        let got = aes_cbc(&shared, bytes_under(p, 6).unwrap(), false);
        if got[..] != Sha256::digest(self.pin.as_bytes())[..16] {
            self.seen.lock().unwrap().wrong_pins += 1;
            return self.reply(0x31, None);
        }
        let token = aes_cbc(&shared, &TOKEN, true).to_vec();
        self.reply(0, Some(vec![(int(2), Value::Bytes(token))]));
    }
}

impl Reports for VirtualKey {
    async fn send(&mut self, report: [u8; REPORT]) -> Result<(), String> {
        if report[4] & 0x80 != 0 {
            self.command = report[4];
            self.wanted = usize::from(u16::from_be_bytes([report[5], report[6]]));
            self.incoming = report[7..].to_vec();
        } else {
            self.incoming.extend_from_slice(&report[5..]);
        }
        if self.incoming.len() >= self.wanted {
            self.incoming.truncate(self.wanted);
            self.handle_message();
        }
        Ok(())
    }

    async fn receive(&mut self) -> Result<Vec<u8>, String> {
        self.outgoing
            .pop_front()
            .map(|r| r.to_vec())
            .ok_or_else(|| "nothing to read".to_string())
    }
}

/// What "is plugged in" during a test.
pub(crate) static PLUGGED: Mutex<Vec<VirtualKey>> = Mutex::new(Vec::new());

pub(crate) async fn devices() -> Vec<VirtualKey> {
    PLUGGED.lock().unwrap().clone()
}
