//! The settings file: schema, defaults, validation and readable errors.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Rewrites Rust type names in a serde message into words a user knows.
fn plain_types(message: &str) -> String {
    message
        .replace("usize", "a positive whole number")
        .replace("u64", "a positive whole number")
        .replace("u32", "a positive whole number")
        .replace("f32", "a number")
        .replace("a boolean", "true or false")
}

/// One problem found in the config, with where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Dotted path, for example `terminal.scrollback`.
    pub path: String,
    /// What is wrong and what is allowed.
    pub message: String,
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

/// A saved way to open a tab.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Profile {
    /// Kind of connection; matches a registered module (`local`, `ssh`, ...).
    #[serde(default = "local")]
    pub kind: String,
    /// Program to run (local profiles). Empty: the login shell.
    #[serde(default)]
    pub program: Option<String>,
    /// Arguments for the program.
    #[serde(default)]
    pub args: Vec<String>,
    /// Starting directory.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Extra environment variables.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Color scheme for this profile; the global one when empty.
    #[serde(default)]
    pub scheme: Option<String>,
    /// Server to connect to (`ssh` profiles).
    #[serde(default)]
    pub host: Option<String>,
    /// Login name (`ssh` profiles). Empty: the current user.
    #[serde(default)]
    pub user: Option<String>,
    /// TCP port (`ssh` profiles). Empty: 22.
    #[serde(default)]
    pub port: Option<u16>,
    /// Private key files to try (`ssh` profiles). Empty: the usual ones in `~/.ssh`.
    #[serde(default)]
    pub identity: Vec<String>,
    /// Ask the SSH agent for keys first (`ssh` profiles). Empty: yes.
    #[serde(default)]
    pub agent: Option<bool>,
    /// Socket or pipe of an SSH agent to use instead of the default one, such as the one of a
    /// password manager (`ssh` profiles). Empty: `SSH_AUTH_SOCK`, or the Windows agent and Pageant.
    #[serde(default)]
    pub identity_agent: Option<String>,
    /// Let the server use your SSH agent while connected (`ssh -A`; `ssh` profiles). Off unless
    /// you set it: whoever administers the server could then use your keys while you are on it.
    #[serde(default)]
    pub forward_agent: Option<bool>,
    /// Show windows of the server's graphical programs on this computer (`ssh -X`; `ssh`
    /// profiles). Needs an X server here. Off unless you set it: whoever administers the server
    /// could then reach your display while you are on it.
    #[serde(default)]
    pub forward_x11: Option<bool>,
    /// A server where mistakes are costly: it is marked in red, and a command that deletes,
    /// stops or restarts something is asked about before it runs.
    #[serde(default)]
    pub production: Option<bool>,
    /// SSH: one line typed into the shell once connected, such as `cd /var/www`. In a session
    /// kept on the server it is typed when the session is made, not on every reconnect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_connect: Option<String>,
    /// SSH: have bash and zsh on the server mark their commands, so that each one is a block here.
    /// With `persist` tmux is then joined in control mode; screen passes no marks on. Not used
    /// with `tmux`. Off unless you set it:
    /// a router or a restricted shell may refuse to be started this way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_blocks: Option<bool>,
    /// Program that starts the Mosh server on the far side (`mosh` profiles). Empty: `mosh-server`.
    #[serde(default)]
    pub mosh_server: Option<String>,
    /// Locale given to the Mosh server (`mosh` profiles); it must exist there. Empty: `en_US.UTF-8`.
    #[serde(default)]
    pub mosh_locale: Option<String>,
    /// Ports to forward, each `[bind:]listen:host:port` (`ssh` profiles).
    #[serde(default)]
    pub forwards: Vec<String>,
    /// Device such as `/dev/ttyUSB0` or `COM3` (`serial` profiles).
    #[serde(default)]
    pub device: Option<String>,
    /// Bits per second (`serial` profiles). Empty: 115200.
    #[serde(default)]
    pub baud: Option<u32>,
    /// Data bits, 5 to 8 (`serial` profiles). Empty: 8.
    #[serde(default)]
    pub data_bits: Option<u8>,
    /// `none`, `even` or `odd` (`serial` profiles).
    #[serde(default)]
    pub parity: Option<String>,
    /// 1 or 2 (`serial` profiles).
    #[serde(default)]
    pub stop_bits: Option<u8>,
    /// `none`, `software` or `hardware` (`serial` profiles).
    #[serde(default)]
    pub flow: Option<String>,
    /// Open as tmux control mode (`local` and `ssh` profiles): each tmux pane is a tab of its own
    /// in this window. The value is the tmux session to attach to, created when missing.
    #[serde(default)]
    pub tmux: Option<String>,
    /// Keep the work on the server when the connection drops (`ssh` profiles): the shell runs
    /// inside tmux (or screen when there is no tmux) under a name of its own, and a lost
    /// connection is made again by itself and returns to the same session.
    #[serde(default)]
    pub persist: Option<bool>,
    /// Name of the vault entry that holds the login password (`ssh` profiles).
    #[serde(default)]
    pub vault_password: Option<String>,
    /// Name of the vault entry that holds the key passphrase (`ssh` profiles).
    #[serde(default)]
    pub vault_passphrase: Option<String>,
    /// Server to go through first, `[user@]host[:port]` (`ssh` profiles).
    #[serde(default)]
    pub jump: Option<String>,
    /// Group the profile is listed under. Empty: the top level.
    #[serde(default)]
    pub group: Option<String>,
    /// Colour of the tabs this profile opens, as `#rrggbb`.
    #[serde(default)]
    pub color: Option<String>,
}

fn local() -> String {
    "local".into()
}

/// Look and fonts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct Appearance {
    /// Name of the color scheme.
    pub scheme: String,
    /// Scheme to use while the system is in light mode. Empty: always use `scheme`.
    pub scheme_light: Option<String>,
    /// Which scheme set to use: `system` (follow the system), `dark` (always `scheme`) or `light`
    /// (always `scheme_light`, or `scheme` when that is empty).
    pub theme_mode: String,
    /// Font family; empty means the system monospace font.
    pub font_family: String,
    /// Font size in points.
    pub font_size: f32,
    /// Minimum contrast between text and its background (1 turns it off, 4.5 is the WCAG AA level).
    pub min_contrast: f32,
    /// Turn off animations.
    pub reduced_motion: bool,
    /// How much room the rows of lists take.
    pub density: Density,
    /// Draw ligatures such as `=>` and `!=`.
    pub ligatures: bool,
    /// Interface language: `auto` (the system's), `en`, `ru` or `uk`.
    pub language: String,
    /// Extra space between lines, in points (0 to 12).
    pub line_padding: f32,
    /// Weight of ordinary text: `light`, `normal`, `medium` or `semibold`.
    pub font_weight: String,
    /// Weight of bold text: `semibold`, `bold`, `extrabold` or `black`.
    pub bold_weight: String,
    /// How opaque the window is, 0.2 (see-through) to 1 (solid).
    pub opacity: f32,
    /// Blur what is behind a see-through window. Read at start-up. Works on macOS and KDE Wayland; ignored elsewhere.
    pub blur: bool,
    /// A picture behind the terminal text: the path of a PNG or JPEG file. Empty: none.
    pub background_image: String,
    /// With a picture: how much of the colour scheme covers it, 0.2 (picture shows) to 1 (hidden).
    pub background_cover: f32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            scheme: "dark".into(),
            scheme_light: None,
            theme_mode: "system".into(),
            density: Density::default(),
            font_family: String::new(),
            font_size: 14.0,
            min_contrast: 1.0,
            reduced_motion: false,
            ligatures: true,
            language: "auto".into(),
            line_padding: 0.0,
            font_weight: "normal".into(),
            bold_weight: "bold".into(),
            opacity: 1.0,
            blur: false,
            background_image: String::new(),
            background_cover: 0.85,
        }
    }
}

/// Terminal behaviour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct Terminal {
    /// Lines of history kept per pane.
    pub scrollback: usize,
    /// Copy the selection as soon as the mouse is released.
    pub copy_on_select: bool,
    /// Right click pastes (PuTTY style).
    pub right_click_paste: bool,
    /// Ask before pasting text with control characters or several lines.
    pub paste_warnings: bool,
    /// Cursor shape: `program` (what the running program asks for), `block`, `beam` or `underline`.
    pub cursor: String,
    /// Blink the cursor in the focused pane.
    pub cursor_blink: bool,
    /// Characters that end a word for double click selection (spaces always do).
    pub word_separators: String,
    /// Remove leading and trailing blank space from pasted text.
    pub trim_paste: bool,
    /// Turn line breaks in pasted text into spaces.
    pub paste_newlines_as_spaces: bool,
    /// Receive files that a program on the far side sends with ZMODEM (`sz`) or `tsz` into the Downloads
    /// folder.
    pub zmodem: bool,
    /// Space between the window edge and the text of a pane, in points (0 to 48).
    pub padding: u32,
    /// Mark a tab with a dot when a program in it rings the bell while you are elsewhere.
    pub bell: bool,
    /// Ask the system to flash the taskbar or bounce the dock icon when the bell rings and the
    /// window is not in front.
    pub flash_taskbar: bool,
    /// Mark a tab with a dot when a command that ran for 10 seconds or more ends while you are in
    /// another tab (needs shell integration).
    pub long_command_alert: bool,
    /// A notification of the system while the window is not in front: an assistant waits or has
    /// finished, a long command ended, or a program asked to say something.
    pub notifications: bool,
    /// Show the rest of a command you ran before in grey while you type it; the Right arrow
    /// accepts it (needs shell integration).
    pub suggest_commands: bool,
    /// Start a local zsh so that it marks its commands: jumping between them, copying output,
    /// Explain on a failed one. Nothing of yours is changed. Takes effect in new tabs.
    pub shell_integration: bool,
    /// Text composed by an input method (Chinese, Japanese, Korean, dead keys). New and off.
    pub input_method: bool,
    /// Colour the words of errors and warnings in output the program left uncoloured.
    pub highlight_messages: bool,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            scrollback: 100_000,
            copy_on_select: false,
            right_click_paste: false,
            paste_warnings: true,
            cursor: "program".into(),
            cursor_blink: false,
            word_separators: " ()[]{}'\"".into(),
            trim_paste: true,
            paste_newlines_as_spaces: false,
            zmodem: true,
            padding: 12,
            bell: true,
            flash_taskbar: false,
            long_command_alert: true,
            notifications: true,
            suggest_commands: true,
            shell_integration: true,
            input_method: false,
            highlight_messages: true,
        }
    }
}

/// How tall the rows of the server list, the file panel and the command palette are.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    /// One line to a row.
    Compact,
    #[default]
    Comfortable,
    /// More air, for a large screen or a less steady pointer.
    Spacious,
}

impl Density {
    pub const ALL: [Density; 3] = [Density::Compact, Density::Comfortable, Density::Spacious];

    /// The value for this density out of one for each.
    pub fn pick<T>(self, compact: T, comfortable: T, spacious: T) -> T {
        match self {
            Density::Compact => compact,
            Density::Comfortable => comfortable,
            Density::Spacious => spacious,
        }
    }
}

/// Where the tab strip goes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum TabPosition {
    /// Above the terminal.
    #[default]
    Top,
    /// Below the terminal.
    Bottom,
    /// Left side.
    Left,
    /// Right side.
    Right,
}

/// Window behaviour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct Window {
    /// Tab strip position.
    pub tab_position: TabPosition,
    /// Restore tabs and panes when the app starts.
    pub restore_session: Option<bool>,
    /// Ask the releases page at start whether a newer version is out (nothing is installed
    /// without your click). Empty: yes.
    pub check_updates: Option<bool>,
    /// A thin strip at the bottom with the profile, the connection and the grid size.
    pub status_bar: bool,
    /// The kept-open server list shows icons only.
    pub server_icons: bool,
    /// The server list is kept open beside the terminal.
    pub server_list_open: bool,
    /// Categories of the server list that are folded, by their heading.
    pub folded_groups: Vec<String>,
    /// Width of tabs on a horizontal strip: `fill` (share the strip), `fixed` or `dynamic` (fit
    /// the title).
    pub tab_width: String,
    /// Do not show the shortcut number (⌘1, ⌘2…) on tabs.
    pub hide_tab_numbers: bool,
    /// Do not show the close button on tabs (close with the shortcut or the menu).
    pub hide_tab_close: bool,
    /// No longer used: the tabs always share one row with the window buttons. Kept so older
    /// settings files still load.
    pub native_titlebar: bool,
    /// A shortcut that works from any program and brings the window forward or hides it, such as
    /// `ctrl+Backquote` or `cmd+shift+KeyT` (key names as in the W3C key code list). Empty: off.
    /// Needs X11 on Linux; Wayland does not allow global shortcuts.
    pub quake_hotkey: Option<String>,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            tab_position: TabPosition::default(),
            restore_session: None,
            check_updates: None,
            status_bar: false,
            server_icons: false,
            server_list_open: false,
            folded_groups: Vec::new(),
            tab_width: "fill".into(),
            hide_tab_numbers: false,
            hide_tab_close: false,
            native_titlebar: false,
            quake_hotkey: None,
        }
    }
}

/// The name of the tmux (or screen) session that keeps the work of one tab on the server: the
/// same for the same profile and tab, so that a new connection finds it again.
pub fn persist_session_name(profile: &str, pane: u64) -> String {
    let clean: String = profile
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("tsr-{clean}-{pane}")
}

/// The command that keeps a shell alive on the server when the connection drops: tmux if there
/// is one, else screen, else a plain login shell (nothing is kept then, but the tab still works).
/// `session` must come from [`persist_session_name`] (letters, digits, `_` and `-` only).
///
/// `after` is typed when the session is made, not when a new connection finds it again: there it
/// would land in whatever is running.
pub fn persist_command(session: &str, after: Option<&str>) -> String {
    let Some(after) = after.map(str::trim).filter(|a| !a.is_empty()) else {
        return format!(
            "if command -v tmux >/dev/null 2>&1; then exec tmux new-session -A -s {session}; \
elif command -v screen >/dev/null 2>&1; then exec screen -DR {session}; \
else exec \"${{SHELL:-sh}}\" -l; fi"
        );
    };
    let quoted = shell_quote(after);
    // screen reads `\`, `^` and `$` in the text it is given to type.
    let stuffed = shell_quote(&format!(
        "{}^M",
        after
            .replace('\\', "\\\\")
            .replace('^', "\\^")
            .replace('$', "\\$")
    ));
    let both = shell_quote(&format!("{after}; exec \"${{SHELL:-sh}}\" -l"));
    format!(
        "if command -v tmux >/dev/null 2>&1; then \
if ! tmux has-session -t ={session} 2>/dev/null; then tmux new-session -d -s {session} && \
tmux send-keys -t ={session}: -l -- {quoted} && tmux send-keys -t ={session}: Enter; fi; \
exec tmux attach-session -t ={session}; \
elif command -v screen >/dev/null 2>&1; then \
if ! screen -ls | grep -q '[.]{session}[[:space:]]'; then screen -dmS {session} && \
screen -S {session} -p 0 -X stuff {stuffed}; fi; \
exec screen -DR {session}; \
else exec \"${{SHELL:-sh}}\" -lc {both}; fi"
    )
}

/// [`persist_command`] for a profile with command blocks. tmux is joined in control mode, which
/// hands on what the shell writes, marks included, and the shell it starts is `shell`, a command
/// that sets the marks up. screen passes none on, so with it the session is as before.
pub fn persist_blocks_command(session: &str, after: Option<&str>, shell: &str) -> String {
    let start = shell_quote(shell);
    let after = after.map(str::trim).filter(|a| !a.is_empty());
    let (tmux, stuffed, without) = match after {
        None => (
            format!("exec tmux -CC new-session -A -s {session} {start}"),
            format!("exec screen -DR {session}"),
            shell.to_string(),
        ),
        Some(after) => {
            let quoted = shell_quote(after);
            // screen reads `\`, `^` and `$` in the text it is given to type.
            let stuffed = shell_quote(&format!(
                "{}^M",
                after
                    .replace('\\', "\\\\")
                    .replace('^', "\\^")
                    .replace('$', "\\$")
            ));
            let both = shell_quote(&format!("{after}; {shell}"));
            (
                format!(
                    "if ! tmux has-session -t ={session} 2>/dev/null; then \
tmux new-session -d -s {session} {start} && tmux send-keys -t ={session}: -l -- {quoted} && \
tmux send-keys -t ={session}: Enter; fi; exec tmux -CC attach-session -t ={session}"
                ),
                format!(
                    "if ! screen -ls | grep -q '[.]{session}[[:space:]]'; then \
screen -dmS {session} && screen -S {session} -p 0 -X stuff {stuffed}; fi; \
exec screen -DR {session}"
                ),
                format!("exec \"${{SHELL:-sh}}\" -lc {both}"),
            )
        }
    };
    format!(
        "if command -v tmux >/dev/null 2>&1; then {tmux}; \
elif command -v screen >/dev/null 2>&1; then {stuffed}; else {without}; fi"
    )
}

/// The text as one word of a POSIX shell.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The version of the settings file format this program writes.
pub const CONFIG_VERSION: u32 = 1;

/// The whole settings file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct Config {
    /// Version of the file format. Newer files than this program knows are refused instead of
    /// being half understood; older ones are upgraded when read.
    pub version: u32,
    /// Look and fonts.
    pub appearance: Appearance,
    /// Terminal behaviour.
    pub terminal: Terminal,
    /// Window behaviour.
    pub window: Window,
    /// Profile used by the "new tab" shortcut.
    pub default_profile: String,
    /// Saved profiles by name.
    pub profiles: BTreeMap<String, Profile>,
    /// Groups made on the Profiles page, so an empty one stays until it gets connections.
    #[serde(default)]
    pub groups: Vec<String>,
    /// Connections kept at the top of the server list, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorites: Vec<String>,
    /// Shortcut overrides: command id to key (`"split.columns" = "ctrl+shift+d"`).
    pub keys: BTreeMap<String, String>,
    /// What each plugin may do, by plugin id.
    pub plugins: BTreeMap<String, PluginRights>,
    /// The password vault.
    pub vault: VaultSettings,
    /// Rules that recolour matching text on the screen (`[[highlight]]` in the file).
    pub highlight: Vec<HighlightRule>,
    /// Commands you can send to a session from the pane bar (`[[quick_commands]]`).
    pub quick_commands: Vec<QuickCommand>,
    /// Categories of the Commands menu you added, renamed or removed (`[[quick_categories]]`).
    #[serde(default)]
    pub quick_categories: Vec<QuickCategory>,
    /// Ready commands you removed or replaced with your own, as typed.
    #[serde(default)]
    pub quick_removed: Vec<String>,
    /// AI coding agents (`[agents.<id>]`): add your own, change or hide a built-in one.
    pub agents: BTreeMap<String, crate::agents::AgentConfig>,
    /// Extra features that are off until you switch them on (`[features]`).
    pub features: Features,
    /// Which model answers "Ask AI" in the command palette.
    #[serde(default)]
    pub ask_ai: AskAi,
    /// Who answers in the AI chat.
    #[serde(default)]
    pub ai_chat: AiChat,
    #[serde(default)]
    /// Settings of the two plugins that were taken out; see [`Features`].
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub command_marks: Option<Gone>,
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub command_header: Option<Gone>,
    /// The session player (`[player]`).
    pub player: Player,
    /// A folder that a file-sync service keeps in step between your machines. "Sync: send" and
    /// "Sync: get" in the palette copy the settings, schemes and the (encrypted) vault there and
    /// back. Empty: off.
    #[serde(default)]
    pub sync_folder: Option<String>,
    /// The program that opens files of a server for editing, with its arguments, for example
    /// `code -w`. Empty: the system's editor for plain text.
    #[serde(default)]
    pub sftp_editor: Option<String>,
    /// The folder of runbooks (Markdown files), for example a repository of your team. Empty:
    /// `runbooks` beside this file.
    #[serde(default)]
    pub runbooks_dir: Option<String>,
}

/// Who answers in the AI chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct AiChat {
    /// `auto` (whoever answers the other questions), `claude`, `codex`, `anthropic`, `openai`
    /// or `openrouter`.
    pub provider: String,
    /// Model name. Empty: the program's or provider's own choice.
    pub model: String,
    /// Keep the conversation for the next launch, in a private file.
    pub keep: bool,
}

impl Default for AiChat {
    fn default() -> Self {
        Self {
            provider: "auto".into(),
            model: String::new(),
            keep: true,
        }
    }
}

/// Playing recorded sessions back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct Player {
    /// The speed playing starts with: 1, 2, 4 or 16.
    pub speed: u32,
    /// A pause in a recording is never played longer than this many seconds.
    pub longest_pause: u32,
    /// The folder of recordings, both written and played. Empty: `recordings` beside this file.
    pub dir: Option<String>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            speed: 1,
            longest_pause: 2,
            dir: None,
        }
    }
}

/// The model behind "Ask AI".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct AskAi {
    /// `auto` (the first provider that has a key in the vault) or a provider id: `anthropic`,
    /// `openai`, `openrouter`.
    pub provider: String,
    /// Model name. Empty: a sensible default for the provider (for OpenRouter a free one).
    pub model: String,
}

impl Default for AskAi {
    fn default() -> Self {
        Self {
            provider: "auto".into(),
            model: String::new(),
        }
    }
}

/// A setting that no longer exists: whatever it says is read and forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

impl<'de> Deserialize<'de> for Gone {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> std::result::Result<Self, D::Error> {
        // Read as a value, not skipped: skipping would report it as a setting nobody knows.
        serde_json::Value::deserialize(from).map(|_| Gone)
    }
}

/// Extra features. Every one is off by default but the AI chat, which sends nothing until you
/// write in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct Features {
    /// Ask before a tab, or several tabs at once, are closed.
    pub confirm_close: bool,
    /// `clear` and `reset` keep the history above the screen instead of erasing it.
    pub keep_scrollback: bool,
    /// Type the vault entry `sudo` when `sudo` asks for a password.
    pub auto_sudo: bool,
    /// Type the one-time code when a login asks for it, from the vault entry `totp:<profile>`.
    pub one_time_codes: bool,
    /// Show the load of the SSH server (CPU, memory, disk) in the status bar.
    pub server_load: bool,
    /// Keep dated copies of the settings file in a `backups` folder next to it (the last 20).
    pub backups: bool,
    /// Let an AI agent list and read terminals, and type into one when you approve (MCP).
    pub mcp: bool,
    /// Read selected terminal text aloud with the system's voice.
    pub read_aloud: bool,
    /// The AI chat on the right and its button.
    pub chat: bool,
    /// Offer to explain a command that failed (needs command blocks).
    pub explain_failed: bool,
    /// Record every session on a server marked as production.
    pub record_production: bool,
    /// Ask before a dangerous `kubectl` or `helm` command when the context looks like production.
    pub kube_guard: bool,
    /// Ask a server which tools it has when its commands menu is opened.
    pub server_tools: bool,
    /// Option-click (Alt-click) moves the cursor in the line being typed.
    pub click_cursor: bool,
    /// Runbooks: Markdown files with commands that run by button.
    pub runbooks: bool,
    /// Playing recorded sessions back, with search and a summary.
    pub replay: bool,
    /// Agent tabs brought back at launch go on with their last conversation.
    pub agent_resume: bool,
    /// Agent tabs show the git branch and the ports their programs listen on.
    pub agent_info: bool,
    /// Passwords of profiles can come from 1Password or Bitwarden.
    pub password_managers: bool,
    /// A panel with what changed in the folder since the last commit.
    pub changes: bool,
    // Two plugins that were tried and taken out before a release. Files that name them still
    // load; the names are dropped at the next save.
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub command_marks: Option<Gone>,
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub command_header: Option<Gone>,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            confirm_close: false,
            keep_scrollback: false,
            auto_sudo: false,
            one_time_codes: false,
            server_load: false,
            backups: true,
            mcp: false,
            read_aloud: false,
            chat: true,
            explain_failed: true,
            record_production: false,
            kube_guard: true,
            server_tools: true,
            click_cursor: true,
            runbooks: true,
            replay: true,
            agent_resume: true,
            agent_info: true,
            password_managers: true,
            changes: true,
            command_marks: None,
            command_header: None,
        }
    }
}

impl Features {
    /// The ids of the switches, in the order the settings list them.
    pub const IDS: [&'static str; 20] = [
        "chat",
        "confirm_close",
        "keep_scrollback",
        "auto_sudo",
        "one_time_codes",
        "server_load",
        "backups",
        "mcp",
        "read_aloud",
        "explain_failed",
        "record_production",
        "kube_guard",
        "server_tools",
        "click_cursor",
        "runbooks",
        "replay",
        "agent_resume",
        "agent_info",
        "password_managers",
        "changes",
    ];

    /// Whether the feature with this id is on. An unknown id is off.
    pub fn get(&self, id: &str) -> bool {
        match id {
            "confirm_close" => self.confirm_close,
            "keep_scrollback" => self.keep_scrollback,
            "auto_sudo" => self.auto_sudo,
            "one_time_codes" => self.one_time_codes,
            "server_load" => self.server_load,
            "backups" => self.backups,
            "mcp" => self.mcp,
            "read_aloud" => self.read_aloud,
            "chat" => self.chat,
            "explain_failed" => self.explain_failed,
            "record_production" => self.record_production,
            "kube_guard" => self.kube_guard,
            "server_tools" => self.server_tools,
            "click_cursor" => self.click_cursor,
            "runbooks" => self.runbooks,
            "replay" => self.replay,
            "agent_resume" => self.agent_resume,
            "agent_info" => self.agent_info,
            "password_managers" => self.password_managers,
            "changes" => self.changes,
            _ => false,
        }
    }

    /// Switches the feature with this id. An unknown id is ignored.
    pub fn set(&mut self, id: &str, on: bool) {
        match id {
            "confirm_close" => self.confirm_close = on,
            "keep_scrollback" => self.keep_scrollback = on,
            "auto_sudo" => self.auto_sudo = on,
            "one_time_codes" => self.one_time_codes = on,
            "server_load" => self.server_load = on,
            "backups" => self.backups = on,
            "mcp" => self.mcp = on,
            "read_aloud" => self.read_aloud = on,
            "chat" => self.chat = on,
            "explain_failed" => self.explain_failed = on,
            "record_production" => self.record_production = on,
            "kube_guard" => self.kube_guard = on,
            "server_tools" => self.server_tools = on,
            "click_cursor" => self.click_cursor = on,
            "runbooks" => self.runbooks = on,
            "replay" => self.replay = on,
            "agent_resume" => self.agent_resume = on,
            "agent_info" => self.agent_info = on,
            "password_managers" => self.password_managers = on,
            "changes" => self.changes = on,
            _ => {}
        }
    }
}

/// What you changed about a category of commands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct QuickCategory {
    /// A ready category (`kubernetes`, `docker`, `linux`, `ansible`, `aws`, `azure`, `google`,
    /// `git`) or the id of your own one, which commands name in `group`.
    pub id: String,
    /// The name shown. Empty: the ready category's own name, or the id.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Removed from the menu.
    #[serde(default)]
    pub hidden: bool,
}

/// A command typed into the session for you.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct QuickCommand {
    /// Shown in the menu.
    pub name: String,
    /// What is typed. One line.
    pub command: String,
    /// Press Enter after it. Off leaves the command on the prompt for you to edit.
    #[serde(default = "yes")]
    pub enter: bool,
    /// The category in the menu: `kubernetes`, `docker`, `linux`, `ansible`, `aws`, `azure`,
    /// `google`, `git` or a name of your own. Empty: chosen by the command.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

fn yes() -> bool {
    true
}

/// One highlight rule: text that matches the pattern is drawn in the colour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct HighlightRule {
    /// A regular expression (Rust `regex` syntax). It cannot make a line slow.
    pub pattern: String,
    /// Colour of matching text, as `#rrggbb`.
    pub color: String,
    /// Draw matching text bold.
    #[serde(default)]
    pub bold: bool,
}

/// `#rrggbb` as its three parts.
pub fn parse_hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Vault behaviour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct VaultSettings {
    /// Lock the vault after this many idle minutes. 0 keeps it open until you lock it.
    pub autolock_minutes: u32,
    /// Keep the passphrase in the system keychain so that unlocking needs no typing.
    pub use_keychain: bool,
}

impl Default for VaultSettings {
    fn default() -> Self {
        Self {
            autolock_minutes: 15,
            use_keychain: false,
        }
    }
}

/// The rights the user gave one plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, Default)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct PluginRights {
    /// Permissions granted, such as `terminal.write` and `notify`.
    pub allow: Vec<String>,
}

impl Profile {
    /// An SSH profile with nothing filled in yet.
    pub fn ssh_blank() -> Profile {
        Profile {
            kind: "ssh".into(),
            program: None,
            args: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
            scheme: None,
            host: None,
            user: None,
            port: None,
            identity: Vec::new(),
            agent: None,
            identity_agent: None,
            forward_agent: None,
            command_blocks: None,
            forward_x11: None,
            production: None,
            after_connect: None,
            mosh_server: None,
            mosh_locale: None,
            forwards: Vec::new(),
            device: None,
            baud: None,
            data_bits: None,
            parity: None,
            stop_bits: None,
            flow: None,
            tmux: None,
            persist: None,
            vault_password: None,
            vault_passphrase: None,
            jump: None,
            group: None,
            color: None,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert(
            "shell".to_string(),
            Profile {
                kind: local(),
                program: None,
                args: Vec::new(),
                cwd: None,
                env: BTreeMap::new(),
                scheme: None,
                host: None,
                user: None,
                port: None,
                identity: Vec::new(),
                agent: None,
                identity_agent: None,
                forward_agent: None,
                command_blocks: None,
                forward_x11: None,
                production: None,
                after_connect: None,
                mosh_server: None,
                mosh_locale: None,
                forwards: Vec::new(),
                device: None,
                baud: None,
                data_bits: None,
                parity: None,
                stop_bits: None,
                flow: None,
                tmux: None,
                persist: None,
                vault_password: None,
                vault_passphrase: None,
                jump: None,
                group: None,
                color: None,
            },
        );
        Self {
            version: CONFIG_VERSION,
            appearance: Appearance::default(),
            terminal: Terminal::default(),
            window: Window::default(),
            default_profile: "shell".into(),
            profiles,
            groups: Vec::new(),
            favorites: Vec::new(),
            keys: BTreeMap::new(),
            plugins: BTreeMap::new(),
            vault: VaultSettings::default(),
            highlight: Vec::new(),
            quick_commands: Vec::new(),
            quick_categories: Vec::new(),
            quick_removed: Vec::new(),
            agents: BTreeMap::new(),
            features: Features::default(),
            ask_ai: AskAi::default(),
            ai_chat: AiChat::default(),
            player: Player::default(),
            command_marks: None,
            command_header: None,
            sync_folder: None,
            sftp_editor: None,
            runbooks_dir: None,
        }
    }
}

impl Config {
    /// Parses a settings file. Errors name the line and column and say what was expected.
    /// `known_schemes` lists the color schemes that exist, for checking references.
    pub fn parse(text: &str, file: &str, known_schemes: &[&str]) -> Result<Config> {
        let (config, unknown) = Config::parse_lenient(text, file, known_schemes)?;
        match unknown.into_iter().next() {
            Some(first) => Err(Error::Parse(first)),
            None => Ok(config),
        }
    }

    /// Like [`Config::parse`], but a setting this version does not know (a newer file kept in
    /// step between computers, or a typo) is reported instead of refusing the whole file.
    pub fn parse_lenient(
        text: &str,
        file: &str,
        known_schemes: &[&str],
    ) -> Result<(Config, Vec<String>)> {
        let mut unknown = Vec::new();
        let read = toml::Deserializer::parse(text).and_then(|from| {
            serde_ignored::deserialize(from, |path| {
                unknown.push(format!("{file}: unknown field `{path}`, ignored"));
            })
        });
        let config: Config = read.map_err(|e: toml::de::Error| {
            let place = e
                .span()
                .map(|s| {
                    let before = &text[..s.start.min(text.len())];
                    let line = before.matches('\n').count() + 1;
                    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
                    format!("{file}:{line}:{col}: ")
                })
                .unwrap_or_else(|| format!("{file}: "));
            Error::Parse(format!("{place}{}", plain_types(e.message())))
        })?;
        let mut config = config;
        if config.version > CONFIG_VERSION {
            return Err(Error::Parse(format!(
                "{file}: version {} was written by a newer Tessarum (this one reads up to {CONFIG_VERSION}); update the program or lower the number",
                config.version
            )));
        }
        // Older files are upgraded here, one step per version, when a format change needs it.
        config.version = CONFIG_VERSION;
        // A profile list written by the user adds to the built-in ones instead of replacing them.
        for (name, profile) in Config::default().profiles {
            config.profiles.entry(name).or_insert(profile);
        }
        let issues = config.validate(known_schemes);
        // Told, not refused: the rest of the file is fine.
        for (name, p) in &config.profiles {
            if p.kind == "ssh" && p.host.as_deref().is_some_and(|h| h.trim().is_empty()) {
                unknown.push(format!("{file}: profiles.{name}.host is empty"));
            }
        }
        if issues.is_empty() {
            Ok((config, unknown))
        } else {
            Err(Error::Parse(
                issues
                    .iter()
                    .map(|i| format!("{file}: {i}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ))
        }
    }

    /// Checks values that parse fine but make no sense.
    pub fn validate(&self, known_schemes: &[&str]) -> Vec<Issue> {
        let mut out = Vec::new();
        let mut bad = |path: &str, message: String| {
            out.push(Issue {
                path: path.into(),
                message,
            });
        };
        let a = &self.appearance;
        if !(6.0..=72.0).contains(&a.font_size) {
            bad(
                "appearance.font_size",
                format!("{} is out of range; use 6 to 72", a.font_size),
            );
        }
        if !(0.2..=1.0).contains(&a.opacity) {
            bad(
                "appearance.opacity",
                format!("{} is out of range; use 0.2 to 1", a.opacity),
            );
        }
        if !(0.2..=1.0).contains(&a.background_cover) {
            bad(
                "appearance.background_cover",
                format!("{} is out of range; use 0.2 to 1", a.background_cover),
            );
        }
        if !(1.0..=21.0).contains(&a.min_contrast) {
            bad(
                "appearance.min_contrast",
                format!("{} is out of range; use 1 (off) to 21", a.min_contrast),
            );
        }
        if !known_schemes.contains(&a.scheme.as_str()) {
            bad(
                "appearance.scheme",
                format!(
                    "no color scheme `{}`; available: {}",
                    a.scheme,
                    known_schemes.join(", ")
                ),
            );
        }
        for (name, p) in &self.profiles {
            if let Some(c) = &p.color
                && parse_hex_color(c).is_none()
            {
                bad(
                    &format!("profiles.{name}.color"),
                    format!("`{c}` is not a colour like #0275d8"),
                );
            }
            if let Some(t) = &p.tmux
                && (t.is_empty()
                    || !t
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
            {
                bad(
                    &format!("profiles.{name}.tmux"),
                    "the tmux session name may hold letters, digits, _ - and . only".into(),
                );
            }
        }
        for (id, a) in &self.agents {
            if let Some(c) = &a.color
                && parse_hex_color(c).is_none()
            {
                bad(
                    &format!("agents.{id}.color"),
                    format!("`{c}` is not a colour like #d97757"),
                );
            }
            for pr in &a.providers {
                if crate::agents::provider(pr).is_none() {
                    bad(
                        &format!("agents.{id}.providers"),
                        format!("no provider `{pr}`; use anthropic, openai or gemini"),
                    );
                }
            }
            if a.program.as_deref().is_some_and(|p| p.trim().is_empty()) {
                bad(&format!("agents.{id}.program"), "is empty".into());
            }
        }
        for (i, q) in self.quick_commands.iter().enumerate() {
            if q.name.trim().is_empty() || q.command.trim().is_empty() {
                bad(
                    &format!("quick_commands[{i}]"),
                    "needs a name and a command".into(),
                );
            }
            if q.command.contains(['\n', '\r']) {
                bad(
                    &format!("quick_commands[{i}].command"),
                    "must be one line".into(),
                );
            }
        }
        for (i, r) in self.highlight.iter().enumerate() {
            if parse_hex_color(&r.color).is_none() {
                bad(
                    &format!("highlight[{i}].color"),
                    format!("`{}` is not a colour like #ff5555", r.color),
                );
            }
            if let Err(e) = regex::Regex::new(&r.pattern) {
                bad(&format!("highlight[{i}].pattern"), e.to_string());
            }
        }
        if !["system", "dark", "light"].contains(&a.theme_mode.as_str()) {
            bad(
                "appearance.theme_mode",
                format!("`{}` is not one of system, dark, light", a.theme_mode),
            );
        }
        if !["light", "normal", "medium", "semibold"].contains(&a.font_weight.as_str()) {
            bad(
                "appearance.font_weight",
                format!(
                    "`{}` is not one of light, normal, medium, semibold",
                    a.font_weight
                ),
            );
        }
        if !["semibold", "bold", "extrabold", "black"].contains(&a.bold_weight.as_str()) {
            bad(
                "appearance.bold_weight",
                format!(
                    "`{}` is not one of semibold, bold, extrabold, black",
                    a.bold_weight
                ),
            );
        }
        if !(0.0..=12.0).contains(&a.line_padding) {
            bad(
                "appearance.line_padding",
                format!("{} is out of range; use 0 to 12", a.line_padding),
            );
        }
        if let Some(l) = &a.scheme_light
            && !known_schemes.contains(&l.as_str())
        {
            bad(
                "appearance.scheme_light",
                format!(
                    "no color scheme `{l}`; available: {}",
                    known_schemes.join(", ")
                ),
            );
        }
        if !["fill", "fixed", "dynamic"].contains(&self.window.tab_width.as_str()) {
            bad(
                "window.tab_width",
                format!(
                    "`{}` is not one of fill, fixed, dynamic",
                    self.window.tab_width
                ),
            );
        }
        if self.terminal.padding > 48 {
            bad(
                "terminal.padding",
                format!("{} is too large; use 0 to 48", self.terminal.padding),
            );
        }
        if !(100..=1_000_000).contains(&self.terminal.scrollback) {
            bad(
                "terminal.scrollback",
                format!(
                    "{} is out of range; use 100 to 1000000 lines",
                    self.terminal.scrollback
                ),
            );
        }
        if !self.profiles.contains_key(&self.default_profile) {
            bad(
                "default_profile",
                format!(
                    "no profile `{}`; defined: {}",
                    self.default_profile,
                    self.profiles.keys().cloned().collect::<Vec<_>>().join(", ")
                ),
            );
        }
        for (name, p) in &self.profiles {
            if name.trim().is_empty() {
                bad("profiles", "a profile needs a name".into());
            }
            if let Some(s) = &p.scheme
                && !known_schemes.contains(&s.as_str())
            {
                bad(
                    &format!("profiles.{name}.scheme"),
                    format!(
                        "no color scheme `{s}`; available: {}",
                        known_schemes.join(", ")
                    ),
                );
            }
            if p.kind == "local"
                && let Some(dir) = &p.cwd
                && dir.is_empty()
            {
                bad(
                    &format!("profiles.{name}.cwd"),
                    "is empty; remove it or give a directory".into(),
                );
            }
        }
        out
    }

    /// Writes the settings as TOML.
    pub fn to_toml(&self) -> std::result::Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }
}

/// The JSON Schema of `config.toml`, for editors that validate and complete TOML.
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Config);
    serde_json::to_string_pretty(&schema).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_of_the_plugins_that_were_taken_out_still_load() {
        let text = "[features]\ncommand_marks = true\ncommand_header = false\n\n\
                    [command_marks]\nsuccessful = true\n\n[command_header]\nquiet_for = \"ssh\"\n";
        let config = super::Config::parse(text, "config.toml", &["dark"]).expect("loads");
        let saved = toml::to_string(&config).expect("saves");
        assert!(
            !saved.contains("command_marks") && !saved.contains("command_header"),
            "{saved}"
        );
    }

    use super::*;

    const SCHEMES: &[&str] = &["dark", "light"];

    #[test]
    fn empty_file_gives_defaults_and_defaults_round_trip() {
        let c = Config::parse("", "config.toml", SCHEMES).expect("defaults");
        assert_eq!(c, Config::default());
        let text = c.to_toml().expect("encode");
        assert_eq!(
            Config::parse(&text, "config.toml", SCHEMES).expect("decode"),
            c
        );
    }

    #[test]
    fn the_json_schema_describes_the_settings_and_is_the_committed_one() {
        let schema = json_schema();
        assert!(schema.contains("\"scrollback\"") && schema.contains("\"use_keychain\""));
        let committed = include_str!("../../../schema/tessarum.schema.json");
        // Windows checkouts may turn line ends into CRLF.
        assert_eq!(
            committed.replace("\r\n", "\n").trim(),
            schema.trim(),
            "run: cargo run -q -p tessarum -- --schema > schema/tessarum.schema.json"
        );
    }

    #[test]
    fn files_without_a_version_are_current_and_newer_ones_are_refused() {
        let c = Config::parse("", "config.toml", SCHEMES).expect("parse");
        assert_eq!(c.version, CONFIG_VERSION);
        let ok = Config::parse("version = 1\n", "config.toml", SCHEMES);
        assert!(ok.is_ok());
        let err = Config::parse("version = 99\n", "config.toml", SCHEMES).expect_err("newer");
        assert!(err.to_string().contains("newer Tessarum"), "{err}");
    }

    #[test]
    fn the_vault_locks_itself_after_fifteen_minutes_unless_told_otherwise() {
        assert_eq!(Config::default().vault.autolock_minutes, 15);
        let c = Config::parse("[vault]\nautolock_minutes = 0\n", "config.toml", SCHEMES)
            .expect("parse");
        assert_eq!(c.vault.autolock_minutes, 0);
        assert!(Config::parse("[vault]\nautolock = 1\n", "config.toml", SCHEMES).is_err());
    }

    #[test]
    fn partial_files_fill_in_the_rest() {
        let c = Config::parse(
            "[appearance]\nfont_size = 16\n[profiles.zsh]\nprogram = \"/bin/zsh\"\n",
            "config.toml",
            SCHEMES,
        )
        .expect("parse");
        assert_eq!(c.appearance.font_size, 16.0);
        assert_eq!(c.appearance.scheme, "dark");
        assert_eq!(c.profiles["zsh"].program.as_deref(), Some("/bin/zsh"));
        assert!(c.profiles.contains_key("shell"), "built-in profile stays");
    }

    #[test]
    fn syntax_errors_name_line_and_column() {
        let err = Config::parse(
            "[terminal]\nscrollback = \"lots\"\n",
            "config.toml",
            SCHEMES,
        )
        .expect_err("wrong type")
        .to_string();
        assert!(err.starts_with("config.toml:2:"), "{err}");
        assert!(err.contains("whole number"), "{err}");
    }

    #[test]
    fn unknown_keys_are_reported_not_ignored() {
        let err = Config::parse("[appearance]\nfont_sise = 12\n", "c.toml", SCHEMES)
            .expect_err("typo")
            .to_string();
        assert!(err.contains("appearance.font_sise"), "{err}");

        // Loaded from disk the file still counts, and the typo is told.
        let (config, unknown) = Config::parse_lenient(
            "[appearance]\nfont_sise = 12\nfont_size = 17\n",
            "c.toml",
            SCHEMES,
        )
        .expect("loads");
        assert_eq!(config.appearance.font_size, 17.0);
        assert_eq!(unknown.len(), 1);
    }

    #[test]
    fn out_of_range_and_dangling_references_are_listed_together() {
        let text = "default_profile = \"nope\"\n[appearance]\nfont_size = 500\nscheme = \"neon\"\n[terminal]\nscrollback = 5\n";
        let err = Config::parse(text, "c.toml", SCHEMES)
            .expect_err("invalid")
            .to_string();
        for needle in [
            "appearance.font_size",
            "appearance.scheme",
            "terminal.scrollback",
            "default_profile",
        ] {
            assert!(err.contains(needle), "missing {needle} in {err}");
        }
        assert!(err.contains("available: dark, light"));
        assert_eq!(err.lines().count(), 4);
    }

    #[test]
    fn profiles_check_their_scheme() {
        let err = Config::parse("[profiles.x]\nscheme = \"ghost\"\n", "c.toml", SCHEMES)
            .expect_err("bad scheme")
            .to_string();
        assert!(err.contains("profiles.x.scheme"), "{err}");
    }

    #[test]
    fn ssh_profiles_parse_with_their_fields() {
        let text = "[profiles.work]\nkind = \"ssh\"\nhost = \"h.example\"\nuser = \"ann\"\nport = 2200\nidentity = [\"~/.ssh/k\"]\nagent = false\n";
        let c = Config::parse(text, "config.toml", &["dark"]).expect("parses");
        let p = &c.profiles["work"];
        assert_eq!(
            (p.kind.as_str(), p.host.as_deref(), p.port),
            ("ssh", Some("h.example"), Some(2200))
        );
        assert_eq!(p.identity, ["~/.ssh/k"]);
        assert_eq!(p.agent, Some(false));
        let bad = Config::parse(
            "[profiles.w]\nkind = \"ssh\"\nport = 99999\n",
            "config.toml",
            &["dark"],
        );
        assert!(bad.is_err());
    }

    #[test]
    fn highlight_rules_are_read_and_checked() {
        let c = Config::parse(
            "[[highlight]]\npattern = \"ERROR|FAIL\"\ncolor = \"#ff5555\"\nbold = true\n",
            "config.toml",
            &["dark"],
        )
        .expect("parse");
        assert_eq!(c.highlight.len(), 1);
        assert!(c.highlight[0].bold);
        let mut bad = c.clone();
        bad.highlight[0].color = "red".into();
        bad.highlight.push(HighlightRule {
            pattern: "(".into(),
            color: "#000000".into(),
            bold: false,
        });
        let issues = bad.validate(&["dark"]);
        assert!(issues.iter().any(|i| i.path == "highlight[0].color"));
        assert!(issues.iter().any(|i| i.path == "highlight[1].pattern"));
        assert_eq!(parse_hex_color("#0a0B0c"), Some((10, 11, 12)));
        assert_eq!(parse_hex_color("0a0b0c"), None);
        assert_eq!(parse_hex_color("#abc"), None);
    }

    #[test]
    fn quick_commands_are_read_and_checked() {
        let c = Config::parse(
            "[[quick_commands]]\nname = \"status\"\ncommand = \"systemctl status nginx\"\n",
            "config.toml",
            &["dark"],
        )
        .expect("parse");
        assert!(
            c.quick_commands[0].enter,
            "Enter is pressed unless told otherwise"
        );
        let mut bad = c.clone();
        bad.quick_commands[0].command = "a\nb".into();
        bad.quick_commands.push(QuickCommand {
            name: " ".into(),
            command: "x".into(),
            enter: true,
            group: String::new(),
        });
        let issues = bad.validate(&["dark"]);
        assert!(issues.iter().any(|i| i.path == "quick_commands[0].command"));
        assert!(issues.iter().any(|i| i.path == "quick_commands[1]"));
    }
}

#[cfg(test)]
mod persist_tests {
    use super::*;

    #[test]
    fn the_session_name_is_the_same_each_time_and_safe() {
        assert_eq!(persist_session_name("my server.1", 7), "tsr-my_server_1-7");
        assert_eq!(
            persist_session_name("my server.1", 7),
            persist_session_name("my server.1", 7)
        );
        assert!(
            persist_session_name("a;rm -rf /", 1)
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        );
    }

    #[test]
    fn the_command_tries_tmux_then_screen_then_the_shell() {
        let c = persist_command("tsr-x-1", None);
        let (t, s, sh) = (
            c.find("tmux new-session -A -s tsr-x-1"),
            c.find("screen -DR tsr-x-1"),
            c.find("SHELL"),
        );
        assert!(t < s && s < sh && t.is_some());
    }
}
