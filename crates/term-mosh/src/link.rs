//! The UDP side: a socket, a thread that reads it, and the client state machine between them.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::client::Client;

struct Shared {
    client: Mutex<Client>,
    socket: UdpSocket,
    closed: AtomicBool,
}

impl Shared {
    fn send(&self, packets: Vec<Vec<u8>>) {
        for p in packets {
            // A lost datagram is the protocol's normal case: it is sent again.
            let _ = self.socket.send(&p);
        }
    }
}

/// A live Mosh connection to a server that is already running.
pub struct Link {
    shared: Arc<Shared>,
    output: Mutex<Receiver<Vec<u8>>>,
    /// Bytes received but not yet handed to a reader with a small buffer.
    spare: Mutex<Vec<u8>>,
}

impl Link {
    /// Connects to `addr` with the session `key` and starts the reader thread. Whatever the
    /// server prints, and notes about the connection, are written to `notes` as well.
    pub fn connect(addr: SocketAddr, key: &[u8; 16], cols: u16, rows: u16) -> io::Result<Self> {
        let bind: SocketAddr = if addr.is_ipv4() {
            ([0, 0, 0, 0], 0).into()
        } else {
            ([0u16; 8], 0).into()
        };
        let socket = UdpSocket::bind(bind)?;
        socket.connect(addr)?;
        socket.set_read_timeout(Some(Duration::from_millis(20)))?;
        let shared = Arc::new(Shared {
            client: Mutex::new(Client::new(key, cols, rows)),
            socket,
            closed: AtomicBool::new(false),
        });
        let (tx, rx) = channel();
        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("tessarum-mosh".into())
            .spawn(move || run(&worker, &tx))?;
        // Say hello at once so the server learns where we are.
        shared.send(
            shared
                .client
                .lock()
                .map(|mut c| c.due(Instant::now()))
                .unwrap_or_default(),
        );
        Ok(Self {
            shared,
            output: Mutex::new(rx),
            spare: Mutex::new(Vec::new()),
        })
    }

    /// Blocks until the server prints something. `Ok(0)` when the link was closed.
    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut spare = self
            .spare
            .lock()
            .map_err(|_| io::Error::other("poisoned"))?;
        if spare.is_empty() {
            let rx = self
                .output
                .lock()
                .map_err(|_| io::Error::other("poisoned"))?;
            match rx.recv() {
                Ok(bytes) => *spare = bytes,
                Err(_) => return Ok(0),
            }
        }
        let n = spare.len().min(buf.len());
        buf[..n].copy_from_slice(&spare[..n]);
        spare.drain(..n);
        Ok(n)
    }

    /// Sends what the user typed.
    pub fn write(&self, data: &[u8]) -> io::Result<()> {
        let packets = {
            let mut c = self
                .shared
                .client
                .lock()
                .map_err(|_| io::Error::other("poisoned"))?;
            c.keys(data);
            c.due(Instant::now())
        };
        self.shared.send(packets);
        Ok(())
    }

    /// Tells the server the window changed size.
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let packets = {
            let mut c = self
                .shared
                .client
                .lock()
                .map_err(|_| io::Error::other("poisoned"))?;
            c.resize(cols, rows);
            c.due(Instant::now())
        };
        self.shared.send(packets);
        Ok(())
    }

    /// Stops the reader thread and ends `read`.
    pub fn close(&self) {
        self.shared.closed.store(true, Ordering::Relaxed);
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.close();
    }
}

/// The reader thread: datagrams in, screen bytes out, resends and keepalives on time.
fn run(shared: &Shared, out: &Sender<Vec<u8>>) {
    let mut buf = vec![0u8; 4096];
    let mut told_silence = false;
    while !shared.closed.load(Ordering::Relaxed) {
        let now = Instant::now();
        let received = shared.socket.recv(&mut buf).ok();
        let packets = {
            let Ok(mut c) = shared.client.lock() else {
                return;
            };
            if let Some(n) = received {
                let got = c.receive(&buf[..n], now);
                if !got.output.is_empty() && out.send(got.output).is_err() {
                    return;
                }
                if told_silence {
                    told_silence = false;
                    let _ = out.send(b"\r\n[Mosh: the server answers again]\r\n".to_vec());
                }
            } else if c.silent(now) && !told_silence {
                told_silence = true;
                let _ = out.send(
                    b"\r\n[Mosh: no answer from the server for 10 seconds; still trying]\r\n"
                        .to_vec(),
                );
            }
            c.due(now)
        };
        shared.send(packets);
    }
}
