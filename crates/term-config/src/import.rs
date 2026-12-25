//! Brings profiles and shortcuts over from another terminal's `config.yaml`.
//!
//! Only plain settings are taken. Saved passwords and the other app's vault are never read: the
//! user re-enters them in the Tessarum vault. Anything that cannot be mapped is listed in `notes`.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{Error, Profile, Result};

/// What was found in the file.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Imported {
    /// Profiles by name.
    pub profiles: BTreeMap<String, Profile>,
    /// Shortcut overrides: our command id to chord text.
    pub keys: BTreeMap<String, String>,
    /// What was skipped and why, for showing to the user.
    pub notes: Vec<String>,
}

impl Imported {
    /// Adds the imported profiles and shortcuts to `config`. Entries that already exist stay as
    /// they are. Returns how many profiles and shortcuts were added.
    pub fn merge_into(&self, config: &mut crate::Config) -> (usize, usize) {
        let mut added = (0, 0);
        for (name, p) in &self.profiles {
            if !config.profiles.contains_key(name) {
                config.profiles.insert(name.clone(), p.clone());
                added.0 += 1;
            }
        }
        for (id, chord) in &self.keys {
            if !config.keys.contains_key(id) {
                config.keys.insert(id.clone(), chord.clone());
                added.1 += 1;
            }
        }
        added
    }
}

pub(crate) fn blank() -> Profile {
    Profile {
        kind: "local".into(),
        program: None,
        args: Vec::new(),
        cwd: None,
        env: BTreeMap::new(),
        scheme: None,
        host: None,
        user: None,
        port: None,
        identity: Vec::new(),
        agent: None,
        identity_agent: None,
        forward_agent: None,
        command_blocks: None,
        forward_x11: None,
        production: None,
        after_connect: None,
        mosh_server: None,
        mosh_locale: None,
        forwards: Vec::new(),
        device: None,
        baud: None,
        data_bits: None,
        parity: None,
        stop_bits: None,
        flow: None,
        tmux: None,
        persist: None,
        vault_password: None,
        vault_passphrase: None,
        jump: None,
        group: None,
        color: None,
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn forward(f: &Value) -> Option<String> {
    let kind = f.get("type")?.as_str()?;
    let (host, port) = (text(f, "host")?, f.get("port")?.as_u64()?);
    let (target, target_port) = (text(f, "targetAddress")?, f.get("targetPort")?.as_u64()?);
    // Only local forwards exist here: `listen:host:port`.
    (kind == "Local").then(|| format!("{host}:{port}:{target}:{target_port}"))
}

fn profile(p: &Value, notes: &mut Vec<String>, name: &str) -> Option<Profile> {
    let kind = p.get("type")?.as_str()?;
    let o = p.get("options").cloned().unwrap_or(Value::Null);
    let mut out = blank();
    match kind {
        "local" => {
            out.program = text(&o, "command");
            out.args = strings(&o, "args");
            out.cwd = text(&o, "cwd");
            if let Some(env) = o.get("env").and_then(Value::as_object) {
                out.env = env
                    .iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                    .collect();
            }
        }
        "ssh" => {
            out.kind = "ssh".into();
            out.host = Some(text(&o, "host")?);
            out.user = text(&o, "user");
            out.port = o
                .get("port")
                .and_then(Value::as_u64)
                .and_then(|n| u16::try_from(n).ok());
            out.identity = strings(&o, "privateKeys");
            out.forwards = o
                .get("forwardedPorts")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(forward).collect())
                .unwrap_or_default();
            if text(&o, "jumpHost").is_some() {
                notes.push(format!(
                    "`{name}`: the jump host was not imported (not supported yet)"
                ));
            }
            if text(&o, "password").is_some() {
                notes.push(format!(
                    "`{name}`: the saved password was not imported; add it to the vault"
                ));
            }
        }
        "serial" => {
            out.kind = "serial".into();
            out.device = Some(text(&o, "port")?);
            out.baud = o
                .get("baudrate")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            out.data_bits = o
                .get("databits")
                .and_then(Value::as_u64)
                .and_then(|n| u8::try_from(n).ok());
            out.stop_bits = o
                .get("stopbits")
                .and_then(Value::as_u64)
                .and_then(|n| u8::try_from(n).ok());
            out.parity = text(&o, "parity");
            if o.get("rtscts").and_then(Value::as_bool) == Some(true) {
                out.flow = Some("hardware".into());
            } else if o.get("xon").and_then(Value::as_bool) == Some(true) {
                out.flow = Some("software".into());
            }
        }
        "telnet" => {
            out.kind = "telnet".into();
            out.host = Some(text(&o, "host")?);
            out.port = o
                .get("port")
                .and_then(Value::as_u64)
                .and_then(|n| u16::try_from(n).ok());
        }
        other => {
            notes.push(format!(
                "`{name}`: profiles of type `{other}` are not supported"
            ));
            return None;
        }
    }
    Some(out)
}

/// Their action name to our command id.
const ACTIONS: [(&str, &str); 17] = [
    ("new-tab", "tab.new"),
    ("close-pane", "pane.close"),
    ("next-tab", "tab.next"),
    ("previous-tab", "tab.prev"),
    ("move-tab-left", "tab.move_left"),
    ("move-tab-right", "tab.move_right"),
    ("split-right", "split.columns"),
    ("split-bottom", "split.rows"),
    ("search", "find"),
    ("copy", "copy"),
    ("paste", "paste"),
    ("zoom-in", "zoom.in"),
    ("zoom-out", "zoom.out"),
    ("reset-zoom", "zoom.reset"),
    ("clear", "clear"),
    ("rename-tab", "tab.rename"),
    ("reopen-tab", "tab.reopen"),
];

/// `⌘-Shift-T` to `cmd+shift+t`. Sequences of several chords are not supported.
fn chord(text: &str) -> Option<String> {
    if text.contains(' ') {
        return None;
    }
    let mut out = String::new();
    // Modifiers are joined by `-`; a trailing `--` or `-=` ends in the key `-` or `=`.
    let mut rest = text;
    loop {
        let (head, tail) = match rest.find('-') {
            Some(0) | None => (rest, ""),
            Some(i) => (&rest[..i], &rest[i + 1..]),
        };
        let m = match head {
            "⌘" | "Cmd" | "Command" | "Meta" => "cmd",
            "⌥" | "Alt" | "Option" => "alt",
            "Ctrl" | "Control" | "⌃" => "ctrl",
            "Shift" | "⇧" => "shift",
            _ => "",
        };
        if m.is_empty() || tail.is_empty() {
            let key = if tail.is_empty() { head } else { rest };
            out.push_str(&key.to_lowercase());
            return (!key.is_empty()).then_some(out);
        }
        out.push_str(m);
        out.push('+');
        rest = tail;
    }
}

/// Reads another app's `config.yaml`.
pub fn from_yaml(yaml: &str) -> Result<Imported> {
    let doc: Value =
        serde_saphyr::from_str(yaml).map_err(|e| Error::Parse(format!("config.yaml: {e}")))?;
    let mut out = Imported::default();
    if doc.get("vault").is_some_and(|v| !v.is_null()) {
        out.notes.push(
            "The vault was not imported; add the secrets to the Tessarum vault by hand".into(),
        );
    }
    for p in doc
        .get("profiles")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(name) = text(p, "name") else {
            continue;
        };
        if let Some(mapped) = profile(p, &mut out.notes, &name) {
            let mut key = name.clone();
            let mut n = 2;
            while out.profiles.contains_key(&key) {
                key = format!("{name} {n}");
                n += 1;
            }
            out.profiles.insert(key, mapped);
        }
    }
    if let Some(hot) = doc.get("hotkeys").and_then(Value::as_object) {
        for (action, ours) in ACTIONS {
            let Some(list) = hot.get(action).and_then(Value::as_array) else {
                continue;
            };
            if let Some(c) = list.iter().filter_map(Value::as_str).find_map(chord) {
                out.keys.insert(ours.to_string(), c);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
version: 1
vault: {version: 1, contents: abc}
profiles:
  - type: ssh
    name: Work server
    options:
      host: server.example.com
      port: 2222
      user: deploy
      password: hunter2
      privateKeys: ["~/.ssh/id_ed25519"]
      jumpHost: bastion
      forwardedPorts:
        - {type: Local, host: 127.0.0.1, port: 8080, targetAddress: localhost, targetPort: 80, description: web}
        - {type: Remote, host: 0.0.0.0, port: 9, targetAddress: x, targetPort: 9, description: r}
  - type: local
    name: Zsh
    options: {command: /bin/zsh, args: ["-l"], cwd: /tmp, env: {A: b}}
  - type: serial
    name: Board
    options: {port: /dev/ttyUSB0, baudrate: 9600, databits: 7, stopbits: 2, parity: even, rtscts: true}
  - type: telnet
    name: Old box
    options: {host: x, port: 2323}
  - type: docker
    name: Unknown
  - type: ssh
    name: Work server
    options: {host: other}
hotkeys:
  new-tab: ["⌘-T", "Ctrl-Shift-T"]
  zoom-out: ["Ctrl--"]
  split-right: ["Ctrl-Shift-S Ctrl-Shift-D"]
  search: ["Ctrl-Shift-F"]
"#;

    #[test]
    fn profiles_come_over_without_secrets() {
        let i = from_yaml(SAMPLE).expect("parse");
        let w = &i.profiles["Work server"];
        assert_eq!(
            (
                w.kind.as_str(),
                w.host.as_deref(),
                w.port,
                w.user.as_deref()
            ),
            (
                "ssh",
                Some("server.example.com"),
                Some(2222),
                Some("deploy")
            )
        );
        assert_eq!(w.identity, ["~/.ssh/id_ed25519"]);
        assert_eq!(w.forwards, ["127.0.0.1:8080:localhost:80"]);
        assert!(!format!("{i:?}").contains("hunter2"));
        assert_eq!(i.profiles["Work server 2"].host.as_deref(), Some("other"));
        let z = &i.profiles["Zsh"];
        assert_eq!(
            (z.program.as_deref(), z.args.as_slice(), z.cwd.as_deref()),
            (
                Some("/bin/zsh"),
                ["-l".to_string()].as_slice(),
                Some("/tmp")
            )
        );
        assert_eq!(z.env["A"], "b");
        let s = &i.profiles["Board"];
        assert_eq!(
            (s.baud, s.data_bits, s.stop_bits, s.flow.as_deref()),
            (Some(9600), Some(7), Some(2), Some("hardware"))
        );
        let t = &i.profiles["Old box"];
        assert_eq!(
            (t.kind.as_str(), t.host.as_deref(), t.port),
            ("telnet", Some("x"), Some(2323))
        );
        assert!(!i.profiles.contains_key("Unknown"));
    }

    #[test]
    fn what_was_left_out_is_reported() {
        let i = from_yaml(SAMPLE).expect("parse");
        let all = i.notes.join("\n");
        for needle in ["vault", "jump host", "saved password", "`docker`"] {
            assert!(all.contains(needle), "{needle} in {all}");
        }
    }

    #[test]
    fn shortcuts_are_translated() {
        let i = from_yaml(SAMPLE).expect("parse");
        assert_eq!(i.keys["tab.new"], "cmd+t");
        assert_eq!(i.keys["zoom.out"], "ctrl+-");
        assert_eq!(i.keys["find"], "ctrl+shift+f");
        // A sequence of chords has no equivalent.
        assert!(!i.keys.contains_key("split.columns"));
        assert_eq!(chord("⌘-="), Some("cmd+=".into()));
        assert_eq!(chord("Ctrl-Shift-PageUp"), Some("ctrl+shift+pageup".into()));
    }

    #[test]
    fn merging_keeps_what_the_user_already_has() {
        let i = from_yaml(SAMPLE).expect("parse");
        let mut c = crate::Config::default();
        c.keys.insert("tab.new".into(), "ctrl+n".into());
        let (profiles, keys) = i.merge_into(&mut c);
        assert_eq!((profiles, keys), (5, 2));
        assert_eq!(c.keys["tab.new"], "ctrl+n");
        assert_eq!(i.merge_into(&mut c), (0, 0));
    }

    #[test]
    fn bad_yaml_is_an_error_not_a_panic() {
        assert!(from_yaml("profiles: [unclosed").is_err());
        assert_eq!(from_yaml("{}").expect("empty"), Imported::default());
    }
}
