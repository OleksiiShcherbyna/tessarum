//! Tessarum: tabs, split panes, SSH, serial and SFTP in one window.
#![cfg_attr(test, allow(clippy::expect_used))]
// Without this Windows opens a console window beside the program. Debug builds keep it for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent_info;
mod agent_state;
mod ai_ask;
mod anim;
mod answer;
mod app;
mod changes;
mod chat;
mod executor;
mod fade_scroll;
mod fonts;
mod gallery;
mod guard;
mod history;
mod i18n;
mod icons;
mod kit;
mod log_lines;
#[cfg(target_os = "macos")]
mod mac;
mod models;
mod notify;
mod open_file;
mod palette;
mod password_manager;
mod persist;
mod ports_panel;
mod press;
mod profile_form;
mod quake;
mod quick;
mod reap;
mod redact;
mod replay;
mod runbook;
mod segments;
mod settings_ui;
mod sftp_edit;
mod sftp_panel;
#[cfg(test)]
mod sources;
mod speak;
mod stream;
mod switch;
mod tokens;
mod vars;
mod welcome;
mod worktree;

/// A program of the window subsystem has no console of its own. Commands that print
/// (`--version`, `--schema`, `--import`) borrow the one they were typed in.
#[cfg(windows)]
#[allow(unsafe_code)]
fn use_parent_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: takes no pointers. It fails harmlessly when there is no console to attach to.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Some programs (Git Bash among them) start others with Ctrl+C switched off, and the switch is
/// inherited: the shells opened here, and what runs in them, would not stop on Ctrl+C.
#[cfg(windows)]
#[allow(unsafe_code)]
fn let_ctrl_c_through() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    // SAFETY: no handler is given, so no function pointer is kept; a null handler with FALSE
    // only clears the "ignore Ctrl+C" flag of this process.
    unsafe { SetConsoleCtrlHandler(None, 0) };
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Where the log is: beside the settings, so that "why did it not work" has an answer even
/// for an app started from the desktop. One older file is kept.
fn log_file() -> Option<std::fs::File> {
    let root = term_config::Paths::default_location()
        .ok()?
        .root()
        .to_path_buf();
    std::fs::create_dir_all(&root).ok()?;
    let path = root.join("tessarum.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1024 * 1024) {
        let _ = std::fs::rename(&path, root.join("tessarum.log.old"));
    }
    let mut open = std::fs::OpenOptions::new();
    open.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(path).ok()
}

/// Warnings and errors to the terminal and to the log file; `RUST_LOG` asks for more.
fn start_log() {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let log = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);
    match log_file() {
        Some(file) => log
            .with_writer(std::io::stderr.and(std::sync::Mutex::new(file)))
            .init(),
        None => log.with_writer(std::io::stderr).init(),
    }
}

fn main() -> iced::Result {
    #[cfg(windows)]
    let_ctrl_c_through();
    #[cfg(windows)]
    if std::env::args().len() > 1 {
        use_parent_console();
    }
    start_log();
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
    let ended = app::run();
    app::start_again();
    ended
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

/// `tessarum --import <file>`: adds the servers of another program (a config.yaml, a PuTTY
/// registry export, a MobaXterm sessions file or a CSV table). Passwords are never imported.
fn import(path: Option<&str>) -> i32 {
    let Some(path) = path else {
        eprintln!(
            "usage: tessarum --import <config.yaml | putty.reg | sessions.mxtsessions | servers.csv>"
        );
        return 2;
    };
    let run = || -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        let imported = term_config::import_file(path, &bytes).map_err(|e| e.to_string())?;
        let paths = term_config::Paths::default_location().map_err(|e| e.to_string())?;
        let loaded = term_config::load(&paths, None);
        let names: Vec<&str> = loaded
            .settings
            .schemes
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        if let Some(why) = term_config::unreadable(&paths, &names) {
            return Err(format!("fix the settings file first: {why}"));
        }
        term_config::backup(&paths.config(), now_seconds(), 20).map_err(|e| e.to_string())?;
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
