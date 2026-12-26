#![cfg_attr(test, allow(clippy::expect_used))]
//! Where Tessarum keeps its files, and how it reads and writes them safely.
//!
//! Config, vault and session files hold private data, so they are created with mode 0600 and
//! refused when they are readable or writable by anyone else.

mod agents;
pub mod browse;
mod config;
pub mod containers;
pub mod diagnose;
mod error;
mod import;
mod import_ansible;
mod import_cloud;
mod import_other;
mod paths;
pub mod prompts;
mod scheme;
mod secure;
mod settings;
pub mod shells;
mod ssh_config;
pub mod sync;
pub mod totp;

pub use agents::{
    Agent, AgentConfig, KeyHeader, PROFILE_PREFIX as AGENT_PROFILE_PREFIX, PROVIDERS, Provider,
    find_program, launch_line, provider, search_path, vault_entry as ai_vault_entry,
};
pub use config::{
    Appearance, CONFIG_VERSION, Config, Density, Features, HighlightRule, Issue, PluginRights,
    Profile, QuickCategory, QuickCommand, TabPosition, Terminal, VaultSettings, Window,
    json_schema, parse_hex_color, persist_blocks_command, persist_command, persist_session_name,
};
pub use error::{Error, Result};
pub use import::{Imported, from_yaml as import_yaml};
pub use import_cloud::{Cloud, from_cloud as import_cloud};
pub use import_other::from_file as import_file;
pub use paths::Paths;
pub use scheme::{
    Scheme, builtin_schemes, import_alacritty, import_iterm, import_windows_terminal,
};
pub use secure::{backup, read_private, read_private_bytes, write_private, write_private_bytes};
pub use settings::read_ssh_hosts;
pub use settings::{DEFAULT_CONFIG, Loaded, Settings, Watch, is_light, load, unreadable, watch};
pub use ssh_config::{SUFFIX as SSH_CONFIG_SUFFIX, parse as parse_ssh_config};
pub use term_api::{Color, contrast_ratio, ensure_contrast};
