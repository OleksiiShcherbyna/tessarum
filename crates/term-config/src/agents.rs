//! AI coding agents: command line programs you talk to in a terminal tab.
//!
//! A few well-known agents are built in. They are offered only when their program is found on
//! `PATH`. Your own `[agents.<id>]` entries add agents, change a built-in one, or hide it with
//! `enabled = false`. Every agent opens as an ordinary local tab, so nothing here has special
//! rights: it runs with your account like any program you would start by hand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Profile;

/// Prefix of the profile name an agent is opened under (`agent:claude`).
pub const PROFILE_PREFIX: &str = "agent:";

/// A service that sells model access and is paid for with an API key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    /// Stable id (`anthropic`).
    pub id: &'static str,
    /// Shown name.
    pub name: &'static str,
    /// Environment variable the agents read the key from.
    pub key_env: &'static str,
    /// Environment variable the agents read the server address from.
    pub base_env: &'static str,
    /// Where the real service is.
    pub upstream_host: &'static str,
    /// Prefix of the address handed to an agent on a remote host (`/v1` for OpenAI clients).
    pub base_path: &'static str,
    /// How the key is presented to the service.
    pub header: KeyHeader,
}

/// How a provider wants the key sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyHeader {
    /// `x-api-key: <key>`.
    XApiKey,
    /// `authorization: Bearer <key>`.
    Bearer,
    /// `x-goog-api-key: <key>`.
    XGoogApiKey,
}

/// The providers Tessarum knows how to pay for.
pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "anthropic",
        name: "Anthropic (Claude)",
        key_env: "ANTHROPIC_API_KEY",
        base_env: "ANTHROPIC_BASE_URL",
        upstream_host: "api.anthropic.com",
        base_path: "",
        header: KeyHeader::XApiKey,
    },
    Provider {
        id: "openai",
        name: "OpenAI (ChatGPT, Codex)",
        key_env: "OPENAI_API_KEY",
        base_env: "OPENAI_BASE_URL",
        upstream_host: "api.openai.com",
        base_path: "/v1",
        header: KeyHeader::Bearer,
    },
    Provider {
        id: "gemini",
        name: "Google (Gemini)",
        key_env: "GEMINI_API_KEY",
        base_env: "GOOGLE_GEMINI_BASE_URL",
        upstream_host: "generativelanguage.googleapis.com",
        base_path: "",
        header: KeyHeader::XGoogApiKey,
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter (many models, some free)",
        key_env: "OPENROUTER_API_KEY",
        base_env: "OPENROUTER_BASE_URL",
        upstream_host: "openrouter.ai",
        base_path: "/api/v1",
        header: KeyHeader::Bearer,
    },
];

/// The provider with this id.
pub fn provider(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

/// Name of the vault entry that holds a provider's key.
pub fn vault_entry(provider: &str) -> String {
    format!("ai:{provider}")
}

/// One `[agents.<id>]` entry. Every field is optional for a built-in agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AgentConfig {
    /// Name shown in menus and on the tab. Empty: the built-in name, or the id.
    pub name: Option<String>,
    /// Program to run. Empty: the built-in one.
    pub program: Option<String>,
    /// Arguments. Empty: the built-in ones.
    pub args: Vec<String>,
    /// Extra environment variables (never put API keys here; use the vault or your shell).
    pub env: BTreeMap<String, String>,
    /// Colour of the tab as `#rrggbb`.
    pub color: Option<String>,
    /// `false` hides the agent.
    pub enabled: bool,
    /// Providers whose API keys (kept in the vault) the agent may use: `anthropic`, `openai`,
    /// `gemini`. Empty: the built-in ones.
    pub providers: Vec<String>,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            name: None,
            program: None,
            args: Vec::new(),
            env: BTreeMap::new(),
            color: None,
            enabled: true,
            providers: Vec::new(),
        }
    }
}

/// A built-in agent.
struct Preset {
    id: &'static str,
    name: &'static str,
    program: &'static str,
    color: &'static str,
    providers: &'static [&'static str],
}

const PRESETS: &[Preset] = &[
    Preset {
        id: "claude",
        name: "Claude Code",
        program: "claude",
        color: "#d97757",
        providers: &["anthropic"],
    },
    Preset {
        id: "codex",
        name: "Codex",
        program: "codex",
        color: "#10a37f",
        providers: &["openai"],
    },
    Preset {
        id: "gemini",
        name: "Gemini CLI",
        program: "gemini",
        color: "#4285f4",
        providers: &["gemini"],
    },
    Preset {
        id: "opencode",
        name: "opencode",
        program: "opencode",
        color: "#8b8b8b",
        providers: &["anthropic", "openai", "gemini"],
    },
    Preset {
        id: "aider",
        name: "Aider",
        program: "aider",
        color: "#14b8a6",
        providers: &["anthropic", "openai", "gemini"],
    },
    Preset {
        id: "goose",
        name: "Goose",
        program: "goose",
        color: "#f59e0b",
        providers: &["anthropic", "openai"],
    },
    Preset {
        id: "qwen",
        name: "Qwen Code",
        program: "qwen",
        color: "#7c3aed",
        providers: &[],
    },
    Preset {
        id: "amp",
        name: "Amp",
        program: "amp",
        color: "#ef4444",
        providers: &[],
    },
    Preset {
        id: "cursor-agent",
        name: "Cursor Agent",
        program: "cursor-agent",
        color: "#64748b",
        providers: &[],
    },
    Preset {
        id: "copilot",
        name: "Copilot CLI",
        program: "copilot",
        color: "#6e40c9",
        providers: &[],
    },
];

/// An agent ready to be offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    /// Stable id (`claude`).
    pub id: String,
    /// Shown name.
    pub name: String,
    /// The program, as written (looked up on `PATH` when it has no folder).
    pub program: String,
    /// Arguments.
    pub args: Vec<String>,
    /// Extra environment.
    pub env: BTreeMap<String, String>,
    /// Tab colour.
    pub color: Option<String>,
    /// The program exists on this machine.
    pub installed: bool,
    /// Ids of the providers whose keys it can use.
    pub providers: Vec<String>,
}

impl Agent {
    /// The profile this agent opens under.
    pub fn profile_name(&self) -> String {
        format!("{PROFILE_PREFIX}{}", self.id)
    }

    /// The local profile that starts the agent.
    pub fn profile(&self) -> Profile {
        Profile {
            kind: "local".into(),
            program: Some(self.program.clone()),
            args: self.args.clone(),
            env: self.env.clone(),
            color: self.color.clone(),
            ..Profile::default()
        }
    }
}

/// Quotes a word for a POSIX shell.
fn shell_quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c));
    if plain {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// The line to type into a remote shell to start an agent: `NAME=value ... program args`. It
/// begins with a space, which shells that ignore such lines keep out of their history. Only
/// throw-away values belong in `env`.
pub fn launch_line(program: &str, args: &[String], env: &[(String, String)]) -> String {
    let mut line = String::from(" ");
    for (k, v) in env {
        line.push_str(&format!("{k}={} ", shell_quote(v)));
    }
    line.push_str(&shell_quote(program));
    for a in args {
        line.push(' ');
        line.push_str(&shell_quote(a));
    }
    line
}

/// `path` followed by the folders installers put command line programs in. An application
/// started from the Dock or a desktop menu gets a `PATH` without them.
pub fn search_path(
    path: Option<&std::ffi::OsStr>,
    home: Option<&Path>,
) -> Option<std::ffi::OsString> {
    let mut dirs: Vec<PathBuf> = path.map_or_else(Vec::new, |p| std::env::split_paths(p).collect());
    let mut more = Vec::new();
    if let Some(home) = home {
        for d in [".local/bin", ".claude/local", ".npm-global/bin", ".bun/bin"] {
            more.push(home.join(d));
        }
    }
    if cfg!(unix) {
        more.push("/opt/homebrew/bin".into());
        more.push("/usr/local/bin".into());
    }
    for d in more {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).ok()
}

/// Finds `program` the way a shell would: as given when it has a folder, else on `PATH`.
pub fn find_program(program: &str, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.components().count() > 1 {
        return is_runnable(p).then(|| p.to_path_buf());
    }
    let dirs = std::env::split_paths(path_var?);
    for dir in dirs {
        let base = dir.join(program);
        if is_runnable(&base) {
            return Some(base);
        }
        if cfg!(windows) {
            for ext in ["exe", "cmd", "bat"] {
                let f = base.with_extension(ext);
                if is_runnable(&f) {
                    return Some(f);
                }
            }
        }
    }
    None
}

fn is_runnable(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// The agents to offer: built-ins (when installed) merged with `[agents]`. A user entry that
/// names a program is always offered, even when it is not found, so a typo is visible in the menu
/// instead of the agent silently missing. Sorted by name.
pub fn resolve(
    user: &BTreeMap<String, AgentConfig>,
    path_var: Option<&std::ffi::OsStr>,
) -> Vec<Agent> {
    let mut out = Vec::new();
    for p in PRESETS {
        let cfg = user.get(p.id);
        if cfg.is_some_and(|c| !c.enabled) {
            continue;
        }
        let program = cfg
            .and_then(|c| c.program.clone())
            .unwrap_or_else(|| p.program.to_string());
        let installed = find_program(&program, path_var).is_some();
        if !installed && cfg.is_none() {
            continue;
        }
        out.push(Agent {
            id: p.id.into(),
            name: cfg
                .and_then(|c| c.name.clone())
                .unwrap_or_else(|| p.name.to_string()),
            installed,
            providers: match cfg {
                Some(c) if !c.providers.is_empty() => c.providers.clone(),
                _ => p.providers.iter().map(|s| (*s).to_string()).collect(),
            },
            program,
            args: cfg.map(|c| c.args.clone()).unwrap_or_default(),
            env: cfg.map(|c| c.env.clone()).unwrap_or_default(),
            color: cfg
                .and_then(|c| c.color.clone())
                .or_else(|| Some(p.color.to_string())),
        });
    }
    for (id, c) in user {
        if !c.enabled || PRESETS.iter().any(|p| p.id == id) {
            continue;
        }
        let Some(program) = c.program.clone() else {
            continue;
        };
        out.push(Agent {
            id: id.clone(),
            name: c.name.clone().unwrap_or_else(|| id.clone()),
            installed: find_program(&program, path_var).is_some(),
            providers: c.providers.clone(),
            program,
            args: c.args.clone(),
            env: c.env.clone(),
            color: c.color.clone(),
        });
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn fake_bin(dir: &Path, name: &str) {
        use std::os::unix::fs::PermissionsExt;
        let f = dir.join(name);
        std::fs::write(&f, "#!/bin/sh\n").expect("write");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }

    #[cfg(unix)]
    #[test]
    fn only_installed_built_ins_are_offered() {
        let d = tempfile::tempdir().expect("tmp");
        fake_bin(d.path(), "claude");
        std::fs::write(d.path().join("codex"), "not executable").expect("write");
        let path = std::env::join_paths([d.path()]).expect("path");
        let agents = resolve(&BTreeMap::new(), Some(&path));
        assert_eq!(
            agents.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["claude"]
        );
        assert_eq!(agents[0].profile_name(), "agent:claude");
        assert_eq!(agents[0].profile().program.as_deref(), Some("claude"));
        assert_eq!(agents[0].profile().kind, "local");
    }

    #[cfg(unix)]
    #[test]
    fn user_entries_override_add_and_hide() {
        let d = tempfile::tempdir().expect("tmp");
        fake_bin(d.path(), "claude");
        fake_bin(d.path(), "codex");
        fake_bin(d.path(), "mine");
        let path = std::env::join_paths([d.path()]).expect("path");
        let user: BTreeMap<String, AgentConfig> = toml::from_str(
            r##"
            [claude]
            args = ["--resume"]
            name = "Claude (resume)"
            [codex]
            enabled = false
            [mine]
            program = "mine"
            args = ["-x"]
            [typo]
            program = "no-such-program"
            [broken]
            "##,
        )
        .expect("toml");
        let agents = resolve(&user, Some(&path));
        let ids: Vec<_> = agents.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["claude", "mine", "typo"]);
        assert_eq!(agents[0].name, "Claude (resume)");
        assert_eq!(agents[0].args, ["--resume"]);
        assert!(agents[1].installed);
        assert!(!agents[2].installed);
    }

    #[test]
    fn the_remote_line_quotes_everything() {
        assert_eq!(
            launch_line(
                "claude",
                &["--resume".into(), "it's here".into()],
                &[("ANTHROPIC_BASE_URL".into(), "http://127.0.0.1:4000".into())]
            ),
            " ANTHROPIC_BASE_URL=http://127.0.0.1:4000 claude --resume 'it'\\''s here'"
        );
        assert_eq!(launch_line("a b", &[], &[]), " 'a b'");
    }

    #[test]
    fn no_path_means_nothing_is_found() {
        assert!(find_program("claude", None).is_none());
        assert!(resolve(&BTreeMap::new(), None).is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn the_search_path_adds_the_folders_of_installers_once() {
        let home = Path::new("/home/ann");
        let found = search_path(Some("/usr/bin:/usr/local/bin".as_ref()), Some(home));
        let dirs: Vec<PathBuf> = std::env::split_paths(&found.expect("path")).collect();
        assert_eq!(dirs[0], Path::new("/usr/bin"));
        assert!(dirs.contains(&home.join(".local/bin")));
        let twice = dirs.iter().filter(|d| d.ends_with("usr/local/bin")).count();
        assert_eq!(twice, 1);
    }
}
