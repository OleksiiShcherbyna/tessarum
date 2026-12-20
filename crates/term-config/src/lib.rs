#![cfg_attr(test, allow(clippy::expect_used))]
//! Where Tessarum keeps its files, and how it reads and writes them safely.
//!
//! Config, vault and session files hold private data, so they are created with mode 0600 and
//! refused when they are readable or writable by anyone else.

mod error;
mod paths;
mod secure;

pub use error::{Error, Result};
pub use paths::Paths;
pub use secure::{read_private, write_private};
