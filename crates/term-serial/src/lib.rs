//! Serial ports for Tessarum: a port is a [`term_api::Transport`] like any shell.
//!
//! The settings of a `serial` profile: `device` (required, such as `/dev/ttyUSB0` or `COM3`),
//! `baud` (default 115200), `data_bits` (5 to 8, default 8), `parity` (`none`, `even`, `odd`),
//! `stop_bits` (1 or 2) and `flow` (`none`, `software`, `hardware`).
#![cfg_attr(test, allow(clippy::expect_used))]

use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serialport::{DataBits, FlowControl, Parity, SerialPort, StopBits};
use term_api::{
    Error, Module, OpenRequest, ProfileKind, QueuedWriter, Registry, Result, Transport,
};

/// How a port is set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortSettings {
    /// Device path or name.
    pub port: String,
    /// Bits per second.
    pub baud: u32,
    /// Data bits.
    pub data_bits: u8,
    /// Parity: `none`, `even` or `odd`.
    pub parity: String,
    /// Stop bits, 1 or 2.
    pub stop_bits: u8,
    /// Flow control: `none`, `software` or `hardware`.
    pub flow: String,
}

fn bad(key: &str, reason: &str) -> Error {
    Error::Setting {
        key: key.into(),
        reason: reason.into(),
    }
}

fn int(req: &OpenRequest, key: &str, default: i64) -> Result<i64> {
    match req.settings.get(key) {
        None => Ok(default),
        Some(toml::Value::Integer(i)) => Ok(*i),
        Some(_) => Err(bad(key, "expected a number")),
    }
}

fn choice(req: &OpenRequest, key: &str, default: &str, allowed: &[&str]) -> Result<String> {
    let v = req.str(key)?.unwrap_or(default).to_lowercase();
    if allowed.contains(&v.as_str()) {
        Ok(v)
    } else {
        Err(bad(key, &format!("must be one of: {}", allowed.join(", "))))
    }
}

/// Reads and checks the settings of a serial profile.
pub fn settings_from(req: &OpenRequest) -> Result<PortSettings> {
    let port = req
        .str("device")?
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| bad("device", "a port such as /dev/ttyUSB0 or COM3 is required"))?
        .to_string();
    let baud = u32::try_from(int(req, "baud", 115_200)?)
        .ok()
        .filter(|b| *b > 0)
        .ok_or_else(|| bad("baud", "must be a positive number such as 9600 or 115200"))?;
    let data_bits = u8::try_from(int(req, "data_bits", 8)?)
        .ok()
        .filter(|b| (5..=8).contains(b))
        .ok_or_else(|| bad("data_bits", "must be 5, 6, 7 or 8"))?;
    let stop_bits = u8::try_from(int(req, "stop_bits", 1)?)
        .ok()
        .filter(|b| (1..=2).contains(b))
        .ok_or_else(|| bad("stop_bits", "must be 1 or 2"))?;
    Ok(PortSettings {
        port,
        baud,
        data_bits,
        parity: choice(req, "parity", "none", &["none", "even", "odd"])?,
        stop_bits,
        flow: choice(req, "flow", "none", &["none", "software", "hardware"])?,
    })
}

/// An open serial port.
pub struct SerialTransport {
    reader: Mutex<Box<dyn SerialPort>>,
    writer: QueuedWriter,
    closed: AtomicBool,
}

impl SerialTransport {
    /// Opens the port.
    pub fn open(s: &PortSettings) -> io::Result<Self> {
        let bits = match s.data_bits {
            5 => DataBits::Five,
            6 => DataBits::Six,
            7 => DataBits::Seven,
            _ => DataBits::Eight,
        };
        let parity = match s.parity.as_str() {
            "even" => Parity::Even,
            "odd" => Parity::Odd,
            _ => Parity::None,
        };
        let flow = match s.flow.as_str() {
            "software" => FlowControl::Software,
            "hardware" => FlowControl::Hardware,
            _ => FlowControl::None,
        };
        let stop = if s.stop_bits == 2 {
            StopBits::Two
        } else {
            StopBits::One
        };
        let port = serialport::new(&s.port, s.baud)
            .data_bits(bits)
            .parity(parity)
            .stop_bits(stop)
            .flow_control(flow)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(|e| io::Error::other(format!("cannot open {}: {e}", s.port)))?;
        let writer = port
            .try_clone()
            .map_err(|e| io::Error::other(format!("cannot open {}: {e}", s.port)))?;
        Ok(Self {
            reader: Mutex::new(port),
            // A clone of the port: it is let go of when the writer is closed.
            writer: QueuedWriter::new("tessarum-serial", Unflushed(writer))?,
            closed: AtomicBool::new(false),
        })
    }
}

/// Writes without waiting for the line to drain: with flow control that wait has no end, and the
/// port would stay taken after the tab was closed.
struct Unflushed(Box<dyn serialport::SerialPort>);

impl io::Write for Unflushed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Transport for SerialTransport {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut port = self
            .reader
            .lock()
            .map_err(|_| io::Error::other("poisoned lock"))?;
        loop {
            if self.closed.load(Ordering::Relaxed) {
                return Ok(0);
            }
            match port.read(buf) {
                Ok(0) => {}
                Ok(n) => return Ok(n),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => {
                    // The device went away (unplugged) or failed: the stream ends.
                    return Ok(0);
                }
            }
        }
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        self.writer.write_all(data)
    }

    fn resize(&self, _cols: u16, _rows: u16) -> io::Result<()> {
        Ok(())
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        self.writer.close();
    }
}

/// Serial ports found on this machine. On Linux, `/dev/ttyUSB*`, `/dev/ttyACM*` and
/// `/dev/ttyS*` are listed; on macOS `/dev/cu.*`; elsewhere the system's own list.
pub fn list_ports() -> Vec<String> {
    #[cfg(unix)]
    {
        let Ok(dir) = std::fs::read_dir("/dev") else {
            return Vec::new();
        };
        let mut found: Vec<String> = dir
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                n.starts_with("ttyUSB")
                    || n.starts_with("ttyACM")
                    || n.starts_with("cu.")
                    || n.starts_with("ttyAMA")
            })
            .map(|n| format!("/dev/{n}"))
            .collect();
        found.sort();
        found
    }
    #[cfg(not(unix))]
    {
        serialport::available_ports()
            .map(|p| p.into_iter().map(|i| i.port_name).collect())
            .unwrap_or_default()
    }
}

/// Registers the `serial` profile kind.
pub struct SerialModule;

impl Module for SerialModule {
    fn id(&self) -> &'static str {
        "serial"
    }

    fn title(&self) -> &'static str {
        "Serial"
    }

    fn register(&self, registry: &mut Registry) -> Result<()> {
        registry.add_kind(ProfileKind::new(
            "serial",
            "Serial port",
            |req: &OpenRequest| {
                let settings = settings_from(req)?;
                SerialTransport::open(&settings)
                    .map(|t| Arc::new(t) as Arc<dyn Transport>)
                    .map_err(|e| Error::Open {
                        kind: "serial".into(),
                        reason: e.to_string(),
                    })
            },
        ))?;
        registry.add_command("serial.new", "New serial connection")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(text: &str) -> OpenRequest {
        OpenRequest {
            settings: text.parse().expect("toml"),
            cols: 80,
            rows: 24,
            secrets: Default::default(),
            later: Default::default(),
        }
    }

    #[test]
    fn defaults_and_explicit_settings() {
        let d = settings_from(&req("device = \"/dev/ttyUSB0\"")).expect("settings");
        assert_eq!((d.baud, d.data_bits, d.stop_bits), (115_200, 8, 1));
        assert_eq!((d.parity.as_str(), d.flow.as_str()), ("none", "none"));
        let s = settings_from(&req(
            "device = \"COM3\"\nbaud = 9600\ndata_bits = 7\nparity = \"Even\"\nstop_bits = 2\nflow = \"hardware\"",
        ))
        .expect("settings");
        assert_eq!(
            (
                s.baud,
                s.data_bits,
                s.stop_bits,
                s.parity.as_str(),
                s.flow.as_str()
            ),
            (9600, 7, 2, "even", "hardware")
        );
    }

    #[test]
    fn bad_settings_name_the_key() {
        for (text, key) in [
            ("baud = 9600", "device"),
            ("device = \"\"", "device"),
            ("device = \"p\"\nbaud = 0", "baud"),
            ("device = \"p\"\nbaud = \"fast\"", "baud"),
            ("device = \"p\"\ndata_bits = 9", "data_bits"),
            ("device = \"p\"\nstop_bits = 3", "stop_bits"),
            ("device = \"p\"\nparity = \"mark\"", "parity"),
            ("device = \"p\"\nflow = \"magic\"", "flow"),
        ] {
            match settings_from(&req(text)) {
                Err(Error::Setting { key: k, .. }) => assert_eq!(k, key, "{text}"),
                other => panic!("{text}: {other:?}"),
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn bytes_travel_both_ways_over_a_port() {
        use portable_pty::{PtySize, native_pty_system};
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("pty");
        let path = pair.master.tty_name().expect("tty name");
        let t = Arc::new(
            SerialTransport::open(&PortSettings {
                port: path.display().to_string(),
                baud: 115_200,
                data_bits: 8,
                parity: "none".into(),
                stop_bits: 1,
                flow: "none".into(),
            })
            .expect("open"),
        );
        let mut from_device = pair.master.take_writer().expect("writer");
        let mut to_device = pair.master.try_clone_reader().expect("reader");
        from_device.write_all(b"hello").expect("write");
        let mut buf = [0u8; 16];
        let n = t.read(&mut buf).expect("read");
        assert_eq!(&buf[..n], b"hello");
        t.write_all(b"AT\r").expect("send");
        let mut got = [0u8; 16];
        let n = to_device.read(&mut got).expect("device read");
        assert!(got[..n].starts_with(b"AT"), "{:?}", &got[..n]);
        // Closing ends a blocked read.
        let reader = Arc::clone(&t);
        let h = std::thread::spawn(move || reader.read(&mut [0u8; 4]).expect("read"));
        std::thread::sleep(Duration::from_millis(250));
        t.close();
        assert_eq!(h.join().expect("join"), 0);
    }

    #[test]
    fn opening_a_missing_port_says_which() {
        let err = SerialTransport::open(&PortSettings {
            port: "/dev/definitely-not-here".into(),
            baud: 9600,
            data_bits: 8,
            parity: "none".into(),
            stop_bits: 1,
            flow: "none".into(),
        })
        .err()
        .expect("error");
        assert!(err.to_string().contains("/dev/definitely-not-here"));
    }
}
