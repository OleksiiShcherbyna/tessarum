//! Command marks without any setting up: a local zsh or bash is started so that it writes them
//! by itself.
//!
//! zsh reads `.zshenv` from `ZDOTDIR`. The session is started with `ZDOTDIR` pointing at a folder
//! of ours; the `.zshenv` there gives `ZDOTDIR` back its own value at once, reads the person's
//! `.zshenv`, and adds the two hooks that write the marks. Every other file of zsh is then read
//! from where it always was, and nothing of the person's is changed.
//!
//! bash is given `--rcfile` with a file of ours that reads the files bash would have read, then
//! adds the marks. A login bash does not take `--rcfile` and is left alone, as is a bash older
//! than 4.4, which cannot mark where the output starts.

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

/// The marks of bash, after whatever files have been read.
macro_rules! bash_marks {
    () => {
        r#"if (( BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4) )) &&
   [[ "${PROMPT_COMMAND[*]}$PS0" != *'133;'* ]]; then
  # How the command ended is read first, before the person's own hooks change it.
  __tess_status() { __tess_code=$?; return $__tess_code; }
  # The prompt is marked last, after a theme has written it.
  __tess_prompt() {
    printf '\e]133;D;%s\a\e]133;A\a' "$__tess_code"
    [[ $PS1 == *'133;B'* ]] || PS1="$PS1"'\[\e]133;B\a\]'
    return $__tess_code
  }
  if (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 1) )); then
    PROMPT_COMMAND=(__tess_status "${PROMPT_COMMAND[@]}" __tess_prompt)
  else
    PROMPT_COMMAND="__tess_status${PROMPT_COMMAND:+
$PROMPT_COMMAND}
__tess_prompt"
  fi
  PS0='\e]133;C\a'"$PS0"
fi
"#
    };
}

const BASHRC: &str = concat!(
    r#"# Written by Tessarum: command blocks. Switch off under Settings, Terminal.
[ -r /etc/bash.bashrc ] && . /etc/bash.bashrc
[ -r ~/.bashrc ] && . ~/.bashrc

"#,
    bash_marks!()
);

/// On a server: the file removes itself, then reads what a login bash reads.
const REMOTE_BASHRC: &str = concat!(
    r#"command rm -f -- "${BASH_SOURCE[0]}"; command rmdir -- "${BASH_SOURCE[0]%/*}" 2>/dev/null
[ -r /etc/profile ] && . /etc/profile
for __tess_file in ~/.bash_profile ~/.bash_login ~/.profile; do
  if [ -r "$__tess_file" ]; then . "$__tess_file"; break; fi
done
unset __tess_file

"#,
    bash_marks!()
);

/// The command an SSH session runs in place of asking for a shell, so that bash and zsh on the
/// server write command marks. Nothing of the person's is changed there: the one file it needs
/// is made with `mktemp` and removes itself as it is read. Any other shell is started as usual,
/// and so is the shell of a server without `mktemp`.
pub fn remote_shell_command() -> String {
    let script = format!(
        r#"[ -r /etc/motd ] && [ ! -e "$HOME/.hushlogin" ] && cat /etc/motd
d=$(mktemp -d "${{TMPDIR:-/tmp}}/tessarum.XXXXXX" 2>/dev/null) || exec "${{SHELL:-sh}}" -l
case "${{SHELL##*/}}" in
zsh)
cat >"$d/.zshenv" <<'TESSARUM_END'
command rm -f -- "$ZDOTDIR/.zshenv"; command rmdir -- "$ZDOTDIR" 2>/dev/null
{ZSHENV}TESSARUM_END
[ -n "${{ZDOTDIR+x}}" ] && export TESSARUM_ZDOTDIR="$ZDOTDIR"
ZDOTDIR=$d exec "$SHELL" -l ;;
bash)
cat >"$d/rc" <<'TESSARUM_END'
{REMOTE_BASHRC}TESSARUM_END
exec "$SHELL" --rcfile "$d/rc" -i ;;
*)
rmdir "$d"
exec "${{SHELL:-sh}}" -l ;;
esac"#
    );
    format!("exec sh -c '{}'", script.replace('\'', r"'\''"))
}

/// What is added to the way a shell is started.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Integration {
    /// Variables to set.
    pub env: Vec<(String, String)>,
    /// Arguments to put before the program's own.
    pub args: Vec<String>,
}

/// Writes `text` to `folder/name` unless it is there already.
fn keep(folder: &Path, name: &str, text: &str) -> io::Result<std::path::PathBuf> {
    let file = folder.join(name);
    if std::fs::read_to_string(&file).ok().as_deref() != Some(text) {
        std::fs::create_dir_all(folder)?;
        std::fs::write(&file, text)?;
    }
    Ok(file)
}

/// What makes the shell write command marks. Nothing for a program this is not done for:
/// anything but a zsh or bash started as a person's shell (no arguments, or `-i`, and for zsh
/// also `-l`). The files it needs are written under `dir`.
pub fn shell_integration(
    program: Option<&str>,
    args: &[String],
    env: &[(String, String)],
    dir: &Path,
) -> io::Result<Integration> {
    let own = std::env::var("SHELL").ok();
    let program = program.or(own.as_deref()).unwrap_or_default();
    let name = program.rsplit('/').next();
    if cfg!(windows) {
        return Ok(Integration::default());
    }
    if name == Some("bash") && args.iter().all(|a| a == "-i") {
        let file = keep(&dir.join("bash"), "rc", BASHRC)?;
        return Ok(Integration {
            env: Vec::new(),
            args: vec!["--rcfile".into(), file.to_string_lossy().into_owned()],
        });
    }
    if name != Some("zsh") || !args.iter().all(|a| a == "-l" || a == "-i") {
        return Ok(Integration::default());
    }
    let folder = dir.join("zsh");
    keep(&folder, ".zshenv", ZSHENV)?;
    let text = folder.to_string_lossy().into_owned();
    let mut out = vec![("ZDOTDIR".to_string(), text)];
    let set = env.iter().find(|(k, _)| k == "ZDOTDIR");
    if let Some(theirs) = set
        .map(|(_, v)| v.clone())
        .or_else(|| std::env::var("ZDOTDIR").ok())
    {
        out.push(("TESSARUM_ZDOTDIR".to_string(), theirs));
    }
    Ok(Integration {
        env: out,
        args: Vec::new(),
    })
}
