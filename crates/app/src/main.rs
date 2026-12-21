//! Tessarum: tabs, split panes, SSH, serial and SFTP in one window.
#![cfg_attr(test, allow(clippy::expect_used))]

mod anim;
mod app;
mod gallery;
mod i18n;
mod icons;
mod kit;
mod palette;
mod persist;
mod ports_panel;
mod profile_form;
mod settings_ui;
mod sftp_panel;
mod tokens;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("Tessarum {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--schema") {
        println!("{}", term_config::json_schema());
        return Ok(());
    }
    if args.iter().any(|a| a == "--gallery") {
        return gallery::run();
    }
    if let Some(i) = args.iter().position(|a| a == "--import") {
        let code = import(args.get(i + 1).map(String::as_str));
        std::process::exit(code);
    }
    app::run()
}

/// `tessarum --import config.yaml`: adds the profiles and shortcuts of another terminal's config
/// to ours. Passwords are never imported.
fn import(path: Option<&str>) -> i32 {
    let Some(path) = path else {
        eprintln!("usage: tessarum --import <config.yaml>");
        return 2;
    };
    let run = || -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let imported = term_config::import_yaml(&text).map_err(|e| e.to_string())?;
        let paths = term_config::Paths::default_location().map_err(|e| e.to_string())?;
        let loaded = term_config::load(&paths, None);
        let mut config = loaded.settings.config.clone();
        let (profiles, keys) = imported.merge_into(&mut config);
        let toml = config.to_toml().map_err(|e| e.to_string())?;
        term_config::write_private(&paths.config(), &toml).map_err(|e| e.to_string())?;
        println!(
            "Imported {profiles} profiles and {keys} shortcuts into {}",
            paths.config().display()
        );
        for n in &imported.notes {
            println!("Note: {n}");
        }
        Ok(())
    };
    match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Import failed: {e}");
            1
        }
    }
}
