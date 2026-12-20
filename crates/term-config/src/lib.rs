#![cfg_attr(test, allow(clippy::expect_used))]
//! Where Tessarum keeps its files, and how it reads and writes them safely.
//!
//! Config, vault and session files hold private data, so they are created with mode 0600 and
//! refused when they are readable or writable by anyone else.

mod color;
mod config;
mod error;
mod paths;
mod scheme;
mod secure;

pub use color::{Color, contrast_ratio, ensure_contrast};
pub use config::{Config, Issue, Profile};
pub use error::{Error, Result};
pub use paths::Paths;
pub use scheme::{
    Scheme, builtin_schemes, import_alacritty, import_iterm, import_windows_terminal,
};
pub use secure::{read_private, write_private};
