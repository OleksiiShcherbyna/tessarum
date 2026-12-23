//! Brings servers over from PuTTY (a registry export), MobaXterm (a sessions file) and a table in
//! CSV. Passwords are never read: they belong in the vault, typed by their owner.

use std::collections::BTreeMap;

use crate::import::{blank, from_yaml};
use crate::{Error, Imported, Profile, Result};

/// The text of an exported file: PuTTY's registry exports are UTF-16, the rest is UTF-8 or a
/// one-byte Windows encoding, of which only the ASCII part matters for addresses.
fn decode(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], big: bool| {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                if big {
                    u16::from_be_bytes([p[0], p[1]])
                } else {
                    u16::from_le_bytes([p[0], p[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, false),
        [0xfe, 0xff, rest @ ..] => wide(rest, true),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Reads whichever of the supported files this is, told by what is in it and then by its name.
pub fn from_file(name: &str, bytes: &[u8]) -> Result<Imported> {
    let text = decode(bytes);
    let ending = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    if text.contains("\\SimonTatham\\PuTTY\\Sessions\\") {
        Ok(from_putty(&text))
    } else if ending == "mxtsessions" || text.trim_start().starts_with("[Bookmarks") {
        Ok(from_moba(&text))
    } else if ending == "csv" {
        from_csv(&text)
    } else if let Some(found) = crate::import_ansible::from_inventory(name, &text) {
        Ok(found)
    } else {
        from_yaml(&text)
    }
}

/// Adds under `name`, or under `name 2`, `name 3` when two entries of the file share a name.
pub(crate) fn add(out: &mut Imported, name: &str, profile: Profile) {
    let mut key = name.to_string();
    let mut n = 2;
    while out.profiles.contains_key(&key) {
        key = format!("{name} {n}");
        n += 1;
    }
    out.profiles.insert(key, profile);
}

pub(crate) fn server(host: &str, user: &str, port: Option<u16>) -> Profile {
    let mut p = blank();
    p.kind = "ssh".into();
    // `user@host` in the host field is common in all these programs.
    let (named, host) = match host.rsplit_once('@') {
        Some((user, host)) => (user, host),
        None => ("", host),
    };
    p.host = Some(host.to_string());
    let user = if user.is_empty() { named } else { user };
    p.user = (!user.is_empty()).then(|| user.to_string());
    p.port = port.filter(|n| *n != 22 && *n != 0);
    p
}

/// `%20` and the like in the names of PuTTY's keys.
fn unescape(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = (bytes[i] == b'%')
            .then(|| name.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The values of one key of a registry export: texts and `dword:` numbers.
fn registry_value(raw: &str) -> Option<String> {
    if let Some(hex) = raw.strip_prefix("dword:") {
        return u32::from_str_radix(hex, 16).ok().map(|n| n.to_string());
    }
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\\\\", "\\").replace("\\\"", "\""))
}

fn from_putty(text: &str) -> Imported {
    let mut out = Imported::default();
    let mut sessions: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(path) = line.strip_prefix('[') {
            let name = path
                .trim_end_matches(']')
                .split_once("\\PuTTY\\Sessions\\")
                .map(|(_, name)| unescape(name));
            inside = name.is_some();
            sessions.extend(name.map(|n| (n, BTreeMap::new())));
        } else if inside
            && let Some((key, raw)) = line.split_once('=')
            && let Some(value) = registry_value(raw)
            && let Some((_, values)) = sessions.last_mut()
        {
            values.insert(key.trim_matches('"').to_string(), value);
        }
    }
    for (name, values) in sessions {
        // The defaults PuTTY starts a new session from are not a server.
        if name == "Default Settings" {
            continue;
        }
        let get = |key: &str| values.get(key).map(String::as_str).unwrap_or_default();
        let port = get("PortNumber").parse().ok();
        match get("Protocol") {
            "serial" if !get("SerialLine").is_empty() => {
                let mut p = blank();
                p.kind = "serial".into();
                p.device = Some(get("SerialLine").to_string());
                p.baud = get("SerialSpeed").parse().ok();
                add(&mut out, &name, p);
            }
            "telnet" if !get("HostName").is_empty() => {
                let mut p = blank();
                p.kind = "telnet".into();
                p.host = Some(get("HostName").to_string());
                p.port = port;
                add(&mut out, &name, p);
            }
            "ssh" | "" if !get("HostName").is_empty() => {
                let mut p = server(get("HostName"), get("UserName"), port);
                if !get("PublicKeyFile").is_empty() {
                    p.identity = vec![get("PublicKeyFile").to_string()];
                }
                p.forward_agent = (get("AgentFwd") == "1").then_some(true);
                p.forwards = get("PortForwardings")
                    .split(',')
                    .filter_map(putty_forward)
                    .collect();
                if !get("ProxyHost").is_empty() && !matches!(get("ProxyMethod"), "" | "0") {
                    out.notes
                        .push(format!("`{name}`: the proxy was not imported"));
                }
                add(&mut out, &name, p);
            }
            other => out.notes.push(format!("`{name}`: skipped ({other})")),
        }
    }
    out
}

/// `L8080=db:5432` to `127.0.0.1:8080:db:5432`; only local forwards exist here.
fn putty_forward(entry: &str) -> Option<String> {
    let rest = entry.trim_start_matches(['4', '6']).strip_prefix('L')?;
    let (from, to) = rest.split_once('=')?;
    let from = if from.contains(':') {
        from.to_string()
    } else {
        format!("127.0.0.1:{from}")
    };
    Some(format!("{from}:{to}"))
}

fn from_moba(text: &str) -> Imported {
    let mut out = Imported::default();
    let mut folder = String::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.starts_with("[Bookmarks");
            folder.clear();
            continue;
        }
        let Some((name, value)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        if name == "SubRep" {
            folder = value.replace('\\', "/");
            continue;
        }
        // `#109#0%host%port%user%...`: an icon number, then the fields of the session, the first
        // being its type (0 is SSH).
        let Some(fields) = value.split('#').nth(2) else {
            continue;
        };
        let fields: Vec<&str> = fields.split('%').collect();
        let [kind, host, rest @ ..] = fields.as_slice() else {
            continue;
        };
        if *kind != "0" || host.is_empty() {
            out.notes
                .push(format!("`{name}`: only SSH sessions are imported"));
            continue;
        }
        let port = rest.first().and_then(|p| p.parse().ok());
        let user = rest.get(1).copied().unwrap_or_default();
        // `<default>` and `<name>` in angle brackets are MobaXterm's saved logins, not names.
        let user = if user.starts_with('<') { "" } else { user };
        let mut p = server(host, user, port);
        // The key file, where the path says it is one.
        if let Some(key) = fields.get(14).filter(|k| k.contains(['\\', '/'])) {
            p.identity = vec![key.replace("_ProfileDir_", "~")];
        }
        p.group = (!folder.is_empty()).then(|| folder.clone());
        add(&mut out, name, p);
    }
    out
}

/// The rows of a CSV text: quoted fields, doubled quotes, `,` or `;` between fields.
fn rows(text: &str) -> Vec<Vec<String>> {
    let header = text.lines().next().unwrap_or_default();
    let between = if header.matches(';').count() > header.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut rows = Vec::new();
    let (mut row, mut field, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c if c == between && !quoted => row.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn from_csv(text: &str) -> Result<Imported> {
    let rows = rows(text);
    let mut rows = rows.into_iter();
    let header: Vec<String> = rows
        .next()
        .unwrap_or_default()
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    let column = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let Some(host) = column(&["host", "hostname", "address", "ip", "server"]) else {
        return Err(Error::Parse(
            "CSV: the first line must name the columns, and one of them must be `host`".into(),
        ));
    };
    let name = column(&["name", "label", "title", "session"]);
    let user = column(&["user", "username", "login"]);
    let port = column(&["port"]);
    let group = column(&["group", "folder"]);
    let key = column(&["key", "identity", "identityfile", "keyfile"]);
    let jump = column(&["jump", "jumphost", "proxyjump"]);
    let mut out = Imported::default();
    if column(&["password", "pass"]).is_some() {
        out.notes
            .push("Passwords were not imported; add them to the vault".into());
    }
    for row in rows {
        let get = |at: Option<usize>| {
            at.and_then(|i| row.get(i))
                .map(|v| v.trim())
                .unwrap_or_default()
        };
        let address = get(Some(host));
        if address.is_empty() {
            continue;
        }
        let mut p = server(address, get(user), get(port).parse().ok());
        let text = |at| Some(get(at).to_string()).filter(|v| !v.is_empty());
        p.group = text(group);
        p.jump = text(jump);
        p.identity = text(key).into_iter().collect();
        let called = match get(name) {
            "" => address,
            name => name,
        };
        add(&mut out, called, p);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_putty_registry_export_gives_its_servers() {
        let reg = r#"Windows Registry Editor Version 5.00

[HKEY_CURRENT_USER\Software\SimonTatham\PuTTY\Sessions\Default%20Settings]
"HostName"=""

[HKEY_CURRENT_USER\Software\SimonTatham\PuTTY\Sessions\Web%20one]
"HostName"="admin@web.example.com"
"PortNumber"=dword:00000899
"Protocol"="ssh"
"PublicKeyFile"="C:\\keys\\web.ppk"
"AgentFwd"=dword:00000001
"PortForwardings"="L8080=db:5432,R1=x:2,4L127.0.0.2:9=y:9"
"#;
        // As PuTTY's export is saved: UTF-16 with a mark at the start.
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(reg.encode_utf16().flat_map(u16::to_le_bytes));
        let got = from_file("putty.reg", &bytes).expect("read");
        assert_eq!(got.profiles.len(), 1);
        let p = &got.profiles["Web one"];
        assert_eq!(p.host.as_deref(), Some("web.example.com"));
        assert_eq!(p.user.as_deref(), Some("admin"));
        assert_eq!(p.port, Some(2201));
        assert_eq!(p.identity, ["C:\\keys\\web.ppk"]);
        assert_eq!(p.forward_agent, Some(true));
        assert_eq!(p.forwards, ["127.0.0.1:8080:db:5432", "127.0.0.2:9:y:9"]);
    }

    #[test]
    fn a_mobaxterm_sessions_file_gives_its_ssh_servers_in_folders() {
        let file = "[Bookmarks]\r\nSubRep=\r\nImgNum=42\r\nbox=#109#0%box.lan%22%root%%-1%-1%%%%%0%0%0%_ProfileDir_\\.ssh\\id_ed25519%%-1%0#MobaFont%10#0#\r\n[Bookmarks_1]\r\nSubRep=Work\\Db\r\ndb=#109#0%10.0.0.5%2222%<default>%%-1#x\r\nwin=#91#4%10.0.0.9%3389%me#x\r\n";
        let got = from_file("all.mxtsessions", file.as_bytes()).expect("read");
        assert_eq!(got.profiles.len(), 2);
        let first = &got.profiles["box"];
        assert_eq!(first.user.as_deref(), Some("root"));
        assert_eq!(first.port, None);
        assert_eq!(first.identity, ["~\\.ssh\\id_ed25519"]);
        let db = &got.profiles["db"];
        assert_eq!(db.group.as_deref(), Some("Work/Db"));
        assert_eq!((db.port, db.user.as_deref()), (Some(2222), None));
        assert_eq!(got.notes.len(), 1);
    }

    #[test]
    fn a_table_gives_a_server_a_row() {
        let csv = "Name;Host;User;Port;Group;Jump;Password\n\"a; \"\"b\"\"\";one.example;me;22;prod;gate;secret\n;two.example;;2022;;;\n;;x;;;;\n";
        let got = from_file("servers.csv", csv.as_bytes()).expect("read");
        assert_eq!(got.profiles.len(), 2);
        let first = &got.profiles["a; \"b\""];
        assert_eq!(first.group.as_deref(), Some("prod"));
        assert_eq!(first.jump.as_deref(), Some("gate"));
        assert_eq!(got.profiles["two.example"].port, Some(2022));
        assert!(!format!("{:?}", got.profiles).contains("secret"));
        assert!(from_file("x.csv", b"a,b\n1,2\n").is_err());
    }
}
