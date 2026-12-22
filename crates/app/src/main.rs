//! Tessarum: tabs, split panes, SSH, serial and SFTP in one window.
#![cfg_attr(test, allow(clippy::expect_used))]

mod agent_state;
mod ai_ask;
mod anim;
mod answer;
mod app;
mod fonts;
mod gallery;
mod guard;
mod history;
mod i18n;
mod icons;
mod kit;
#[cfg(target_os = "macos")]
mod mac;
mod notify;
mod palette;
mod persist;
mod ports_panel;
mod profile_form;
mod quake;
mod redact;
mod segments;
mod settings_ui;
mod sftp_panel;
mod speak;
mod switch;
mod tokens;
mod vars;
mod welcome;
mod worktree;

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
    if args.get(1).map(String::as_str) == Some("mcp") {
        std::process::exit(mcp_bridge());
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

/// `tessarum mcp`: what an AI agent runs as its MCP server. It connects the agent's standard
/// input and output to the window that is open, which must have the feature switched on.
fn mcp_bridge() -> i32 {
    let run = || -> Result<(), String> {
        let paths = term_config::Paths::default_location().map_err(|e| e.to_string())?;
        let text = term_config::read_private(&paths.mcp())
            .ok()
            .flatten()
            .ok_or("no Tessarum window with the MCP feature on is open")?;
        let info = term_mcp::Info::from_json(&text).ok_or("the connection file is not valid")?;
        term_mcp::bridge(&info).map_err(|e| e.to_string())
    };
    match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("tessarum mcp: {e}");
            1
        }
    }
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
