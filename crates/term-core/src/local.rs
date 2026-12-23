//! The local shell: a program on a pseudo-terminal, offered as a [`Transport`] and as the
//! built-in `local` module.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use term_api::{Module, OpenRequest, ProfileKind, Registry, Transport};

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

type Streams = (Box<dyn Read + Send>, Box<dyn Write + Send>);

/// The two directions of the master side.
#[cfg(not(unix))]
fn streams(master: &dyn MasterPty) -> Result<Streams> {
    let pty = |e: &dyn std::fmt::Display| Error::Pty(e.to_string());
    let reader = master.try_clone_reader().map_err(|e| pty(&e))?;
    let writer = master.take_writer().map_err(|e| pty(&e))?;
    Ok((reader, writer))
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
    // Both directions share the flag, so the writer has to be able to wait as well.
    reader.set_non_blocking(true).map_err(|e| pty(&e))?;
    let reader = reader.as_file().map_err(|e| pty(&e))?;
    Ok((
        Box::new(eager::Reader(reader)),
        Box::new(eager::Writer {
            inner: writer,
            waiter,
        }),
    ))
}

/// Non-blocking input and output on the master side of a PTY.
///
/// macOS hands over about 1 KB per read. A reader that sleeps each time it has caught up spends
/// more time being woken than copying, which holds a flood of output to about three quarters of
/// what the pseudo-terminal can carry. So the reader asks again for a few microseconds before it
/// goes to sleep; an idle terminal costs nothing.
#[cfg(unix)]
mod eager {
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::time::{Duration, Instant};

    use rustix::event::{PollFd, PollFlags, poll};

    /// How long the reader goes on asking before it sleeps.
    const LINGER: Duration = Duration::from_micros(10);

    /// Sleeps until the descriptor is ready for `events`, or the far side is gone. The real
    /// `poll`: `select`, which some libraries use in its place on macOS, stops at descriptor 1024.
    fn wait(fd: &File, events: PollFlags) -> io::Result<()> {
        match poll(&mut [PollFd::new(fd, events)], None) {
            // A signal ends the sleep early; the caller asks again anyway.
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub struct Reader(pub File);

    impl Read for Reader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut since = None;
            loop {
                match self.0.read(buf) {
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        if since.get_or_insert_with(Instant::now).elapsed() >= LINGER {
                            wait(&self.0, PollFlags::IN)?;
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
                            match self.0.read(&mut buf[n..]) {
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
    }

    impl Write for Writer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            loop {
                match self.inner.write(buf) {
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        wait(&self.waiter, PollFlags::OUT)?;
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

/// A program running on a local PTY.
pub struct LocalPty {
    reader: Mutex<Box<dyn Read + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
    pid: Option<u32>,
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
        let (reader, writer) = streams(pair.master.as_ref())?;
        Ok(Self {
            reader: Mutex::new(reader),
            writer: Mutex::new(writer),
            master: Mutex::new(pair.master),
            pid: child.process_id(),
            child: Mutex::new(child),
        })
    }
}

impl Transport for LocalPty {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.lock().map_err(other)?.read(buf)
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        let mut w = self.writer.lock().map_err(other)?;
        w.write_all(data)?;
        w.flush()
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        self.master
            .lock()
            .map_err(other)?
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(other)
    }

    fn close(&self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }

    fn exit_code(&self) -> Option<u32> {
        self.child
            .lock()
            .ok()
            .and_then(|mut c| c.wait().ok())
            .map(|s| s.exit_code())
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
