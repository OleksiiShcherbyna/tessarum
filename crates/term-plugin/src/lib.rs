//! Sandboxed plugins: small WebAssembly programs that add commands to Tessarum.
//!
//! A plugin has no rights by default. It runs without file, network or process access (the host
//! offers only the few functions below), with a limit on memory and on how much it may compute per
//! call. What it may do to the outside world is declared in its manifest, and takes effect only
//! for the permissions the user has granted.
//!
//! The plugin interface (WebAssembly module, import module `tessarum`):
//!
//! - it exports `memory`, `alloc(len) -> ptr`, `init()` and `on_command(ptr, len)`;
//! - it may import `register_command(id_ptr, id_len, title_ptr, title_len)` (during `init`),
//!   `log(ptr, len)`, `send_text(ptr, len) -> i32` (needs `terminal.write`) and
//!   `notify(ptr, len) -> i32` (needs `notify`). The two return 0 when done and -1 when refused.
#![cfg_attr(test, allow(clippy::expect_used))]

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;
use wasmtime::{
    Caller, Config, Engine, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
};

/// Every permission a plugin can ask for.
pub const PERMISSIONS: [&str; 2] = ["terminal.write", "notify"];

const MAX_TEXT: usize = 64 * 1024;
const MAX_COMMANDS: usize = 64;
/// Texts and messages one call may leave behind: each can be `MAX_TEXT` long.
const MAX_EFFECTS: usize = 64;
const MEMORY_LIMIT: usize = 16 * 1024 * 1024;
/// Work allowed per call into the plugin, in wasmtime fuel (roughly one unit per instruction).
const FUEL_PER_CALL: u64 = 20_000_000;

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The manifest is missing or wrong.
    #[error("plugin manifest: {0}")]
    Manifest(String),
    /// The plugin file could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file.
        path: String,
        /// What happened.
        source: std::io::Error,
    },
    /// The WebAssembly is invalid, or lacks what a plugin must export.
    #[error("plugin `{id}`: {reason}")]
    Invalid {
        /// The plugin.
        id: String,
        /// What is wrong.
        reason: String,
    },
    /// The plugin crashed, ran out of its allowance or broke a rule.
    #[error("plugin `{id}` stopped: {reason}")]
    Trap {
        /// The plugin.
        id: String,
        /// What happened.
        reason: String,
    },
    /// No such command in this plugin.
    #[error("plugin `{id}` has no command `{command}`")]
    NoCommand {
        /// The plugin.
        id: String,
        /// The command.
        command: String,
    },
}

/// Result alias.
pub type Result<T> = std::result::Result<T, Error>;

/// `plugin.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Lowercase id: letters, digits, `-` and `_`.
    pub id: String,
    /// Shown to the user.
    pub name: String,
    /// Version text.
    pub version: String,
    /// The WebAssembly file, next to the manifest.
    #[serde(default = "default_entry")]
    pub entry: String,
    /// What the plugin asks to be allowed to do.
    #[serde(default)]
    pub permissions: Vec<String>,
}

fn default_entry() -> String {
    "plugin.wasm".into()
}

fn valid_id(s: &str, extra: &[char]) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars().all(|c| {
            c.is_ascii_lowercase()
                || c.is_ascii_digit()
                || c == '-'
                || c == '_'
                || extra.contains(&c)
        })
}

impl Manifest {
    /// Parses and checks a manifest.
    pub fn parse(text: &str) -> Result<Manifest> {
        let m: Manifest =
            toml::from_str(text).map_err(|e| Error::Manifest(e.message().to_string()))?;
        if !valid_id(&m.id, &[]) {
            return Err(Error::Manifest(format!(
                "`{}` is not a valid id (lowercase letters, digits, - and _)",
                m.id
            )));
        }
        if m.entry.contains(['/', '\\']) || m.entry.starts_with('.') {
            return Err(Error::Manifest(
                "`entry` must be a file name next to the manifest".into(),
            ));
        }
        for p in &m.permissions {
            if !PERMISSIONS.contains(&p.as_str()) {
                return Err(Error::Manifest(format!(
                    "unknown permission `{p}` (known: {})",
                    PERMISSIONS.join(", ")
                )));
            }
        }
        Ok(m)
    }
}

/// A command a plugin registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Id inside the plugin.
    pub id: String,
    /// Shown to the user.
    pub title: String,
}

/// What a plugin asked the application to do during a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Type this text into the active terminal.
    SendText(String),
    /// Show a message.
    Notify(String),
    /// A line for the log.
    Log(String),
}

struct Data {
    id: String,
    granted: BTreeSet<String>,
    commands: Vec<Command>,
    effects: Vec<Effect>,
    limits: StoreLimits,
}

fn read_text(caller: &mut Caller<'_, Data>, ptr: i32, len: i32) -> Option<String> {
    let (ptr, len) = (usize::try_from(ptr).ok()?, usize::try_from(len).ok()?);
    if len > MAX_TEXT {
        return None;
    }
    let mem = caller.get_export("memory")?.into_memory()?;
    let bytes = mem.data(&*caller).get(ptr..ptr.checked_add(len)?)?;
    String::from_utf8(bytes.to_vec()).ok()
}

fn add_host_functions(linker: &mut Linker<Data>) -> wasmtime::Result<()> {
    linker.func_wrap(
        "tessarum",
        "log",
        |mut c: Caller<'_, Data>, ptr: i32, len: i32| {
            if let Some(t) = read_text(&mut c, ptr, len)
                && c.data().effects.len() < MAX_EFFECTS
            {
                c.data_mut().effects.push(Effect::Log(t));
            }
        },
    )?;
    linker.func_wrap(
        "tessarum",
        "register_command",
        |mut c: Caller<'_, Data>, ip: i32, il: i32, tp: i32, tl: i32| {
            let (Some(id), Some(title)) = (read_text(&mut c, ip, il), read_text(&mut c, tp, tl))
            else {
                return;
            };
            let d = c.data_mut();
            if valid_id(&id, &['.'])
                && !title.is_empty()
                && d.commands.len() < MAX_COMMANDS
                && !d.commands.iter().any(|x| x.id == id)
            {
                d.commands.push(Command { id, title });
            }
        },
    )?;
    linker.func_wrap(
        "tessarum",
        "send_text",
        |mut c: Caller<'_, Data>, ptr: i32, len: i32| -> i32 {
            if !c.data().granted.contains("terminal.write") {
                return -1;
            }
            match read_text(&mut c, ptr, len) {
                Some(t) if c.data().effects.len() < MAX_EFFECTS => {
                    c.data_mut().effects.push(Effect::SendText(t));
                    0
                }
                _ => -1,
            }
        },
    )?;
    linker.func_wrap(
        "tessarum",
        "notify",
        |mut c: Caller<'_, Data>, ptr: i32, len: i32| -> i32 {
            if !c.data().granted.contains("notify") {
                return -1;
            }
            match read_text(&mut c, ptr, len) {
                Some(t) if c.data().effects.len() < MAX_EFFECTS => {
                    c.data_mut().effects.push(Effect::Notify(t));
                    0
                }
                _ => -1,
            }
        },
    )?;
    Ok(())
}

/// A loaded plugin.
pub struct Plugin {
    manifest: Manifest,
    store: Store<Data>,
    instance: Instance,
}

fn engine() -> Result<Engine> {
    let mut config = Config::new();
    config.consume_fuel(true);
    Engine::new(&config).map_err(|e| Error::Manifest(e.to_string()))
}

impl Plugin {
    /// Loads a plugin folder holding `plugin.toml` and its WebAssembly file. `granted` lists the
    /// permissions the user has allowed; asking for more in the manifest is fine, they are just
    /// refused at call time.
    pub fn load(dir: &Path, granted: &[String]) -> Result<Plugin> {
        let read = |p: std::path::PathBuf| {
            std::fs::read(&p).map_err(|source| Error::Io {
                path: p.display().to_string(),
                source,
            })
        };
        let manifest = Manifest::parse(&String::from_utf8_lossy(&read(dir.join("plugin.toml"))?))?;
        let wasm = read(dir.join(&manifest.entry))?;
        Plugin::from_bytes(manifest, &wasm, granted)
    }

    /// Loads a plugin from memory (binary WebAssembly).
    pub fn from_bytes(manifest: Manifest, wasm: &[u8], granted: &[String]) -> Result<Plugin> {
        let id = manifest.id.clone();
        let invalid = |reason: String| Error::Invalid {
            id: id.clone(),
            reason,
        };
        let engine = engine()?;
        let module = Module::new(&engine, wasm).map_err(|e| invalid(e.to_string()))?;
        let granted: BTreeSet<String> = granted
            .iter()
            .filter(|g| manifest.permissions.contains(g))
            .cloned()
            .collect();
        let mut store = Store::new(
            &engine,
            Data {
                id: id.clone(),
                granted,
                commands: Vec::new(),
                effects: Vec::new(),
                limits: StoreLimitsBuilder::new()
                    .memory_size(MEMORY_LIMIT)
                    .instances(1)
                    .tables(10_000)
                    .build(),
            },
        );
        store.limiter(|d| &mut d.limits);
        let mut linker = Linker::new(&engine);
        add_host_functions(&mut linker).map_err(|e| invalid(e.to_string()))?;
        store
            .set_fuel(FUEL_PER_CALL)
            .map_err(|e| invalid(e.to_string()))?;
        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|e| invalid(format!("cannot start: {e}")))?;
        for export in ["memory", "alloc", "on_command"] {
            if instance.get_export(&mut store, export).is_none() {
                return Err(invalid(format!("it does not export `{export}`")));
            }
        }
        let mut plugin = Plugin {
            manifest,
            store,
            instance,
        };
        if let Ok(init) = plugin
            .instance
            .get_typed_func::<(), ()>(&mut plugin.store, "init")
        {
            plugin
                .store
                .set_fuel(FUEL_PER_CALL)
                .map_err(|e| plugin.trap(e))?;
            init.call(&mut plugin.store, ())
                .map_err(|e| plugin.trap(e))?;
        }
        Ok(plugin)
    }

    fn trap(&self, e: impl std::fmt::Display) -> Error {
        Error::Trap {
            id: self.manifest.id.clone(),
            reason: e.to_string().lines().next().unwrap_or("").to_string(),
        }
    }

    /// The manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The permissions in force (asked for and granted).
    pub fn granted(&self) -> Vec<&str> {
        self.store
            .data()
            .granted
            .iter()
            .map(String::as_str)
            .collect()
    }

    /// The commands the plugin registered.
    pub fn commands(&self) -> &[Command] {
        &self.store.data().commands
    }

    /// Runs a command. Returns what the plugin asked the application to do. A plugin that crashes
    /// or computes too long gets an error; the application keeps running.
    pub fn invoke(&mut self, command: &str) -> Result<Vec<Effect>> {
        if !self.store.data().commands.iter().any(|c| c.id == command) {
            return Err(Error::NoCommand {
                id: self.manifest.id.clone(),
                command: command.to_string(),
            });
        }
        let id = self.store.data().id.clone();
        let alloc = self
            .instance
            .get_typed_func::<i32, i32>(&mut self.store, "alloc")
            .map_err(|e| self.trap(e))?;
        let on_command = self
            .instance
            .get_typed_func::<(i32, i32), ()>(&mut self.store, "on_command")
            .map_err(|e| self.trap(e))?;
        self.store
            .set_fuel(FUEL_PER_CALL)
            .map_err(|e| self.trap(e))?;
        let len = i32::try_from(command.len()).map_err(|_| self.trap("command too long"))?;
        let ptr = alloc.call(&mut self.store, len).map_err(|e| self.trap(e))?;
        let memory = self
            .instance
            .get_memory(&mut self.store, "memory")
            .ok_or_else(|| Error::Invalid {
                id: id.clone(),
                reason: "no memory".into(),
            })?;
        let start = usize::try_from(ptr).map_err(|_| self.trap("alloc returned a bad pointer"))?;
        memory
            .write(&mut self.store, start, command.as_bytes())
            .map_err(|_| self.trap("alloc returned memory outside the plugin"))?;
        on_command
            .call(&mut self.store, (ptr, len))
            .map_err(|e| self.trap(e))?;
        Ok(std::mem::take(&mut self.store.data_mut().effects))
    }
}

/// Finds every plugin folder under `root` (each holds a `plugin.toml`) and loads it. Plugins that
/// fail to load are reported, not fatal. `granted_for` gives the permissions allowed per id.
pub fn load_all(
    root: &Path,
    granted_for: impl Fn(&str) -> Vec<String>,
) -> (Vec<Plugin>, Vec<String>) {
    let mut plugins = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return (plugins, problems);
    };
    let mut dirs: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("plugin.toml").is_file())
        .collect();
    dirs.sort();
    for dir in dirs {
        let id_guess = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let manifest_id = std::fs::read_to_string(dir.join("plugin.toml"))
            .ok()
            .and_then(|t| Manifest::parse(&t).ok())
            .map_or(id_guess, |m| m.id);
        match Plugin::load(&dir, &granted_for(&manifest_id)) {
            Ok(p) => plugins.push(p),
            Err(e) => problems.push(format!("{}: {e}", dir.display())),
        }
    }
    (plugins, problems)
}

#[cfg(test)]
mod tests;
