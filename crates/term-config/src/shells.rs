//! Shells found on this machine, offered as profiles: the ones in `/etc/shells` on Unix, and
//! PowerShell, Windows PowerShell, Command Prompt, Git Bash and every WSL distribution on
//! Windows.

use std::collections::BTreeMap;

use crate::Profile;

/// A shell to offer: the name in the picker, the program and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    /// Name shown in the picker.
    pub name: String,
    /// Program to start.
    pub program: String,
    /// Arguments.
    pub args: Vec<String>,
}

impl Shell {
    fn profile(&self) -> Profile {
        Profile {
            kind: "local".into(),
            program: Some(self.program.clone()),
            args: self.args.clone(),
            ..Default::default()
        }
    }
}

/// Shells that are not for people to log in with.
const SKIP: [&str; 6] = ["sh", "dash", "rbash", "nologin", "false", "git-shell"];

/// The shell programs listed in the text of `/etc/shells`: absolute paths, comments skipped.
pub fn parse_etc_shells(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/') && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// The distribution names printed by `wsl.exe -l -q`. The output is UTF-16 (little endian, with
/// or without a byte order mark); blank lines and Docker's internal distributions are dropped.
pub fn parse_wsl_list(raw: &[u8]) -> Vec<String> {
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    // Output that is already plain text (no NUL bytes) is read as it is.
    let text = if raw.contains(&0) {
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    text.lines()
        .map(|l| l.trim_matches(|c: char| c == '\u{feff}' || c.is_whitespace() || c == '\0'))
        .filter(|l| !l.is_empty() && !l.starts_with("docker-desktop"))
        .map(str::to_string)
        .collect()
}

/// Unix shells: each program of `/etc/shells` that exists, by its file name, without the ones
/// nobody logs in with.
pub fn unix_shells(listed: &[String], exists: impl Fn(&str) -> bool) -> Vec<Shell> {
    let mut seen = std::collections::BTreeSet::new();
    listed
        .iter()
        .filter(|p| exists(p))
        .filter_map(|p| {
            let name = p.rsplit('/').next()?.to_string();
            (!SKIP.contains(&name.as_str()) && seen.insert(name.clone())).then(|| Shell {
                name,
                program: p.clone(),
                args: Vec::new(),
            })
        })
        .collect()
}

/// Windows shells. `env` reads an environment variable, `exists` tests a file, `wsl` is the list
/// of distributions.
pub fn windows_shells(
    env: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&str) -> bool,
    wsl: &[String],
) -> Vec<Shell> {
    let mut out = Vec::new();
    let mut add = |name: &str, program: String, args: &[&str]| {
        out.push(Shell {
            name: name.into(),
            program,
            args: args.iter().map(|a| (*a).to_string()).collect(),
        });
    };
    let program_files = env("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into());
    let program_files_x86 =
        env("ProgramFiles(x86)").unwrap_or_else(|| r"C:\Program Files (x86)".into());
    let system = env("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let local = env("LocalAppData");

    // PowerShell 7 (installer, then the Store build).
    let mut pwsh = vec![format!(r"{program_files}\PowerShell\7\pwsh.exe")];
    if let Some(l) = &local {
        pwsh.push(format!(r"{l}\Microsoft\WindowsApps\pwsh.exe"));
    }
    if let Some(p) = pwsh.into_iter().find(|p| exists(p)) {
        add("PowerShell", p, &["-NoLogo"]);
    }
    let winps = format!(r"{system}\System32\WindowsPowerShell\v1.0\powershell.exe");
    if exists(&winps) {
        add("Windows PowerShell", winps, &["-NoLogo"]);
    }
    let cmd = env("COMSPEC").unwrap_or_else(|| format!(r"{system}\System32\cmd.exe"));
    add("Command Prompt", cmd, &[]);
    for root in [&program_files, &program_files_x86] {
        let bash = format!(r"{root}\Git\bin\bash.exe");
        if exists(&bash) {
            add("Git Bash", bash, &["--login", "-i"]);
            break;
        }
    }
    let wsl_exe = format!(r"{system}\System32\wsl.exe");
    for distro in wsl {
        add(&format!("{distro} (WSL)"), wsl_exe.clone(), &["-d", distro]);
    }
    out
}

/// Looks for shells on this machine.
pub fn detect() -> BTreeMap<String, Profile> {
    #[cfg(windows)]
    let shells = {
        let mut command = std::process::Command::new("wsl.exe");
        // No console window of its own.
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let wsl = command
            .args(["-l", "-q"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| parse_wsl_list(&o.stdout))
            .unwrap_or_default();
        windows_shells(
            |k| std::env::var(k).ok(),
            |p| std::path::Path::new(p).is_file(),
            &wsl,
        )
    };
    #[cfg(not(windows))]
    let shells = {
        let text = std::fs::read_to_string("/etc/shells").unwrap_or_default();
        unix_shells(&parse_etc_shells(&text), |p| {
            std::path::Path::new(p).is_file()
        })
    };
    shells
        .into_iter()
        .map(|s| (s.name.clone(), s.profile()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etc_shells_gives_the_usable_shells_once_each() {
        let text = "# comment\n/bin/sh\n/bin/bash\n/usr/bin/bash\n/usr/bin/zsh\n/usr/sbin/nologin\n\n/usr/bin/fish\n/bin/missing\n";
        let listed = parse_etc_shells(text);
        assert_eq!(listed.len(), 7);
        let found = unix_shells(&listed, |p| !p.contains("missing"));
        let names: Vec<&str> = found.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["bash", "zsh", "fish"]);
        assert_eq!(found[0].program, "/bin/bash");
    }

    #[test]
    fn wsl_output_is_read_as_utf16() {
        let mut raw: Vec<u8> = vec![0xff, 0xfe];
        for u in "Ubuntu-22.04\r\ndocker-desktop\r\nDebian\r\n\r\n".encode_utf16() {
            raw.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(parse_wsl_list(&raw), vec!["Ubuntu-22.04", "Debian"]);
        assert_eq!(parse_wsl_list(b"Arch\n"), vec!["Arch"]);
        assert!(parse_wsl_list(b"").is_empty());
    }

    #[test]
    fn windows_offers_what_is_installed() {
        let env = |k: &str| match k {
            "ProgramFiles" => Some(r"C:\Program Files".to_string()),
            "SystemRoot" => Some(r"C:\Windows".to_string()),
            _ => None,
        };
        let have = [
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            r"C:\Program Files\Git\bin\bash.exe",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        ];
        let found = windows_shells(env, |p| have.contains(&p), &["Ubuntu".to_string()]);
        let names: Vec<&str> = found.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "PowerShell",
                "Windows PowerShell",
                "Command Prompt",
                "Git Bash",
                "Ubuntu (WSL)"
            ]
        );
        let wsl = found.last().expect("wsl");
        assert_eq!(wsl.args, vec!["-d", "Ubuntu"]);
        // Nothing installed: Command Prompt is still there.
        let bare = windows_shells(env, |_| false, &[]);
        assert_eq!(bare.len(), 1);
    }
}
