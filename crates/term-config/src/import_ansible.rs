//! Reads an Ansible inventory, in its INI or YAML form. Only what is written in the file is
//! taken: host and group variables kept in other files are not looked for, and vault-encrypted
//! values and passwords are never read.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::import_other::{add, server};
use crate::{Imported, Profile};

/// Most hosts one pattern such as `web[001:999]` may stand for.
const MOST: u32 = 500;

type Vars = BTreeMap<String, String>;

/// `None` when the text is not an inventory.
pub(crate) fn from_inventory(name: &str, text: &str) -> Option<Imported> {
    let file = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .to_lowercase();
    let ending = file.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    match ending {
        "yaml" | "yml" => from_yaml(text),
        "ini" => from_ini(text),
        "" => from_yaml(text).or_else(|| from_ini(text)),
        _ => None,
    }
}

fn profile(host: &str, vars: &Vars, group: Option<&str>) -> Profile {
    let get = |names: [&str; 2]| {
        names
            .iter()
            .find_map(|n| vars.get(*n))
            .map(String::as_str)
            // A value Ansible would work out cannot be worked out here.
            .filter(|v| !v.contains("{{"))
    };
    let address = get(["ansible_host", "ansible_ssh_host"]).unwrap_or(host);
    let user = get(["ansible_user", "ansible_ssh_user"]).unwrap_or_default();
    let port = get(["ansible_port", "ansible_ssh_port"]).and_then(|p| p.parse().ok());
    let mut p = server(address, user, port);
    p.identity = get(["ansible_ssh_private_key_file", "ansible_private_key_file"])
        .map(|k| vec![k.to_string()])
        .unwrap_or_default();
    p.group = group
        .filter(|g| !matches!(*g, "all" | "ungrouped"))
        .map(str::to_string);
    p
}

/// `web[01:03].lan` to its three names, `db-[a:c]` and `n[01:10:4]` (every fourth) likewise;
/// a name without a range is itself.
fn expand(pattern: &str) -> Vec<String> {
    let parts = pattern.split_once('[').and_then(|(head, rest)| {
        let (range, tail) = rest.split_once(']')?;
        let mut numbers = range.split(':');
        let (from, to) = (numbers.next()?, numbers.next()?);
        let step: usize = numbers.next().map_or(Some(1), |s| s.parse().ok())?;
        if step == 0 {
            return None;
        }
        let names: Vec<String> = match (from.parse::<u32>(), to.parse::<u32>()) {
            (Ok(first), Ok(last)) => {
                let width = from.len();
                (last >= first && last - first < MOST).then(|| {
                    (first..=last)
                        .step_by(step)
                        .map(|n| format!("{n:0width$}"))
                        .collect()
                })?
            }
            _ => {
                let letter = |s: &str| {
                    let mut c = s.chars();
                    c.next()
                        .filter(|l| l.is_ascii_alphabetic() && c.next().is_none())
                };
                let (first, last) = (letter(from)?, letter(to)?);
                (first <= last && first.is_ascii_lowercase() == last.is_ascii_lowercase())
                    .then(|| (first..=last).step_by(step).map(String::from).collect())?
            }
        };
        Some(
            names
                .iter()
                .flat_map(|n| expand(&format!("{head}{n}{tail}")))
                .take(MOST as usize)
                .collect::<Vec<_>>(),
        )
    });
    parts.unwrap_or_else(|| vec![pattern.to_string()])
}

/// `name:2200` is a name and its port. An address with more colons is left alone.
fn with_port(pattern: &str) -> (&str, Option<&str>) {
    let after = pattern.rfind(']').map_or(0, |i| i + 1);
    match pattern[after..].split_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() && !pattern[..after].contains("::") => {
            (&pattern[..after + name.len()], Some(port))
        }
        _ => (pattern, None),
    }
}

/// How far below the top a group is: the settings of a group beat those of its parents.
fn depth(group: &str, parents: &BTreeMap<String, Vec<String>>, limit: u8) -> u8 {
    if limit == 0 {
        return 0;
    }
    parents
        .get(group)
        .into_iter()
        .flatten()
        .map(|p| 1 + depth(p, parents, limit - 1))
        .max()
        .unwrap_or(0)
}

/// `group` and every group it is inside.
fn lineage(group: &str, parents: &BTreeMap<String, Vec<String>>, found: &mut Vec<String>) {
    if found.iter().any(|g| g == group) {
        return;
    }
    found.push(group.to_string());
    for parent in parents.get(group).into_iter().flatten() {
        lineage(parent, parents, found);
    }
}

/// The words of a host line; quotes keep spaces inside a value.
fn words(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quote) = (Vec::new(), String::new(), None);
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') if word.is_empty() => break,
            (None, c) if c.is_whitespace() => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
            }
            (_, c) => word.push(c),
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

fn from_ini(text: &str) -> Option<Imported> {
    let mut hosts: Vec<(String, Vars, String)> = Vec::new();
    let mut group_vars: BTreeMap<String, Vars> = BTreeMap::new();
    let mut parents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let (mut group, mut kind) = (String::new(), String::new());
    let mut sections = 0;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(head) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let (name, what) = head.split_once(':').unwrap_or((head, ""));
            (group, kind) = (name.to_string(), what.to_string());
            sections += 1;
            continue;
        }
        match kind.as_str() {
            "vars" => {
                let (key, value) = line.split_once('=')?;
                let value = value.trim().trim_matches(['"', '\'']);
                group_vars
                    .entry(group.clone())
                    .or_default()
                    .insert(key.trim().to_string(), value.to_string());
            }
            "children" => parents
                .entry(line.to_string())
                .or_default()
                .push(group.clone()),
            "" => {
                let words = words(line);
                let Some((first, rest)) = words.split_first() else {
                    continue;
                };
                let vars: Vars = rest
                    .iter()
                    .filter_map(|w| w.split_once('='))
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect();
                // Anything else on the line means this is some other kind of file.
                if vars.len() != rest.len() || first.contains('=') {
                    return None;
                }
                let (pattern, port) = with_port(first);
                let mut vars = vars;
                if let Some(port) = port {
                    vars.entry("ansible_port".to_string())
                        .or_insert_with(|| port.to_string());
                }
                for host in expand(pattern) {
                    hosts.push((host, vars.clone(), group.clone()));
                }
            }
            _ => return None,
        }
    }
    let known = hosts
        .iter()
        .any(|(_, v, _)| v.keys().any(|k| k.starts_with("ansible_")));
    if hosts.is_empty() || (sections == 0 && !known) {
        return None;
    }
    let mut out = Imported::default();
    let mut seen = std::collections::BTreeSet::new();
    for (host, _, group) in &hosts {
        // A host listed in several groups is one server: the first group names it.
        if !seen.insert(host.clone()) {
            continue;
        }
        // Every group it is listed in, with their parents; deeper ones are applied later.
        let (mut within, mut listed) = (Vec::new(), Vars::new());
        for (name, more, group) in &hosts {
            if name == host {
                lineage(group, &parents, &mut within);
                listed.extend(more.clone());
            }
        }
        within.sort_by_key(|g| (depth(g, &parents, 16), g.clone()));
        let mut vars = group_vars.get("all").cloned().unwrap_or_default();
        for group in &within {
            vars.extend(group_vars.get(group).cloned().unwrap_or_default());
        }
        vars.extend(listed);
        let group = Some(group.as_str()).filter(|g| !g.is_empty());
        add(&mut out, host, profile(host, &vars, group));
    }
    Some(out)
}

fn scalars(value: Option<&Value>) -> Vars {
    value
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| match v {
            Value::String(s) => Some((k.clone(), s.clone())),
            Value::Number(n) => Some((k.clone(), n.to_string())),
            _ => None,
        })
        .collect()
}

fn walk(
    name: &str,
    group: &Value,
    inherited: &Vars,
    seen: &mut std::collections::BTreeSet<String>,
    out: &mut Imported,
    depth: u8,
) {
    let mut vars = inherited.clone();
    vars.extend(scalars(group.get("vars")));
    for (host, own) in group
        .get("hosts")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let (pattern, port) = with_port(host);
        let mut all = vars.clone();
        if let Some(port) = port {
            all.insert("ansible_port".to_string(), port.to_string());
        }
        all.extend(scalars(Some(own)));
        for one in expand(pattern) {
            if seen.insert(one.clone()) {
                let p = profile(&one, &all, Some(name));
                add(out, &one, p);
            }
        }
    }
    if depth > 0 {
        for (child, value) in group
            .get("children")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            walk(child, value, &vars, seen, out, depth - 1);
        }
    }
}

fn from_yaml(text: &str) -> Option<Imported> {
    let doc: Value = serde_saphyr::from_str(text).ok()?;
    let top = doc.as_object()?;
    let is_group = |v: &Value| v.get("hosts").is_some() || v.get("children").is_some();
    if top.contains_key("profiles") || !top.values().any(is_group) {
        return None;
    }
    let mut out = Imported::default();
    let mut seen = std::collections::BTreeSet::new();
    // `all` first, so that its variables reach the groups inside it.
    let inherited = scalars(top.get("all").and_then(|a| a.get("vars")));
    for (name, group) in top {
        walk(name, group, &inherited, &mut seen, &mut out, 8);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ini_inventory_gives_its_hosts_with_group_settings() {
        let ini = "bastion ansible_host=1.2.3.4\n# note\n[web]\nweb[01:03].lan\n[db]\ndb ansible_host=10.0.0.5 ansible_port=2222 ansible_ssh_private_key_file='~/.ssh/db key'\n[db:vars]\nansible_user=postgres\n[all:vars]\nansible_user=deploy\n[prod:children]\nweb\n";
        let got = from_inventory("/etc/ansible/hosts", ini).expect("an inventory");
        assert_eq!(got.profiles.len(), 5);
        assert_eq!(got.profiles["web02.lan"].group.as_deref(), Some("web"));
        assert_eq!(got.profiles["web02.lan"].user.as_deref(), Some("deploy"));
        let db = &got.profiles["db"];
        assert_eq!(db.host.as_deref(), Some("10.0.0.5"));
        assert_eq!(
            (db.port, db.user.as_deref()),
            (Some(2222), Some("postgres"))
        );
        assert_eq!(db.identity, ["~/.ssh/db key"]);
        assert_eq!(got.profiles["bastion"].group, None);
    }

    #[test]
    fn a_yaml_inventory_is_told_from_other_yaml() {
        let yaml = "all:\n  vars:\n    ansible_user: ops\n  hosts:\n    one:\n  children:\n    web:\n      hosts:\n        two:\n          ansible_host: 10.1.1.2\n          ansible_port: 2200\n          ansible_password: hunter2\n        three:\n          ansible_host: \"{{ lookup }}\"\n";
        let got = from_inventory("inventory.yml", yaml).expect("an inventory");
        assert_eq!(got.profiles.len(), 3);
        assert_eq!(got.profiles["one"].user.as_deref(), Some("ops"));
        assert_eq!(got.profiles["two"].port, Some(2200));
        assert_eq!(got.profiles["two"].group.as_deref(), Some("web"));
        assert_eq!(got.profiles["three"].host.as_deref(), Some("three"));
        assert!(!format!("{:?}", got.profiles).contains("hunter2"));
        assert!(from_inventory("config.yaml", "profiles: []\n").is_none());
        assert!(from_inventory("x.ini", "[core]\neditor = vim\n").is_none());
    }

    #[test]
    fn ranges_ports_and_parent_groups_read_as_ansible_reads_them() {
        let ini = "[web]\napp1\n[db]\ndb-[a:c].lan\nnode[01:10:4]\npg1:2200\n[web:vars]\nansible_user=deploy\n[prod:children]\nweb\ndb\n[prod:vars]\nansible_port=22022\nansible_user=prod\n";
        let got = from_inventory("hosts.ini", ini).expect("an inventory");
        let of = |name: &str| {
            let p = &got.profiles[name];
            (p.user.clone().unwrap_or_default(), p.port)
        };
        assert_eq!(of("app1"), ("deploy".to_string(), Some(22022)));
        assert_eq!(of("db-b.lan"), ("prod".to_string(), Some(22022)));
        assert_eq!(of("node09"), ("prod".to_string(), Some(22022)));
        // The port beside a name beats that of its groups.
        assert_eq!(of("pg1"), ("prod".to_string(), Some(2200)));
        assert_eq!(got.profiles.len(), 8);
        assert_eq!(expand("h[1:2][a:b]"), ["h1a", "h1b", "h2a", "h2b"]);
        assert_eq!(with_port("fe80::1"), ("fe80::1", None));
    }
}
