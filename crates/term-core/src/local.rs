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
        cmd.args(&config.args);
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
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| Error::Pty(e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| Error::Pty(e.to_string()))?;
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
