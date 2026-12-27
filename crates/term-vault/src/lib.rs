//! An encrypted vault for passwords and passphrases.
//!
//! The file holds a small header (format, key-derivation settings, salt, nonce) followed by the
//! entries, encrypted with ChaCha20-Poly1305 under a key made from the passphrase with Argon2id.
//! The header is authenticated too, so changing it makes opening fail. The file is private to
//! the user (mode 0600) and secrets are wiped from memory when dropped.
#![cfg_attr(test, allow(clippy::expect_used))]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

const MAGIC: &[u8; 8] = b"TWVAULT1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const HEADER_LEN: usize = 8 + 12 + SALT_LEN + NONCE_LEN;

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The passphrase is wrong, or the file was changed.
    #[error("wrong passphrase, or the vault file was modified")]
    WrongPassphrase,
    /// The file is not a vault, or is damaged.
    #[error("{0} is not a valid vault file")]
    Corrupt(PathBuf),
    /// A vault already exists at the place where one should be created.
    #[error("a vault already exists at {0}")]
    Exists(PathBuf),
    /// There is no vault file yet.
    #[error("there is no vault at {0}")]
    Missing(PathBuf),
    /// The passphrase is empty.
    #[error("the passphrase must not be empty")]
    EmptyPassphrase,
    /// No entry has this name.
    #[error("no entry called `{0}`")]
    NoEntry(String),
    /// Reading or writing the file failed.
    #[error(transparent)]
    File(#[from] term_config::Error),
    /// The system could not provide randomness, or the key derivation failed.
    #[error("cryptography failed: {0}")]
    Crypto(String),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, Error>;

/// Cost of turning a passphrase into a key. Stronger is slower to open and to attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfCost {
    /// Memory in KiB.
    pub memory_kib: u32,
    /// Passes over the memory.
    pub passes: u32,
    /// Parallel lanes.
    pub lanes: u32,
}

impl KdfCost {
    /// The setting for real use: 64 MiB, 3 passes.
    pub const STRONG: KdfCost = KdfCost {
        memory_kib: 64 * 1024,
        passes: 3,
        lanes: 1,
    };
    /// Fast, for tests only.
    pub const TESTING: KdfCost = KdfCost {
        memory_kib: 8,
        passes: 1,
        lanes: 1,
    };
}

/// What an entry is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A login password.
    Password,
    /// The passphrase of a private key.
    Passphrase,
    /// Any other secret text.
    Note,
}

/// One stored secret.
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    /// What it is for.
    pub kind: Kind,
    /// The secret itself. Wiped when dropped.
    pub value: Zeroizing<String>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the secret.
        f.debug_struct("Entry")
            .field("kind", &self.kind)
            .field("value", &"<hidden>")
            .finish()
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Contents {
    entries: BTreeMap<String, Entry>,
}

/// An open vault.
pub struct Vault {
    path: PathBuf,
    cost: KdfCost,
    key: Zeroizing<[u8; 32]>,
    salt: [u8; SALT_LEN],
    contents: Contents,
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| Error::Crypto(e.to_string()))?;
    Ok(b)
}

fn nonce_of(bytes: &[u8]) -> Result<Nonce> {
    Nonce::try_from(bytes).map_err(|_| Error::Crypto("bad nonce length".into()))
}

fn derive(passphrase: &str, salt: &[u8], cost: KdfCost) -> Result<Zeroizing<[u8; 32]>> {
    let params = Params::new(cost.memory_kib, cost.passes, cost.lanes, Some(32))
        .map_err(|e| Error::Crypto(e.to_string()))?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), salt, key.as_mut())
        .map_err(|e| Error::Crypto(e.to_string()))?;
    Ok(key)
}

impl Vault {
    /// Creates a new, empty vault file. Refuses to replace an existing one.
    pub fn create(path: &Path, passphrase: &str, cost: KdfCost) -> Result<Vault> {
        if passphrase.is_empty() {
            return Err(Error::EmptyPassphrase);
        }
        if path.exists() {
            return Err(Error::Exists(path.to_path_buf()));
        }
        let salt = random::<SALT_LEN>()?;
        let vault = Vault {
            path: path.to_path_buf(),
            cost,
            key: derive(passphrase, &salt, cost)?,
            salt,
            contents: Contents::default(),
        };
        vault.save()?;
        Ok(vault)
    }

    /// Opens an existing vault.
    pub fn open(path: &Path, passphrase: &str) -> Result<Vault> {
        let bytes = term_config::read_private_bytes(path)?
            .ok_or_else(|| Error::Missing(path.to_path_buf()))?;
        let corrupt = || Error::Corrupt(path.to_path_buf());
        if bytes.len() < HEADER_LEN + 16 || &bytes[..8] != MAGIC {
            return Err(corrupt());
        }
        let field = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let cost = KdfCost {
            memory_kib: field(8),
            passes: field(12),
            lanes: field(16),
        };
        // A damaged or hostile header must not make us allocate gigabytes.
        if cost.memory_kib > 1024 * 1024
            || cost.passes == 0
            || cost.passes > 100
            || cost.lanes == 0
            || cost.lanes > 16
        {
            return Err(corrupt());
        }
        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&bytes[20..20 + SALT_LEN]);
        let nonce = &bytes[20 + SALT_LEN..HEADER_LEN];
        let key = derive(passphrase, &salt, cost)?;
        let cipher = ChaCha20Poly1305::new_from_slice(key.as_ref())
            .map_err(|e| Error::Crypto(e.to_string()))?;
        let plain = cipher
            .decrypt(
                &nonce_of(nonce)?,
                Payload {
                    msg: &bytes[HEADER_LEN..],
                    aad: &bytes[..HEADER_LEN],
                },
            )
            .map(Zeroizing::new)
            .map_err(|_| Error::WrongPassphrase)?;
        let contents: Contents = serde_json::from_slice(&plain).map_err(|_| corrupt())?;
        Ok(Vault {
            path: path.to_path_buf(),
            cost,
            key,
            salt,
            contents,
        })
    }

    /// Writes the vault, with a fresh nonce every time.
    pub fn save(&self) -> Result<()> {
        let nonce = random::<NONCE_LEN>()?;
        let mut header = Vec::with_capacity(HEADER_LEN);
        header.extend_from_slice(MAGIC);
        for v in [self.cost.memory_kib, self.cost.passes, self.cost.lanes] {
            header.extend_from_slice(&v.to_le_bytes());
        }
        header.extend_from_slice(&self.salt);
        header.extend_from_slice(&nonce);
        let plain = Zeroizing::new(
            serde_json::to_vec(&self.contents).map_err(|e| Error::Crypto(e.to_string()))?,
        );
        let cipher = ChaCha20Poly1305::new_from_slice(self.key.as_ref())
            .map_err(|e| Error::Crypto(e.to_string()))?;
        let sealed = cipher
            .encrypt(
                &nonce_of(&nonce)?,
                Payload {
                    msg: &plain,
                    aad: &header,
                },
            )
            .map_err(|e| Error::Crypto(e.to_string()))?;
        header.extend_from_slice(&sealed);
        term_config::write_private_bytes(&self.path, &header)?;
        Ok(())
    }

    /// The names of all entries, sorted.
    pub fn names(&self) -> Vec<&str> {
        self.contents.entries.keys().map(String::as_str).collect()
    }

    /// The kind of an entry, without touching its secret.
    pub fn kind(&self, name: &str) -> Option<Kind> {
        self.contents.entries.get(name).map(|e| e.kind)
    }

    /// The secret of an entry.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.contents.entries.get(name).map(|e| e.value.as_str())
    }

    /// Adds or replaces an entry and saves.
    pub fn set(&mut self, name: &str, kind: Kind, value: &str) -> Result<()> {
        self.contents.entries.insert(
            name.to_string(),
            Entry {
                kind,
                value: Zeroizing::new(value.to_string()),
            },
        );
        self.save()
    }

    /// Removes an entry and saves.
    pub fn remove(&mut self, name: &str) -> Result<()> {
        if self.contents.entries.remove(name).is_none() {
            return Err(Error::NoEntry(name.to_string()));
        }
        self.save()
    }

    /// Writes a copy of the vault to `path`, encrypted under its own passphrase: for moving the
    /// secrets to another machine or keeping a backup. Refuses to replace an existing file.
    pub fn export_to(&self, path: &Path, passphrase: &str) -> Result<()> {
        let mut copy = Vault::create(path, passphrase, self.cost)?;
        copy.contents.entries.clone_from(&self.contents.entries);
        copy.save()
    }

    /// Adds the entries of an exported vault. Entries that already exist here are kept as they are.
    /// Returns how many were added and how many were skipped.
    pub fn import_from(&mut self, path: &Path, passphrase: &str) -> Result<(usize, usize)> {
        let other = Vault::open(path, passphrase)?;
        let (mut added, mut skipped) = (0, 0);
        for (name, entry) in &other.contents.entries {
            if self.contents.entries.contains_key(name) {
                skipped += 1;
            } else {
                self.contents.entries.insert(name.clone(), entry.clone());
                added += 1;
            }
        }
        if added > 0 {
            self.save()?;
        }
        Ok((added, skipped))
    }

    /// Re-encrypts the vault under a new passphrase (and a new salt).
    pub fn change_passphrase(&mut self, new: &str) -> Result<()> {
        if new.is_empty() {
            return Err(Error::EmptyPassphrase);
        }
        let salt = random::<SALT_LEN>()?;
        self.key = derive(new, &salt, self.cost)?;
        self.salt = salt;
        self.save()
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        self.salt.zeroize();
    }
}

/// Somewhere to keep the vault passphrase so that unlocking needs no typing: the system keychain
/// in the app, memory in tests.
pub trait PassphraseStore {
    /// The saved passphrase, if there is one.
    fn load(&self) -> Option<Zeroizing<String>>;
    /// Saves it.
    fn save(&self, passphrase: &str) -> Result<()>;
    /// Forgets it.
    fn forget(&self);
}

/// The system keychain (macOS Keychain, Windows Credential Manager, the Secret Service on Linux).
pub struct Keychain {
    account: String,
}

impl Keychain {
    /// The entry for the vault at `path`: one per vault file.
    pub fn for_vault(path: &Path) -> Keychain {
        Keychain {
            account: path.display().to_string(),
        }
    }

    fn entry(&self) -> std::result::Result<keyring_core::Entry, keyring_core::Error> {
        // Chosen once; without one (no secret service running) every use says so.
        static CHOSEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*CHOSEN.get_or_init(choose_store) {
            return Err(keyring_core::Error::NoDefaultStore);
        }
        keyring_core::Entry::new("Tessarum vault", &self.account)
    }
}

/// Tells the keychain library which of the system's stores to use.
fn choose_store() -> bool {
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new();
    #[cfg(windows)]
    let store = windows_native_keyring_store::Store::new();
    #[cfg(all(unix, not(target_os = "macos")))]
    let store = dbus_secret_service_keyring_store::Store::new();
    match store {
        Ok(store) => {
            keyring_core::set_default_store(store);
            true
        }
        Err(_) => false,
    }
}

impl PassphraseStore for Keychain {
    fn load(&self) -> Option<Zeroizing<String>> {
        self.entry().ok()?.get_password().ok().map(Zeroizing::new)
    }

    fn save(&self, passphrase: &str) -> Result<()> {
        self.entry()
            .and_then(|e| e.set_password(passphrase))
            .map_err(|e| Error::Crypto(format!("the system keychain refused it: {e}")))
    }

    fn forget(&self) {
        if let Ok(e) = self.entry() {
            let _ = e.delete_credential();
        }
    }
}

/// Opens the vault with the passphrase from the store. A saved passphrase that no longer fits (the
/// vault was changed elsewhere) is forgotten. `None` when nothing was saved or it did not fit.
pub fn open_with_store(path: &Path, store: &dyn PassphraseStore) -> Option<Vault> {
    let pass = store.load()?;
    match Vault::open(path, &pass) {
        Ok(v) => Some(v),
        Err(Error::WrongPassphrase) => {
            store.forget();
            None
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("dir");
        let p = dir.path().join("sub/vault.bin");
        (dir, p)
    }

    #[test]
    fn entries_survive_closing_and_reopening() {
        let (_d, p) = path();
        let mut v = Vault::create(&p, "correct horse", KdfCost::TESTING).expect("create");
        v.set("work", Kind::Password, "s3cret ünï").expect("set");
        v.set("key", Kind::Passphrase, "p@ss").expect("set");
        drop(v);
        let v = Vault::open(&p, "correct horse").expect("open");
        assert_eq!(v.names(), ["key", "work"]);
        assert_eq!(v.get("work"), Some("s3cret ünï"));
        assert_eq!(v.kind("key"), Some(Kind::Passphrase));
        assert_eq!(v.get("absent"), None);
    }

    #[test]
    fn an_export_opens_with_its_own_passphrase_and_imports_without_overwriting() {
        let (d, p) = path();
        let mut v = Vault::create(&p, "mine", KdfCost::TESTING).expect("create");
        v.set("a", Kind::Password, "one").expect("set");
        v.set("b", Kind::Note, "two").expect("set");
        let out = d.path().join("backup.bin");
        v.export_to(&out, "backup pass").expect("export");
        assert!(matches!(
            Vault::open(&out, "mine"),
            Err(Error::WrongPassphrase)
        ));
        assert!(matches!(v.export_to(&out, "x"), Err(Error::Exists(_))));
        let copy = Vault::open(&out, "backup pass").expect("open copy");
        assert_eq!(copy.get("b"), Some("two"));

        let other = d.path().join("other/vault.bin");
        let mut w = Vault::create(&other, "theirs", KdfCost::TESTING).expect("create");
        w.set("a", Kind::Password, "different").expect("set");
        assert_eq!(w.import_from(&out, "backup pass").expect("import"), (1, 1));
        assert_eq!(w.get("a"), Some("different"), "an existing entry is kept");
        assert_eq!(w.get("b"), Some("two"));
        drop(w);
        assert_eq!(
            Vault::open(&other, "theirs").expect("reopen").names(),
            ["a", "b"]
        );
        assert!(w_import_fails(&other, &out));
    }

    fn w_import_fails(own: &Path, export: &Path) -> bool {
        let mut v = Vault::open(own, "theirs").expect("open");
        v.import_from(export, "wrong").is_err()
    }

    #[derive(Default)]
    struct Memory(std::sync::Mutex<Option<String>>);

    impl PassphraseStore for Memory {
        fn load(&self) -> Option<Zeroizing<String>> {
            self.0.lock().expect("lock").clone().map(Zeroizing::new)
        }
        fn save(&self, p: &str) -> Result<()> {
            *self.0.lock().expect("lock") = Some(p.to_string());
            Ok(())
        }
        fn forget(&self) {
            *self.0.lock().expect("lock") = None;
        }
    }

    #[test]
    fn a_saved_passphrase_opens_the_vault_and_a_stale_one_is_forgotten() {
        let (_d, p) = path();
        Vault::create(&p, "right", KdfCost::TESTING).expect("create");
        let store = Memory::default();
        assert!(open_with_store(&p, &store).is_none(), "nothing saved yet");
        store.save("right").expect("save");
        assert!(open_with_store(&p, &store).is_some());
        store.save("stale").expect("save");
        assert!(open_with_store(&p, &store).is_none());
        assert!(store.load().is_none(), "the stale passphrase is gone");
        // A missing file does not wipe a good passphrase.
        store.save("right").expect("save");
        assert!(open_with_store(&p.with_file_name("absent.bin"), &store).is_none());
        assert!(store.load().is_some());
    }

    #[test]
    fn a_wrong_passphrase_is_refused() {
        let (_d, p) = path();
        Vault::create(&p, "right", KdfCost::TESTING).expect("create");
        assert!(matches!(
            Vault::open(&p, "wrong"),
            Err(Error::WrongPassphrase)
        ));
        assert!(matches!(Vault::open(&p, ""), Err(Error::WrongPassphrase)));
    }

    #[test]
    fn the_file_does_not_contain_the_secret_and_changes_every_save() {
        let (_d, p) = path();
        let mut v = Vault::create(&p, "pw", KdfCost::TESTING).expect("create");
        v.set("a", Kind::Password, "UNIQUE-SECRET-VALUE")
            .expect("set");
        let first = std::fs::read(&p).expect("read");
        assert!(!first.windows(19).any(|w| w == b"UNIQUE-SECRET-VALUE"));
        assert!(!first.windows(1).all(|w| w == [0]));
        v.save().expect("save");
        let second = std::fs::read(&p).expect("read");
        assert_ne!(first, second, "a fresh nonce makes each save different");
    }

    #[test]
    fn tampering_anywhere_is_detected() {
        let (_d, p) = path();
        let mut v = Vault::create(&p, "pw", KdfCost::TESTING).expect("create");
        v.set("a", Kind::Note, "x").expect("set");
        drop(v);
        let good = std::fs::read(&p).expect("read");
        // Header bytes (cost, salt, nonce) and ciphertext bytes: flipping any must fail to open.
        for i in [9, 13, 21, 40, HEADER_LEN, good.len() - 1] {
            let mut bad = good.clone();
            bad[i] ^= 0x01;
            term_config::write_private_bytes(&p, &bad).expect("write");
            assert!(Vault::open(&p, "pw").is_err(), "byte {i}");
        }
        // Not a vault at all, and too short.
        term_config::write_private_bytes(&p, b"hello world, not a vault, hello world....")
            .expect("write");
        assert!(matches!(Vault::open(&p, "pw"), Err(Error::Corrupt(_))));
        term_config::write_private_bytes(&p, b"x").expect("write");
        assert!(matches!(Vault::open(&p, "pw"), Err(Error::Corrupt(_))));
    }

    #[test]
    fn a_hostile_header_cannot_demand_huge_memory() {
        let (_d, p) = path();
        Vault::create(&p, "pw", KdfCost::TESTING).expect("create");
        let mut bytes = std::fs::read(&p).expect("read");
        bytes[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        term_config::write_private_bytes(&p, &bytes).expect("write");
        assert!(matches!(Vault::open(&p, "pw"), Err(Error::Corrupt(_))));
    }

    #[test]
    fn create_never_replaces_and_open_needs_a_file() {
        let (_d, p) = path();
        assert!(matches!(Vault::open(&p, "pw"), Err(Error::Missing(_))));
        assert!(matches!(
            Vault::create(&p, "", KdfCost::TESTING),
            Err(Error::EmptyPassphrase)
        ));
        Vault::create(&p, "pw", KdfCost::TESTING).expect("create");
        assert!(matches!(
            Vault::create(&p, "other", KdfCost::TESTING),
            Err(Error::Exists(_))
        ));
        assert!(Vault::open(&p, "pw").is_ok());
    }

    #[test]
    fn changing_the_passphrase_and_removing_entries() {
        let (_d, p) = path();
        let mut v = Vault::create(&p, "old", KdfCost::TESTING).expect("create");
        v.set("a", Kind::Password, "1").expect("set");
        v.set("b", Kind::Password, "2").expect("set");
        v.remove("a").expect("remove");
        assert!(matches!(v.remove("a"), Err(Error::NoEntry(_))));
        v.change_passphrase("new").expect("change");
        assert!(matches!(
            v.change_passphrase(""),
            Err(Error::EmptyPassphrase)
        ));
        drop(v);
        assert!(Vault::open(&p, "old").is_err());
        let v = Vault::open(&p, "new").expect("open");
        assert_eq!(v.names(), ["b"]);
    }

    #[test]
    fn the_debug_text_never_shows_a_secret() {
        let (_d, p) = path();
        let mut v = Vault::create(&p, "pw", KdfCost::TESTING).expect("create");
        v.set("a", Kind::Password, "TOPSECRET").expect("set");
        let shown = format!("{:?}", v.contents.entries["a"]);
        assert!(!shown.contains("TOPSECRET"), "{shown}");
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, p) = path();
        Vault::create(&p, "pw", KdfCost::TESTING).expect("create");
        assert_eq!(
            std::fs::metadata(&p).expect("meta").permissions().mode() & 0o777,
            0o600
        );
    }
}
