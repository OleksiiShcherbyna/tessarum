//! Typed errors for sessions and the PTY.

use thiserror::Error;

/// Everything that can go wrong while starting or driving a terminal session.
#[derive(Debug, Error)]
pub enum Error {
    /// A search pattern is not valid.
    #[error("search pattern: {0}")]
    Search(String),
    /// The pseudo-terminal could not be created or resized.
    #[error("pty: {0}")]
    Pty(String),
    /// The shell or program could not be started.
    #[error("cannot start `{program}`: {reason}")]
    Spawn {
        /// The program that was asked for.
        program: String,
        /// Why it failed.
        reason: String,
    },
    /// Writing to the PTY failed (the child is probably gone).
    #[error("write to pty: {0}")]
    Write(#[from] std::io::Error),
    /// A lock was poisoned by a panic in another thread.
    #[error("internal state is poisoned")]
    Poisoned,
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, Error>;
