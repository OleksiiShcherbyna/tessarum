//! Tessarum: a terminal window with one shell session (milestone M1).

mod app;
mod icons;
mod persist;
mod settings_ui;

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
