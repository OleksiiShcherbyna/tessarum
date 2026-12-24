//! Which server keys to trust. Strict: an unknown host is asked about, a changed key is refused,
//! and a key of a type not seen for a known host is asked about with a warning.

use std::path::PathBuf;
use term_api::i18n::tr;

use russh::keys::{Algorithm, Certificate, HashAlg, PublicKey, known_hosts};

/// What the stores say about a server key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Seen before with this key.
    Known,
    /// Never seen.
    Unknown,
    /// Seen before with a different key: possibly an attack.
    Changed,
    /// Seen before, but only with keys of other types than this one. A server that has added a
    /// key looks like this, and so does someone in between who wants to avoid `Changed`.
    OtherType,
}

/// Tessarum's own list of trusted servers, plus the user's OpenSSH list read-only.
#[derive(Debug, Clone)]
pub struct HostStore {
    ours: PathBuf,
    openssh: Option<PathBuf>,
}

impl HostStore {
    /// `ours` is written when the user accepts a new host. `openssh` (usually
    /// `~/.ssh/known_hosts`) is only read.
    pub fn new(ours: PathBuf, openssh: Option<PathBuf>) -> Self {
        Self { ours, openssh }
    }

    /// The usual places: `ours` and `~/.ssh/known_hosts`.
    pub fn with_default_openssh(ours: PathBuf) -> Self {
        let openssh = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|h| PathBuf::from(h).join(".ssh").join("known_hosts"));
        Self::new(ours, openssh)
    }

    /// Checks a key. A changed key in either list wins over a match in the other.
    pub fn verdict(&self, host: &str, port: u16, key: &PublicKey) -> Verdict {
        // A key somebody took back is refused like a changed one, whatever else lists it.
        if self
            .marked("@revoked", host, port)
            .iter()
            .any(|k| k.key_data() == key.key_data())
        {
            return Verdict::Changed;
        }
        let mut known = false;
        for path in std::iter::once(&self.ours).chain(self.openssh.iter()) {
            match known_hosts::check_known_hosts_path(host, port, key, path) {
                Ok(true) => known = true,
                Err(russh::keys::Error::KeyChanged { .. }) => return Verdict::Changed,
                _ => {}
            }
        }
        if known {
            Verdict::Known
        } else if self.recorded(host, port).is_empty() {
            Verdict::Unknown
        } else {
            Verdict::OtherType
        }
    }

    /// The types of the keys remembered for a host, so that the server can be asked for one of
    /// them first.
    pub fn recorded(&self, host: &str, port: u16) -> Vec<Algorithm> {
        std::iter::once(&self.ours)
            .chain(self.openssh.iter())
            .filter_map(|path| known_hosts::known_host_keys_path(host, port, path).ok())
            .flatten()
            .map(|(_, key)| key.algorithm())
            .collect()
    }

    /// Remembers a key the user accepted.
    pub fn learn(&self, host: &str, port: u16, key: &PublicKey) -> Result<(), String> {
        known_hosts::learn_known_hosts_path(host, port, key, &self.ours).map_err(|e| e.to_string())
    }
}

impl HostStore {
    /// The authorities trusted to vouch for this host: the `@cert-authority` lines of both lists
    /// whose pattern names it, without those a `@revoked` line takes back.
    pub fn authorities(&self, host: &str, port: u16) -> Vec<PublicKey> {
        let revoked = self.marked("@revoked", host, port);
        let mut trusted = self.marked("@cert-authority", host, port);
        trusted.retain(|k| !revoked.iter().any(|r| r.key_data() == k.key_data()));
        trusted
    }

    /// The keys of the lines that begin with `mark` and name this host, from both lists.
    fn marked(&self, mark: &str, host: &str, port: u16) -> Vec<PublicKey> {
        let name = if port == 22 {
            host.to_string()
        } else {
            format!("[{host}]:{port}")
        };
        let mut keys = Vec::new();
        for path in std::iter::once(&self.ours).chain(self.openssh.iter()) {
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            for line in text.lines() {
                let mut words = line.split_whitespace();
                let (Some(found), Some(hosts), Some(kind), Some(blob)) =
                    (words.next(), words.next(), words.next(), words.next())
                else {
                    continue;
                };
                if found == mark
                    && named(hosts, &name)
                    && let Ok(key) = PublicKey::from_openssh(&format!("{kind} {blob}"))
                {
                    keys.push(key);
                }
            }
        }
        keys
    }
}

/// Whether a `known_hosts` list of patterns (`*.example.com,!old.example.com`) names `host`.
fn named(patterns: &str, host: &str) -> bool {
    let mut yes = false;
    for p in patterns.split(',') {
        let (negated, p) = match p.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, p),
        };
        if wildcard(&p.to_ascii_lowercase(), &host.to_ascii_lowercase()) {
            if negated {
                return false;
            }
            yes = true;
        }
    }
    yes
}

/// `*` is any run of characters, `?` any one.
fn wildcard(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut i, mut j, mut star, mut back) = (0, 0, None, 0);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || (p[i] != '*' && p[i] == t[j])) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            back = j;
            i += 1;
        } else if let Some(s) = star {
            i = s + 1;
            back += 1;
            j = back;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// Whether a certificate a server showed proves it is `host`: a host certificate, signed by one
/// of `authorities`, in its time, and made out for this name.
pub fn check_host_certificate(
    cert: &Certificate,
    host: &str,
    authorities: &[PublicKey],
    now: u64,
) -> Result<(), &'static str> {
    if !cert.cert_type().is_host() {
        return Err(tr("it is not a host certificate"));
    }
    let prints: Vec<_> = authorities
        .iter()
        .map(|k| k.fingerprint(HashAlg::Sha256))
        .collect();
    cert.validate_at(now, &prints)
        .map_err(|_| tr("its authority is not trusted, or its time has passed or not yet come"))?;
    if !cert.critical_options().is_empty() {
        return Err(tr("it carries conditions this program does not know"));
    }
    if !cert
        .valid_principals()
        .iter()
        .any(|p| p.eq_ignore_ascii_case(host))
    {
        return Err(tr("it is made out for another name"));
    }
    Ok(())
}

/// `SHA256:...` as OpenSSH prints it.
pub fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::{Algorithm, PrivateKey};

    fn key() -> PublicKey {
        PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
            .expect("key")
            .public_key()
            .clone()
    }

    #[test]
    fn authorities_are_found_by_pattern_and_a_revoked_one_is_not() {
        assert!(named("*.example.com,!old.example.com", "web.Example.com"));
        assert!(!named("*.example.com,!old.example.com", "old.example.com"));
        assert!(!named("*.example.com", "example.org"));
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("known_hosts");
        let (a, b) = (key(), key());
        let text = |k: &PublicKey| k.to_openssh().expect("text");
        let lines = format!(
            "@cert-authority *.example.com {}\n@cert-authority * {}\n@revoked * {}\n",
            text(&a),
            text(&b),
            text(&b)
        );
        std::fs::write(&path, lines).expect("write");
        let store = HostStore::new(path, None);
        assert_eq!(store.authorities("web.example.com", 22).len(), 1);
        assert!(store.authorities("web.example.com", 2222).is_empty());
    }

    #[test]
    fn a_revoked_server_key_is_refused_even_when_another_line_lists_it() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("known_hosts");
        let a = key();
        let text = a.to_openssh().expect("text");
        std::fs::write(&path, format!("box {text}\n@revoked box {text}\n")).expect("write");
        let store = HostStore::new(path, None);
        assert_eq!(store.verdict("box", 22, &a), Verdict::Changed);
        assert_eq!(store.verdict("other", 22, &a), Verdict::Unknown);
    }

    #[test]
    fn unknown_then_known_then_changed() {
        let dir = tempfile::tempdir().expect("dir");
        let store = HostStore::new(dir.path().join("known_hosts"), None);
        let (a, b) = (key(), key());
        assert_eq!(store.verdict("example.org", 22, &a), Verdict::Unknown);
        store.learn("example.org", 22, &a).expect("learn");
        assert_eq!(store.verdict("example.org", 22, &a), Verdict::Known);
        assert_eq!(store.verdict("example.org", 22, &b), Verdict::Changed);
        // Another host or port is a different server.
        assert_eq!(store.verdict("example.org", 2222, &a), Verdict::Unknown);
        assert_eq!(store.verdict("other.org", 22, &a), Verdict::Unknown);
    }

    #[test]
    fn a_key_of_another_type_for_a_known_host_is_not_just_a_new_host() {
        let dir = tempfile::tempdir().expect("dir");
        let store = HostStore::new(dir.path().join("known_hosts"), None);
        let ecdsa = PrivateKey::random(
            &mut rand::rng(),
            Algorithm::Ecdsa {
                curve: russh::keys::EcdsaCurve::NistP256,
            },
        )
        .expect("key")
        .public_key()
        .clone();
        store.learn("box", 22, &key()).expect("learn");
        assert_eq!(store.verdict("box", 22, &ecdsa), Verdict::OtherType);
        assert_eq!(store.recorded("box", 22), [Algorithm::Ed25519]);
        // Once accepted, both are the server's own.
        store.learn("box", 22, &ecdsa).expect("learn");
        assert_eq!(store.verdict("box", 22, &ecdsa), Verdict::Known);
    }

    #[test]
    fn the_openssh_list_is_trusted_but_never_written() {
        let dir = tempfile::tempdir().expect("dir");
        let theirs = dir.path().join("ssh_known_hosts");
        let a = key();
        known_hosts::learn_known_hosts_path("box", 22, &a, &theirs).expect("learn");
        let before = std::fs::read_to_string(&theirs).expect("read");
        let store = HostStore::new(dir.path().join("ours"), Some(theirs.clone()));
        assert_eq!(store.verdict("box", 22, &a), Verdict::Known);
        assert_eq!(store.verdict("box", 22, &key()), Verdict::Changed);
        store.learn("new", 22, &a).expect("learn");
        assert_eq!(std::fs::read_to_string(&theirs).expect("read"), before);
    }

    #[test]
    fn fingerprints_look_like_openssh_prints_them() {
        let f = fingerprint(&key());
        assert!(f.starts_with("SHA256:") && f.len() > 40, "{f}");
    }
}
