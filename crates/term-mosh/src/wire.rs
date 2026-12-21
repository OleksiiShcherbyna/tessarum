//! The bytes of the Mosh protocol: protobuf messages written by hand (they are tiny), the
//! fragments an instruction is cut into, and the packet encryption (AES-128 in OCB3 mode).

use std::collections::BTreeMap;

use aes::Aes128;
use ocb3::Ocb3;
use ocb3::aead::{Aead, KeyInit, array::Array};
use ocb3::consts::U12;

/// What both sides say about their protocol: version 2.
pub const PROTOCOL_VERSION: u32 = 2;

// ---- protobuf ---------------------------------------------------------------------------

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn get_varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*at)?;
        *at += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn put_varint_field(out: &mut Vec<u8>, field: u32, v: u64) {
    put_varint(out, u64::from(field) << 3);
    put_varint(out, v);
}

fn put_bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    put_varint(out, u64::from(field) << 3 | 2);
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// A field of a message: its number and its value.
enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

/// Walks the fields of one message; fields of other wire types are skipped, a broken message
/// ends the walk.
fn fields(b: &[u8]) -> Vec<(u32, Value<'_>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let Some(tag) = get_varint(b, &mut at) else {
            break;
        };
        let field = (tag >> 3) as u32;
        match tag & 7 {
            0 => {
                let Some(v) = get_varint(b, &mut at) else {
                    break;
                };
                out.push((field, Value::Varint(v)));
            }
            2 => {
                let Some(len) = get_varint(b, &mut at) else {
                    break;
                };
                let end = at.saturating_add(len as usize);
                let Some(chunk) = b.get(at..end) else {
                    break;
                };
                out.push((field, Value::Bytes(chunk)));
                at = end;
            }
            1 => at += 8,
            5 => at += 4,
            _ => break,
        }
    }
    out
}

/// One step of the state synchronisation: "from state `old_num` to state `new_num`, here is the
/// difference".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Instruction {
    /// Protocol version (2).
    pub protocol_version: u32,
    /// The state the diff starts from.
    pub old_num: u64,
    /// The state the diff leads to.
    pub new_num: u64,
    /// The newest state of the other side that the sender has received.
    pub ack_num: u64,
    /// States older than this may be forgotten.
    pub throwaway_num: u64,
    /// The difference itself.
    pub diff: Vec<u8>,
}

impl Instruction {
    /// The protobuf bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_varint_field(&mut out, 1, u64::from(self.protocol_version));
        put_varint_field(&mut out, 2, self.old_num);
        put_varint_field(&mut out, 3, self.new_num);
        put_varint_field(&mut out, 4, self.ack_num);
        put_varint_field(&mut out, 5, self.throwaway_num);
        if !self.diff.is_empty() {
            put_bytes_field(&mut out, 6, &self.diff);
        }
        out
    }

    /// Reads the protobuf bytes; unknown fields are ignored.
    pub fn decode(b: &[u8]) -> Self {
        let mut i = Self::default();
        for (field, v) in fields(b) {
            match (field, v) {
                (1, Value::Varint(v)) => i.protocol_version = v as u32,
                (2, Value::Varint(v)) => i.old_num = v,
                (3, Value::Varint(v)) => i.new_num = v,
                (4, Value::Varint(v)) => i.ack_num = v,
                (5, Value::Varint(v)) => i.throwaway_num = v,
                (6, Value::Bytes(v)) => i.diff = v.to_vec(),
                _ => {}
            }
        }
        i
    }
}

/// Something the user did, sent to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserEvent {
    /// Bytes typed or pasted.
    Keys(Vec<u8>),
    /// The window became this size (columns, rows).
    Resize(i32, i32),
}

/// The `UserMessage` of a run of events. Neighbouring keystrokes are joined.
pub fn user_message(events: &[UserEvent]) -> Vec<u8> {
    let mut merged: Vec<UserEvent> = Vec::new();
    for e in events {
        match (merged.last_mut(), e) {
            (Some(UserEvent::Keys(prev)), UserEvent::Keys(more)) => prev.extend_from_slice(more),
            _ => merged.push(e.clone()),
        }
    }
    let mut out = Vec::new();
    for e in merged {
        let mut inner = Vec::new();
        match e {
            UserEvent::Keys(k) => {
                let mut ks = Vec::new();
                put_bytes_field(&mut ks, 4, &k);
                put_bytes_field(&mut inner, 2, &ks);
            }
            UserEvent::Resize(w, h) => {
                let mut rs = Vec::new();
                put_varint_field(&mut rs, 5, w as u64);
                put_varint_field(&mut rs, 6, h as u64);
                put_bytes_field(&mut inner, 3, &rs);
            }
        }
        put_bytes_field(&mut out, 1, &inner);
    }
    out
}

/// What the server tells the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEvent {
    /// Bytes for the terminal.
    Bytes(Vec<u8>),
    /// The server's terminal changed size.
    Resize(i32, i32),
    /// The server has seen input up to this state.
    EchoAck(u64),
}

/// Reads a `HostMessage`.
pub fn host_message(b: &[u8]) -> Vec<HostEvent> {
    let mut out = Vec::new();
    for (field, v) in fields(b) {
        let (1, Value::Bytes(inner)) = (field, v) else {
            continue;
        };
        for (f, v) in fields(inner) {
            let Value::Bytes(body) = v else { continue };
            match f {
                2 => {
                    for (g, v) in fields(body) {
                        if let (4, Value::Bytes(bytes)) = (g, v) {
                            out.push(HostEvent::Bytes(bytes.to_vec()));
                        }
                    }
                }
                3 => {
                    let (mut w, mut h) = (0i32, 0i32);
                    for (g, v) in fields(body) {
                        match (g, v) {
                            (5, Value::Varint(v)) => w = v as i32,
                            (6, Value::Varint(v)) => h = v as i32,
                            _ => {}
                        }
                    }
                    out.push(HostEvent::Resize(w, h));
                }
                7 => {
                    for (g, v) in fields(body) {
                        if let (8, Value::Varint(n)) = (g, v) {
                            out.push(HostEvent::EchoAck(n));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

// ---- fragments --------------------------------------------------------------------------

/// The last fragment of an instruction carries this bit in its number.
const FINAL: u16 = 0x8000;

/// Cuts a (compressed) instruction into fragments of at most `size` payload bytes each.
pub fn fragments(id: u64, data: &[u8], size: usize) -> Vec<Vec<u8>> {
    let size = size.max(1);
    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![&[][..]]
    } else {
        data.chunks(size).collect()
    };
    let last = chunks.len() - 1;
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut f = Vec::with_capacity(10 + c.len());
            f.extend_from_slice(&id.to_be_bytes());
            let num = (i as u16) | if i == last { FINAL } else { 0 };
            f.extend_from_slice(&num.to_be_bytes());
            f.extend_from_slice(c);
            f
        })
        .collect()
}

/// Puts the fragments of one instruction back together. A fragment of a newer instruction
/// drops the one being assembled: the server sends a fresh one when something is lost.
#[derive(Debug, Default)]
pub struct Reassembler {
    id: Option<u64>,
    parts: BTreeMap<u16, Vec<u8>>,
    total: Option<u16>,
}

impl Reassembler {
    /// Takes a fragment; returns the whole (compressed) instruction when this completed it.
    pub fn push(&mut self, fragment: &[u8]) -> Option<Vec<u8>> {
        let id = u64::from_be_bytes(fragment.get(..8)?.try_into().ok()?);
        let raw = u16::from_be_bytes(fragment.get(8..10)?.try_into().ok()?);
        let body = fragment.get(10..)?;
        if self.id != Some(id) {
            self.id = Some(id);
            self.parts.clear();
            self.total = None;
        }
        let (num, last) = (raw & !FINAL, raw & FINAL != 0);
        if last {
            self.total = Some(num + 1);
        }
        self.parts.insert(num, body.to_vec());
        let total = self.total?;
        if self.parts.len() < usize::from(total) {
            return None;
        }
        let mut whole = Vec::new();
        for n in 0..total {
            whole.extend_from_slice(self.parts.get(&n)?);
        }
        self.id = None;
        self.parts.clear();
        self.total = None;
        Some(whole)
    }
}

// ---- encryption -------------------------------------------------------------------------

/// Reads the 22-character key that `mosh-server` prints (base64 without padding) as 16 bytes.
pub fn decode_key(text: &str) -> Option<[u8; 16]> {
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::with_capacity(16);
    for c in text.trim().trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    out.try_into().ok()
}

/// Which way a packet goes; the direction is part of the nonce so a packet cannot be bounced
/// back at its sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From the client to the server.
    ToServer,
    /// From the server to the client.
    ToClient,
}

/// Encrypts and opens packets.
pub struct Crypto {
    cipher: Ocb3<Aes128, U12>,
}

impl Crypto {
    /// A cipher for this session key.
    pub fn new(key: &[u8; 16]) -> Self {
        Self {
            cipher: Ocb3::new(&Array::from(*key)),
        }
    }

    fn nonce(direction: Direction, seq: u64) -> Array<u8, U12> {
        let word = seq & !(1 << 63)
            | if direction == Direction::ToClient {
                1 << 63
            } else {
                0
            };
        let mut n = [0u8; 12];
        n[4..].copy_from_slice(&word.to_be_bytes());
        Array::from(n)
    }

    /// The datagram for `plain`: the last eight bytes of the nonce, then the sealed text.
    pub fn seal(&self, direction: Direction, seq: u64, plain: &[u8]) -> Option<Vec<u8>> {
        let nonce = Self::nonce(direction, seq);
        let sealed = self.cipher.encrypt(&nonce, plain).ok()?;
        let mut out = Vec::with_capacity(8 + sealed.len());
        out.extend_from_slice(&nonce[4..]);
        out.extend_from_slice(&sealed);
        Some(out)
    }

    /// Opens a datagram: the direction it was sent in, its number and its text. `None` when it
    /// is not authentic.
    pub fn open(&self, datagram: &[u8]) -> Option<(Direction, u64, Vec<u8>)> {
        let word = u64::from_be_bytes(datagram.get(..8)?.try_into().ok()?);
        let mut n = [0u8; 12];
        n[4..].copy_from_slice(&word.to_be_bytes());
        let plain = self
            .cipher
            .decrypt(&Array::from(n), datagram.get(8..)?)
            .ok()?;
        let direction = if word >> 63 == 1 {
            Direction::ToClient
        } else {
            Direction::ToServer
        };
        Some((direction, word & !(1 << 63), plain))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn an_instruction_survives_the_wire() {
        let i = Instruction {
            protocol_version: PROTOCOL_VERSION,
            old_num: 3,
            new_num: 300,
            ack_num: 70_000,
            throwaway_num: 2,
            diff: b"hello".to_vec(),
        };
        assert_eq!(Instruction::decode(&i.encode()), i);
        // Nothing to say is still a valid message.
        let empty = Instruction::default();
        assert_eq!(Instruction::decode(&empty.encode()), empty);
        // Junk does not panic.
        let _ = Instruction::decode(&[0xff, 0xff, 0xff]);
        let _ = Instruction::decode(&[0x32, 0x40, 1]);
    }

    #[test]
    fn user_events_are_encoded_as_mosh_expects() {
        let m = user_message(&[
            UserEvent::Keys(b"ls".to_vec()),
            UserEvent::Keys(b"\n".to_vec()),
            UserEvent::Resize(100, 30),
        ]);
        // Instruction{ keystroke(2){ keys(4) = "ls\n" } } then Instruction{ resize(3){5=100, 6=30} }
        assert_eq!(
            m,
            [
                0x0a, 0x07, 0x12, 0x05, 0x22, 0x03, b'l', b's', b'\n', //
                0x0a, 0x06, 0x1a, 0x04, 0x28, 100, 0x30, 30
            ]
        );
    }

    #[test]
    fn a_host_message_gives_bytes_resizes_and_acks() {
        let mut ks = Vec::new();
        put_bytes_field(&mut ks, 4, b"out");
        let mut a = Vec::new();
        put_bytes_field(&mut a, 2, &ks);
        let mut msg = Vec::new();
        put_bytes_field(&mut msg, 1, &a);
        let mut ack = Vec::new();
        put_varint_field(&mut ack, 8, 9);
        let mut b = Vec::new();
        put_bytes_field(&mut b, 7, &ack);
        put_bytes_field(&mut msg, 1, &b);
        assert_eq!(
            host_message(&msg),
            vec![HostEvent::Bytes(b"out".to_vec()), HostEvent::EchoAck(9)]
        );
    }

    #[test]
    fn fragments_come_back_in_any_order() {
        let data: Vec<u8> = (0..250).map(|i| i as u8).collect();
        let parts = fragments(7, &data, 100);
        assert_eq!(parts.len(), 3);
        let mut r = Reassembler::default();
        assert_eq!(r.push(&parts[2]), None);
        assert_eq!(r.push(&parts[0]), None);
        assert_eq!(r.push(&parts[1]), Some(data.clone()));
        // A single small fragment.
        assert_eq!(r.push(&fragments(8, b"x", 100)[0]), Some(b"x".to_vec()));
        // A newer instruction replaces a half-built one.
        let p = fragments(9, &data, 100);
        assert_eq!(r.push(&p[0]), None);
        assert_eq!(r.push(&fragments(10, b"y", 100)[0]), Some(b"y".to_vec()));
    }

    #[test]
    fn the_key_is_read_and_packets_are_sealed_and_opened() {
        let key = decode_key("4h6QAIcE7cv1EQ0G49p1Ng").expect("key");
        assert_eq!(key.len(), 16);
        assert_eq!(decode_key("short"), None);
        assert_eq!(decode_key("4h6QAIcE7cv1EQ0G49p1N!"), None);
        let c = Crypto::new(&key);
        let sealed = c.seal(Direction::ToServer, 5, b"payload").expect("sealed");
        let (d, seq, plain) = c.open(&sealed).expect("open");
        assert_eq!(
            (d, seq, plain.as_slice()),
            (Direction::ToServer, 5, &b"payload"[..])
        );
        let (d, _, _) = c
            .open(&c.seal(Direction::ToClient, 1, b"x").expect("sealed"))
            .expect("open");
        assert_eq!(d, Direction::ToClient);
        // Tampering is caught.
        let mut bad = sealed.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(c.open(&bad).is_none());
        assert!(Crypto::new(&[0; 16]).open(&sealed).is_none());
    }
}

#[cfg(test)]
mod soup {
    use super::*;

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
    fn nothing_the_network_sends_can_panic_the_decoders() {
        let mut rng = Rng(0x5555_aaaa_1357_9bdf);
        let crypto = Crypto::new(&[7u8; 16]);
        let mut re = Reassembler::default();
        for _ in 0..3000 {
            let n = 1 + rng.below(1500);
            let data = soup(&mut rng, n);
            let _ = Instruction::decode(&data);
            let _ = host_message(&data);
            let _ = crypto.open(&data);
            let _ = re.push(&data);
        }
    }
}
