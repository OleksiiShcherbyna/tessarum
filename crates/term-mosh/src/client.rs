//! The client side of Mosh's state synchronisation, with no sockets in it: packets go in, bytes
//! for the screen and packets to send come out.
//!
//! What the client keeps in step with the server is the stream of what the user did (keys,
//! resizes), numbered state by state. The server keeps the screen and sends the client what it
//! must print to catch up, also numbered. Either side may lose any packet; each says which
//! state of the other it has seen, and the other then sends the difference from that one.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::wire::{
    Crypto, Direction, HostEvent, Instruction, PROTOCOL_VERSION, Reassembler, UserEvent, fragments,
    host_message, user_message,
};

/// Payload bytes in one datagram, kept under a common path MTU.
const FRAGMENT: usize = 1000;
/// A state not acknowledged is sent again after this long (grows while nothing is heard).
const RESEND: Duration = Duration::from_millis(100);
const RESEND_MAX: Duration = Duration::from_secs(1);
/// Something is sent at least this often, so the server and any NAT keep the path open.
const KEEPALIVE: Duration = Duration::from_secs(3);
/// The server is called silent after this long.
pub const SILENT_AFTER: Duration = Duration::from_secs(10);

/// What a received packet changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Received {
    /// Bytes for the terminal.
    pub output: Vec<u8>,
    /// The server asked for a window size (columns, rows); informational.
    pub resize: Option<(i32, i32)>,
}

/// The client.
pub struct Client {
    crypto: Crypto,
    /// Number of the next packet sent.
    seq: u64,
    /// Number of the next instruction sent.
    instruction_id: u64,
    /// Number of the newest state of ours.
    latest: u64,
    /// The newest state of ours the server says it has.
    acked: u64,
    /// The newest state of ours that has been sent at least once.
    sent_latest: u64,
    /// What happened in each state after `acked`, oldest first.
    pending: Vec<(u64, UserEvent)>,
    /// The newest server state applied.
    received: u64,
    assembling: Reassembler,
    /// The server's last timestamp, echoed back so it can measure the round trip.
    peer_timestamp: Option<u16>,
    started: Instant,
    last_sent: Option<Instant>,
    last_heard: Option<Instant>,
    resend_after: Duration,
    owe_ack: bool,
}

impl Client {
    /// A client for this session key that starts with a window of `cols` x `rows`.
    pub fn new(key: &[u8; 16], cols: u16, rows: u16) -> Self {
        let mut c = Self {
            crypto: Crypto::new(key),
            seq: 0,
            instruction_id: 0,
            latest: 0,
            acked: 0,
            sent_latest: 0,
            pending: Vec::new(),
            received: 0,
            assembling: Reassembler::default(),
            peer_timestamp: None,
            started: Instant::now(),
            last_sent: None,
            last_heard: None,
            resend_after: RESEND,
            owe_ack: false,
        };
        // The server learns where we are from our first packet, and our size with it.
        c.resize(cols, rows);
        c
    }

    fn push(&mut self, event: UserEvent) {
        self.latest += 1;
        self.pending.push((self.latest, event));
    }

    /// The user typed or pasted these bytes.
    pub fn keys(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.push(UserEvent::Keys(bytes.to_vec()));
        }
    }

    /// The window became this size.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.push(UserEvent::Resize(i32::from(cols), i32::from(rows)));
    }

    /// True when the server has not been heard from for a while.
    pub fn silent(&self, now: Instant) -> bool {
        now.duration_since(self.last_heard.unwrap_or(self.started)) > SILENT_AFTER
    }

    fn timestamp(&self, now: Instant) -> u16 {
        (now.duration_since(self.started).as_millis() & 0xffff) as u16
    }

    /// Packets that should go out now (zero or more datagrams), if anything is due: new input,
    /// something not acknowledged for a while, an acknowledgement we owe, or a keepalive.
    pub fn due(&mut self, now: Instant) -> Vec<Vec<u8>> {
        let unacked = self.latest > self.acked;
        let since = self.last_sent.map(|t| now.duration_since(t));
        let new = self.latest > self.sent_latest;
        let retry = unacked && since.is_some_and(|s| s >= self.resend_after);
        let keepalive = since.is_none_or(|s| s >= KEEPALIVE);
        if !(new || retry || self.owe_ack || keepalive) {
            return Vec::new();
        }
        if retry && !new {
            // Still nothing acknowledged: wait longer before the next try.
            self.resend_after = (self.resend_after * 2).min(RESEND_MAX);
        }
        self.sent_latest = self.latest;
        self.last_sent = Some(now);
        self.owe_ack = false;
        self.build(now)
    }

    fn build(&mut self, now: Instant) -> Vec<Vec<u8>> {
        let events: Vec<UserEvent> = self
            .pending
            .iter()
            .filter(|(n, _)| *n > self.acked)
            .map(|(_, e)| e.clone())
            .collect();
        let instruction = Instruction {
            protocol_version: PROTOCOL_VERSION,
            old_num: self.acked,
            new_num: self.latest,
            ack_num: self.received,
            throwaway_num: self.acked,
            diff: if events.is_empty() {
                Vec::new()
            } else {
                user_message(&events)
            },
        };
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        if z.write_all(&instruction.encode()).is_err() {
            return Vec::new();
        }
        let Ok(compressed) = z.finish() else {
            return Vec::new();
        };
        let id = self.instruction_id;
        self.instruction_id += 1;
        let (ts, reply) = (self.timestamp(now), self.peer_timestamp.unwrap_or(0xffff));
        let mut packets = Vec::new();
        for frag in fragments(id, &compressed, FRAGMENT) {
            let mut plain = Vec::with_capacity(4 + frag.len());
            plain.extend_from_slice(&ts.to_be_bytes());
            plain.extend_from_slice(&reply.to_be_bytes());
            plain.extend_from_slice(&frag);
            if let Some(p) = self.crypto.seal(Direction::ToServer, self.seq, &plain) {
                packets.push(p);
            }
            self.seq += 1;
        }
        packets
    }

    /// Handles a datagram from the server. Anything that does not check out is dropped.
    pub fn receive(&mut self, datagram: &[u8], now: Instant) -> Received {
        let mut got = Received::default();
        let Some((Direction::ToClient, _, plain)) = self.crypto.open(datagram) else {
            return got;
        };
        self.last_heard = Some(now);
        if plain.len() < 4 {
            return got;
        }
        let ts = u16::from_be_bytes([plain[0], plain[1]]);
        if ts != 0xffff {
            self.peer_timestamp = Some(ts);
        }
        let Some(whole) = self.assembling.push(&plain[4..]) else {
            return got;
        };
        let mut raw = Vec::new();
        if ZlibDecoder::new(&whole[..])
            .take(8 * 1024 * 1024)
            .read_to_end(&mut raw)
            .is_err()
        {
            return got;
        }
        let i = Instruction::decode(&raw);
        if i.protocol_version != PROTOCOL_VERSION {
            return got;
        }
        // The server has our states up to ack_num: forget them, and start counting the wait
        // for the next acknowledgement afresh.
        if i.ack_num > self.acked {
            self.acked = i.ack_num.min(self.latest);
            self.pending.retain(|(n, _)| *n > self.acked);
            self.resend_after = RESEND;
        }
        if i.new_num > self.received && i.old_num == self.received {
            for e in host_message(&i.diff) {
                match e {
                    HostEvent::Bytes(b) => got.output.extend_from_slice(&b),
                    HostEvent::Resize(w, h) => got.resize = Some((w, h)),
                    HostEvent::EchoAck(_) => {}
                }
            }
            self.received = i.new_num;
        }
        // Whatever it was, say which state we have: the server then sends from there.
        self.owe_ack = true;
        got
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use crate::wire::Crypto;

    const KEY: [u8; 16] = [7; 16];

    /// What a server would send: an instruction sealed for the client.
    fn from_server(old: u64, new: u64, ack: u64, bytes: &[u8], seq: u64) -> Vec<u8> {
        let mut ks = Vec::new();
        // HostMessage { Instruction { hostbytes(2) { hoststring(4) = bytes } } }
        let mut hb = vec![0x22, bytes.len() as u8];
        hb.extend_from_slice(bytes);
        ks.extend_from_slice(&[0x12, hb.len() as u8]);
        ks.extend_from_slice(&hb);
        let mut diff = vec![0x0a, ks.len() as u8];
        diff.extend_from_slice(&ks);
        let ins = Instruction {
            protocol_version: PROTOCOL_VERSION,
            old_num: old,
            new_num: new,
            ack_num: ack,
            throwaway_num: 0,
            diff,
        };
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(&ins.encode()).expect("z");
        let comp = z.finish().expect("z");
        let frag = fragments(seq, &comp, 1000).remove(0);
        let mut plain = vec![0, 1, 0xff, 0xff];
        plain.extend_from_slice(&frag);
        Crypto::new(&KEY)
            .seal(Direction::ToClient, seq, &plain)
            .expect("sealed")
    }

    /// What the server would read from our packet.
    fn to_server(packet: &[u8]) -> Instruction {
        let (d, _, plain) = Crypto::new(&KEY).open(packet).expect("ours");
        assert_eq!(d, Direction::ToServer);
        let whole = Reassembler::default().push(&plain[4..]).expect("whole");
        let mut raw = Vec::new();
        ZlibDecoder::new(&whole[..])
            .read_to_end(&mut raw)
            .expect("unzip");
        Instruction::decode(&raw)
    }

    #[test]
    fn the_first_packet_carries_our_size() {
        let mut c = Client::new(&KEY, 100, 30);
        let now = Instant::now();
        let out = c.due(now);
        assert_eq!(out.len(), 1);
        let i = to_server(&out[0]);
        assert_eq!((i.old_num, i.new_num, i.ack_num), (0, 1, 0));
        assert!(!i.diff.is_empty());
        // Nothing more until something happens.
        assert!(c.due(now + Duration::from_millis(10)).is_empty());
    }

    #[test]
    fn typing_is_sent_again_until_the_server_has_it() {
        let mut c = Client::new(&KEY, 80, 24);
        let t0 = Instant::now();
        let _ = c.due(t0);
        c.keys(b"ls\n");
        // New input goes out at once.
        let sent = to_server(&c.due(t0 + Duration::from_millis(5))[0]);
        assert_eq!((sent.old_num, sent.new_num), (0, 2));
        // Lost: the same states go out again, later.
        assert!(c.due(t0 + Duration::from_millis(60)).is_empty());
        let again = to_server(&c.due(t0 + Duration::from_millis(400))[0]);
        assert_eq!((again.old_num, again.new_num), (0, 2));
        // The server says it has state 2: nothing is owed except the acknowledgement.
        let got = c.receive(
            &from_server(0, 1, 2, b"out", 1),
            t0 + Duration::from_millis(450),
        );
        assert_eq!(got.output, b"out");
        let ack = to_server(&c.due(t0 + Duration::from_millis(451))[0]);
        assert_eq!((ack.old_num, ack.new_num, ack.ack_num), (2, 2, 1));
        assert!(ack.diff.is_empty());
    }

    #[test]
    fn output_is_taken_in_order_and_only_once() {
        let mut c = Client::new(&KEY, 80, 24);
        let now = Instant::now();
        assert_eq!(c.receive(&from_server(0, 1, 0, b"a", 1), now).output, b"a");
        // The same packet again, or one built on a state we do not have, adds nothing.
        assert!(
            c.receive(&from_server(0, 1, 0, b"a", 2), now)
                .output
                .is_empty()
        );
        assert!(
            c.receive(&from_server(5, 6, 0, b"x", 3), now)
                .output
                .is_empty()
        );
        assert_eq!(c.receive(&from_server(1, 2, 0, b"b", 4), now).output, b"b");
        // Both were answered with our state number.
        assert_eq!(to_server(&c.due(now)[0]).ack_num, 2);
    }

    #[test]
    fn forged_and_misdirected_packets_are_ignored() {
        let mut c = Client::new(&KEY, 80, 24);
        let now = Instant::now();
        let wrong_key = Crypto::new(&[1; 16])
            .seal(Direction::ToClient, 1, &[0; 20])
            .expect("sealed");
        assert_eq!(c.receive(&wrong_key, now), Received::default());
        // Our own packet bounced back is the wrong direction.
        let own = c.due(now).remove(0);
        assert_eq!(c.receive(&own, now), Received::default());
        assert_eq!(c.receive(b"junk", now), Received::default());
        assert!(!c.silent(now));
        assert!(c.silent(now + SILENT_AFTER + Duration::from_secs(1)));
    }
}
