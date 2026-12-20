//! Which server keys to trust. Strict: an unknown host is asked about, a changed key is refused.

use std::path::PathBuf;

use russh::keys::{HashAlg, PublicKey, known_hosts};

/// What the stores say about a server key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Seen before with this key.
    Known,
    /// Never seen.
    Unknown,
    /// Seen before with a different key: possibly an attack.
    Changed,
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
        } else {
            Verdict::Unknown
        }
    }

    /// Remembers a key the user accepted.
    pub fn learn(&self, host: &str, port: u16, key: &PublicKey) -> Result<(), String> {
        known_hosts::learn_known_hosts_path(host, port, key, &self.ours).map_err(|e| e.to_string())
    }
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
