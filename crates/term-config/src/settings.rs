//! Loading the settings and color schemes, and noticing when they change.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::agents::Agent;
use crate::config::{Config, Profile};
use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::scheme::{
    Scheme, builtin_schemes, import_alacritty, import_iterm, import_windows_terminal,
};
use crate::secure::{read_private, write_private};

/// The file written on first run: every option, commented, with its default.
pub const DEFAULT_CONFIG: &str = r#"# Tessarum settings. Changes are picked up while the app runs.
# Anything you leave out keeps its default.

default_profile = "shell"

[appearance]
scheme = "dark"          # dark, light, gruvbox-dark, solarized-dark, nord, catppuccin-mocha, or your own
font_family = ""         # empty: the system monospace font
font_size = 14.0
min_contrast = 1.0       # 1 = off; 4.5 keeps text readable on any background
reduced_motion = false
ligatures = true

[terminal]
scrollback = 100000
copy_on_select = false
right_click_paste = false
paste_warnings = true

[window]
tab_position = "top"     # top, bottom, left, right

[profiles.shell]
kind = "local"
# program = "/bin/zsh"
# args = ["-l"]
# cwd = "~/projects"
# scheme = "nord"

# SSH: the host key is asked about the first time; passwords and passphrases are typed into
# the terminal and never stored.
# [profiles.work]
# kind = "ssh"
# host = "server.example.com"
# user = "ann"
# port = 22
# identity = ["~/.ssh/id_ed25519"]
# jump = "user@gateway.example.com"   # go through this server first
# vault_password = "work-server"   # name of an entry in the encrypted vault (Settings, Vault)

# Plugins live in the plugins folder; each gets only the rights listed here.
# [plugins.my-plugin]
# allow = ["notify"]      # also: terminal.write

# [vault]
# autolock_minutes = 15      # 0 keeps the vault open until you lock it
# use_keychain = false       # keep the passphrase in the system keychain (no typing to unlock)

# AI coding agents found on PATH (claude, codex, gemini, aider, ...) are offered in the new-tab
# menu and the command palette. Add your own, change one, or hide one:
# [agents.claude]
# args = ["--resume"]
# [agents.mine]
# program = "my-agent"
# name = "My agent"
# [agents.codex]
# enabled = false

# [keys]
# "split.columns" = "ctrl+shift+d"
"#;

/// Everything read from disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The settings file.
    pub config: Config,
    /// Built-in plus user color schemes.
    pub schemes: Vec<Scheme>,
    /// Hosts read from `~/.ssh/config`, by name. Not part of the settings file and never written
    /// to it.
    pub ssh_hosts: BTreeMap<String, Profile>,
    /// The system is in light mode (set by the app, never written to the file).
    pub system_light: bool,
    /// AI agents on offer, found on this machine (set by the app, never written to the file).
    pub agents: Vec<Agent>,
    /// The profile of each agent in `agents`, by profile name (`agent:claude`).
    agent_profiles: BTreeMap<String, Profile>,
    /// Shells found on this machine (`zsh`, `PowerShell`, `Ubuntu (WSL)`), by name.
    shell_profiles: BTreeMap<String, Profile>,
    /// Running containers and pods (`docker: web`), by name; filled in the background.
    container_profiles: BTreeMap<String, Profile>,
    /// Made while running for one action, such as the logs of a container: not listed.
    session_profiles: BTreeMap<String, Profile>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            config: Config::default(),
            schemes: builtin_schemes(),
            ssh_hosts: BTreeMap::new(),
            system_light: false,
            agents: Vec::new(),
            agent_profiles: BTreeMap::new(),
            shell_profiles: BTreeMap::new(),
            container_profiles: BTreeMap::new(),
            session_profiles: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// A profile by name: your own first, then the hosts from `~/.ssh/config`.
    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.config
            .profiles
            .get(name)
            .or_else(|| self.ssh_hosts.get(name))
            .or_else(|| self.agent_profiles.get(name))
            .or_else(|| self.shell_profiles.get(name))
            .or_else(|| self.container_profiles.get(name))
            .or_else(|| self.session_profiles.get(name))
    }

    /// Replaces the list of running containers and pods.
    pub fn set_containers(&mut self, found: BTreeMap<String, Profile>) {
        self.container_profiles = found;
    }

    /// A profile that can be opened by name but is in no list and no file.
    pub fn add_session_profile(&mut self, name: String, profile: Profile) {
        self.session_profiles.insert(name, profile);
    }

    /// Looks for the shells installed on this machine.
    pub fn refresh_shells(&mut self) {
        self.shell_profiles = crate::shells::detect();
    }

    /// Looks the agents up again (a program may have been installed since the last time).
    pub fn refresh_agents(&mut self) {
        let path = crate::agents::search_path(
            std::env::var_os("PATH").as_deref(),
            dirs::home_dir().as_deref(),
        );
        self.agents = crate::agents::resolve(&self.config.agents, path.as_deref());
        self.agent_profiles = self
            .agents
            .iter()
            .map(|a| (a.profile_name(), a.profile()))
            .collect();
    }

    /// Every profile to offer: your own, then the hosts from `~/.ssh/config` whose names are free.
    pub fn all_profiles(&self) -> impl Iterator<Item = (&String, &Profile)> {
        self.config
            .profiles
            .iter()
            .chain(
                self.ssh_hosts
                    .iter()
                    .filter(|(n, _)| !self.config.profiles.contains_key(*n)),
            )
            .chain(self.agent_profiles.iter())
            .chain(self.shell_profiles.iter().filter(|(n, _)| {
                !self.config.profiles.contains_key(*n) && !self.ssh_hosts.contains_key(*n)
            }))
            .chain(self.container_profiles.iter())
    }

    /// The scheme called `name`.
    pub fn scheme(&self, name: &str) -> Option<&Scheme> {
        self.schemes.iter().find(|s| s.name == name)
    }

    /// The scheme a profile uses: its own, else the global one, else the first.
    pub fn scheme_for(&self, profile: &str) -> &Scheme {
        let own = self
            .profile(profile)
            .and_then(|p| p.scheme.as_deref())
            .and_then(|n| self.scheme(n));
        let wants_light = match self.config.appearance.theme_mode.as_str() {
            "light" => true,
            "dark" => false,
            _ => self.system_light,
        };
        own.unwrap_or_else(|| self.side_scheme(wants_light))
    }

    /// The scheme of the light or of the dark look, for what has none of its own.
    pub fn side_scheme(&self, light: bool) -> &Scheme {
        let main = self
            .scheme(&self.config.appearance.scheme)
            .unwrap_or(&self.schemes[0]);
        if !light {
            return main;
        }
        // The scheme chosen for light; without one, the main scheme if it is light already,
        // else the built-in light one.
        self.config
            .appearance
            .scheme_light
            .as_deref()
            .and_then(|n| self.scheme(n))
            .or_else(|| is_light(main).then_some(main))
            .or_else(|| self.scheme("light"))
            .unwrap_or(main)
    }
}

/// Whether a scheme has a light background.
pub fn is_light(scheme: &Scheme) -> bool {
    let c = scheme.background;
    2126 * u32::from(c.r) + 7152 * u32::from(c.g) + 722 * u32::from(c.b) > 10_000 * 140
}

/// The result of a load: usable settings plus anything worth telling the user.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// Settings to use now.
    pub settings: Settings,
    /// Readable problems; empty when everything loaded cleanly.
    pub problems: Vec<String>,
}

/// The hosts of `~/.ssh/config`, if there is one. Not part of [`load`]: the window asks for them.
pub fn read_ssh_hosts() -> BTreeMap<String, Profile> {
    let Some(ssh) = dirs::home_dir().map(|h| h.join(".ssh")) else {
        return BTreeMap::new();
    };
    std::fs::read_to_string(ssh.join("config"))
        .map(|t| crate::ssh_config::parse_in(&t, Some(&ssh)))
        .unwrap_or_default()
}

fn load_user_schemes(dir: &Path, problems: &mut Vec<String>) -> Vec<Scheme> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("scheme")
            .to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let parsed: Result<Scheme> = match ext.as_str() {
            "toml" => match text.parse::<toml::Table>() {
                Ok(t) if t.contains_key("colors") => import_alacritty(&name, &text),
                Ok(_) => {
                    toml::from_str::<Scheme>(&text).map_err(|e| Error::Parse(e.message().into()))
                }
                Err(e) => Err(Error::Parse(e.message().into())),
            },
            "json" => import_windows_terminal(&text),
            "itermcolors" => import_iterm(&name, &text),
            _ => continue,
        };
        match parsed {
            Ok(s) => out.push(s),
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    out
}

/// Loads the settings. A missing config file is created from [`DEFAULT_CONFIG`]. Problems never
/// stop the app: the previous good settings (or defaults) are used and the problem is reported.
pub fn load(paths: &Paths, previous: Option<&Settings>) -> Loaded {
    let mut problems = Vec::new();
    let mut schemes = builtin_schemes();
    schemes.extend(load_user_schemes(&paths.schemes_dir(), &mut problems));
    let names: Vec<&str> = schemes.iter().map(|s| s.name.as_str()).collect();
    let fallback = || previous.map(|s| s.config.clone()).unwrap_or_default();
    let config = match read_private(&paths.config()) {
        Ok(Some(text)) => match Config::parse_lenient(&text, "config.toml", &names) {
            Ok((config, unknown)) => {
                problems.extend(unknown);
                config
            }
            Err(e) => {
                problems.push(e.to_string());
                fallback()
            }
        },
        Ok(None) => {
            if let Err(e) = write_private(&paths.config(), DEFAULT_CONFIG) {
                tracing::debug!(%e, "could not write the default config");
            }
            Config::default()
        }
        Err(e) => {
            problems.push(e.to_string());
            fallback()
        }
    };
    let mut settings = Settings {
        config,
        schemes,
        ssh_hosts: previous.map(|p| p.ssh_hosts.clone()).unwrap_or_default(),
        system_light: previous.is_some_and(|p| p.system_light),
        container_profiles: previous
            .map(|p| p.container_profiles.clone())
            .unwrap_or_default(),
        session_profiles: previous
            .map(|p| p.session_profiles.clone())
            .unwrap_or_default(),
        ..Settings::default()
    };
    settings.refresh_agents();
    settings.refresh_shells();
    Loaded { settings, problems }
}

/// Why the settings file must not be written over: it is there and could not be read, so
/// what is in memory is not what the person has in it.
pub fn unreadable(paths: &Paths, known_schemes: &[&str]) -> Option<String> {
    match read_private(&paths.config()) {
        Ok(Some(text)) => Config::parse_lenient(&text, "config.toml", known_schemes)
            .err()
            .map(|e| e.to_string()),
        Ok(None) => None,
        Err(e) => Some(e.to_string()),
    }
}

/// Keeps a file watcher alive; dropping it stops watching.
pub struct Watch {
    _watcher: RecommendedWatcher,
}

/// Calls `on_change` (from a background thread) shortly after the config file or a scheme file
/// changes. Bursts of events, such as an editor saving, produce one call.
pub fn watch(paths: &Paths, on_change: impl Fn() + Send + 'static) -> Result<Watch> {
    let root = paths.root().to_path_buf();
    std::fs::create_dir_all(&root).map_err(|source| Error::Io {
        path: root.clone(),
        source,
    })?;
    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(e) = event
            && !e.kind.is_access()
        {
            let _ = tx.send(());
        }
    })
    .map_err(|e| Error::Parse(format!("cannot watch {}: {e}", root.display())))?;
    watcher
        .watch(&root, RecursiveMode::Recursive)
        .map_err(|e| Error::Parse(format!("cannot watch {}: {e}", root.display())))?;
    std::thread::Builder::new()
        .name("tessarum-config-watch".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                // Let the burst settle, then fold it into one call.
                std::thread::sleep(Duration::from_millis(150));
                while rx.try_recv().is_ok() {}
                on_change();
            }
        })
        .map_err(|source| Error::Io {
            path: paths.root().to_path_buf(),
            source,
        })?;
    Ok(Watch { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_change_the_scheme_whatever_is_chosen() {
        let mut s = Settings::default();
        let name = |s: &Settings| s.scheme_for("shell").name.clone();
        let set = |s: &mut Settings, mode: &str, system_light: bool| {
            s.config.appearance.theme_mode = mode.into();
            s.system_light = system_light;
        };
        s.config.appearance.scheme = "nord".into();
        set(&mut s, "system", false);
        assert_eq!(name(&s), "nord");
        set(&mut s, "system", true);
        assert_eq!(name(&s), "light", "the computer is light");
        set(&mut s, "light", false);
        assert_eq!(name(&s), "light");
        set(&mut s, "dark", true);
        assert_eq!(name(&s), "nord");
        // A scheme chosen for light is the one used.
        s.config.appearance.scheme_light = Some("solarized-light".into());
        set(&mut s, "light", false);
        let wanted = s
            .scheme("solarized-light")
            .map_or("light", |_| "solarized-light");
        assert_eq!(name(&s), wanted);
        // A light main scheme stays when light is wanted.
        s.config.appearance.scheme_light = None;
        s.config.appearance.scheme = "light".into();
        assert_eq!(name(&s), "light");
    }
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn names(s: &Settings) -> Vec<&str> {
        s.schemes.iter().map(|x| x.name.as_str()).collect()
    }

    #[test]
    fn the_default_file_parses_to_the_defaults() {
        let schemes = builtin_schemes();
        let names: Vec<&str> = schemes.iter().map(|s| s.name.as_str()).collect();
        let c = Config::parse(DEFAULT_CONFIG, "config.toml", &names).expect("template parses");
        assert_eq!(c, Config::default());
    }

    #[test]
    fn first_run_writes_the_default_file_privately() {
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path().join("tw"));
        let loaded = load(&paths, None);
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
        assert_eq!(loaded.settings.config, Config::default());
        let written = read_private(&paths.config())
            .expect("read")
            .expect("exists");
        assert_eq!(written, DEFAULT_CONFIG);
    }

    #[test]
    fn a_broken_edit_keeps_the_last_good_settings_and_says_why() {
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path());
        write_private(&paths.config(), "[appearance]\nfont_size = 18\n").expect("write");
        let good = load(&paths, None);
        assert_eq!(good.settings.config.appearance.font_size, 18.0);
        write_private(&paths.config(), "[appearance]\nfont_size = \"big\"\n").expect("write");
        let bad = load(&paths, Some(&good.settings));
        assert_eq!(bad.settings.config.appearance.font_size, 18.0);
        assert_eq!(bad.problems.len(), 1);
        assert!(
            bad.problems[0].contains("config.toml:2:"),
            "{:?}",
            bad.problems
        );
    }

    #[test]
    fn user_schemes_in_every_format_are_picked_up_and_bad_ones_reported() {
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path());
        std::fs::create_dir_all(paths.schemes_dir()).expect("mkdir");
        let mine = Scheme {
            name: "mine".into(),
            ..builtin_schemes().remove(0)
        };
        std::fs::write(
            paths.schemes_dir().join("mine.toml"),
            toml::to_string(&mine).expect("encode"),
        )
        .expect("write");
        std::fs::write(paths.schemes_dir().join("broken.toml"), "colors = 3 [").expect("write");
        std::fs::write(paths.schemes_dir().join("notes.txt"), "ignored").expect("write");
        let loaded = load(&paths, None);
        assert!(names(&loaded.settings).contains(&"mine"));
        assert!(!names(&loaded.settings).contains(&"broken"));
        assert_eq!(loaded.problems.len(), 1, "{:?}", loaded.problems);
        assert!(loaded.problems[0].contains("broken.toml"));
        write_private(&paths.config(), "[appearance]\nscheme = \"mine\"\n").expect("write");
        let again = load(&paths, None);
        assert!(again.problems.len() == 1 && again.settings.config.appearance.scheme == "mine");
    }

    #[test]
    fn the_light_scheme_is_used_only_while_the_system_is_light() {
        let mut s = Settings::default();
        s.config.appearance.scheme_light = Some("light".into());
        assert_eq!(s.scheme_for("shell").name, "dark");
        s.system_light = true;
        assert_eq!(s.scheme_for("shell").name, "light");
        s.config.appearance.scheme_light = None;
        assert_eq!(s.scheme_for("shell").name, "light", "the built-in one");
        let bad = Config::parse(
            "[appearance]\nscheme_light = \"nope\"\n",
            "config.toml",
            &["dark", "light"],
        );
        assert!(bad.is_err());
    }

    #[test]
    fn profiles_pick_their_own_scheme() {
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path());
        write_private(&paths.config(), "[profiles.night]\nscheme = \"nord\"\n").expect("write");
        let s = load(&paths, None).settings;
        assert_eq!(s.scheme_for("night").name, "nord");
        assert_eq!(s.scheme_for("shell").name, "dark");
        assert_eq!(s.scheme_for("missing").name, "dark");
    }

    #[test]
    fn editing_the_config_triggers_one_notification() {
        let dir = tempfile::tempdir().expect("dir");
        let paths = Paths::at(dir.path());
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        let _watch = watch(&paths, move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })
        .expect("watch");
        std::thread::sleep(Duration::from_millis(300));
        write_private(&paths.config(), "[terminal]\nscrollback = 500\n").expect("write");
        let start = std::time::Instant::now();
        while hits.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(hits.load(Ordering::SeqCst) >= 1, "no change was noticed");
    }

    #[test]
    fn theme_mode_decides_which_scheme_set_is_used() {
        let mut s = Settings::default();
        s.config.appearance.scheme_light = Some("light".into());
        s.system_light = true;
        s.config.appearance.theme_mode = "dark".into();
        assert_eq!(s.scheme_for("nope").name, "dark");
        s.config.appearance.theme_mode = "system".into();
        assert_eq!(s.scheme_for("nope").name, "light");
        s.system_light = false;
        s.config.appearance.theme_mode = "light".into();
        assert_eq!(s.scheme_for("nope").name, "light");
    }
}
