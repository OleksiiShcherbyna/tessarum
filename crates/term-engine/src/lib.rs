//! The terminal emulator core: a fork of `alacritty_terminal` 0.26 (Apache-2.0, see
//! `LICENSE-APACHE`), cut down to the screen model (no PTY, no event loop) and tuned for
//! throughput. The crate keeps the upstream library name so the code that uses it is unchanged.

pub mod event;
pub mod fast;
pub mod grid;
pub mod index;
pub mod selection;
pub mod sync;
pub mod term;

pub use crate::grid::Grid;
pub use crate::term::Term;
pub use vte;
