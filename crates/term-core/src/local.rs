//! The local shell: a program on a pseudo-terminal, offered as a [`Transport`] and as the
//! built-in `local` module.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use term_api::{Module, OpenRequest, ProfileKind, QueuedWriter, Registry, Transport};

use crate::error::{Error, Result};

/// What to start on the PTY.
#[derive(Debug, Clone, Default)]
pub struct LocalConfig {
    /// Program. `None`: `$SHELL`, or `/bin/sh` (`%COMSPEC%` on Windows).
    pub program: Option<String>,
    /// Arguments.
    pub args: Vec<String>,
    /// Working directory. `None`: inherit.
    pub cwd: Option<PathBuf>,
    /// Extra environment variables.
    pub env: Vec<(String, String)>,
}

fn default_program() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    } else {
        std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/bin/sh".into())
    }
}

fn other(e: impl ToString) -> io::Error {
    io::Error::other(e.to_string())
}

struct Streams {
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    /// Ends a read or a write that is waiting.
    cancel: Cancel,
}

/// The two directions of the master side.
#[cfg(not(unix))]
fn streams(master: &dyn MasterPty) -> Result<Streams> {
    let pty = |e: &dyn std::fmt::Display| Error::Pty(e.to_string());
    let reader = master.try_clone_reader().map_err(|e| pty(&e))?;
    let writer = master.take_writer().map_err(|e| pty(&e))?;
    Ok(Streams {
        reader,
        writer,
        cancel: Cancel,
    })
}

/// Nothing to end here: on Windows the pseudo-console is closed instead.
#[cfg(not(unix))]
struct Cancel;

#[cfg(not(unix))]
impl Cancel {
    fn cancel(&self) {}
}

/// The two directions of the master side, with a reader that does not doze off between the
/// small pieces of a flood.
#[cfg(unix)]
fn streams(master: &dyn MasterPty) -> Result<Streams> {
    let pty = |e: &dyn std::fmt::Display| Error::Pty(e.to_string());
    let fd = master
        .as_raw_fd()
        .ok_or_else(|| Error::Pty("the terminal has no descriptor".into()))?;
    let mut reader = filedescriptor::FileDescriptor::dup(&fd).map_err(|e| pty(&e))?;
    let waiter = reader.as_file().map_err(|e| pty(&e))?;
    let writer = master.take_writer().map_err(|e| pty(&e))?;
    let (cancel, stop) = eager::cancel().map_err(|e| pty(&e))?;
    let writer_stop = stop.try_clone().map_err(|e| pty(&e))?;
    // Both directions share the flag, so the writer has to be able to wait as well.
    reader.set_non_blocking(true).map_err(|e| pty(&e))?;
    let reader = reader.as_file().map_err(|e| pty(&e))?;
    Ok(Streams {
        reader: Box::new(eager::Reader { file: reader, stop }),
        writer: Box::new(eager::Writer {
            inner: writer,
            waiter,
            stop: writer_stop,
        }),
        cancel,
    })
}

#[cfg(unix)]
use eager::Cancel;

/// Non-blocking input and output on the master side of a PTY.
///
/// macOS hands over about 1 KB per read. A reader that sleeps each time it has caught up spends
/// more time being woken than copying, which holds a flood of output to about three quarters of
/// what the pseudo-terminal can carry. So the reader asks again for a few microseconds before it
/// goes to sleep; an idle terminal costs nothing.
#[cfg(unix)]
mod eager {
    use std::fs::File;
    use std::io::{self, PipeReader, PipeWriter, Read, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use rustix::event::{PollFd, PollFlags, Timespec, poll};

    /// How long the reader goes on asking before it sleeps.
    const LINGER: Duration = Duration::from_micros(10);

    /// Ends the waits of the reader and the writer. Without it a background program that holds
    /// the terminal open keeps both threads, and the terminal, for as long as it lives.
    pub struct Cancel {
        flag: Arc<AtomicBool>,
        /// Closing this end wakes whoever polls the other.
        wake: Mutex<Option<PipeWriter>>,
    }

    impl Cancel {
        pub fn cancel(&self) {
            self.flag.store(true, Ordering::Release);
            drop(
                self.wake
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take(),
            );
        }
    }

    /// The side of a [`Cancel`] that the waits watch.
    pub struct Stop {
        flag: Arc<AtomicBool>,
        wake: PipeReader,
    }

    impl Stop {
        pub fn try_clone(&self) -> io::Result<Self> {
            Ok(Self {
                flag: Arc::clone(&self.flag),
                wake: self.wake.try_clone()?,
            })
        }

        fn is_set(&self) -> bool {
            self.flag.load(Ordering::Acquire)
        }
    }

    pub fn cancel() -> io::Result<(Cancel, Stop)> {
        let (read, write) = io::pipe()?;
        let flag = Arc::new(AtomicBool::new(false));
        Ok((
            Cancel {
                flag: Arc::clone(&flag),
                wake: Mutex::new(Some(write)),
            },
            Stop { flag, wake: read },
        ))
    }

    /// Sleeps until the descriptor is ready for `events`, the far side is gone, or the wait is
    /// cancelled. It also returns after a while with nothing to say: the caller looks at the flag
    /// again, so a wake-up that does not arrive (another process can come to hold the writing
    /// end of the pipe) cannot keep a thread for ever. The real `poll`: `select`, which some libraries use in its place on macOS, stops
    /// at descriptor 1024.
    fn wait(fd: &File, events: PollFlags, stop: &Stop) -> io::Result<()> {
        let mut fds = [
            PollFd::new(fd, events),
            PollFd::new(&stop.wake, PollFlags::IN),
        ];
        let recheck = Timespec {
            tv_sec: 0,
            tv_nsec: 500_000_000,
        };
        match poll(&mut fds, Some(&recheck)) {
            // A signal ends the sleep early; the caller asks again anyway.
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub struct Reader {
        pub file: File,
        pub stop: Stop,
    }

    impl Read for Reader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut since = None;
            loop {
                if self.stop.is_set() {
                    return Ok(0);
                }
                match self.file.read(buf) {
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        if since.get_or_insert_with(Instant::now).elapsed() >= LINGER {
                            wait(&self.file, PollFlags::IN, &self.stop)?;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    // What reading says once the program has closed its side.
                    Err(e) if e.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => {
                        return Ok(0);
                    }
                    // Take what else is already here: one hand-over to the parser costs less
                    // than many.
                    Ok(mut n) if n > 0 => {
                        while n < buf.len() {
                            match self.file.read(&mut buf[n..]) {
                                Ok(more) if more > 0 => n += more,
                                _ => break,
                            }
                        }
                        return Ok(n);
                    }
                    other => return other,
                }
            }
        }
    }

    pub struct Writer {
        /// The library's writer, kept for what it does when it is dropped.
        pub inner: Box<dyn Write + Send>,
        pub waiter: File,
        pub stop: Stop,
    }

    impl Write for Writer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            loop {
                if self.stop.is_set() {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                match self.inner.write(buf) {
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        wait(&self.waiter, PollFlags::OUT, &self.stop)?;
                    }
                    other => return other,
                }
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            self.inner.flush()
        }
    }
}

/// The arguments to start `program` with. On macOS a shell opened in a terminal is a login
/// shell: an application started from the Dock has only the system's short `PATH`, and the files
/// that add to it (`~/.zprofile` and the like) are read by login shells alone.
fn login_args(program: &str, args: &[String], mac: bool) -> Vec<String> {
    let name = program.rsplit('/').next().unwrap_or(program);
    let shell = matches!(
        name,
        "zsh" | "bash" | "fish" | "sh" | "ksh" | "tcsh" | "csh"
    );
    if mac && shell && args.is_empty() {
        vec!["-l".to_string()]
    } else {
        args.to_vec()
    }
}

/// The terminal itself; `None` once it has been closed (Windows only).
type Master = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;
type Child = Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>;

/// How often a program that is waited for is asked whether it has ended.
const EXIT_POLL: Duration = Duration::from_millis(20);

/// How long the exit code of a closed terminal's program is waited for.
const CLOSED_WAIT: Duration = Duration::from_secs(1);

/// Collects a program that is slow to end, so that it does not stay behind as a zombie.
fn reap_later(child: Child) {
    let spawned = std::thread::Builder::new()
        .name("tessarum-reap".into())
        .spawn(move || {
            while matches!(try_exit(&child), Ok(None)) {
                std::thread::sleep(EXIT_POLL);
            }
        });
    // Without a thread it stays until this program ends.
    drop(spawned);
}

/// The exit status, if the program has ended. The lock is not kept: `close` must be able to end
/// a program that someone waits for.
fn try_exit(child: &Child) -> io::Result<Option<u32>> {
    let mut child = child.lock().map_err(other)?;
    Ok(child.try_wait()?.map(|status| status.exit_code()))
}

/// A pseudo-console does not end its output when the program does: it has to be closed, which
/// lets the reader take what is left and then see the end.
#[cfg(windows)]
fn close_when_it_ends(child: &Child, master: &Master) -> io::Result<()> {
    let (child, master) = (Arc::clone(child), Arc::clone(master));
    std::thread::Builder::new()
        .name("tessarum-wait".into())
        .spawn(move || {
            while matches!(try_exit(&child), Ok(None)) {
                std::thread::sleep(EXIT_POLL);
            }
            let gone = master.lock().ok().and_then(|mut m| m.take());
            drop(gone);
        })
        .map(drop)
}

/// A program running on a local PTY.
pub struct LocalPty {
    reader: Mutex<Box<dyn Read + Send>>,
    writer: QueuedWriter,
    cancel: Cancel,
    master: Master,
    child: Child,
    pid: Option<u32>,
    closed: AtomicBool,
}

impl LocalPty {
    /// Starts the program at the given size.
    pub fn spawn(config: &LocalConfig, cols: u16, rows: u16) -> Result<Self> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: rows.max(1),
                cols: cols.max(1),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| Error::Pty(e.to_string()))?;
        let program = config.program.clone().unwrap_or_else(default_program);
        let mut cmd = CommandBuilder::new(&program);
        cmd.args(login_args(
            &program,
            &config.args,
            cfg!(target_os = "macos"),
        ));
        if let Some(dir) = &config.cwd {
            cmd.cwd(dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (k, v) in &config.env {
            cmd.env(k, v);
        }
        let child = pair.slave.spawn_command(cmd).map_err(|e| Error::Spawn {
            program: program.clone(),
            reason: e.to_string(),
        })?;
        drop(pair.slave);
        let streams = streams(pair.master.as_ref())?;
        let pid = child.process_id();
        let child = Arc::new(Mutex::new(child));
        let master = Arc::new(Mutex::new(Some(pair.master)));
        let thread = |e: io::Error| Error::Pty(e.to_string());
        #[cfg(windows)]
        close_when_it_ends(&child, &master).map_err(thread)?;
        Ok(Self {
            reader: Mutex::new(streams.reader),
            writer: QueuedWriter::new("tessarum-write", streams.writer).map_err(thread)?,
            cancel: streams.cancel,
            master,
            pid,
            child,
            closed: AtomicBool::new(false),
        })
    }
}

impl Transport for LocalPty {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.lock().map_err(other)?.read(buf)
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        self.writer.write_all(data)
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let master = self.master.lock().map_err(other)?;
        let Some(master) = master.as_ref() else {
            return Ok(());
        };
        master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(other)
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
        self.writer.close();
        self.cancel.cancel();
    }

    fn exit_code(&self) -> Option<u32> {
        let mut since_close = None;
        loop {
            match try_exit(&self.child) {
                Ok(Some(code)) => return Some(code),
                Ok(None) => {
                    // After a close nobody wants the code, and the wait must end: macOS can
                    // hold a killed program back while its terminal is open, and the caller
                    // keeps the terminal open.
                    if self.closed.load(Ordering::Acquire)
                        && since_close.get_or_insert_with(Instant::now).elapsed() > CLOSED_WAIT
                    {
                        reap_later(Arc::clone(&self.child));
                        return None;
                    }
                    std::thread::sleep(EXIT_POLL);
                }
                Err(_) => return None,
            }
        }
    }

    fn process_id(&self) -> Option<u32> {
        self.pid
    }

    fn cwd(&self) -> Option<PathBuf> {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let pid = Pid::from_u32(self.pid?);
        let mut system = System::new().ok()?;
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_cwd(UpdateKind::Always),
        );
        system.process(pid)?.cwd().map(std::path::Path::to_path_buf)
    }
}

/// The built-in module that opens local shells.
pub struct LocalModule;

impl Module for LocalModule {
    fn id(&self) -> &'static str {
        "local"
    }

    fn title(&self) -> &'static str {
        "Local shell"
    }

    fn register(&self, registry: &mut Registry) -> term_api::Result<()> {
        registry.add_kind(ProfileKind::new(
            "local",
            "Local shell",
            |req: &OpenRequest| {
                let args = match req.settings.get("args") {
                    None => Vec::new(),
                    Some(toml::Value::Array(a)) => a
                        .iter()
                        .map(|v| v.as_str().map(String::from))
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(|| term_api::Error::Setting {
                            key: "args".into(),
                            reason: "expected a list of text".into(),
                        })?,
                    Some(_) => {
                        return Err(term_api::Error::Setting {
                            key: "args".into(),
                            reason: "expected a list of text".into(),
                        });
                    }
                };
                let config = LocalConfig {
                    program: req.str("program")?.map(String::from),
                    args,
                    cwd: req.str("cwd")?.map(PathBuf::from),
                    env: match req.settings.get("env") {
                        None => Vec::new(),
                        Some(toml::Value::Table(t)) => t
                            .iter()
                            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                            .collect(),
                        Some(_) => {
                            return Err(term_api::Error::Setting {
                                key: "env".into(),
                                reason: "expected a table of text".into(),
                            });
                        }
                    },
                };
                LocalPty::spawn(&config, req.cols, req.rows)
                    .map(|p| Arc::new(p) as Arc<dyn Transport>)
                    .map_err(|e| term_api::Error::Open {
                        kind: "local".into(),
                        reason: e.to_string(),
                    })
            },
        ))?;
        registry.add_command("local.new", "New local shell tab")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A paste much larger than what the pseudo-terminal holds arrives whole, although the
    /// program is slow to take it.
    #[test]
    fn a_large_write_waits_for_room() {
        const SIZE: usize = 1 << 20;
        let pty = LocalPty::spawn(
            &LocalConfig {
                program: Some("/bin/sh".into()),
                args: vec![
                    "-c".into(),
                    format!("stty raw -echo; echo ready; sleep 1; head -c {SIZE} | wc -c"),
                ],
                ..LocalConfig::default()
            },
            80,
            24,
        );
        let Ok(pty) = pty else {
            panic!("no pseudo-terminal");
        };
        let mut seen = String::new();
        let mut buf = [0u8; 4096];
        let mut read_until = |word: &str| {
            while !seen.contains(word) {
                match pty.read(&mut buf) {
                    Ok(0) | Err(_) => panic!("ended early: {seen:?}"),
                    Ok(n) => seen.push_str(&String::from_utf8_lossy(&buf[..n])),
                }
            }
        };
        read_until("ready");
        assert!(pty.write_all(&vec![b'a'; SIZE]).is_ok());
        read_until(&SIZE.to_string());
    }
}

#[cfg(test)]
mod login_tests {
    use super::login_args;

    #[test]
    fn only_a_plain_shell_on_a_mac_becomes_a_login_shell() {
        let run = ["-c".to_string(), "ls".to_string()];
        assert_eq!(login_args("/bin/zsh", &[], true), ["-l"]);
        assert_eq!(login_args("/opt/homebrew/bin/fish", &[], true), ["-l"]);
        assert!(login_args("/bin/zsh", &[], false).is_empty());
        assert!(login_args("/usr/bin/top", &[], true).is_empty());
        assert_eq!(login_args("/bin/sh", &run, true), run);
    }
}
