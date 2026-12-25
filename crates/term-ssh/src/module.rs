//! The SSH module: registers the `ssh` profile kind.

use std::path::PathBuf;
use std::sync::Arc;
use term_api::i18n::tr;

use term_api::{Error, Module, OpenRequest, ProfileKind, Registry, Result, Transport};

use crate::forward::Forward;
use crate::hosts::HostStore;
use crate::transport::{Later, SshTransport, Target};
use crate::x11::X11;

/// Adds `kind = "ssh"` profiles. Settings: `host` (required), `user`, `port`, `identity` (a key
/// file or a list of them), `agent` (default true), `forwards` (a list like `8080:localhost:80`).
pub struct SshModule {
    store: HostStore,
}

impl SshModule {
    /// `known_hosts` is where hosts the user accepted are remembered.
    pub fn new(known_hosts: PathBuf) -> Self {
        Self {
            store: HostStore::with_default_openssh(known_hosts),
        }
    }
}

fn setting(key: &str, reason: &str) -> Error {
    Error::Setting {
        key: key.into(),
        reason: reason.into(),
    }
}

/// Reads the connection target from profile settings.
pub fn target_from(req: &OpenRequest) -> Result<Target> {
    let host = req
        .str("host")?
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .ok_or_else(|| setting("host", tr("a host name is required")))?
        .to_string();
    let port = match req.settings.get("port") {
        None => 22,
        Some(toml::Value::Integer(p)) => u16::try_from(*p)
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| setting("port", tr("must be between 1 and 65535")))?,
        Some(_) => return Err(setting("port", tr("expected a number"))),
    };
    let user = match req.str("user")? {
        Some(u) if !u.trim().is_empty() => u.trim().to_string(),
        _ => std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .map_err(|_| setting("user", tr("no user given and none in the environment")))?,
    };
    let identities = match req.settings.get("identity") {
        None => Vec::new(),
        Some(toml::Value::String(p)) => vec![expand(p)],
        Some(toml::Value::Array(a)) => a
            .iter()
            .map(|v| v.as_str().map(expand))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| setting("identity", tr("expected a path or a list of paths")))?,
        Some(_) => {
            return Err(setting(
                "identity",
                tr("expected a path or a list of paths"),
            ));
        }
    };
    let use_agent = match req.settings.get("agent") {
        None => true,
        Some(toml::Value::Boolean(b)) => *b,
        Some(_) => return Err(setting("agent", tr("expected true or false"))),
    };
    let forward_agent = match req.settings.get("forward_agent") {
        None => false,
        Some(toml::Value::Boolean(b)) => *b,
        Some(_) => return Err(setting("forward_agent", tr("expected true or false"))),
    };
    let x11 = match req.settings.get("forward_x11") {
        None => None,
        Some(toml::Value::Boolean(b)) => b.then_some(X11::Local),
        Some(_) => return Err(setting("forward_x11", tr("expected true or false"))),
    };
    let identity_agent = req
        .str("identity_agent")?
        .filter(|a| !a.trim().is_empty())
        .map(|a| expand(a.trim()));
    let forwards = match req.settings.get("forwards") {
        None => Vec::new(),
        Some(toml::Value::Array(a)) => a
            .iter()
            .map(|v| {
                let s = v
                    .as_str()
                    .ok_or_else(|| setting("forwards", tr("expected a list of text")))?;
                Forward::parse(s).map_err(|why| setting("forwards", &why))
            })
            .collect::<Result<Vec<_>>>()?,
        Some(_) => return Err(setting("forwards", tr("expected a list of text"))),
    };
    let jump = match req.str("jump")? {
        Some(j) if !j.trim().is_empty() => Some(Box::new(jump_target(
            j.trim(),
            &user,
            &identities,
            use_agent,
            identity_agent.as_ref(),
        )?)),
        _ => None,
    };
    Ok(Target {
        host,
        port,
        user,
        identities,
        use_agent,
        identity_agent,
        forward_agent,
        x11,
        forwards,
        jump,
        shell_command: req.str("shell_command")?.map(str::to_string),
        command: req
            .str("command")?
            .filter(|c| !c.trim().is_empty())
            .map(|c| c.trim().to_string()),
        after_connect: req
            .str("after_connect")?
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty() && !c.contains(['\n', '\r'])),
        password: req.secrets.get("password").cloned(),
        key_passphrase: req.secrets.get("passphrase").cloned(),
        password_later: req.later.get("password").cloned().map(Later),
        passphrase_later: req.later.get("passphrase").cloned().map(Later),
    })
}

/// `[user@]host[:port]`. The user of the final target is used when none is given; the keys and the
/// agent setting are shared. A password from the vault belongs to the final target only.
fn jump_target(
    text: &str,
    default_user: &str,
    identities: &[PathBuf],
    use_agent: bool,
    identity_agent: Option<&PathBuf>,
) -> Result<Target> {
    let (user, rest) = text.split_once('@').unwrap_or((default_user, text));
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (
            h,
            p.parse::<u16>()
                .ok()
                .filter(|p| *p > 0)
                .ok_or_else(|| setting("jump", tr("the port must be between 1 and 65535")))?,
        ),
        None => (rest, 22),
    };
    if host.is_empty() || user.is_empty() || host.contains(char::is_whitespace) {
        return Err(setting("jump", tr("expected [user@]host[:port]")));
    }
    Ok(Target {
        host: host.to_string(),
        port,
        user: user.to_string(),
        identities: identities.to_vec(),
        use_agent,
        identity_agent: identity_agent.cloned(),
        // The agent is never forwarded to a jump host.
        forward_agent: false,
        shell_command: None,
        x11: None,
        forwards: Vec::new(),
        password: None,
        key_passphrase: None,
        password_later: None,
        passphrase_later: None,
        jump: None,
        command: None,
        after_connect: None,
    })
}

fn expand(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map_or_else(|| PathBuf::from(path), |h| PathBuf::from(h).join(rest)),
        None => PathBuf::from(path),
    }
}

impl Module for SshModule {
    fn id(&self) -> &'static str {
        "ssh"
    }

    fn title(&self) -> &'static str {
        "SSH"
    }

    fn register(&self, registry: &mut Registry) -> Result<()> {
        let store = self.store.clone();
        registry.add_kind(ProfileKind::new(
            "ssh",
            "SSH connection",
            move |req: &OpenRequest| {
                let target = target_from(req)?;
                SshTransport::connect(target, store.clone(), req.cols, req.rows)
                    .map(|t| Arc::new(t) as Arc<dyn Transport>)
                    .map_err(|e| Error::Open {
                        kind: "ssh".into(),
                        reason: e.to_string(),
                    })
            },
        ))?;
        registry.add_command("ssh.new", "New SSH connection")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(toml_text: &str) -> OpenRequest {
        OpenRequest {
            settings: toml_text.parse().expect("toml"),
            cols: 80,
            rows: 24,
            secrets: Default::default(),
            later: Default::default(),
        }
    }

    #[test]
    fn an_identity_agent_path_is_read_and_passed_to_the_jump_host() {
        let t = target_from(&req(
            "host = \"h\"\nuser = \"u\"\nidentity_agent = \"/run/agent.sock\"\njump = \"j\"",
        ))
        .expect("target");
        assert_eq!(
            t.identity_agent.as_deref(),
            Some(std::path::Path::new("/run/agent.sock"))
        );
        assert_eq!(t.jump.expect("jump").identity_agent, t.identity_agent);
        let none = target_from(&req("host = \"h\"\nuser = \"u\"")).expect("target");
        assert!(none.identity_agent.is_none());
        assert!(!none.forward_agent, "forwarding is off unless asked for");
        let on = target_from(&req(
            "host = \"h\"\nuser = \"u\"\nforward_agent = true\njump = \"j\"",
        ))
        .expect("target");
        assert!(on.forward_agent && !on.jump.expect("jump").forward_agent);
        assert!(target_from(&req("host = \"h\"\nuser = \"u\"\nforward_agent = \"yes\"")).is_err());
    }

    #[test]
    fn settings_become_a_target() {
        let t = target_from(&req("host = \"box.example\"\nuser = \"ann\"\nport = 2222\nidentity = \"/k/id\"\nagent = false"))
            .expect("target");
        assert_eq!(
            (t.host.as_str(), t.user.as_str(), t.port),
            ("box.example", "ann", 2222)
        );
        assert_eq!(t.identities, [PathBuf::from("/k/id")]);
        assert!(!t.use_agent);
        let d = target_from(&req("host = \"h\"\nuser = \"u\"")).expect("target");
        assert_eq!((d.port, d.use_agent), (22, true));
    }

    #[test]
    fn a_jump_host_takes_the_user_of_the_target_unless_it_has_its_own() {
        let t = target_from(&req(
            "host = \"h\"\nuser = \"u\"\njump = \"gate.example:2200\"",
        ))
        .expect("target");
        let j = t.jump.expect("jump");
        assert_eq!(
            (j.host.as_str(), j.port, j.user.as_str()),
            ("gate.example", 2200, "u")
        );
        let t =
            target_from(&req("host = \"h\"\nuser = \"u\"\njump = \"root@gate\"")).expect("target");
        let j = t.jump.expect("jump");
        assert_eq!(
            (j.host.as_str(), j.port, j.user.as_str()),
            ("gate", 22, "root")
        );
        assert!(j.password.is_none() && j.jump.is_none());
    }

    #[test]
    fn bad_settings_say_which_key_and_why() {
        for (text, key) in [
            ("user = \"a\"", "host"),
            ("host = \"\"", "host"),
            ("host = \"h\"\nuser = \"u\"\nport = 0", "port"),
            ("host = \"h\"\nuser = \"u\"\nport = 70000", "port"),
            ("host = \"h\"\nuser = \"u\"\nport = \"22\"", "port"),
            ("host = \"h\"\nuser = \"u\"\nidentity = 3", "identity"),
            ("host = \"h\"\nuser = \"u\"\nagent = \"yes\"", "agent"),
            (
                "host = \"h\"\nuser = \"u\"\nforwards = [\"nope\"]",
                "forwards",
            ),
            ("host = \"h\"\nuser = \"u\"\nforwards = 5", "forwards"),
            ("host = \"h\"\nuser = \"u\"\njump = \"a@b:0\"", "jump"),
            ("host = \"h\"\nuser = \"u\"\njump = \"a b\"", "jump"),
        ] {
            match target_from(&req(text)) {
                Err(Error::Setting { key: k, .. }) => assert_eq!(k, key, "{text}"),
                other => panic!("{text}: {other:?}"),
            }
        }
    }
}
