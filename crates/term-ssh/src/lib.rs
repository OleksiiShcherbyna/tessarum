//! SSH for Tessarum, in Rust on top of `russh`.
//!
//! The connection is a [`term_api::Transport`], so the window treats it like any shell. Host keys
//! are checked strictly; questions (new host, passphrase, password) are asked in the terminal.

#![cfg_attr(test, allow(clippy::expect_used))]

mod forward;
mod hosts;
mod module;
mod prompt;
mod security_key;
pub mod stats;
mod transport;
mod x11;

pub use forward::{Forward, Kind as ForwardKind};
pub use hosts::{HostStore, Verdict, fingerprint};
pub use module::{SshModule, target_from};
pub use prompt::{Fed, LineReader};
pub use transport::{AsyncIo, ForwardStatus, Later, SftpStream, SshTransport, Target, Tunnel};
pub use x11::X11;
