//! The window: tabs, split panes, search, paste confirmation, settings and session restore.
//!
//! The window only talks to sessions through `term-api`: every shell is opened from the module
//! registry, so SSH, serial and plugin-provided kinds will plug in the same way.

use crate::agent_state::Stopped;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use iced::futures::{SinkExt, StreamExt, channel::mpsc};
use iced::widget::{
    Canvas, Column, Row, button, center, column, container, mouse_area, pin, responsive, row,
    stack, text, text_editor,
};
use iced::{
    Background, Border, Color, Element, Fill, Font, Length, Point, Size, Subscription, Task, Theme,
    clipboard, keyboard, mouse, window,
};
use term_api::{OpenRequest, Registry};
use term_config::{Paths, Scheme, Settings};
use term_config::{TabPosition, load, watch as watch_config};
use term_core::{LocalModule, Match, Palette, Rgb, Session, SessionConfig, SessionEvent, Snapshot};
use term_ui::keymap::Command;
use term_ui::paste_guard::{self, Warning};
use term_ui::workspace::{Closed, PaneId, Rect, Split, TabId, Workspace};
use term_ui::{Bindings, CellMetrics, Gutter, Message as TermMessage, Selection, TerminalView};

use crate::icons::{Icon, icon};
use crate::palette;
use crate::persist::Saved;
use crate::ports_panel;
use crate::settings_ui;
use crate::sftp_panel;
use zeroize::Zeroizing;

const INITIAL_SIZE: Size = Size::new(960.0, 600.0);
const TAB_BAR: f32 = 38.0;
const SIDE_TABS: f32 = 190.0;
const GAP: f32 = 8.0;
/// Height of the strip above a connection pane.
const CONN_BAR: f32 = 30.0;
/// Space the macOS traffic lights take at the left of the merged title bar.
/// Always off: the tabs share one row with the window buttons (macOS). Kept as a switch for
/// the code that depends on it.
static NATIVE_TITLEBAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// macOS, tabs in the title bar: lets the system move the window by a press in the strip (the
/// pointer is on empty space) or not (it is on a tab, which must get the press to be dragged).
fn title_grip(movable: bool) -> Task<Msg> {
    #[cfg(target_os = "macos")]
    if !NATIVE_TITLEBAR.load(std::sync::atomic::Ordering::Relaxed) {
        return window::oldest().and_then(move |id| {
            window::run(id, move |w| crate::mac::set_movable(w, movable)).discard()
        });
    }
    let _ = movable;
    Task::none()
}

/// Whether the window's title is set by us rather than by the toolkit: on macOS with the tabs
/// in the title bar, where a new title moves the window buttons (see `mac::set_title`).
fn own_title() -> bool {
    cfg!(target_os = "macos") && !NATIVE_TITLEBAR.load(std::sync::atomic::Ordering::Relaxed)
}

/// macOS, tabs in the title bar: names the window and keeps its buttons where they are.
fn retitle(title: String) -> Task<Msg> {
    #[cfg(target_os = "macos")]
    if own_title() {
        return window::oldest().and_then(move |id| {
            let title = title.clone();
            window::run(id, move |w| {
                crate::mac::set_title(w, &title, f64::from(TAB_BAR));
            })
            .discard()
        });
    }
    let _ = title;
    Task::none()
}

/// macOS, tabs in the title bar: puts the window buttons in the middle of the strip.
fn center_window_buttons() -> Task<Msg> {
    #[cfg(target_os = "macos")]
    if !NATIVE_TITLEBAR.load(std::sync::atomic::Ordering::Relaxed) {
        return window::oldest().and_then(|id| {
            window::run(id, |w| crate::mac::center_buttons(w, f64::from(TAB_BAR))).discard()
        });
    }
    Task::none()
}

/// Room the strip leaves on the left for the window buttons drawn in the title bar area.
/// The width of one tab when `count` tabs share a strip `strip` pixels wide.
fn tab_width_for(strip: f32, count: usize) -> f32 {
    if count == 0 || !strip.is_finite() {
        return TAB_WIDTH;
    }
    ((strip - STRIP_EXTRAS) / count as f32).clamp(TAB_MIN_WIDTH, TAB_WIDTH)
}

fn traffic_lights() -> f32 {
    if cfg!(target_os = "macos") && !NATIVE_TITLEBAR.load(std::sync::atomic::Ordering::Relaxed) {
        78.0
    } else {
        0.0
    }
}
/// Where the first tab starts: after the window buttons and the sidebar button.
fn strip_lead() -> f32 {
    traffic_lights() + 30.0
}
/// Width of the servers sidebar.
const SIDEBAR_W: f32 = 270.0;
const UI_FONT: Font = Font::with_name("Source Sans 3");
const MUTED: Color = Color::from_rgb(0.55, 0.57, 0.6);

/// The program icon for the window and the task bar. A broken picture only means no icon.
fn window_icon() -> Option<window::Icon> {
    let data = include_bytes!("../../../packaging/icon/icon-256.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(data.as_slice()))
        .read_info()
        .ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    window::icon::from_rgba(buf, info.width, info.height).ok()
}

/// The highlight rules of the settings, compiled, with what was wrong with the ones that were not.
fn build_highlighter(config: &term_config::Config) -> (term_core::Highlighter, Vec<String>) {
    let specs: Vec<term_core::RuleSpec> = config
        .highlight
        .iter()
        .filter_map(|r| {
            let (red, green, blue) = term_config::parse_hex_color(&r.color)?;
            Some(term_core::RuleSpec {
                pattern: r.pattern.clone(),
                color: term_core::Rgb {
                    r: red,
                    g: green,
                    b: blue,
                },
                bold: r.bold,
            })
        })
        .collect();
    term_core::Highlighter::new(&specs)
}

/// `[user@]host[:port]` as an SSH profile, when the text looks like an address.
fn profile_from_address(text: &str) -> Option<term_config::Profile> {
    let t = text.trim();
    if t.is_empty() || t.len() > 255 || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (user, rest) = match t.split_once('@') {
        Some((u, r))
            if !u.is_empty()
                && u.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) =>
        {
            (Some(u.to_string()), r)
        }
        Some(_) => return None,
        None => (None, t),
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, Some(p.parse::<u16>().ok().filter(|p| *p > 0)?)),
        None => (rest, None),
    };
    let ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !ok {
        return None;
    }
    Some(term_config::Profile {
        kind: "ssh".into(),
        host: Some(host.to_string()),
        user,
        port,
        ..Default::default()
    })
}

/// A copy made for editing: the path on the server, the path here, the server's file then.
type EditCopy = (String, PathBuf, crate::sftp_edit::Stamp);

/// Waits for the next save of a copy and reports it; says nothing once the panel is gone.
fn sftp_edit_watch(
    pane: PaneId,
    remote: String,
    local: PathBuf,
    since: std::time::SystemTime,
    alive: &Arc<()>,
) -> Task<Msg> {
    Task::perform(
        crate::sftp_edit::next_save(local, since, Arc::downgrade(alive)),
        move |found| match found {
            Some(at) => Msg::SftpEditSaved(pane, remote.clone(), at),
            None => Msg::Noop,
        },
    )
}

/// Runs a cloud's own tool to list machines. It uses the account and region set up for it.
async fn list_cloud(cloud: term_config::Cloud) -> Result<term_config::Imported, String> {
    let (program, args) = cloud.command();
    let home = dirs::home_dir();
    let mut path = term_config::search_path(std::env::var_os("PATH").as_deref(), home.as_deref())
        .unwrap_or_default();
    // Google's installer puts its tools in the home folder.
    if let Some(home) = &home {
        let mut folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
        folders.push(home.join("google-cloud-sdk").join("bin"));
        path = std::env::join_paths(folders).unwrap_or(path);
    }
    let tool = term_config::find_program(program, Some(&path))
        // The Mac application of Tailscale carries its tool inside itself.
        .or_else(|| {
            let inside = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";
            (program == "tailscale")
                .then(|| term_config::find_program(inside, None))
                .flatten()
        })
        .ok_or_else(|| crate::i18n::trf("`{}` is not installed", &[program]))?;
    let mut command = tokio::process::Command::new(&tool);
    command
        .args(args)
        .env("PATH", &path)
        .env("AWS_PAGER", "")
        .env("CLOUDSDK_CORE_DISABLE_PROMPTS", "1")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let output = tokio::time::timeout(std::time::Duration::from_secs(120), command.output())
        .await
        .map_err(|_| crate::i18n::trf("`{}` did not answer", &[program]))?
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let line = said.lines().map(str::trim).find(|l| !l.is_empty());
        return Err(line.unwrap_or(program).chars().take(300).collect());
    }
    term_config::import_cloud(
        cloud,
        &String::from_utf8_lossy(&output.stdout),
        &tool.to_string_lossy(),
        &path.to_string_lossy(),
    )
    .map_err(|e| e.to_string())
}

/// Opens a web page in the default browser; nothing happens when there is none.
fn open_url(url: &str) {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let child = crate::reap::spawn(Command::new("open").arg(url));
    // Not `cmd /c start`: the address may come from a terminal and cmd would run a `&` in it.
    #[cfg(target_os = "windows")]
    let child =
        crate::reap::spawn(Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let child = crate::reap::spawn(Command::new("xdg-open").arg(url));
    if let Err(e) = child {
        tracing::warn!("cannot open the browser: {e}");
    }
}

/// Shows a file in the system's file manager. A missing file manager is not an error worth a
/// dialog: nothing happens.
fn reveal_in_file_manager(path: &std::path::Path) {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let child = crate::reap::spawn(Command::new("open").arg("-R").arg(path));
    #[cfg(target_os = "windows")]
    let child =
        crate::reap::spawn(Command::new("explorer").arg(format!("/select,{}", path.display())));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let child = crate::reap::spawn(Command::new("xdg-open").arg(path.parent().unwrap_or(path)));
    if let Err(e) = child {
        tracing::warn!("cannot open the file manager: {e}");
    }
}

pub fn run() -> iced::Result {
    crate::fonts::warm_up();
    // SSH and SFTP speak the language of the window.
    term_api::i18n::set_translator(crate::i18n::tr);
    iced::application(App::boot, App::update, App::view)
        .executor::<crate::executor::Executor>()
        .title(App::title)
        .subscription(App::subscription)
        .theme(App::theme)
        .style(App::style)
        .font(include_bytes!("../assets/fonts/SourceSans3-Variable.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/SymbolsNerdFontMono-Regular.ttf").as_slice())
        .default_font(UI_FONT)
        .window(window::Settings {
            size: INITIAL_SIZE,
            min_size: Some(Size::new(480.0, 280.0)),
            exit_on_close_request: false,
            transparent: true,
            blur: startup_blur(),
            icon: window_icon(),
            #[cfg(target_os = "macos")]
            platform_specific: {
                // The tabs-in-the-title-bar look makes the system take presses there as window
                // drags, so a tab cannot be dragged; the default is the system title bar.
                let integrated = !NATIVE_TITLEBAR.load(std::sync::atomic::Ordering::Relaxed);
                window::settings::PlatformSpecific {
                    title_hidden: integrated,
                    titlebar_transparent: integrated,
                    fullsize_content_view: integrated,
                }
            },
            ..window::Settings::default()
        })
        .antialiasing(false)
        .run()
}

#[derive(Debug, Clone)]
enum Msg {
    /// A click on the mark of a command: copy what it printed.
    CopyBlock(PaneId, usize),
    /// Scroll back to the line of the command at the top of the view.
    JumpToCommand(PaneId, usize),
    Chat(crate::chat::Msg),
    ToggleChat,
    Runbook(crate::runbook::Msg),
    ToggleRunbooks,
    /// The panel of changes.
    Changes(crate::changes::Msg),
    ToggleChanges,
    /// Time to look at the folder again.
    PollChanges,
    /// The pointer came over the panel on the right, or left it.
    OverDock(bool),
    /// The left button went down while a panel on the right is open.
    DockPress,
    /// The recordings and the bar of the tab that plays one.
    Replay(crate::replay::Msg),
    /// The pointer came over that bar, or left it.
    OverPlayer(bool),
    Term(PaneId, TermMessage),
    Session(PaneId, SessionEvent),
    Frame(std::time::Instant),
    SystemTheme(iced::theme::Mode),
    Blink,
    Resized(Size),
    Pasted(Option<String>),
    ConfirmPaste,
    CancelPaste,
    ConfirmClose,
    CancelClose,
    // Tabs
    TabPress(usize),
    TabHover(usize),
    TabLeave,
    DragWindow,
    /// The pointer is over the empty part of the strip (true) or over the tabs (false): macOS
    /// lets a press move the window only in the first case, so a tab can be dragged.
    TitleGrip(bool),
    PortsToggle(PaneId),
    Ports(PaneId, ports_panel::Msg),
    PortsDone(PaneId, Result<(), String>),
    TogglePinPane(PaneId),
    PaletteInput(String),
    PaletteMove(i32),
    PaletteRun(Option<usize>),
    UnlockInput(String),
    UnlockSubmit,
    UnlockCancel,
    Reconnect(PaneId),
    /// A kept connection tries again by itself.
    AutoReconnect(PaneId),
    SftpToggle(PaneId),
    /// The save dialog answered: where to put the file (None: cancelled).
    SftpSavePicked(PaneId, String, Option<PathBuf>),
    /// The open dialog answered: what to send.
    SftpUploadPicked(PaneId, Vec<PathBuf>),
    Sftp(PaneId, sftp_panel::Msg),
    /// The copy of a server file is ready to be edited.
    SftpEditReady(PaneId, Result<EditCopy, String>),
    /// The file of another program to take servers from.
    ImportPicked(Option<PathBuf>),
    /// What a cloud's tool listed.
    CloudListed(Result<term_config::Imported, String>),
    /// How a delete, rename, new folder or permission change ended.
    SftpChanged(PaneId, String, Result<String, String>),
    /// The copy of the file at this path was saved.
    SftpEditSaved(PaneId, String, std::time::SystemTime),
    /// How sending a saved copy went: the path, and the server's file afterwards.
    SftpEditSent(PaneId, String, Result<crate::sftp_edit::Stamp, String>),
    SftpReady(
        PaneId,
        Result<(SftpHandle, String, Vec<term_sftp::Entry>), String>,
    ),
    SftpListed(PaneId, String, Result<Vec<term_sftp::Entry>, String>),
    SftpDone(PaneId, Result<String, String>),
    Dropped(PathBuf),
    OpenSettings,
    SettingsTabPress,
    CloseSettings,
    Settings(settings_ui::Msg),
    RenameInput(String),
    AskInput(String),
    /// Ask the model about what is on the screen of a pane: explain it (false) or fix it (true).
    AiScreen(PaneId, bool),
    /// Stop (or start) recording the pane.
    ToggleRecord(PaneId),
    /// Time to look at the global shortcut.
    QuakePoll,
    /// Running containers and pods were found.
    Containers(std::collections::BTreeMap<String, term_config::Profile>),
    AskGo,
    /// The model answered: pane, a question (else a command), from the screen buttons, the text.
    AskAnswer(u64, PaneId, bool, bool, Result<String, String>),
    /// Types a suggested command at the prompt of a pane, without running it.
    AiType(PaneId, String),
    /// Copies text.
    AiCopy(String),
    CloseAnswer,
    /// The follow-up question under an answer is being typed.
    AiFollow(String),
    AiFollowGo,
    /// Open the box for writing more about the text.
    AiDetail(PaneId),
    /// The answer of the releases page; `true`: asked at start, so say something only when
    /// there is a new version.
    UpdateFound(Result<Option<term_update::Found>, String>, bool),
    UpdateInstalled(Result<String, String>),
    Welcome(crate::welcome::Act),
    /// Collect the state of the server of a pane and have the model read it.
    ServerCheck(PaneId),
    /// A task on a server, step by step.
    ServerAgentOpen(PaneId),
    ServerAgent(server_agent::Msg2),
    ServerChecked(PaneId, Result<String, String>),
    /// The readings of the servers of a tab, to be compared; shown with that pane.
    ServersCompared(PaneId, Result<String, String>),
    /// Open all servers of a group in one tab.
    OpenGroup(String),
    ConfirmDanger,
    CancelDanger,
    /// Speak the selected text of a pane.
    ReadAloud(PaneId),
    AiDetailEdit(text_editor::Action),
    /// Send what was written: `true` asks for a fix, else for an explanation.
    AiDetailGo(bool),
    AiDetailClose,
    /// A click outside an open menu or box.
    Dismiss,
    /// A press that only has to be swallowed (on a window, so it does not reach the backdrop).
    Noop,
    RenameDone,
    ZsendInput(String),
    ZsendDone,
    Tick,
    /// Time to ask the server of the active tab for its load.
    PollLoad,
    /// Time to look at the folders and ports of the agents.
    PollAgents,
    AgentFacts(Vec<(PaneId, String)>),
    /// Look for panes tmux has opened.
    TmuxPoll,
    /// An agent asked something over MCP.
    McpCall(McpSlot),
    /// The person answered the question about typing for an agent.
    McpAnswer(bool),
    /// The answer: a reading for that pane, or nothing when it could not be read.
    Load(PaneId, Option<term_ssh::stats::Reading>),
    ZsendCancel,
    TabMenu(usize),
    TabAction(usize, TabAction),
    CloseTabMenu,
    CloseTab(usize),
    NewTab,
    ProfileMenu,
    Fullscreen,
    DividerHover(Option<usize>),
    QuickMenu(PaneId),
    QuickRun(PaneId, usize),
    /// A category of the commands menu is opened, or the open one closed.
    QuickGroup(String),
    QuickClose,
    QuickQuery(String),
    /// Enter in the search of the commands menu: the first match.
    QuickFirst,
    Tools(PaneId, Option<Vec<&'static str>>),
    ExplainFailed(PaneId),
    DismissFailed(PaneId),
    /// A blank of the command being filled in.
    QuickValue(usize, String),
    QuickSubmit,
    QuickCancel,
    /// The window came to the front, or left it.
    Away(bool),
    /// An assistant's spinner stopped a moment ago while the window was away.
    AgentSettled(PaneId),
    /// A copy of a project was made for an agent, or could not be: the agent's profile.
    CopyMade(String, Result<crate::worktree::Copy, String>),
    /// The words to find in all tabs.
    EverywhereInput(String),
    /// Go to a found line, by its place in the list.
    EverywhereGo(usize),
    NewTabProfile(String),
    PickerInput(String),
    PickerSubmit,
    PickerMove(i32),
    SidebarToggle,
    SidebarHover(bool),
    /// A key press while a shortcut is being recorded on the Hotkeys page.
    HotkeyKey(keyboard::Key, keyboard::Modifiers),
    /// Where the pointer is while the servers sidebar is open by hovering: the sidebar closes
    /// once the pointer is outside it, whatever the widgets reported.
    SidebarPointer(Point),
    SidebarFilter(String),
    SidebarEdit(String),
    SidebarNew,
    PickerClearRecent,
    // Dividers
    DividerPress(usize),
    PointerMoved(Point),
    PointerReleased,
    // Search
    SearchInput(String),
    SearchNext,
    SearchPrev,
    SearchCase,
    SearchWord,
    SearchRegex,
    SearchClose,
    Escape,
    // Housekeeping
    ConfigChanged,
    DismissNotice,
    Autosave,
    CloseRequested,
}

/// An SFTP client that can ride in messages.
#[derive(Clone)]
struct SftpHandle(Arc<term_sftp::SftpClient>);

impl std::fmt::Debug for SftpHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SftpHandle")
    }
}

/// The end of a reverse tunnel here: every connection goes to the gate for one provider.
struct GateTunnel(Arc<term_aigate::Gate>);

impl term_ssh::Tunnel for GateTunnel {
    fn accept(&self, stream: Box<dyn term_ssh::AsyncIo>) {
        let gate = Arc::clone(&self.0);
        tokio::spawn(async move { gate.serve(stream).await });
    }
}

struct Pane {
    /// The commands in view, for the marks beside the screen.
    blocks: Vec<term_core::VisibleBlock>,
    /// The command whose output fills the top of the view, when its own line is above it.
    above: Option<String>,
    session: Arc<Session>,
    snapshot: Snapshot,
    selection: Option<Selection>,
    /// The mouse was let go after selecting: the AI buttons may appear.
    selection_done: bool,
    /// The grey rest of a command shown after the cursor.
    suggestion: Option<String>,
    profile: String,
    /// Module kind the pane was opened with (`local`, `ssh`, ...).
    kind: String,
    /// What the toolbar shows for connections, such as `ann@host:22`.
    label: Option<String>,
    /// The connection ended but the pane stays so it can be reconnected.
    ended: bool,
    /// A password or code was typed for the question on the screen now.
    answered: bool,
    /// When the last one was typed; a wrong answer is not repeated at once.
    answered_at: Option<std::time::Instant>,
}

/// An MCP request on its way to the window; the slot is emptied by whoever takes it.
#[derive(Clone)]
struct McpSlot(Arc<Mutex<Option<term_mcp::Request>>>);

impl std::fmt::Debug for McpSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("McpSlot")
    }
}

/// Typing for an agent, waiting for the person to say yes.
struct McpSend {
    pane: PaneId,
    text: String,
    /// The answer is what the command printed, once it has ended.
    run: bool,
    /// Where it would be typed, as the person knows it.
    place: String,
    reply: tokio::sync::oneshot::Sender<Result<String, String>>,
}

/// A close that waits for the answer to "Close this?".
enum Closing {
    Pane(PaneId),
    /// By id, not by place: a tab whose shell ends while the question is open moves the others.
    Tabs(Vec<term_ui::workspace::TabId>),
}

struct PendingPaste {
    /// The pane the paste was asked for.
    pane: PaneId,
    text: String,
    warnings: Vec<Warning>,
}

struct Search {
    query: String,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    /// Why the pattern cannot be used.
    error: Option<String>,
    pane: PaneId,
    matches: Vec<Match>,
    current: Option<usize>,
}

/// What is needed to bring a closed tab back.
struct ClosedTab {
    profile: String,
    cwd: Option<PathBuf>,
    name: Option<String>,
    pinned: bool,
    color: Option<String>,
}

/// What to do once the vault is open.
enum Pending {
    NewTab(String, Option<PathBuf>),
    Split(Split),
    Reconnect(PaneId),
    /// Put the question about the screen again, once the vault is open: the text and what was
    /// written about it are kept, though the selection may be gone by then.
    Ai {
        pane: PaneId,
        text: String,
        question: bool,
        screen: String,
    },
}

/// A command that ran at least this long is worth a note when it ends out of sight.
const LONG_COMMAND: std::time::Duration = std::time::Duration::from_secs(10);

/// Adds to the settings of a local shell what makes it write command marks, if it can.
fn mark_commands(settings: &mut toml::Table, dir: &std::path::Path) {
    let program = settings.get("program").and_then(|v| v.as_str());
    let args: Vec<String> = settings
        .get("args")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().map(String::from))
        .collect();
    let env: Vec<(String, String)> = settings
        .get("env")
        .and_then(|v| v.as_table())
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect();
    match term_core::shell_integration(program, &args, &env, dir) {
        Ok(added) => {
            if !added.env.is_empty() {
                let table = settings
                    .entry("env")
                    .or_insert_with(|| toml::Value::Table(toml::Table::new()));
                if let Some(table) = table.as_table_mut() {
                    table.extend(added.env.into_iter().map(|(k, v)| (k, v.into())));
                }
            }
            // Long options go before the short ones bash is given.
            if !added.args.is_empty() {
                let all: Vec<toml::Value> = added
                    .args
                    .into_iter()
                    .chain(args)
                    .map(toml::Value::from)
                    .collect();
                settings.insert("args".into(), all.into());
            }
        }
        // Without the marks the shell is still a shell.
        Err(e) => tracing::warn!(%e, "command blocks could not be set up"),
    }
}

/// Lines for `~/.bashrc` that write the command marks (OSC 133).
const SETUP_BASH: &str = r#"PS1='\[\e]133;A\a\]'"$PS1"'\[\e]133;B\a\]'
PS0='\[\e]133;C\a\]'
PROMPT_COMMAND='printf "\e]133;D;%s\a" "$?"'"${PROMPT_COMMAND:+;$PROMPT_COMMAND}""#;

/// Lines for `~/.zshrc`.
const SETUP_ZSH: &str = r#"autoload -Uz add-zsh-hook
__tess_precmd() { print -Pn '\e]133;D;%?\a\e]133;A\a' }
__tess_preexec() { print -Pn '\e]133;C\a' }
add-zsh-hook precmd __tess_precmd
add-zsh-hook preexec __tess_preexec
PS1=$PS1'%{\e]133;B\a%}'"#;

/// Lines for fish.
const SETUP_FISH: &str = r#"function __tess_prompt --on-event fish_prompt
    printf '\e]133;D;%s\a\e]133;A\a\e]133;B\a' $status
end
function __tess_preexec --on-event fish_preexec
    printf '\e]133;C\a'
end"#;

struct Unlock {
    pass: Zeroizing<String>,
    error: Option<String>,
    then: Option<Pending>,
}

/// What the tab menu can do to a tab.
#[derive(Debug, Clone)]
enum TabAction {
    Rename,
    Duplicate,
    TogglePin,
    Color(Option<String>),
    OpenSftp,
    NewTerminal,
    NewWindow,
    Close,
    CloseOthers,
    CloseRight,
    CloseLeft,
    CopyPath,
    Export,
    Broadcast,
    SaveAsProfile,
    NewWithProfile,
    SplitColumns,
    SplitRows,
}

struct CommandPalette {
    query: String,
    selected: usize,
    items: Vec<palette::Item>,
}

/// The text being asked about and what the person writes about it.
struct AiDetail {
    pane: PaneId,
    /// The terminal text, taken when the box opened.
    tail: String,
    words: text_editor::Content,
}

/// What the model is asked to do with a piece of terminal text; `words` is what the person wrote.
fn detail_instruction(fix: bool, words: &str) -> String {
    let words = words.trim();
    if fix {
        let base = "The text shows a problem. Give one command that fixes it or finds its cause.";
        if words.is_empty() {
            base.to_string()
        } else {
            format!("{base}\nThe person adds: {words}")
        }
    } else if words.is_empty() {
        "Explain what this text means: what happened, whether anything is wrong, and what to do next."
            .to_string()
    } else {
        format!("About the terminal text below: {words}")
    }
}

/// What a tab's mark says about the assistant in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentMark {
    Working,
    Waiting,
    Done,
}

/// The box of "Ask AI for a command".
struct AskAi {
    pane: PaneId,
    text: String,
    busy: bool,
    /// A question to answer in words, not a command to type.
    question: bool,
    /// The text of the screen, sent along (explain and fix).
    screen: Option<String>,
    /// Which request is being waited for.
    ticket: u64,
}

/// A number no other request to a model or a server has had, so that an answer which arrives
/// after its box was closed is not taken for the answer to a newer one.
fn ticket() -> u64 {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

struct Rename {
    index: usize,
    text: String,
}

struct DividerDrag {
    path: Vec<bool>,
    split: Split,
    area: Rect,
}

/// Colors derived from the active scheme.
struct Look {
    bg: Color,
    chrome: Color,
    divider: Color,
}

fn rgb(c: term_api::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

/// `bg` mixed toward black: the tab strip is darker than the terminal, as the selected tab is
/// the terminal's own colour.
fn darken(bg: Color, amount: f32) -> Color {
    Color::from_rgb(
        bg.r * (1.0 - amount),
        bg.g * (1.0 - amount),
        bg.b * (1.0 - amount),
    )
}

/// A color a little darker (dark schemes) or lighter (light schemes) than `bg`, for the chrome.
fn mix_colour(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: crate::anim::mix(a.r, b.r, t),
        g: crate::anim::mix(a.g, b.g, t),
        b: crate::anim::mix(a.b, b.b, t),
        a: crate::anim::mix(a.a, b.a, t),
    }
}

fn shifted(bg: Color, amount: f32) -> Color {
    let target = if luma(bg) > 0.5 { 0.0 } else { 1.0 };
    let m = |c: f32| c + (target - c) * amount;
    Color::from_rgb(m(bg.r), m(bg.g), m(bg.b))
}

/// A button without chrome: transparent, with a soft highlight on hover. Used in the tab strip.
/// Whether the window should blur the desktop behind it. The toolkit takes this only when the
/// window is created, so it is read from the settings file before the app starts.
fn startup_blur() -> bool {
    startup_config().is_some_and(|c| c.appearance.blur)
}

fn startup_config() -> Option<term_config::Config> {
    Paths::default_location()
        .ok()
        .map(|p| load(&p, None).settings.config)
}

/// Things that fade in and out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum AnimKey {
    Tab(usize),
    Divider(usize),
    Picker,
    Sidebar,
    /// How far a category of the commands menu is unfolded.
    Group(usize),
    /// How far the panes have moved aside for the pinned side bar.
    Dock,
}

/// Width of a tab in the horizontal strip.
const TAB_WIDTH: f32 = 200.0;
/// The narrowest a tab gets when many are open: the number and the start of the title.
const TAB_MIN_WIDTH: f32 = 64.0;
/// Room the strip keeps besides the tabs: window buttons, sidebar button, new-tab and menu
/// buttons, the buttons of the panels on the right, the gear and a sliver to drag the window by.
const STRIP_EXTRAS: f32 = 256.0;
/// A tab narrower than this shows its title only, without the number or the shortcut.
const HINT_MIN_TAB_WIDTH: f32 = 110.0;
/// A connection strip narrower than this shows pictures without words.
const CONN_WORDS_WIDTH: f32 = 820.0;
/// Height of the macOS title bar, which the window buttons lie in.
const TITLE_HEIGHT: f32 = 28.0;
/// Height of one tab in a column of tabs.
const SIDE_ROW: f32 = 34.0;
const MENU_WIDTH: f32 = 230.0;
/// The full tab menu is about this tall.
const MENU_HEIGHT: f32 = 500.0;

/// Colors offered for tabs.
const TAB_COLORS: [(&str, &str); 7] = [
    ("blue", "#0275d8"),
    ("green", "#5cb85c"),
    ("orange", "#f0ad4e"),
    ("red", "#d9534f"),
    ("purple", "#8e5bd6"),
    ("teal", "#20b2aa"),
    ("gray", "#8a8f98"),
];

fn flat(fg: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(Color { a: 0.12, ..fg })),
            button::Status::Pressed => Some(Background::Color(Color { a: 0.2, ..fg })),
            _ => None,
        };
        button::Style {
            background: bg,
            text_color: if matches!(status, button::Status::Active) {
                Color { a: 0.7, ..fg }
            } else {
                fg
            },
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The small round buttons on a tab (menu, close): faint until the pointer is on them, then a
/// soft round highlight behind a full-strength icon.
fn tab_button(fg: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, icon) = match status {
            button::Status::Hovered => (Some(Color { a: 0.16, ..fg }), 1.0),
            button::Status::Pressed => (Some(Color { a: 0.26, ..fg }), 1.0),
            _ => (None, 0.55),
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: Color { a: icon, ..fg },
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

fn luma(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// `#rrggbb` to a colour.
fn parse_hex(s: &str) -> Option<Color> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn palette_of(scheme: &Scheme, min_contrast: f32) -> Palette {
    let r = |c: term_api::Color| Rgb {
        r: c.r,
        g: c.g,
        b: c.b,
    };
    let mut ansi = [Rgb::default(); 16];
    for (dst, src) in ansi.iter_mut().zip(scheme.ansi) {
        *dst = r(src);
    }
    Palette {
        ansi,
        foreground: r(scheme.foreground),
        background: r(scheme.background),
        cursor: r(scheme.cursor),
        min_contrast: f64::from(min_contrast),
    }
}

/// `Font::with_name` needs a `'static` name; each distinct family is leaked once.
fn font_for(family: &str) -> Font {
    static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    if family.trim().is_empty() {
        return match () {
            _ if cfg!(target_os = "macos") => Font::with_name("Menlo"),
            _ if cfg!(target_os = "windows") => Font::with_name("Consolas"),
            _ => Font::MONOSPACE,
        };
    }
    let Ok(mut names) = NAMES.get_or_init(Default::default).lock() else {
        return Font::MONOSPACE;
    };
    let name = *names
        .entry(family.to_string())
        .or_insert_with(|| Box::leak(family.to_string().into_boxed_str()));
    Font::with_name(name)
}

struct App {
    /// An extra window opened from another one: it does not restore, save or share the
    /// session, the global shortcut or the agent connection.
    secondary: bool,
    registry: Registry,
    paths: Option<Paths>,
    settings: Settings,
    font: Font,
    bindings: Bindings,
    /// Highlight rules from the settings, compiled.
    highlighter: term_core::Highlighter,
    workspace: Workspace,
    panes: HashMap<PaneId, Pane>,
    metrics: CellMetrics,
    window: Size,
    dirty: HashSet<PaneId>,
    blink_on: bool,
    /// When the vault was last used or opened; it locks after the configured idle time.
    vault_used: std::time::Instant,
    title: String,
    pending_paste: Option<PendingPaste>,
    pending_close: Option<Closing>,
    /// Kept connections that dropped: how many tries in a row, and when the last began.
    reconnects: std::collections::HashMap<PaneId, (u32, std::time::Instant)>,
    /// tmux connections: each shows new tmux panes as new tabs of the profile it was opened from.
    tmux: Vec<(Arc<term_tmux::Control>, String)>,
    pending_mcp: Option<McpSend>,
    /// Agents that wait for the command they ran in a pane to end.
    agent_runs: HashMap<PaneId, tokio::sync::oneshot::Sender<Result<String, String>>>,
    /// Last server load reading of each pane and the CPU use worked out from the two last ones.
    load: HashMap<PaneId, (term_ssh::stats::Reading, Option<f32>)>,
    search: Option<Search>,
    divider_drag: Option<DividerDrag>,
    /// The divider under the pointer.
    divider_hover: Option<usize>,
    tab_drag: Option<usize>,
    /// Where the pointer last was over the strip or a drag.
    pointer: Point,
    profile_menu: bool,
    /// What is typed in the profile picker.
    picker: String,
    /// Reverse tunnels opened for agents: (pane, provider) to the server's port and the token.
    agent_tunnels: std::collections::HashMap<(PaneId, String), (u16, String)>,
    /// The highlighted line of the picker (counted over the lines it shows).
    picker_sel: usize,
    /// The servers sidebar stays open (otherwise it slides out when the pointer is at the left edge).
    sidebar_pinned: bool,
    ask_ai: Option<AskAi>,
    /// The last answer to a question, shown in a card until closed.
    ai_answer: Option<crate::answer::Card>,
    /// The follow-up question being typed under that answer.
    ai_follow: Option<String>,
    /// The box for writing more about a piece of text, before it is sent.
    ai_detail: Option<AiDetail>,
    /// The welcome card is shown; holds what the last import on it did.
    welcome: Option<String>,
    /// A command held back until the person says yes.
    danger: Option<Danger>,
    /// Where looking for a newer version stands.
    update_state: settings_ui::Update,
    /// The voice reading selected text.
    speaker: crate::speak::Speaker,
    /// Panes where an assistant is working right now.
    agent_working: HashSet<PaneId>,
    /// Panes where it stopped while their tab was not looked at.
    agent_stopped: HashMap<PaneId, Stopped>,
    /// A settings switch was just pressed: run frames until its knob has arrived.
    switch_kick: bool,
    sidebar_hover: bool,
    sidebar_filter: String,
    /// Profiles opened lately, newest first.
    recent: Vec<String>,
    hover_tab: Option<usize>,
    /// Smooth hover transitions for tabs and dividers.
    anim: crate::anim::Anims<AnimKey>,
    last_frame: Option<std::time::Instant>,
    /// The settings page, when open as a tab.
    settings_page: Option<settings_ui::State>,
    rename: Option<Rename>,
    /// A ZMODEM send waits for file paths: the pane and what is typed.
    zsend: Option<(PaneId, String)>,
    /// Panes whose bell rang while their tab was in the background.
    alerts: std::collections::HashSet<PaneId>,
    /// What programs report about their progress (OSC 9;4), per pane.
    progress: HashMap<PaneId, term_core::ProgressReport>,
    /// The shortcut that shows and hides the window from any program.
    quake: crate::quake::Quake,
    /// Commands that ran, for suggestions while typing.
    history: crate::history::History,
    /// The notice on screen and since when, for hiding it.
    notice_seen: Option<(String, std::time::Instant)>,
    /// Panes with a ZMODEM transfer running, for the progress line.
    transfers: std::collections::HashSet<PaneId>,
    palette: Option<CommandPalette>,
    tab_menu: Option<usize>,
    /// A pane shown alone in its tab.
    maximized: Option<PaneId>,
    /// Typing goes to every pane of the active tab.
    broadcast: bool,
    fullscreen: bool,
    /// The AI chat on the right.
    chat: crate::chat::Chat,
    runbooks: crate::runbook::Runbooks,
    changes: crate::changes::Changes,
    over_dock: bool,
    /// Arguments for the panes about to be restored.
    resuming: HashMap<PaneId, Vec<String>>,
    /// The branch and ports written on agent tabs.
    agent_facts: HashMap<PaneId, String>,
    /// The window with the recordings, while it is open.
    library: Option<crate::replay::Library>,
    /// The tabs that play one.
    players: HashMap<PaneId, crate::replay::Player>,
    /// The pointer is on the bar of one, and whether the keyboard was left there.
    over_player: bool,
    in_player: bool,
    /// Stops the answer being written.
    chat_stop: Option<iced::task::Handle>,
    /// The pane whose quick commands menu is open.
    quick_menu: Option<PaneId>,
    /// The category of the commands menu that is open: `None` is the first, empty is none.
    quick_group: Option<String>,
    /// What is typed in the search of the commands menu.
    quick_query: String,
    /// The categories each server has programs for, once asked.
    tools: HashMap<PaneId, Vec<&'static str>>,
    /// The exit code of the last command of a pane, when it failed.
    failed: HashMap<PaneId, i32>,
    /// A saved command waiting for its blanks.
    quick_form: Option<QuickForm>,
    server_agent: Option<server_agent::Run>,
    /// The window is not in front: what happens is said through the system.
    away: bool,
    /// When each pane last had a notification, so that one cannot flood the screen.
    told: HashMap<PaneId, std::time::Instant>,
    /// What would have been shown, for the tests.
    #[cfg(test)]
    said: Vec<(String, String)>,
    /// The box that looks through every tab.
    everywhere: Option<find_all::Everywhere>,
    plugins: Vec<term_plugin::Plugin>,
    vault: Option<term_vault::Vault>,
    unlock: Option<Unlock>,
    sftp: HashMap<PaneId, sftp_panel::Panel>,
    ports: HashMap<PaneId, ports_panel::Panel>,
    /// Recently closed tabs, newest last.
    closed: Vec<ClosedTab>,
    /// The settings tab is the one shown.
    settings_active: bool,
    /// Text size change from zooming, in points.
    zoom: f32,
    /// Tabs that printed something while in the background.
    activity: HashSet<TabId>,
    problems: Vec<String>,
    notice: Option<String>,
}

fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("search")
}

/// Asks a server what it is: the kernel and, on Linux, the distribution.
const SERVER_SYSTEM: &str = "uname -srm; grep '^PRETTY_NAME=' /etc/os-release 2>/dev/null";

/// The answer to [`SERVER_SYSTEM`] in one line. What the server says goes to a model, so it is
/// kept short and to plain characters.
fn server_system(answer: &str) -> Option<String> {
    let mut lines = answer.lines();
    let kernel = lines.next()?;
    let distribution = lines.find_map(|l| l.strip_prefix("PRETTY_NAME="));
    let all = match distribution {
        Some(d) => format!("{}, {kernel}", d.trim_matches('"')),
        None => kernel.to_string(),
    };
    let clean: String = all
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " .,_-()/+".contains(*c))
        .take(120)
        .collect();
    (!clean.trim().is_empty()).then(|| clean.trim().to_string())
}

/// Runs `work`, which blocks, away from the window.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

fn check_for_update(quiet: bool) -> Task<Msg> {
    Task::perform(
        blocking(|| term_update::check(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())),
        move |answer| Msg::UpdateFound(answer, quiet),
    )
}

impl App {
    fn boot() -> (Self, Task<Msg>) {
        let mut registry = Registry::new();
        let mut notice = None;
        if let Err(e) = registry.load(&LocalModule) {
            notice = Some(crate::i18n::trf(
                "Cannot load the shell module: {}",
                &[&e.to_string()],
            ));
        }
        let paths = Paths::default_location()
            .inspect_err(|e| tracing::warn!(%e, "no config directory; nothing will be saved"))
            .ok();
        if let Some(p) = &paths
            && let Err(e) = registry.load(&term_ssh::SshModule::new(p.known_hosts()))
        {
            notice = Some(crate::i18n::trf(
                "Cannot load the SSH module: {}",
                &[&e.to_string()],
            ));
        }
        if let Some(p) = &paths
            && let Err(e) = registry.load(&term_mosh::MoshModule::new(p.known_hosts()))
        {
            notice = Some(crate::i18n::trf(
                "Cannot load the Mosh module: {}",
                &[&e.to_string()],
            ));
        }
        if let Err(e) = registry.load(&term_serial::SerialModule) {
            notice = Some(crate::i18n::trf(
                "Cannot load the serial module: {}",
                &[&e.to_string()],
            ));
        }
        if let Err(e) = registry.load(&term_telnet::TelnetModule) {
            notice = Some(crate::i18n::trf(
                "Cannot load the telnet module: {}",
                &[&e.to_string()],
            ));
        }
        // Never opened before: no settings file yet. Asked before anything writes one.
        let first_start = !cfg!(test) && paths.as_ref().is_some_and(|p| !p.config().exists());
        let (settings, problems) = match &paths {
            Some(p) => {
                let mut l = load(p, None);
                l.settings.ssh_hosts = term_config::read_ssh_hosts();
                (l.settings, l.problems)
            }
            None => {
                let mut s = Settings::default();
                s.refresh_agents();
                (s, Vec::new())
            }
        };
        crate::i18n::set(crate::i18n::resolve(&settings.config.appearance.language));
        let font = font_for(&settings.config.appearance.font_family);
        let (bindings, key_problems) = Bindings::from_config(&settings.config.keys);
        let mut all_problems = problems;
        all_problems.extend(key_problems);
        let settings_for_rules = settings.config.clone();
        let mut app = Self {
            registry,
            paths: paths.clone(),
            metrics: CellMetrics::measure(font, settings.config.appearance.font_size)
                .with_line_padding(settings.config.appearance.line_padding),
            settings,
            font,
            bindings,
            highlighter: build_highlighter(&settings_for_rules).0,
            workspace: Workspace::new(),
            panes: HashMap::new(),
            window: INITIAL_SIZE,
            dirty: HashSet::new(),
            blink_on: true,
            vault_used: std::time::Instant::now(),
            title: "Tessarum".into(),
            pending_paste: None,
            pending_close: None,
            reconnects: std::collections::HashMap::new(),
            tmux: Vec::new(),
            pending_mcp: None,
            agent_runs: HashMap::new(),
            load: HashMap::new(),
            search: None,
            divider_drag: None,
            divider_hover: None,
            tab_drag: None,
            pointer: Point::ORIGIN,
            profile_menu: false,
            picker: String::new(),
            agent_tunnels: std::collections::HashMap::new(),
            picker_sel: 0,
            sidebar_pinned: false,
            ask_ai: None,
            ai_answer: None,
            ai_follow: None,
            ai_detail: None,
            speaker: crate::speak::Speaker::default(),
            danger: None,
            welcome: None,
            update_state: settings_ui::Update::default(),
            agent_working: HashSet::new(),
            agent_stopped: HashMap::new(),
            switch_kick: false,
            sidebar_hover: false,
            sidebar_filter: String::new(),
            recent: Vec::new(),
            hover_tab: None,
            anim: crate::anim::Anims::default(),
            last_frame: None,
            settings_page: None,
            rename: None,
            zsend: None,
            alerts: std::collections::HashSet::new(),
            progress: HashMap::new(),
            quake: crate::quake::Quake::new(),
            secondary: std::env::args().any(|a| a == "--window"),
            history: crate::history::History::default(),
            notice_seen: None,
            transfers: std::collections::HashSet::new(),
            palette: None,
            tab_menu: None,
            maximized: None,
            broadcast: false,
            fullscreen: false,
            chat: crate::chat::Chat::default(),
            runbooks: Default::default(),
            changes: Default::default(),
            over_dock: false,
            resuming: Default::default(),
            agent_facts: Default::default(),
            library: None,
            players: Default::default(),
            over_player: false,
            in_player: false,
            chat_stop: None,
            quick_menu: None,
            quick_group: None,
            quick_query: String::new(),
            tools: HashMap::new(),
            failed: HashMap::new(),
            quick_form: None,
            server_agent: None,
            away: false,
            told: HashMap::new(),
            #[cfg(test)]
            said: Vec::new(),
            everywhere: None,
            plugins: Vec::new(),
            vault: None,
            unlock: None,
            sftp: HashMap::new(),
            ports: HashMap::new(),
            closed: Vec::new(),
            settings_active: false,
            zoom: 0.0,
            activity: HashSet::new(),
            problems: all_problems,
            notice,
        };
        app.load_recent();
        app.load_history();
        app.load_plugins();
        // Reading the installed fonts takes a moment; do it now, off the UI thread, so the
        // font picker opens at once.
        std::thread::spawn(|| {
            let _ = crate::fonts::installed();
        });
        let fresh = std::env::args().any(|a| a == "--fresh")
            || app.secondary
            || app.settings.config.window.restore_session == Some(false);
        // Tests neither read the session of the person who runs them nor write over it.
        let saved = paths
            .as_ref()
            .filter(|_| !fresh && !cfg!(test))
            .and_then(Saved::load);
        if let Some(saved) = saved {
            app.restore(&saved);
        }
        if app.workspace.tabs().is_empty() {
            let args: Vec<String> = std::env::args().collect();
            let after = |flag: &str| {
                args.iter()
                    .position(|a| a == flag)
                    .and_then(|i| args.get(i + 1))
                    .cloned()
            };
            let profile = after("--profile")
                .filter(|p| app.settings.profile(p).is_some())
                .unwrap_or_else(|| app.settings.config.default_profile.clone());
            let cwd = after("--cwd").map(PathBuf::from).filter(|d| d.is_dir());
            app.new_tab(&profile, cwd);
        }
        if cfg!(test) {
            app.paths = None;
        }
        app.welcome = first_start.then(String::new);
        if let Ok(exe) = std::env::current_exe() {
            term_update::clean_up(&exe);
        }
        // Not from a developer's build, and never from tests.
        let start_check =
            if cfg!(debug_assertions) || app.settings.config.window.check_updates == Some(false) {
                Task::none()
            } else {
                check_for_update(true)
            };
        let retitle = retitle(app.title.clone());
        (
            app,
            Task::batch([
                iced::system::theme().map(Msg::SystemTheme),
                title_grip(false),
                center_window_buttons(),
                retitle,
                find_containers(),
                start_check,
            ]),
        )
    }

    /// The window itself is clear; every surface paints its own background (with its opacity).
    fn style(&self, theme: &Theme) -> iced::theme::Style {
        iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: theme.palette().text,
        }
    }

    fn theme(&self) -> Theme {
        let look = self.look();
        let fg = crate::tokens::Tokens::for_background(look.bg).text_primary;
        Theme::custom(
            "Tessarum".to_string(),
            iced::theme::Palette {
                // Menus and dialogs take this colour: solid, whatever the window's opacity.
                background: Color { a: 1.0, ..look.bg },
                text: fg,
                primary: crate::tokens::Tokens::for_background(look.bg).accent,
                success: crate::tokens::OK,
                warning: crate::tokens::WARNING,
                danger: crate::tokens::DANGER,
            },
        )
    }

    fn title(&self) -> String {
        if own_title() {
            // Never changes, so the toolkit leaves the title alone; `retitle` sets it.
            "Tessarum".to_string()
        } else {
            self.title.clone()
        }
    }

    fn look(&self) -> Look {
        let scheme = self
            .settings
            .scheme_for(&self.settings.config.default_profile);
        let bg = rgb(scheme.background);
        // The window's own surfaces follow the scheme: its text, and a lively colour of it as
        // the accent (the cursor's when it shows on the background, else bright blue).
        let accent = [scheme.cursor, scheme.ansi[12], scheme.ansi[4]]
            .into_iter()
            .map(rgb)
            .find(|c| crate::tokens::ratio(bg, *c) >= 3.0)
            .unwrap_or_else(|| rgb(scheme.cursor));
        crate::tokens::use_scheme(bg, rgb(scheme.foreground), accent);
        let t = crate::tokens::Tokens::for_background(bg);
        let look = if t.matches(bg) {
            Look {
                bg,
                chrome: t.surface_1,
                divider: t.border_default,
            }
        } else {
            Look {
                bg,
                chrome: darken(bg, 0.3),
                divider: shifted(bg, 0.12),
            }
        };
        // A see-through window: the strip and the pane backgrounds let the desktop show.
        let a = self.settings.config.appearance.opacity;
        Look {
            bg: Color { a, ..look.bg },
            ..look
        }
    }

    // ---- settings ---------------------------------------------------------------------------

    /// Applies freshly loaded settings to everything that is already open.
    fn apply_settings(&mut self, loaded: term_config::Loaded) {
        self.settings = loaded.settings;
        crate::i18n::set(crate::i18n::resolve(
            &self.settings.config.appearance.language,
        ));
        self.problems = loaded.problems;
        let (bindings, key_problems) = Bindings::from_config(&self.settings.config.keys);
        self.bindings = bindings;
        self.problems.extend(key_problems);
        let (highlighter, highlight_problems) = build_highlighter(&self.settings.config);
        self.highlighter = highlighter;
        self.problems.extend(highlight_problems);
        let a = &self.settings.config.appearance;
        self.font = font_for(&a.font_family);
        let size = a.font_size;
        self.metrics = CellMetrics::measure(self.font, size + self.zoom)
            .with_line_padding(self.settings.config.appearance.line_padding);
        let min_contrast = a.min_contrast;
        for pane in self.panes.values() {
            let scheme = self.settings.scheme_for(&pane.profile);
            let _ = pane.session.set_palette(palette_of(scheme, min_contrast));
            pane.session
                .set_keep_scrollback(self.settings.config.features.keep_scrollback);
        }
        let ids: Vec<PaneId> = self.panes.keys().copied().collect();
        for id in ids {
            self.dirty.insert(id);
        }
        self.load_plugins();
    }

    // ---- sessions ---------------------------------------------------------------------------

    fn area(&self) -> Rect {
        let (w, h) = match self.settings.config.window.tab_position {
            TabPosition::Top | TabPosition::Bottom => {
                (self.window.width, self.window.height - TAB_BAR)
            }
            TabPosition::Left | TabPosition::Right => {
                (self.window.width - SIDE_TABS, self.window.height)
            }
        };
        Rect::new(
            0.0,
            0.0,
            (w - self.dock() - self.chat_dock()).max(1.0),
            (h - self.title_inset()).max(1.0),
        )
    }

    /// The room the pinned side bar takes: the panes start beside it rather than under it.
    fn chat_dock(&self) -> f32 {
        let features = &self.settings.config.features;
        if features.changes && self.changes.open {
            let room = self.window.width * 0.5;
            return crate::changes::WIDTH.min(room).max(260.0);
        }
        if features.runbooks && self.runbooks.open {
            // As wide as the chat: the two share the place.
            return crate::chat::WIDTH.min(self.window.width * 0.45).max(240.0);
        }
        if !features.chat {
            return 0.0;
        }
        self.chat.width(self.window.width)
    }

    /// The folder of runbooks: the one in the settings, else beside them.
    fn runbooks_folder(&self) -> Option<PathBuf> {
        self.folder_of(self.settings.config.runbooks_dir.as_deref(), "runbooks")
    }

    /// One line for each pane with an agent: those that wait for you first, then those that
    /// finished, then those at work.
    fn agent_items(&self) -> Vec<palette::Item> {
        let mut found: Vec<(u8, palette::Item)> = Vec::new();
        for tab in self.workspace.tabs() {
            for pane in tab.root.panes() {
                let agent = self
                    .panes
                    .get(&pane)
                    .filter(|p| !p.ended)
                    .and_then(|p| self.agent_of(&p.profile));
                // An agent started by hand in a shell is known by its spinner.
                let followed =
                    self.agent_working.contains(&pane) || self.agent_stopped.contains_key(&pane);
                if agent.is_none() && !followed {
                    continue;
                }
                let (rank, state) = match self.agent_stopped.get(&pane) {
                    Some(Stopped::Waiting) => (0, "waits for you"),
                    Some(Stopped::Done) => (1, "finished"),
                    None if self.agent_working.contains(&pane) => (2, "working"),
                    None => (3, "open"),
                };
                let name = agent.map_or_else(|| self.tab_name(pane), |a| a.name.clone());
                let facts = self.agent_facts.get(&pane).map_or("", String::as_str);
                found.push((
                    rank,
                    palette::Item {
                        title: format!("{name}: {}", crate::i18n::tr(state)),
                        hint: format!("{} {facts}", self.tab_name(pane)),
                        action: palette::Action::GoTo(pane),
                    },
                ));
            }
        }
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, item)| item).collect()
    }

    /// Reads every SSH server of the tab in front (as opening a group makes it) and asks the
    /// model what differs between them. Nothing on the servers is changed.
    fn compare_servers(&mut self) -> Task<Msg> {
        let panes = self
            .workspace
            .active_tab()
            .map(|t| t.root.panes())
            .unwrap_or_default();
        let servers: Vec<(PaneId, String, Arc<dyn term_api::Transport>)> = panes
            .into_iter()
            .filter_map(|id| {
                let name = self.panes.get(&id)?.profile.clone();
                Some((id, name, self.ssh_transport(id)?))
            })
            .collect();
        if servers.len() < 2 {
            self.notice = Some(
                crate::i18n::tr(
                    "Open a group of servers first: this compares the SSH panes of one tab.",
                )
                .to_string(),
            );
            return Task::none();
        }
        self.notice = Some(crate::i18n::tr("Looking at the server...").to_string());
        let pane = servers[0].0;
        // Each gets its share, so that a talkative one does not push the others out.
        let share = 24_000 / servers.len();
        Task::perform(
            blocking(move || {
                let mut report = String::new();
                for (_, name, transport) in servers {
                    let read = transport
                        .as_any()
                        .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                        .ok_or_else(String::new)
                        .and_then(|t| t.exec(SERVER_CHECK))
                        .unwrap_or_else(|e| format!("could not be read: {e}"));
                    let read: String = read.chars().take(share).collect();
                    report.push_str(&format!("=== {name} ===\n{read}\n"));
                }
                Ok(report)
            }),
            move |r| Msg::ServersCompared(pane, r),
        )
    }

    /// The commands of `pane` that worked become a runbook, shown in the panel. What looks
    /// like it holds a secret is left out, as it is from the history.
    fn make_runbook(&mut self, pane: PaneId) {
        let mut kept = crate::history::History::default();
        let mut commands: Vec<String> = Vec::new();
        if let Some(p) = self.panes.get(&pane)
            && let Ok(blocks) = p.session.command_blocks()
        {
            for (i, b) in blocks.iter().enumerate() {
                if b.exit == Some(0)
                    && let Ok(Some(command)) = p.session.command_text(i)
                    && kept.add(&command)
                    && commands.last() != Some(&command)
                {
                    commands.push(command);
                }
            }
        }
        if commands.is_empty() {
            self.notice = Some(
                crate::i18n::tr("No command that worked is marked in this terminal.").to_string(),
            );
            return;
        }
        let Some(folder) = self.runbooks_folder() else {
            return;
        };
        match crate::runbook::from_session(&folder, &commands) {
            Ok(path) => {
                self.settings.config.features.runbooks = true;
                self.runbooks.open = true;
                self.runbooks.read(&folder);
                self.notice = Some(crate::i18n::trf(
                    "Saved as {}",
                    &[&path.display().to_string()],
                ));
            }
            Err(e) => self.notice = Some(e.to_string()),
        }
    }

    /// A folder named in the settings, else one of that name beside them.
    fn folder_of(&self, chosen: Option<&str>, usual: &str) -> Option<PathBuf> {
        match chosen {
            Some(dir) => Some(match (dir.strip_prefix("~/"), dirs::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => PathBuf::from(dir),
            }),
            None => Some(self.paths.as_ref()?.root().join(usual)),
        }
    }

    fn toggle_changes(&mut self) -> Task<Msg> {
        if self.changes.open || !self.settings.config.features.changes {
            self.changes.open = false;
            return Task::none();
        }
        (self.chat.open, self.chat.focused) = (false, false);
        (self.runbooks.open, self.runbooks.focused) = (false, false);
        self.changes.open = true;
        self.changes.busy = false;
        self.read_changes()
    }

    /// Looks at the folder of the tab in front, in the background.
    fn read_changes(&mut self) -> Task<Msg> {
        if !self.changes.open || self.changes.busy {
            return Task::none();
        }
        let pane = self.workspace.active_pane();
        let server = pane.and_then(|p| Some((p, self.ssh_transport(p)?)));
        let elsewhere = pane
            .and_then(|p| self.panes.get(&p))
            .is_some_and(|p| matches!(p.kind.as_str(), "mosh" | "telnet" | "serial" | "replay"));
        // A server is known by its tab: its shell may move about.
        let folder = match &server {
            Some((p, _)) => Some(PathBuf::from(format!("ssh:{p}"))),
            None => self.project_folder(),
        };
        self.changes.remote = server.is_some();
        if folder != self.changes.folder {
            self.changes.folder.clone_from(&folder);
            (self.changes.top, self.changes.files) = (None, Vec::new());
            self.changes.message = None;
        }
        let Some(folder) = folder else {
            let why = if elsewhere {
                crate::changes::NOT_HERE
            } else {
                crate::changes::NOT_A_REPOSITORY
            };
            self.changes.message = Some(why.to_string());
            return Task::none();
        };
        if let Some((_, t)) = server {
            self.changes.busy = true;
            return Task::perform(
                blocking(move || {
                    t.as_any()
                        .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                        .ok_or_else(String::new)?
                        .exec(&crate::changes::remote_command())
                }),
                move |out| {
                    let found = out.and_then(|o| crate::changes::parse_remote(&o));
                    Msg::Changes(crate::changes::Msg::Read(folder.clone(), found))
                },
            );
        }
        let own = std::env::var_os("PATH");
        let path = term_config::search_path(own.as_deref(), dirs::home_dir().as_deref()).or(own);
        let Some(git) = term_config::find_program("git", path.as_deref()) else {
            self.changes.message = Some(crate::changes::NO_GIT.to_string());
            return Task::none();
        };
        self.changes.busy = true;
        let asked = folder.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || crate::changes::read(&folder, &git))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |found| Msg::Changes(crate::changes::Msg::Read(asked.clone(), found)),
        )
    }

    fn on_changes(&mut self, msg: crate::changes::Msg) -> Task<Msg> {
        use crate::changes::Msg as C;
        match msg {
            C::Close => self.changes.open = false,
            C::Refresh => return self.read_changes(),
            C::AgentFiles => self.changes.agent_files = !self.changes.agent_files,
            C::Toggle(path) => {
                if !self.changes.unfolded.remove(&path) {
                    self.changes.unfolded.insert(path);
                }
            }
            C::Edit(path) => {
                if let Some(top) = &self.changes.top {
                    let editor = self.settings.config.sftp_editor.clone();
                    if let Err(why) = crate::sftp_edit::open(&top.join(path), editor.as_deref()) {
                        self.notice = Some(why);
                    }
                }
            }
            C::Read(folder, found) => self.changes.answer(folder, found),
        }
        Task::none()
    }

    fn toggle_runbooks(&mut self) {
        if self.runbooks.open || !self.settings.config.features.runbooks {
            (self.runbooks.open, self.runbooks.focused) = (false, false);
            return;
        }
        self.chat.open = false;
        self.chat.focused = false;
        self.changes.open = false;
        self.runbooks.open = true;
        if let Some(folder) = self.runbooks_folder() {
            self.runbooks.read(&folder);
        }
    }

    fn on_runbook(&mut self, msg: crate::runbook::Msg) -> Task<Msg> {
        use crate::runbook::Action;
        let editor = self.settings.config.sftp_editor.clone();
        let edit = |path: &std::path::Path, message: &mut Option<String>| {
            if let Err(why) = crate::sftp_edit::open(path, editor.as_deref()) {
                *message = Some(why);
            }
        };
        match self.runbooks.update(msg) {
            Some(Action::Send(command, enter)) => {
                if let Some(pane) = self.workspace.active_pane() {
                    let bracketed = self
                        .panes
                        .get(&pane)
                        .is_some_and(|p| p.snapshot.modes.bracketed_paste);
                    if enter || !command.contains('\n') {
                        // A production server still asks before a command that changes things.
                        self.run_quick(pane, &command, enter);
                    } else if bracketed {
                        // Pasted as one piece, so that its line ends do not run it.
                        self.paste(pane, &command);
                    } else {
                        self.runbooks.message = Some(
                            crate::i18n::tr(
                                "This shell would run the lines as they are typed: use Run.",
                            )
                            .to_string(),
                        );
                    }
                }
            }
            Some(Action::Edit(path)) => edit(&path, &mut self.runbooks.message),
            Some(Action::New) => {
                if let Some(folder) = self.runbooks_folder() {
                    match crate::runbook::new_file(&folder) {
                        Ok(path) => {
                            self.runbooks.read(&folder);
                            edit(&path, &mut self.runbooks.message);
                        }
                        Err(e) => self.runbooks.message = Some(e.to_string()),
                    }
                }
            }
            Some(Action::Reload) => {
                if let Some(folder) = self.runbooks_folder() {
                    self.runbooks.read(&folder);
                }
            }
            None => {}
        }
        Task::none()
    }

    /// Opens the chat on the right, or closes it.
    fn toggle_chat(&mut self) -> Task<Msg> {
        if self.chat.open {
            self.chat.open = false;
            self.chat.focused = false;
            return Task::none();
        }
        if !self.settings.config.features.chat {
            return Task::none();
        }
        self.runbooks.open = false;
        self.changes.open = false;
        use crate::chat::Backend;
        let mut backends = Vec::new();
        for (cli, backend) in [
            (crate::ai_ask::Cli::Claude, Backend::Claude),
            (crate::ai_ask::Cli::Codex, Backend::Codex),
        ] {
            if cli_program(cli, &self.settings.agents).is_some() {
                backends.push(backend);
            }
        }
        for backend in [Backend::Anthropic, Backend::OpenAi, Backend::OpenRouter] {
            if backend.provider().and_then(|id| self.api_key(id)).is_some() {
                backends.push(backend);
            }
        }
        // The one the other questions go to comes chosen.
        let usual = self.who_answers().map(|who| match who {
            Who::Cli(crate::ai_ask::Cli::Claude, _) => Backend::Claude,
            Who::Cli(crate::ai_ask::Cli::Codex, _) => Backend::Codex,
            Who::Key {
                id: "anthropic", ..
            } => Backend::Anthropic,
            Who::Key { id: "openai", .. } => Backend::OpenAi,
            Who::Key { .. } => Backend::OpenRouter,
        });
        if self.chat.turns.is_empty()
            && self.settings.config.ai_chat.keep
            && let Some(text) = self
                .chat_file()
                .and_then(|f| std::fs::read_to_string(f).ok())
        {
            self.chat.restore(&text);
        }
        self.chat.offer(backends, usual);
        let chosen = &self.settings.config.ai_chat;
        self.chat.prefer(&chosen.provider, &chosen.model);
        self.chat.open = true;
        self.chat.focused = true;
        Task::batch([
            self.fetch_models(),
            iced::widget::operation::focus(crate::chat::input_id()),
        ])
    }

    /// The stored key of a provider: from the vault, else from the environment.
    fn api_key(&self, id: &str) -> Option<String> {
        let stored = self
            .vault
            .as_ref()
            .and_then(|v| v.get(&term_config::ai_vault_entry(id)))
            .map(|k| k.to_string());
        stored.or_else(|| {
            let env = term_config::provider(id)?.key_env;
            std::env::var(env).ok().filter(|k| !k.trim().is_empty())
        })
    }

    /// The selected text or the output of the last command of the active pane, secrets hidden
    /// and capped.
    fn terminal_part(&self, source: crate::chat::Source) -> Option<String> {
        const MOST: usize = 24_000;
        let p = self.panes.get(&self.workspace.active_pane()?)?;
        let text = match source {
            crate::chat::Source::Selection => {
                let (a, b) = p.selection.filter(|sel| !sel.is_empty())?.ordered();
                p.session.text_in_range(a, b).ok()?
            }
            crate::chat::Source::LastOutput => {
                let blocks = p.session.command_blocks().ok()?;
                let i = blocks
                    .iter()
                    .rposition(|b| b.output.is_some() && !b.running)?;
                p.session.output_text(i).ok()??
            }
        };
        let text = crate::redact::redact(text.trim_end());
        // The end of a long output is where it says what went wrong.
        let skip = text.chars().count().saturating_sub(MOST);
        Some(text.chars().skip(skip).collect()).filter(|t: &String| !t.trim().is_empty())
    }

    fn chat_file(&self) -> Option<PathBuf> {
        Some(self.paths.as_ref()?.root().join("chat.json"))
    }

    /// Keeps the conversation for the next launch, or removes what was kept.
    fn save_chat(&self) {
        let Some(file) = self.chat_file() else {
            return;
        };
        if self.settings.config.ai_chat.keep && !self.chat.turns.is_empty() {
            let _ = term_config::write_private(&file, &self.chat.to_text());
        } else {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Asks every provider there is a key for which models it has now.
    fn fetch_models(&self) -> Task<Msg> {
        use crate::chat::Backend;
        Task::batch(Backend::ALL.iter().filter_map(|&backend| {
            let id = backend.provider()?;
            let key = self.api_key(id)?;
            Some(Task::perform(
                async move {
                    crate::ai_ask::model_list(id, key)
                        .await
                        .map(|json| crate::models::from_provider(backend, &json))
                        .unwrap_or_default()
                },
                move |list| Msg::Chat(crate::chat::Msg::Listed(backend, list)),
            ))
        }))
    }

    fn on_chat(&mut self, msg: crate::chat::Msg) -> Task<Msg> {
        use crate::chat::Action;
        // A choice made in the panel is the one it opens with next time.
        let picked = matches!(msg, crate::chat::Msg::Pick(_) | crate::chat::Msg::Model(_));
        let ended = matches!(msg, crate::chat::Msg::Answer(..) | crate::chat::Msg::Clear);
        let action = self.chat.update(msg);
        if ended {
            self.save_chat();
        }
        if picked && let Some((provider, model)) = self.chat.choice() {
            let kept = &mut self.settings.config.ai_chat;
            (kept.provider, kept.model) = (provider.into(), model.to_string());
            self.save_config();
        }
        match action {
            Some(Action::Ask {
                backend,
                model,
                prompt,
                ticket,
            }) => {
                let program = match backend {
                    crate::chat::Backend::Claude => Some(crate::ai_ask::Cli::Claude),
                    crate::chat::Backend::Codex => Some(crate::ai_ask::Cli::Codex),
                    _ => None,
                }
                .and_then(|cli| Some((cli, cli_program(cli, &self.settings.agents)?)));
                let key = backend
                    .provider()
                    .and_then(|id| Some((id, self.api_key(id)?)));
                let machine = std::env::consts::OS.to_string();
                use crate::ai_ask::{Piece, Writer};
                let writer = match (program, key) {
                    (Some((cli, program)), _) => Writer::Program(cli, program),
                    (None, Some((id, key))) => Writer::Provider(id, key),
                    (None, None) => {
                        let gone = crate::i18n::tr("This model is not available any more.");
                        return Task::done(Msg::Chat(crate::chat::Msg::Answer(
                            ticket,
                            Err(gone.to_string()),
                        )));
                    }
                };
                let answer = crate::ai_ask::chat_stream(writer, model, machine, prompt);
                let (task, handle) = Task::run(answer, move |piece| {
                    Msg::Chat(match piece {
                        Piece::Delta(text) => crate::chat::Msg::Delta(ticket, text),
                        Piece::Done(answer) => crate::chat::Msg::Answer(ticket, answer),
                    })
                })
                .abortable();
                self.chat_stop = Some(handle);
                return task;
            }
            Some(Action::Stop) => {
                if let Some(handle) = self.chat_stop.take() {
                    handle.abort();
                }
                self.save_chat();
            }
            Some(Action::Attach(source)) => {
                let text = self.terminal_part(source);
                if text.is_none() {
                    self.notice = Some(
                        crate::i18n::tr(match source {
                            crate::chat::Source::Selection => "Nothing is selected.",
                            crate::chat::Source::LastOutput => {
                                "No commands marked yet. Use Set up command blocks first."
                            }
                        })
                        .to_string(),
                    );
                }
                return self.on_chat(crate::chat::Msg::Attached(text));
            }
            Some(Action::Copy(text)) => return clipboard::write(text),
            Some(Action::Type(command)) => {
                if let Some(pane) = self.workspace.active_pane() {
                    return self.update_inner(Msg::AiType(pane, command));
                }
            }
            Some(Action::Settings) => self.open_settings(),
            Some(Action::Closed) | None => {}
        }
        Task::none()
    }

    fn dock(&self) -> f32 {
        if self.sidebar_pinned { SIDEBAR_W } else { 0.0 }
    }

    fn grid_hint(&self) -> (u16, u16) {
        let a = self.area();
        self.metrics.grid_for(a.w, a.h)
    }

    /// Opens a shell for `pane` from a profile, through the module registry.
    /// Opens a shell for `pane`, and starts what a new session starts with.
    fn spawn_pane(
        &mut self,
        pane: PaneId,
        profile: &str,
        cwd: Option<PathBuf>,
    ) -> Result<(), String> {
        self.failed.remove(&pane);
        self.tools.remove(&pane);
        self.players.remove(&pane);
        if let Some(file) = profile.strip_prefix(crate::replay::PROFILE) {
            return self.open_replay(pane, profile, file);
        }
        self.open_session(pane, profile, cwd)?;
        self.record_production(pane);
        Ok(())
    }

    /// Puts a recording in a pane: it is drawn by the terminal like any session.
    fn open_replay(&mut self, pane: PaneId, profile: &str, file: &str) -> Result<(), String> {
        if !self.settings.config.features.replay {
            return Err(crate::i18n::tr("The session player is switched off.").to_string());
        }
        let file = std::path::Path::new(file);
        let options = &self.settings.config.player;
        let cast = term_core::Cast::read(file, f64::from(options.longest_pause))
            .map_err(|e| e.to_string())?;
        let replay = Arc::new(term_core::Replay::new(Arc::new(cast), 0.0));
        replay.set_speed(f64::from(options.speed));
        let cfg = term_config::Profile {
            kind: "replay".into(),
            ..term_config::Profile::default()
        };
        let size = self.grid_hint();
        self.attach(pane, profile, &cfg, replay.clone(), size)?;
        if let Some(p) = self.panes.get_mut(&pane) {
            p.label = Some(
                file.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
        }
        self.players
            .insert(pane, crate::replay::Player::new(replay));
        Ok(())
    }

    /// Where recordings are written and played from.
    fn recordings_folder(&self) -> Option<PathBuf> {
        self.folder_of(self.settings.config.player.dir.as_deref(), "recordings")
    }

    fn open_recordings(&mut self) -> Task<Msg> {
        if !self.settings.config.features.replay {
            return Task::none();
        }
        let files = self
            .recordings_folder()
            .map(|f| crate::replay::list(&f))
            .unwrap_or_default();
        self.library = Some(crate::replay::Library {
            files,
            ..Default::default()
        });
        iced::widget::operation::focus(crate::replay::search_id())
    }

    /// Plays a recording in a new tab, from a second of it.
    fn play(&mut self, file: &std::path::Path, from: f64) {
        self.library = None;
        let profile = format!("{}{}", crate::replay::PROFILE, file.display());
        let (tab, pane) = self.workspace.open_tab(&profile);
        if let Some(i) = self.workspace.tabs().iter().position(|t| t.id == tab) {
            let name = file.file_stem().map(|s| s.to_string_lossy().into_owned());
            self.workspace.rename_tab(i, name);
        }
        if let Err(e) = self.spawn_pane(pane, &profile, None) {
            self.notice = Some(e);
            self.workspace.close_pane(pane);
        } else if from > 0.0
            && let Some(player) = self.players.get(&pane)
        {
            player.replay.toggle();
            player.replay.seek(from);
        }
        self.search = None;
        self.settings_active = false;
    }

    fn on_replay(&mut self, msg: crate::replay::Msg) -> Task<Msg> {
        use crate::replay::Msg as R;
        match msg {
            R::Close => self.library = None,
            R::Query(query) => {
                let Some(library) = &mut self.library else {
                    return Task::none();
                };
                library.query.clone_from(&query);
                library.ticket += 1;
                library.searching = !query.trim().is_empty();
                library.hits.clear();
                let (ticket, files) = (library.ticket, library.files.clone());
                let pause = f64::from(self.settings.config.player.longest_pause);
                return Task::perform(
                    async move {
                        // Typing goes on: only the last words are worth reading the files for.
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        tokio::task::spawn_blocking(move || {
                            crate::replay::search(&files, &query, pause)
                        })
                        .await
                        .unwrap_or_default()
                    },
                    move |hits| Msg::Replay(R::Found(ticket, hits)),
                );
            }
            R::Found(ticket, hits) => {
                if let Some(library) = self.library.as_mut().filter(|l| l.ticket == ticket) {
                    (library.hits, library.searching) = (hits, false);
                }
            }
            R::Open(file, from) => self.play(&file, from),
            R::Folder => {
                if let Some(folder) = self.recordings_folder() {
                    let _ = std::fs::create_dir_all(&folder);
                    reveal_in_file_manager(&folder);
                }
            }
            R::List => return self.open_recordings(),
            R::Toggle(pane) => {
                if let Some(p) = self.players.get(&pane) {
                    p.replay.toggle();
                }
            }
            R::Seek(pane, to) => {
                if let Some(p) = self.players.get(&pane) {
                    p.replay.seek(to);
                }
            }
            R::Speed(pane) => {
                if let Some(p) = self.players.get(&pane) {
                    p.replay.set_speed(crate::replay::faster(p.replay.speed()));
                }
            }
            R::PaneQuery(pane, query) => {
                self.in_player = true;
                if let Some(p) = self.players.get_mut(&pane) {
                    (p.query, p.missing) = (query, false);
                }
            }
            R::FindNext(pane) => {
                if let Some(p) = self.players.get_mut(&pane) {
                    p.find();
                }
            }
            R::Summary(pane) => {
                if let Some(told) = self.players.get(&pane).map(crate::replay::Player::told) {
                    let question = crate::replay::SUMMARY_QUESTION.to_string();
                    return self.ask_about(pane, question, true, told);
                }
            }
        }
        Task::none()
    }

    fn open_session(
        &mut self,
        pane: PaneId,
        profile: &str,
        cwd: Option<PathBuf>,
    ) -> Result<(), String> {
        let (cols, rows) = self.grid_hint();
        let mut cfg = self
            .settings
            .profile(profile)
            .cloned()
            .ok_or_else(|| format!("no profile `{profile}`"))?;
        cfg.args
            .extend(self.resuming.remove(&pane).unwrap_or_default());
        let mut settings = toml::Table::new();
        if let Some(p) = &cfg.program {
            settings.insert("program".into(), p.clone().into());
        }
        if !cfg.args.is_empty() {
            settings.insert(
                "args".into(),
                toml::Value::Array(cfg.args.iter().map(|a| a.clone().into()).collect()),
            );
        }
        if let Some(h) = &cfg.host {
            settings.insert("host".into(), h.clone().into());
        }
        if let Some(u) = &cfg.user {
            settings.insert("user".into(), u.clone().into());
        }
        if let Some(j) = &cfg.jump {
            settings.insert("jump".into(), j.clone().into());
        }
        if let Some(p) = cfg.port {
            settings.insert("port".into(), i64::from(p).into());
        }
        if !cfg.identity.is_empty() {
            settings.insert(
                "identity".into(),
                toml::Value::Array(cfg.identity.iter().map(|i| i.clone().into()).collect()),
            );
        }
        if !cfg.forwards.is_empty() {
            settings.insert(
                "forwards".into(),
                toml::Value::Array(cfg.forwards.iter().map(|f| f.clone().into()).collect()),
            );
        }
        for (key, val) in [
            ("device", cfg.device.clone().map(toml::Value::from)),
            ("baud", cfg.baud.map(|v| toml::Value::from(i64::from(v)))),
            (
                "data_bits",
                cfg.data_bits.map(|v| toml::Value::from(i64::from(v))),
            ),
            ("parity", cfg.parity.clone().map(toml::Value::from)),
            (
                "stop_bits",
                cfg.stop_bits.map(|v| toml::Value::from(i64::from(v))),
            ),
            ("flow", cfg.flow.clone().map(toml::Value::from)),
        ] {
            if let Some(v) = val {
                settings.insert(key.into(), v);
            }
        }
        if let Some(b) = cfg.agent {
            settings.insert("agent".into(), b.into());
        }
        for (key, val) in [("server", &cfg.mosh_server), ("locale", &cfg.mosh_locale)] {
            if let Some(v) = val.clone().filter(|v| !v.trim().is_empty()) {
                settings.insert(key.into(), v.into());
            }
        }
        if let Some(b) = cfg.forward_agent {
            settings.insert("forward_agent".into(), b.into());
        }
        if let Some(b) = cfg.forward_x11 {
            settings.insert("forward_x11".into(), b.into());
        }
        if let Some(a) = cfg.identity_agent.clone().filter(|a| !a.trim().is_empty()) {
            settings.insert("identity_agent".into(), a.into());
        }
        // An agent gets the API keys kept for its providers, in its own environment only.
        if let Some(agent) = self.agent_of(profile) {
            let keys = self.agent_keys(&agent.providers);
            if keys.is_empty() && !agent.providers.is_empty() && self.vault.is_none() {
                self.notice = Some(
                    crate::i18n::tr(
                        "Vault is locked: the agent starts without an API key (a subscription login still works).",
                    )
                    .into(),
                );
            }
            cfg.env.extend(keys);
            // The agent, and what it starts, is looked for where it was found. Added here and
            // not to the profile, which can be saved into the settings file.
            if cfg!(unix)
                && let Some(path) = term_config::search_path(
                    std::env::var_os("PATH").as_deref(),
                    dirs::home_dir().as_deref(),
                )
                .and_then(|p| p.into_string().ok())
            {
                cfg.env.entry("PATH".into()).or_insert(path);
            }
        }
        if !cfg.env.is_empty() {
            let env: toml::Table = cfg
                .env
                .iter()
                .map(|(k, v)| (k.clone(), v.clone().into()))
                .collect();
            settings.insert("env".into(), env.into());
        }
        let dir = cwd.or_else(|| cfg.cwd.as_deref().map(expand_home));
        if let Some(d) = dir.as_ref().and_then(|d| d.to_str()) {
            settings.insert("cwd".into(), d.into());
        }
        let mut secrets = std::collections::BTreeMap::new();
        if self.vault.is_some() {
            self.vault_used = std::time::Instant::now();
        }
        let mut later = std::collections::BTreeMap::new();
        for (role, entry) in [
            ("password", &cfg.vault_password),
            ("passphrase", &cfg.vault_passphrase),
        ] {
            let Some(entry) = entry.as_deref() else {
                continue;
            };
            if let Some(reference) = crate::password_manager::reference(entry) {
                if self.settings.config.features.password_managers {
                    let session = self.vault.as_ref().and_then(|v| v.get("bw_session"));
                    let session = session.map(|s| Zeroizing::new(s.to_string()));
                    let fetch = crate::password_manager::fetch(reference, session);
                    later.insert(role.to_string(), fetch);
                }
            } else if let Some(secret) = self.vault.as_ref().and_then(|v| v.get(entry)) {
                secrets.insert(role.to_string(), Zeroizing::new(secret.to_string()));
            }
        }
        if let Some(name) = &cfg.tmux {
            match cfg.kind.as_str() {
                "local" => {
                    settings.insert("program".into(), "tmux".into());
                    settings.insert(
                        "args".into(),
                        toml::Value::Array(
                            ["-CC", "new-session", "-A", "-s", name]
                                .iter()
                                .map(|a| toml::Value::from(*a))
                                .collect(),
                        ),
                    );
                }
                "ssh" => {
                    settings.insert(
                        "command".into(),
                        format!("tmux -CC new-session -A -s {name}").into(),
                    );
                }
                _ => return Err("tmux works with local and ssh profiles".to_string()),
            }
        }
        if cfg.persist == Some(true) && cfg.kind == "ssh" && cfg.tmux.is_none() {
            // The shell runs in tmux (or screen) on the server, under a name that is the same
            // for this tab each time, so a new connection lands in the same session.
            let name = term_config::persist_session_name(profile, pane);
            let command = term_config::persist_command(&name, cfg.after_connect.as_deref());
            settings.insert("command".into(), command.into());
        } else if let Some(line) = &cfg.after_connect {
            settings.insert("after_connect".into(), line.clone().into());
        }
        if cfg.kind == "local"
            && cfg.tmux.is_none()
            && self.settings.config.terminal.shell_integration
            && let Some(paths) = &self.paths
        {
            mark_commands(&mut settings, &paths.root().join("shell"));
        }
        let transport = self
            .registry
            .open(
                &cfg.kind,
                &OpenRequest {
                    settings,
                    cols,
                    rows,
                    secrets,
                    later,
                },
            )
            .map_err(|e| e.to_string())?;
        let transport = if cfg.tmux.is_some() {
            let control = term_tmux::Control::start(transport);
            let first = control.first_pane();
            self.tmux.push((control, profile.to_string()));
            first
        } else {
            transport
        };
        self.attach(pane, profile, &cfg, transport, (cols, rows))
    }

    /// Puts a transport in a pane: the screen, the session around it and the bar's label.
    fn attach(
        &mut self,
        pane: PaneId,
        profile: &str,
        cfg: &term_config::Profile,
        transport: Arc<dyn term_api::Transport>,
        (cols, rows): (u16, u16),
    ) -> Result<(), String> {
        let scheme = self.settings.scheme_for(profile);
        let config = SessionConfig {
            cols,
            rows,
            scrollback: self.settings.config.terminal.scrollback,
            palette: palette_of(scheme, self.settings.config.appearance.min_contrast),
            // What a recording printed must not start a file transfer now.
            zmodem_dir: if self.settings.config.terminal.zmodem && cfg.kind != "replay" {
                dirs::download_dir()
            } else {
                None
            },
            ..SessionConfig::default()
        };
        let session = Session::with_transport(transport, &config).map_err(|e| e.to_string())?;
        session.set_keep_scrollback(self.settings.config.features.keep_scrollback);
        let mut snapshot = session.snapshot().map_err(|e| e.to_string())?;
        self.highlighter.apply(&mut snapshot);
        self.panes.insert(
            pane,
            Pane {
                session: Arc::new(session),
                snapshot,
                selection: None,
                selection_done: false,
                suggestion: None,
                blocks: Vec::new(),
                above: None,
                profile: profile.to_string(),
                kind: cfg.kind.clone(),
                label: cfg
                    .device
                    .as_ref()
                    .map(|d| format!("{d} · {} baud", cfg.baud.unwrap_or(115_200)))
                    .or_else(|| {
                        cfg.host.as_ref().map(|h| {
                            if cfg.kind == "telnet" {
                                return format!("{h}:{}", cfg.port.unwrap_or(23));
                            }
                            let user = cfg
                                .user
                                .clone()
                                .or_else(|| std::env::var("USER").ok())
                                .unwrap_or_default();
                            let at = if user.is_empty() {
                                String::new()
                            } else {
                                format!("{user}@")
                            };
                            format!("{at}{h}:{}", cfg.port.unwrap_or(22))
                        })
                    }),
                ended: false,
                answered: false,
                answered_at: None,
            },
        );
        Ok(())
    }

    fn active_cwd(&self) -> Option<PathBuf> {
        let id = self.workspace.active_pane()?;
        self.panes.get(&id)?.session.cwd()
    }

    /// Who answers questions: the provider named in the settings or the first with a key (in the
    /// vault, else in the environment), else a signed-in Claude Code or Codex.
    fn who_answers(&self) -> Option<Who> {
        let chosen = self.settings.config.ask_ai.provider.clone();
        let providers = || {
            crate::ai_ask::PROVIDERS
                .iter()
                .filter(|id| chosen == "auto" || chosen == **id)
        };
        let found = providers().find_map(|id| {
            self.vault
                .as_ref()
                .and_then(|v| v.get(&term_config::ai_vault_entry(id)))
                .map(|k| (*id, k.to_string()))
        });
        let found = found.or_else(|| {
            providers().find_map(|id| {
                let env = term_config::provider(id)?.key_env;
                std::env::var(env)
                    .ok()
                    .filter(|k| !k.trim().is_empty())
                    .map(|k| (*id, k))
            })
        });
        match found {
            // A model named for another provider would fail; only use it for the chosen one.
            Some((id, key)) => Some(Who::Key {
                id,
                key,
                model: if chosen == "auto" {
                    String::new()
                } else {
                    self.settings.config.ask_ai.model.clone()
                },
            }),
            // No key, but Claude Code or Codex is installed: use its sign-in (a subscription).
            None => crate::ai_ask::Cli::for_provider(&chosen)
                .iter()
                .find_map(|c| Some(Who::Cli(*c, cli_program(*c, &self.settings.agents)?))),
        }
    }

    /// The folder of the pane in front, when it is on this computer and under git.
    fn project_folder(&self) -> Option<PathBuf> {
        let pane = self.panes.get(&self.workspace.active_pane()?)?;
        if matches!(pane.kind.as_str(), "ssh" | "mosh" | "telnet" | "serial") {
            return None;
        }
        pane.session
            .cwd()
            .filter(|d| crate::worktree::in_repository(d))
    }

    fn active_profile(&self) -> String {
        self.workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.profile.clone())
            .unwrap_or_else(|| self.settings.config.default_profile.clone())
    }

    /// Environment variables carrying the stored API keys of these providers (`ai:<provider>`
    /// entries of the vault). Empty when the vault is locked or holds no such key.
    fn agent_keys(&self, providers: &[String]) -> Vec<(String, String)> {
        let Some(v) = &self.vault else {
            return Vec::new();
        };
        providers
            .iter()
            .filter_map(|id| {
                let p = term_config::provider(id)?;
                let key = v.get(&term_config::ai_vault_entry(id))?;
                Some((p.key_env.to_string(), key.to_string()))
            })
            .collect()
    }

    /// The agent a profile name stands for (`agent:claude`), if it is one.
    /// The panes with an agent running on this computer: their folder and process.
    fn agent_panes(&self) -> Vec<(PaneId, Option<PathBuf>, u32)> {
        if !self.settings.config.features.agent_info {
            return Vec::new();
        }
        self.panes
            .iter()
            .filter(|(_, p)| !p.ended && self.agent_of(&p.profile).is_some())
            .filter_map(|(id, p)| Some((*id, p.session.cwd(), p.session.process_id()?)))
            .collect()
    }

    fn agent_of(&self, profile: &str) -> Option<&term_config::Agent> {
        let id = profile.strip_prefix(term_config::AGENT_PROFILE_PREFIX)?;
        self.settings.agents.iter().find(|a| a.id == id)
    }

    fn new_tab(&mut self, profile: &str, cwd: Option<PathBuf>) {
        let agent_name = self.agent_of(profile).map(|a| a.name.clone());
        // An agent works in the folder you are in now, unless told otherwise.
        let cwd = cwd.or_else(|| agent_name.as_ref().and_then(|_| self.active_cwd()));
        let (tab, pane) = self.workspace.open_tab(profile);
        let colour = self.settings.profile(profile).and_then(|p| p.color.clone());
        if let Some(i) = self.workspace.tabs().iter().position(|t| t.id == tab) {
            self.workspace.set_tab_color(i, colour);
            // The tab keeps the agent's name; the program's own titles do not replace it.
            if agent_name.is_some() {
                self.workspace.rename_tab(i, agent_name);
            }
        }
        if let Err(e) = self.spawn_pane(pane, profile, cwd) {
            self.notice = Some(crate::i18n::trf(
                "Cannot open `{}`: {}",
                &[profile, &e.to_string()],
            ));
            self.workspace.close_pane(pane);
        }
        self.search = None;
    }

    fn split(&mut self, split: Split) {
        let cwd = self.active_cwd();
        let profile = self.active_profile();
        let Some(pane) = self.workspace.split_active(split) else {
            return;
        };
        if let Err(e) = self.spawn_pane(pane, &profile, cwd) {
            self.notice = Some(crate::i18n::trf(
                "Cannot open `{}`: {}",
                &[&profile, &e.to_string()],
            ));
            self.workspace.close_pane(pane);
        }
        self.search = None;
    }

    /// Removes a pane (and its tab when it was the last one). True when the window should close.
    fn close_pane(&mut self, pane: PaneId) -> bool {
        if let Some(i) = self
            .workspace
            .tabs()
            .iter()
            .position(|t| t.root.panes() == [pane])
        {
            self.remember_tab(i);
        }
        let result = self.workspace.close_pane(pane);
        self.forget_pane(pane);
        self.tab_menu = None;
        self.rename = None;
        result == Closed::Workspace
    }

    /// Drops everything kept for a pane that is gone.
    fn forget_pane(&mut self, pane: PaneId) {
        self.panes.remove(&pane);
        self.players.remove(&pane);
        self.sftp.remove(&pane);
        self.ports.remove(&pane);
        self.agent_tunnels.retain(|(p, _), _| *p != pane);
        self.dirty.remove(&pane);
        self.load.remove(&pane);
        self.progress.remove(&pane);
        self.alerts.remove(&pane);
        self.told.remove(&pane);
        self.agent_working.remove(&pane);
        self.agent_stopped.remove(&pane);
        self.reconnects.remove(&pane);
        self.transfers.remove(&pane);
        if self.search.as_ref().is_some_and(|s| s.pane == pane) {
            self.search = None;
        }
        if self.zsend.as_ref().is_some_and(|z| z.0 == pane) {
            self.zsend = None;
        }
        if self.ai_answer.as_ref().is_some_and(|c| c.pane == pane) {
            self.ai_answer = None;
        }
        if self.ask_ai.as_ref().is_some_and(|a| a.pane == pane) {
            self.ask_ai = None;
        }
        if self.ai_detail.as_ref().is_some_and(|d| d.pane == pane) {
            self.ai_detail = None;
        }
        if self.quick_menu == Some(pane) {
            self.quick_menu = None;
        }
        if self.maximized == Some(pane) {
            self.maximized = None;
        }
    }

    fn restore(&mut self, saved: &Saved) {
        self.workspace = saved.workspace.clone();
        let fallback = self.settings.config.default_profile.clone();
        // Two tabs of one agent in one folder would both take up the same conversation.
        let mut resumed = std::collections::BTreeSet::new();
        for pane in self.workspace.all_panes() {
            let profile = saved
                .profile_of(pane)
                .filter(|p| {
                    self.settings.profile(p).is_some() || p.starts_with(crate::replay::PROFILE)
                })
                .unwrap_or(&fallback)
                .to_string();
            if self.settings.config.features.agent_resume
                && let Some(agent) = self.agent_of(&profile)
                && let Some(folder) = saved.cwd_of(pane)
                && let Some(home) = dirs::home_dir()
                && resumed.insert((profile.clone(), folder.clone()))
            {
                let args = agent.resume_args(&folder, &home);
                self.resuming.insert(pane, args);
            }
            if let Err(e) = self.spawn_pane(pane, &profile, saved.cwd_of(pane)) {
                tracing::warn!(pane, %e, "cannot restore a pane");
                self.workspace.close_pane(pane);
            }
        }
    }

    fn save(&self) {
        let Some(paths) = self.paths.as_ref().filter(|_| !self.secondary) else {
            return;
        };
        let cwds: BTreeMap<PaneId, PathBuf> = self
            .panes
            .iter()
            .filter_map(|(id, p)| Some((*id, p.session.cwd()?)))
            .collect();
        let profiles: BTreeMap<PaneId, String> = self
            .panes
            .iter()
            .map(|(id, p)| (*id, p.profile.clone()))
            .collect();
        Saved::capture(&self.workspace, &cwds, &profiles).save(paths);
    }

    fn refresh(&mut self, pane: PaneId) {
        if let Some(p) = self.panes.get_mut(&pane)
            && let Ok(mut s) = p.session.snapshot()
        {
            self.highlighter.apply(&mut s);
            p.blocks = p
                .session
                .visible_blocks(s.display_offset, s.rows)
                .unwrap_or_default();
            p.above = p
                .blocks
                .first()
                .filter(|b| b.above && !s.modes.alt_screen)
                .and_then(|b| p.session.command_text(b.index).ok().flatten())
                .and_then(|c| c.lines().next().map(str::to_string));
            p.snapshot = s;
        }
        if let Some(p) = self.panes.get_mut(&pane) {
            p.suggestion =
                if self.settings.config.terminal.suggest_commands && !p.snapshot.modes.alt_screen {
                    p.session
                        .typed_line()
                        .ok()
                        .flatten()
                        .and_then(|typed| self.history.suggest(&typed).map(str::to_string))
                } else {
                    None
                };
        }
        self.dirty.remove(&pane);
        self.answer_prompt(pane);
    }

    /// Types the sudo password or the one-time code when the line at the cursor asks for it and
    /// the matching feature is on. The secret comes from the open vault; a locked vault or a
    /// missing entry does nothing. The same question is not answered twice, and a new answer
    /// waits ten seconds, so a wrong password is not tried again and again.
    fn answer_prompt(&mut self, pane: PaneId) {
        let f = &self.settings.config.features;
        if !f.auto_sudo && !f.one_time_codes {
            return;
        }
        let Some(p) = self.panes.get(&pane) else {
            return;
        };
        let Some(cursor) = p.snapshot.cursor else {
            return;
        };
        let line = p.snapshot.row_text(cursor.row);
        let sudo = f.auto_sudo && term_config::prompts::sudo_prompt(&line);
        let code = f.one_time_codes && term_config::totp::asks_for_code(&line);
        if !sudo && !code {
            if let Some(p) = self.panes.get_mut(&pane) {
                p.answered = false;
            }
            return;
        }
        if p.answered
            || p.answered_at
                .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return;
        }
        let Some(v) = &self.vault else {
            return;
        };
        let answer = if sudo {
            v.get("sudo").map(|s| s.to_string())
        } else {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            v.get(&format!("totp:{}", p.profile))
                .and_then(|secret| term_config::totp::code(secret, now))
        };
        let Some(answer) = answer else {
            return;
        };
        let bytes = Zeroizing::new(format!("{answer}\r").into_bytes());
        if let Err(e) = p.session.write(&bytes) {
            tracing::warn!(%e, "cannot answer the prompt");
        }
        if let Some(p) = self.panes.get_mut(&pane) {
            p.answered = true;
            p.answered_at = Some(std::time::Instant::now());
        }
    }

    /// Is the pane on a server marked as production?
    fn is_production(&self, pane: PaneId) -> bool {
        self.panes
            .get(&pane)
            .and_then(|p| self.settings.config.profiles.get(&p.profile))
            .is_some_and(|p| p.production == Some(true))
    }

    /// A dangerous Kubernetes command typed in a local terminal whose context looks like
    /// production: the context and the command.
    fn kube_production(&self, panes: &[PaneId], typed: &str) -> Option<(String, String)> {
        if !self.settings.config.features.kube_guard {
            return None;
        }
        panes.iter().find_map(|id| {
            let p = self.panes.get(id)?;
            // A server has its own kubeconfig, which is not this one.
            if p.kind == "ssh" || p.snapshot.modes.alt_screen {
                return None;
            }
            let command = format!("{}{typed}", cursor_line(&p.snapshot));
            let file = std::env::var_os("KUBECONFIG")
                .and_then(|v| std::env::split_paths(&v).next())
                .or_else(|| {
                    let home =
                        std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
                    Some(PathBuf::from(home).join(".kube/config"))
                })?;
            let config = std::fs::read_to_string(file).unwrap_or_default();
            let context =
                crate::guard::production_context(&command, crate::guard::current_context(&config))?;
            Some((context, command.trim().to_string()))
        })
    }

    /// Keeps `bytes` back and asks first, if they would run a dangerous command on a production
    /// server (in this pane, or in any pane they are broadcast to).
    fn held_back(&mut self, pane: PaneId, bytes: &[u8]) -> bool {
        if !bytes.iter().any(|b| *b == b'\r' || *b == b'\n') {
            return false;
        }
        let targets = match self.workspace.active_tab() {
            Some(tab) if self.broadcast && tab.root.panes().contains(&pane) => tab.root.panes(),
            _ => vec![pane],
        };
        let typed = String::from_utf8_lossy(bytes);
        let kube = self.kube_production(&targets, &typed);
        let found = targets
            .into_iter()
            .filter(|id| self.is_production(*id))
            .find_map(|id| {
                let p = self.panes.get(&id)?;
                // A full-screen program takes Enter for something else.
                if p.snapshot.modes.alt_screen {
                    return None;
                }
                let line = cursor_line(&p.snapshot);
                let command = format!("{line}{typed}");
                crate::guard::dangerous(&command)
                    .then(|| (p.profile.clone(), command.trim().to_string()))
            });
        let (server, command, kube) = match (found, kube) {
            (Some((server, command)), _) => (server, command, false),
            (None, Some((context, command))) => (context, command, true),
            (None, None) => return false,
        };
        self.danger = Some(Danger {
            pane,
            bytes: bytes.to_vec(),
            server,
            command,
            kube,
        });
        true
    }

    /// Opens every server of a group side by side in one tab.
    fn open_group(&mut self, group: &str) {
        let names: Vec<String> = self
            .settings
            .config
            .profiles
            .iter()
            .filter(|(_, p)| p.group.as_deref() == Some(group))
            .map(|(n, _)| n.clone())
            .collect();
        let Some(first) = names.first() else {
            return;
        };
        self.new_tab(first, None);
        let mut opened = Vec::from_iter(self.workspace.active_pane());
        for (i, name) in names.iter().enumerate().take(GROUP_PANES).skip(1) {
            // Halve the panes in turn, so that they stay alike in size.
            let half = 1 << i.ilog2();
            let Some(target) = opened.get(i - half).copied() else {
                break;
            };
            self.workspace.focus_pane(target);
            let split = if i.ilog2() % 2 == 0 {
                Split::Columns
            } else {
                Split::Rows
            };
            let Some(pane) = self.workspace.split_active(split) else {
                break;
            };
            if let Err(e) = self.spawn_pane(pane, name, None) {
                self.notice = Some(crate::i18n::trf(
                    "Cannot open `{}`: {}",
                    &[name, &e.to_string()],
                ));
                self.workspace.close_pane(pane);
                break;
            }
            opened.push(pane);
        }
        if names.len() > GROUP_PANES {
            self.notice = Some(crate::i18n::trf(
                "Opened the first {} servers of the group.",
                &[&GROUP_PANES.to_string()],
            ));
        }
    }

    fn send(&mut self, pane: PaneId, bytes: &[u8]) {
        if self.broadcast
            && let Some(tab) = self.workspace.active_tab()
            && tab.root.panes().contains(&pane)
        {
            for id in tab.root.panes() {
                if let Some(p) = self.panes.get(&id)
                    && let Err(e) = p.session.write(bytes)
                {
                    tracing::warn!(%e, "write to the shell failed");
                }
            }
            return;
        }
        if let Some(p) = self.panes.get(&pane)
            && let Err(e) = p.session.write(bytes)
        {
            tracing::warn!(%e, "write to the shell failed");
        }
    }

    /// Notices that report something done go away by themselves after a few seconds; those that
    /// say something failed stay until clicked.
    fn expire_notice(&mut self) {
        let Some(text) = self.notice.clone() else {
            self.notice_seen = None;
            return;
        };
        match &self.notice_seen {
            Some((seen, at)) if *seen == text => {
                if at.elapsed() >= Duration::from_secs(5) && !notice_is_error(&text) {
                    self.notice = None;
                    self.notice_seen = None;
                }
            }
            _ => self.notice_seen = Some((text, std::time::Instant::now())),
        }
    }

    /// Declines a ZMODEM send that waits for files.
    fn cancel_zsend(&mut self) {
        if let Some((pane, _)) = self.zsend.take()
            && let Some(p) = self.panes.get(&pane)
        {
            p.session.zmodem_cancel();
        }
    }

    /// Answers what an agent asked over MCP. Listing and reading are answered at once; typing
    /// waits for the person.
    fn on_mcp(&mut self, request: term_mcp::Request) {
        use term_mcp::Call;
        let term_mcp::Request { call, reply } = request;
        let answer: Result<String, String> = match call {
            Call::List => {
                let mut out = String::new();
                for tab in self.workspace.tabs() {
                    for id in tab.root.panes() {
                        let profile = self.panes.get(&id).map_or("", |p| p.profile.as_str());
                        out.push_str(&format!("{id}: {} [{profile}]\n", tab.title));
                    }
                }
                Ok(out)
            }
            Call::Read { id } => match self.panes.get(&id) {
                Some(p) => Ok(for_agent(&p.snapshot.text())),
                None => Err("no such terminal".to_string()),
            },
            Call::LastCommand { id } => self.last_command(id),
            Call::Send { id, text } => match self.ask_person(id, text, false, reply) {
                Ok(()) => return,
                Err((why, back)) => {
                    let _ = back.send(Err(why));
                    return;
                }
            },
            Call::Run { id, command } => {
                let checked = if command.trim().is_empty() || command.chars().any(char::is_control)
                {
                    Err("a command is one line, without control characters".to_string())
                } else {
                    self.at_empty_prompt(id)
                };
                match checked {
                    Err(why) => Err(why),
                    Ok(()) => match self.ask_person(id, command, true, reply) {
                        Ok(()) => return,
                        Err((why, back)) => {
                            let _ = back.send(Err(why));
                            return;
                        }
                    },
                }
            }
        };
        let _ = reply.send(answer);
    }

    /// Keeps a request until the person answers, or gives it back with why it cannot wait.
    fn ask_person(
        &mut self,
        pane: PaneId,
        text: String,
        run: bool,
        reply: tokio::sync::oneshot::Sender<Result<String, String>>,
    ) -> Result<(), (String, tokio::sync::oneshot::Sender<Result<String, String>>)> {
        let Some(p) = self.panes.get(&pane) else {
            return Err(("no such terminal".to_string(), reply));
        };
        if self.pending_mcp.is_some() {
            return Err((
                "another request is waiting for the person".to_string(),
                reply,
            ));
        }
        let title = self
            .workspace
            .tabs()
            .iter()
            .find(|t| t.root.panes().contains(&pane))
            .map_or_else(String::new, |t| t.title.clone());
        let place = match &p.label {
            Some(label) => format!("{title} · {label}"),
            None => title,
        };
        self.pending_mcp = Some(McpSend {
            pane,
            text,
            run,
            place,
            reply,
        });
        Ok(())
    }

    /// Whether a command typed now would be run as it is: the shell waits and its line is empty.
    fn at_empty_prompt(&self, pane: PaneId) -> Result<(), String> {
        let p = self
            .panes
            .get(&pane)
            .ok_or_else(|| "no such terminal".to_string())?;
        if self.agent_runs.contains_key(&pane) {
            return Err("a command of an agent is still running there".to_string());
        }
        match p.session.typed_line() {
            Ok(Some(line)) if line.is_empty() && !p.snapshot.modes.alt_screen => Ok(()),
            Ok(Some(_)) => Err("the person has something typed at the prompt".to_string()),
            _ => Err("the shell there is busy or does not mark its commands".to_string()),
        }
    }

    /// The last command that ended in `pane`, as text for an agent.
    fn last_command(&self, pane: PaneId) -> Result<String, String> {
        let p = self
            .panes
            .get(&pane)
            .ok_or_else(|| "no such terminal".to_string())?;
        let blocks = p.session.command_blocks().map_err(|e| e.to_string())?;
        let i = blocks
            .iter()
            .rposition(|b| b.output.is_some() && !b.running)
            .ok_or_else(|| "no command that ended is marked there".to_string())?;
        let command = p.session.command_text(i).ok().flatten().unwrap_or_default();
        let output = p.session.output_text(i).ok().flatten().unwrap_or_default();
        let exit = blocks[i]
            .exit
            .map_or_else(|| "unknown".to_string(), |c| c.to_string());
        Ok(for_agent(&format!(
            "command: {command}\nexit code: {exit}\noutput:\n{output}"
        )))
    }

    /// Plans the next try for a kept connection that dropped: a longer wait each time (2, 4, 8
    /// seconds, up to 30), and a stop after 20 tries in a row. A connection that held for a
    /// minute starts the count again.
    fn schedule_reconnect(&mut self, pane: PaneId) -> Task<Msg> {
        let now = std::time::Instant::now();
        let (tries, last) = self.reconnects.get(&pane).copied().unwrap_or((0, now));
        let tries = if now.duration_since(last) > std::time::Duration::from_secs(60) {
            0
        } else {
            tries
        };
        if tries >= 20 {
            self.reconnects.remove(&pane);
            self.notice = Some(
                crate::i18n::tr(
                    "The connection could not be restored. Use Reconnect to try again.",
                )
                .to_string(),
            );
            return Task::none();
        }
        self.reconnects.insert(pane, (tries + 1, now));
        let wait = std::time::Duration::from_secs((2u64 << tries.min(4)).min(30));
        self.notice = Some(crate::i18n::trf(
            "Connection lost. Trying again in {} s",
            &[&wait.as_secs().to_string()],
        ));
        Task::perform(
            async move {
                std::thread::sleep(wait);
                pane
            },
            Msg::AutoReconnect,
        )
    }

    /// Opens a tab for every pane tmux has made since the last look.
    fn poll_tmux(&mut self) {
        // A connection nobody shows any more is dropped.
        self.tmux.retain(|(c, _)| Arc::strong_count(c) > 1);
        let (cols, rows) = self.grid_hint();
        let mut fresh = Vec::new();
        for (control, profile) in &self.tmux {
            for (id, transport) in control.take_fresh() {
                fresh.push((profile.clone(), id, transport));
            }
        }
        for (profile, id, transport) in fresh {
            let Some(cfg) = self.settings.profile(&profile).cloned() else {
                continue;
            };
            let (tab, pane) = self.workspace.open_tab(&profile);
            if let Some(i) = self.workspace.tabs().iter().position(|t| t.id == tab) {
                self.workspace.rename_tab(i, Some(format!("tmux {id}")));
            }
            if let Err(e) = self.attach(pane, &profile, &cfg, transport, (cols, rows)) {
                self.notice = Some(e);
                self.workspace.close_pane(pane);
            }
        }
    }

    fn overlay_open(&self) -> bool {
        self.pending_paste.is_some()
            || self.pending_close.is_some()
            || self.pending_mcp.is_some()
            || self.search.is_some()
            || self.rename.is_some()
            || self.ask_ai.is_some()
            || self.ai_follow.is_some()
            || self.ai_detail.is_some()
            || self.zsend.is_some()
            || self.unlock.is_some()
            || self.palette.is_some()
            || self.danger.is_some()
            || self.quick_menu.is_some()
            || self.welcome.is_some()
            || self.quick_form.is_some()
            || self.server_agent.is_some()
            || self.everywhere.is_some()
            || self.library.is_some()
            || self.settings_active
    }

    // ---- update -----------------------------------------------------------------------------

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        // The system puts the window buttons back where it had them when it lays the title bar
        // out again: after a resize or a new title. The tick catches whatever else does. A new
        // title and the buttons go together, or they would be seen jumping.
        let resized = matches!(msg, Msg::Resized(_) | Msg::Autosave | Msg::TitleGrip(_));
        let title = self.title.clone();
        let mut task = self.update_inner(msg);
        if title != self.title {
            task = Task::batch([task, retitle(self.title.clone())]);
        }
        if resized {
            task = Task::batch([task, center_window_buttons()]);
        }
        self.anim
            .aim(AnimKey::Picker, if self.profile_menu { 1.0 } else { 0.0 });
        self.anim.aim(
            AnimKey::Sidebar,
            if self.sidebar_pinned || self.sidebar_hover {
                1.0
            } else {
                0.0
            },
        );
        self.anim
            .aim(AnimKey::Dock, if self.sidebar_pinned { 1.0 } else { 0.0 });
        self.aim_groups();
        task
    }

    fn update_inner(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Term(pane, m) => return self.on_term(pane, m),
            Msg::Chat(m) => return self.on_chat(m),
            Msg::ToggleChat => return self.toggle_chat(),
            Msg::Runbook(m) => return self.on_runbook(m),
            Msg::OverDock(over) => self.over_dock = over,
            // A press says whose the keyboard is, before anything is typed: a text box of the
            // panel does not tell the terminal by itself.
            Msg::DockPress => {
                let runbooks = self.settings.config.features.runbooks && self.runbooks.open;
                self.runbooks.focused = runbooks && self.over_dock;
                self.chat.focused = !runbooks && self.chat.open && self.over_dock;
                self.in_player = self.over_player;
            }
            Msg::OverPlayer(over) => self.over_player = over,
            Msg::Replay(m) => return self.on_replay(m),
            // What a recording printed is only shown: its bells, titles, notifications and file
            // transfers are of the past.
            Msg::Session(pane, event)
                if self.players.contains_key(&pane)
                    && !matches!(event, SessionEvent::Wakeup | SessionEvent::Exited(_)) => {}
            Msg::ToggleRunbooks => self.toggle_runbooks(),
            Msg::Changes(m) => return self.on_changes(m),
            Msg::ToggleChanges => return self.toggle_changes(),
            Msg::PollChanges => return self.read_changes(),
            Msg::Session(pane, SessionEvent::Wakeup) => {
                self.dirty.insert(pane);
                // Its question may be drawn after its spinner stops.
                if self.agent_stopped.get(&pane) == Some(&Stopped::Done) && self.asks(pane) {
                    self.agent_stopped.insert(pane, Stopped::Waiting);
                }
                let active = self.workspace.active_tab().map(|t| t.id);
                if let Some(tab) = self
                    .workspace
                    .tabs()
                    .iter()
                    .find(|t| t.root.panes().contains(&pane))
                    && Some(tab.id) != active
                {
                    self.activity.insert(tab.id);
                }
            }
            Msg::Away(away) => self.away = away,
            Msg::CopyMade(profile, made) => match made {
                Ok(copy) => {
                    let said = crate::i18n::trf(
                        "New copy of the project: {} (branch {}). Changes not yet committed stayed where they were.",
                        &[&copy.path.display().to_string(), &copy.branch],
                    );
                    let task = self.begin(Pending::NewTab(profile, Some(copy.path)));
                    self.notice = Some(said);
                    return task;
                }
                Err(e) => {
                    self.notice = Some(crate::i18n::trf(
                        "Cannot make a copy of the project: {}",
                        &[&e],
                    ));
                }
            },
            Msg::AgentSettled(pane) => {
                // The spinner may have started again in the meantime.
                if self.away
                    && !self.agent_working.contains(&pane)
                    && self.panes.contains_key(&pane)
                {
                    let words = if self.asks(pane) {
                        "{}: waiting for your answer"
                    } else {
                        "{}: finished"
                    };
                    let body = crate::i18n::trf(words, &[&self.tab_name(pane)]);
                    self.tell(pane, "Tessarum", &body);
                }
            }
            Msg::Session(pane, SessionEvent::Notify(note)) => {
                let visible = self
                    .workspace
                    .active_tab()
                    .is_some_and(|t| t.root.panes().contains(&pane))
                    && !self.settings_active;
                let name = self.tab_name(pane);
                if self.away {
                    let title = if note.title.is_empty() {
                        name
                    } else {
                        format!("{name}: {}", note.title)
                    };
                    self.tell(pane, &title, &note.body);
                } else if !visible && self.settings.config.terminal.notifications {
                    self.alerts.insert(pane);
                    self.notice = Some(format!("{name}: {}", note.body));
                }
            }
            Msg::Session(pane, SessionEvent::Title(t)) => {
                let stopped = self.note_agent(pane, &t);
                if !t.is_empty() {
                    self.workspace.set_title(pane, t.clone());
                    if self.workspace.active_pane() == Some(pane) {
                        self.title = t;
                    }
                }
                if stopped && self.away {
                    // Its question may be drawn a little after its spinner stops.
                    return Task::perform(
                        blocking(|| {
                            std::thread::sleep(Duration::from_millis(1500));
                            Ok(())
                        }),
                        move |_| Msg::AgentSettled(pane),
                    );
                }
            }
            Msg::SystemTheme(mode) => {
                let light = matches!(mode, iced::theme::Mode::Light);
                if self.settings.system_light != light {
                    self.settings.system_light = light;
                    self.reload();
                }
            }
            Msg::Session(pane, SessionEvent::Progress(report)) => {
                if report == term_core::ProgressReport::Off {
                    self.progress.remove(&pane);
                } else {
                    self.progress.insert(pane, report);
                }
            }
            Msg::Session(pane, SessionEvent::CommandDone { code, took }) => {
                if let Some(reply) = self.agent_runs.remove(&pane) {
                    let _ = reply.send(self.last_command(pane));
                }
                // 130 is a command stopped with Ctrl+C: nothing went wrong.
                match code {
                    Some(c)
                        if c != 0 && c != 130 && self.settings.config.features.explain_failed =>
                    {
                        self.failed.insert(pane, c);
                    }
                    _ => {
                        self.failed.remove(&pane);
                    }
                }
                // A command that worked is remembered for suggestions.
                if code == Some(0)
                    && self.settings.config.terminal.suggest_commands
                    && let Some(p) = self.panes.get(&pane)
                    && let Ok(blocks) = p.session.command_blocks()
                    && let Some(i) = blocks.len().checked_sub(1)
                    && let Ok(Some(cmd)) = p.session.command_text(i)
                    && self.history.add(&cmd)
                {
                    self.save_history();
                }
                if self.away
                    && self.settings.config.terminal.long_command_alert
                    && took >= LONG_COMMAND
                {
                    let body = crate::i18n::trf(
                        "{}: a command finished ({} s)",
                        &[&self.tab_name(pane), &took.as_secs().to_string()],
                    );
                    self.tell(pane, "Tessarum", &body);
                }
                // A long command ended in a tab you are not looking at.
                let visible = self
                    .workspace
                    .active_tab()
                    .is_some_and(|t| t.root.panes().contains(&pane))
                    && !self.settings_active;
                let t = &self.settings.config.terminal;
                if !visible && t.long_command_alert && took >= LONG_COMMAND {
                    self.alerts.insert(pane);
                    self.notice = Some(crate::i18n::trf(
                        "A command finished in another tab ({} s).",
                        &[&took.as_secs().to_string()],
                    ));
                    if t.flash_taskbar {
                        return window::oldest().and_then(|id| {
                            window::request_user_attention(
                                id,
                                Some(window::UserAttention::Informational),
                            )
                        });
                    }
                }
            }
            Msg::Session(pane, SessionEvent::Bell) => {
                let visible = self
                    .workspace
                    .active_tab()
                    .is_some_and(|t| t.root.panes().contains(&pane))
                    && !self.settings_active;
                if !visible && self.settings.config.terminal.bell {
                    self.alerts.insert(pane);
                }
                if self.settings.config.terminal.flash_taskbar {
                    return window::oldest().and_then(|id| {
                        window::request_user_attention(
                            id,
                            Some(window::UserAttention::Informational),
                        )
                    });
                }
            }
            Msg::Session(pane, SessionEvent::Zmodem(term_core::ZmodemEvent::Finished(text))) => {
                self.transfers.remove(&pane);
                self.notice = Some(text);
            }
            Msg::Session(pane, SessionEvent::Zmodem(term_core::ZmodemEvent::SendWanted)) => {
                self.zsend = Some((pane, String::new()));
                return iced::widget::operation::focus(iced::widget::Id::new("zsend"));
            }
            Msg::Session(
                pane,
                SessionEvent::Zmodem(
                    term_core::ZmodemEvent::Receiving | term_core::ZmodemEvent::Sending,
                ),
            ) => {
                self.transfers.insert(pane);
            }
            Msg::Session(pane, SessionEvent::Exited(code)) => {
                self.progress.remove(&pane);
                // Nothing will end the command an agent waits for: tell it now.
                self.agent_runs.remove(&pane);
                tracing::info!(pane, ?code, "shell exited");
                // Remote connections stay on screen so they can be reconnected.
                if let Some(p) = self.panes.get_mut(&pane)
                    && p.kind != "local"
                {
                    p.ended = true;
                    let keep = p.kind == "ssh" && code != Some(0);
                    let profile = p.profile.clone();
                    self.dirty.insert(pane);
                    if keep
                        && self
                            .settings
                            .profile(&profile)
                            .is_some_and(|c| c.persist == Some(true))
                    {
                        return self.schedule_reconnect(pane);
                    }
                    return Task::none();
                }
                if self.close_pane(pane) {
                    return self.quit();
                }
                self.save();
            }
            Msg::AutoReconnect(pane) => {
                let Some(p) = self.panes.get(&pane).filter(|p| p.ended) else {
                    return Task::none();
                };
                let profile = p.profile.clone();
                match self.spawn_pane(pane, &profile, None) {
                    Ok(()) => {
                        self.notice = None;
                        self.dirty.insert(pane);
                    }
                    Err(e) => {
                        tracing::info!(pane, error = %e, "reconnect failed");
                        return self.schedule_reconnect(pane);
                    }
                }
            }
            Msg::Blink => self.blink_on = !self.blink_on,
            Msg::Tick => {}
            Msg::TmuxPoll => self.poll_tmux(),
            Msg::McpCall(slot) => {
                let request = slot.0.lock().ok().and_then(|mut s| s.take());
                if let Some(request) = request {
                    self.on_mcp(request);
                }
            }
            Msg::McpAnswer(yes) => {
                if let Some(send) = self.pending_mcp.take() {
                    let answer = if !yes {
                        Err("the person declined".to_string())
                    } else if send.run {
                        match self.at_empty_prompt(send.pane) {
                            Err(why) => Err(why),
                            Ok(()) => match self.panes.get(&send.pane) {
                                Some(p) => {
                                    match p.session.write(format!("{}\r", send.text).as_bytes()) {
                                        Ok(()) => {
                                            self.agent_runs.insert(send.pane, send.reply);
                                            return Task::none();
                                        }
                                        Err(e) => Err(e.to_string()),
                                    }
                                }
                                None => Err("the terminal was closed".to_string()),
                            },
                        }
                    } else {
                        match self.panes.get(&send.pane) {
                            Some(p) => match p.session.write(send.text.as_bytes()) {
                                Ok(()) => Ok(format!("typed {} bytes", send.text.len())),
                                Err(e) => Err(e.to_string()),
                            },
                            None => Err("the terminal was closed".to_string()),
                        }
                    };
                    let _ = send.reply.send(answer);
                }
            }
            Msg::PollAgents => {
                let panes = self.agent_panes();
                if !panes.is_empty() {
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || crate::agent_info::gather(panes))
                                .await
                                .unwrap_or_default()
                        },
                        Msg::AgentFacts,
                    );
                }
                self.agent_facts.clear();
            }
            Msg::AgentFacts(found) => self.agent_facts = found.into_iter().collect(),
            Msg::PollLoad => {
                if let Some(pane) = self.workspace.active_pane()
                    && let Some(t) = self.ssh_transport(pane)
                {
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let ssh = t.as_any()?.downcast_ref::<term_ssh::SshTransport>()?;
                                let out = ssh.exec(term_ssh::stats::COMMAND).ok()?;
                                term_ssh::stats::Reading::parse(&out)
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        move |r| Msg::Load(pane, r),
                    );
                }
            }
            Msg::Load(pane, reading) => {
                if let Some(now) = reading {
                    let cpu = self
                        .load
                        .get(&pane)
                        .and_then(|(before, _)| now.cpu_since(before));
                    self.load.insert(pane, (now, cpu));
                }
            }
            Msg::Frame(now) => {
                let dt = self
                    .last_frame
                    .map_or(Duration::from_millis(16), |t| now - t);
                self.last_frame = Some(now);
                self.anim.step(dt);
                crate::switch::step(dt);
                if !crate::switch::active() {
                    self.switch_kick = false;
                }
                if !self.anim.active() && !self.switch_kick {
                    self.last_frame = None;
                }
                let dirty: Vec<PaneId> = self.dirty.iter().copied().collect();
                for pane in dirty {
                    self.refresh(pane);
                }
            }
            Msg::JumpToCommand(pane, index) => {
                if let Some(p) = self.panes.get(&pane)
                    && let Ok(blocks) = p.session.command_blocks()
                    && let Some(b) = blocks.get(index)
                {
                    let _ = p.session.scroll_to_line(b.prompt);
                    self.dirty.insert(pane);
                }
            }
            Msg::ServersCompared(pane, result) => match result {
                Ok(report) if self.panes.contains_key(&pane) => {
                    self.notice = None;
                    return self.ask_about(pane, COMPARE_QUESTION.to_string(), true, report);
                }
                Ok(_) => {}
                Err(why) => {
                    self.notice = Some(crate::i18n::trf("Cannot look at the server: {}", &[&why]));
                }
            },
            Msg::CopyBlock(pane, index) => {
                let text = self
                    .panes
                    .get(&pane)
                    .and_then(|p| p.session.output_text(index).ok().flatten());
                match text {
                    Some(t) if !t.is_empty() => {
                        self.notice = Some(crate::i18n::tr("Output copied.").to_string());
                        return clipboard::write(t);
                    }
                    _ => {
                        self.notice =
                            Some(crate::i18n::tr("The command printed nothing.").to_string());
                    }
                }
            }
            Msg::Resized(size) => self.window = size,
            Msg::Pasted(Some(text)) if !text.is_empty() => {
                if let Some(pane) = self.workspace.active_pane() {
                    let bracketed = self
                        .panes
                        .get(&pane)
                        .is_some_and(|p| p.snapshot.modes.bracketed_paste);
                    let verdict = paste_guard::inspect_for(&text, bracketed);
                    if verdict.needs_confirmation() && self.settings.config.terminal.paste_warnings
                    {
                        self.pending_paste = Some(PendingPaste {
                            pane,
                            text,
                            warnings: verdict.warnings,
                        });
                    } else {
                        self.paste(pane, &text);
                    }
                }
            }
            Msg::Pasted(_) => {}
            Msg::ConfirmPaste => {
                if let Some(p) = self.pending_paste.take()
                    && self.panes.contains_key(&p.pane)
                {
                    self.paste(p.pane, &p.text);
                }
            }
            Msg::CancelPaste => self.pending_paste = None,
            Msg::CancelClose => self.pending_close = None,
            Msg::ConfirmClose => match self.pending_close.take() {
                Some(Closing::Pane(pane)) => {
                    if self.close_pane(pane) {
                        return self.quit();
                    }
                    self.sync_title();
                    self.save();
                }
                Some(Closing::Tabs(ids)) => {
                    let places: Vec<usize> = self
                        .workspace
                        .tabs()
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| ids.contains(&t.id))
                        .map(|(i, _)| i)
                        .collect();
                    // All of them may have ended by themselves.
                    if !places.is_empty() {
                        return self.close_tabs_now(&places);
                    }
                }
                None => {}
            },
            Msg::TabPress(i) => {
                self.quick_menu = None;
                self.ai_detail = None;
                self.settings_active = false;
                self.workspace.activate(i);
                if let Some(t) = self.workspace.active_tab() {
                    self.activity.remove(&t.id);
                }
                self.tab_drag = Some(i);
                self.search = None;
                self.profile_menu = false;
                self.tab_menu = None;
                self.rename = None;
                self.sync_title();
            }
            Msg::TabLeave => {
                if let Some(h) = self.hover_tab.take() {
                    self.anim.aim(AnimKey::Tab(h), 0.0);
                }
            }

            Msg::AskInput(t) => {
                if let Some(a) = &mut self.ask_ai {
                    a.text = t;
                }
            }
            Msg::AiScreen(pane, fix) => {
                let Some(tail) = self.screen_text(pane) else {
                    return Task::none();
                };
                return self.start_ai(pane, fix, tail);
            }
            Msg::UpdateFound(answer, quiet) => {
                self.update_state = match answer {
                    Ok(Some(found)) => {
                        if quiet {
                            self.notice = Some(crate::i18n::trf(
                                "Version {} is out: install it in Settings, Application.",
                                &[&found.version],
                            ));
                        }
                        settings_ui::Update::Available(found)
                    }
                    Ok(None) => settings_ui::Update::UpToDate,
                    Err(_) if quiet => settings_ui::Update::Unknown,
                    Err(why) => settings_ui::Update::Failed(why),
                };
            }
            Msg::UpdateInstalled(result) => {
                self.update_state = match result {
                    Ok(version) => settings_ui::Update::Installed(version),
                    Err(why) => settings_ui::Update::Failed(why),
                };
            }
            Msg::Welcome(act) => return self.on_welcome(act),
            Msg::ServerAgentOpen(pane) => return self.open_server_agent(pane),
            Msg::ServerAgent(m) => return self.on_server_agent(m),
            Msg::ServerCheck(pane) => {
                let Some(t) = self.ssh_transport(pane) else {
                    self.notice = Some(
                        crate::i18n::tr("This works in a tab connected over SSH.").to_string(),
                    );
                    return Task::none();
                };
                self.notice = Some(crate::i18n::tr("Looking at the server...").to_string());
                return Task::perform(
                    blocking(move || {
                        t.as_any()
                            .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                            .ok_or_else(String::new)?
                            .exec(SERVER_CHECK)
                    }),
                    move |r| Msg::ServerChecked(pane, r),
                );
            }
            Msg::ServerChecked(pane, result) => match result {
                Ok(report) if self.panes.contains_key(&pane) => {
                    self.notice = None;
                    let report: String = report.chars().take(12_000).collect();
                    return self.ask_about(pane, CHECK_QUESTION.to_string(), true, report);
                }
                Ok(_) => {}
                Err(why) => {
                    self.notice = Some(crate::i18n::trf("Cannot look at the server: {}", &[&why]));
                }
            },
            Msg::OpenGroup(group) => {
                self.sidebar_hover = false;
                self.open_group(&group);
            }
            Msg::ConfirmDanger => {
                if let Some(d) = self.danger.take() {
                    self.send(d.pane, &d.bytes);
                }
            }
            Msg::CancelDanger => self.danger = None,
            Msg::ReadAloud(pane) => {
                let picked = self.panes.get(&pane).and_then(|p| {
                    let (a, b) = p.selection.filter(|s| !s.is_empty())?.ordered();
                    p.session.text_in_range(a, b).ok()
                });
                match picked.filter(|t| !t.trim().is_empty()) {
                    Some(text) => {
                        if let Err(why) = self.speaker.say(&text) {
                            self.notice = Some(crate::i18n::tr(why).to_string());
                        }
                    }
                    None => {
                        self.notice =
                            Some(crate::i18n::tr("Select the text to read first.").to_string());
                    }
                }
            }
            Msg::AiDetail(pane) => {
                if let Some(tail) = self.screen_text(pane) {
                    self.ai_detail = Some(AiDetail {
                        pane,
                        tail,
                        words: text_editor::Content::new(),
                    });
                    return iced::widget::operation::focus(iced::widget::Id::new("detail"));
                }
            }
            Msg::AiDetailEdit(action) => {
                if let Some(d) = &mut self.ai_detail {
                    d.words.perform(action);
                }
            }
            Msg::AiDetailGo(fix) => {
                if let Some(d) = self.ai_detail.take() {
                    let text = detail_instruction(fix, &d.words.text());
                    return self.ask_about(d.pane, text, !fix, d.tail);
                }
            }
            Msg::AiDetailClose => self.ai_detail = None,
            Msg::ToggleRecord(pane) => self.toggle_recording(pane),
            Msg::QuakePoll => {
                let wanted = self.settings.config.window.quake_hotkey.clone();
                if let Err(e) = self.quake.ensure(wanted.as_deref()) {
                    // Said once: the poll stops asking for a shortcut that cannot be set.
                    self.settings.config.window.quake_hotkey = None;
                    self.notice = Some(crate::i18n::trf(
                        "Cannot set the global shortcut: {}",
                        &[&e],
                    ));
                } else if self.quake.pressed() {
                    self.quake.shown = !self.quake.shown;
                    let shown = self.quake.shown;
                    return window::oldest().then(move |id| {
                        let Some(id) = id else {
                            return Task::none();
                        };
                        if shown {
                            Task::batch([
                                window::set_mode(id, window::Mode::Windowed),
                                window::minimize(id, false),
                                window::gain_focus(id),
                            ])
                        } else {
                            window::set_mode(id, window::Mode::Hidden)
                        }
                    });
                }
            }
            Msg::Containers(found) => self.settings.set_containers(found),
            Msg::AskGo => {
                let Some(a) = &mut self.ask_ai else {
                    return Task::none();
                };
                if a.busy || a.text.trim().is_empty() {
                    return Task::none();
                }
                let (pane, question) = (a.pane, a.question);
                let from_screen = a.screen.is_some();
                let prompt = match &a.screen {
                    Some(screen) => {
                        format!("{}\n\nTerminal screen:\n{screen}", a.text.trim())
                    }
                    None => a.text.trim().to_string(),
                };
                let prompt = crate::redact::redact(&prompt);
                // Kept with the answer, for a question that follows it.
                let context = match &a.screen {
                    Some(screen) => format!("{screen}\n\nAsked: {}", a.text),
                    None => a.text.clone(),
                };
                if let Some(card) = &mut self.ai_answer
                    && from_screen
                {
                    card.context = crate::redact::redact(&context);
                }
                let Some(who) = self.who_answers() else {
                    let asked = self.ask_ai.take();
                    self.ai_answer = None;
                    if self.vault.is_none() && self.vault_exists() && from_screen {
                        // The key may be in the locked vault: ask for the passphrase, then retry.
                        self.unlock = Some(Unlock {
                            pass: Zeroizing::new(String::new()),
                            error: None,
                            then: asked.map(|a| Pending::Ai {
                                pane,
                                text: a.text,
                                question,
                                screen: a.screen.unwrap_or_default(),
                            }),
                        });
                        return iced::widget::operation::focus(iced::widget::Id::new("unlock"));
                    }
                    // Nothing to use: show the page where a key is added.
                    self.open_settings();
                    if let Some(page) = &mut self.settings_page {
                        page.section = settings_ui::Section::Agents;
                    }
                    self.notice = Some(
                        crate::i18n::tr(
                            "No API key yet. Add one here, or sign in to Claude Code or Codex (ChatGPT): it is then used without a key.",
                        )
                        .to_string(),
                    );
                    return Task::none();
                };
                let ticket = ticket();
                if let Some(a) = &mut self.ask_ai {
                    a.busy = true;
                    a.ticket = ticket;
                }
                if let Some(card) = &mut self.ai_answer
                    && from_screen
                {
                    card.ticket = ticket;
                }
                let machine = self.machine_of(pane);
                return Task::perform(
                    async move {
                        let machine = machine.await;
                        who.ask(question.into(), machine, prompt).await
                    },
                    move |r| Msg::AskAnswer(ticket, pane, question, from_screen, r),
                );
            }
            Msg::AskAnswer(ticket, pane, question, from_screen, result) => {
                // The box of another, newer question stays as it is.
                let asked = self.ask_ai.take_if(|a| a.ticket == ticket).map(|a| a.text);
                if from_screen {
                    // Into the card that is waiting; if it was closed meanwhile, the answer is dropped.
                    if let Some(card) = &mut self.ai_answer
                        && card.body.is_none()
                        && card.ticket == ticket
                    {
                        card.body = Some(result);
                    }
                    return Task::none();
                }
                // Cancelled while it was on its way: nothing is shown or typed.
                let Some(asked) = asked else {
                    return Task::none();
                };
                match result {
                    Ok(text) if question => {
                        self.ai_answer = Some(crate::answer::Card {
                            ticket: 0,
                            pane,
                            title: None,
                            fix: false,
                            body: Some(Ok(text)),
                            context: crate::redact::redact(&asked),
                        });
                    }
                    // Typed at the prompt, not run: you read it and press Enter.
                    Ok(cmd) => self.send(pane, cmd.as_bytes()),
                    Err(e) => {
                        self.notice = Some(crate::i18n::trf("Ask AI: {}", &[&e]));
                    }
                }
            }
            Msg::AiType(pane, cmd) => {
                self.ai_answer = None;
                self.send(pane, cmd.as_bytes());
            }
            Msg::AiCopy(text) => return clipboard::write(text),
            Msg::CloseAnswer => {
                self.ai_answer = None;
                self.ai_follow = None;
            }
            Msg::AiFollow(typed) => {
                let open = self.ai_follow.is_some();
                self.ai_follow = Some(typed);
                if !open {
                    return iced::widget::operation::focus(iced::widget::Id::new("follow"));
                }
            }
            Msg::AiFollowGo => return self.follow_up(),
            Msg::Noop => {}
            Msg::QuickClose => self.quick_menu = None,
            Msg::QuickGroup(id) => {
                let open = self.open_category();
                self.quick_group = Some(if open == id { String::new() } else { id });
            }
            Msg::Dismiss => {
                self.profile_menu = false;
                self.tab_menu = None;
                self.rename = None;
                self.ask_ai = None;
                self.ai_answer = None;
                self.palette = None;
            }
            Msg::RenameInput(t) => {
                if let Some(r) = &mut self.rename {
                    r.text = t;
                }
            }
            Msg::RenameDone => {
                if let Some(r) = self.rename.take() {
                    self.workspace.rename_tab(r.index, Some(r.text));
                    self.sync_title();
                    self.save();
                }
            }
            Msg::ZsendInput(t) => {
                if let Some(z) = &mut self.zsend {
                    z.1 = t;
                }
            }
            Msg::ZsendDone => {
                if let Some((pane, text)) = self.zsend.take()
                    && let Some(p) = self.panes.get(&pane)
                {
                    let files: Vec<PathBuf> = text
                        .split(';')
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(expand_home)
                        .collect();
                    p.session.zmodem_send(files);
                }
            }
            Msg::ZsendCancel => self.cancel_zsend(),
            Msg::Reconnect(pane) => return self.begin(Pending::Reconnect(pane)),
            Msg::PaletteInput(q) => {
                if let Some(p) = &mut self.palette {
                    p.query = q;
                    p.selected = 0;
                }
            }
            Msg::PaletteMove(d) => {
                if let Some(p) = &mut self.palette {
                    let n = palette::filter(&p.items, &p.query).len() as i32;
                    if n > 0 {
                        p.selected = (p.selected as i32 + d).rem_euclid(n) as usize;
                    }
                }
            }
            Msg::PaletteRun(choice) => return self.run_palette(choice),
            Msg::UnlockInput(t) => {
                if let Some(u) = &mut self.unlock {
                    *u.pass = t;
                }
            }
            Msg::UnlockCancel => self.unlock = None,
            Msg::UnlockSubmit => return self.try_unlock(),
            Msg::SftpToggle(pane) => return self.sftp_toggle(pane),
            Msg::PortsToggle(pane) => {
                if self.ports.remove(&pane).is_none() {
                    self.ports.insert(pane, ports_panel::Panel::default());
                }
            }
            Msg::TogglePinPane(pane) => {
                if let Some(i) = self
                    .workspace
                    .tabs()
                    .iter()
                    .position(|t| t.root.panes().contains(&pane))
                {
                    self.workspace.toggle_pin(i);
                    self.save();
                }
            }
            Msg::Ports(pane, m) => return self.on_ports(pane, m),
            Msg::PortsDone(pane, result) => {
                if let Some(panel) = self.ports.get_mut(&pane) {
                    match result {
                        Ok(()) => {
                            panel.added();
                        }
                        Err(e) => panel.error = Some(e),
                    }
                }
            }
            Msg::Sftp(pane, m) => return self.on_sftp(pane, m),
            Msg::SftpReady(pane, result) => {
                if let Some(panel) = self.sftp.get_mut(&pane) {
                    match result {
                        Ok((client, path, entries)) => {
                            panel.client = Some(client.0);
                            panel.path = path;
                            panel.entries = entries;
                            panel.status = sftp_panel::Status::Ready;
                        }
                        Err(why) => panel.status = sftp_panel::Status::Failed(why),
                    }
                }
            }
            Msg::SftpEditReady(pane, result) => return self.sftp_edit_ready(pane, result),
            Msg::SftpEditSaved(pane, remote, at) => return self.sftp_edit_send(pane, remote, at),
            Msg::SftpEditSent(pane, remote, result) => {
                return self.sftp_edit_sent(pane, remote, result);
            }
            Msg::SftpListed(pane, path, result) => {
                if let Some(panel) = self.sftp.get_mut(&pane) {
                    match result {
                        Ok(entries) => {
                            panel.path = path;
                            panel.entries = entries;
                            panel.confirm_delete = None;
                            panel.change = None;
                        }
                        Err(why) => panel.message = Some(why),
                    }
                }
            }
            Msg::SftpDone(pane, result) => {
                let label = self
                    .sftp
                    .get_mut(&pane)
                    .and_then(|p| p.transfer.take())
                    .map(|t| t.label)
                    .unwrap_or_default();
                let ended = self.sftp_ended(pane, label, result);
                return Task::batch([ended, self.sftp_next(pane)]);
            }
            Msg::SftpChanged(pane, label, result) => return self.sftp_ended(pane, label, result),
            Msg::SftpSavePicked(pane, name, dest) => {
                let Some(dest) = dest else {
                    return Task::none();
                };
                let Some(panel) = self.sftp.get(&pane) else {
                    return Task::none();
                };
                let remote = panel.remote(&name);
                return self.sftp_job(
                    pane,
                    crate::i18n::trf("Downloading {}", &[&name]),
                    move |client, progress| {
                        client
                            .download(&remote, &dest, &progress)
                            .map(|n| {
                                crate::i18n::trf(
                                    "Saved {} ({})",
                                    &[&dest.display().to_string(), &term_sftp::human_size(n)],
                                )
                            })
                            .map_err(|e| e.to_string())
                    },
                );
            }
            Msg::SftpUploadPicked(pane, paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                let Some(panel) = self.sftp.get(&pane) else {
                    return Task::none();
                };
                let remote = panel.path.clone();
                let label = match paths.as_slice() {
                    [one] => crate::i18n::trf(
                        "Uploading {}",
                        &[&one
                            .file_name()
                            .map(|n| n.to_string_lossy())
                            .unwrap_or_default()],
                    ),
                    many => crate::i18n::trf("Uploading {} items", &[&many.len().to_string()]),
                };
                return self.sftp_job(pane, label, move |client, progress| {
                    client
                        .upload_paths(&paths, &remote, &progress)
                        .map(|n| crate::i18n::trf("Uploaded ({})", &[&term_sftp::human_size(n)]))
                        .map_err(|e| e.to_string())
                });
            }
            Msg::CloudListed(result) => {
                self.notice = Some(match result {
                    Ok(found) if found.profiles.is_empty() && found.notes.is_empty() => {
                        crate::i18n::tr("No machines there").into()
                    }
                    Ok(found) => self.add_imported(&found),
                    Err(why) => crate::i18n::trf("Cannot import: {}", &[&why]),
                });
            }
            Msg::ImportPicked(None) => {}
            Msg::ImportPicked(Some(path)) => self.notice = Some(self.import_from(&path)),
            Msg::Dropped(path) => return self.sftp_upload(path),
            Msg::OpenSettings => self.open_settings(),
            Msg::SettingsTabPress => self.settings_active = true,
            Msg::CloseSettings => {
                self.settings_page = None;
                self.settings_active = false;
            }
            Msg::Settings(m) => {
                self.switch_kick = true;
                if let Some(task) = self.on_agent_message(&m) {
                    return task;
                }
                if let Some(task) = self.on_vault_message(&m) {
                    return task;
                }
                if let Some(task) = self.on_update_message(&m) {
                    return task;
                }
                self.on_settings(m);
            }
            Msg::DragWindow => return window::oldest().and_then(window::drag),
            Msg::TitleGrip(on) => return title_grip(on),
            Msg::TabMenu(i) => self.tab_menu = Some(i),
            Msg::CloseTabMenu => self.tab_menu = None,
            Msg::DividerHover(h) => {
                if let Some(old) = self.divider_hover {
                    self.anim.aim(AnimKey::Divider(old), 0.0);
                }
                if let Some(new) = h {
                    self.anim.aim(AnimKey::Divider(new), 1.0);
                }
                self.divider_hover = h;
            }
            Msg::Fullscreen => {
                let pane = self.workspace.active_tab().map(|t| t.active);
                if let Some(pane) = pane {
                    return self.command(pane, Command::Fullscreen);
                }
            }
            Msg::QuickMenu(p) => {
                self.quick_menu = if self.quick_menu == Some(p) {
                    None
                } else {
                    Some(p)
                };
                if self.quick_menu.is_some() {
                    self.quick_query.clear();
                    let ask = self.ask_tools(p);
                    return Task::batch([ask, iced::widget::operation::focus(quick_search_id())]);
                }
            }
            Msg::QuickQuery(q) => self.quick_query = q,
            Msg::QuickFirst => {
                let commands = crate::quick::all(&self.settings.config);
                if let Some(pane) = self.quick_menu
                    && let Some(&i) = matching(&commands, &self.quick_query).first()
                {
                    return self.update_inner(Msg::QuickRun(pane, i));
                }
            }
            Msg::Tools(pane, found) => {
                if let Some(found) = found {
                    self.tools.insert(pane, found);
                }
            }
            Msg::ExplainFailed(pane) => {
                if let Some(tail) = self.failed_command(pane) {
                    self.failed.remove(&pane);
                    return self.start_ai(pane, false, tail);
                }
            }
            Msg::DismissFailed(pane) => {
                self.failed.remove(&pane);
            }
            Msg::QuickRun(p, i) => {
                self.quick_menu = None;
                if let Some(q) = crate::quick::all(&self.settings.config).into_iter().nth(i) {
                    let names = crate::vars::names(&q.command);
                    if names.is_empty() {
                        self.run_quick(p, &q.command, q.enter);
                    } else {
                        self.quick_form = Some(QuickForm {
                            pane: p,
                            title: q.name,
                            values: vec![String::new(); names.len()],
                            names,
                            command: q.command,
                            enter: q.enter,
                        });
                        return iced::widget::operation::focus(blank_id(0));
                    }
                }
            }
            Msg::QuickValue(i, value) => {
                if let Some(v) = self.quick_form.as_mut().and_then(|f| f.values.get_mut(i)) {
                    *v = value;
                }
            }
            Msg::QuickSubmit => {
                // Every blank has to be filled: an empty one in `rm -r {?folder}/*` would name
                // the whole disk.
                if self.quick_form.as_ref().is_some_and(QuickForm::ready)
                    && let Some(f) = self.quick_form.take()
                {
                    let command = crate::vars::fill(&f.command, &f.names, &f.values);
                    self.run_quick(f.pane, &command, f.enter);
                }
            }
            Msg::QuickCancel => self.quick_form = None,
            Msg::EverywhereInput(q) => self.find_everywhere(q),
            Msg::EverywhereGo(i) => self.go_to_hit(i),
            Msg::TabAction(i, action) => {
                self.tab_menu = None;
                return self.tab_action(i, action);
            }
            Msg::TabHover(j) => {
                if let Some(old) = self.hover_tab {
                    self.anim.aim(AnimKey::Tab(old), 0.0);
                }
                self.anim.aim(AnimKey::Tab(j), 1.0);
                self.hover_tab = Some(j);
                if let Some(i) = self.tab_drag
                    && i != j
                {
                    self.workspace.move_tab(i, j);
                    self.tab_drag = Some(j);
                }
            }
            Msg::CloseTab(i) => return self.close_tabs(&[i]),
            Msg::NewTab => {
                let (profile, cwd) = (
                    self.settings.config.default_profile.clone(),
                    self.active_cwd(),
                );
                return self.begin(Pending::NewTab(profile, cwd));
            }
            Msg::ProfileMenu => {
                self.profile_menu = !self.profile_menu;
                self.picker.clear();
                if self.profile_menu {
                    return iced::widget::operation::focus(iced::widget::Id::new("picker"));
                }
            }
            Msg::PickerInput(t) => {
                self.picker = t;
                self.picker_sel = 0;
            }
            Msg::SidebarToggle => self.sidebar_pinned = !self.sidebar_pinned,
            Msg::SidebarHover(on) => self.sidebar_hover = on,
            Msg::HotkeyKey(key, mods) => {
                let id = self.settings_page.as_mut().and_then(|p| p.capturing.take());
                if let Some(id) = id {
                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
                        return Task::none();
                    }
                    if let Some(spec) = term_ui::keymap::chord_spec(&key, mods) {
                        return self.update(Msg::Settings(settings_ui::Msg::HotkeySet(id, spec)));
                    }
                    // Only modifiers so far: keep listening.
                    if let Some(p) = self.settings_page.as_mut() {
                        p.capturing = Some(id);
                    }
                }
            }
            Msg::SidebarPointer(p) => {
                if p.x > SIDEBAR_W || p.y < TAB_BAR {
                    self.sidebar_hover = false;
                }
            }
            Msg::SidebarFilter(t) => self.sidebar_filter = t,
            Msg::SidebarNew => {
                self.open_settings();
                self.sidebar_hover = false;
                if let Some(p) = &mut self.settings_page {
                    p.section = settings_ui::Section::Profiles;
                    p.profile_form = Some(crate::profile_form::ProfileForm::new("ssh"));
                }
            }
            Msg::SidebarEdit(name) => {
                self.open_settings();
                self.sidebar_hover = false;
                if let Some(p) = &mut self.settings_page {
                    p.section = settings_ui::Section::Profiles;
                    if let Some(profile) = self.settings.config.profiles.get(&name) {
                        p.profile_form = Some(crate::profile_form::ProfileForm::from_profile(
                            &name, profile,
                        ));
                    }
                }
            }
            Msg::PickerMove(d) => {
                let n = self.picker_order().len();
                if n > 0 {
                    self.picker_sel = (self.picker_sel as i32 + d).rem_euclid(n as i32) as usize;
                }
            }
            Msg::PickerClearRecent => {
                self.recent.clear();
                self.save_recent();
            }
            Msg::PickerSubmit => {
                let query = self.picker.trim().to_string();
                let order = self.picker_order();
                if let Some(name) = order.get(self.picker_sel).or(order.first()) {
                    return self.update(Msg::NewTabProfile(name.clone()));
                }
                if let Some(profile) = profile_from_address(&query) {
                    self.settings.config.profiles.insert(query.clone(), profile);
                    self.save_config();
                    return self.update(Msg::NewTabProfile(query));
                }
            }
            Msg::NewTabProfile(name) => {
                self.profile_menu = false;
                self.recent.retain(|r| r != &name);
                self.recent.insert(0, name.clone());
                self.recent.truncate(5);
                self.save_recent();
                return self.begin(Pending::NewTab(name, None));
            }
            Msg::DividerPress(i) => {
                if let Some(tab) = self.workspace.active_tab()
                    && let Some(d) = tab.root.dividers(self.area(), GAP).into_iter().nth(i)
                {
                    self.divider_drag = Some(DividerDrag {
                        path: d.path,
                        split: d.split,
                        area: d.area,
                    });
                }
            }
            Msg::PointerMoved(p) => self.on_pointer(p),
            Msg::PointerReleased => {
                if self.divider_drag.take().is_some() {
                    self.save();
                }
                self.tab_drag = None;
            }
            Msg::SearchInput(q) => {
                if let Some(s) = &mut self.search {
                    s.query = q;
                }
                self.run_search(true);
            }
            Msg::SearchNext => self.step_search(1),
            Msg::SearchPrev => self.step_search(-1),
            Msg::SearchCase => {
                if let Some(s) = &mut self.search {
                    s.case_sensitive = !s.case_sensitive;
                }
                self.run_search(true);
            }
            Msg::SearchWord => {
                if let Some(s) = &mut self.search {
                    s.whole_word = !s.whole_word;
                }
                self.run_search(true);
            }
            Msg::SearchRegex => {
                if let Some(s) = &mut self.search {
                    s.regex = !s.regex;
                }
                self.run_search(true);
            }
            Msg::SearchClose => self.search = None,
            Msg::Escape => {
                self.danger = None;
                self.speaker.stop();
                self.welcome = None;
                // One press closes what is on top, and nothing else.
                if let Some(m) = self.pending_mcp.take() {
                    let _ = m.reply.send(Err("the person declined".to_string()));
                } else {
                    let closed = std::mem::take(&mut self.chat.focused)
                        || self.server_agent.take().is_some()
                        || self.quick_form.take().is_some()
                        || self.everywhere.take().is_some()
                        || self.library.take().is_some()
                        || self.pending_close.take().is_some()
                        || self.pending_paste.take().is_some()
                        || self.unlock.take().is_some()
                        || self.ai_follow.take().is_some()
                        || self.ai_detail.take().is_some()
                        || self.quick_menu.take().is_some()
                        || self
                            .workspace
                            .active_pane()
                            .is_some_and(|p| self.ports.remove(&p).is_some());
                    if !closed {
                        self.palette = None;
                        self.search = None;
                        self.rename = None;
                        self.ask_ai = None;
                        self.ai_answer = None;
                        self.cancel_zsend();
                        self.profile_menu = false;
                        self.tab_menu = None;
                    }
                }
            }
            Msg::ConfigChanged => self.reload(),
            Msg::DismissNotice => {
                self.notice = None;
                self.problems.clear();
            }
            Msg::Autosave => {
                self.save();
                self.expire_notice();
                let minutes = self.settings.config.vault.autolock_minutes;
                if self.vault.is_some()
                    && minutes > 0
                    && self.vault_used.elapsed() >= Duration::from_secs(u64::from(minutes) * 60)
                {
                    // Dropping the vault wipes its secrets from memory.
                    self.vault = None;
                    self.notice = Some(
                        crate::i18n::tr("The vault was locked after a period of no use.").into(),
                    );
                }
            }
            Msg::CloseRequested => return self.quit(),
        }
        Task::none()
    }

    fn config_text(&self) -> String {
        self.paths
            .as_ref()
            .and_then(|p| term_config::read_private(&p.config()).ok().flatten())
            .unwrap_or_else(|| term_config::DEFAULT_CONFIG.to_string())
    }

    fn open_settings(&mut self) {
        if self.settings_page.is_none() {
            self.settings_page = Some(settings_ui::State::new(&self.config_text()));
        }
        // The colour scheme page opens on the side in use.
        let light = match self.settings.config.appearance.theme_mode.as_str() {
            "light" => true,
            "dark" => false,
            _ => self.settings.system_light,
        };
        if let Some(page) = &mut self.settings_page {
            page.scheme_light_tab = light;
        }
        self.settings_active = true;
        self.search = None;
        self.profile_menu = false;
    }

    /// The buttons of the welcome card.
    fn on_welcome(&mut self, act: crate::welcome::Act) -> Task<Msg> {
        use crate::welcome::Act;
        match act {
            Act::Done => self.welcome = None,
            Act::Scheme(name) => {
                self.settings.config.appearance.scheme = name;
                self.save_config();
            }
            Act::SetUpAi => {
                self.welcome = None;
                self.open_settings();
                if let Some(page) = &mut self.settings_page {
                    page.section = settings_ui::Section::Agents;
                }
            }
            Act::Import => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    |path| Msg::Welcome(Act::Imported(path)),
                );
            }
            Act::Imported(Some(path)) => {
                let text = self.import_from(&path);
                if let Some(w) = &mut self.welcome {
                    *w = text;
                }
            }
            Act::Imported(None) => {}
        }
        Task::none()
    }

    /// Adds the servers of a file from another program, and says how it went.
    fn import_from(&mut self, path: &std::path::Path) -> String {
        let done = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                term_config::import_file(&path.to_string_lossy(), &bytes).map_err(|e| e.to_string())
            });
        match done {
            Ok(imported) => self.add_imported(&imported),
            Err(why) => crate::i18n::trf("Cannot import: {}", &[&why]),
        }
    }

    fn add_imported(&mut self, imported: &term_config::Imported) -> String {
        let (profiles, keys) = imported.merge_into(&mut self.settings.config);
        self.save_config();
        let mut text = crate::i18n::trf(
            "Imported profiles: {}, shortcuts: {}.",
            &[&profiles.to_string(), &keys.to_string()],
        );
        // The first few of what was left out; the rest are counted.
        for note in imported.notes.iter().take(4) {
            text.push('\n');
            text.push_str(note);
        }
        if imported.notes.len() > 4 {
            text.push_str(&format!("\n+{}", imported.notes.len() - 4));
        }
        text
    }

    /// The buttons that look for a newer version and install it.
    fn on_update_message(&mut self, m: &settings_ui::Msg) -> Option<Task<Msg>> {
        match m {
            settings_ui::Msg::CheckUpdates => {
                self.update_state = settings_ui::Update::Checking;
                Some(check_for_update(false))
            }
            settings_ui::Msg::ImportServers => Some(Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_file()
                        .await
                        .map(|f| f.path().to_path_buf())
                },
                Msg::ImportPicked,
            )),
            settings_ui::Msg::ImportCloud(name) => {
                let cloud = term_config::Cloud::ALL
                    .into_iter()
                    .find(|c| c.name() == *name)?;
                self.notice = Some(crate::i18n::trf("Asking {} for its machines...", &[name]));
                Some(Task::perform(list_cloud(cloud), Msg::CloudListed))
            }
            settings_ui::Msg::SyncNow(send) => {
                self.sync_settings(*send);
                Some(Task::none())
            }
            settings_ui::Msg::InstallUpdate => {
                let settings_ui::Update::Available(found) = self.update_state.clone() else {
                    return Some(Task::none());
                };
                self.update_state = settings_ui::Update::Installing;
                let guard = crate::executor::must_finish();
                Some(Task::perform(
                    blocking(move || {
                        let _guard = guard;
                        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                        term_update::install(&found, &exe).map_err(|e| e.to_string())?;
                        Ok(found.version)
                    }),
                    Msg::UpdateInstalled,
                ))
            }
            _ => None,
        }
    }

    fn on_settings(&mut self, m: settings_ui::Msg) {
        use settings_ui::Msg as S;
        let Some(page) = &mut self.settings_page else {
            return;
        };
        match &m {
            S::ResetSection => {
                let mut config = self.settings.config.clone();
                if settings_ui::reset_section(&mut config, page.section) {
                    self.settings.config = config;
                    self.save_config();
                }
                return;
            }
            S::Search(t) => {
                page.search = t.clone();
                return;
            }
            S::SchemeFilter(t) => {
                page.scheme_filter = t.clone();
                return;
            }
            S::SchemeTab(light) => {
                page.scheme_light_tab = *light;
                return;
            }
            // Fall through to be saved, with the page turned to the side that was chosen.
            S::ThemeMode(mode) => {
                page.scheme_light_tab = match mode.as_str() {
                    "light" => true,
                    "dark" => false,
                    _ => self.settings.system_light,
                };
            }
            S::ProfileFilter(t) => {
                page.profile_filter = t.clone();
                return;
            }
            S::GroupName(t) => {
                page.group_name = t.clone();
                return;
            }
            S::GroupAdd => {
                let name = page.group_name.trim().to_string();
                page.group_name.clear();
                let cfg = &mut self.settings.config;
                let known = cfg.groups.contains(&name)
                    || cfg
                        .profiles
                        .values()
                        .any(|p| p.group.as_deref() == Some(name.as_str()));
                if !name.is_empty() && !known {
                    cfg.groups.push(name);
                    self.save_config();
                }
                return;
            }
            S::ProfileNewIn(group, kind) => {
                let mut form = crate::profile_form::ProfileForm::new(kind);
                form.group = group.clone();
                page.profile_form = Some(form);
                return;
            }
            S::OpenUrl(url) => {
                if url.starts_with("https://github.com/OleksiiShcherbyna/tessarum") {
                    open_url(url);
                }
                return;
            }
            S::HotkeyCapture(id) => {
                page.capturing = id.clone();
                return;
            }
            S::Open(s) => {
                page.search.clear();
                page.section = *s;
                return;
            }
            S::Section(s) => {
                page.search.clear();
                page.section = *s;
                if *s == settings_ui::Section::ConfigFile {
                    let text = self.config_text();
                    if let Some(page) = &mut self.settings_page {
                        page.raw = iced::widget::text_editor::Content::with_text(&text);
                        page.raw_error = None;
                    }
                }
                return;
            }
            S::Edit(action) => {
                page.raw.perform(action.clone());
                return;
            }
            S::ReloadRaw => {
                let text = self.config_text();
                if let Some(page) = &mut self.settings_page {
                    page.raw = iced::widget::text_editor::Content::with_text(&text);
                    page.raw_error = None;
                }
                return;
            }
            S::ProfileNew(kind) => {
                page.profile_form = Some(crate::profile_form::ProfileForm::new(kind));
                return;
            }
            S::ProfileEdit(name) => {
                if let Some(p) = self.settings.config.profiles.get(name) {
                    page.profile_form =
                        Some(crate::profile_form::ProfileForm::from_profile(name, p));
                }
                return;
            }
            S::ProfileField(key, v) => {
                if let Some(f) = &mut page.profile_form {
                    *f.field_mut(*key) = v.clone();
                    f.error = None;
                }
                return;
            }
            S::ProfileTab(advanced) => {
                if let Some(f) = &mut page.profile_form {
                    f.advanced = *advanced;
                }
                return;
            }
            S::ProfilePersist(on) => {
                if let Some(f) = &mut page.profile_form {
                    f.persist = *on;
                }
                return;
            }
            S::ProfileAgent(on) => {
                if let Some(f) = &mut page.profile_form {
                    f.agent = *on;
                }
                return;
            }
            S::Feature("read_aloud", false) => self.speaker.stop(),
            S::ProfileProduction(on) => {
                if let Some(f) = &mut page.profile_form {
                    f.production = *on;
                }
                return;
            }
            S::ProfileX11(on) => {
                if let Some(f) = &mut page.profile_form {
                    f.x11 = *on;
                }
                return;
            }
            S::ProfileCancel => {
                page.profile_form = None;
                return;
            }
            S::ProfileSave => {
                let Some(form) = page.profile_form.clone() else {
                    return;
                };
                let taken: Vec<String> = self
                    .settings
                    .config
                    .profiles
                    .keys()
                    .chain(self.settings.ssh_hosts.keys())
                    .cloned()
                    .collect();
                match form.build(&taken) {
                    Err(e) => {
                        if let Some(f) = &mut page.profile_form {
                            f.error = Some(e);
                        }
                    }
                    Ok((name, profile)) => {
                        page.profile_form = None;
                        let cfg = &mut self.settings.config;
                        if let Some(old) = &form.original
                            && *old != name
                        {
                            cfg.profiles.remove(old);
                            if cfg.default_profile == *old {
                                cfg.default_profile = name.clone();
                            }
                        }
                        cfg.profiles.insert(name, profile);
                        self.save_config();
                    }
                }
                return;
            }
            S::ProfileDelete => {
                let original = page.profile_form.as_ref().and_then(|f| f.original.clone());
                page.profile_form = None;
                if let Some(name) = original {
                    if self.settings.config.default_profile == name {
                        self.notice = Some(
                            crate::i18n::tr(
                                "The default profile cannot be deleted. Pick another default first.",
                            )
                            .to_string(),
                        );
                    } else {
                        self.settings.config.profiles.remove(&name);
                        self.save_config();
                    }
                }
                return;
            }
            S::WsName(t) => {
                page.ws_name = t.clone();
                return;
            }
            S::WsSave => {
                let name = page.ws_name.trim().to_string();
                let result = match &self.paths {
                    Some(paths) if !name.is_empty() => {
                        let cwds: BTreeMap<PaneId, PathBuf> = self
                            .panes
                            .iter()
                            .filter_map(|(id, p)| Some((*id, p.session.cwd()?)))
                            .collect();
                        let profiles: BTreeMap<PaneId, String> = self
                            .panes
                            .iter()
                            .map(|(id, p)| (*id, p.profile.clone()))
                            .collect();
                        Saved::capture(&self.workspace, &cwds, &profiles).save_named(paths, &name)
                    }
                    Some(_) => Err(crate::i18n::tr("Give the layout a name.").to_string()),
                    None => Err(crate::i18n::tr("There is no config folder.").to_string()),
                };
                page.ws_error = result.clone().err();
                if result.is_ok() {
                    page.ws_name.clear();
                }
                return;
            }
            S::WsDelete(name) => {
                if let Some(paths) = &self.paths {
                    page.ws_error = Saved::delete_named(paths, name).err();
                }
                return;
            }
            S::WsOpen(name) => {
                let loaded = match &self.paths {
                    Some(paths) => Saved::load_named(paths, name),
                    None => Err(crate::i18n::tr("There is no config folder.").to_string()),
                };
                match loaded {
                    Ok(saved) => {
                        page.ws_error = None;
                        self.panes.clear();
                        self.sftp.clear();
                        self.ports.clear();
                        self.dirty.clear();
                        self.maximized = None;
                        self.restore(&saved);
                        self.settings_active = false;
                        self.save();
                    }
                    Err(e) => page.ws_error = Some(e),
                }
                return;
            }
            S::QcName(t) => {
                page.qc_name = t.clone();
                return;
            }
            S::QcCommand(t) => {
                page.qc_command = t.clone();
                return;
            }
            S::QcEnter(b) => {
                page.qc_enter = *b;
                return;
            }
            S::QcPick(c) => {
                page.qc_group = c.id.clone();
                return;
            }
            S::QcOpen(id) => {
                page.qc_open = if page.qc_open == *id {
                    String::new()
                } else {
                    id.clone()
                };
                page.qc_renaming = None;
                return;
            }
            S::QcEdit(q) => {
                page.qc_name = q.name.clone();
                page.qc_command = q.command.clone();
                page.qc_enter = q.enter;
                page.qc_group = q.group.clone();
                page.qc_editing = Some(q.clone());
                page.qc_error = None;
                return;
            }
            S::QcCancel => {
                page.forget_command();
                return;
            }
            S::QcAdd => {
                let q = term_config::QuickCommand {
                    name: page.qc_name.trim().to_string(),
                    command: page.qc_command.trim().to_string(),
                    enter: page.qc_enter,
                    group: page.qc_group.clone(),
                };
                let problem = if q.name.is_empty() || q.command.is_empty() {
                    Some(crate::i18n::tr("Give it a name and a command.").to_string())
                } else if q.command.contains(['\n', '\r']) {
                    Some(crate::i18n::tr("A command is one line.").to_string())
                } else {
                    None
                };
                page.qc_error = problem.clone();
                if problem.is_none() {
                    let old = page.qc_editing.clone();
                    page.forget_command();
                    crate::quick::save_command(&mut self.settings.config, old.as_ref(), q);
                    self.save_config();
                }
                return;
            }
            S::QcDelete(q) => {
                if page.qc_editing.as_ref() == Some(q) {
                    page.forget_command();
                }
                crate::quick::delete_command(&mut self.settings.config, q);
                self.save_config();
                return;
            }
            S::QcCatName(t) => {
                page.qc_cat_name = t.clone();
                return;
            }
            S::QcCatAdd => {
                if crate::quick::add_category(&mut self.settings.config, &page.qc_cat_name) {
                    page.qc_cat_name.clear();
                    page.qc_cat_error = None;
                    self.save_config();
                } else {
                    page.qc_cat_error =
                        Some(crate::i18n::tr("Give it a name that is not in use.").to_string());
                }
                return;
            }
            S::QcCatRename(id) => {
                let title = crate::quick::title(&self.settings.config, id);
                page.qc_renaming = Some((id.clone(), title));
                return;
            }
            S::QcCatRenameText(t) => {
                if let Some((_, name)) = &mut page.qc_renaming {
                    *name = t.clone();
                }
                return;
            }
            S::QcCatRenameDone => {
                if let Some((id, name)) = page.qc_renaming.clone() {
                    if crate::quick::rename_category(&mut self.settings.config, &id, &name) {
                        page.qc_renaming = None;
                        page.qc_cat_error = None;
                        self.save_config();
                    } else {
                        page.qc_cat_error =
                            Some(crate::i18n::tr("Give it a name that is not in use.").to_string());
                    }
                }
                return;
            }
            S::QcCatDelete(id) => {
                page.qc_renaming = None;
                if page.qc_group == *id {
                    page.qc_group.clear();
                }
                crate::quick::delete_category(&mut self.settings.config, id);
                self.save_config();
                return;
            }
            S::QcCatRestore(id) => {
                crate::quick::restore_category(&mut self.settings.config, id);
                self.save_config();
                return;
            }
            S::HighlightPattern(t) => {
                page.hl_pattern = t.clone();
                return;
            }
            S::HighlightColor(t) => {
                page.hl_color = t.clone();
                return;
            }
            S::HighlightBold(b) => {
                page.hl_bold = *b;
                return;
            }
            S::HighlightAdd => {
                let rule = term_config::HighlightRule {
                    pattern: page.hl_pattern.trim().to_string(),
                    color: page.hl_color.trim().to_string(),
                    bold: page.hl_bold,
                };
                let problem = if rule.pattern.is_empty() {
                    Some("The pattern is empty.".to_string())
                } else if term_config::parse_hex_color(&rule.color).is_none() {
                    Some("The colour must look like #ff5555.".to_string())
                } else {
                    regex::Regex::new(&rule.pattern)
                        .err()
                        .map(|e| e.to_string())
                };
                page.hl_error = problem.clone();
                if problem.is_none() {
                    page.hl_pattern.clear();
                    self.settings.config.highlight.push(rule);
                    self.save_config();
                }
                return;
            }
            S::ShowDefaults => {
                if let Some(page) = &mut self.settings_page {
                    page.raw =
                        iced::widget::text_editor::Content::with_text(term_config::DEFAULT_CONFIG);
                    page.raw_error = None;
                }
                return;
            }
            S::RevealConfig => {
                if let Some(p) = &self.paths {
                    reveal_in_file_manager(&p.config());
                }
                return;
            }
            S::SaveRaw => {
                let text = page.raw.text();
                let schemes = self.scheme_names();
                let names: Vec<&str> = schemes.iter().map(String::as_str).collect();
                let result = term_config::Config::parse(&text, "config.toml", &names)
                    .map_err(|e| e.to_string())
                    .and_then(|_| match self.paths.clone() {
                        Some(p) => term_config::write_private(&p.config(), &text)
                            .map_err(|e| e.to_string()),
                        None => Err("no config folder is available".to_string()),
                    });
                let ok = result.is_ok();
                if let Some(page) = &mut self.settings_page {
                    page.raw_error = result.err();
                }
                if ok {
                    self.reload();
                }
                return;
            }
            _ => {}
        }
        let mut config = self.settings.config.clone();
        if settings_ui::change(&mut config, &m) {
            if self.settings.config.vault.use_keychain
                && !config.vault.use_keychain
                && let Some(path) = self.paths.as_ref().map(Paths::vault)
            {
                term_vault::PassphraseStore::forget(&term_vault::Keychain::for_vault(&path));
            }
            self.settings.config = config;
            self.save_config();
        }
    }

    fn scheme_names(&self) -> Vec<String> {
        self.settings
            .schemes
            .iter()
            .map(|s| s.name.clone())
            .collect()
    }

    /// Writes the current config to disk and applies it.
    fn save_config(&mut self) {
        let Some(paths) = self.paths.clone() else {
            return;
        };
        match self.settings.config.to_toml() {
            Ok(text) => {
                if self.settings.config.features.backups {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs());
                    if let Err(e) = term_config::backup(&paths.config(), now, 20) {
                        tracing::warn!(%e, "cannot back up the settings");
                    }
                }
                if let Err(e) = term_config::write_private(&paths.config(), &text) {
                    self.notice = Some(crate::i18n::trf(
                        "Cannot save settings: {}",
                        &[&e.to_string()],
                    ));
                    return;
                }
                self.reload();
            }
            Err(e) => {
                self.notice = Some(crate::i18n::trf(
                    "Cannot save settings: {}",
                    &[&e.to_string()],
                ))
            }
        }
    }

    fn reload(&mut self) {
        if let Some(paths) = self.paths.clone() {
            let mut loaded = load(&paths, Some(&self.settings));
            loaded.settings.ssh_hosts = term_config::read_ssh_hosts();
            self.apply_settings(loaded);
        }
    }

    fn sftp_client(&self, pane: PaneId) -> Option<Arc<term_sftp::SftpClient>> {
        self.sftp.get(&pane)?.client.clone()
    }

    /// What the model is told about the computer the pane is on: this one, or for SSH the
    /// server's system, asked from the server itself.
    fn machine_of(&self, pane: PaneId) -> impl Future<Output = String> + Send + 'static {
        let ssh = self.ssh_transport(pane);
        let remote = self
            .panes
            .get(&pane)
            .is_some_and(|p| matches!(p.kind.as_str(), "ssh" | "mosh" | "telnet" | "serial"));
        async move {
            let unknown = "a remote machine of unknown system";
            let Some(t) = ssh else {
                return if remote {
                    unknown.to_string()
                } else {
                    std::env::consts::OS.to_string()
                };
            };
            let answer = blocking(move || {
                t.as_any()
                    .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                    .ok_or_else(String::new)?
                    .exec(SERVER_SYSTEM)
            })
            .await;
            match answer.ok().map(|a| server_system(&a)) {
                Some(Some(system)) => format!("{system} (a server over SSH)"),
                _ => unknown.to_string(),
            }
        }
    }

    fn ssh_transport(&self, pane: PaneId) -> Option<Arc<dyn term_api::Transport>> {
        let t = self.panes.get(&pane)?.session.transport();
        t.as_any()?.downcast_ref::<term_ssh::SshTransport>()?;
        Some(t)
    }

    fn on_ports(&mut self, pane: PaneId, m: ports_panel::Msg) -> Task<Msg> {
        match m {
            ports_panel::Msg::Close => {
                self.ports.remove(&pane);
            }
            ports_panel::Msg::Edit(field, value) => {
                if let Some(p) = self.ports.get_mut(&pane) {
                    p.edit(field, value);
                }
            }
            ports_panel::Msg::Kind(kind) => {
                if let Some(p) = self.ports.get_mut(&pane) {
                    p.kind = kind;
                    p.error = None;
                }
            }
            ports_panel::Msg::Remove(i) => {
                if let Some(t) = self.ssh_transport(pane)
                    && let Some(ssh) = t
                        .as_any()
                        .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                {
                    let _ = ssh.remove_forward(i);
                }
            }
            ports_panel::Msg::Add => {
                let Some(panel) = self.ports.get_mut(&pane) else {
                    return Task::none();
                };
                let forward = match panel.forward() {
                    Ok(f) => f,
                    Err(e) => {
                        panel.error = Some(e);
                        return Task::none();
                    }
                };
                let Some(transport) = self.ssh_transport(pane) else {
                    return Task::none();
                };
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            transport
                                .as_any()
                                .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                                .ok_or_else(|| "this connection cannot forward ports".to_string())?
                                .add_forward(forward)
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    move |r| Msg::PortsDone(pane, r),
                );
            }
        }
        Task::none()
    }

    fn sftp_toggle(&mut self, pane: PaneId) -> Task<Msg> {
        if self.sftp.remove(&pane).is_some() {
            return Task::none();
        }
        let Some(p) = self.panes.get(&pane) else {
            return Task::none();
        };
        let transport = p.session.transport();
        self.sftp.insert(pane, sftp_panel::Panel::connecting());
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || -> Result<_, String> {
                    let ssh = transport
                        .as_any()
                        .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                        .ok_or("this connection has no file service")?;
                    let stream = ssh.sftp_stream()?;
                    let client = term_sftp::SftpClient::start(stream).map_err(|e| e.to_string())?;
                    let path = client.resolve(".").map_err(|e| e.to_string())?;
                    let entries = client.list(&path).map_err(|e| e.to_string())?;
                    Ok((SftpHandle(Arc::new(client)), path, entries))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpReady(pane, r),
        )
    }

    fn sftp_list(&self, pane: PaneId, path: String) -> Task<Msg> {
        let Some(client) = self.sftp_client(pane) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let target = client.resolve(&path).map_err(|e| e.to_string())?;
                    let entries = client.list(&target).map_err(|e| e.to_string())?;
                    Ok::<_, String>((target, entries))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| match r {
                Ok((path, entries)) => Msg::SftpListed(pane, path, Ok(entries)),
                Err(e) => Msg::SftpListed(pane, String::new(), Err(e)),
            },
        )
    }

    /// Runs a transfer on a worker thread; while another one runs it waits its turn.
    fn sftp_job<F>(&mut self, pane: PaneId, label: String, job: F) -> Task<Msg>
    where
        F: FnOnce(Arc<term_sftp::SftpClient>, Arc<term_sftp::Progress>) -> Result<String, String>
            + Send
            + 'static,
    {
        if let Some(panel) = self.sftp.get_mut(&pane) {
            panel.queue.push_back((label, Box::new(job)));
        }
        self.sftp_next(pane)
    }

    /// Starts the first waiting transfer, unless one is running.
    fn sftp_next(&mut self, pane: PaneId) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let Some(client) = panel.client.clone() else {
            return Task::none();
        };
        if panel.transfer.is_some() {
            return Task::none();
        }
        let Some((label, job)) = panel.queue.pop_front() else {
            return Task::none();
        };
        let progress = term_sftp::Progress::new();
        panel.transfer = Some(sftp_panel::Transfer {
            label,
            progress: Arc::clone(&progress),
            meter: Default::default(),
        });
        panel.message = None;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job(client, progress))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpDone(pane, r),
        )
    }

    /// A quick change on the server (delete, rename, new folder): it does not wait for the
    /// transfers.
    fn sftp_change_job<F>(&mut self, pane: PaneId, label: String, job: F) -> Task<Msg>
    where
        F: FnOnce(Arc<term_sftp::SftpClient>) -> Result<String, String> + Send + 'static,
    {
        let Some(client) = self.sftp_client(pane) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job(client))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpChanged(pane, label.clone(), r),
        )
    }

    fn sftp_upload(&mut self, local: PathBuf) -> Task<Msg> {
        let Some(pane) = self.workspace.active_pane() else {
            return Task::none();
        };
        let Some(panel) = self.sftp.get(&pane) else {
            return Task::none();
        };
        let Some(name) = local
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            return Task::none();
        };
        let remote = panel.remote(&name);
        if local.is_dir() {
            return self.sftp_job(
                pane,
                crate::i18n::trf("Uploading {}", &[&name]),
                move |client, progress| {
                    client
                        .upload_tree(&local, &remote, &progress)
                        .map(|n| {
                            crate::i18n::trf(
                                "Uploaded {} ({})",
                                &[&name, &term_sftp::human_size(n)],
                            )
                        })
                        .map_err(|e| e.to_string())
                },
            );
        }
        if !local.is_file() {
            if let Some(p) = self.sftp.get_mut(&pane) {
                p.message = Some(crate::i18n::trf(
                    "`{}` is neither a file nor a folder",
                    &[&name],
                ));
            }
            return Task::none();
        }
        self.sftp_job(
            pane,
            crate::i18n::trf("Uploading {}", &[&name]),
            move |client, progress| {
                client
                    .upload(&local, &remote, &progress)
                    .map(|n| {
                        crate::i18n::trf("Uploaded {} ({})", &[&name, &term_sftp::human_size(n)])
                    })
                    .map_err(|e| e.to_string())
            },
        )
    }

    fn on_sftp(&mut self, pane: PaneId, m: sftp_panel::Msg) -> Task<Msg> {
        use sftp_panel::Msg as P;
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        match m {
            P::Close => {
                self.sftp.remove(&pane);
            }
            P::Open(name) => {
                let path = panel.remote(&name);
                return self.sftp_list(pane, path);
            }
            P::Up => {
                let path = term_sftp::parent(&panel.path);
                return self.sftp_list(pane, path);
            }
            P::Refresh => {
                let path = panel.path.clone();
                return self.sftp_list(pane, path);
            }
            P::AskDelete(name) => panel.confirm_delete = Some(name),
            P::CancelDelete => panel.confirm_delete = None,
            P::ConfirmDelete(name) => {
                panel.confirm_delete = None;
                let is_dir = panel.entries.iter().any(|e| e.name == name && e.is_dir);
                let remote = panel.remote(&name);
                return self.sftp_change_job(
                    pane,
                    crate::i18n::trf("Deleting {}", &[&name]),
                    move |client| {
                        client
                            .remove(&remote, is_dir)
                            .map(|()| crate::i18n::trf("Deleted {}", &[&name]))
                            .map_err(|e| e.to_string())
                    },
                );
            }
            P::Edit(name) => return self.sftp_edit_start(pane, name),
            P::Change(name, field) => {
                let value = match field {
                    sftp_panel::Field::Name => name.clone(),
                    sftp_panel::Field::Mode => panel
                        .entries
                        .iter()
                        .find(|e| e.name == name)
                        .and_then(|e| e.mode)
                        .map(|m| format!("{:o}", m & 0o7777))
                        .unwrap_or_default(),
                };
                panel.change = Some(sftp_panel::Change { name, field, value });
                return iced::widget::operation::focus(sftp_panel::CHANGE_INPUT);
            }
            P::ChangeInput(value) => {
                if let Some(change) = panel.change.as_mut() {
                    change.value = value;
                }
            }
            P::ChangeCancel => panel.change = None,
            P::ChangeSubmit => return self.sftp_change(pane),
            P::DropQueue => panel.queue.clear(),
            P::NewFolderInput(t) => panel.new_folder = t,
            P::NewFolderToggle => panel.new_folder_open = !panel.new_folder_open,
            P::FilterToggle => {
                panel.filter_open = !panel.filter_open;
                if !panel.filter_open {
                    panel.filter.clear();
                }
            }
            P::FilterInput(t) => panel.filter = t,
            P::NewFolder => {
                let name = std::mem::take(&mut panel.new_folder);
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                if term_sftp::safe_name(&name).is_err() {
                    panel.message = Some(crate::i18n::trf(
                        "`{}` is not a valid folder name",
                        &[&name],
                    ));
                    return Task::none();
                }
                let remote = panel.remote(&name);
                return self.sftp_change_job(
                    pane,
                    crate::i18n::trf("Creating {}", &[&name]),
                    move |client| {
                        client
                            .mkdir(&remote)
                            .map(|()| crate::i18n::trf("Created {}", &[&name]))
                            .map_err(|e| e.to_string())
                    },
                );
            }
            P::Save(name) => {
                let dir = dirs::download_dir().or_else(dirs::home_dir);
                let shown = name.clone();
                return Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new().set_file_name(shown);
                        if let Some(d) = dir {
                            dialog = dialog.set_directory(d);
                        }
                        dialog.save_file().await.map(|f| f.path().to_path_buf())
                    },
                    move |dest| Msg::SftpSavePicked(pane, name.clone(), dest),
                );
            }
            P::PickFiles => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_files()
                            .await
                            .map(|v| v.into_iter().map(|f| f.path().to_path_buf()).collect())
                            .unwrap_or_default()
                    },
                    move |paths| Msg::SftpUploadPicked(pane, paths),
                );
            }
            P::PickFolder => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|f| vec![f.path().to_path_buf()])
                            .unwrap_or_default()
                    },
                    move |paths| Msg::SftpUploadPicked(pane, paths),
                );
            }
            P::Download(name) => {
                let Some(dir) = dirs::download_dir().or_else(dirs::home_dir) else {
                    panel.message = Some(crate::i18n::tr("No Downloads folder found").into());
                    return Task::none();
                };
                if let Err(e) = term_sftp::safe_name(&name) {
                    panel.message = Some(e.to_string());
                    return Task::none();
                }
                let remote = panel.remote(&name);
                let dest = sftp_panel::unique_path(&dir, &name);
                if panel.entries.iter().any(|e| e.name == name && e.is_dir) {
                    return self.sftp_job(
                        pane,
                        crate::i18n::trf("Downloading {}", &[&name]),
                        move |client, progress| {
                            client
                                .download_tree(&remote, &dest, &progress)
                                .map(|n| {
                                    crate::i18n::trf(
                                        "Saved {} ({})",
                                        &[&dest.display().to_string(), &term_sftp::human_size(n)],
                                    )
                                })
                                .map_err(|e| e.to_string())
                        },
                    );
                }
                return self.sftp_job(
                    pane,
                    crate::i18n::trf("Downloading {}", &[&name]),
                    move |client, progress| {
                        client
                            .download(&remote, &dest, &progress)
                            .map(|n| {
                                crate::i18n::trf(
                                    "Saved {} ({})",
                                    &[&dest.display().to_string(), &term_sftp::human_size(n)],
                                )
                            })
                            .map_err(|e| e.to_string())
                    },
                );
            }
        }
        Task::none()
    }

    /// Says how a transfer or a change ended and lists the folder again.
    fn sftp_ended(
        &mut self,
        pane: PaneId,
        label: String,
        result: Result<String, String>,
    ) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let ok = result.is_ok();
        let text = result.unwrap_or_else(|why| why);
        panel.message = Some(text.clone());
        panel.outcome = Some(sftp_panel::Outcome {
            label,
            ok,
            text,
            at: std::time::Instant::now(),
        });
        let mut tasks = Vec::new();
        if ok {
            let path = panel.path.clone();
            tasks.push(self.sftp_list(pane, path));
        }
        // The card goes away by itself: wake the window once it has expired.
        let wait = sftp_panel::outcome_lifetime(ok) + std::time::Duration::from_millis(100);
        tasks.push(Task::perform(
            async move { tokio::time::sleep(wait).await },
            |()| Msg::Tick,
        ));
        Task::batch(tasks)
    }

    /// Renames an item or gives it other permissions, as the box under it says.
    fn sftp_change(&mut self, pane: PaneId) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let Some(change) = panel.change.take() else {
            return Task::none();
        };
        let old = change.name;
        let value = change.value.trim().to_string();
        let remote = panel.remote(&old);
        match change.field {
            sftp_panel::Field::Name => {
                if value == old {
                    return Task::none();
                }
                if term_sftp::safe_name(&value).is_err() {
                    panel.message = Some(crate::i18n::trf("`{}` is not a valid name", &[&value]));
                    return Task::none();
                }
                let to = panel.remote(&value);
                let label = crate::i18n::trf("Renaming {}", &[&old]);
                self.sftp_change_job(pane, label, move |client| {
                    client
                        .rename(&remote, &to)
                        .map(|()| crate::i18n::trf("Renamed to {}", &[&value]))
                        .map_err(|e| e.to_string())
                })
            }
            sftp_panel::Field::Mode => {
                let Some(mode) = crate::sftp_edit::parse_mode(&value) else {
                    panel.message = Some(crate::i18n::trf(
                        "`{}` is not permissions: write three or four digits, like 644",
                        &[&value],
                    ));
                    return Task::none();
                };
                let label = crate::i18n::trf("Changing permissions of {}", &[&old]);
                self.sftp_change_job(pane, label, move |client| {
                    client
                        .chmod(&remote, mode)
                        .map(|()| crate::i18n::trf("Permissions of {} are now {}", &[&old, &value]))
                        .map_err(|e| e.to_string())
                })
            }
        }
    }

    /// Fetches a copy of a file to edit on this computer.
    fn sftp_edit_start(&mut self, pane: PaneId, name: String) -> Task<Msg> {
        let root = self.paths.as_ref().map(|p| p.root().to_path_buf());
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let remote = panel.remote(&name);
        // Already open: show the editor again, do not replace what was typed.
        if let Some(open) = panel.editing.iter().find(|f| f.remote == remote) {
            let editor = self.settings.config.sftp_editor.as_deref();
            if let Err(why) = crate::sftp_edit::open(&open.local, editor) {
                panel.message = Some(why);
            }
            return Task::none();
        }
        let too_big = panel
            .entries
            .iter()
            .any(|e| e.name == name && e.size > crate::sftp_edit::MAX_BYTES);
        if too_big {
            panel.message = Some(crate::i18n::tr("Too large to edit: download it instead").into());
            return Task::none();
        }
        let (Some(client), Some(root)) = (panel.client.clone(), root) else {
            return Task::none();
        };
        if let Err(e) = term_sftp::safe_name(&name) {
            panel.message = Some(e.to_string());
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || -> Result<EditCopy, String> {
                    let local = crate::sftp_edit::private_folder(&root)
                        .map_err(|e| e.to_string())?
                        .join(&name);
                    let stamp = client.stamp(&remote).map_err(|e| e.to_string())?;
                    let progress = term_sftp::Progress::new();
                    client
                        .download(&remote, &local, &progress)
                        .map_err(|e| e.to_string())?;
                    Ok((remote, local, stamp))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpEditReady(pane, r),
        )
    }

    fn sftp_edit_ready(&mut self, pane: PaneId, result: Result<EditCopy, String>) -> Task<Msg> {
        let editor = self.settings.config.sftp_editor.clone();
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let (remote, local, stamp) = match result {
            Ok(copy) => copy,
            Err(why) => {
                panel.message = Some(why);
                return Task::none();
            }
        };
        let Some(sent) = crate::sftp_edit::changed(&local) else {
            return Task::none();
        };
        if let Err(why) = crate::sftp_edit::open(&local, editor.as_deref()) {
            panel.message = Some(why);
            return Task::none();
        }
        panel.message = Some(crate::i18n::trf(
            "Editing {}: each save is sent while this panel is open",
            &[&remote],
        ));
        let alive = Arc::new(());
        let watch = sftp_edit_watch(pane, remote.clone(), local.clone(), sent, &alive);
        panel.editing.push(crate::sftp_edit::Edited {
            remote,
            local,
            on_server: stamp,
            sent,
            alive,
        });
        watch
    }

    /// Sends a saved copy back, unless the file on the server changed since it was read.
    fn sftp_edit_send(
        &mut self,
        pane: PaneId,
        remote: String,
        at: std::time::SystemTime,
    ) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let Some(client) = panel.client.clone() else {
            return Task::none();
        };
        let Some(file) = panel.editing.iter_mut().find(|f| f.remote == remote) else {
            return Task::none();
        };
        file.sent = at;
        let (local, expected) = (file.local.clone(), file.on_server);
        let watch = sftp_edit_watch(pane, remote.clone(), local.clone(), at, &file.alive);
        let guard = crate::executor::must_finish();
        let send = Task::perform(
            {
                let remote = remote.clone();
                async move {
                    tokio::task::spawn_blocking(move || {
                        let _guard = guard;
                        let found = client.stamp(&remote).map_err(|e| e.to_string())?;
                        if found != expected {
                            return Err(crate::i18n::tr(
                                "not sent: the file on the server was changed by someone else. Your copy stays on this computer",
                            )
                            .to_string());
                        }
                        client
                            .overwrite(&local, &remote)
                            .map_err(|e| e.to_string())?;
                        client.stamp(&remote).map_err(|e| e.to_string())
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                }
            },
            move |r| Msg::SftpEditSent(pane, remote.clone(), r),
        );
        Task::batch([send, watch])
    }

    fn sftp_edit_sent(
        &mut self,
        pane: PaneId,
        remote: String,
        result: Result<crate::sftp_edit::Stamp, String>,
    ) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let ok = result.is_ok();
        let text = match result {
            Ok(stamp) => {
                if let Some(file) = panel.editing.iter_mut().find(|f| f.remote == remote) {
                    file.on_server = stamp;
                }
                crate::i18n::trf("Saved {} on the server", &[&remote])
            }
            Err(why) => {
                // Unsent: the copy must survive the panel.
                if let Some(file) = panel.editing.iter_mut().find(|f| f.remote == remote) {
                    file.sent = std::time::SystemTime::UNIX_EPOCH;
                }
                format!("{remote}: {why}")
            }
        };
        panel.message = Some(text.clone());
        panel.outcome = Some(sftp_panel::Outcome {
            label: crate::i18n::trf("Editing {}", &[&remote]),
            ok,
            text,
            at: std::time::Instant::now(),
        });
        let path = panel.path.clone();
        let wait = sftp_panel::outcome_lifetime(ok) + std::time::Duration::from_millis(100);
        Task::batch([
            self.sftp_list(pane, path),
            Task::perform(tokio::time::sleep(wait), |()| Msg::Tick),
        ])
    }

    /// What the Plugins and SSH pages list.
    /// Who would answer Explain, Fix and Ask AI as things are now, in words. The same order as
    /// when a question is sent: a key in the vault, a key in the environment, a signed-in
    /// program.
    fn answers_now(&self) -> String {
        let chosen = &self.settings.config.ask_ai.provider;
        let wanted = || {
            crate::ai_ask::PROVIDERS
                .iter()
                .filter(move |id| chosen == "auto" || chosen == **id)
        };
        let in_vault = wanted().find(|id| {
            self.vault
                .as_ref()
                .is_some_and(|v| v.get(&term_config::ai_vault_entry(id)).is_some())
        });
        let in_env = || {
            wanted().find(|id| {
                term_config::provider(id)
                    .is_some_and(|p| std::env::var(p.key_env).is_ok_and(|k| !k.trim().is_empty()))
            })
        };
        if let Some(id) = in_vault.or_else(in_env) {
            return crate::i18n::trf("Now answering: {}, with your API key.", &[id]);
        }
        let signed_in = crate::ai_ask::Cli::for_provider(chosen)
            .iter()
            .find_map(|c| Some((*c, cli_program(*c, &self.settings.agents)?)));
        match signed_in {
            Some((cli, program)) => {
                let name = match cli {
                    crate::ai_ask::Cli::Claude => "Claude Code (Claude)",
                    crate::ai_ask::Cli::Codex => "Codex (ChatGPT)",
                };
                crate::i18n::trf(
                    "Now answering: {}, through its own sign-in. Program: {}",
                    &[name, &program.display().to_string()],
                )
            }
            None => crate::i18n::tr(
                "Nobody can answer yet: no API key, and no claude or codex program was found.",
            )
            .to_string(),
        }
    }

    fn settings_extras(&self) -> settings_ui::Extras {
        settings_ui::Extras {
            chat_models: crate::chat::Backend::from_id(&self.settings.config.ai_chat.provider)
                .filter(|_| {
                    self.settings_page
                        .as_ref()
                        .is_some_and(|p| p.section == settings_ui::Section::Plugins)
                })
                .map(|b| self.chat.models(b))
                .unwrap_or_default(),
            answers: match &self.settings_page {
                Some(p) if p.section == settings_ui::Section::Agents => self.answers_now(),
                _ => String::new(),
            },
            update: self.update_state.clone(),
            narrow: self.window.width - self.dock() - self.chat_dock() < settings_ui::NARROW_WINDOW,
            schemes: self
                .settings
                .schemes
                .iter()
                .map(|s| settings_ui::SchemeSwatch {
                    name: s.name.clone(),
                    fg: rgb(s.foreground),
                    bg: rgb(s.background),
                    ansi: s.ansi.map(rgb),
                })
                .collect(),
            workspaces: match (&self.paths, &self.settings_page) {
                (Some(paths), Some(p)) if p.section == settings_ui::Section::Workspaces => {
                    Saved::list_named(paths)
                }
                _ => Vec::new(),
            },
            plugins: self
                .plugins
                .iter()
                .map(|p| {
                    let m = p.manifest();
                    (
                        m.name.clone(),
                        m.version.clone(),
                        m.permissions.clone(),
                        p.granted().iter().map(|s| s.to_string()).collect(),
                    )
                })
                .collect(),
            ssh_hosts: self.settings.ssh_hosts.keys().cloned().collect(),
            agents: self
                .settings
                .agents
                .iter()
                .map(|a| {
                    (
                        a.id.clone(),
                        a.name.clone(),
                        a.installed,
                        a.providers.clone(),
                    )
                })
                .collect(),
            ssh_profiles: self
                .settings
                .config
                .profiles
                .iter()
                .filter(|(_, p)| p.kind == "ssh")
                .map(|(n, _)| n.clone())
                .collect(),
        }
    }

    fn load_plugins(&mut self) {
        let Some(paths) = &self.paths else { return };
        let rights = self.settings.config.plugins.clone();
        let (plugins, problems) = term_plugin::load_all(&paths.plugins_dir(), |id| {
            rights.get(id).map(|r| r.allow.clone()).unwrap_or_default()
        });
        self.plugins = plugins;
        self.problems.extend(problems);
    }

    fn palette_items(&self) -> Vec<palette::Item> {
        let mut items = Vec::new();
        for (id, cmd) in Command::all() {
            if matches!(
                cmd,
                Command::SelectTab(_)
                    | Command::FocusPane(_)
                    | Command::ScrollPage(_)
                    | Command::Palette
            ) {
                continue;
            }
            items.push(palette::Item {
                title: crate::i18n::tr(cmd.title()).to_string(),
                hint: id.to_string(),
                action: palette::Action::Builtin(cmd),
            });
        }
        for (name, p) in self.settings.all_profiles() {
            if let Some(a) = self.agent_of(name) {
                items.push(palette::Item {
                    title: crate::i18n::trf("Agent: {}", &[&a.name]),
                    hint: format!("agent.{}", a.id),
                    action: palette::Action::Profile(name.clone()),
                });
                continue;
            }
            items.push(palette::Item {
                title: format!("{}: {name}", crate::i18n::tr("New tab")),
                hint: p.kind.clone(),
                action: palette::Action::Profile(name.clone()),
            });
        }
        let on_ssh = self.workspace.active_pane().is_some_and(|id| {
            self.ssh_transport(id)
                .is_some_and(|_| !self.panes[&id].ended)
        });
        if on_ssh {
            for a in &self.settings.agents {
                items.push(palette::Item {
                    title: crate::i18n::trf("Agent here (this server): {}", &[&a.name]),
                    hint: format!("agent.here.{}", a.id),
                    action: palette::Action::AgentHere(a.id.clone()),
                });
            }
        }
        // In a project under git, an agent can have a copy of its own.
        if self.project_folder().is_some() {
            for a in &self.settings.agents {
                items.push(palette::Item {
                    title: crate::i18n::trf("Agent in its own copy of the project: {}", &[&a.name]),
                    hint: format!("agent.copy.{}", a.id),
                    action: palette::Action::AgentCopy(a.id.clone()),
                });
            }
        }
        for (tab, label) in self.agent_tabs() {
            items.push(palette::Item {
                title: crate::i18n::trf("Send selection to {}", &[&label]),
                hint: "agent.send".into(),
                action: palette::Action::ToAgent(tab),
            });
        }
        items.push(palette::Item {
            title: crate::i18n::tr("Find in all tabs").to_string(),
            hint: "find.all".into(),
            action: palette::Action::FindEverywhere,
        });
        items.push(palette::Item {
            title: crate::i18n::tr("Ask AI for a command").to_string(),
            hint: "ai.ask".into(),
            action: palette::Action::AskAi,
        });
        items.push(palette::Item {
            title: crate::i18n::tr("Welcome screen").to_string(),
            hint: "app.welcome".into(),
            action: palette::Action::Welcome,
        });
        items.push(palette::Item {
            title: crate::i18n::tr("Server: what is wrong here?").to_string(),
            hint: "server.check".into(),
            action: palette::Action::ServerCheck,
        });
        items.push(palette::Item {
            title: crate::i18n::tr("Server: agent that does a task step by step").to_string(),
            hint: "server.agent".into(),
            action: palette::Action::ServerAgent,
        });
        // The command itself is the hint, so typing part of it finds it too.
        for (i, q) in crate::quick::all(&self.settings.config).iter().enumerate() {
            items.push(palette::Item {
                title: format!("{}: {}", crate::i18n::tr("Run"), q.name),
                hint: q.command.clone(),
                action: palette::Action::Quick(i),
            });
        }
        if self.settings.config.features.read_aloud {
            items.push(palette::Item {
                title: crate::i18n::tr("Read the selection aloud").to_string(),
                hint: "speech.read".into(),
                action: palette::Action::ReadAloud,
            });
            items.push(palette::Item {
                title: crate::i18n::tr("Stop reading").to_string(),
                hint: "speech.stop".into(),
                action: palette::Action::StopReading,
            });
        }
        items.push(palette::Item {
            title: crate::i18n::tr("AI: explain what is on the screen").to_string(),
            hint: "ai.explain".into(),
            action: palette::Action::AiExplain,
        });
        items.push(palette::Item {
            title: crate::i18n::tr("AI: fix the problem on the screen").to_string(),
            hint: "ai.fix".into(),
            action: palette::Action::AiFix,
        });
        items.push(palette::Item {
            title: crate::i18n::tr("Ask AI a question").to_string(),
            hint: "ai.question".into(),
            action: palette::Action::AskAiQuestion,
        });
        for (i, plugin) in self.plugins.iter().enumerate() {
            for c in plugin.commands() {
                items.push(palette::Item {
                    title: format!("{}: {}", plugin.manifest().name, c.title),
                    hint: format!("plugin.{}.{}", plugin.manifest().id, c.id),
                    action: palette::Action::Plugin {
                        plugin: i,
                        command: c.id.clone(),
                    },
                });
            }
        }
        items
    }

    fn run_palette(&mut self, choice: Option<usize>) -> Task<Msg> {
        let Some(p) = self.palette.take() else {
            return Task::none();
        };
        let shown = palette::filter(&p.items, &p.query);
        let pick = choice.unwrap_or(p.selected);
        let Some(item) = shown.get(pick).and_then(|i| p.items.get(*i)) else {
            return Task::none();
        };
        let pane = self.workspace.active_pane();
        match item.action.clone() {
            palette::Action::Builtin(cmd) => match pane {
                Some(pane) => self.command(pane, cmd),
                None => Task::none(),
            },
            palette::Action::GoTo(pane) => {
                if let Some(tab) = self
                    .workspace
                    .tabs()
                    .iter()
                    .position(|t| t.root.panes().contains(&pane))
                {
                    self.workspace.activate(tab);
                    self.workspace.focus_pane(pane);
                    self.agent_stopped.remove(&pane);
                    self.settings_active = false;
                    self.maximized = None;
                }
                Task::none()
            }
            // Left on the line to be looked at: running it is the person's Enter.
            palette::Action::Recall(command) => {
                if let Some(p) = pane.and_then(|id| self.panes.get(&id))
                    && let Err(e) = p.session.write(command.as_bytes())
                {
                    self.notice = Some(e.to_string());
                }
                Task::none()
            }
            palette::Action::Profile(name) => self.begin(Pending::NewTab(name, None)),
            palette::Action::AgentCopy(id) => {
                let profile = self
                    .settings
                    .agents
                    .iter()
                    .find(|a| a.id == id)
                    .map(term_config::Agent::profile_name);
                match (self.project_folder(), profile) {
                    (Some(dir), Some(profile)) => Task::perform(
                        blocking(move || crate::worktree::make(&dir, &id)),
                        move |made| Msg::CopyMade(profile.clone(), made),
                    ),
                    _ => Task::none(),
                }
            }
            palette::Action::AgentHere(id) => {
                if let Some(pane) = pane {
                    self.agent_here(pane, &id);
                }
                Task::none()
            }
            palette::Action::ToAgent(agent) => {
                self.send_to_agent(agent);
                Task::none()
            }
            palette::Action::FindEverywhere => self.open_everywhere(),
            palette::Action::AskAi => self.open_ask(false),
            palette::Action::AskAiQuestion => self.open_ask(true),
            palette::Action::Welcome => {
                self.welcome = Some(String::new());
                Task::none()
            }
            palette::Action::ServerAgent => match self.workspace.active_pane() {
                Some(pane) => self.update(Msg::ServerAgentOpen(pane)),
                None => Task::none(),
            },
            palette::Action::ServerCheck => match self.workspace.active_pane() {
                Some(pane) => self.update(Msg::ServerCheck(pane)),
                None => Task::none(),
            },
            palette::Action::Quick(i) => match self.workspace.active_pane() {
                Some(pane) => self.update(Msg::QuickRun(pane, i)),
                None => Task::none(),
            },
            palette::Action::ReadAloud => match self.workspace.active_pane() {
                Some(pane) => self.update(Msg::ReadAloud(pane)),
                None => Task::none(),
            },
            palette::Action::StopReading => {
                self.speaker.stop();
                Task::none()
            }
            palette::Action::AiExplain => match self.workspace.active_pane() {
                Some(pane) => self.update(Msg::AiScreen(pane, false)),
                None => Task::none(),
            },
            palette::Action::AiFix => match self.workspace.active_pane() {
                Some(pane) => self.update(Msg::AiScreen(pane, true)),
                None => Task::none(),
            },
            palette::Action::Plugin { plugin, command } => {
                self.run_plugin(plugin, &command);
                Task::none()
            }
        }
    }

    /// Opens the box of "Ask AI" for the active pane.
    fn open_ask(&mut self, question: bool) -> Task<Msg> {
        if let Some(pane) = self.workspace.active_pane() {
            self.ask_ai = Some(AskAi {
                ticket: 0,
                pane,
                text: String::new(),
                busy: false,
                question,
                screen: None,
            });
            return iced::widget::operation::focus(iced::widget::Id::new("ask-ai"));
        }
        Task::none()
    }

    /// Starts an agent inside the SSH session of `pane`. A stored API key never goes to the
    /// server: the agent there gets a throw-away token and an address that leads back through
    /// the connection to a gate on this computer, which adds the real key to each request.
    fn agent_here(&mut self, pane: PaneId, id: &str) {
        let Some(agent) = self.settings.agents.iter().find(|a| a.id == id).cloned() else {
            return;
        };
        let Some(transport) = self.ssh_transport(pane) else {
            self.notice = Some(crate::i18n::tr("This pane is not an SSH session.").into());
            return;
        };
        let Some(ssh) = transport
            .as_any()
            .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
        else {
            return;
        };
        self.vault_used = std::time::Instant::now();
        let mut env: Vec<(String, String)> = Vec::new();
        let mut problem = None;
        for pid in &agent.providers {
            let Some(provider) = term_config::provider(pid) else {
                continue;
            };
            let Some(secret) = self
                .vault
                .as_ref()
                .and_then(|v| v.get(&term_config::ai_vault_entry(pid)))
                .map(str::to_string)
            else {
                continue;
            };
            let (port, token) = match self.agent_tunnels.get(&(pane, pid.clone())) {
                Some(t) => t.clone(),
                None => {
                    let Ok(token) = term_aigate::new_token() else {
                        problem = Some("no randomness".to_string());
                        break;
                    };
                    let gate = term_aigate::Gate::new(
                        token.clone(),
                        secret,
                        match provider.header {
                            term_config::KeyHeader::XApiKey => term_aigate::KeyHeader::XApiKey,
                            term_config::KeyHeader::Bearer => term_aigate::KeyHeader::Bearer,
                            term_config::KeyHeader::XGoogApiKey => {
                                term_aigate::KeyHeader::XGoogApiKey
                            }
                        },
                        term_aigate::Upstream::Tls {
                            host: provider.upstream_host.to_string(),
                            port: 443,
                        },
                    );
                    match ssh.add_tunnel(Arc::new(GateTunnel(Arc::new(gate)))) {
                        Ok(port) => {
                            self.agent_tunnels
                                .insert((pane, pid.clone()), (port, token.clone()));
                            (port, token)
                        }
                        Err(e) => {
                            problem = Some(e);
                            break;
                        }
                    }
                }
            };
            env.push((provider.key_env.to_string(), token));
            env.push((
                provider.base_env.to_string(),
                format!("http://127.0.0.1:{port}{}", provider.base_path),
            ));
        }
        if let Some(e) = problem {
            self.notice = Some(crate::i18n::trf(
                "Cannot give the agent a key through the connection: {}",
                &[&e],
            ));
            return;
        }
        if env.is_empty() && !agent.providers.is_empty() && self.vault.is_none() {
            self.notice = Some(
                crate::i18n::tr(
                    "Vault is locked: the agent starts without an API key (a subscription login still works).",
                )
                .into(),
            );
        }
        let mut line = term_config::launch_line(&agent.program, &agent.args, &env).into_bytes();
        line.push(b'\r');
        self.send(pane, &line);
    }

    /// Open agent tabs as (pane, tab name), in tab order.
    fn agent_tabs(&self) -> Vec<(PaneId, String)> {
        self.workspace
            .tabs()
            .iter()
            .flat_map(|t| {
                t.root.panes().into_iter().filter_map(move |id| {
                    let p = self.panes.get(&id)?;
                    self.agent_of(&p.profile)?;
                    Some((id, t.shown_title().to_string()))
                })
            })
            .collect()
    }

    /// Pastes what is selected in the active pane into the agent's pane (without Enter, so you
    /// can add your question) and switches to the agent's tab.
    fn send_to_agent(&mut self, agent: PaneId) {
        let text = self
            .workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
            .and_then(|p| {
                let (a, b) = p.selection?.ordered();
                p.session.text_in_range(a, b).ok()
            })
            .filter(|t| !t.trim().is_empty());
        let Some(text) = text else {
            self.notice = Some(crate::i18n::tr("Select some text first.").into());
            return;
        };
        if !self.panes.contains_key(&agent) {
            return;
        }
        self.paste(agent, &text);
        if let Some(i) = self
            .workspace
            .tabs()
            .iter()
            .position(|t| t.root.panes().contains(&agent))
        {
            self.settings_active = false;
            self.workspace.activate(i);
        }
    }

    fn run_plugin(&mut self, plugin: usize, command: &str) {
        let Some(p) = self.plugins.get_mut(plugin) else {
            return;
        };
        let name = p.manifest().name.clone();
        match p.invoke(command) {
            Ok(effects) => {
                for e in effects {
                    match e {
                        term_plugin::Effect::SendText(t) => {
                            if let Some(pane) = self.workspace.active_pane() {
                                self.send(pane, t.as_bytes());
                            }
                        }
                        term_plugin::Effect::Notify(m) => {
                            self.notice = Some(format!("{name}: {m}"))
                        }
                        term_plugin::Effect::Log(l) => tracing::info!(plugin = %name, "{l}"),
                    }
                }
            }
            Err(e) => self.notice = Some(e.to_string()),
        }
    }

    /// Closes the tabs at these indexes (highest first so the others keep their places).
    fn close_tabs(&mut self, indexes: &[usize]) -> Task<Msg> {
        if self.settings.config.features.confirm_close && !indexes.is_empty() {
            let tabs = self.workspace.tabs();
            self.pending_close = Some(Closing::Tabs(
                indexes
                    .iter()
                    .filter_map(|&i| tabs.get(i).map(|t| t.id))
                    .collect(),
            ));
            return Task::none();
        }
        self.close_tabs_now(indexes)
    }

    fn close_tabs_now(&mut self, indexes: &[usize]) -> Task<Msg> {
        let mut sorted = indexes.to_vec();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        for i in sorted {
            if i >= self.workspace.tabs().len() {
                continue;
            }
            self.remember_tab(i);
            for pane in self.workspace.close_tab(i) {
                self.forget_pane(pane);
            }
        }
        // The menu and the name box point at a tab by its place, which has changed.
        self.tab_menu = None;
        self.rename = None;
        self.search = None;
        if self.workspace.tabs().is_empty() {
            return self.quit();
        }
        self.sync_title();
        self.save();
        Task::none()
    }

    /// Keeps the pane's connection as a profile of its own: the profile it was opened from, with
    /// the folder it is in now.
    fn save_as_profile(&mut self, pane: PaneId) {
        let Some(p) = self.panes.get(&pane) else {
            return;
        };
        let Some(mut profile) = self.settings.profile(&p.profile).cloned() else {
            return;
        };
        if profile.kind == "local"
            && let Some(dir) = p.session.cwd()
        {
            profile.cwd = Some(dir.to_string_lossy().into_owned());
        }
        let base = p
            .profile
            .trim_end_matches(term_config::SSH_CONFIG_SUFFIX)
            .to_string();
        let mut name = format!("{base} (saved)");
        let mut n = 2;
        while self.settings.config.profiles.contains_key(&name) {
            name = format!("{base} (saved {n})");
            n += 1;
        }
        self.settings.config.profiles.insert(name.clone(), profile);
        self.save_config();
        self.notice = Some(crate::i18n::trf("Saved as the profile `{}`.", &[&name]));
    }

    fn tab_action(&mut self, i: usize, action: TabAction) -> Task<Msg> {
        let count = self.workspace.tabs().len();
        let Some(pane) = self.workspace.tabs().get(i).map(|t| t.active) else {
            return Task::none();
        };
        match action {
            TabAction::NewWithProfile => {
                self.profile_menu = true;
                self.picker.clear();
                return iced::widget::operation::focus(iced::widget::Id::new("picker"));
            }
            TabAction::SaveAsProfile => self.save_as_profile(pane),
            TabAction::Export => return self.command(pane, Command::ExportOutput),
            TabAction::Broadcast => return self.command(pane, Command::Broadcast),
            TabAction::Close => return self.close_tabs(&[i]),
            TabAction::CloseOthers => {
                return self.close_tabs(&(0..count).filter(|k| *k != i).collect::<Vec<_>>());
            }
            TabAction::CloseRight => return self.close_tabs(&((i + 1)..count).collect::<Vec<_>>()),
            TabAction::CloseLeft => return self.close_tabs(&(0..i).collect::<Vec<_>>()),
            TabAction::TogglePin => self.workspace.toggle_pin(i),
            TabAction::Color(c) => self.workspace.set_tab_color(i, c),
            TabAction::Duplicate => {
                let profile = self.panes.get(&pane).map_or_else(
                    || self.settings.config.default_profile.clone(),
                    |p| p.profile.clone(),
                );
                let cwd = self.panes.get(&pane).and_then(|p| p.session.cwd());
                return self.begin(Pending::NewTab(profile, cwd));
            }
            TabAction::NewWindow => {
                let profile = self.panes.get(&pane).map(|p| p.profile.clone());
                let cwd = self.panes.get(&pane).and_then(|p| p.session.cwd());
                open_window(profile.as_deref(), cwd.as_deref());
            }
            TabAction::NewTerminal => {
                let profile = self.settings.config.default_profile.clone();
                return self.begin(Pending::NewTab(profile, None));
            }
            TabAction::OpenSftp => {
                self.settings_active = false;
                self.workspace.activate(i);
                return self.sftp_toggle(pane);
            }
            TabAction::CopyPath => {
                if let Some(path) = self.panes.get(&pane).and_then(|p| p.session.cwd()) {
                    return clipboard::write(path.display().to_string());
                }
                self.notice = Some(crate::i18n::tr("This tab does not know its folder.").into());
            }
            TabAction::Rename | TabAction::SplitColumns | TabAction::SplitRows => {
                self.settings_active = false;
                self.workspace.activate(i);
                let cmd = match action {
                    TabAction::Rename => Command::RenameTab,
                    TabAction::SplitColumns => Command::SplitColumns,
                    _ => Command::SplitRows,
                };
                return self.command(pane, cmd);
            }
        }
        self.save();
        Task::none()
    }

    fn profile_needs_vault(&self, profile: &str) -> bool {
        self.settings.profile(profile).is_some_and(|p| {
            [&p.vault_password, &p.vault_passphrase]
                .into_iter()
                .flatten()
                // A password manager's entry is not in our vault.
                .any(|e| crate::password_manager::reference(e).is_none())
        })
    }

    fn vault_exists(&self) -> bool {
        self.paths.as_ref().is_some_and(|p| p.vault().exists())
    }

    /// Does the action now, or first asks for the vault passphrase when the profile uses the vault
    /// and the vault is locked.
    fn begin(&mut self, action: Pending) -> Task<Msg> {
        let profile = match &action {
            Pending::NewTab(p, _) => Some(p.clone()),
            Pending::Split(_) => Some(self.active_profile()),
            Pending::Reconnect(pane) => self.panes.get(pane).map(|p| p.profile.clone()),
            Pending::Ai { .. } => None,
        };
        let mut locked = self.vault.is_none() && self.vault_exists();
        if locked
            && self.settings.config.vault.use_keychain
            && profile
                .as_deref()
                .is_some_and(|p| self.profile_needs_vault(p))
            && let Some(path) = self.paths.as_ref().map(Paths::vault)
            && let Some(v) =
                term_vault::open_with_store(&path, &term_vault::Keychain::for_vault(&path))
        {
            self.vault = Some(v);
            self.vault_used = std::time::Instant::now();
            locked = false;
        }
        if locked && profile.is_some_and(|p| self.profile_needs_vault(&p)) {
            self.unlock = Some(Unlock {
                pass: Zeroizing::new(String::new()),
                error: None,
                then: Some(action),
            });
            return iced::widget::operation::focus(iced::widget::Id::new("unlock"));
        }
        self.run_pending(action);
        Task::none()
    }

    fn run_pending(&mut self, action: Pending) {
        match action {
            Pending::NewTab(profile, cwd) => self.new_tab(&profile, cwd),
            Pending::Split(s) => self.split(s),
            Pending::Ai { .. } => {}
            Pending::Reconnect(pane) => {
                if let Some(profile) = self.panes.get(&pane).map(|p| p.profile.clone())
                    && let Err(e) = self.spawn_pane(pane, &profile, None)
                {
                    self.notice = Some(crate::i18n::trf(
                        "Cannot reconnect `{}`: {}",
                        &[&profile, &e.to_string()],
                    ));
                }
            }
        }
        self.save();
    }

    fn try_unlock(&mut self) -> Task<Msg> {
        let Some(u) = &mut self.unlock else {
            return Task::none();
        };
        let Some(path) = self.paths.as_ref().map(Paths::vault) else {
            self.unlock = None;
            return Task::none();
        };
        match term_vault::Vault::open(&path, &u.pass) {
            Ok(v) => {
                self.vault = Some(v);
                self.vault_used = std::time::Instant::now();
                if self.settings.config.vault.use_keychain
                    && let Err(e) = term_vault::PassphraseStore::save(
                        &term_vault::Keychain::for_vault(&path),
                        &u.pass,
                    )
                {
                    self.notice = Some(e.to_string());
                }
                if let Some(u) = self.unlock.take()
                    && let Some(action) = u.then
                {
                    if let Pending::Ai {
                        pane,
                        text,
                        question,
                        screen,
                    } = action
                    {
                        return self.ask_about(pane, text, question, screen);
                    }
                    self.run_pending(action);
                }
            }
            Err(e) => {
                u.error = Some(e.to_string());
                *u.pass = String::new();
            }
        }
        Task::none()
    }

    fn vault_info(&self) -> settings_ui::VaultInfo {
        match &self.vault {
            Some(v) => settings_ui::VaultInfo::Open(
                v.names()
                    .into_iter()
                    .map(|n| {
                        let kind = match v.kind(n) {
                            Some(term_vault::Kind::Password) => "password",
                            Some(term_vault::Kind::Passphrase) => "passphrase",
                            _ => "note",
                        };
                        (n.to_string(), kind.to_string())
                    })
                    .collect(),
            ),
            None if self.vault_exists() => settings_ui::VaultInfo::Locked,
            None => settings_ui::VaultInfo::Missing,
        }
    }

    /// Handles the AI agents page: opening an agent, saving and removing API keys.
    fn on_agent_message(&mut self, m: &settings_ui::Msg) -> Option<Task<Msg>> {
        use settings_ui::Msg as S;
        match m {
            S::AgentOpen(id) => {
                let profile = format!("{}{id}", term_config::AGENT_PROFILE_PREFIX);
                self.settings_active = false;
                Some(self.begin(Pending::NewTab(profile, None)))
            }
            S::AiKeyInput(provider, text) => {
                let page = self.settings_page.as_mut()?;
                page.ai_keys
                    .insert(provider.clone(), Zeroizing::new(text.clone()));
                Some(Task::none())
            }
            S::AiKeySave(provider) => {
                self.vault_used = std::time::Instant::now();
                let page = self.settings_page.as_mut()?;
                page.vault.error = None;
                let key = page.ai_keys.remove(provider)?;
                let key = key.trim();
                if key.is_empty() {
                    return Some(Task::none());
                }
                if let Some(v) = &mut self.vault
                    && let Err(e) = v.set(
                        &term_config::ai_vault_entry(provider),
                        term_vault::Kind::Password,
                        key,
                    )
                {
                    page.vault.error = Some(e.to_string());
                }
                Some(Task::none())
            }
            S::AiKeyRemove(provider) => {
                self.vault_used = std::time::Instant::now();
                if let Some(v) = &mut self.vault {
                    let err = v.remove(&term_config::ai_vault_entry(provider)).err();
                    if let (Some(e), Some(page)) = (err, self.settings_page.as_mut()) {
                        page.vault.error = Some(e.to_string());
                    }
                }
                Some(Task::none())
            }
            _ => None,
        }
    }

    /// Handles the Vault page. Returns true when the message was one of its own.
    fn on_vault_message(&mut self, m: &settings_ui::Msg) -> Option<Task<Msg>> {
        use settings_ui::Msg as S;
        self.vault_used = std::time::Instant::now();
        let page = self.settings_page.as_mut()?;
        let f = &mut page.vault;
        match m {
            S::VaultFirst(t) => *f.first = t.clone(),
            S::VaultSecond(t) => *f.second = t.clone(),
            S::VaultName(t) => f.name = t.clone(),
            S::VaultKind(t) => f.kind = t.clone(),
            S::VaultValue(t) => *f.value = t.clone(),
            S::VaultCreate => {
                f.error = None;
                if f.first.len() < 8 {
                    f.error = Some(crate::i18n::tr("Use at least 8 characters.").into());
                } else if *f.first != *f.second {
                    f.error = Some(crate::i18n::tr("The two passphrases differ.").into());
                } else if let Some(path) = self.paths.as_ref().map(Paths::vault) {
                    match term_vault::Vault::create(&path, &f.first, term_vault::KdfCost::STRONG) {
                        Ok(v) => {
                            self.vault = Some(v);
                            *f.first = String::new();
                            *f.second = String::new();
                        }
                        Err(e) => f.error = Some(e.to_string()),
                    }
                }
            }
            S::VaultUnlock => {
                self.unlock = Some(Unlock {
                    pass: Zeroizing::new(String::new()),
                    error: None,
                    then: None,
                });
                return Some(iced::widget::operation::focus(iced::widget::Id::new(
                    "unlock",
                )));
            }
            S::VaultLock => {
                self.vault = None;
            }
            S::VaultAdd => {
                f.error = None;
                let name = f.name.trim().to_string();
                let kind = match f.kind.as_str() {
                    "passphrase" => term_vault::Kind::Passphrase,
                    "note" => term_vault::Kind::Note,
                    _ => term_vault::Kind::Password,
                };
                if name.is_empty() || f.value.is_empty() {
                    f.error = Some(crate::i18n::tr("Give the entry a name and a secret.").into());
                } else if let Some(v) = &mut self.vault {
                    match v.set(&name, kind, &f.value) {
                        Ok(()) => {
                            f.name.clear();
                            *f.value = String::new();
                        }
                        Err(e) => f.error = Some(e.to_string()),
                    }
                }
            }
            S::VaultFile(t) => f.file = t.clone(),
            S::VaultFilePass(t) => *f.file_pass = t.clone(),
            S::VaultExport | S::VaultImport => {
                f.error = None;
                f.info = None;
                let file = expand_home(f.file.trim());
                if f.file.trim().is_empty() || f.file_pass.is_empty() {
                    f.error = Some(crate::i18n::tr("Give a file and a passphrase for it.").into());
                } else if let Some(v) = &mut self.vault {
                    let done = if matches!(m, S::VaultExport) {
                        v.export_to(&file, &f.file_pass)
                            .map(|()| "Exported.".to_string())
                    } else {
                        v.import_from(&file, &f.file_pass).map(|(a, s)| {
                            format!("Imported {a} entries, kept {s} you already had.")
                        })
                    };
                    match done {
                        Ok(msg) => {
                            f.info = Some(msg);
                            *f.file_pass = String::new();
                        }
                        Err(e) => f.error = Some(e.to_string()),
                    }
                }
            }
            S::VaultDelete(name) => {
                if let Some(v) = &mut self.vault
                    && let Err(e) = v.remove(name)
                {
                    f.error = Some(e.to_string());
                }
            }
            _ => return None,
        }
        Some(Task::none())
    }

    /// Notes tab `index` so that it can be reopened.
    fn remember_tab(&mut self, index: usize) {
        let Some(tab) = self.workspace.tabs().get(index) else {
            return;
        };
        let pane = tab.active;
        let Some(p) = self.panes.get(&pane) else {
            return;
        };
        let entry = ClosedTab {
            profile: p.profile.clone(),
            cwd: p.session.cwd(),
            name: tab.custom_title.clone(),
            pinned: tab.pinned,
            color: tab.color.clone(),
        };
        self.closed.push(entry);
        if self.closed.len() > 20 {
            self.closed.remove(0);
        }
    }

    fn reopen_tab(&mut self) {
        let Some(c) = self.closed.pop() else { return };
        self.new_tab(&c.profile, c.cwd);
        let i = self.workspace.active_index();
        self.workspace.rename_tab(i, c.name);
        self.workspace.set_tab_color(i, c.color);
        if c.pinned {
            self.workspace.toggle_pin(i);
        }
    }

    fn quit(&mut self) -> Task<Msg> {
        self.save();
        iced::exit()
    }

    fn sync_title(&mut self) {
        // Looking at a tab answers its bell.
        if let Some(t) = self.workspace.active_tab() {
            for p in t.root.panes() {
                self.alerts.remove(&p);
                self.agent_stopped.remove(&p);
            }
        }
        self.title = self
            .workspace
            .active_tab()
            .map(|t| t.shown_title().to_string())
            .filter(|t| self.settings.profile(t).is_none())
            .unwrap_or_else(|| "Tessarum".into());
    }

    /// Writes everything the pane holds (history and screen) to a private text file.
    fn export_output(&self, pane: PaneId) -> Result<PathBuf, String> {
        let p = self.panes.get(&pane).ok_or("no such pane")?;
        let paths = self.paths.as_ref().ok_or("no config folder")?;
        let snap = &p.snapshot;
        let text = p
            .session
            .text_in_range(
                (-(snap.history as i32), 0),
                (snap.rows as i32 - 1, snap.cols),
            )
            .map_err(|e| e.to_string())?;
        let mut out = String::with_capacity(text.len());
        for line in text.lines() {
            out.push_str(line.trim_end());
            out.push('\n');
        }
        let out = out.trim_end().to_string() + "\n";
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let name: String = p
            .profile
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let path = paths
            .root()
            .join("exports")
            .join(format!("{name}-{stamp}.txt"));
        term_config::write_private(&path, &out).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// Types a saved command into the pane, unless the pane is gone.
    fn run_quick(&mut self, pane: PaneId, command: &str, enter: bool) {
        if !self.panes.contains_key(&pane) {
            return;
        }
        let mut bytes = command.as_bytes().to_vec();
        if enter {
            bytes.push(b'\r');
        }
        if !self.held_back(pane, &bytes) {
            self.send(pane, &bytes);
        }
    }

    fn paste(&mut self, pane: PaneId, text: &str) {
        // A setting turned on long ago looks like a broken paste: say that it was applied.
        if self.settings.config.terminal.paste_newlines_as_spaces && text.trim().contains('\n') {
            self.notice = Some(
                crate::i18n::tr(
                    "Pasted on one line: line breaks become spaces (Settings, Terminal).",
                )
                .to_string(),
            );
        }
        let text = &prepare_paste(text, &self.settings.config.terminal);
        let bracketed = self
            .panes
            .get(&pane)
            .is_some_and(|p| p.snapshot.modes.bracketed_paste);
        let bytes = paste_guard::encode(text, bracketed);
        if let Some(p) = self.panes.get_mut(&pane) {
            p.selection = None;
        }
        if !self.held_back(pane, &bytes) {
            self.send(pane, &bytes);
        }
    }

    /// The width of a tab in the horizontal strip, with the tabs open now.
    fn tab_width(&self) -> f32 {
        let shown = self.workspace.tabs().len() + usize::from(self.settings_page.is_some());
        tab_width_for(self.window.width - traffic_lights(), shown)
    }

    /// Height the window buttons take from a corner the tab strip does not cover (macOS, tabs
    /// in the title bar).
    fn buttons_height(&self) -> f32 {
        if traffic_lights() > 0.0 && !self.fullscreen {
            TITLE_HEIGHT
        } else {
            0.0
        }
    }

    /// The room above the panes for the window buttons, when the strip is not at the top.
    fn title_inset(&self) -> f32 {
        match self.settings.config.window.tab_position {
            TabPosition::Bottom | TabPosition::Right => self.buttons_height(),
            TabPosition::Top | TabPosition::Left => 0.0,
        }
    }

    /// Where the panes and the floating boxes begin: below and to the right of the tabs.
    fn origin(&self) -> (f32, f32) {
        let (x, y) = match self.settings.config.window.tab_position {
            TabPosition::Top => (0.0, TAB_BAR),
            TabPosition::Left => (SIDE_TABS, 0.0),
            TabPosition::Bottom | TabPosition::Right => (0.0, self.title_inset()),
        };
        (x + self.dock(), y)
    }

    fn on_pointer(&mut self, p: Point) {
        self.pointer = p;
        // A tab held and dragged along a horizontal strip follows the pointer: it takes the
        // place of the tab under it (tabs have one width, so the place is plain arithmetic).
        if let Some(from) = self.tab_drag
            && matches!(
                self.settings.config.window.tab_position,
                TabPosition::Top | TabPosition::Bottom
            )
            && self.settings.config.window.tab_width != "dynamic"
        {
            let count = self.workspace.tabs().len();
            if count > 1 {
                let slot = ((p.x - strip_lead()) / self.tab_width()).floor().max(0.0) as usize;
                let to = slot.min(count - 1);
                if to != from {
                    self.workspace.move_tab(from, to);
                    self.tab_drag = Some(to);
                }
            }
            return;
        }
        let Some(d) = &self.divider_drag else { return };
        let (ox, oy) = self.origin();
        let (x, y) = (p.x - ox, p.y - oy);
        let ratio = match d.split {
            Split::Columns => (x - d.area.x) / (d.area.w - GAP).max(1.0),
            Split::Rows => (y - d.area.y) / (d.area.h - GAP).max(1.0),
        };
        let path = d.path.clone();
        if let Some(tab) = self.workspace.active_tab_mut() {
            tab.root.set_ratio(&path, ratio);
        }
    }

    fn copy_selection(&self, pane: PaneId) -> Task<Msg> {
        if let Some(p) = self.panes.get(&pane)
            && let Some(sel) = p.selection
        {
            let (a, b) = sel.ordered();
            if let Ok(text) = p.session.text_in_range(a, b)
                && !text.is_empty()
            {
                return clipboard::write(text);
            }
        }
        Task::none()
    }

    /// Follows an assistant by the spinner it turns in the window title.
    /// True when the spinner has just stopped.
    fn note_agent(&mut self, pane: PaneId, title: &str) -> bool {
        if crate::agent_state::is_spinning(title) {
            self.agent_working.insert(pane);
            self.agent_stopped.remove(&pane);
        } else if self.agent_working.remove(&pane) {
            let visible = self
                .workspace
                .active_tab()
                .is_some_and(|t| t.root.panes().contains(&pane))
                && !self.settings_active;
            if !visible {
                let now = if self.asks(pane) {
                    Stopped::Waiting
                } else {
                    Stopped::Done
                };
                self.agent_stopped.insert(pane, now);
            }
            return true;
        }
        false
    }

    /// The name of the tab a pane is in.
    fn tab_name(&self, pane: PaneId) -> String {
        self.workspace
            .tabs()
            .iter()
            .find(|t| t.root.panes().contains(&pane))
            .map(|t| t.shown_title().to_string())
            .unwrap_or_default()
    }

    /// A notification of the system about a pane, at most one in five seconds for each.
    fn tell(&mut self, pane: PaneId, title: &str, body: &str) {
        if !self.settings.config.terminal.notifications {
            return;
        }
        let now = std::time::Instant::now();
        let lately = self
            .told
            .get(&pane)
            .is_some_and(|at| now.duration_since(*at) < Duration::from_secs(5));
        if lately {
            return;
        }
        self.told.insert(pane, now);
        #[cfg(test)]
        self.said.push((title.to_string(), body.to_string()));
        #[cfg(not(test))]
        crate::notify::show(title, body);
    }

    /// Whether the screen of `pane` asks for an answer.
    fn asks(&self, pane: PaneId) -> bool {
        self.panes
            .get(&pane)
            .and_then(|p| p.session.snapshot().ok())
            .is_some_and(|s| crate::agent_state::asks(&s.text()))
    }

    /// The mark of a tab for the assistant in it: waiting comes before finished, and finished
    /// before working.
    fn agent_mark(&self, panes: &[PaneId]) -> Option<AgentMark> {
        let stopped = |s| panes.iter().any(|p| self.agent_stopped.get(p) == Some(&s));
        if stopped(Stopped::Waiting) {
            Some(AgentMark::Waiting)
        } else if stopped(Stopped::Done) {
            Some(AgentMark::Done)
        } else if panes.iter().any(|p| self.agent_working.contains(p)) {
            Some(AgentMark::Working)
        } else {
            None
        }
    }

    /// Asks one more question about the answer on the card: the model gets what it was asked
    /// about, its answer and the new question.
    fn follow_up(&mut self) -> Task<Msg> {
        let Some(typed) = self.ai_follow.as_deref().map(str::trim) else {
            return Task::none();
        };
        if typed.is_empty() || self.ask_ai.is_some() {
            return Task::none();
        }
        let typed = typed.to_string();
        let Some(card) = &mut self.ai_answer else {
            return Task::none();
        };
        let Some(Ok(answer)) = card.body.take() else {
            return Task::none();
        };
        self.ai_follow = None;
        card.fix = false;
        let pane = card.pane;
        let seen = format!("{}\n\nYour earlier answer:\n{answer}", card.context);
        // A long talk keeps its latest part.
        let skip = seen.chars().count().saturating_sub(12_000);
        self.ask_ai = Some(AskAi {
            ticket: 0,
            pane,
            text: typed,
            busy: false,
            question: true,
            screen: Some(seen.chars().skip(skip).collect()),
        });
        self.update(Msg::AskGo)
    }

    /// What is selected, or else the last lines of the screen, without secrets and capped: this
    /// is all that leaves the computer.
    fn screen_text(&self, pane: PaneId) -> Option<String> {
        let p = self.panes.get(&pane)?;
        // A selection is what the person chose to show, a log perhaps, so more of it is sent.
        let mut limit = 6000;
        let picked = p
            .selection
            .filter(|sel| !sel.is_empty())
            .and_then(|sel| {
                let (a, b) = sel.ordered();
                p.session.text_in_range(a, b).ok()
            })
            .filter(|t| !t.trim().is_empty());
        if picked.is_some() {
            limit = 24_000;
        }
        let text = picked.unwrap_or_else(|| {
            let lines: Vec<String> = p.snapshot.text().lines().map(str::to_string).collect();
            lines[lines.len().saturating_sub(80)..].join("\n")
        });
        let text = crate::redact::redact(&text);
        let skip = text.chars().count().saturating_sub(limit);
        Some(text.chars().skip(skip).collect())
    }

    /// Opens the answer card and asks the model about `tail`: explain it, or give a fix.
    fn start_ai(&mut self, pane: PaneId, fix: bool, tail: String) -> Task<Msg> {
        self.ask_about(pane, detail_instruction(fix, ""), !fix, tail)
    }

    /// Opens the answer card and asks `text` about `screen`; `question`: a free answer, else one
    /// command.
    fn ask_about(
        &mut self,
        pane: PaneId,
        text: String,
        question: bool,
        screen: String,
    ) -> Task<Msg> {
        tracing::debug!(question, "asking the model about the screen");
        self.ai_follow = None;
        self.ask_ai = Some(AskAi {
            ticket: 0,
            pane,
            text,
            busy: false,
            question,
            screen: Some(screen),
        });
        // The card is up at once, saying the model is thinking; the answer fills it.
        self.ai_answer = Some(crate::answer::Card {
            ticket: 0,
            pane,
            title: None,
            fix: !question,
            body: None,
            context: String::new(),
        });
        self.update(Msg::AskGo)
    }

    /// Scrolls `pane` to the previous (`back`) or next command prompt, measured from the middle of
    /// what is on screen. Past the last prompt it goes to the bottom.
    fn jump_prompt(&mut self, pane: PaneId, back: bool) {
        let Some(p) = self.panes.get(&pane) else {
            return;
        };
        let Ok(blocks) = p.session.command_blocks() else {
            return;
        };
        if blocks.is_empty() {
            self.notice = Some(
                crate::i18n::tr("No commands marked yet. Use Set up command blocks first.")
                    .to_string(),
            );
            return;
        }
        let middle = p.snapshot.rows as i32 / 2 - p.snapshot.display_offset as i32;
        let target = if back {
            blocks.iter().rev().find(|b| b.prompt < middle - 1)
        } else {
            blocks.iter().find(|b| b.prompt > middle + 1)
        };
        match target {
            Some(b) => {
                let _ = p.session.scroll_to_line(b.prompt);
            }
            None if !back => {
                let _ = p.session.scroll_to_bottom();
            }
            None => {}
        }
        self.dirty.insert(pane);
    }

    /// Copies the settings to (`send`) or from the sync folder and says what happened.
    fn sync_settings(&mut self, send: bool) {
        let Some(paths) = self.paths.clone() else {
            return;
        };
        let Some(folder) = self
            .settings
            .config
            .sync_folder
            .as_deref()
            .filter(|f| !f.trim().is_empty())
            .map(|f| expand_home(f.trim()))
        else {
            self.notice = Some(
                crate::i18n::tr(
                    "Set sync_folder in the config file to a folder your sync service keeps, such as ~/Dropbox/tessarum.",
                )
                .to_string(),
            );
            return;
        };
        let result = if send {
            term_config::sync::push(&paths, &folder)
        } else {
            let names = self.scheme_names();
            let known: Vec<&str> = names.iter().map(String::as_str).collect();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            term_config::sync::pull(&paths, &folder, &known, now)
        };
        self.notice = Some(match result {
            Ok(files) => crate::i18n::trf(
                if send {
                    "Sent {} to the sync folder."
                } else {
                    "Got {} from the sync folder."
                },
                &[&files.join(", ")],
            ),
            Err(e) => crate::i18n::trf("Sync failed: {}", &[&e.to_string()]),
        });
    }

    /// Starts recording `pane` to a file under the config folder, or stops the recording.
    fn toggle_recording(&mut self, pane: PaneId) {
        let Some(p) = self.panes.get(&pane) else {
            return;
        };
        if p.session.stop_recording() {
            self.notice = Some(crate::i18n::tr("Recording saved.").to_string());
            return;
        }
        let Some(paths) = &self.paths else {
            self.notice = Some(crate::i18n::tr("No config folder to record into.").to_string());
            return;
        };
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let name: String = p
            .profile
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let path = self
            .folder_of(self.settings.config.player.dir.as_deref(), "recordings")
            .unwrap_or_else(|| paths.root().join("recordings"))
            .join(format!("{name}-{stamp}.cast"));
        self.notice = Some(match p.session.start_recording(&path, &p.profile) {
            Ok(()) => crate::i18n::trf(
                "Recording to {}. What you type is not recorded.",
                &[&path.display().to_string()],
            ),
            Err(e) => e.to_string(),
        });
    }

    /// Starts recording a session on a server marked as production, when that is switched on.
    fn record_production(&mut self, pane: PaneId) {
        if self.settings.config.features.record_production && self.is_production(pane) {
            self.toggle_recording(pane);
        }
    }

    /// The card that explains how to switch command blocks on in a shell.
    fn shell_setup_card(&mut self, pane: PaneId) {
        let text = format!(
            "{}\n\n# bash (~/.bashrc)\n```\n{}\n```\n# zsh (~/.zshrc)\n```\n{}\n```\n# fish (~/.config/fish/config.fish)\n```\n{}\n```",
            crate::i18n::tr(
                "Add the lines for your shell to its startup file and open a new tab. Each command then becomes a block: jump between them, and copy the output of the last one. On a server, add them there."
            ),
            SETUP_BASH,
            SETUP_ZSH,
            SETUP_FISH,
        );
        self.ai_answer = Some(crate::answer::Card {
            ticket: 0,
            pane,
            title: Some("Command blocks"),
            fix: false,
            body: Some(Ok(text)),
            context: String::new(),
        });
    }

    fn on_term(&mut self, pane: PaneId, m: TermMessage) -> Task<Msg> {
        match m {
            TermMessage::Input(bytes) => {
                // The Right arrow takes the grey suggestion: its rest is typed.
                if (bytes == b"\x1b[C" || bytes == b"\x1bOC")
                    && let Some(rest) = self.panes.get_mut(&pane).and_then(|p| p.suggestion.take())
                {
                    self.send(pane, rest.as_bytes());
                    return Task::none();
                }
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection = None;
                    if p.snapshot.display_offset > 0 {
                        let _ = p.session.scroll_to_bottom();
                        self.dirty.insert(pane);
                    }
                }
                if !self.held_back(pane, &bytes) {
                    self.send(pane, &bytes);
                }
            }
            TermMessage::MoveCursor(row, col) => {
                let on = self.settings.config.features.click_cursor;
                if let Some(keys) = self
                    .panes
                    .get(&pane)
                    .filter(|_| on)
                    .and_then(|p| arrows_to(&p.snapshot, row, col))
                {
                    self.send(pane, &keys);
                }
            }
            TermMessage::OpenLink(line, col) => {
                let url = self
                    .panes
                    .get(&pane)
                    .and_then(|p| p.session.link_at(line, col).ok().flatten());
                if let Some(url) = url {
                    open_url(&url);
                } else if let Some(p) = self.panes.get(&pane)
                    // On a server the name is a file there, not here.
                    && p.kind == "local"
                    && let Ok(Some(found)) = p.session.file_at(line, col)
                    && let Some(path) =
                        crate::open_file::resolve(p.session.cwd().as_deref(), &found.path)
                    && !crate::open_file::open(&path, found.line)
                {
                    self.notice =
                        Some(crate::i18n::tr("No editor was found to open the file.").to_string());
                }
            }
            TermMessage::Resize { cols, rows } => {
                if let Some(p) = self.panes.get(&pane) {
                    // Pictures take their natural size from the size of a cell.
                    p.session.set_cell_size(
                        self.metrics.width.round() as u32,
                        self.metrics.height.round() as u32,
                    );
                    if let Err(e) = p.session.resize(cols, rows) {
                        tracing::warn!(%e, "resize failed");
                    }
                }
                self.refresh(pane);
            }
            TermMessage::Scroll(lines) => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll(lines);
                }
                self.refresh(pane);
            }
            TermMessage::Select(sel) => {
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection = sel;
                    // Still being dragged (or gone): no buttons yet.
                    p.selection_done = false;
                }
            }
            TermMessage::SelectionDone => {
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection_done = true;
                }
                if self.settings.config.terminal.copy_on_select {
                    return self.copy_selection(pane);
                }
            }
            TermMessage::Focus => {
                self.chat.focused = false;
                self.runbooks.focused = false;
                self.in_player = false;
                self.workspace.focus_pane(pane);
                self.search = None;
                self.profile_menu = false;
                self.tab_menu = None;
                self.rename = None;
                self.sync_title();
            }
            TermMessage::Command(cmd) => return self.command(pane, cmd),
        }
        Task::none()
    }

    fn command(&mut self, pane: PaneId, cmd: Command) -> Task<Msg> {
        match cmd {
            Command::NewTab => {
                let (profile, cwd) = (self.active_profile(), self.active_cwd());
                return self.begin(Pending::NewTab(profile, cwd));
            }
            Command::ClosePane => {
                if self.settings.config.features.confirm_close {
                    self.pending_close = Some(Closing::Pane(pane));
                    return Task::none();
                }
                if self.close_pane(pane) {
                    return self.quit();
                }
                self.sync_title();
                self.save();
            }
            Command::SplitColumns => return self.begin(Pending::Split(Split::Columns)),
            Command::SplitRows => return self.begin(Pending::Split(Split::Rows)),
            Command::NextTab => self.workspace.next_tab(),
            Command::PrevTab => self.workspace.prev_tab(),
            Command::SelectTab(n) => {
                let last = self.workspace.tabs().len().saturating_sub(1);
                // The ninth shortcut means "the last tab", as in browsers.
                self.workspace.activate(if n >= 8 { last } else { n });
            }
            Command::MoveTabLeft => {
                let i = self.workspace.active_index();
                if i > 0 {
                    self.workspace.move_tab(i, i - 1);
                }
            }
            Command::MoveTabRight => {
                let i = self.workspace.active_index();
                self.workspace.move_tab(i, i + 1);
            }
            Command::FocusPane(dir) => {
                let area = self.area();
                self.workspace.focus_direction(dir, area, GAP);
            }
            Command::NextPane => self.workspace.focus_next_pane(),
            Command::Find => {
                self.search = Some(Search {
                    query: String::new(),
                    case_sensitive: false,
                    whole_word: false,
                    regex: false,
                    error: None,
                    pane,
                    matches: Vec::new(),
                    current: None,
                });
                return iced::widget::operation::focus(search_id());
            }
            Command::Copy => return self.copy_selection(pane),
            Command::Paste => return clipboard::read().map(Msg::Pasted),
            Command::ScrollPage(dir) => {
                if let Some(p) = self.panes.get(&pane) {
                    let page = p.snapshot.rows.saturating_sub(1).max(1) as i32;
                    let _ = p.session.scroll(dir * page);
                }
                self.refresh(pane);
            }
            Command::ScrollTop => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll(i32::MAX / 2);
                }
                self.refresh(pane);
            }
            Command::ZoomIn | Command::ZoomOut | Command::ZoomReset => {
                let base = self.settings.config.appearance.font_size;
                self.zoom = match cmd {
                    Command::ZoomIn => (self.zoom + 1.0).min(40.0),
                    Command::ZoomOut => (self.zoom - 1.0).max(6.0 - base),
                    _ => 0.0,
                };
                self.metrics = CellMetrics::measure(self.font, base + self.zoom)
                    .with_line_padding(self.settings.config.appearance.line_padding);
            }
            Command::Clear => self.send(pane, b"\x0c"),
            Command::Fullscreen => {
                self.fullscreen = !self.fullscreen;
                let mode = if self.fullscreen {
                    window::Mode::Fullscreen
                } else {
                    window::Mode::Windowed
                };
                return window::oldest().and_then(move |id| window::set_mode(id, mode));
            }
            Command::MaximizePane => {
                self.maximized = if self.maximized.is_some() {
                    None
                } else {
                    Some(pane)
                };
            }
            Command::ExportOutput => {
                self.notice = Some(match self.export_output(pane) {
                    Ok(path) => crate::i18n::trf("Saved to {}", &[&path.display().to_string()]),
                    Err(e) => crate::i18n::trf("Cannot save the output: {}", &[&e]),
                });
            }
            Command::Broadcast => {
                self.broadcast = !self.broadcast;
                self.notice = Some(
                    crate::i18n::tr(if self.broadcast {
                        "Typing goes to every pane of this tab."
                    } else {
                        "Typing goes to one pane again."
                    })
                    .to_string(),
                );
            }
            Command::PrevPrompt => self.jump_prompt(pane, true),
            Command::NextPrompt => self.jump_prompt(pane, false),
            Command::ShellSetup => self.shell_setup_card(pane),
            Command::Record => self.toggle_recording(pane),
            Command::Containers => return find_containers(),
            Command::NewWindow => {
                let cwd = self.active_cwd();
                open_window(None, cwd.as_deref());
            }
            Command::SyncSend | Command::SyncGet => {
                self.sync_settings(cmd == Command::SyncSend);
                if cmd == Command::SyncGet {
                    self.reload();
                }
            }
            Command::CopyOutput => {
                let text = self.panes.get(&pane).and_then(|p| {
                    let blocks = p.session.command_blocks().ok()?;
                    let i = blocks
                        .iter()
                        .rposition(|b| b.output.is_some() && !b.running)?;
                    p.session.output_text(i).ok().flatten()
                });
                match text {
                    Some(t) => {
                        self.notice = Some(crate::i18n::tr("Output copied.").to_string());
                        return clipboard::write(t);
                    }
                    None => {
                        self.notice = Some(
                            crate::i18n::tr(
                                "No commands marked yet. Use Set up command blocks first.",
                            )
                            .to_string(),
                        );
                    }
                }
            }
            Command::Settings => self.open_settings(),
            Command::Chat => return self.toggle_chat(),
            Command::Runbooks => self.toggle_runbooks(),
            Command::Recordings => return self.open_recordings(),
            Command::Changes => return self.toggle_changes(),
            Command::Palette => {
                self.palette = Some(CommandPalette {
                    query: String::new(),
                    selected: 0,
                    items: self.palette_items(),
                });
                return iced::widget::operation::focus(iced::widget::Id::new("palette"));
            }
            Command::MakeRunbook => self.make_runbook(pane),
            Command::CompareServers => return self.compare_servers(),
            Command::Agents => {
                let items = self.agent_items();
                if items.is_empty() {
                    self.notice = Some(crate::i18n::tr("No agent is running.").to_string());
                } else {
                    self.palette = Some(CommandPalette {
                        query: String::new(),
                        selected: 0,
                        items,
                    });
                    return iced::widget::operation::focus(iced::widget::Id::new("palette"));
                }
            }
            Command::History => {
                let items: Vec<palette::Item> = self
                    .history
                    .newest_first()
                    .map(|c| palette::Item {
                        title: c.to_string(),
                        hint: String::new(),
                        action: palette::Action::Recall(c.to_string()),
                    })
                    .collect();
                if items.is_empty() {
                    self.notice =
                        Some(crate::i18n::tr("No commands are remembered yet.").to_string());
                } else {
                    self.palette = Some(CommandPalette {
                        query: String::new(),
                        selected: 0,
                        items,
                    });
                    return iced::widget::operation::focus(iced::widget::Id::new("palette"));
                }
            }
            Command::ReopenTab => {
                self.reopen_tab();
                self.save();
            }
            Command::RenameTab => {
                let index = self.workspace.active_index();
                if let Some(t) = self.workspace.tabs().get(index) {
                    self.rename = Some(Rename {
                        index,
                        text: t.shown_title().to_string(),
                    });
                    return iced::widget::operation::focus(iced::widget::Id::new("rename"));
                }
            }
            Command::ScrollBottom => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll_to_bottom();
                }
                self.refresh(pane);
            }
        }
        self.sync_title();
        Task::none()
    }

    // ---- search -----------------------------------------------------------------------------

    fn run_search(&mut self, jump: bool) {
        let Some(s) = &mut self.search else { return };
        let Some(p) = self.panes.get(&s.pane) else {
            return;
        };
        s.matches = p
            .session
            .search(&s.query, s.case_sensitive)
            .unwrap_or_default();
        // Start from the newest match, the one closest to the bottom.
        s.current = s.matches.len().checked_sub(1);
        let target = s.current.and_then(|i| s.matches.get(i)).map(|m| m.line);
        let pane = s.pane;
        if jump && let Some(line) = target {
            let _ = p.session.scroll_to_line(line);
        }
        self.refresh(pane);
    }

    fn step_search(&mut self, step: i32) {
        let Some(s) = &mut self.search else { return };
        if s.matches.is_empty() {
            return;
        }
        let n = s.matches.len() as i32;
        let next = (s.current.unwrap_or(0) as i32 + step).rem_euclid(n) as usize;
        s.current = Some(next);
        let line = s.matches[next].line;
        let pane = s.pane;
        if let Some(p) = self.panes.get(&pane) {
            let _ = p.session.scroll_to_line(line);
        }
        self.refresh(pane);
    }

    // ---- view -------------------------------------------------------------------------------

    fn view(&self) -> Element<'_, Msg> {
        let look = self.look();
        let panes: Element<'_, Msg> = match (&self.settings_page, self.settings_active) {
            (Some(page), true) => {
                let fg = crate::tokens::Tokens::for_background(look.bg).text_primary;
                let names = self.scheme_names();
                let vault_info = self.vault_info();
                settings_ui::view(
                    page,
                    &self.settings.config,
                    &names,
                    &self.problems,
                    &vault_info,
                    settings_ui::Colors {
                        bg: Color { a: 1.0, ..look.bg },
                        fg,
                        preview: {
                            // On the colour scheme page: the side whose tab is open.
                            let s = match &self.settings_page {
                                Some(page) if page.section == settings_ui::Section::ColorScheme => {
                                    self.settings.side_scheme(page.scheme_light_tab)
                                }
                                _ => self
                                    .settings
                                    .scheme_for(&self.settings.config.default_profile),
                            };
                            settings_ui::Preview {
                                fg: rgb(s.foreground),
                                bg: rgb(s.background),
                                cursor: rgb(s.cursor),
                                selection: rgb(s.selection),
                                ansi: s.ansi.map(rgb),
                            }
                        },
                    },
                    &self.settings_extras(),
                )
                .map(Msg::Settings)
            }
            _ => responsive(move |size| self.panes_view(size)).into(),
        };
        // Pinning gives the panes their new width at once and only slides them there: a size
        // that changed with every frame would have the programs in them redraw all the way.
        let shift = SIDEBAR_W * self.anim.get(AnimKey::Dock);
        let panes: Element<'_, Msg> = if self.sidebar_pinned || shift > 0.0 {
            let ground = look.bg;
            let filled = move |_: &Theme| container::Style {
                background: Some(Background::Color(ground)),
                ..container::Style::default()
            };
            // The settings simply take what is left; the panes keep one width while they slide.
            let settings = self.settings_page.is_some() && self.settings_active;
            let (width, rest) = if settings {
                (Fill, Length::Shrink)
            } else {
                (Length::Fixed(self.area().w), Fill)
            };
            row![
                container(text("")).width(shift).height(Fill).style(filled),
                container(panes).width(width).height(Fill),
                container(text("")).width(rest).height(Fill).style(filled),
            ]
            .width(Fill)
            .height(Fill)
            .into()
        } else {
            panes
        };
        let panes: Element<'_, Msg> = if self.chat_dock() > 0.0 {
            let pane = self.workspace.active_pane().unwrap_or_default();
            let chat = if self.settings.config.features.changes && self.changes.open {
                container(
                    self.changes
                        .view(&self.theme(), self.font)
                        .map(Msg::Changes),
                )
                .width(self.chat_dock())
                .height(Fill)
                .into()
            } else if self.settings.config.features.runbooks && self.runbooks.open {
                container(
                    self.runbooks
                        .view(&self.theme(), self.font)
                        .map(Msg::Runbook),
                )
                .width(self.chat_dock())
                .height(Fill)
                .into()
            } else {
                self.chat
                    .view(&self.theme(), self.font, pane, self.chat_dock())
                    .map(Msg::Chat)
            };
            let chat = mouse_area(chat)
                .on_enter(Msg::OverDock(true))
                .on_exit(Msg::OverDock(false));
            row![container(panes).width(Fill).height(Fill), chat]
                .width(Fill)
                .height(Fill)
                .into()
        } else {
            panes
        };
        let strip = self.tab_strip(&look);
        let inset = self.title_inset();
        let panes: Element<'_, Msg> =
            if inset > 0.0 {
                let chrome = look.chrome;
                let grip = mouse_area(container(text("")).width(Fill).height(inset).style(
                    move |_| container::Style {
                        background: Some(Background::Color(chrome)),
                        ..container::Style::default()
                    },
                ))
                .on_press(Msg::DragWindow)
                .on_enter(Msg::TitleGrip(true))
                .on_exit(Msg::TitleGrip(false));
                column![grip, panes].width(Fill).into()
            } else {
                panes
            };
        let body: Element<'_, Msg> = match self.settings.config.window.tab_position {
            TabPosition::Top => column![strip, panes].into(),
            TabPosition::Bottom => column![panes, strip].into(),
            TabPosition::Left => row![strip, panes].into(),
            TabPosition::Right => row![panes, strip].into(),
        };
        let body: Element<'_, Msg> = if self.settings.config.window.status_bar
            || self.settings.config.features.server_load
        {
            column![body, self.status_bar(&look)].into()
        } else {
            body
        };
        let mut layers: Vec<Element<'_, Msg>> = vec![body];
        // The servers sidebar slides in over the terminal; a thin strip at the left edge wakes it.
        let t = self.anim.get(AnimKey::Sidebar);
        let (left, top) = self.origin();
        if t > 0.01 {
            layers.push(
                pin(mouse_area(iced::widget::opaque(self.sidebar_view(&look)))
                    .on_enter(Msg::SidebarHover(true))
                    .on_exit(Msg::SidebarHover(false)))
                .x(left - self.dock() - SIDEBAR_W * (1.0 - t))
                .y(top)
                .into(),
            );
        } else {
            layers.push(
                pin(
                    mouse_area(container(text("")).width(6).height(Length::Fixed(
                        (self.window.height - TAB_BAR - 16.0).max(40.0),
                    )))
                    .on_enter(Msg::SidebarHover(true)),
                )
                .x(left)
                .y(top + 8.0)
                .into(),
            );
        }
        if let Some((menu, x, y)) = self.quick_menu_layer() {
            layers.push(
                mouse_area(container(text("")).width(Fill).height(Fill))
                    .on_press(Msg::QuickClose)
                    .on_right_press(Msg::QuickClose)
                    .into(),
            );
            layers.push(pin(menu).x(x).y(y).into());
        }
        if self.profile_menu
            || self.tab_menu.is_some()
            || self.rename.is_some()
            || self.ask_ai.is_some()
            || self.ai_answer.is_some()
            || self.palette.is_some()
        {
            // A click anywhere outside the open box closes it.
            layers.push(
                mouse_area(container(text("")).width(Fill).height(Fill))
                    .on_press(Msg::Dismiss)
                    .into(),
            );
        }
        if self.profile_menu {
            layers.push(self.profile_menu_view());
        }
        if let Some(i) = self.tab_menu {
            layers.push(self.tab_menu_view(i));
        }
        let window = self.window;
        if let Some(search) = &self.search {
            layers.push(self.search_bar(search));
        }
        if let Some((_, text)) = &self.zsend {
            layers.push(zsend_bar(text));
        }
        if let Some(r) = &self.rename {
            layers.push(rename_bar(r));
        }
        if let Some(a) = self.ask_ai.as_ref().filter(|a| a.screen.is_none()) {
            layers.push(ask_bar(a));
        }
        if let Some(card) = &self.ai_answer {
            layers.push(crate::answer::view(
                card,
                crate::kit::tk(&self.theme()),
                self.font,
                TAB_BAR + 8.0,
                Msg::CloseAnswer,
                Msg::AiType,
                Msg::AiCopy,
                self.ai_follow.as_deref(),
                Msg::AiFollow,
                Msg::AiFollowGo,
            ));
        }
        if let Some(p) = &self.pending_paste {
            layers.push(paste_dialog(p, window));
        }
        if let Some(c) = &self.pending_close {
            layers.push(close_dialog(c));
        }
        if let Some(m) = &self.pending_mcp {
            layers.push(mcp_dialog(m, window));
        }
        if let Some(p) = &self.palette {
            layers.push(palette_view(p, window));
        }
        if let Some(imported) = &self.welcome {
            let card = crate::welcome::view(
                crate::welcome::Facts {
                    ssh_hosts: self.settings.ssh_hosts.len(),
                    scheme: &self.settings.config.appearance.scheme,
                    ai: self.answers_now(),
                    imported: (!imported.is_empty()).then_some(imported.as_str()),
                },
                Msg::Welcome,
            );
            layers.push(modal(crate::tokens::vscroll(card), 520.0));
        }
        if let Some(found) = &self.everywhere {
            layers.push(self.everywhere_box(found));
        }
        if let Some(library) = &self.library {
            let view = crate::replay::library_view(library, &self.theme()).map(Msg::Replay);
            layers.push(modal(view, 620.0));
        }
        if let Some(f) = &self.quick_form {
            layers.push(quick_dialog(f));
        }
        if let Some(run) = &self.server_agent {
            layers.push(self.server_agent_box(run));
        }
        if let Some(d) = &self.danger {
            layers.push(danger_dialog(d));
        }
        if let Some(u) = &self.unlock {
            layers.push(unlock_dialog(u));
        }
        if let Some(banner) = self.banner() {
            layers.push(banner);
        }
        stack(layers).into()
    }

    /// The heading of a profile that is not one of your own, by where it comes from.
    fn found_under(&self, name: &str) -> Option<&'static str> {
        if self.settings.config.profiles.contains_key(name) {
            None
        } else if self.settings.ssh_hosts.contains_key(name) {
            Some(FROM_SSH_CONFIG)
        } else if name.starts_with(term_config::AGENT_PROFILE_PREFIX) {
            Some(AI_AGENTS)
        } else {
            Some(ON_THIS_COMPUTER)
        }
    }

    /// The servers sidebar: your profiles by group, with a filter. Names and groups are the ones
    /// you gave in the profile editor.
    fn sidebar_view(&self, look: &Look) -> Element<'_, Msg> {
        let fg = if luma(look.bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let query = self.sidebar_filter.trim().to_string();
        let all = self.picker_matches(&query);
        let mut groups: std::collections::BTreeMap<String, Vec<(String, String, String)>> =
            std::collections::BTreeMap::new();
        let mut found: std::collections::BTreeMap<&str, Vec<(String, String, String)>> =
            std::collections::BTreeMap::new();
        for e in all {
            match self.found_under(&e.0) {
                Some(heading) => found.entry(heading).or_default().push(e),
                None => {
                    let group = self.settings.config.profiles.get(&e.0);
                    let group = group.and_then(|p| p.group.clone()).unwrap_or_default();
                    groups.entry(group).or_default().push(e);
                }
            }
        }
        let heading = |t: String| -> Element<'_, Msg> {
            container(text(t.to_uppercase()).size(11).color(MUTED))
                .padding(iced::Padding::ZERO.top(12).bottom(2).left(12))
                .into()
        };
        // The server of the pane in front is tinted with the scheme's accent.
        let here = self
            .workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.profile.clone());
        let accent = crate::tokens::Tokens::for_background(look.bg).accent;
        let item = |(name, detail, kind): (String, String, String),
                    editable: bool|
         -> Element<'_, Msg> {
            let current = here.as_deref() == Some(name.as_str());
            let production = self
                .settings
                .config
                .profiles
                .get(&name)
                .is_some_and(|p| p.production == Some(true));
            let glyph = if kind == "ssh" {
                Icon::Server
            } else {
                Icon::Terminal
            };
            // The second line only when there is one: an empty line kept under a lone name
            // would push the name above its icon.
            // One line each, cut at the edge: a long name that wrapped ran into the next row.
            // The heading already says which were read from the SSH configuration.
            let shown = self.agent_of(&name).map_or_else(
                || {
                    name.strip_suffix(term_config::SSH_CONFIG_SUFFIX)
                        .unwrap_or(&name)
                        .to_string()
                },
                |a| a.name.clone(),
            );
            let line = iced::widget::text::Wrapping::None;
            let mut words = column![text(shown).size(14).wrapping(line)].spacing(1);
            if !detail.is_empty() {
                words = words.push(text(detail).size(11).color(MUTED).wrapping(line));
            }
            let words = container(words).width(Fill).clip(true);
            let open = button(
                container(
                    row![
                        icon(glyph, 13.0).color(if production {
                            crate::tokens::DANGER
                        } else if current {
                            accent
                        } else {
                            MUTED
                        }),
                        words,
                    ]
                    .spacing(9)
                    .align_y(iced::Center),
                )
                .center_y(Fill),
            )
            .width(Fill)
            .height(44)
            .padding(iced::Padding::ZERO.left(14).right(10))
            .style(move |_: &Theme, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                // The current one: the accent fading out to the right, inside a thin line.
                let fill = if current {
                    let strong = if hovered { 0.28 } else { 0.20 };
                    Some(Background::Gradient(
                        iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                            .add_stop(
                                0.0,
                                Color {
                                    a: strong,
                                    ..accent
                                },
                            )
                            .add_stop(1.0, Color { a: 0.04, ..accent })
                            .into(),
                    ))
                } else {
                    hovered.then_some(Background::Color(Color { a: 0.08, ..fg }))
                };
                button::Style {
                    background: fill,
                    text_color: fg,
                    border: Border {
                        color: Color {
                            a: if current { 0.22 } else { 0.0 },
                            ..accent
                        },
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Msg::NewTabProfile(name.clone()));
            let mut r = Row::new().align_y(iced::Center).push(open);
            if editable {
                r = r.push(
                    button(icon(Icon::Highlighter, 11.0).center())
                        .width(26)
                        .height(26)
                        .padding(0)
                        .style(flat(fg))
                        .on_press(Msg::SidebarEdit(name)),
                );
            }
            r.into()
        };
        let mut list = Column::new()
            .spacing(1)
            .padding(iced::Padding::ZERO.right(4));
        // Profiles without a group first, then each group under its name.
        if let Some(top) = groups.remove("") {
            for e in top {
                list = list.push(item(e, true));
            }
        }
        for (group, entries) in groups {
            list = list.push(
                row![
                    container(heading(group.clone())).width(Fill),
                    button(text(crate::i18n::tr("Open all")).size(11))
                        .padding([2, 8])
                        .style(flat(fg))
                        .on_press(Msg::OpenGroup(group)),
                ]
                .align_y(iced::alignment::Vertical::Bottom),
            );
            for e in entries {
                list = list.push(item(e, true));
            }
        }
        for title in [FROM_SSH_CONFIG, AI_AGENTS, ON_THIS_COMPUTER] {
            if let Some(entries) = found.remove(title) {
                list = list.push(heading(crate::i18n::tr(title).to_string()));
                for e in entries {
                    list = list.push(item(e, false));
                }
            }
        }
        let header = row![
            text(crate::i18n::tr("Servers")).size(15).width(Fill),
            crate::kit::hint(
                button(icon(Icon::Plus, 12.0).center())
                    .width(26)
                    .height(26)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::SidebarNew),
                "New connection",
                None
            ),
            crate::kit::hint(
                crate::kit::hint(
                    button(icon(Icon::Pin, 12.0).center())
                        .width(26)
                        .height(26)
                        .padding(0)
                        .style(flat(if self.sidebar_pinned {
                            crate::tokens::Tokens::for_background(look.bg).accent
                        } else {
                            fg
                        }))
                        .on_press(Msg::SidebarToggle),
                    "Keep the list open",
                    None
                ),
                "Servers",
                None
            ),
        ]
        .spacing(2)
        .align_y(iced::Center);
        let t = self.anim.get(AnimKey::Sidebar);
        let chrome = Color {
            a: 1.0,
            ..look.chrome
        };
        let edge = look.divider;
        container(
            column![
                header,
                crate::kit::text_input(crate::i18n::tr("Filter"), &self.sidebar_filter)
                    .on_input(Msg::SidebarFilter)
                    .size(13)
                    .padding([6, 10]),
                crate::tokens::vscroll(list).height(Fill),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(SIDEBAR_W)
        .height(Length::Fixed(
            (self.window.height - self.origin().1).max(120.0),
        ))
        .style(move |_| container::Style {
            background: Some(Background::Color(chrome)),
            border: Border {
                color: Color { a: t, ..edge },
                width: 1.0,
                radius: 0.0.into(),
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35 * t),
                offset: iced::Vector::new(6.0, 0.0),
                blur_radius: 18.0,
            },
            ..container::Style::default()
        })
        .into()
    }

    /// The optional strip at the bottom: profile and connection on the left, grid size and state
    /// on the right.
    fn status_bar(&self, look: &Look) -> Element<'_, Msg> {
        let fg = if luma(look.chrome) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let soft = Color { a: 0.7, ..fg };
        let (left, right) = match self
            .workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
        {
            Some(p) => {
                let mut left = p.profile.clone();
                if let Some(l) = &p.label {
                    left = format!("{left}  {l}");
                }
                let state = crate::i18n::tr(if p.ended { "ended" } else { "connected" });
                let mut right = format!("{} \u{d7} {}   {state}", p.snapshot.cols, p.snapshot.rows);
                if self.settings.config.features.server_load
                    && let Some((r, cpu)) = self
                        .workspace
                        .active_pane()
                        .and_then(|id| self.load.get(&id))
                {
                    let cpu = cpu.map_or(String::new(), |c| format!("   CPU {c:.0}%"));
                    right = format!(
                        "{} {:.2}{cpu}   {} {:.0}%   {} {:.0}%   {right}",
                        crate::i18n::tr("load"),
                        r.load,
                        crate::i18n::tr("memory"),
                        r.memory,
                        crate::i18n::tr("disk"),
                        r.disk
                    );
                }
                (left, right)
            }
            None => (String::new(), String::new()),
        };
        let bar = row![
            text(left).size(12).color(soft).width(Fill),
            text(right).size(12).color(soft),
        ]
        .spacing(12);
        let chrome = look.chrome;
        let edge = look.divider;
        container(bar)
            .padding([4, 12])
            .width(Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                border: Border {
                    color: edge,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// A strip at the bottom with config problems or other notices; click to dismiss.
    fn banner(&self) -> Option<Element<'_, Msg>> {
        let mut lines: Vec<String> = self.problems.clone();
        lines.extend(self.notice.clone());
        for pane in &self.transfers {
            if let Some(p) = self
                .panes
                .get(pane)
                .and_then(|p| p.session.zmodem_progress())
            {
                let name = p.name.lock().map(|n| n.clone()).unwrap_or_default();
                let done = p.done.load(std::sync::atomic::Ordering::Relaxed);
                let total = p.total.load(std::sync::atomic::Ordering::Relaxed);
                let percent = (done * 100).checked_div(total).unwrap_or(0);
                lines.push(crate::i18n::trf(
                    "Transfer {}: {} of {} KiB ({}%)",
                    &[
                        &name,
                        &(done / 1024).to_string(),
                        &(total / 1024).to_string(),
                        &percent.to_string(),
                    ],
                ));
            }
        }
        if lines.is_empty() {
            return None;
        }
        let body = container(
            row![
                container(
                    crate::tokens::vscroll(text(lines.join("\n")).size(13)).height(Length::Shrink)
                )
                .width(Fill),
                button(icon(Icon::Close, 11.0).center())
                    .style(button::text)
                    .on_press(Msg::DismissNotice),
            ]
            .spacing(8),
        )
        .padding(10)
        .max_width(720)
        .max_height((self.window.height * 0.4).max(80.0))
        .style(crate::tokens::raised);
        Some(
            container(iced::widget::opaque(body))
                .width(Fill)
                .height(Fill)
                .align_bottom(Fill)
                .center_x(Fill)
                .padding(12)
                .into(),
        )
    }

    fn tab_strip(&self, look: &Look) -> Element<'_, Msg> {
        let vertical = matches!(
            self.settings.config.window.tab_position,
            TabPosition::Left | TabPosition::Right
        );
        let active = self.workspace.active_index();
        // The strip stays solid; only the terminal's own area is see-through.
        let (chrome, bg) = (look.chrome, Color { a: 1.0, ..look.bg });
        let fg = if luma(bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let dim = Color { a: 0.45, ..fg };
        // Many tabs share the strip, each narrower, so the buttons after them stay in reach.
        let tab_width = self.tab_width();
        let mut cells: Vec<Element<'_, Msg>> = Vec::new();
        for (i, tab) in self.workspace.tabs().iter().enumerate() {
            let selected = i == active && !self.settings_active;
            let hovered = self.hover_tab == Some(i);
            let title: String = tab.shown_title().chars().take(40).collect();
            let mut label = Row::new().spacing(8).align_y(iced::Center);
            // On macOS the number is shown at the right end as the shortcut (`⌘1`), as a
            // terminal's tabs do; elsewhere it stays at the left.
            let mac_strip = cfg!(target_os = "macos") && !vertical;
            let numbered = !self.settings.config.window.hide_tab_numbers;
            // A narrow tab keeps its room for the title.
            let roomy = tab_width >= HINT_MIN_TAB_WIDTH;
            let hint = mac_strip && numbered && roomy && i < 9;
            if numbered && !mac_strip && (vertical || roomy) {
                label = label.push(
                    text(format!("{}", i + 1))
                        .size(12)
                        .color(dim)
                        .width(18)
                        .center(),
                );
            }
            if tab.pinned {
                label = label.push(icon(Icon::Pin, 11.0).color(dim));
            }
            let mark = self.agent_mark(&tab.root.panes()).filter(|_| !selected);
            if let Some(mark) = mark {
                // An assistant: a ring while it works, a dot when it waits or has finished.
                let tk = crate::tokens::Tokens::for_background(bg);
                let (colour, filled) = match mark {
                    AgentMark::Working => (tk.accent, false),
                    AgentMark::Waiting => (tk.warning, true),
                    AgentMark::Done => (tk.success, true),
                };
                label = label.push(container(text("")).width(8).height(8).style(move |_| {
                    container::Style {
                        background: filled.then_some(Background::Color(colour)),
                        border: Border {
                            radius: 4.0.into(),
                            width: 1.5,
                            color: colour,
                        },
                        ..container::Style::default()
                    }
                }));
            } else if !selected && tab.root.panes().iter().any(|p| self.alerts.contains(p)) {
                // A dot: something rang the bell in this tab while you were elsewhere.
                let dot = crate::tokens::Tokens::for_background(bg).accent;
                label = label.push(container(text("")).width(8).height(8).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(dot)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                }));
            }
            // The title is clipped and fades out to the tab's colour on the right, so it never
            // runs under the buttons; they take their own room and show on hover.
            let held = self.tab_drag == Some(i);
            let tab_bg = if held {
                // The tab in the hand is lifted: a little lighter than the others.
                shifted(bg, 0.08)
            } else if selected {
                bg
            } else {
                mix_colour(
                    chrome,
                    shifted(chrome, 0.06),
                    self.anim.get(AnimKey::Tab(i)),
                )
            };
            let fade =
                container(text(""))
                    .width(64)
                    .height(Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Gradient(
                            iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                                .add_stop(0.0, Color { a: 0.0, ..tab_bg })
                                .add_stop(1.0, tab_bg)
                                .into(),
                        )),
                        ..container::Style::default()
                    });
            let facts = tab
                .root
                .panes()
                .iter()
                .find_map(|p| self.agent_facts.get(p))
                .filter(|f| self.settings.config.features.agent_info && !f.is_empty())
                .map(|f| {
                    text(f.as_str())
                        .size(11)
                        .color(dim)
                        .wrapping(iced::widget::text::Wrapping::None)
                });
            let title_text = container(
                Row::new()
                    .spacing(8)
                    .align_y(iced::Center)
                    .push(
                        text(title.clone())
                            .size(13)
                            .color(if selected { fg } else { Color { a: 0.7, ..fg } })
                            .wrapping(iced::widget::text::Wrapping::None),
                    )
                    .push(facts),
            )
            .width(Fill)
            .clip(true);
            // Like a browser: the whole title shows; the dots and the cross are laid over its
            // right end only while the pointer is on the tab (or it is the selected one), with
            // the title fading out beneath them.
            let tiny = |g: Icon, msg: Msg| -> Element<'_, Msg> {
                button(icon(g, 8.0).center().width(Fill).height(Fill))
                    .width(16)
                    .height(16)
                    .padding(0)
                    .style(tab_button(fg))
                    .on_press(msg)
                    .into()
            };
            let mut layers: Vec<Element<'_, Msg>> = vec![title_text.into()];
            if hovered {
                let mut controls = Row::new()
                    .spacing(2)
                    .push(tiny(Icon::Dots, Msg::TabMenu(i)));
                if !tab.pinned && !self.settings.config.window.hide_tab_close {
                    controls = controls.push(tiny(Icon::Close, Msg::CloseTab(i)));
                }
                layers.push(
                    container(fade)
                        .width(Fill)
                        .height(Fill)
                        .align_right(Fill)
                        .into(),
                );
                layers.push(
                    container(
                        container(controls)
                            .padding(iced::Padding::ZERO.left(4))
                            .style(move |_| container::Style {
                                background: Some(Background::Color(tab_bg)),
                                ..container::Style::default()
                            }),
                    )
                    .width(Fill)
                    .height(Fill)
                    .align_right(Fill)
                    .center_y(Fill)
                    .into(),
                );
            }
            label = label.push(iced::widget::Stack::with_children(layers).width(
                if self.settings.config.window.tab_width == "dynamic" {
                    Length::Shrink
                } else {
                    Fill
                },
            ));
            // The shortcut has room of its own beside the title; the dots and the cross take
            // its place while the pointer is on the tab.
            if hint && !hovered {
                label = label.push(text(format!("\u{2318}{}", i + 1)).size(12).color(dim));
            }
            let accent: Option<Color> = tab.color.as_deref().and_then(parse_hex);
            // A line along the whole bottom edge of the tab.
            let bar = |c: Color| {
                container(container(text("")).height(3.0).width(Fill).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(c)),
                        ..container::Style::default()
                    }
                }))
                .height(3.0)
                .width(Fill)
            };
            let activity = self.activity.contains(&tab.id) && !selected;
            let body = container(label)
                .padding([if vertical { 8 } else { 9 }, 10])
                .width(if self.settings.config.window.tab_width == "dynamic" {
                    Length::Shrink
                } else {
                    Fill
                })
                .height(if vertical { Length::Shrink } else { Fill })
                .align_y(iced::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tab_bg)),
                    border: Border {
                        radius: iced::border::top(8),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            let progress = tab
                .root
                .panes()
                .iter()
                .find_map(|p| self.progress.get(p).copied());
            // In a column of tabs the line appears only when it says something.
            let line: Option<Element<'_, Msg>> = match progress {
                Some(report) => Some(progress_bar(report, bg)),
                None if vertical && accent.is_none() && !activity => None,
                None => Some(
                    bar(accent.unwrap_or(if activity {
                        Color { a: 0.25, ..fg }
                    } else {
                        Color { a: 0.12, ..fg }
                    }))
                    .into(),
                ),
            };
            let stack_item: Element<'_, Msg> = Column::new().push(body).push(line).into();
            let tip = match mark {
                Some(AgentMark::Waiting) => format!(
                    "{}\n{}",
                    tab.shown_title(),
                    crate::i18n::tr("The assistant waits for your answer")
                ),
                Some(AgentMark::Done) => format!(
                    "{}\n{}",
                    tab.shown_title(),
                    crate::i18n::tr("The assistant has finished")
                ),
                _ => tab.shown_title().to_string(),
            };
            let stack_item: Element<'_, Msg> = if self.tab_drag.is_some() {
                stack_item
            } else {
                iced::widget::tooltip(
                    stack_item,
                    container(text(tip).size(12))
                        .padding([4, 8])
                        .style(crate::tokens::raised),
                    iced::widget::tooltip::Position::Bottom,
                )
                .gap(4)
                .into()
            };
            let cell = mouse_area(stack_item)
                .on_press(Msg::TabPress(i))
                .on_middle_press(Msg::CloseTab(i))
                .on_right_press(Msg::TabMenu(i))
                .on_enter(Msg::TabHover(i))
                .on_exit(Msg::TabLeave)
                .interaction(if held {
                    mouse::Interaction::Grabbing
                } else {
                    mouse::Interaction::Grab
                });
            cells.push(
                container(cell)
                    .width(
                        match (vertical, self.settings.config.window.tab_width.as_str()) {
                            (true, _) => Fill,
                            (false, "dynamic") => Length::Shrink,
                            // "fill" and "fixed": a short tab of a set width, like a browser's.
                            _ => Length::Fixed(tab_width),
                        },
                    )
                    .max_width(if vertical { f32::INFINITY } else { tab_width })
                    .into(),
            );
        }
        if self.settings_page.is_some() {
            let selected = self.settings_active;
            let n = self.workspace.tabs().len() + 1;
            let label = row![
                text(format!("{n}")).size(12).color(dim).width(18).center(),
                text(crate::i18n::tr("Settings"))
                    .size(13)
                    .color(if selected { fg } else { Color { a: 0.7, ..fg } })
                    .width(Fill),
                button(icon(Icon::Close, 8.0).center().width(Fill).height(Fill))
                    .width(16)
                    .height(16)
                    .padding(0)
                    .style(tab_button(fg))
                    .on_press(Msg::CloseSettings),
            ]
            .spacing(8)
            .align_y(iced::Center);
            let body = container(label)
                .padding([9, 10])
                .width(Fill)
                .height(Fill)
                .align_y(iced::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(if selected { bg } else { chrome })),
                    ..container::Style::default()
                });
            let bar = container(text(""))
                .height(if vertical { 0.0 } else { 4.0 })
                .width(Fill);
            cells.push(
                container(mouse_area(column![body, bar]).on_press(Msg::SettingsTabPress))
                    .width(if vertical {
                        Fill
                    } else {
                        Length::Fixed(tab_width)
                    })
                    .into(),
            );
        }
        let gear = crate::kit::hint(
            button(icon(Icon::Gear, 15.0).center())
                .width(32)
                .height(28)
                .padding(0)
                .style(flat(fg))
                .on_press(Msg::OpenSettings),
            "Settings",
            None,
        );
        let chat = self.settings.config.features.chat.then(|| {
            crate::kit::hint(
                button(icon(Icon::Chat, 14.0).center())
                    .width(32)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ToggleChat),
                "AI chat",
                None,
            )
        });
        let changes = self.settings.config.features.changes.then(|| {
            crate::kit::hint(
                button(icon(Icon::Diff, 14.0).center())
                    .width(32)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ToggleChanges),
                "Changes",
                None,
            )
        });
        let runbooks = self.settings.config.features.runbooks.then(|| {
            crate::kit::hint(
                button(icon(Icon::Book, 14.0).center())
                    .width(32)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ToggleRunbooks),
                "Runbooks",
                None,
            )
        });
        let controls = row![
            crate::kit::hint(
                button(icon(Icon::Plus, 13.0).center())
                    .width(30)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::NewTab),
                "New tab",
                None
            ),
            crate::kit::hint(
                button(icon(Icon::ChevronDown, 11.0).center())
                    .width(24)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ProfileMenu),
                "New with profile",
                None
            ),
        ]
        .spacing(2)
        .padding([0, 6])
        .align_y(iced::Center);
        let strip: Element<'_, Msg> = if vertical {
            let mut col = Column::new().spacing(1);
            for c in cells {
                col = col.push(c);
            }
            // Tabs on the left start below the window buttons, which lie over this corner.
            if self.settings.config.window.tab_position == TabPosition::Left {
                col = Column::new()
                    .push(container(text("")).height(self.buttons_height()))
                    .push(col);
            }
            container(
                col.push(controls)
                    .push(changes)
                    .push(runbooks)
                    .push(chat)
                    .push(gear),
            )
            .width(SIDE_TABS)
            .height(Fill)
            .padding(4)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                ..container::Style::default()
            })
            .into()
        } else {
            let mut r = Row::new().align_y(iced::Center).height(Fill);
            r = r.push(container(text("")).width(traffic_lights()));
            r = r.push(
                button(icon(Icon::Sidebar, 13.0).center())
                    .width(30)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::SidebarToggle),
            );
            for c in cells {
                r = r.push(c);
            }
            r = r.push(controls);
            // Empty strip space drags the window, as a title bar does.
            let drag = mouse_area(container(text("")).width(Fill).height(Fill))
                .on_press(Msg::DragWindow)
                .on_enter(Msg::TitleGrip(true))
                .on_exit(Msg::TitleGrip(false));
            container(
                r.push(drag)
                    .push(changes)
                    .push(runbooks)
                    .push(chat)
                    .push(container(gear).padding([0, 8])),
            )
            .width(Fill)
            .height(TAB_BAR)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                ..container::Style::default()
            })
            .into()
        };
        // The strip itself reports where the pointer is, so a held tab follows it whether or not
        // the window-wide pointer subscription is delivering.
        if vertical {
            strip
        } else {
            mouse_area(strip)
                .on_move(Msg::PointerMoved)
                .on_release(Msg::PointerReleased)
                .into()
        }
    }

    fn tab_menu_view(&self, index: usize) -> Element<'_, Msg> {
        let Some(tab) = self.workspace.tabs().get(index) else {
            return container(text("")).into();
        };
        let count = self.workspace.tabs().len();
        let is_ssh = self
            .panes
            .get(&tab.active)
            .is_some_and(|p| p.kind == "ssh" && !p.ended);
        let item = |label: &'static str, action: TabAction| -> Element<'_, Msg> {
            button(text(crate::i18n::tr(label)).size(13))
                .width(Fill)
                .padding([5, 10])
                .style(button::text)
                .on_press(Msg::TabAction(index, action))
                .into()
        };
        let line = || -> Element<'_, Msg> {
            container(text(""))
                .width(Fill)
                .height(1)
                .style(|t: &Theme| container::Style {
                    background: Some(Background::Color(Color {
                        a: 0.12,
                        ..t.palette().text
                    })),
                    ..container::Style::default()
                })
                .into()
        };
        let mut swatches = Row::new().spacing(6).padding([2, 10]);
        for (name, hex) in TAB_COLORS {
            let c = parse_hex(hex).unwrap_or(Color::WHITE);
            swatches = swatches.push(
                button(text(""))
                    .width(16)
                    .height(16)
                    .padding(0)
                    .style(move |t: &Theme, status| button::Style {
                        background: Some(Background::Color(c)),
                        border: Border {
                            radius: 8.0.into(),
                            width: if matches!(status, button::Status::Hovered) {
                                2.0
                            } else {
                                0.0
                            },
                            color: t.palette().text,
                        },
                        ..button::Style::default()
                    })
                    .on_press(Msg::TabAction(
                        index,
                        TabAction::Color(Some((*hex).to_string())),
                    )),
            );
            let _ = name;
        }
        swatches = swatches.push(
            button(text(crate::i18n::tr("none")).size(11))
                .padding([0, 6])
                .style(button::text)
                .on_press(Msg::TabAction(index, TabAction::Color(None))),
        );
        let mut col = Column::new()
            .spacing(1)
            .push(item("Rename", TabAction::Rename))
            .push(item("Duplicate", TabAction::Duplicate))
            .push(item(
                if tab.pinned { "Unpin" } else { "Pin" },
                TabAction::TogglePin,
            ));
        col = col
            .push(text(crate::i18n::tr("Color")).size(11).color(MUTED))
            .push(swatches);
        if is_ssh {
            col = col
                .push(line())
                .push(item("Open SFTP panel", TabAction::OpenSftp));
        }
        col = col
            .push(line())
            .push(item("Split side by side", TabAction::SplitColumns))
            .push(item("Split top and bottom", TabAction::SplitRows))
            .push(item("New terminal", TabAction::NewTerminal))
            .push(item("Open in new window", TabAction::NewWindow))
            .push(item("New with profile", TabAction::NewWithProfile))
            .push(line())
            .push(item("Close", TabAction::Close));
        if count > 1 {
            col = col.push(item("Close other tabs", TabAction::CloseOthers));
        }
        if index + 1 < count {
            col = col.push(item("Close tabs to the right", TabAction::CloseRight));
        }
        if index > 0 {
            col = col.push(item("Close tabs to the left", TabAction::CloseLeft));
        }
        col = col
            .push(line())
            .push(item("Copy current path", TabAction::CopyPath))
            .push(line())
            .push(item("Save as profile", TabAction::SaveAsProfile))
            .push(item("Save output to a file", TabAction::Export))
            .push(item("Type into all panes", TabAction::Broadcast));
        let (w, h) = (self.window.width, self.window.height);
        let position = self.settings.config.window.tab_position;
        let under_tab = if self.settings.config.window.tab_width == "dynamic" {
            // Tabs are as wide as their titles: the menu opens where the pointer is.
            self.pointer.x - 20.0
        } else {
            strip_lead() + self.tab_width() * index as f32
        };
        let (x, y, room) = match position {
            TabPosition::Top => (under_tab, TAB_BAR, h - TAB_BAR),
            TabPosition::Bottom => (under_tab, 0.0, h - TAB_BAR),
            TabPosition::Left | TabPosition::Right => {
                let y = self.buttons_height() * f32::from(position == TabPosition::Left)
                    + SIDE_ROW * index as f32;
                let x = if position == TabPosition::Left {
                    SIDE_TABS
                } else {
                    w - SIDE_TABS - MENU_WIDTH
                };
                (x, y.min(h - MENU_HEIGHT).max(4.0), h - 8.0)
            }
        };
        let menu = container(iced::widget::opaque(
            container(crate::tokens::vscroll(col).height(Length::Shrink))
                .padding(6)
                .width(MENU_WIDTH)
                .max_height((room - 4.0).max(120.0))
                .style(crate::tokens::raised),
        ));
        let backdrop = mouse_area(container(text("")).width(Fill).height(Fill))
            .on_press(Msg::CloseTabMenu)
            .on_right_press(Msg::CloseTabMenu);
        let placed = container(menu)
            .width(Fill)
            .height(Fill)
            .padding(iced::Padding {
                top: y,
                left: x.min(w - MENU_WIDTH - 8.0).max(0.0),
                bottom: if position == TabPosition::Bottom {
                    TAB_BAR
                } else {
                    0.0
                },
                right: 0.0,
            });
        let placed = if position == TabPosition::Bottom {
            placed.align_bottom(Fill)
        } else {
            placed
        };
        stack![backdrop, placed].into()
    }

    /// Profiles whose name or address contains the text, as (name, detail, kind).
    fn picker_matches(&self, query: &str) -> Vec<(String, String, String)> {
        let q = query.trim().to_lowercase();
        self.settings
            .all_profiles()
            .map(|(n, p)| {
                let detail = p
                    .host
                    .clone()
                    .or_else(|| p.program.clone())
                    .or_else(|| p.device.clone())
                    .unwrap_or_default();
                (n.clone(), detail, p.kind.clone())
            })
            .filter(|(n, d, _)| {
                q.is_empty() || n.to_lowercase().contains(&q) || d.to_lowercase().contains(&q)
            })
            .collect()
    }

    fn recent_file(&self) -> Option<PathBuf> {
        self.paths
            .as_ref()
            .map(|p| p.root().join("recent-profiles"))
    }

    fn history_file(&self) -> Option<PathBuf> {
        self.paths.as_ref().map(|p| p.root().join("history"))
    }

    fn load_history(&mut self) {
        if let Some(f) = self.history_file()
            && let Ok(Some(t)) = term_config::read_private(&f)
        {
            self.history = crate::history::History::from_text(&t);
        }
    }

    fn save_history(&self) {
        if let Some(f) = self.history_file() {
            let _ = term_config::write_private(&f, &self.history.to_text());
        }
    }

    fn load_recent(&mut self) {
        if let Some(f) = self.recent_file()
            && let Ok(Some(t)) = term_config::read_private(&f)
        {
            self.recent = t
                .lines()
                .map(str::to_string)
                .filter(|l| !l.is_empty())
                .take(5)
                .collect();
        }
    }

    fn save_recent(&self) {
        if let Some(f) = self.recent_file() {
            let _ = term_config::write_private(&f, &self.recent.join("\n"));
        }
    }

    /// Tabby-style picker: type to filter, or type an address to connect.
    /// The names the picker lists, in the order it shows them: recent, own profiles by group,
    /// then hosts from the SSH config.
    fn picker_order(&self) -> Vec<String> {
        let query = self.picker.trim();
        let all = self.picker_matches(query);
        let mut out: Vec<String> = Vec::new();
        if query.is_empty() {
            out.extend(
                self.recent
                    .iter()
                    .filter(|r| all.iter().any(|(n, _, _)| n == *r))
                    .cloned(),
            );
        }
        let own = |n: &String| self.settings.config.profiles.contains_key(n);
        let group_of = |n: &String| {
            self.settings
                .config
                .profiles
                .get(n)
                .and_then(|p| p.group.clone())
                .unwrap_or_default()
        };
        let mut mine: Vec<&(String, String, String)> =
            all.iter().filter(|(n, _, _)| own(n)).collect();
        mine.sort_by_key(|(n, _, _)| group_of(n));
        out.extend(mine.into_iter().map(|(n, _, _)| n.clone()));
        let is_agent = |n: &String| n.starts_with(term_config::AGENT_PROFILE_PREFIX);
        out.extend(
            all.iter()
                .filter(|(n, _, _)| is_agent(n))
                .map(|(n, _, _)| n.clone()),
        );
        out.extend(
            all.iter()
                .filter(|(n, _, _)| !own(n) && !is_agent(n))
                .map(|(n, _, _)| n.clone()),
        );
        out
    }

    fn profile_menu_view(&self) -> Element<'_, Msg> {
        // Lines are counted as they are built, in the order of `picker_order`.
        let line = std::cell::Cell::new(0_usize);
        let fg_c = if luma(self.look().bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let row_for =
            |name: String, detail: String, kind: String, recent: bool| -> Element<'_, Msg> {
                let selected = line.replace(line.get() + 1) == self.picker_sel;
                let is_agent = name.starts_with(term_config::AGENT_PROFILE_PREFIX);
                let shown = self.agent_of(&name).map_or_else(
                    || {
                        name.strip_suffix(term_config::SSH_CONFIG_SUFFIX)
                            .unwrap_or(&name)
                            .to_string()
                    },
                    |a| a.name.clone(),
                );
                let glyph = if is_agent {
                    Icon::Agent
                } else if recent {
                    Icon::Refresh
                } else if kind == "ssh" {
                    Icon::Server
                } else {
                    Icon::Terminal
                };
                button(
                    container(
                        row![
                            icon(glyph, 12.0).width(16).center().color(MUTED),
                            text(shown)
                                .size(13)
                                .wrapping(iced::widget::text::Wrapping::None),
                            text(detail)
                                .size(11)
                                .color(MUTED)
                                .wrapping(iced::widget::text::Wrapping::None),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .clip(true),
                )
                .width(Fill)
                .padding([5, 10])
                .style(move |_: &Theme, status| button::Style {
                    background: (selected
                        || matches!(status, button::Status::Hovered | button::Status::Pressed))
                    .then_some(Background::Color(Color {
                        a: if selected { 0.12 } else { 0.07 },
                        ..fg_c
                    })),
                    text_color: fg_c,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Msg::NewTabProfile(name))
                .into()
            };
        let heading = |t: &'static str| -> Element<'_, Msg> {
            container(
                text(crate::i18n::tr(t).to_uppercase())
                    .size(10)
                    .color(MUTED),
            )
            .padding(iced::Padding::ZERO.top(8).bottom(1).left(10))
            .into()
        };
        let query = self.picker.trim();
        let all = self.picker_matches(query);
        let mut list = Column::new().spacing(0);
        if query.is_empty() {
            let recents: Vec<_> = self
                .recent
                .iter()
                .filter_map(|r| all.iter().find(|(n, _, _)| n == r).cloned())
                .collect();
            if !recents.is_empty() {
                list = list.push(heading("Recent"));
                for (n, d, k) in recents {
                    list = list.push(row_for(n, d, k, true));
                }
                list = list.push(
                    button(
                        row![
                            icon(Icon::Trash, 12.0).width(16).center().color(MUTED),
                            text(crate::i18n::tr("Clear recent profiles")).size(13)
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .padding([5, 10])
                    .style(button::text)
                    .on_press(Msg::PickerClearRecent),
                );
            }
        }
        let mut by_group: std::collections::BTreeMap<String, Vec<(String, String, String)>> =
            std::collections::BTreeMap::new();
        for entry in all
            .iter()
            .filter(|(n, _, _)| self.settings.config.profiles.contains_key(n))
        {
            let group = self
                .settings
                .config
                .profiles
                .get(&entry.0)
                .and_then(|p| p.group.clone())
                .unwrap_or_default();
            by_group.entry(group).or_default().push(entry.clone());
        }
        let agents: Vec<_> = all
            .iter()
            .filter(|(n, _, _)| n.starts_with(term_config::AGENT_PROFILE_PREFIX))
            .cloned()
            .collect();
        let found = |heading: &str| -> Vec<(String, String, String)> {
            all.iter()
                .filter(|(n, _, _)| self.found_under(n) == Some(heading))
                .cloned()
                .collect()
        };
        let (imported, local) = (found(FROM_SSH_CONFIG), found(ON_THIS_COMPUTER));
        for (group, entries) in by_group {
            list = list.push(if group.is_empty() {
                heading("Profiles")
            } else {
                container(text(group.to_uppercase()).size(10).color(MUTED))
                    .padding(iced::Padding::ZERO.top(8).bottom(1).left(10))
                    .into()
            });
            for (n, d, k) in entries {
                list = list.push(row_for(n, d, k, false));
            }
        }
        if !agents.is_empty() {
            list = list.push(heading("AI agents"));
            for (n, d, k) in agents {
                list = list.push(row_for(n, d, k, false));
            }
        }
        for (title, entries) in [(FROM_SSH_CONFIG, imported), (ON_THIS_COMPUTER, local)] {
            if !entries.is_empty() {
                list = list.push(heading(title));
                for (n, d, k) in entries {
                    list = list.push(row_for(n, d, k, false));
                }
            }
        }
        if all.is_empty() {
            let hint = if profile_from_address(query).is_some() {
                crate::i18n::trf("Press Enter to connect to {}", &[query])
            } else {
                crate::i18n::tr("Nothing matches").to_string()
            };
            list = list.push(container(text(hint).size(13).color(MUTED)).padding(12));
        }
        let t = self.anim.get(AnimKey::Picker);
        let footer = container(
            text(crate::i18n::tr(
                "Up and Down to choose, Enter to open, Esc to close",
            ))
            .size(10)
            .color(MUTED),
        )
        .padding([4, 10]);
        let panel = container(
            column![
                crate::kit::text_input(
                    crate::i18n::tr("Choose a profile or type an address"),
                    &self.picker
                )
                .id(iced::widget::Id::new("picker"))
                .on_input(Msg::PickerInput)
                .on_submit(Msg::PickerSubmit)
                .size(13)
                .padding([6, 10]),
                crate::tokens::vscroll(list).height(Length::Shrink),
                footer,
            ]
            .spacing(4),
        )
        .padding(8)
        .width(400)
        .max_height(460)
        .style(move |theme: &Theme| {
            // Fades in as it slides down.
            let mut s = crate::tokens::raised(theme);
            s.border.radius = 12.0.into();
            s.background = s.background.map(|b| match b {
                Background::Color(c) => Background::Color(c.scale_alpha(t)),
                other => other,
            });
            s.border.color = s.border.color.scale_alpha(t);
            s.shadow.color = s.shadow.color.scale_alpha(t);
            s
        });
        container(panel)
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .padding(iced::Padding::ZERO.top(TAB_BAR + 8.0 - 14.0 * (1.0 - t)))
            .into()
    }

    /// The strip above an SSH pane: status dot, who and where, and what can be done.
    fn connection_bar<'a>(
        &'a self,
        id: PaneId,
        p: &'a Pane,
        width: f32,
        chrome: Color,
    ) -> Element<'a, Msg> {
        let fg = if luma(chrome) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        if let Some(player) = self.players.get(&id) {
            let bar = crate::replay::bar(id, player, width, fg).map(Msg::Replay);
            return mouse_area(
                container(bar)
                    .width(Length::Fixed(width))
                    .height(Length::Fixed(CONN_BAR))
                    .align_y(iced::Center)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(chrome)),
                        ..container::Style::default()
                    }),
            )
            .on_enter(Msg::OverPlayer(true))
            .on_exit(Msg::OverPlayer(false))
            .into();
        }
        let (dot, state) = if p.ended {
            (crate::tokens::DANGER, crate::i18n::tr("disconnected"))
        } else {
            (crate::tokens::OK, crate::i18n::tr("connected"))
        };
        // In a narrow pane the buttons keep their pictures and drop the words.
        let wide = width >= CONN_WORDS_WIDTH;
        let word = move |t: &'static str| wide.then(|| text(crate::i18n::tr(t)).size(12));
        let mut r = Row::new()
            .spacing(8)
            .align_y(iced::Center)
            .push(icon(Icon::Grip, 13.0).color(Color { a: 0.4, ..fg }))
            .push(
                container(text(""))
                    .width(8)
                    .height(8)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dot)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
            )
            // The name and the state take what the buttons leave, and are cut there: with the
            // room given to them first, the buttons of a narrow pane fell off its edge.
            .push(
                container(
                    Row::new()
                        .spacing(8)
                        .align_y(iced::Center)
                        .push(
                            text(p.label.clone().unwrap_or_default())
                                .size(13)
                                .wrapping(iced::widget::text::Wrapping::None),
                        )
                        .push(wide.then(|| {
                            text(state)
                                .size(12)
                                .color(Color { a: 0.5, ..fg })
                                .wrapping(iced::widget::text::Wrapping::None)
                        })),
                )
                .width(Fill)
                .clip(true),
            );
        // Only once there is something to run: an empty menu is a button that does nothing.
        if !crate::quick::all(&self.settings.config).is_empty() {
            let commands = button(
                Row::new()
                    .push(icon(Icon::Play, 11.0))
                    .push(word("Commands"))
                    .spacing(6)
                    .align_y(iced::Center),
            )
            .padding([3, 8])
            .style(flat(fg))
            .on_press(Msg::QuickMenu(id));
            r = r.push(if self.quick_menu == Some(id) {
                commands.into()
            } else {
                crate::kit::hint(
                    commands,
                    "Commands",
                    Some("Send a saved command to this pane"),
                )
            });
        }
        if p.ended {
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Refresh, 11.0))
                        .push(word("Reconnect"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(flat(fg))
                .on_press(Msg::Reconnect(id)),
                "Reconnect",
                Some("Open the connection again"),
            ));
        }
        if self.is_production(id) {
            r = r.push(
                text(crate::i18n::tr("PRODUCTION"))
                    .size(11)
                    .color(crate::tokens::DANGER),
            );
        }
        if p.kind == "ssh" && !p.ended {
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Terminal, 11.0))
                        .push(word("Agent"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 10])
                .style(flat(fg))
                .on_press(Msg::ServerAgentOpen(id)),
                "Agent",
                Some("Give the model a task on this server"),
            ));
        }
        if p.kind == "ssh" && !p.ended {
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Agent, 11.0))
                        .push(word("Check server"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(flat(fg))
                .on_press(Msg::ServerCheck(id)),
                "Check server",
                Some("Look over its state and ask the model what is wrong"),
            ));
        }
        if p.kind == "ssh" && !p.ended {
            let open = self.sftp.contains_key(&id);
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Folder, 11.0))
                        .push(word("SFTP"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(move |t: &Theme, s| {
                    let mut st = flat(fg)(t, s);
                    if open {
                        st.background = Some(Background::Color(Color { a: 0.16, ..fg }));
                    }
                    st
                })
                .on_press(Msg::SftpToggle(id)),
                "SFTP",
                Some("Files on the server"),
            ));
        }
        if p.kind == "ssh" && !p.ended {
            let open = self.ports.contains_key(&id);
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Plug, 11.0))
                        .push(word("Ports"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(move |t: &Theme, s| {
                    let mut st = flat(fg)(t, s);
                    if open {
                        st.background = Some(Background::Color(Color { a: 0.16, ..fg }));
                    }
                    st
                })
                .on_press(Msg::PortsToggle(id)),
                "Ports",
                Some("Forward ports through this connection"),
            ));
        }
        let pinned = self
            .workspace
            .tabs()
            .iter()
            .any(|t| t.pinned && t.root.panes().contains(&id));
        r = r.push(crate::kit::hint(
            button(
                Row::new()
                    .push(icon(Icon::Pin, 11.0))
                    .push(word(if pinned { "Unpin" } else { "Pin" }))
                    .spacing(6)
                    .align_y(iced::Center),
            )
            .padding([3, 8])
            .style(flat(fg))
            .on_press(Msg::TogglePinPane(id)),
            if pinned { "Unpin" } else { "Pin" },
            Some("A pinned tab stays at the front and is not closed by accident"),
        ));
        container(r)
            .width(Length::Fixed(width))
            .height(Length::Fixed(CONN_BAR))
            .padding([0, 12])
            .align_y(iced::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                ..container::Style::default()
            })
            .into()
    }

    /// The menu of quick commands, and how wide it is: as wide as what is in it. A long list goes
    /// in two columns when the pane has room for them.
    /// The categories of the commands menu.
    fn quick_groups(&self) -> (Vec<term_config::QuickCommand>, Vec<crate::quick::Group>) {
        let commands = crate::quick::all(&self.settings.config);
        let mut groups = crate::quick::groups(&self.settings.config, &commands);
        groups.retain(|g| !g.commands.is_empty());
        // What the server has comes first; your own categories count as had.
        if let Some(found) = self.quick_menu.and_then(|p| self.tools.get(&p)) {
            groups.sort_by_key(|g| !has(found, &g.id));
        }
        (commands, groups)
    }

    /// Asks an SSH server which tools it has, once for a pane.
    fn ask_tools(&self, pane: PaneId) -> Task<Msg> {
        if !self.settings.config.features.server_tools || self.tools.contains_key(&pane) {
            return Task::none();
        }
        let Some(t) = self.ssh_transport(pane) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let ssh = t.as_any()?.downcast_ref::<term_ssh::SshTransport>()?;
                    let out = ssh.exec(crate::quick::PROBE).ok()?;
                    Some(crate::quick::present(&out))
                })
                .await
                .ok()
                .flatten()
            },
            move |found| Msg::Tools(pane, found),
        )
    }

    /// The last command of a pane with what it printed, secrets hidden, for the model.
    fn failed_command(&self, pane: PaneId) -> Option<String> {
        let code = self.failed.get(&pane)?;
        let p = self.panes.get(&pane)?;
        let blocks = p.session.command_blocks().ok()?;
        let i = blocks.iter().rposition(|b| !b.running)?;
        let command = p.session.command_text(i).ok().flatten().unwrap_or_default();
        let output = p.session.output_text(i).ok().flatten().unwrap_or_default();
        let text = format!("$ {command}\n{output}\n\nThe command ended with code {code}.");
        let text = crate::redact::redact(&text);
        let skip = text.chars().count().saturating_sub(24_000);
        Some(text.chars().skip(skip).collect())
    }

    /// The id of the open category; empty when all are closed.
    fn open_category(&self) -> String {
        match &self.quick_group {
            Some(id) => id.clone(),
            None => self
                .quick_groups()
                .1
                .first()
                .map(|g| g.id.clone())
                .unwrap_or_default(),
        }
    }

    /// Unfolds the open category and folds the others, a little at each frame.
    fn aim_groups(&mut self) {
        if self.quick_menu.is_none() {
            for i in 0..64 {
                if self.anim.get(AnimKey::Group(i)) > 0.0 {
                    self.anim.aim(AnimKey::Group(i), 0.0);
                }
            }
            return;
        }
        let open = self.open_category();
        for (i, group) in self.quick_groups().1.iter().enumerate() {
            let target = if group.id == open { 1.0 } else { 0.0 };
            if target > 0.0 || self.anim.get(AnimKey::Group(i)) > 0.0 {
                self.anim.aim(AnimKey::Group(i), target);
            }
        }
    }

    /// The open commands menu and where it goes in the window: under the bar of its pane.
    fn quick_menu_layer(&self) -> Option<(Element<'_, Msg>, f32, f32)> {
        let id = self.quick_menu?;
        if self.settings_active {
            return None;
        }
        let tab = self.workspace.active_tab()?;
        let area = self.area();
        let r = match self.maximized {
            Some(m) if m == id => area,
            _ => {
                let placed = tab.root.layout(area, GAP);
                placed.iter().find(|(p, _)| *p == id)?.1
            }
        };
        let bar = if self.panes.get(&id)?.label.is_some() {
            CONN_BAR
        } else {
            0.0
        };
        let (left, mut top) = self.origin();
        if self.settings.config.window.tab_position == TabPosition::Left {
            top += self.title_inset();
        }
        let (menu, width) = self.quick_menu_view(id, r.w - 16.0);
        let menu = iced::widget::opaque(
            container(crate::tokens::vscroll(menu).height(Length::Shrink))
                .padding(6)
                .width(width)
                .max_height((r.h - bar - 16.0).max(40.0))
                .style(crate::tokens::raised),
        );
        let x = left + (r.x + r.w - width - 8.0).max(r.x);
        Some((menu, x, top + r.y + bar + 4.0))
    }

    /// The commands of a pane by category, one category unfolded, and how wide that is.
    fn quick_menu_view(&self, id: PaneId, room: f32) -> (Element<'_, Msg>, f32) {
        /// About the width of a letter of the terminal font at the size used here.
        const LETTER: f32 = 7.3;
        /// The name, the gap after it and the padding around a line.
        const AROUND: f32 = 34.0;
        /// The height of one command, fixed so that a category unfolds by plain arithmetic.
        const LINE: f32 = 25.0;
        let (commands, groups) = self.quick_groups();
        let measure = |part: &[usize]| {
            let names = part
                .iter()
                .map(|&i| short_name(&commands[i].name).chars().count());
            let name = (names.max().unwrap_or(0) as f32 * 8.0).clamp(24.0, 190.0);
            let lengths = part.iter().map(|&i| commands[i].command.chars().count());
            let command = lengths.max().unwrap_or(0).clamp(8, 46) as f32 * LETTER;
            (name, command)
        };
        // One column as wide as the longest line of any category: the menu keeps its width as
        // they open and close, with no empty half beside a short one.
        let everything: Vec<usize> = (0..commands.len()).collect();
        let (name_width, command) = measure(&everything);
        let width = (name_width + command + AROUND).min(room - 12.0).max(1.0);
        let fits = ((width - name_width - AROUND) / LETTER).max(8.0) as usize;
        let tk = crate::kit::tk(&self.theme());
        let no_wrap = iced::widget::text::Wrapping::None;
        let open = self.open_category();
        let line_of = |i: usize| -> Element<'_, Msg> {
            let q = &commands[i];
            let mut lines = q.command.lines();
            let mut first = lines.next().unwrap_or_default().to_string();
            let more = lines.next().is_some();
            if first.chars().count() > fits {
                first = first.chars().take(fits - 1).collect();
                first.push('…');
            } else if more {
                first.push_str(" …");
            }
            button(
                row![
                    container(text(short_name(&q.name)).size(13).wrapping(no_wrap))
                        .width(name_width)
                        .clip(true),
                    container(
                        iced::widget::rich_text(crate::answer::shell_spans(&first, tk, self.font,))
                            .size(12)
                            .wrapping(no_wrap),
                    )
                    .width(Fill)
                    .clip(true),
                ]
                .spacing(12)
                .align_y(iced::Center),
            )
            .width(Fill)
            .height(LINE)
            .padding([4, 10])
            .style(button::text)
            .on_press(Msg::QuickRun(id, i))
            .into()
        };
        let search = crate::kit::text_input(crate::i18n::tr("Search commands"), &self.quick_query)
            .id(quick_search_id())
            .on_input(Msg::QuickQuery)
            .on_submit(Msg::QuickFirst)
            .size(13)
            .padding([6, 10]);
        let mut menu = Column::new().spacing(2).width(Fill).push(search);
        // While something is typed: one list of what matches, whatever its category.
        if !self.quick_query.trim().is_empty() {
            let found = matching(&commands, &self.quick_query);
            if found.is_empty() {
                menu = menu.push(
                    container(
                        text(crate::i18n::tr("Nothing matches."))
                            .size(12)
                            .color(tk.text_muted),
                    )
                    .padding([6, 10]),
                );
            }
            for i in found.into_iter().take(30) {
                menu = menu.push(line_of(i));
            }
            return (menu.into(), width + 12.0);
        }
        let found = self.tools.get(&id);
        for (n, group) in groups.into_iter().enumerate() {
            let is_open = group.id == open;
            let chevron = if is_open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            let ink = if is_open {
                tk.accent
            } else if found.is_some_and(|f| !has(f, &group.id)) {
                tk.text_muted
            } else {
                tk.text_primary
            };
            menu = menu.push(
                button(
                    row![
                        icon(chevron, 11.0).color(ink),
                        text(group.title.clone()).size(13).color(ink).width(Fill),
                        text(group.commands.len().to_string())
                            .size(11)
                            .color(tk.text_muted),
                    ]
                    .spacing(8)
                    .align_y(iced::Center),
                )
                .width(Fill)
                .padding([5, 10])
                .style(crate::kit::ghost)
                .on_press(Msg::QuickGroup(group.id.clone())),
            );
            let unfolded = self.anim.get(AnimKey::Group(n));
            if unfolded <= 0.0 {
                continue;
            }
            let rows = group.commands.len();
            let mut column = Column::new().width(Fill);
            for i in group.commands {
                column = column.push(line_of(i));
            }
            menu = menu.push(
                container(column)
                    .width(Fill)
                    .height(Length::Fixed(rows as f32 * LINE * unfolded))
                    .clip(true),
            );
        }
        (menu.into(), width + 12.0)
    }

    fn panes_view(&self, size: Size) -> Element<'_, Msg> {
        let look = self.look();
        let Some(tab) = self.workspace.active_tab() else {
            return center(text(crate::i18n::tr("No tabs"))).into();
        };
        let area = Rect::new(0.0, 0.0, size.width, size.height);
        let overlay = self.overlay_open() || self.profile_menu;
        let t = &self.settings.config.terminal;
        let mut layers: Vec<Element<'_, Msg>> = Vec::new();
        // Cards over the panes (the transfer card, the ports window): drawn last, over the text.
        let mut floating: Vec<Element<'_, Msg>> = Vec::new();
        let many = tab.root.panes().len() > 1;
        let mut placed = tab.root.layout(area, GAP);
        // A maximized pane takes the whole area; the others wait, hidden.
        if let Some(m) = self.maximized
            && placed.iter().any(|(id, _)| *id == m)
        {
            placed = vec![(m, area)];
        }
        for (id, r) in placed {
            let Some(p) = self.panes.get(&id) else {
                continue;
            };
            let r = if p.label.is_some() {
                layers.push(
                    pin(self.connection_bar(id, p, r.w, look.chrome))
                        .x(r.x)
                        .y(r.y)
                        .into(),
                );
                Rect::new(r.x, r.y + CONN_BAR, r.w, (r.h - CONN_BAR).max(1.0))
            } else {
                r
            };
            // Text is selected: two small buttons appear at the right edge to explain it or to
            // suggest a fix, so a confusing piece of output is one gesture away from an answer.
            let selected = p
                .selection
                .is_some_and(|sel| !sel.is_empty() && !self.settings_active)
                && p.selection_done;
            if self.workspace.active_pane() == Some(id)
                && selected
                && self.ask_ai.is_none()
                && self.ai_answer.is_none()
                && self.ai_detail.is_none()
            {
                // Right by the end of the selection: below its last cell, or above its first one
                // when there is no room below; sideways it follows the end of the text.
                let offset = p.snapshot.display_offset as i32;
                let (first, last) = p.selection.map_or(((0, 0), (0, 0)), |sel| sel.ordered());
                let (w, h) = (self.metrics.width, self.metrics.height);
                let below = r.y + (last.0 + offset + 1) as f32 * h + 10.0;
                let above = r.y + (first.0 + offset) as f32 * h - 42.0;
                let y = if below + 42.0 <= r.y + r.h {
                    below
                } else {
                    above.max(r.y)
                };
                let x = (r.x + last.1 as f32 * w - 20.0)
                    .min(r.x + r.w - 190.0)
                    .max(r.x);
                let label = |name: &'static str| -> Element<'_, Msg> {
                    row![
                        icon(Icon::Agent, 11.0),
                        text(crate::i18n::tr(name)).size(12)
                    ]
                    .spacing(6)
                    .align_y(iced::Center)
                    .into()
                };
                let mut buttons = vec![
                    (label("Explain"), Msg::AiScreen(id, false)),
                    (label("Fix"), Msg::AiScreen(id, true)),
                    (
                        crate::kit::hint(icon(Icon::ChevronDown, 12.0), "More detail", None),
                        Msg::AiDetail(id),
                    ),
                ];
                if self.settings.config.features.read_aloud {
                    buttons.push((
                        text(crate::i18n::tr("Read")).size(12).into(),
                        Msg::ReadAloud(id),
                    ));
                }
                floating.push(
                    pin(mouse_area(crate::segments::segmented(buttons)).on_press(Msg::Noop))
                        .x(x)
                        .y(y)
                        .into(),
                );
            }
            if let Some(d) = self.ai_detail.as_ref().filter(|d| d.pane == id) {
                let (width, height) = (400.0_f32.min(r.w - 16.0).max(240.0), 176.0);
                let at = p.selection.filter(|_| selected).map(|sel| sel.ordered().1);
                let (x, y) = match at {
                    Some((line, col)) => {
                        let row = (line + p.snapshot.display_offset as i32 + 1) as f32;
                        (
                            r.x + col as f32 * self.metrics.width - 20.0,
                            r.y + row * self.metrics.height + 10.0,
                        )
                    }
                    None => (r.x + r.w - width - 8.0, r.y + r.h - height - 8.0),
                };
                floating.push(
                    pin(iced::widget::opaque(detail_box(d, width)))
                        .x(x.min(r.x + r.w - width - 8.0).max(r.x))
                        .y(y.min(r.y + r.h - height - 8.0).max(r.y))
                        .into(),
                );
            }
            if p.session.is_recording() {
                floating.push(
                    pin(container(
                        row![
                            container(text(""))
                                .width(8)
                                .height(8)
                                .style(|_| container::Style {
                                    background: Some(Background::Color(crate::tokens::DANGER)),
                                    border: Border {
                                        radius: 4.0.into(),
                                        ..Border::default()
                                    },
                                    ..container::Style::default()
                                }),
                            text(crate::i18n::tr("Recording")).size(12),
                            button(text(crate::i18n::tr("Stop")).size(12))
                                .padding([3, 10])
                                .style(crate::kit::secondary)
                                .on_press(Msg::ToggleRecord(id)),
                        ]
                        .spacing(10)
                        .align_y(iced::Center),
                    )
                    .padding([6, 12])
                    .style(crate::tokens::raised))
                    .x((r.x + r.w - 190.0).max(r.x))
                    .y(r.y + 8.0)
                    .into(),
                );
            }
            // The rest of a command you ran before, in grey after the cursor.
            if self.workspace.active_pane() == Some(id)
                && !self.settings_active
                && p.snapshot.display_offset == 0
                && let (Some(rest), Some(cur)) = (&p.suggestion, p.snapshot.cursor)
            {
                let (w, h) = (self.metrics.width, self.metrics.height);
                floating.push(
                    pin(text(rest.clone())
                        .font(self.font)
                        .size(self.settings.config.appearance.font_size + self.zoom)
                        .color(Color {
                            a: 0.4,
                            ..crate::tokens::Tokens::for_background(look.bg).text_primary
                        }))
                    .x(r.x + cur.col as f32 * w)
                    .y(r.y + cur.row as f32 * h)
                    .into(),
                );
            }
            // Drawn with the cards over the panes: pushed here into `layers` it lay under this
            // pane's own background and text.
            if let Some(code) = self.failed.get(&id)
                && !overlay
                && !p.snapshot.modes.alt_screen
            {
                let chip = container(
                    row![
                        button(
                            row![
                                icon(Icon::Bug, 11.0).color(crate::tokens::DANGER),
                                text(crate::i18n::trf(
                                    "Code {}: what went wrong?",
                                    &[&code.to_string()]
                                ))
                                .size(12),
                            ]
                            .spacing(6)
                            .align_y(iced::Center),
                        )
                        .padding([3, 8])
                        .style(crate::kit::ghost)
                        .on_press(Msg::ExplainFailed(id)),
                        button(icon(Icon::Close, 10.0))
                            .padding([3, 6])
                            .style(crate::kit::ghost)
                            .on_press(Msg::DismissFailed(id)),
                    ]
                    .spacing(2),
                )
                .padding(3)
                .width(Length::Fixed(250.0))
                .style(crate::tokens::raised);
                floating.push(
                    pin(iced::widget::opaque(chip))
                        .x((r.x + r.w - 262.0).max(r.x))
                        .y((r.y + r.h - 38.0).max(r.y))
                        .into(),
                );
            }
            if let Some(card) = self.sftp.get(&id).and_then(sftp_panel::Panel::card) {
                let fg = crate::tokens::Tokens::for_background(look.bg).text_primary;
                let w = 380.0_f32.min(r.w - 20.0);
                floating.push(
                    pin(sftp_panel::toast(&card, fg))
                        .x(r.x + (r.w - w) / 2.0)
                        .y(r.y + 10.0)
                        .into(),
                );
            }
            let r = if let Some(panel) = self.sftp.get(&id) {
                let h = (r.h * sftp_panel::HEIGHT_SHARE)
                    .max(sftp_panel::MIN_HEIGHT)
                    .min(r.h * 0.8);
                let fg = if luma(look.bg) > 0.5 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
                // Over the text, so that lines the pane has not yet given up stay under it.
                floating.push(
                    pin(iced::widget::opaque(
                        container(
                            sftp_panel::view(panel, fg, look.chrome, (r.w, h))
                                .map(move |m| Msg::Sftp(id, m)),
                        )
                        .width(r.w),
                    ))
                    .x(r.x)
                    .y(r.y + r.h - h)
                    .into(),
                );
                Rect::new(r.x, r.y, r.w, (r.h - h).max(1.0))
            } else {
                r
            };
            if let Some(panel) = self.ports.get(&id) {
                let w = ports_panel::WIDTH.min(r.w - 20.0);
                let fg = crate::tokens::Tokens::for_background(look.bg).text_primary;
                let forwards = self
                    .ssh_transport(id)
                    .and_then(|t| {
                        t.as_any()
                            .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                            .map(term_ssh::SshTransport::forwards)
                    })
                    .unwrap_or_default();
                // A click anywhere else closes it; it is drawn over everything, solid.
                floating.push(
                    mouse_area(container(text("")).width(Fill).height(Fill))
                        .on_press(Msg::Ports(id, ports_panel::Msg::Close))
                        .into(),
                );
                floating.push(
                    pin(mouse_area(
                        container(
                            ports_panel::view(panel, forwards, fg, r.h - 20.0)
                                .map(move |m| Msg::Ports(id, m)),
                        )
                        .width(w),
                    )
                    // Presses on the window itself stay on it.
                    .on_press(Msg::Noop))
                    .x(r.x + (r.w - w) / 2.0)
                    .y(r.y + 10.0)
                    .into(),
                );
            }
            let (matches, current): (&[Match], Option<usize>) = match &self.search {
                Some(s) if s.pane == id => (&s.matches, s.current),
                _ => (&[], None),
            };
            let scheme = self.settings.scheme_for(&p.profile);
            let picture = {
                let a = &self.settings.config.appearance;
                (!a.background_image.is_empty()).then(|| a.background_image.clone())
            };
            // The keys go to this pane.
            let typing = id == tab.active
                && !overlay
                && !((self.chat.focused || self.runbooks.focused) && self.chat_dock() > 0.0)
                && !(self.in_player && self.players.contains_key(&id));
            let view = TerminalView {
                opacity: if picture.is_some() {
                    self.settings.config.appearance.background_cover
                } else {
                    self.settings.config.appearance.opacity
                },
                snapshot: &p.snapshot,
                metrics: self.metrics,
                selection: p.selection,
                font: self.font,
                cursor_color: palette_of(scheme, 1.0).cursor,
                selection_color: Rgb {
                    r: scheme.selection.r,
                    g: scheme.selection.g,
                    b: scheme.selection.b,
                },
                focused: typing,
                bindings: &self.bindings,
                right_click_paste: t.right_click_paste,
                middle_click_paste: true,
                ligatures: self.settings.config.appearance.ligatures,
                cursor_shape: match t.cursor.as_str() {
                    "block" => Some(term_core::CursorShape::Block),
                    "beam" => Some(term_core::CursorShape::Beam),
                    "underline" => Some(term_core::CursorShape::Underline),
                    _ => None,
                },
                cursor_on: self.blink_on || !t.cursor_blink,
                word_separators: &t.word_separators,
                weights: font_weights(&self.settings.config.appearance),
                matches,
                current_match: current,
            };
            // The pane's own background fills the whole rectangle; the text sits inside the padding.
            let pad = (t.padding as f32).min(r.w / 4.0).min(r.h / 4.0);
            let pane_bg = Color {
                a: self.settings.config.appearance.opacity,
                ..rgb(scheme.background)
            };
            layers.push(
                pin(container(text(""))
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(pane_bg)),
                        ..container::Style::default()
                    }))
                .x(r.x)
                .y(r.y)
                .into(),
            );
            if let Some(path) = picture {
                layers.push(
                    pin(iced::widget::image(path)
                        .width(Length::Fixed(r.w))
                        .height(Length::Fixed(r.h))
                        .content_fit(iced::ContentFit::Cover))
                    .x(r.x)
                    .y(r.y)
                    .into(),
                );
            }
            // Marks of the commands, in the space left of the text.
            if pad >= 6.0 && !p.blocks.is_empty() && !p.snapshot.modes.alt_screen {
                let gutter = Canvas::new(Gutter {
                    blocks: &p.blocks,
                    row: self.metrics.height,
                    ok: crate::tokens::OK,
                    failed: crate::tokens::DANGER,
                    other: crate::tokens::WARNING,
                })
                .width(Length::Fixed(pad))
                .height(Length::Fixed(r.h - 2.0 * pad));
                let gutter: Element<'_, term_ui::Pressed> = gutter.into();
                layers.push(
                    pin(gutter.map(move |m| Msg::CopyBlock(id, m.0)))
                        .x(r.x)
                        .y(r.y + pad)
                        .into(),
                );
            }
            let canvas: Element<'_, TermMessage> = Canvas::new(view)
                .width(Length::Fixed(r.w - 2.0 * pad))
                .height(Length::Fixed(r.h - 2.0 * pad))
                .into();
            let keyboard = t.input_method && typing;
            if keyboard && let Some(c) = &p.snapshot.cursor {
                let cell = iced::Rectangle::new(
                    Point::new(
                        c.col as f32 * self.metrics.width,
                        c.row as f32 * self.metrics.height,
                    ),
                    Size::new(self.metrics.width, self.metrics.height),
                );
                let ime = term_ui::ImeInput::new(cell, move |text| {
                    Msg::Term(id, TermMessage::Input(text.into_bytes()))
                });
                layers.push(pin(ime).x(r.x + pad).y(r.y + pad).into());
            }
            layers.push(
                pin(canvas.map(move |m| Msg::Term(id, m)))
                    .x(r.x + pad)
                    .y(r.y + pad)
                    .into(),
            );
            // The command being read, kept in view: a press goes to where it was typed.
            if let Some(command) = &p.above {
                let strip = button(
                    text(format!("↑ {}", visible(command)))
                        .font(Font::MONOSPACE)
                        .size(self.metrics.font_size * 0.9)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .width(Length::Fixed((r.w - 2.0 * pad).max(0.0)))
                // Down to the end of the first row, so that no line is left cut in half.
                .height(Length::Fixed(pad + self.metrics.height))
                .padding([(pad / 2.0).floor(), 6.0])
                .clip(true)
                .style(crate::kit::secondary)
                .on_press(Msg::JumpToCommand(
                    id,
                    p.blocks.first().map_or(0, |b| b.index),
                ));
                layers.push(pin(strip).x(r.x + pad).y(r.y).into());
            }
            if many && id != tab.active {
                // The other panes sit back: darker, with no frame anywhere.
                let veil = Color::BLACK.scale_alpha(if luma(look.bg) > 0.5 { 0.14 } else { 0.32 });
                layers.push(
                    pin(container(text(""))
                        .width(Length::Fixed(r.w))
                        .height(Length::Fixed(r.h))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(veil)),
                            ..container::Style::default()
                        }))
                    .x(r.x)
                    .y(r.y)
                    .into(),
                );
            }
        }
        let divider = look.divider;
        // The line takes the scheme's own colours: faint at rest, the scheme's text colour
        // (softened) under the pointer or while dragging.
        let accent = crate::tokens::Tokens::for_background(look.bg).text_secondary;
        for (i, d) in tab.root.dividers(area, GAP).into_iter().enumerate() {
            let interaction = match d.split {
                Split::Columns => mouse::Interaction::ResizingHorizontally,
                Split::Rows => mouse::Interaction::ResizingVertically,
            };
            // The gap is the hit area; a thin rounded line sits in its middle and lights up in the
            // accent colour under the pointer or while dragging.
            let colour = mix_colour(divider, accent, self.anim.get(AnimKey::Divider(i)));
            let vertical_line = matches!(d.split, Split::Columns);
            let line = container(text(""))
                .width(if vertical_line {
                    2.0
                } else {
                    d.rect.w.min(d.rect.w)
                })
                .height(if vertical_line { d.rect.h } else { 2.0 })
                .style(move |_| container::Style {
                    background: Some(Background::Color(colour)),
                    border: Border {
                        radius: 1.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            let bar = container(line)
                .width(Length::Fixed(d.rect.w))
                .height(Length::Fixed(d.rect.h))
                .center_x(Length::Fixed(d.rect.w))
                .center_y(Length::Fixed(d.rect.h));
            layers.push(
                pin(mouse_area(bar)
                    .on_press(Msg::DividerPress(i))
                    .on_enter(Msg::DividerHover(Some(i)))
                    .on_exit(Msg::DividerHover(None))
                    .interaction(interaction))
                .x(d.rect.x)
                .y(d.rect.y)
                .into(),
            );
        }
        layers.extend(floating);
        let bg = look.bg;
        container(stack(layers))
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                ..container::Style::default()
            })
            .into()
    }

    fn search_bar<'a>(&'a self, s: &'a Search) -> Element<'a, Msg> {
        let count = match s.current {
            _ if s.error.is_some() => crate::i18n::tr("bad pattern").into(),
            Some(i) => format!("{}/{}", i + 1, s.matches.len()),
            None if s.query.is_empty() => String::new(),
            None => crate::i18n::tr("no matches").into(),
        };
        let bar = container(
            row![
                crate::kit::text_input(crate::i18n::tr("Find in scrollback"), &s.query)
                    .id(search_id())
                    .on_input(Msg::SearchInput)
                    .on_submit(Msg::SearchNext)
                    .width(220),
                text(count)
                    .size(13)
                    .width(96)
                    .wrapping(iced::widget::text::Wrapping::None),
                crate::kit::hint(
                    button(icon(Icon::ArrowUp, 12.0).center())
                        .style(crate::kit::ghost)
                        .on_press(Msg::SearchPrev),
                    "Previous match",
                    None
                ),
                crate::kit::hint(
                    button(icon(Icon::ArrowDown, 12.0).center())
                        .style(crate::kit::ghost)
                        .on_press(Msg::SearchNext),
                    "Next match",
                    None
                ),
                crate::kit::hint(
                    button(text("Aa").size(13))
                        .style(switch_style(s.case_sensitive))
                        .on_press(Msg::SearchCase),
                    "Match case",
                    None
                ),
                crate::kit::hint(
                    button(text("W").size(13))
                        .style(switch_style(s.whole_word))
                        .on_press(Msg::SearchWord),
                    "Whole words",
                    None
                ),
                crate::kit::hint(
                    button(text(".*").size(13))
                        .style(switch_style(s.regex))
                        .on_press(Msg::SearchRegex),
                    "Regular expression",
                    None
                ),
                crate::kit::hint(
                    button(icon(Icon::Close, 11.0).center())
                        .style(button::text)
                        .on_press(Msg::SearchClose),
                    "Close",
                    None
                ),
            ]
            .spacing(6)
            .align_y(iced::Center),
        )
        .padding(8)
        .style(crate::tokens::raised);
        container(iced::widget::opaque(bar))
            .width(Fill)
            .padding([TAB_BAR + 8.0, 12.0])
            .align_right(Fill)
            .align_top(Fill)
            .into()
    }

    fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![
            iced::system::theme_changes().map(Msg::SystemTheme),
            window::resize_events().map(|(_, size)| Msg::Resized(size)),
            window::close_requests().map(|_| Msg::CloseRequested),
            iced::time::every(Duration::from_secs(5)).map(|_| Msg::Autosave),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Msg::Escape),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::F11),
                    ..
                }) => Some(Msg::Fullscreen),
                _ => None,
            }),
        ];
        // The global shortcut is looked at a few times a second, and only when one is set.
        if !self.secondary
            && self
                .settings
                .config
                .window
                .quake_hotkey
                .as_deref()
                .is_some_and(|k| !k.trim().is_empty())
        {
            subs.push(iced::time::every(Duration::from_millis(150)).map(|_| Msg::QuakePoll));
        }
        // Frames tick only while some pane has output waiting to be drawn; an idle window
        // does no work at all.
        if !self.dirty.is_empty() || self.anim.active() || self.switch_kick {
            subs.push(window::frames().map(Msg::Frame));
        }
        subs.push(iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(window::Event::FileDropped(p)) => Some(Msg::Dropped(p)),
            iced::Event::Window(window::Event::Focused) => Some(Msg::Away(false)),
            iced::Event::Window(window::Event::Unfocused) => Some(Msg::Away(true)),
            _ => None,
        }));
        if let Some(paths) = &self.paths {
            subs.push(Subscription::run_with(
                ConfigWatch(paths.clone()),
                config_events,
            ));
        }
        // A running file transfer moves its bar and speed by itself.
        if !self.transfers.is_empty() || self.sftp.values().any(|p| p.transfer.is_some()) {
            subs.push(iced::time::every(Duration::from_millis(400)).map(|_| Msg::Tick));
        }
        if self.settings.config.features.mcp
            && !self.secondary
            && let Some(paths) = &self.paths
        {
            subs.push(Subscription::run_with(McpKey(paths.mcp()), mcp_events));
        }
        if !self.tmux.is_empty() {
            subs.push(iced::time::every(Duration::from_millis(500)).map(|_| Msg::TmuxPoll));
        }
        if self.settings.config.features.agent_info
            && self
                .panes
                .values()
                .any(|p| self.agent_of(&p.profile).is_some())
        {
            // Listing the processes is not free, on Windows least of all.
            let every = Duration::from_secs(if cfg!(windows) { 10 } else { 4 });
            subs.push(iced::time::every(every).map(|_| Msg::PollAgents));
        }
        if self.settings.config.features.server_load {
            subs.push(iced::time::every(Duration::from_secs(5)).map(|_| Msg::PollLoad));
        }
        if self.settings.config.terminal.cursor_blink {
            subs.push(iced::time::every(Duration::from_millis(530)).map(|_| Msg::Blink));
        }
        if self
            .settings_page
            .as_ref()
            .is_some_and(|p| p.capturing.is_some())
        {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    ..
                }) => {
                    let key = term_ui::input::shortcut_key(&key, physical_key, modifiers);
                    Some(Msg::HotkeyKey(key, modifiers))
                }
                _ => None,
            }));
        }
        if self.sidebar_hover && !self.sidebar_pinned {
            // While the sidebar is open only because the pointer is on it, watch the pointer
            // itself: leaving the window or moving off the sidebar closes it.
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Msg::SidebarPointer(position))
                }
                iced::Event::Mouse(mouse::Event::CursorLeft) => Some(Msg::SidebarHover(false)),
                _ => None,
            }));
        }
        if self.profile_menu {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
                    ..
                }) => Some(Msg::PickerMove(1)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
                    ..
                }) => Some(Msg::PickerMove(-1)),
                _ => None,
            }));
        }
        if self.palette.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
                    ..
                }) => Some(Msg::PaletteMove(1)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
                    ..
                }) => Some(Msg::PaletteMove(-1)),
                _ => None,
            }));
        }
        if self.changes.open && self.settings.config.features.changes && !self.away {
            // Over a connection it costs a channel each time.
            let every = Duration::from_secs(if self.changes.remote { 6 } else { 3 });
            subs.push(iced::time::every(every).map(|_| Msg::PollChanges));
        }
        if self.players.values().any(|p| p.replay.playing()) {
            subs.push(iced::time::every(Duration::from_millis(200)).map(|_| Msg::Tick));
        }
        if self.chat_dock() > 0.0 || !self.players.is_empty() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    Some(Msg::DockPress)
                }
                _ => None,
            }));
        }
        if self.divider_drag.is_some() || self.tab_drag.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Msg::PointerMoved(position))
                }
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Msg::PointerReleased)
                }
                _ => None,
            }));
        }
        for (id, pane) in &self.panes {
            subs.push(Subscription::run_with(
                Watch {
                    pane: *id,
                    session: Arc::clone(&pane.session),
                },
                watch,
            ));
        }
        Subscription::batch(subs)
    }
}

/// The thin bar under a tab that shows what a program reports: a filled part for a known fraction,
/// a full dim bar when it is only busy, red for failure, amber for a warning.
fn progress_bar(report: term_core::ProgressReport, bg: Color) -> Element<'static, Msg> {
    use term_core::ProgressReport as P;
    let accent = crate::tokens::Tokens::for_background(bg).accent;
    let (fraction, color) = match report {
        P::Percent(p) => (f32::from(p) / 100.0, accent),
        P::Busy => (1.0, Color { a: 0.5, ..accent }),
        P::Error(p) => (f32::from(p.max(10)) / 100.0, crate::tokens::DANGER),
        P::Warning(p) => (f32::from(p.max(10)) / 100.0, crate::tokens::WARNING),
        P::Off => (0.0, Color::TRANSPARENT),
    };
    let done = (fraction * 1000.0).round() as u16;
    let part = |c: Color| {
        container(text(""))
            .height(3)
            .style(move |_| container::Style {
                background: Some(Background::Color(c)),
                ..container::Style::default()
            })
    };
    row![
        part(color).width(Length::FillPortion(done.max(1))),
        part(Color::TRANSPARENT).width(Length::FillPortion(1000u16.saturating_sub(done).max(1))),
    ]
    .into()
}

/// The weights for ordinary and bold terminal text.
fn font_weights(a: &term_config::Appearance) -> (iced::font::Weight, iced::font::Weight) {
    use iced::font::Weight;
    let normal = match a.font_weight.as_str() {
        "light" => Weight::Light,
        "medium" => Weight::Medium,
        "semibold" => Weight::Semibold,
        _ => Weight::Normal,
    };
    let bold = match a.bold_weight.as_str() {
        "semibold" => Weight::Semibold,
        "extrabold" => Weight::ExtraBold,
        "black" => Weight::Black,
        _ => Weight::Bold,
    };
    (normal, bold)
}

/// A button that stays down while what it stands for is on.
fn switch_style(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t: &Theme, status| {
        if on {
            crate::kit::primary(t, status)
        } else {
            let text_color = t.palette().text;
            button::Style {
                background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                    .then(|| {
                        Background::Color(Color {
                            a: 0.1,
                            ..text_color
                        })
                    }),
                text_color,
                border: Border {
                    color: Color {
                        a: 0.2,
                        ..text_color
                    },
                    width: 1.0,
                    radius: crate::tokens::radius::MD.into(),
                },
                ..button::Style::default()
            }
        }
    }
}

/// Whether a notice reports a failure (it then stays until clicked).
fn notice_is_error(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "cannot",
        "can't",
        "failed",
        "error",
        "refused",
        "stopped",
        "no ",
        "не удал",
        "не вдал",
        "нельзя",
        "не можна",
        "ошиб",
        "помил",
        "отклон",
        "відхил",
        "нет ",
        "немає",
    ]
    .iter()
    .any(|w| t.contains(w))
}

/// The `claude` or `codex` program: the one the agents page found, else on `PATH`, else where
/// installers put it (a program started from the Dock does not get the `PATH` of a shell).
fn cli_program(cli: crate::ai_ask::Cli, agents: &[term_config::Agent]) -> Option<PathBuf> {
    let name = cli.program();
    let path = std::env::var_os("PATH");
    let named = agents
        .iter()
        .find(|a| a.id == name && a.installed)
        .map(|a| a.program.clone());
    if let Some(found) = named.and_then(|p| term_config::find_program(&p, path.as_deref())) {
        return Some(found);
    }
    let more = term_config::search_path(path.as_deref(), dirs::home_dir().as_deref());
    term_config::find_program(name, more.as_deref())
}

/// Looks for running containers and pods without holding the window up.
/// Opens another window: the same program started again, with its own tabs. It starts with one
/// tab, in `profile` and `cwd` when given, and leaves the saved session of the first window alone.
fn open_window(profile: Option<&str>, cwd: Option<&std::path::Path>) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--window");
    if let Some(p) = profile {
        cmd.arg("--profile").arg(p);
    }
    if let Some(d) = cwd {
        cmd.arg("--cwd").arg(d);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Err(e) = crate::reap::spawn(&mut cmd) {
        tracing::warn!(%e, "cannot open a window");
    }
}

fn find_containers() -> Task<Msg> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(term_config::containers::detect)
                .await
                .unwrap_or_default()
        },
        Msg::Containers,
    )
}

fn expand_home(path: &str) -> PathBuf {
    match path
        .strip_prefix("~/")
        .or_else(|| (path == "~").then_some(""))
    {
        Some(rest) => dirs_home().map_or_else(|| PathBuf::from(path), |h| h.join(rest)),
        None => PathBuf::from(path),
    }
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// A box just under the top of the window that takes its own presses.
fn top_box<'a>(content: impl Into<Element<'a, Msg>>, width: f32) -> Element<'a, Msg> {
    let bar = container(content)
        .padding(8)
        .max_width(width)
        .style(crate::tokens::raised);
    container(iced::widget::opaque(bar))
        .width(Fill)
        .padding([TAB_BAR + 8.0, 12.0])
        .center_x(Fill)
        .align_top(Fill)
        .into()
}

/// The box under the buttons: what to tell the model about the text, in as many words as wanted.
fn detail_box(d: &AiDetail, width: f32) -> Element<'_, Msg> {
    let words = text_editor(&d.words)
        .id(iced::widget::Id::new("detail"))
        .placeholder(crate::i18n::tr(
            "Describe the problem, or what you want done",
        ))
        .size(13)
        .height(78)
        .style(|theme, status| {
            let mut style = text_editor::default(theme, status);
            style.border.radius = crate::tokens::radius::SM.into();
            style
        })
        .on_action(Msg::AiDetailEdit)
        .key_binding(|press| {
            use text_editor::{Binding, KeyPress};
            let KeyPress { key, modifiers, .. } = &press;
            match key {
                // Enter asks; Shift+Enter is a new line.
                keyboard::Key::Named(keyboard::key::Named::Enter) if modifiers.shift() => {
                    Some(Binding::Enter)
                }
                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                    Some(Binding::Custom(Msg::AiDetailGo(false)))
                }
                keyboard::Key::Named(keyboard::key::Named::Escape) => {
                    Some(Binding::Custom(Msg::AiDetailClose))
                }
                _ => Binding::from_key_press(press),
            }
        });
    let head = row![
        icon(Icon::Agent, 12.0),
        text(crate::i18n::tr("Tell more")).size(12).width(Fill),
        button(icon(Icon::Close, 9.0))
            .padding(4)
            .style(button::text)
            .on_press(Msg::AiDetailClose),
    ]
    .spacing(8)
    .align_y(iced::Center);
    let actions = row![
        text(crate::i18n::tr("Shift+Enter: new line"))
            .size(11)
            .color(MUTED)
            .width(Fill),
        crate::segments::segmented(vec![
            (
                text(crate::i18n::tr("Explain")).size(12).into(),
                Msg::AiDetailGo(false),
            ),
            (
                text(crate::i18n::tr("Fix")).size(12).into(),
                Msg::AiDetailGo(true),
            ),
        ]),
    ]
    .spacing(8)
    .align_y(iced::Center);
    container(column![head, words, actions].spacing(8))
        .padding(10)
        .width(width)
        .style(crate::answer::glass_panel)
        .into()
}

fn zsend_bar(typed: &str) -> Element<'_, Msg> {
    top_box(
        column![
            text(crate::i18n::tr(
                "The other side waits for files (ZMODEM or trz). Paths, separated by ;"
            ))
            .size(13),
            row![
                crate::kit::text_input("~/file.zip; /tmp/notes.txt", typed)
                    .id(iced::widget::Id::new("zsend"))
                    .on_input(Msg::ZsendInput)
                    .on_submit(Msg::ZsendDone)
                    .width(Fill),
                button(text(crate::i18n::tr("Send")).size(13))
                    .style(crate::kit::primary)
                    .on_press(Msg::ZsendDone),
                button(text(crate::i18n::tr("Cancel")).size(13))
                    .on_press(Msg::ZsendCancel)
                    .style(crate::kit::secondary),
            ]
            .spacing(8)
            .align_y(iced::Center),
        ]
        .spacing(8),
        560.0,
    )
}

fn ask_bar(a: &AskAi) -> Element<'_, Msg> {
    top_box(
        row![
            icon(Icon::Agent, 13.0).color(MUTED),
            crate::kit::text_input(
                crate::i18n::tr(if a.busy {
                    "Asking…"
                } else {
                    "Describe what you want to do"
                }),
                &a.text
            )
            .id(iced::widget::Id::new("ask-ai"))
            .on_input(Msg::AskInput)
            .on_submit(Msg::AskGo)
            .width(Fill),
        ]
        .spacing(8)
        .align_y(iced::Center),
        470.0,
    )
}

fn rename_bar(r: &Rename) -> Element<'_, Msg> {
    top_box(
        row![
            text(crate::i18n::tr("Tab name")).size(13),
            crate::kit::text_input(
                crate::i18n::tr("empty restores the automatic name"),
                &r.text
            )
            .id(iced::widget::Id::new("rename"))
            .on_input(Msg::RenameInput)
            .on_submit(Msg::RenameDone)
            .width(Fill),
            button(text(crate::i18n::tr("Rename")).size(13))
                .style(crate::kit::primary)
                .on_press(Msg::RenameDone),
        ]
        .spacing(8)
        .align_y(iced::Center),
        480.0,
    )
}

/// How many palette lines fit in a window this tall.
fn palette_rows(window: Size) -> usize {
    (((window.height - TAB_BAR - 120.0) / 32.0).max(0.0) as usize).clamp(4, 12)
}

fn palette_view(p: &CommandPalette, window: Size) -> Element<'_, Msg> {
    let shown = palette::filter(&p.items, &p.query);
    let mut list = Column::new().spacing(1);
    // The list moves along with the highlight.
    let rows = palette_rows(window);
    let first = (p.selected + 1).saturating_sub(rows);
    for (row_index, i) in shown.iter().enumerate().skip(first).take(rows) {
        let item = &p.items[*i];
        let selected = row_index == p.selected;
        list = list.push(
            button(
                row![
                    text(item.title.as_str()).size(14).width(Fill),
                    text(item.hint.as_str()).size(11).color(MUTED),
                ]
                .spacing(12)
                .align_y(iced::Center),
            )
            .width(Fill)
            .padding([6, 10])
            .style(move |t: &Theme, status| {
                let text_color = t.palette().text;
                button::Style {
                    background: (selected || matches!(status, button::Status::Hovered)).then_some(
                        Background::Color(Color {
                            a: 0.1,
                            ..text_color
                        }),
                    ),
                    text_color,
                    border: Border {
                        radius: 5.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Msg::PaletteRun(Some(row_index))),
        );
    }
    if shown.is_empty() {
        list = list.push(
            text(crate::i18n::tr("Nothing matches"))
                .size(13)
                .color(MUTED),
        );
    }
    let panel = container(
        column![
            crate::kit::text_input(crate::i18n::tr("Type a command"), &p.query)
                .id(iced::widget::Id::new("palette"))
                .on_input(Msg::PaletteInput)
                .on_submit(Msg::PaletteRun(None))
                .size(15)
                .padding(8),
            list,
        ]
        .spacing(8),
    )
    .padding(10)
    .max_width(560)
    .style(crate::tokens::raised);
    container(iced::widget::opaque(panel))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .padding(iced::Padding {
            top: TAB_BAR + 24.0,
            left: 8.0,
            right: 8.0,
            bottom: 0.0,
        })
        .into()
}

/// Applies the paste settings: trims blank space around the text and, if asked, turns line breaks
/// into spaces.
fn prepare_paste(text: &str, t: &term_config::Terminal) -> String {
    let text = if t.trim_paste { text.trim() } else { text };
    if t.paste_newlines_as_spaces {
        text.replace("\r\n", " ").replace(['\n', '\r'], " ")
    } else {
        text.to_string()
    }
}

fn unlock_dialog(u: &Unlock) -> Element<'_, Msg> {
    let mut col = column![
        text(crate::i18n::tr("Unlock the vault")).size(18),
        text(crate::i18n::tr(
            "Type the vault passphrase. It is checked on this computer and never stored."
        ))
        .size(13),
        crate::kit::text_input(crate::i18n::tr("Passphrase"), &u.pass)
            .id(iced::widget::Id::new("unlock"))
            .secure(true)
            .on_input(Msg::UnlockInput)
            .on_submit(Msg::UnlockSubmit)
            .width(Fill),
    ]
    .spacing(12);
    if let Some(e) = &u.error {
        col = col.push(text(e.as_str()).size(13).color(crate::tokens::DANGER));
    }
    col = col.push(
        row![
            button(text(crate::i18n::tr("Cancel")))
                .style(crate::kit::secondary)
                .on_press(Msg::UnlockCancel),
            button(text(crate::i18n::tr("Unlock")))
                .style(crate::kit::primary)
                .on_press(Msg::UnlockSubmit),
        ]
        .spacing(10),
    );
    modal(col, 460.0)
}

/// The text of a dialog's preview: scrolls, and leaves room for the buttons under it.
fn preview<'a>(shown: String, window: Size, taken: f32) -> Element<'a, Msg> {
    container(
        crate::tokens::vscroll(
            container(text(shown).font(Font::MONOSPACE).size(13))
                .padding(8)
                .width(Fill),
        )
        .height(Length::Shrink),
    )
    .max_height((window.height - taken).clamp(48.0, 320.0))
    .width(Fill)
    .style(crate::kit::card_raised)
    .into()
}

fn paste_dialog(p: &PendingPaste, window: Size) -> Element<'_, Msg> {
    let reasons: Vec<&str> = p
        .warnings
        .iter()
        .map(|w| {
            crate::i18n::tr(match w {
                Warning::ControlCharacters => "it contains control characters",
                Warning::MultipleLines => "it contains several lines, which the shell runs at once",
                Warning::PasteEndMarker => "it tries to end the paste early",
            })
        })
        .collect();
    modal(
        column![
            text(crate::i18n::tr("Paste this text?")).size(18),
            text(crate::i18n::trf("Careful: {}.", &[&reasons.join("; ")])),
            preview(visible(&p.text), window, 260.0),
            row![
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::secondary)
                    .on_press(Msg::CancelPaste),
                button(text(crate::i18n::tr("Paste anyway")))
                    .on_press(Msg::ConfirmPaste)
                    .style(crate::kit::danger),
            ]
            .spacing(10),
        ]
        .spacing(12),
        720.0,
    )
}

fn mcp_dialog(m: &McpSend, window: Size) -> Element<'_, Msg> {
    let (question, yes) = if m.run {
        ("An agent wants to run a command.", "Run it")
    } else {
        ("An agent wants to type into a terminal.", "Type it")
    };
    modal(
        column![
            text(crate::i18n::tr(question)).size(18),
            text(visible(&m.place)).size(13),
            preview(visible(&m.text), window, 190.0),
            row![
                button(text(crate::i18n::tr("Decline")))
                    .style(crate::kit::secondary)
                    .on_press(Msg::McpAnswer(false)),
                button(text(crate::i18n::tr(yes)))
                    .style(crate::kit::danger)
                    .on_press(Msg::McpAnswer(true)),
            ]
            .spacing(10),
        ]
        .spacing(12),
        560.0,
    )
}

/// Text that leaves for an agent: its secrets hidden, and no longer than an answer should be.
fn for_agent(text: &str) -> String {
    let clean = crate::redact::redact(text);
    let extra = clean.chars().count().saturating_sub(30_000);
    clean.chars().skip(extra).collect()
}

/// A command that waits for a yes, and where it would run.
struct Danger {
    pane: PaneId,
    bytes: Vec<u8>,
    server: String,
    command: String,
    /// The place is a Kubernetes context, not a server.
    kube: bool,
}

/// The most servers of a group opened at once.
const GROUP_PANES: usize = 8;

/// What is read from a server to say how it is doing. Nothing here changes anything.
const SERVER_CHECK: &str = "echo '## uptime and load'; uptime; \
echo '## disks'; df -h 2>/dev/null | head -15; \
echo '## memory'; free -h 2>/dev/null; \
echo '## failed services'; systemctl --failed --no-legend --no-pager 2>/dev/null | head -20; \
echo '## busiest processes'; ps -eo pid,pcpu,pmem,comm --sort=-pcpu 2>/dev/null | head -8; \
echo '## recent errors'; journalctl -p err -n 40 --no-pager 2>/dev/null | cut -c1-220";

/// What the model is asked about it.
const CHECK_QUESTION: &str = "Say how this server is doing. Name what is wrong, most serious \
first, and for each thing one command that looks into it further. If nothing is wrong, say so \
in one line. The text below was read from the server.";

/// What the model is asked about several servers at once.
const COMPARE_QUESTION: &str = "These are readings of several servers that should be alike. Say \
what differs between them and what is wrong on any of them, most serious first, naming the \
server. The text below was read from the servers.";

/// The text of the line the cursor is on.
/// The arrow keys that take the cursor of a line editor to the cell at `row` and `col`. The
/// shell stops at the ends of what was typed, so a press past them does no harm; a press far
/// from the line being typed is left alone.
fn arrows_to(snapshot: &Snapshot, row: usize, col: usize) -> Option<Vec<u8>> {
    const ROWS: usize = 4;
    let cursor = snapshot.cursor.as_ref()?;
    if snapshot.display_offset > 0 || row.abs_diff(cursor.row) > ROWS || col >= snapshot.cols {
        return None;
    }
    let from = cursor.row * snapshot.cols + cursor.col;
    let to = row * snapshot.cols + col;
    // The second half of a wide character is not a step of its own.
    let steps = snapshot
        .cells
        .get(from.min(to)..from.max(to))?
        .iter()
        .filter(|c| !c.attrs.spacer)
        .count();
    let key: &[u8] = match (to > from, snapshot.modes.app_cursor) {
        (true, true) => b"\x1bOC",
        (true, false) => b"\x1b[C",
        (false, true) => b"\x1bOD",
        (false, false) => b"\x1b[D",
    };
    (steps > 0).then(|| key.repeat(steps))
}

fn cursor_line(snapshot: &Snapshot) -> String {
    let Some(cursor) = snapshot.cursor.as_ref() else {
        return String::new();
    };
    let from = cursor.row * snapshot.cols;
    let line: String = snapshot
        .cells
        .iter()
        .skip(from)
        .take(snapshot.cols)
        .map(|c| c.ch)
        .collect();
    line.trim_end().to_string()
}

fn danger_dialog(d: &Danger) -> Element<'_, Msg> {
    modal(
        column![
            text(crate::i18n::trf("Run this on {}?", &[&d.server])).size(18),
            text(d.command.clone())
                .size(13)
                .font(iced::Font::MONOSPACE),
            text(crate::i18n::tr(if d.kube {
                "This Kubernetes context looks like production, and the command deletes or drains something."
            } else {
                "This server is marked as production, and the command deletes, stops or restarts something."
            }))
            .size(13),
            row![
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::secondary)
                    .on_press(Msg::CancelDanger),
                button(text(crate::i18n::tr("Run it")))
                    .style(crate::kit::danger)
                    .on_press(Msg::ConfirmDanger),
            ]
            .spacing(10),
        ]
        .spacing(12),
        520.0,
    )
}

const FROM_SSH_CONFIG: &str = "Imported from .ssh/config";
const AI_AGENTS: &str = "AI agents";
/// Shells and containers found here.
const ON_THIS_COMPUTER: &str = "On this computer";

/// Who answers a question to a model.
enum Who {
    Cli(crate::ai_ask::Cli, PathBuf),
    Key {
        id: &'static str,
        key: String,
        model: String,
    },
}

impl Who {
    async fn ask(
        self,
        mode: crate::ai_ask::Mode,
        machine: String,
        prompt: String,
    ) -> Result<String, String> {
        match self {
            Who::Cli(cli, program) => {
                crate::ai_ask::ask_cli(cli, program, mode, String::new(), machine, prompt).await
            }
            Who::Key { id, key, model } => {
                crate::ai_ask::ask(id, model, mode, key, machine, prompt).await
            }
        }
    }
}

/// A saved command with blanks, and what is being written into them.
struct QuickForm {
    pane: PaneId,
    title: String,
    command: String,
    enter: bool,
    names: Vec<String>,
    values: Vec<String>,
}

impl QuickForm {
    fn ready(&self) -> bool {
        self.values.iter().all(|v| !v.trim().is_empty())
    }
}

fn blank_id(i: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("blank-{i}"))
}

/// A name of a quick command as the menu shows it: a long one ends in dots, not mid-letter.
fn quick_search_id() -> iced::widget::Id {
    iced::widget::Id::new("quick-search")
}

/// Whether a server with `found` has a use for a category: the ready ones need their program.
fn has(found: &[&str], id: &str) -> bool {
    found.contains(&id) || crate::quick::SETS.iter().all(|s| s.id != id)
}

/// The commands whose name or text has what is typed.
fn matching(commands: &[term_config::QuickCommand], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    (0..commands.len())
        .filter(|&i| {
            commands[i].name.to_lowercase().contains(&query)
                || commands[i].command.to_lowercase().contains(&query)
        })
        .collect()
}

fn short_name(name: &str) -> String {
    const MOST: usize = 24;
    if name.chars().count() <= MOST {
        return name.to_string();
    }
    let head: String = name.chars().take(MOST - 1).collect();
    format!("{}…", head.trim_end())
}

fn quick_dialog(f: &QuickForm) -> Element<'_, Msg> {
    let mut fields = Column::new().spacing(8);
    for (i, (name, value)) in f.names.iter().zip(&f.values).enumerate() {
        fields = fields.push(
            column![
                text(name.clone()).size(12).color(MUTED),
                crate::kit::text_input(name, value)
                    .id(blank_id(i))
                    .on_input(move |v| Msg::QuickValue(i, v))
                    .on_submit(Msg::QuickSubmit)
                    .size(13)
                    .padding([6, 10]),
            ]
            .spacing(4),
        );
    }
    modal(
        column![
            text(f.title.clone()).size(18),
            fields,
            // What will be typed, as it stands now.
            text(crate::vars::fill(&f.command, &f.names, &f.values))
                .size(13)
                .font(iced::Font::MONOSPACE),
            row![
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::secondary)
                    .on_press(Msg::QuickCancel),
                button(text(crate::i18n::tr("Run")))
                    .style(crate::kit::primary)
                    .on_press_maybe(f.ready().then_some(Msg::QuickSubmit)),
            ]
            .spacing(10),
        ]
        .spacing(12),
        520.0,
    )
}

fn close_dialog(c: &Closing) -> Element<'_, Msg> {
    let mut many = false;
    let what = match c {
        Closing::Pane(_) => crate::i18n::tr("Close this pane?").to_string(),
        Closing::Tabs(list) if list.len() == 1 => crate::i18n::tr("Close this tab?").to_string(),
        Closing::Tabs(list) => {
            many = true;
            crate::i18n::trf("Close {} tabs?", &[&list.len().to_string()])
        }
    };
    modal(
        column![
            text(what).size(18),
            text(crate::i18n::tr(if many {
                "Programs running in them will be stopped."
            } else {
                "Programs running in it will be stopped."
            }))
            .size(13),
            row![
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::secondary)
                    .on_press(Msg::CancelClose),
                button(text(crate::i18n::tr("Close")))
                    .style(crate::kit::danger)
                    .on_press(Msg::ConfirmClose),
            ]
            .spacing(10),
        ]
        .spacing(12),
        440.0,
    )
}

/// A dialog at most `width` wide in the middle of the window, over a dimmed backdrop that
/// keeps every press from what is behind it.
fn modal<'a>(content: impl Into<Element<'a, Msg>>, width: f32) -> Element<'a, Msg> {
    let dialog = container(content)
        .padding(20)
        .max_width(width)
        .style(crate::tokens::raised);
    iced::widget::opaque(
        container(center(dialog))
            .width(Fill)
            .height(Fill)
            .padding(12)
            .style(|theme| container::Style {
                background: Some(Background::Color(crate::tokens::backdrop(theme))),
                ..container::Style::default()
            }),
    )
}

/// Shows control characters in a paste preview instead of acting on them.
fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(4000) {
        match c {
            '\n' => out.push_str("↵\n"),
            '\r' => out.push('↵'),
            '\t' => out.push('⇥'),
            c if c.is_control() => out.push_str(&format!("<{:02X}>", c as u32)),
            c => out.push(c),
        }
    }
    if text.chars().count() > 4000 {
        out.push('…');
    }
    out
}

struct Watch {
    pane: PaneId,
    session: Arc<Session>,
}

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.pane.hash(state);
        (Arc::as_ptr(&self.session) as usize).hash(state);
    }
}

/// Forwards one pane's session events from a blocking thread into the iced runtime.
fn watch(w: &Watch) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let session = Arc::clone(&w.session);
    let pane = w.pane;
    iced::stream::channel(32, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let spawned = std::thread::Builder::new()
            .name("tessarum-events".into())
            .spawn(move || {
                loop {
                    if let Some(e) = session.wait_event(Duration::from_secs(1)) {
                        let done = matches!(e, SessionEvent::Exited(_));
                        if tx.unbounded_send(e).is_err() || done {
                            break;
                        }
                    } else if tx.is_closed() {
                        break;
                    }
                }
            });
        if spawned.is_err() {
            return;
        }
        while let Some(e) = rx.next().await {
            if out.send(Msg::Session(pane, e)).await.is_err() {
                break;
            }
        }
    })
}

struct ConfigWatch(Paths);

impl Hash for ConfigWatch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.root().hash(state);
    }
}

/// Identifies the MCP subscription: where the connection file goes.
#[derive(Hash)]
struct McpKey(PathBuf);

/// Listens for agents on the loopback address, writes the connection file (private) and passes
/// every request to the window. The file is removed when the listener stops.
fn mcp_events(key: &McpKey) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let file = key.0.clone();
    iced::stream::channel(8, async move |mut out| {
        let Ok(token) = term_aigate::new_token() else {
            return;
        };
        let Ok(listener) = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await else {
            return;
        };
        let Ok(addr) = listener.local_addr() else {
            return;
        };
        let info = term_mcp::Info {
            port: addr.port(),
            token: token.clone(),
        };
        if term_config::write_private(&file, &info.to_json()).is_err() {
            return;
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        // Dropped with the subscription: the listener stops and the file goes.
        let _stop = McpStop(tokio::spawn(term_mcp::serve(listener, token, tx)), file);
        while let Some(request) = rx.recv().await {
            let slot = McpSlot(Arc::new(Mutex::new(Some(request))));
            if out.send(Msg::McpCall(slot)).await.is_err() {
                break;
            }
        }
    })
}

/// Stops the MCP listener and removes the connection file when dropped.
struct McpStop(tokio::task::JoinHandle<()>, PathBuf);

impl Drop for McpStop {
    fn drop(&mut self) {
        self.0.abort();
        let _ = std::fs::remove_file(&self.1);
    }
}

/// Reports changes of the config file and scheme files.
fn config_events(w: &ConfigWatch) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let paths = w.0.clone();
    iced::stream::channel(4, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let _watch = match watch_config(&paths, move || {
            let _ = tx.unbounded_send(());
        }) {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!(%e, "settings will not reload automatically");
                return;
            }
        };
        while rx.next().await.is_some() {
            if out.send(Msg::ConfigChanged).await.is_err() {
                break;
            }
        }
    })
}

#[path = "find_all.rs"]
mod find_all;

#[path = "server_agent.rs"]
mod server_agent;

#[cfg(test)]
#[path = "pictures.rs"]
mod pictures;

#[cfg(test)]
pub(super) mod tests {
    #[test]
    fn tabs_narrow_to_leave_room_for_the_buttons() {
        assert_eq!(tab_width_for(1400.0, 3), TAB_WIDTH);
        let w = tab_width_for(600.0, 5);
        assert!((TAB_MIN_WIDTH..TAB_WIDTH).contains(&w));
        assert!(w * 5.0 + STRIP_EXTRAS <= 600.0 + 0.01);
        assert_eq!(tab_width_for(300.0, 40), TAB_MIN_WIDTH);
        assert_eq!(tab_width_for(f32::NAN, 3), TAB_WIDTH);
    }

    use super::*;

    /// A local profile in tmux mode shows tmux's pane as a tab, and what is typed reaches it.
    /// The tmux server lives in a folder of its own, so the person's tmux is left alone.
    #[test]
    fn the_ai_buttons_wait_until_the_mouse_is_let_go() {
        let (mut app, _) = App::boot();
        let id = app.workspace.active_pane().expect("pane");
        let sel = Selection {
            anchor: (0, 0),
            head: (0, 5),
            mode: term_ui::selection::Mode::Simple,
        };
        let _ = app.on_term(id, TermMessage::Select(Some(sel)));
        assert!(!app.panes[&id].selection_done, "still dragging");
        let _ = app.on_term(id, TermMessage::SelectionDone);
        assert!(app.panes[&id].selection_done);
        let _ = app.on_term(id, TermMessage::Select(Some(sel)));
        assert!(!app.panes[&id].selection_done, "a new drag starts again");
    }

    #[test]
    fn the_setup_card_shows_a_snippet_for_each_shell() {
        let (mut app, _) = App::boot();
        let id = app.workspace.active_pane().expect("pane");
        let _ = app.command(id, Command::ShellSetup);
        let card = app.ai_answer.as_ref().expect("card");
        let Some(Ok(body)) = &card.body else {
            panic!("the card has no text");
        };
        assert!(
            body.contains("133;A")
                && body.contains("add-zsh-hook")
                && body.contains("fish_preexec")
        );
        // Jumping with nothing marked says what to do instead of doing nothing.
        let _ = app.command(id, Command::PrevPrompt);
        assert!(app.notice.is_some());
    }

    #[test]
    fn the_right_arrow_takes_the_grey_suggestion() {
        let (mut app, _) = App::boot();
        let id = app.workspace.active_pane().expect("pane");
        app.panes.get_mut(&id).expect("pane").suggestion = Some("tus".into());
        let _ = app.on_term(id, TermMessage::Input(b"\x1b[C".to_vec()));
        assert!(app.panes[&id].suggestion.is_none(), "taken");
        // Without a suggestion the key goes on to the program as it is.
        let _ = app.on_term(id, TermMessage::Input(b"\x1b[C".to_vec()));
    }

    #[test]
    fn a_click_outside_closes_the_open_boxes() {
        let (mut app, _) = App::boot();
        app.profile_menu = true;
        app.tab_menu = Some(0);
        app.ai_answer = Some(crate::answer::Card {
            ticket: 0,
            pane: 1,
            title: None,
            fix: false,
            body: None,
            context: String::new(),
        });
        let _ = app.update(Msg::Dismiss);
        assert!(!app.profile_menu && app.tab_menu.is_none() && app.ai_answer.is_none());
    }

    #[test]
    fn the_sidebar_closes_when_the_pointer_is_off_it_whatever_the_widgets_said() {
        let (mut app, _) = App::boot();
        let _ = app.update(Msg::SidebarHover(true));
        assert!(app.sidebar_hover);
        // Still on the sidebar: it stays.
        let _ = app.update(Msg::SidebarPointer(Point::new(100.0, 300.0)));
        assert!(app.sidebar_hover);
        // Over the terminal: it goes.
        let _ = app.update(Msg::SidebarPointer(Point::new(SIDEBAR_W + 50.0, 300.0)));
        assert!(!app.sidebar_hover);
        // The pointer leaving the window closes it too.
        let _ = app.update(Msg::SidebarHover(true));
        let _ = app.update(Msg::SidebarHover(false));
        assert!(!app.sidebar_hover);
        // A pinned sidebar is not closed by the pointer.
        let _ = app.update(Msg::SidebarToggle);
        assert!(app.sidebar_pinned);
        let _ = app.update(Msg::SidebarPointer(Point::new(900.0, 300.0)));
        assert!(app.sidebar_pinned);
    }

    #[test]
    fn a_servers_system_is_one_short_clean_line() {
        let answer = "Linux 6.8.0 x86_64\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\n";
        assert_eq!(
            server_system(answer).as_deref(),
            Some("Ubuntu 24.04 LTS, Linux 6.8.0 x86_64")
        );
        assert_eq!(server_system("FreeBSD 14").as_deref(), Some("FreeBSD 14"));
        assert_eq!(server_system(""), None);
        let long = "x".repeat(500);
        assert_eq!(server_system(&long).map(|s| s.len()), Some(120));
    }

    #[test]
    fn a_pinned_sidebar_takes_room_from_the_panes() {
        let (mut app, _) = App::boot();
        let (width, left) = (app.area().w, app.origin().0);
        let _ = app.update(Msg::SidebarToggle);
        assert_eq!(app.area().w, width - SIDEBAR_W);
        assert_eq!(app.origin().0, left + SIDEBAR_W);
        let _ = app.update(Msg::SidebarToggle);
        assert_eq!(app.area().w, width);
    }

    #[test]
    fn a_tmux_profile_opens_a_tmux_pane_as_a_tab() {
        if std::process::Command::new("tmux")
            .arg("-V")
            .output()
            .is_err()
        {
            return;
        }
        let dir = tempfile::tempdir().expect("dir");
        let (mut app, _) = App::boot();
        let mut profile = app
            .settings
            .config
            .profiles
            .get(&app.settings.config.default_profile)
            .cloned()
            .expect("default profile");
        profile.kind = "local".into();
        profile.program = None;
        profile.tmux = Some("tessarum_test".into());
        profile.env.insert(
            "TMUX_TMPDIR".into(),
            dir.path().to_string_lossy().into_owned(),
        );
        profile.env.insert("TMUX".into(), String::new());
        app.settings.config.profiles.insert("tm".into(), profile);
        app.new_tab("tm", None);
        let pane = app.workspace.active_pane().expect("pane");
        assert_eq!(app.tmux.len(), 1);
        let start = std::time::Instant::now();
        let mut shown = String::new();
        let mut typed = false;
        while start.elapsed() < Duration::from_secs(15) && !shown.contains("TMUXOK2") {
            if !typed
                && app.panes[&pane]
                    .session
                    .write(b"echo TMUXOK$((1+1))\n")
                    .is_ok()
            {
                typed = true;
            }
            std::thread::sleep(Duration::from_millis(100));
            shown = app.panes[&pane]
                .session
                .snapshot()
                .map(|s| s.text())
                .unwrap_or_default();
        }
        let _ = std::process::Command::new("tmux")
            .arg("kill-server")
            .env("TMUX_TMPDIR", dir.path())
            .env_remove("TMUX")
            .output();
        assert!(shown.contains("TMUXOK2"), "the pane showed: {shown:?}");
    }

    /// What an agent may do over MCP: list and read at once, type only after a yes.
    #[test]
    fn an_agent_can_list_and_read_but_typing_waits_for_the_person() {
        use term_mcp::{Call, Request};
        let (mut app, _) = App::boot();
        let pane = app.workspace.active_pane().expect("pane");
        let ask = |app: &mut App, call: Call| {
            let (tx, mut rx) = tokio::sync::oneshot::channel();
            app.on_mcp(Request { call, reply: tx });
            rx.try_recv().ok()
        };
        let list = ask(&mut app, Call::List).expect("answered").expect("ok");
        assert!(list.starts_with(&format!("{pane}:")));
        assert!(ask(&mut app, Call::Read { id: pane }).is_some());
        assert_eq!(
            ask(&mut app, Call::Read { id: 9999 }),
            Some(Err("no such terminal".to_string()))
        );
        // Typing is not answered until the person decides.
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        app.on_mcp(Request {
            call: Call::Send {
                id: pane,
                text: "ls\n".into(),
            },
            reply: tx,
        });
        assert!(rx.try_recv().is_err());
        assert!(app.pending_mcp.is_some());
        let _ = app.update(Msg::McpAnswer(false));
        assert_eq!(
            rx.try_recv().expect("answered"),
            Err("the person declined".to_string())
        );
    }

    #[test]
    fn an_agent_runs_a_command_only_at_an_empty_prompt_and_after_a_yes() {
        use term_mcp::{Call, Request};
        let (mut app, _) = App::boot();
        app.paths = None;
        let pane = app.workspace.active_pane().expect("pane");
        let ask = |app: &mut App, command: &str| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            app.on_mcp(Request {
                call: Call::Run {
                    id: pane,
                    command: command.into(),
                },
                reply: tx,
            });
            rx
        };
        let mark = |m: &str| format!("\x1b]133;{m}\x07");
        // Something typed at the prompt: the agent's command would be appended to it.
        let typed = format!("{}$ {}rm -rf ", mark("A"), mark("B"));
        show(&mut app, pane, (60, 8), &typed);
        assert!(ask(&mut app, "ls").try_recv().expect("answered").is_err());
        assert!(app.pending_mcp.is_none());
        // An empty prompt after one command that ran.
        let ready = format!(
            "{}$ {}false\n{}password=hunter2\n{}{}$ {}",
            mark("A"),
            mark("B"),
            mark("C"),
            mark("D;1"),
            mark("A"),
            mark("B")
        );
        show(&mut app, pane, (60, 8), &ready);
        assert!(ask(&mut app, "a\nb").try_recv().expect("answered").is_err());
        let last = app.last_command(pane).expect("marked");
        assert!(
            last.contains("command: false") && last.contains("exit code: 1"),
            "{last}"
        );
        assert!(!last.contains("hunter2"), "{last}");
        let mut waiting = ask(&mut app, "uptime");
        assert!(waiting.try_recv().is_err());
        let _ = app.update(Msg::McpAnswer(true));
        assert!(
            waiting.try_recv().is_err(),
            "answered before the command ended"
        );
        assert!(app.agent_runs.contains_key(&pane));
        let _ = app.update(Msg::Session(
            pane,
            SessionEvent::CommandDone {
                code: Some(0),
                took: Duration::ZERO,
            },
        ));
        assert!(waiting.try_recv().expect("answered").is_ok());
    }

    #[test]
    fn the_agents_list_puts_the_one_that_waits_first_and_leads_to_it() {
        let (mut app, _) = App::boot();
        app.paths = None;
        let first = app.workspace.active_pane().expect("pane");
        app.workspace.open_tab("shell");
        let second = app.workspace.active_pane().expect("pane");
        app.agent_working.insert(first);
        app.agent_stopped.insert(second, Stopped::Waiting);
        let items = app.agent_items();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].action, palette::Action::GoTo(second));
        app.workspace.activate(0);
        app.palette = Some(CommandPalette {
            query: String::new(),
            selected: 0,
            items,
        });
        let _ = app.run_palette(None);
        assert_eq!(app.workspace.active_pane(), Some(second));
        // One server, or none, is nothing to compare.
        let _ = app.compare_servers();
        assert!(app.notice.is_some());
    }

    #[test]
    fn composed_text_reaches_the_terminal_only_when_input_methods_are_on() {
        use iced::advanced::input_method::Event as Ime;
        let (mut app, _) = App::boot();
        app.paths = None;
        app.welcome = None;
        app.problems.clear();
        let pane = app.workspace.active_pane().expect("pane");
        show(&mut app, pane, (60, 8), "$ ");
        let typed = |app: &App| {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                Size::new(900.0, 600.0),
                app.view(),
            );
            let _ = ui.simulate([iced::Event::InputMethod(Ime::Commit("漢字".into()))]);
            ui.into_messages()
                .filter(|m| {
                    matches!(m, Msg::Term(id, TermMessage::Input(b))
                        if *id == pane && b == "漢字".as_bytes())
                })
                .count()
        };
        assert_eq!(typed(&app), 0);
        app.settings.config.terminal.input_method = true;
        assert_eq!(typed(&app), 1);
    }

    /// Drives the real widgets with mouse events, as a user dragging would.
    #[test]
    fn dragging_a_tab_through_the_widgets_reorders_it() {
        use iced::{Event, mouse};
        let (mut app, _) = App::boot();
        for _ in 0..2 {
            app.workspace.open_tab("shell");
        }
        let ids: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
        let size = Size::new(1000.0, 600.0);
        let step = |app: &mut App, at: Point, events: Vec<Event>| -> Vec<String> {
            let mut ui =
                iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
            ui.point_at(at);
            let mut all = vec![Event::Mouse(mouse::Event::CursorMoved { position: at })];
            all.extend(events);
            let _ = ui.simulate(all);
            let msgs: Vec<Msg> = ui.into_messages().collect();
            let names = msgs
                .iter()
                .map(|m| format!("{m:?}").chars().take(30).collect())
                .collect();
            for m in msgs {
                let _ = app.update(m);
            }
            names
        };
        let on_first = Point::new(strip_lead() + 100.0, 19.0);
        let pressed = step(
            &mut app,
            on_first,
            vec![Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            ))],
        );
        assert!(
            pressed.iter().any(|m| m.starts_with("TabPress")),
            "{pressed:?}"
        );
        assert_eq!(app.tab_drag, Some(0));
        let over_third = Point::new(strip_lead() + TAB_WIDTH * 2.5, 19.0);
        let moved = step(&mut app, over_third, vec![]);
        assert!(
            moved.iter().any(|m| m.starts_with("PointerMoved")),
            "moves reach the app: {moved:?}"
        );
        let after: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
        assert_eq!(after, vec![ids[1], ids[2], ids[0]]);
    }

    /// A connection that only ever says one thing, for pictures.
    struct Script(std::sync::Mutex<std::collections::VecDeque<u8>>);

    impl term_api::Transport for Script {
        fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
            loop {
                let mut q = self.0.lock().map_err(|_| std::io::Error::other("lock"))?;
                if !q.is_empty() {
                    let n = buf.len().min(q.len());
                    for (dst, src) in buf.iter_mut().zip(q.drain(..n)) {
                        *dst = src;
                    }
                    return Ok(n);
                }
                drop(q);
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
        fn write_all(&self, _: &[u8]) -> std::io::Result<()> {
            Ok(())
        }
        fn resize(&self, _: u16, _: u16) -> std::io::Result<()> {
            Ok(())
        }
        fn close(&self) {}
    }

    /// Puts a screen that shows `script` into `pane`, sized for the rectangle it will fill.
    pub(in crate::app) fn show(app: &mut App, pane: PaneId, size: (u16, u16), script: &str) {
        let scheme = app.settings.scheme_for("shell").clone();
        let config = SessionConfig {
            cols: size.0,
            rows: size.1,
            scrollback: 100,
            palette: palette_of(&scheme, 1.0),
            ..SessionConfig::default()
        };
        let transport = Arc::new(Script(std::sync::Mutex::new(
            script.replace('\n', "\r\n").into_bytes().into(),
        )));
        let session = Session::with_transport(transport, &config).expect("session");
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let snapshot = session.snapshot().expect("snapshot");
        app.panes.insert(
            pane,
            Pane {
                session: Arc::new(session),
                snapshot,
                selection: None,
                selection_done: false,
                suggestion: None,
                blocks: Vec::new(),
                above: None,
                profile: "shell".into(),
                kind: "local".into(),
                label: None,
                ended: false,
                answered: false,
                answered_at: None,
            },
        );
    }

    #[test]
    fn a_paste_goes_to_the_pane_it_was_asked_for_and_escape_closes_the_passphrase_box() {
        let (mut app, _) = App::boot();
        app.paths = None;
        let first = app.workspace.active_pane().expect("pane");
        app.pending_paste = Some(PendingPaste {
            pane: first,
            text: "ls\nls".into(),
            warnings: vec![Warning::MultipleLines],
        });
        let _ = app.update(Msg::Escape);
        assert!(app.pending_paste.is_none());
        app.unlock = Some(Unlock {
            pass: Zeroizing::new(String::new()),
            error: None,
            then: None,
        });
        let _ = app.update(Msg::Escape);
        assert!(app.unlock.is_none());
    }

    #[test]
    fn closing_a_tab_drops_what_was_kept_for_its_pane_and_its_open_boxes() {
        let (mut app, _) = App::boot();
        app.paths = None;
        app.workspace.open_tab("shell");
        let gone = app.workspace.active_pane().expect("pane");
        let index = app.workspace.active_index();
        app.sftp.insert(gone, sftp_panel::Panel::connecting());
        app.ports.insert(gone, ports_panel::Panel::default());
        app.alerts.insert(gone);
        app.tab_menu = Some(index);
        app.rename = Some(Rename {
            index,
            text: "x".into(),
        });
        let _ = app.close_tabs_now(&[index]);
        assert!(app.sftp.is_empty() && app.ports.is_empty());
        assert!(app.alerts.is_empty());
        assert!(app.tab_menu.is_none() && app.rename.is_none());
    }

    #[test]
    fn only_hosts_of_the_ssh_config_are_listed_as_imported_from_it() {
        let (mut app, _) = App::boot();
        app.settings
            .ssh_hosts
            .insert("web".into(), term_config::Profile::default());
        assert_eq!(app.found_under("web"), Some(FROM_SSH_CONFIG));
        assert_eq!(app.found_under("agent:claude"), Some(AI_AGENTS));
        assert_eq!(app.found_under("zsh"), Some(ON_THIS_COMPUTER));
        app.settings
            .config
            .profiles
            .insert("mine".into(), term_config::Profile::default());
        assert_eq!(app.found_under("mine"), None);
    }

    #[test]
    fn the_light_and_dark_buttons_repaint_the_window_and_open_panes() {
        let dir = tempfile::tempdir().expect("dir");
        let (mut app, _) = App::boot();
        app.paths = Some(term_config::Paths::at(dir.path()));
        app.settings = term_config::Settings::default();
        let pane = app.workspace.active_pane().expect("pane");
        show(&mut app, pane, (20, 4), "x\n");
        let pick = |app: &mut App, mode: &str| {
            let msg = settings_ui::Msg::ThemeMode(mode.into());
            let _ = app.update(Msg::Settings(msg));
            app.refresh(pane);
            (luma(app.look().bg), app.panes[&pane].snapshot.background)
        };
        app.open_settings();
        let light = pick(&mut app, "light");
        assert!(light.0 > 0.5, "the window is light");
        let dark = pick(&mut app, "dark");
        assert!(dark.0 < 0.5, "the window is dark again");
        assert_ne!(light.1, dark.1, "the open pane was repainted");
        app.settings.system_light = true;
        assert!(pick(&mut app, "system").0 > 0.5, "as the computer");
    }

    #[test]
    fn a_program_is_heard_through_the_system_only_while_the_window_is_away() {
        let (mut app, _) = App::boot();
        app.paths = None;
        app.settings.config.terminal.notifications = true;
        let pane = app.workspace.active_pane().expect("pane");
        let note = |app: &mut App| {
            let note = term_core::Note {
                title: String::new(),
                body: "build done".into(),
            };
            let _ = app.update(Msg::Session(pane, SessionEvent::Notify(note)));
        };
        note(&mut app);
        assert!(app.said.is_empty(), "it is in front of you");
        let _ = app.update(Msg::Away(true));
        note(&mut app);
        note(&mut app);
        assert_eq!(app.said.len(), 1, "one in five seconds");
        assert_eq!(app.said[0].1, "build done");
        app.told.clear();
        app.settings.config.terminal.notifications = false;
        note(&mut app);
        assert_eq!(app.said.len(), 1, "switched off");
    }

    #[test]
    fn a_question_about_a_command_keeps_the_keys_from_the_terminal() {
        let (mut app, _) = App::boot();
        app.paths = None;
        app.welcome = None;
        app.settings_active = false;
        assert!(!app.overlay_open());
        let pane = app.workspace.active_pane().expect("pane");
        app.danger = Some(Danger {
            pane,
            bytes: b"\r".to_vec(),
            server: "db".into(),
            command: "reboot".into(),
            kube: false,
        });
        assert!(app.overlay_open());
    }

    #[test]
    fn an_answer_to_a_cancelled_question_is_not_taken_for_the_next_one() {
        let (mut app, _) = App::boot();
        app.paths = None;
        let pane = app.workspace.active_pane().expect("pane");
        app.ask_ai = Some(AskAi {
            ticket: ticket(),
            pane,
            text: "newer".into(),
            busy: true,
            question: true,
            screen: None,
        });
        let _ = app.update(Msg::AskAnswer(0, pane, true, false, Ok("late".into())));
        assert!(app.ai_answer.is_none());
        assert!(app.ask_ai.is_some_and(|a| a.text == "newer"));
    }

    #[test]
    fn a_tab_that_ends_while_the_question_is_open_does_not_move_it_to_another() {
        let (mut app, _) = App::boot();
        app.paths = None;
        app.settings.config.features.confirm_close = true;
        let _ = app.update(Msg::NewTab);
        let _ = app.update(Msg::NewTab);
        let ids: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
        let first = app.workspace.tabs()[0].active;
        // Asked about the second tab; then the first one's shell ends.
        let _ = app.update(Msg::CloseTab(1));
        app.close_pane(first);
        let _ = app.update(Msg::ConfirmClose);
        let left: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
        assert_eq!(left, [ids[2]]);
    }

    #[test]
    fn a_press_beside_a_dialog_does_not_reach_what_is_behind_it() {
        let (mut app, _) = App::boot();
        app.paths = None;
        app.pending_close = Some(Closing::Tabs(vec![app.workspace.tabs()[0].id]));
        // The new-tab button of the strip, which the backdrop covers.
        let plus = Point::new(strip_lead() + app.tab_width() + 20.0, TAB_BAR / 2.0);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
        ui.point_at(plus);
        let _ = ui.simulate(iced_test::simulator::click());
        let messages: Vec<Msg> = ui.into_messages().collect();
        assert!(
            !messages
                .iter()
                .any(|m| matches!(m, Msg::NewTab | Msg::DragWindow)),
            "{messages:?}"
        );
    }

    /// The window as a picture, for the README: tabs, two panes, coloured output. The screens
    /// are fed from a script, so no shell runs. `GALLERY_OUT=assets/readme cargo test -p tessarum
    /// picture_of_the_window -- --ignored`.
    #[test]
    #[ignore = "writes files; run by hand"]
    fn picture_of_the_window() {
        use std::borrow::Cow;
        let Some(out) = std::env::var_os("GALLERY_OUT") else {
            return;
        };
        let (mut app, _) = App::boot();
        app.window = Size::new(1280.0, 720.0);
        // A picture behind the text, to check that layer: PICTURE_BG=/path/to/file.png.
        if let Ok(path) = std::env::var("PICTURE_BG") {
            app.settings.config.appearance.background_image = path;
        }
        // Boot opens a tab with a real shell; its screen is replaced below.
        let first = app.workspace.active_pane().expect("first pane");
        for name in ["api", "prod (ssh)", "Claude Code", "Codex"] {
            app.workspace.open_tab(name);
        }
        app.workspace.rename_tab(0, Some("shop".into()));
        app.workspace.activate(0);
        let second = app.workspace.split_active(Split::Columns).expect("split");
        let placed = app
            .workspace
            .active_tab()
            .map(|t| t.root.layout(app.area(), 4.0))
            .unwrap_or_default();
        let grid = |id: PaneId, app: &App| {
            placed
                .iter()
                .find(|(p, _)| *p == id)
                .map(|(_, r)| app.metrics.grid_for(r.w, r.h))
                .unwrap_or((80, 24))
        };
        let prompt =
            "\x1b[1;32mann@tessarum\x1b[0m \x1b[1;34m~/shop\x1b[0m \x1b[35m(main)\x1b[0m $ ";
        let left = [
            prompt,
            "npm test\n\n",
            " \x1b[32m\u{2713}\x1b[0m cart adds an item \x1b[2m(4 ms)\x1b[0m\n",
            " \x1b[32m\u{2713}\x1b[0m cart keeps the total \x1b[2m(2 ms)\x1b[0m\n",
            " \x1b[32m\u{2713}\x1b[0m checkout asks for an address \x1b[2m(11 ms)\x1b[0m\n",
            " \x1b[32m\u{2713}\x1b[0m checkout refuses an empty cart \x1b[2m(3 ms)\x1b[0m\n\n",
            "\x1b[1;32mTests: 4 passed\x1b[0m, 4 total\n\n",
            prompt,
            "npm start\n",
            "\x1b[1;31mError:\x1b[0m listen EADDRINUSE: address already in use :::8080\n",
            "    at Server.setupListenHandle (node:net:1872:16)\n",
            "    at listenInCluster (node:net:1920:12)\n\n",
            prompt,
            "\x1b[7m \x1b[0m",
        ]
        .concat();
        let right = [
            prompt,
            "git log --oneline -5\n",
            "\x1b[33m4f1c2aa\x1b[0m Checkout: ask for the address first\n",
            "\x1b[33m9d07b31\x1b[0m Cart: keep the total in cents\n",
            "\x1b[33m1a6e9c4\x1b[0m Health check for the load balancer\n",
            "\x1b[33mc02d5f8\x1b[0m Read the port from the environment\n",
            "\x1b[33m7be13d0\x1b[0m First page of the shop\n\n",
            prompt,
            "ls\n",
            "\x1b[1;34mnode_modules\x1b[0m  \x1b[1;34msrc\x1b[0m  \x1b[1;34mtest\x1b[0m  package.json  README.md\n\n",
            prompt,
        ]
        .concat();
        let (g1, g2) = (grid(first, &app), grid(second, &app));
        show(&mut app, first, g1, &left);
        show(&mut app, second, g2, &right);
        // The assistants in two other tabs: one asks for an answer, one has finished.
        let tabs: Vec<PaneId> = app
            .workspace
            .tabs()
            .iter()
            .filter_map(|t| t.root.panes().first().copied())
            .collect();
        app.agent_stopped.insert(tabs[3], Stopped::Waiting);
        app.agent_stopped.insert(tabs[4], Stopped::Done);
        // PICTURE_ANSWER=1 shows an answer card.
        if std::env::var_os("PICTURE_ANSWER").is_some()
            && let Some(id) = app.workspace.active_pane()
        {
            app.ai_answer = Some(crate::answer::Card {
                ticket: 0,
                pane: id,
                title: None,
                fix: false,
                body: Some(Ok("# Why it fails\nPort `8080` is already **in use**: another program is listening on it, so your server cannot start.\n\n- See which program holds the port\n- Stop it, or start the shop on another port\n\n```bash\nlsof -i :8080\n```\nTo use another port, run `PORT=8081 npm start`.".into())),
                context: String::new(),
            });
        }
        // PICTURE_DETAIL=1 shows the box for writing more.
        if std::env::var_os("PICTURE_DETAIL").is_some() {
            app.ai_detail = Some(AiDetail {
                pane: first,
                tail: String::new(),
                words: text_editor::Content::with_text(
                    "The port was free yesterday. I do not want to stop the other program.",
                ),
            });
        }
        // PICTURE_SELECT=1 selects a few lines, to see the Explain and Fix buttons.
        if std::env::var_os("PICTURE_SELECT").is_some()
            && let Some(id) = app.workspace.active_pane()
            && let Some(p) = app.panes.get_mut(&id)
        {
            p.selection = Some(Selection {
                anchor: (1, 0),
                head: (3, 20),
                mode: term_ui::selection::Mode::Simple,
            });
            p.selection_done = true;
        }
        // Servers that look like someone's, under made-up names.
        app.welcome = None;
        for (name, host, group, production) in [
            ("web", "web.example.com", "Production", true),
            ("database", "db.example.com", "Production", true),
            ("staging", "staging.example.com", "Staging", false),
            ("build box", "build.example.com", "Staging", false),
        ] {
            app.settings.config.profiles.insert(
                name.into(),
                term_config::Profile {
                    kind: "ssh".into(),
                    host: Some(host.into()),
                    group: Some(group.into()),
                    production: production.then_some(true),
                    ..term_config::Profile::default()
                },
            );
        }
        if std::env::var_os("PICTURE_BLANKS").is_some() {
            app.quick_form = Some(QuickForm {
                pane: first,
                title: "Container logs".into(),
                command: "docker logs --tail {?lines} {?container}".into(),
                enter: true,
                names: vec!["lines".into(), "container".into()],
                values: vec!["50".into(), "shop-api".into()],
            });
        }
        if std::env::var_os("PICTURE_FIND").is_some() {
            app.find_everywhere("cart".into());
        }
        app.paths = None;
        app.hover_tab = Some(1);
        app.sidebar_pinned = true;
        app.anim.aim(AnimKey::Sidebar, 1.0);
        app.anim.aim(AnimKey::Dock, 1.0);
        app.anim.aim(AnimKey::Tab(1), 1.0);
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(10));
            let _ = app.update(Msg::Frame(std::time::Instant::now()));
        }
        let name = app
            .settings
            .config
            .profiles
            .keys()
            .next()
            .cloned()
            .expect("a profile");
        if let Some(id) = app.workspace.active_pane()
            && let Some(p) = app.panes.get_mut(&id)
        {
            p.profile = name.clone();
            p.label = Some(name);
        }
        let font = include_bytes!("../assets/fonts/SourceSans3-Variable.ttf").as_slice();
        let symbols = include_bytes!("../assets/fonts/SymbolsNerdFontMono-Regular.ttf").as_slice();
        let settings = iced::Settings {
            fonts: vec![Cow::Borrowed(font), Cow::Borrowed(symbols)],
            default_font: Font::with_name("Source Sans 3"),
            ..iced::Settings::default()
        };
        let mut ui = iced_test::Simulator::with_size(settings, app.window, app.view());
        let shot = ui.snapshot(&app.theme()).expect("draw");
        let path = std::path::Path::new(&out).join(if app.ai_detail.is_some() {
            "ai-detail"
        } else if std::env::var_os("PICTURE_SELECT").is_some() {
            "ai-select"
        } else if app.ai_answer.is_some() {
            "ai-answer"
        } else {
            "window"
        });
        assert!(shot.matches_image(&path).expect("write"));
        let written = path.with_file_name("window-tiny-skia.png");
        let _ = std::fs::rename(written, path.with_extension("png"));
    }

    /// `cargo test -p tessarum --release view_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement"]
    fn view_cost() {
        let (mut app, _) = App::boot();
        for _ in 0..4 {
            app.workspace.open_tab("shell");
        }
        let size = Size::new(1400.0, 900.0);
        let t = std::time::Instant::now();
        for _ in 0..200 {
            let _ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
        }
        println!(
            "view + layout: {:.2} ms each",
            t.elapsed().as_secs_f64() * 1000.0 / 200.0
        );
        let t = std::time::Instant::now();
        for _ in 0..2000 {
            let _ = app.view();
        }
        println!(
            "view alone: {:.3} ms each",
            t.elapsed().as_secs_f64() * 1000.0 / 2000.0
        );
    }

    #[test]
    fn more_can_be_written_about_a_piece_of_text() {
        let (mut app, _) = App::boot();
        let pane = app.workspace.active_pane().expect("pane");
        let _ = app.update(Msg::AiDetail(pane));
        assert!(app.ai_detail.is_some() && app.overlay_open());
        let _ = app.update(Msg::Escape);
        assert!(app.ai_detail.is_none());
        assert!(detail_instruction(false, "  ").starts_with("Explain"));
        assert!(detail_instruction(false, "why twice?").ends_with("why twice?"));
        assert!(detail_instruction(true, "keep the data").ends_with("keep the data"));
    }

    #[test]
    fn a_tab_tells_what_its_assistant_does() {
        let (mut app, _) = App::boot();
        let first = app.workspace.active_pane().expect("pane");
        app.workspace.open_tab("shell");
        let mark = |app: &App| app.agent_mark(&[first]);
        app.note_agent(first, "◐ Claude Code");
        assert_eq!(mark(&app), Some(AgentMark::Working));
        app.note_agent(first, "\u{2733} Claude Code");
        assert_eq!(mark(&app), Some(AgentMark::Done));
        app.note_agent(first, "◑ Claude Code");
        assert_eq!(mark(&app), Some(AgentMark::Working));
        app.note_agent(first, "bash");
        app.workspace.activate(0);
        app.sync_title();
        assert_eq!(mark(&app), None);
    }

    #[test]
    fn a_held_tab_follows_the_pointer() {
        let (mut app, _) = App::boot();
        for _ in 0..2 {
            app.workspace.open_tab("shell");
        }
        let ids: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), 3);
        let _ = app.update(Msg::TabPress(0));
        assert_eq!(app.tab_drag, Some(0));
        let _ = app.update(Msg::PointerMoved(Point::new(
            strip_lead() + TAB_WIDTH * 2.5,
            12.0,
        )));
        let after: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
        assert_eq!(
            after,
            vec![ids[1], ids[2], ids[0]],
            "moved to the third place"
        );
        assert_eq!(app.tab_drag, Some(2));
        let _ = app.update(Msg::PointerReleased);
        assert_eq!(app.tab_drag, None);
    }

    #[test]
    fn an_address_becomes_an_ssh_profile_and_other_text_does_not() {
        let p = super::profile_from_address("root@10.0.0.5:2222").expect("address");
        assert_eq!(p.kind, "ssh");
        assert_eq!(p.user.as_deref(), Some("root"));
        assert_eq!(p.host.as_deref(), Some("10.0.0.5"));
        assert_eq!(p.port, Some(2222));
        let q = super::profile_from_address("example.org").expect("host");
        assert_eq!((q.user, q.port), (None, None));
        for bad in [
            "",
            "two words",
            "@host",
            "host:0",
            "host:99999",
            "ho$t",
            "a@",
        ] {
            assert!(super::profile_from_address(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_program_icon_decodes() {
        assert!(super::window_icon().is_some());
    }

    #[test]
    fn failures_stay_on_screen_and_confirmations_go() {
        assert!(notice_is_error("Cannot save settings: disk full"));
        assert!(notice_is_error("Transfer stopped: cancelled"));
        assert!(!notice_is_error("Received /home/a/x.txt"));
    }

    use super::{notice_is_error, prepare_paste};

    #[test]
    fn paste_settings_apply() {
        let mut t = term_config::Terminal::default();
        assert_eq!(prepare_paste("  ls -l\n", &t), "ls -l");
        t.trim_paste = false;
        assert_eq!(prepare_paste(" a\n", &t), " a\n");
        t.paste_newlines_as_spaces = true;
        assert_eq!(prepare_paste("a\r\nb\nc", &t), "a b c");
    }

    #[test]
    fn a_press_at_the_prompt_becomes_arrow_keys() {
        use term_core::{Attrs, Cell, Cursor, CursorShape};
        let (mut app, _) = App::boot();
        let pane = app.workspace.active_pane().expect("a pane");
        let mut snap = app.panes[&pane].snapshot.clone();
        app.panes.clear();
        let cell = Cell {
            ch: 'x',
            fg: snap.background,
            bg: snap.background,
            attrs: Attrs::default(),
        };
        (snap.cols, snap.rows, snap.display_offset) = (10, 3, 0);
        snap.cells = vec![cell; 30];
        snap.modes.app_cursor = false;
        snap.cursor = Some(Cursor {
            row: 1,
            col: 6,
            shape: CursorShape::Block,
        });
        assert_eq!(arrows_to(&snap, 1, 4), Some(b"\x1b[D".repeat(2)));
        assert_eq!(arrows_to(&snap, 2, 1), Some(b"\x1b[C".repeat(5)));
        // A wide character is one step over its two cells.
        snap.cells[14].attrs.spacer = true;
        assert_eq!(arrows_to(&snap, 1, 4), Some(b"\x1b[D".to_vec()));
        assert_eq!(arrows_to(&snap, 1, 6), None, "already there");
    }

    #[test]
    fn a_press_says_whose_the_keyboard_is() {
        let (mut app, _) = App::boot();
        app.settings.config.features.runbooks = true;
        let _ = app.update(Msg::ToggleRunbooks);
        assert!(
            !app.runbooks.focused,
            "opening it leaves the terminal typing"
        );
        let _ = app.update(Msg::OverDock(true));
        let _ = app.update(Msg::DockPress);
        assert!(app.runbooks.focused && !app.chat.focused);
        let _ = app.update(Msg::OverDock(false));
        let _ = app.update(Msg::DockPress);
        assert!(!app.runbooks.focused);
        let _ = app.update(Msg::ToggleRunbooks);
        assert!(!app.runbooks.open);
    }

    #[test]
    fn a_recording_opens_in_a_tab_and_is_closed_with_it() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("web-1798027500.cast");
        std::fs::write(
            &file,
            "{\"version\":2,\"width\":80,\"height\":24}\n[0.1,\"o\",\"$ uptime\\r\\n\"]\n[9.0,\"o\",\"up 3 days\\r\\n\"]\n",
        )
        .expect("write");
        let (mut app, _) = App::boot();
        app.settings.config.features.replay = true;
        app.settings.config.player.speed = 4;
        let _ = app.update(Msg::Replay(crate::replay::Msg::Open(file, 0.0)));
        let pane = app.workspace.active_pane().expect("pane");
        let player = app.players.get(&pane).expect("player");
        assert_eq!(player.replay.speed(), 4.0);
        assert!((player.replay.cast().duration() - 2.1).abs() < 1e-9);
        let _ = app.update(Msg::Replay(crate::replay::Msg::Toggle(pane)));
        assert!(!app.players[&pane].replay.playing());
        app.close_pane(pane);
        assert!(app.players.is_empty());
    }

    #[test]
    fn a_tab_with_a_recording_comes_back_as_one() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("web.cast");
        std::fs::write(&file, "{\"version\":2,\"width\":80,\"height\":24}\n").expect("write");
        let (mut app, _) = App::boot();
        app.settings.config.features.replay = true;
        let _ = app.update(Msg::Replay(crate::replay::Msg::Open(file, 0.0)));
        let pane = app.workspace.active_pane().expect("pane");
        let profiles = BTreeMap::from([(pane, app.panes[&pane].profile.clone())]);
        let saved = Saved::capture(&app.workspace, &BTreeMap::new(), &profiles);
        app.panes.clear();
        app.players.clear();
        app.restore(&saved);
        assert!(app.players.contains_key(&pane));
    }
}
