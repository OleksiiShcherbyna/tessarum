//! Tessarum: tabs, split panes, SSH, serial and SFTP in one window.
#![cfg_attr(test, allow(clippy::expect_used))]

mod app;
mod icons;
mod palette;
mod persist;
mod settings_ui;
mod sftp_panel;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("Tessarum {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    app::run()
}
