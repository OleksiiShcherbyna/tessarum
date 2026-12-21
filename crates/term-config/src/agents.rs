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
        }
    }
}

/// A built-in agent.
struct Preset {
    id: &'static str,
    name: &'static str,
    program: &'static str,
    color: &'static str,
}

const PRESETS: &[Preset] = &[
    Preset {
        id: "claude",
        name: "Claude Code",
        program: "claude",
        color: "#d97757",
    },
    Preset {
        id: "codex",
        name: "Codex",
        program: "codex",
        color: "#10a37f",
    },
    Preset {
        id: "gemini",
        name: "Gemini CLI",
        program: "gemini",
        color: "#4285f4",
    },
    Preset {
        id: "opencode",
        name: "opencode",
        program: "opencode",
        color: "#8b8b8b",
    },
    Preset {
        id: "aider",
        name: "Aider",
        program: "aider",
        color: "#14b8a6",
    },
    Preset {
        id: "goose",
        name: "Goose",
        program: "goose",
        color: "#f59e0b",
    },
    Preset {
        id: "qwen",
        name: "Qwen Code",
        program: "qwen",
        color: "#7c3aed",
    },
    Preset {
        id: "amp",
        name: "Amp",
        program: "amp",
        color: "#ef4444",
    },
    Preset {
        id: "cursor-agent",
        name: "Cursor Agent",
        program: "cursor-agent",
        color: "#64748b",
    },
    Preset {
        id: "copilot",
        name: "Copilot CLI",
        program: "copilot",
        color: "#6e40c9",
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
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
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
    fn no_path_means_nothing_is_found() {
        assert!(find_program("claude", None).is_none());
        assert!(resolve(&BTreeMap::new(), None).is_empty());
    }
}
