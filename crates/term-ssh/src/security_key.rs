//! Signing in with a key whose secret lives on a security key (`sk-ssh-ed25519@openssh.com`,
//! `sk-ecdsa-sha2-nistp256@openssh.com`). The key file only holds a handle; the device signs.
//!
//! This speaks FIDO2 to the device itself: CTAPHID packets over USB HID, and in them the CTAP2
//! commands for a signature and for unlocking with a PIN. The secret never leaves the device.
//! USB is reached on Linux and macOS. Windows gives raw access to security keys to
//! administrators only, so there the SSH agent remains the way.

use std::future::Future;
use std::time::Duration;
use term_api::i18n::{tr, trf};

use ciborium::Value;
use hmac::{Hmac, KeyInit, Mac};
use russh::keys::ssh_key::PrivateKey;
use russh::keys::ssh_key::private::KeypairData;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const REPORT: usize = 64;

const INIT: u8 = 0x86;
const CBOR: u8 = 0x90;
const KEEPALIVE: u8 = 0xbb;
const ERROR: u8 = 0xbf;

/// The key wants to be touched.
const UP_NEEDED: u8 = 2;

const GET_ASSERTION: u8 = 0x02;
const CLIENT_PIN: u8 = 0x06;

/// Flags OpenSSH keeps in the key file.
const WANTS_TOUCH: u8 = 0x01;
const WANTS_PIN: u8 = 0x04;

/// One security key, as 64-byte reports there and back.
pub(crate) trait Reports: Send {
    fn send(&mut self, report: [u8; REPORT]) -> impl Future<Output = Result<(), String>> + Send;
    fn receive(&mut self) -> impl Future<Output = Result<Vec<u8>, String>> + Send;
}

/// The person at the terminal.
pub(crate) trait Person: Send + Sync {
    fn pin(&self, prompt: &str) -> impl Future<Output = Option<Zeroizing<String>>> + Send;
    fn tell(&self, text: &str);
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// This device does not hold the key.
    NotHere,
    WrongPin,
    Other(String),
}

impl Refusal {
    fn of(status: u8) -> Self {
        let other = |s: &str| Refusal::Other(s.to_string());
        match status {
            0x2e => Refusal::NotHere,
            0x31 => Refusal::WrongPin,
            0x32 => other(tr("the security key's PIN is blocked")),
            0x34 => other(tr(
                "too many wrong PINs: take the security key out and put it back",
            )),
            0x35 => other(tr("the security key has no PIN set")),
            0x36 => other(tr("the security key asks for its PIN")),
            0x27 => other(tr("the security key refused")),
            0x2f | 0x3a => other(tr("the security key was not touched in time")),
            n => Refusal::Other(trf(
                "the security key answered with error {}",
                &[&format!("0x{n:02x}")],
            )),
        }
    }

    pub(crate) fn words(&self) -> String {
        match self {
            Refusal::NotHere => tr("the security key in the port does not hold this key").into(),
            Refusal::WrongPin => tr("wrong PIN").into(),
            Refusal::Other(s) => s.clone(),
        }
    }
}

impl From<String> for Refusal {
    fn from(s: String) -> Self {
        Refusal::Other(s)
    }
}

/// What the key file says about a key that is on a device.
pub(crate) struct SkKey {
    algorithm: &'static str,
    application: String,
    handle: Vec<u8>,
    flags: u8,
}

impl SkKey {
    pub(crate) fn of(key: &PrivateKey) -> Option<Self> {
        match key.key_data() {
            KeypairData::SkEd25519(k) => Some(Self {
                algorithm: "sk-ssh-ed25519@openssh.com",
                application: k.public().application().to_string(),
                handle: k.key_handle().to_vec(),
                flags: k.flags(),
            }),
            KeypairData::SkEcdsaSha2NistP256(k) => Some(Self {
                algorithm: "sk-ecdsa-sha2-nistp256@openssh.com",
                application: k.public().application().to_string(),
                handle: k.key_handle().to_vec(),
                flags: k.flags(),
            }),
            _ => None,
        }
    }
}

/// A CTAPHID channel: messages cut into reports.
struct Channel<D> {
    device: D,
    id: [u8; 4],
}

impl<D: Reports> Channel<D> {
    /// Asks the device for a channel of our own.
    async fn open(device: D) -> Result<Self, Refusal> {
        let mut channel = Channel {
            device,
            id: [0xff; 4],
        };
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|_| "no randomness".to_string())?;
        channel.write(INIT, &nonce).await?;
        // Answers to other programs may be in the queue: ours carries our nonce.
        for _ in 0..32 {
            let answer = channel.read(INIT, &mut || {}).await?;
            if answer.len() >= 17 && answer[..8] == nonce {
                channel.id.copy_from_slice(&answer[8..12]);
                if answer[16] & 0x04 == 0 {
                    return Err(Refusal::Other(
                        tr("this security key is too old (it does not speak FIDO2)").into(),
                    ));
                }
                return Ok(channel);
            }
        }
        Err(Refusal::Other(tr("the security key did not answer").into()))
    }

    async fn write(&mut self, command: u8, data: &[u8]) -> Result<(), Refusal> {
        let length = u16::try_from(data.len())
            .ok()
            .filter(|n| usize::from(*n) <= 7609)
            .ok_or_else(|| tr("the request is too long for a security key").to_string())?;
        let mut report = [0u8; REPORT];
        report[..4].copy_from_slice(&self.id);
        report[4] = command;
        report[5..7].copy_from_slice(&length.to_be_bytes());
        let first = data.len().min(REPORT - 7);
        report[7..7 + first].copy_from_slice(&data[..first]);
        self.device.send(report).await?;
        for (sequence, part) in (0u8..).zip(data[first..].chunks(REPORT - 5)) {
            let mut report = [0u8; REPORT];
            report[..4].copy_from_slice(&self.id);
            report[4] = sequence;
            report[5..5 + part.len()].copy_from_slice(part);
            self.device.send(report).await?;
        }
        Ok(())
    }

    /// The next report that is for this channel.
    async fn report(&mut self) -> Result<[u8; REPORT], Refusal> {
        loop {
            let data = self.device.receive().await?;
            let mut report = [0u8; REPORT];
            let n = data.len().min(REPORT);
            report[..n].copy_from_slice(&data[..n]);
            if n >= 7 && report[..4] == self.id {
                return Ok(report);
            }
        }
    }

    async fn read(
        &mut self,
        command: u8,
        waiting: &mut (dyn FnMut() + Send),
    ) -> Result<Vec<u8>, Refusal> {
        let first = loop {
            let report = self.report().await?;
            match report[4] {
                KEEPALIVE if report[7] == UP_NEEDED => waiting(),
                KEEPALIVE => {}
                ERROR => {
                    return Err(Refusal::Other(trf(
                        "the security key reported a transport error {}",
                        &[&format!("0x{:02x}", report[7])],
                    )));
                }
                c if c == command => break report,
                _ => {}
            }
        };
        let length = usize::from(u16::from_be_bytes([first[5], first[6]]));
        let mut out = first[7..].to_vec();
        let mut sequence = 0u8;
        while out.len() < length && length <= 7609 {
            let report = self.report().await?;
            if report[4] != sequence {
                return Err(Refusal::Other(
                    tr("the security key's answer came out of order").into(),
                ));
            }
            sequence += 1;
            out.extend_from_slice(&report[5..]);
        }
        out.truncate(length);
        Ok(out)
    }

    /// One CTAP2 command: a map in, a map out.
    async fn call(
        &mut self,
        command: u8,
        parameters: Vec<(Value, Value)>,
        waiting: &mut (dyn FnMut() + Send),
    ) -> Result<Value, Refusal> {
        let mut request = vec![command];
        ciborium::into_writer(&Value::Map(parameters), &mut request).map_err(|e| e.to_string())?;
        self.write(CBOR, &request).await?;
        let answer = self.read(CBOR, waiting).await?;
        match answer.split_first() {
            Some((0, rest)) => ciborium::from_reader(rest).map_err(|_| {
                Refusal::Other(tr("the security key's answer was not understood").into())
            }),
            Some((status, _)) => Err(Refusal::of(*status)),
            None => Err(Refusal::Other(tr("the security key sent nothing").into())),
        }
    }
}

fn int(n: i64) -> Value {
    Value::Integer(n.into())
}

fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

/// The value under an integer key of a map.
fn under(map: &Value, key: i64) -> Option<&Value> {
    map.as_map()?
        .iter()
        .find(|(k, _)| k.as_integer() == Some(key.into()))
        .map(|(_, v)| v)
}

fn bytes_under(map: &Value, key: i64) -> Result<&[u8], Refusal> {
    under(map, key)
        .and_then(Value::as_bytes)
        .map(Vec::as_slice)
        .ok_or_else(|| Refusal::Other(tr("the security key's answer was not complete").into()))
}

/// What the device vouches with.
struct Assertion {
    /// The hash of the application, flags and the use counter.
    data: Vec<u8>,
    signature: Vec<u8>,
}

async fn assertion<D: Reports>(
    channel: &mut Channel<D>,
    key: &SkKey,
    hash: &[u8],
    touch: bool,
    pin_proof: Option<&[u8]>,
    waiting: &mut (dyn FnMut() + Send),
) -> Result<Assertion, Refusal> {
    let allowed = Value::Map(vec![
        (text("id"), Value::Bytes(key.handle.clone())),
        (text("type"), text("public-key")),
    ]);
    let mut parameters = vec![
        (int(1), text(&key.application)),
        (int(2), Value::Bytes(hash.to_vec())),
        (int(3), Value::Array(vec![allowed])),
        (int(5), Value::Map(vec![(text("up"), Value::Bool(touch))])),
    ];
    if let Some(proof) = pin_proof {
        parameters.push((int(6), Value::Bytes(proof.to_vec())));
        parameters.push((int(7), int(1)));
    }
    let answer = channel.call(GET_ASSERTION, parameters, waiting).await?;
    Ok(Assertion {
        data: bytes_under(&answer, 2)?.to_vec(),
        signature: bytes_under(&answer, 3)?.to_vec(),
    })
}

fn aes_cbc(key: &[u8; 32], data: &[u8], encrypt: bool) -> Zeroizing<Vec<u8>> {
    use aes::cipher::{Block, BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
    let iv = [0u8; 16];
    let mut out = Zeroizing::new(data.to_vec());
    // Whole blocks only; the callers pass nothing else.
    let mut enc = encrypt.then(|| cbc::Encryptor::<aes::Aes256>::new(key.into(), &iv.into()));
    let mut dec = (!encrypt).then(|| cbc::Decryptor::<aes::Aes256>::new(key.into(), &iv.into()));
    for chunk in out.as_chunks_mut::<16>().0 {
        let mut block = Block::<aes::Aes256>::default();
        block.copy_from_slice(chunk.as_slice());
        if let Some(e) = &mut enc {
            e.encrypt_block(&mut block);
        }
        if let Some(d) = &mut dec {
            d.decrypt_block(&mut block);
        }
        chunk.copy_from_slice(&block);
    }
    out
}

/// Trades the PIN for a token that proves it was given (PIN protocol one). The PIN itself does
/// not cross the cable in the clear.
async fn pin_token<D: Reports>(
    channel: &mut Channel<D>,
    pin: &str,
) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    let bad = || Refusal::Other(tr("the security key's answer was not understood").into());
    let answer = channel
        .call(
            CLIENT_PIN,
            vec![(int(1), int(1)), (int(2), int(2))],
            &mut || {},
        )
        .await?;
    let theirs = under(&answer, 1).ok_or_else(bad)?;
    let mut point = vec![4u8];
    point.extend_from_slice(bytes_under(theirs, -2)?);
    point.extend_from_slice(bytes_under(theirs, -3)?);
    let theirs = p256::PublicKey::from_sec1_bytes(&point).map_err(|_| bad())?;
    let ours = loop {
        let mut seed = Zeroizing::new([0u8; 32]);
        getrandom::fill(seed.as_mut()).map_err(|_| "no randomness".to_string())?;
        if let Ok(k) = p256::SecretKey::from_slice(seed.as_ref()) {
            break k;
        }
    };
    let shared = p256::ecdh::diffie_hellman(ours.to_nonzero_scalar(), theirs.as_affine());
    let shared: [u8; 32] = Sha256::digest(shared.raw_secret_bytes()).into();
    let our_point = ours.public_key().to_sec1_bytes();
    let our_key = Value::Map(vec![
        (int(1), int(2)),
        (int(3), int(-25)),
        (int(-1), int(1)),
        (int(-2), Value::Bytes(our_point[1..33].to_vec())),
        (int(-3), Value::Bytes(our_point[33..65].to_vec())),
    ]);
    let pin_hash = Zeroizing::new(Sha256::digest(pin.as_bytes()).to_vec());
    let answer = channel
        .call(
            CLIENT_PIN,
            vec![
                (int(1), int(1)),
                (int(2), int(5)),
                (int(3), our_key),
                (
                    int(6),
                    Value::Bytes(aes_cbc(&shared, &pin_hash[..16], true).to_vec()),
                ),
            ],
            &mut || {},
        )
        .await?;
    let token = bytes_under(&answer, 2)?;
    if token.is_empty() || token.len() % 16 != 0 {
        return Err(bad());
    }
    Ok(aes_cbc(&shared, token, false))
}

/// An SSH string: its length, then its bytes.
fn string(out: &mut Vec<u8>, data: &[u8]) {
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(data);
}

/// A positive number as SSH writes it.
fn number(out: &mut Vec<u8>, data: &[u8]) {
    let data = &data[data.iter().take_while(|b| **b == 0).count()..];
    let mut n = Vec::with_capacity(data.len() + 1);
    if data.first().is_some_and(|b| b & 0x80 != 0) {
        n.push(0);
    }
    n.extend_from_slice(data);
    string(out, &n);
}

/// The signature as SSH sends it, from what the device returned.
fn blob(key: &SkKey, made: &Assertion) -> Result<Vec<u8>, Refusal> {
    if made.data.len() < 37 || made.data[..32] != Sha256::digest(&key.application)[..] {
        return Err(Refusal::Other(
            tr("the security key signed for something else").into(),
        ));
    }
    let mut out = Vec::new();
    string(&mut out, key.algorithm.as_bytes());
    if key.algorithm.starts_with("sk-ecdsa") {
        let signature = p256::ecdsa::Signature::from_der(&made.signature)
            .map_err(|_| tr("the security key's signature was not understood").to_string())?;
        let (r, s) = signature.split_bytes();
        let mut pair = Vec::new();
        number(&mut pair, &r);
        number(&mut pair, &s);
        string(&mut out, &pair);
    } else {
        string(&mut out, &made.signature);
    }
    out.push(made.data[32]);
    out.extend_from_slice(&made.data[33..37]);
    Ok(out)
}

/// Signs `data` with `key`, on whichever of `devices` holds it. Asks for the PIN and for a
/// touch as the key requires.
pub(crate) async fn sign<D: Reports, P: Person>(
    mut devices: Vec<D>,
    key: &SkKey,
    person: &P,
    data: &[u8],
) -> Result<Vec<u8>, Refusal> {
    if devices.is_empty() {
        return Err(Refusal::Other(tr("no security key is plugged in").into()));
    }
    let hash = Sha256::digest(data);
    let mut channel = None;
    let several = devices.len() > 1;
    for device in devices.drain(..) {
        let Ok(mut open) = Channel::open(device).await else {
            continue;
        };
        // With several plugged in, ask each without a touch which one knows the key.
        let holds = !several
            || assertion(&mut open, key, &hash, false, None, &mut || {})
                .await
                .is_ok();
        if holds {
            channel = Some(open);
            break;
        }
    }
    let Some(mut channel) = channel else {
        return Err(if several {
            Refusal::Other(
                tr("none of the security keys could be asked: leave only the one with this key")
                    .into(),
            )
        } else {
            Refusal::Other(tr("the security key did not answer").into())
        });
    };
    let proof = if key.flags & WANTS_PIN != 0 {
        let mut tries = 0;
        let token = loop {
            let Some(pin) = person.pin(tr("PIN of the security key: ")).await else {
                return Err(Refusal::Other(tr("no PIN was given").into()));
            };
            if pin.is_empty() {
                return Err(Refusal::Other(tr("no PIN was given").into()));
            }
            tries += 1;
            match pin_token(&mut channel, &pin).await {
                // The device counts wrong ones and locks itself: ask once more, no further.
                Err(Refusal::WrongPin) if tries < 2 => person.tell(tr("Wrong PIN.")),
                other => break other?,
            }
        };
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&token)
            .map_err(|_| tr("the security key's token was not understood").to_string())?;
        mac.update(&hash);
        Some(mac.finalize().into_bytes()[..16].to_vec())
    } else {
        None
    };
    let mut told = false;
    let made = assertion(
        &mut channel,
        key,
        &hash,
        key.flags & WANTS_TOUCH != 0,
        proof.as_deref(),
        &mut || {
            if !told {
                told = true;
                person.tell(tr("Touch your security key..."));
            }
        },
    )
    .await;
    blob(key, &made?)
}

/// [`sign`] with a limit: a key that is never touched does not hold the connection for ever.
pub(crate) async fn sign_in_time<D: Reports, P: Person>(
    devices: Vec<D>,
    key: &SkKey,
    person: &P,
    data: &[u8],
) -> Result<Vec<u8>, Refusal> {
    tokio::time::timeout(Duration::from_secs(90), sign(devices, key, person, data))
        .await
        .unwrap_or_else(|_| Err(Refusal::Other(tr("the security key took too long").into())))
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
mod usb {
    use async_hid::{AsyncHidRead, AsyncHidWrite, DeviceReader, DeviceWriter, HidBackend};
    use futures_lite::StreamExt;

    use super::{REPORT, Reports};

    pub(crate) struct Usb {
        reader: DeviceReader,
        writer: DeviceWriter,
    }

    impl Reports for Usb {
        async fn send(&mut self, report: [u8; REPORT]) -> Result<(), String> {
            // The first byte names the report; security keys have only one, number 0.
            let mut out = [0u8; REPORT + 1];
            out[1..].copy_from_slice(&report);
            self.writer
                .write_output_report(&out)
                .await
                .map_err(|e| e.to_string())
        }

        async fn receive(&mut self) -> Result<Vec<u8>, String> {
            let mut buffer = [0u8; REPORT + 1];
            let n = self
                .reader
                .read_input_report(&mut buffer)
                .await
                .map_err(|e| e.to_string())?;
            let skip = usize::from(n > REPORT);
            Ok(buffer[skip..n].to_vec())
        }
    }

    /// The security keys that are plugged in and may be opened.
    pub(crate) async fn devices() -> Vec<Usb> {
        let backend = HidBackend::default();
        let Ok(mut all) = backend.enumerate().await else {
            return Vec::new();
        };
        let mut keys = Vec::new();
        while let Some(device) = all.next().await {
            // The usage page FIDO devices declare.
            if device.usage_page == 0xf1d0
                && device.usage_id == 0x01
                && let Ok((reader, writer)) = device.open().await
            {
                keys.push(Usb { reader, writer });
            }
        }
        keys
    }
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
pub(crate) use usb::devices;

/// Whether this build can talk to a security key itself.
pub(crate) const DIRECT: bool = cfg!(any(test, target_os = "linux", target_os = "macos"));

#[cfg(all(not(test), not(any(target_os = "linux", target_os = "macos"))))]
pub(crate) async fn devices() -> Vec<NoDevice> {
    Vec::new()
}

/// Stands in where USB is not reached.
#[cfg(all(not(test), not(any(target_os = "linux", target_os = "macos"))))]
pub(crate) enum NoDevice {}

#[cfg(all(not(test), not(any(target_os = "linux", target_os = "macos"))))]
impl Reports for NoDevice {
    async fn send(&mut self, _: [u8; REPORT]) -> Result<(), String> {
        match *self {}
    }

    async fn receive(&mut self) -> Result<Vec<u8>, String> {
        match *self {}
    }
}

#[cfg(test)]
pub(crate) mod test_key;
#[cfg(test)]
pub(crate) use test_key::devices;

#[cfg(test)]
mod tests;
