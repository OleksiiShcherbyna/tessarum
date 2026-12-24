//! The contract between the core, built-in modules and plugins.
//!
//! * **Core** (`term-core`, `term-ui`, `app`): sessions, emulation, window.
//! * **Modules** (local shell, SSH, serial, SFTP, vault, ...): each implements [`Module`] and
//!   registers what it offers in the [`Registry`]. Built-in features use exactly this API.
//! * **Plugins** (WASM, `term-plugin`): reach the same registry through a host that checks
//!   permissions, so a plugin can do nothing a module could not, and nothing it was not granted.
//!
//! This crate has no UI and opens no connections: traits, plain data, and [`QueuedWriter`], which
//! the transports share so that writing never holds up the window.

#![cfg_attr(test, allow(clippy::expect_used))]

mod color;
mod error;
pub mod i18n;
mod module;
mod transport;
mod writer;

pub use color::{Color, contrast_ratio, ensure_contrast};
pub use error::{Error, Result};
pub use module::{CommandSpec, Fetch, Module, OpenRequest, ProfileKind, Registry};
pub use transport::Transport;
pub use writer::QueuedWriter;
