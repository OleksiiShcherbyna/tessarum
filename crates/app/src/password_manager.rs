//! Passwords kept in a password manager, asked for through its command line tool at the moment a
//! connection needs one. A profile names it where it would name a vault entry:
//! `op://Vault/Item/field` for 1Password, `bw:item` for Bitwarden. Nothing is stored here.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use term_api::Fetch;
use zeroize::Zeroizing;

/// Long enough to find the finger reader or type a master password in the manager's window.
const LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub enum Reference {
    OnePassword(String),
    Bitwarden(String),
}

/// What a `vault_password` points to when it is not an entry of our own vault.
pub fn reference(text: &str) -> Option<Reference> {
    if text.starts_with("op://") {
        return Some(Reference::OnePassword(text.to_string()));
    }
    let item = text.strip_prefix("bw:")?.trim();
    // A name that begins with a dash would be read as an option of the tool.
    (!item.is_empty() && !item.starts_with('-')).then(|| Reference::Bitwarden(item.to_string()))
}

impl Reference {
    fn program(&self) -> &'static str {
        match self {
            Reference::OnePassword(_) => "op",
            Reference::Bitwarden(_) => "bw",
        }
    }

    fn args(&self) -> Vec<&str> {
        match self {
            Reference::OnePassword(at) => vec!["read", "--no-newline", at],
            Reference::Bitwarden(item) => vec!["--nointeraction", "get", "password", item],
        }
    }
}

/// How to get the secret, run on the connection's thread. `session` is Bitwarden's, when it is
/// not in the environment.
pub fn fetch(reference: Reference, session: Option<Zeroizing<String>>) -> Fetch {
    Arc::new(move || {
        let own = std::env::var_os("PATH");
        let path = term_config::search_path(own.as_deref(), dirs::home_dir().as_deref())
            .or(own)
            .unwrap_or_default();
        let name = reference.program();
        let program = term_config::find_program(name, Some(&path))
            .ok_or_else(|| format!("`{name}` is not installed"))?;
        let mut command = Command::new(program);
        command.args(reference.args()).env("PATH", &path);
        if let (Reference::Bitwarden(_), Some(key)) = (&reference, &session)
            && std::env::var_os("BW_SESSION").is_none()
        {
            command.env("BW_SESSION", key.as_str());
        }
        run(command, LIMIT)
    })
}

/// The output of the command without its last line end.
fn run(mut command: Command, limit: Duration) -> Result<Zeroizing<String>, String> {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    // The answers are short: they fit in the pipes while we wait.
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if started.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("no answer in time".to_string());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let mut out = Zeroizing::new(String::new());
    if status.success() {
        if let Some(mut pipe) = child.stdout.take() {
            pipe.read_to_string(&mut out).map_err(|e| e.to_string())?;
        }
        let end = out.trim_end_matches(['\r', '\n']).len();
        out.truncate(end);
        return if out.is_empty() {
            Err("the answer is empty".to_string())
        } else {
            Ok(out)
        };
    }
    let mut why = String::new();
    if let Some(pipe) = child.stderr.take() {
        let _ = pipe.take(2000).read_to_string(&mut why);
    }
    Err(why.lines().next().unwrap_or("it failed").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_told_from_names_of_the_vault() {
        assert_eq!(
            reference("op://Work/web/password"),
            Some(Reference::OnePassword("op://Work/web/password".into()))
        );
        assert_eq!(
            reference("bw:web server"),
            Some(Reference::Bitwarden("web server".into()))
        );
        assert_eq!(reference("work"), None);
        assert_eq!(reference("bw:"), None);
        assert_eq!(reference("bw:--raw"), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_answer_of_the_tool_is_taken_and_its_refusal_told() {
        let shell = |script: &str| {
            let mut c = Command::new("sh");
            c.args(["-c", script]);
            c
        };
        let wait = Duration::from_secs(10);
        assert_eq!(
            run(shell("printf 'p w\\n'"), wait).map(|s| s.to_string()),
            Ok("p w".into())
        );
        assert_eq!(
            run(shell("echo locked >&2; exit 1"), wait).map(|_| ()),
            Err("locked".into())
        );
        assert_eq!(
            run(shell("exec sleep 5"), Duration::from_millis(100)).map(|_| ()),
            Err("no answer in time".into())
        );
    }
}
