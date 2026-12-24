//! Command marks without any setting up: a local zsh is started so that it writes them by itself.
//!
//! zsh reads `.zshenv` from `ZDOTDIR`. The session is started with `ZDOTDIR` pointing at a folder
//! of ours; the `.zshenv` there gives `ZDOTDIR` back its own value at once, reads the person's
//! `.zshenv`, and adds the two hooks that write the marks. Every other file of zsh is then read
//! from where it always was, and nothing of the person's is changed.

use std::io;
use std::path::Path;

const ZSHENV: &str = r#"# Written by Tessarum: command blocks. Switch off under Settings, Terminal.
if [[ -n ${TESSARUM_ZDOTDIR+x} ]]; then
  export ZDOTDIR=$TESSARUM_ZDOTDIR
  unset TESSARUM_ZDOTDIR
else
  unset ZDOTDIR
fi
[[ -r ${ZDOTDIR:-$HOME}/.zshenv ]] && source ${ZDOTDIR:-$HOME}/.zshenv

if [[ -o interactive ]]; then
  # The names are those of the lines "Set up command blocks" gives, so that someone who already
  # has them in ~/.zshrc gets one set of marks, not two.
  __tess_precmd() { print -Pn '\e]133;D;%?\a\e]133;A\a' }
  __tess_preexec() { print -Pn '\e]133;C\a' }
  # The end of the prompt is marked when the line editor starts to read, so the prompt itself,
  # which themes write anew each time, is left alone.
  __tess_line_init() { print -n '\e]133;B\a' > $TTY }
  # Added at the first prompt, when the person's own files have been read: what they do when
  # the line editor starts stays.
  __tess_first() {
    local code=$?
    add-zsh-hook -d precmd __tess_first
    autoload -Uz add-zle-hook-widget && add-zle-hook-widget line-init __tess_line_init
    return $code
  }
  autoload -Uz add-zsh-hook
  add-zsh-hook precmd __tess_precmd
  add-zsh-hook preexec __tess_preexec
  add-zsh-hook precmd __tess_first
fi
"#;

/// The environment that makes the shell write command marks, to be added to the program's own.
/// Empty for a program this is not done for: anything but a zsh started as a person's shell
/// (no arguments, or `-l` and `-i`). The files it needs are written under `dir`.
pub fn shell_integration(
    program: Option<&str>,
    args: &[String],
    env: &[(String, String)],
    dir: &Path,
) -> io::Result<Vec<(String, String)>> {
    let own = std::env::var("SHELL").ok();
    let program = program.or(own.as_deref()).unwrap_or_default();
    let zsh = program.rsplit('/').next() == Some("zsh");
    if cfg!(windows) || !zsh || !args.iter().all(|a| a == "-l" || a == "-i") {
        return Ok(Vec::new());
    }
    let folder = dir.join("zsh");
    let file = folder.join(".zshenv");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(ZSHENV) {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(&file, ZSHENV)?;
    }
    let text = folder.to_string_lossy().into_owned();
    let mut out = vec![("ZDOTDIR".to_string(), text)];
    let set = env.iter().find(|(k, _)| k == "ZDOTDIR");
    if let Some(theirs) = set
        .map(|(_, v)| v.clone())
        .or_else(|| std::env::var("ZDOTDIR").ok())
    {
        out.push(("TESSARUM_ZDOTDIR".to_string(), theirs));
    }
    Ok(out)
}
