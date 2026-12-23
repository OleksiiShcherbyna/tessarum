//! Typed errors for config files.

use std::path::PathBuf;
use thiserror::Error;

/// What can go wrong with a config file.
#[derive(Debug, Error)]
pub enum Error {
    /// The platform has no config directory (no home).
    #[error(
        "{}",
        term_api::i18n::tr("cannot find a place for config files (no home directory)")
    )]
    NoHome,
    /// Reading or writing failed.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// The file is not valid TOML or does not match the schema.
    #[error("{0}")]
    Parse(String),
    /// Other users can read or write the file.
    #[error("{}", term_api::i18n::trf("{} has mode {}; it must not be accessible to others (run: chmod 600)", &[&path.display().to_string(), &format!("{mode:o}")]))]
    Insecure {
        /// The file.
        path: PathBuf,
        /// Its permission bits.
        mode: u32,
    },
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, Error>;
