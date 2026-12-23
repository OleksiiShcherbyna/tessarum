//! Modules and the registry they fill in.

use std::collections::BTreeMap;
use std::sync::Arc;

use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::transport::Transport;

/// A command that shows up in the command palette and can be bound to a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    /// Stable id, `module.action`, for example `ssh.reconnect`.
    pub id: String,
    /// Shown to the user.
    pub title: String,
}

/// What the window asks a profile kind to open.
#[derive(Clone)]
pub struct OpenRequest {
    /// The profile's settings, as written in the config file.
    pub settings: toml::Table,
    /// Terminal columns.
    pub cols: u16,
    /// Terminal rows.
    pub rows: u16,
    /// Secrets the window took from the vault for this connection, by role (`password`,
    /// `passphrase`). Never part of the settings and never printed.
    pub secrets: BTreeMap<String, Zeroizing<String>>,
    /// Secrets that are asked for only if the connection needs them, by the same roles.
    pub later: BTreeMap<String, Fetch>,
}

/// Gets a secret from somewhere that takes a while, such as a password manager. It blocks, so
/// it is run on a thread of its own.
pub type Fetch =
    std::sync::Arc<dyn Fn() -> std::result::Result<Zeroizing<String>, String> + Send + Sync>;

impl std::fmt::Debug for OpenRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenRequest")
            .field("settings", &self.settings)
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .field("secrets", &self.secrets.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl OpenRequest {
    /// A string setting, if present.
    pub fn str(&self, key: &str) -> Result<Option<&str>> {
        match self.settings.get(key) {
            None => Ok(None),
            Some(toml::Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(Error::Setting {
                key: key.into(),
                reason: "expected text".into(),
            }),
        }
    }
}

type OpenFn = dyn Fn(&OpenRequest) -> Result<Arc<dyn Transport>> + Send + Sync;

/// A kind of connection a module can open: `local`, `ssh`, `serial`, ...
pub struct ProfileKind {
    /// Stable id used in profiles.
    pub id: String,
    /// Shown in the "new tab" menu.
    pub title: String,
    open: Box<OpenFn>,
}

impl ProfileKind {
    /// Describes a kind and how to open it.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        open: impl Fn(&OpenRequest) -> Result<Arc<dyn Transport>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            open: Box::new(open),
        }
    }
}

impl std::fmt::Debug for ProfileKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfileKind")
            .field("id", &self.id)
            .field("title", &self.title)
            .finish()
    }
}

/// A unit of functionality: the local shell, SSH, serial, the vault, a plugin host.
pub trait Module: Send + Sync {
    /// Stable id, lowercase.
    fn id(&self) -> &'static str;
    /// Human name.
    fn title(&self) -> &'static str;
    /// Adds what this module offers. Called once at start.
    fn register(&self, registry: &mut Registry) -> Result<()>;
}

/// Everything the loaded modules offer. The window reads it; modules write it at start.
#[derive(Debug, Default)]
pub struct Registry {
    modules: Vec<(&'static str, &'static str)>,
    kinds: BTreeMap<String, ProfileKind>,
    commands: BTreeMap<String, CommandSpec>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads a module: records it and lets it register its parts.
    pub fn load(&mut self, module: &dyn Module) -> Result<()> {
        if self.modules.iter().any(|(id, _)| *id == module.id()) {
            return Err(Error::DuplicateModule(module.id().into()));
        }
        self.modules.push((module.id(), module.title()));
        module.register(self)
    }

    /// Adds a kind of connection.
    pub fn add_kind(&mut self, kind: ProfileKind) -> Result<()> {
        if self.kinds.contains_key(&kind.id) {
            return Err(Error::DuplicateKind(kind.id));
        }
        self.kinds.insert(kind.id.clone(), kind);
        Ok(())
    }

    /// Adds a command.
    pub fn add_command(&mut self, id: impl Into<String>, title: impl Into<String>) -> Result<()> {
        let id = id.into();
        if self.commands.contains_key(&id) {
            return Err(Error::DuplicateCommand(id));
        }
        self.commands.insert(
            id.clone(),
            CommandSpec {
                id,
                title: title.into(),
            },
        );
        Ok(())
    }

    /// Loaded modules as `(id, title)`.
    pub fn modules(&self) -> &[(&'static str, &'static str)] {
        &self.modules
    }

    /// The registered connection kinds, ordered by id.
    pub fn kinds(&self) -> impl Iterator<Item = &ProfileKind> {
        self.kinds.values()
    }

    /// The registered commands, ordered by id.
    pub fn commands(&self) -> impl Iterator<Item = &CommandSpec> {
        self.commands.values()
    }

    /// Opens a connection of the given kind.
    pub fn open(&self, kind: &str, request: &OpenRequest) -> Result<Arc<dyn Transport>> {
        let k = self
            .kinds
            .get(kind)
            .ok_or_else(|| Error::UnknownKind(kind.into()))?;
        (k.open)(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Echo(Mutex<Vec<u8>>);

    impl Transport for Echo {
        fn read(&self, _: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
        fn write_all(&self, d: &[u8]) -> io::Result<()> {
            self.0.lock().expect("lock").extend_from_slice(d);
            Ok(())
        }
        fn resize(&self, _: u16, _: u16) -> io::Result<()> {
            Ok(())
        }
        fn close(&self) {}
    }

    struct Demo;
    impl Module for Demo {
        fn id(&self) -> &'static str {
            "demo"
        }
        fn title(&self) -> &'static str {
            "Demo"
        }
        fn register(&self, r: &mut Registry) -> Result<()> {
            r.add_kind(ProfileKind::new("demo", "Demo", |req| {
                match req.str("fail")? {
                    Some(why) => Err(Error::Open {
                        kind: "demo".into(),
                        reason: why.into(),
                    }),
                    None => Ok(Arc::new(Echo::default())),
                }
            }))?;
            r.add_command("demo.hello", "Say hello")
        }
    }

    fn request(toml: &str) -> OpenRequest {
        OpenRequest {
            settings: toml.parse().expect("toml"),
            cols: 80,
            rows: 24,
            secrets: Default::default(),
            later: Default::default(),
        }
    }

    #[test]
    fn a_module_registers_and_opens_its_kind() {
        let mut r = Registry::new();
        r.load(&Demo).expect("load");
        assert_eq!(r.modules(), &[("demo", "Demo")]);
        assert_eq!(
            r.commands().next().map(|c| c.id.as_str()),
            Some("demo.hello")
        );
        assert_eq!(
            r.kinds().map(|k| k.title.as_str()).collect::<Vec<_>>(),
            ["Demo"]
        );
        let t = r.open("demo", &request("")).expect("open");
        t.write_all(b"hi").expect("write");
    }

    #[test]
    fn duplicates_and_unknown_kinds_are_errors() {
        let mut r = Registry::new();
        r.load(&Demo).expect("load");
        assert_eq!(r.load(&Demo), Err(Error::DuplicateModule("demo".into())));
        assert!(matches!(
            r.add_command("demo.hello", "again"),
            Err(Error::DuplicateCommand(_))
        ));
        assert!(matches!(
            r.open("nope", &request("")),
            Err(Error::UnknownKind(_))
        ));
    }

    #[test]
    fn settings_are_checked_and_errors_are_typed() {
        let mut r = Registry::new();
        r.load(&Demo).expect("load");
        assert!(matches!(
            r.open("demo", &request("fail = \"no route\"")),
            Err(Error::Open { reason, .. }) if reason == "no route"
        ));
        assert!(matches!(
            r.open("demo", &request("fail = 3")),
            Err(Error::Setting { .. })
        ));
    }
}
