//! Typed errors of the module system.

use thiserror::Error;

/// What can go wrong when modules register or open connections.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    /// Two modules use the same id.
    #[error("module `{0}` is already registered")]
    DuplicateModule(String),
    /// Two profile kinds use the same id.
    #[error("profile kind `{0}` is already registered")]
    DuplicateKind(String),
    /// Two commands use the same id.
    #[error("command `{0}` is already registered")]
    DuplicateCommand(String),
    /// No module offers this kind of connection.
    #[error("no profile kind `{0}`")]
    UnknownKind(String),
    /// A setting is missing or has the wrong type.
    #[error("{}", crate::i18n::trf("setting “{}”: {}", &[key, reason]))]
    Setting {
        /// The setting.
        key: String,
        /// What is wrong with it.
        reason: String,
    },
    /// Opening the connection failed.
    #[error("{}", crate::i18n::trf("cannot open “{}”: {}", &[kind, reason]))]
    Open {
        /// The profile kind.
        kind: String,
        /// Why. Never contains passwords or keys.
        reason: String,
    },
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, Error>;
