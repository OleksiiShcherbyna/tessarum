//! Reads the hosts of an OpenSSH client config (`~/.ssh/config`) as SSH profiles, so that servers
//! you already have are in the menu without retyping them.
//!
//! Understood: `Host` (plain names; patterns with `*`, `?` or `!` are not hosts), `HostName`,
//! `User`, `Port`, `IdentityFile` and `ProxyJump` (one hop). Values from a `Host *` block fill in
//! what a host does not say. `Include` is followed. `Match` blocks and everything else are ignored. A host
//! that needs more than one jump is left out rather than imported wrongly.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::Profile;

/// The label added to the name so that these profiles are told apart from your own.
pub const SUFFIX: &str = " (.ssh/config)";

#[derive(Default, Clone)]
struct Options {
    host_name: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    identity: Vec<String>,
    identity_agent: Option<String>,
    jump: Option<String>,
    multi_jump: bool,
}

impl Options {
    /// The first value given for a keyword wins, as in ssh (identity files add up).
    fn set(&mut self, key: &str, value: &str) {
        match key {
            "hostname" if self.host_name.is_none() => self.host_name = Some(value.to_string()),
            "user" if self.user.is_none() => self.user = Some(value.to_string()),
            "port" if self.port.is_none() => {
                self.port = value.parse().ok().filter(|p| *p > 0);
            }
            "identityfile" => self.identity.push(value.to_string()),
            "identityagent" if self.identity_agent.is_none() => {
                self.identity_agent = Some(value.to_string());
            }
            "proxyjump" if self.jump.is_none() && !self.multi_jump => {
                if value.eq_ignore_ascii_case("none") {
                    // Explicitly no jump.
                } else if value.contains(',') {
                    self.multi_jump = true;
                } else {
                    self.jump = Some(value.to_string());
                }
            }
            _ => {}
        }
    }
}

/// Splits a line into keyword and value (`Key value` or `Key=value`), without comments.
fn split(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let at = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = line[..at].to_ascii_lowercase();
    let value = line[at..]
        .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
        .trim()
        .trim_matches('"')
        .to_string();
    (!value.is_empty()).then_some((key, value))
}

fn is_pattern(name: &str) -> bool {
    name.contains(['*', '?', '!'])
}

/// The files an `Include` names: from `~/.ssh` unless the path says otherwise, with `*` in
/// the file name.
fn included(value: &str, ssh: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for word in value.split_whitespace() {
        let word = word.trim_matches('"');
        let path = match (word.strip_prefix("~/"), ssh.parent()) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => ssh.join(word),
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.contains('*') {
            out.push(path);
            continue;
        }
        let (before, after) = name.split_once('*').unwrap_or((name, ""));
        let folder = path.parent().unwrap_or(ssh);
        let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    !n.starts_with('.')
                        && n.len() >= before.len() + after.len()
                        && n.starts_with(before)
                        && n.ends_with(after)
                })
            })
            .collect();
        found.sort();
        out.extend(found);
    }
    out
}

/// Reads the blocks of `text`, following `Include` where `ssh` says which folder to start from.
fn read_blocks(
    text: &str,
    ssh: Option<&Path>,
    depth: u8,
    blocks: &mut Vec<(Vec<String>, Options)>,
    current: &mut Option<usize>,
) {
    for line in text.lines() {
        let Some((key, value)) = split(line) else {
            continue;
        };
        match key.as_str() {
            "host" => {
                blocks.push((
                    value.split_whitespace().map(str::to_string).collect(),
                    Options::default(),
                ));
                *current = Some(blocks.len() - 1);
            }
            // The options of a Match block are not for any host we list.
            "match" => *current = None,
            // A file that includes itself would never end.
            "include" if depth < 8 => {
                for file in ssh.map(|ssh| included(&value, ssh)).unwrap_or_default() {
                    if let Ok(text) = std::fs::read_to_string(file) {
                        // What follows the line belongs to the block it was in.
                        let mut inside = *current;
                        read_blocks(&text, ssh, depth + 1, blocks, &mut inside);
                    }
                }
            }
            _ => {
                if let Some(i) = *current {
                    blocks[i].1.set(&key, &value);
                }
            }
        }
    }
}

/// Profiles for every plain host in the config text, by name.
pub fn parse(text: &str) -> BTreeMap<String, Profile> {
    parse_in(text, None)
}

/// Like [`parse`], following `Include` lines from the folder `ssh` (`~/.ssh`).
pub fn parse_in(text: &str, ssh: Option<&Path>) -> BTreeMap<String, Profile> {
    let mut blocks: Vec<(Vec<String>, Options)> = Vec::new();
    read_blocks(text, ssh, 0, &mut blocks, &mut None);
    // What `Host *` says applies to everyone as a default.
    let mut defaults = Options::default();
    for (names, o) in &blocks {
        if names.iter().any(|n| n == "*") {
            for id in &o.identity {
                defaults.identity.push(id.clone());
            }
            defaults.user = defaults.user.or_else(|| o.user.clone());
            defaults.port = defaults.port.or(o.port);
            defaults.jump = defaults.jump.or_else(|| o.jump.clone());
            defaults.identity_agent = defaults.identity_agent.or_else(|| o.identity_agent.clone());
        }
    }
    // A ProxyJump that names another host of the file means that host's address, user and port.
    let mut addresses: BTreeMap<String, String> = BTreeMap::new();
    for (names, o) in &blocks {
        for alias in names.iter().filter(|n| !is_pattern(n)) {
            let host = o.host_name.clone().unwrap_or_else(|| alias.clone());
            let user = o.user.clone().or_else(|| defaults.user.clone());
            let port = o.port.or(defaults.port);
            let text = format!(
                "{}{host}{}",
                user.map(|u| format!("{u}@")).unwrap_or_default(),
                port.map(|p| format!(":{p}")).unwrap_or_default()
            );
            addresses.entry(alias.clone()).or_insert(text);
        }
    }
    let mut out = BTreeMap::new();
    for (names, o) in blocks {
        for alias in names.iter().filter(|n| !is_pattern(n)) {
            if o.multi_jump {
                continue;
            }
            let mut p = Profile::ssh_blank();
            p.host = Some(o.host_name.clone().unwrap_or_else(|| alias.clone()));
            p.user = o.user.clone().or_else(|| defaults.user.clone());
            p.port = o.port.or(defaults.port);
            p.identity = if o.identity.is_empty() {
                defaults.identity.clone()
            } else {
                o.identity.clone()
            };
            // `IdentityAgent none` turns the agent off; `SSH_AUTH_SOCK` is the default anyway.
            match o
                .identity_agent
                .clone()
                .or_else(|| defaults.identity_agent.clone())
            {
                Some(a) if a.eq_ignore_ascii_case("none") => p.agent = Some(false),
                Some(a) if a == "SSH_AUTH_SOCK" || a == "$SSH_AUTH_SOCK" => {}
                other => p.identity_agent = other,
            }
            p.jump = o
                .jump
                .clone()
                .or_else(|| defaults.jump.clone())
                .map(|j| addresses.get(&j).cloned().unwrap_or(j));
            // The first block that names a host wins, as in ssh.
            out.entry(format!("{alias}{SUFFIX}")).or_insert(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# my servers
Host dev-server
    HostName 23.19.228.158
    User quix
    Port 2200
    IdentityFile ~/.ssh/dev_ed25519

Host build *.internal !secret
    HostName=build.example.com
    ProxyJump gate

Host gate
    User jump

Host far
    ProxyJump a,b

Match host foo
    User nobody

Host *
    User fallback
    IdentityFile ~/.ssh/id_default
    ServerAliveInterval 30
"#;

    #[test]
    fn included_files_are_read_and_the_block_goes_on_after_them() {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::create_dir(dir.path().join("conf.d")).expect("folder");
        std::fs::write(
            dir.path().join("conf.d/work.conf"),
            "Host work\n  HostName work.example\nInclude conf.d/*.conf\n",
        )
        .expect("write");
        let p = parse_in(
            "Host home\n  Include conf.d/*.conf\n  User me\n",
            Some(dir.path()),
        );
        assert_eq!(
            p["work (.ssh/config)"].host.as_deref(),
            Some("work.example")
        );
        assert_eq!(p["home (.ssh/config)"].user.as_deref(), Some("me"));
    }

    #[test]
    fn hosts_become_profiles_with_their_options() {
        let p = parse(SAMPLE);
        let d = &p["dev-server (.ssh/config)"];
        assert_eq!(d.kind, "ssh");
        assert_eq!(
            (d.host.as_deref(), d.user.as_deref(), d.port),
            (Some("23.19.228.158"), Some("quix"), Some(2200))
        );
        assert_eq!(d.identity, ["~/.ssh/dev_ed25519"]);
    }

    #[test]
    fn patterns_and_unsupported_hosts_are_left_out() {
        let p = parse(SAMPLE);
        assert!(p.keys().all(|k| !k.contains('*') && !k.contains('!')));
        assert!(
            !p.contains_key("far (.ssh/config)"),
            "two jumps cannot be expressed"
        );
        assert!(p.contains_key("build (.ssh/config)"));
        assert_eq!(p.len(), 3);
    }

    #[test]
    fn jump_equals_syntax_and_the_star_block_fill_in_defaults() {
        let p = parse(SAMPLE);
        let b = &p["build (.ssh/config)"];
        assert_eq!(b.host.as_deref(), Some("build.example.com"));
        assert_eq!(
            b.jump.as_deref(),
            Some("jump@gate"),
            "the alias is replaced by its address"
        );
        assert_eq!(b.user.as_deref(), Some("fallback"));
        assert_eq!(b.identity, ["~/.ssh/id_default"]);
        // A host with its own identity keeps it and ignores the default.
        assert_eq!(p["dev-server (.ssh/config)"].identity.len(), 1);
        // Without HostName the alias is the host.
        assert_eq!(p["gate (.ssh/config)"].host.as_deref(), Some("gate"));
        assert_eq!(p["gate (.ssh/config)"].user.as_deref(), Some("jump"));
    }

    #[test]
    fn match_blocks_and_garbage_do_not_leak() {
        let p = parse("Host a\n  HostName x\nMatch all\n  User nobody\n\n=\nHost\n");
        assert_eq!(p["a (.ssh/config)"].user, None);
        assert!(parse("").is_empty());
    }

    #[test]
    fn an_identity_agent_is_kept_and_none_turns_the_agent_off() {
        let text = "Host a\n  IdentityAgent ~/agent.sock\nHost b\n  IdentityAgent none\nHost c\n  IdentityAgent SSH_AUTH_SOCK\nHost d\n";
        let hosts = parse(text);
        assert_eq!(
            hosts[&format!("a{SUFFIX}")].identity_agent.as_deref(),
            Some("~/agent.sock")
        );
        assert_eq!(hosts[&format!("b{SUFFIX}")].agent, Some(false));
        assert_eq!(hosts[&format!("b{SUFFIX}")].identity_agent, None);
        assert_eq!(hosts[&format!("c{SUFFIX}")].identity_agent, None);
        assert_eq!(hosts[&format!("d{SUFFIX}")].identity_agent, None);
    }
}
