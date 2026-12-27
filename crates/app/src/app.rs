//! The window: tabs, split panes, search, paste confirmation, settings and session restore.
//!
//! The window only talks to sessions through `term-api`: every shell is opened from the module
//! registry, so SSH, serial and plugin-provided kinds will plug in the same way.

use crate::agent_state::Stopped;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::press::button;
use iced::futures::{SinkExt, StreamExt, channel::mpsc};
use iced::widget::{
    Canvas, Column, Row, center, container, mouse_area, pin, responsive, row, stack, text,
    text_editor,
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
use term_ui::{Bindings, CellMetrics, Message as TermMessage, Selection, TerminalView};

use crate::icons::{Icon, icon};
use crate::palette;
use crate::persist::Saved;
use crate::ports_panel;
use crate::settings_ui;
use crate::sftp_panel;
use agents_access::*;
use dialogs::*;
use panes::*;
use zeroize::Zeroizing;

const INITIAL_SIZE: Size = Size::new(960.0, 600.0);
const TAB_BAR: f32 = 38.0;
const SIDE_TABS: f32 = 190.0;
/// The room between two panes of a split: the line that divides them, and no more.
const GAP: f32 = 1.0;
/// How wide the place around that line is where the pointer takes hold of it.
const GRIP: f32 = 8.0;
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

/// macOS: the blur behind a see-through window keeps to its corners (see `mac`).
fn round_the_blur() -> Task<Msg> {
    #[cfg(target_os = "macos")]
    return window::oldest()
        .and_then(|id| window::run(id, |w| crate::mac::round_the_blur(w)).discard());
    #[cfg(not(target_os = "macos"))]
    Task::none()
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
/// How far one key press moves a divider, as a share of its split.
const RESIZE_STEP: f32 = 0.04;
const SIDEBAR_W: f32 = 270.0;
/// The list kept open with icons only.
const RAIL_W: f32 = 80.0;
pub(crate) const UI_FONT: Font = Font::with_name("Source Sans 3");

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
        .ok_or_else(|| crate::i18n::trf("“{}” is not installed", &[program]))?;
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
        .map_err(|_| crate::i18n::trf("“{}” did not answer", &[program]))?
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
    /// Tab (`false`) or Enter (`true`) that nothing else took: for a question with two buttons.
    DialogKey(bool),
    /// Tab that no terminal and no field took: on to the next button, or back with Shift.
    Walk(bool),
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
    /// A button of a piece of one-time advice.
    Tip(tips::Tip),
    /// The box that runs one command on the servers of a tab.
    GroupRun(group_run::Msg3),
    /// Collect the state of the server of a pane and have the model read it.
    ServerCheck(PaneId),
    /// Time to give the panes the sizes they were asked for.
    ApplySizes,
    /// The server answered where an agent's requests can come back through: pane, agent, and
    /// for each provider its port and throw-away token.
    AgentTunnels(PaneId, String, Result<Vec<(String, u16, String)>, String>),
    /// A screen reader began to read the window.
    #[cfg(target_os = "macos")]
    Watched,
    /// The screen reader has been told this.
    #[cfg(target_os = "macos")]
    Heard(term_access::Screen),
    /// The words found on the window.
    #[cfg(target_os = "macos")]
    Words(Vec<String>),
    /// A task on a server, step by step.
    ServerAgentOpen(PaneId),
    ServerAgent(server_agent::Msg2),
    Browser(containers_panel::Msg3),
    Insight(insight::Msg4),
    /// The pane in front may have moved to another folder or branch.
    ContextTick,
    ExplainPane(PaneId),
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
    /// Between the whole list and its icons.
    SidebarIcons,
    BrowseContainers(term_config::browse::Kind),
    /// The category of the strip whose servers are shown, by its place in the list.
    RailOpen(Option<usize>),
    /// Where the pointer is down the strip, so that its list can stand beside what was pressed.
    RailPointer(f32),
    /// One of the places under the strip's categories, pressed: the list beside it goes.
    RailDo(Box<Msg>),
    /// The three dots of a narrow pane: open its menu, close it, do one of its items.
    PaneMore(PaneId),
    PaneMoreClose,
    PaneMoreDo(Box<Msg>),
    /// A category of the list is folded or unfolded.
    FoldGroup(String),
    SidebarHover(bool),
    /// A key press while a shortcut is being recorded on the Hotkeys page.
    HotkeyKey(keyboard::Key, keyboard::Modifiers),
    /// Where the pointer is while the servers sidebar is open by hovering: the sidebar closes
    /// once the pointer is outside it, whatever the widgets reported.
    SidebarPointer(Point),
    SidebarFilter(String),
    SidebarEdit(String),
    SidebarNew,
    /// Keep a connection at the top of the server list, or stop doing so.
    SidebarFavorite(String),
    /// The arrow keys in the server list.
    SidebarMove(i32),
    /// Enter in its filter.
    SidebarOpen,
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
    /// The size the window asked for and the pane does not have yet.
    wanted: Option<(u16, u16)>,
    /// How long the last change of size took.
    reflow: Duration,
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
    /// The terminal is on a server marked as production.
    production: bool,
    /// Asked by the person's own chat, which is shown what it printed.
    chat: bool,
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

/// Waits without holding anything up. A task of the window is first looked at on the window's own
/// thread, so a plain sleep in one stops the whole window for as long as it sleeps.
async fn pause(wait: std::time::Duration) {
    tokio::time::sleep(wait).await;
}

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
    /// The shortcut of each command that has one, by command id, as people read it.
    keys: std::collections::HashMap<String, String>,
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

pub(crate) fn rgb(c: term_api::Color) -> Color {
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
/// Where the settings are.
#[cfg(not(test))]
fn settings_folder() -> term_config::Result<Paths> {
    Paths::default_location()
}

/// A test never touches the person's own folder: each gets one of its own, unless
/// `TESSARUM_HOME` names another.
#[cfg(test)]
fn settings_folder() -> term_config::Result<Paths> {
    if std::env::var_os("TESSARUM_HOME").is_some() {
        return Paths::default_location();
    }
    thread_local! {
        static HOME: Option<tempfile::TempDir> = tempfile::tempdir().ok();
    }
    HOME.with(|home| match home {
        Some(dir) => Ok(Paths::at(dir.path())),
        None => Paths::default_location(),
    })
}

/// Whether the window should blur the desktop behind it. The toolkit takes this only when the
/// window is created, so it is read from the settings file before the app starts.
fn startup_blur() -> bool {
    startup_config().is_some_and(|c| c.appearance.blur)
}

fn startup_config() -> Option<term_config::Config> {
    settings_folder()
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
/// Below this width the strip above a connection keeps its name and only the main buttons.
const CONN_CRAMPED_WIDTH: f32 = 460.0;
/// Under this the line holds the name and the three dots only: the rest is behind them.
const CONN_TINY_WIDTH: f32 = 320.0;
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
                radius: 6.0.into(),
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
    /// Held by the first window to run: the one that keeps the open tabs.
    #[allow(dead_code)] // Only kept: the lock goes when the file does.
    lock: Option<std::fs::File>,
    /// The settings file as last read, to tell when someone else has written it.
    config_seen: Option<String>,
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
    /// When a pane was last asked for a new size.
    size_asked: Instant,
    divider_drag: Option<DividerDrag>,
    /// The divider under the pointer.
    divider_hover: Option<usize>,
    tab_drag: Option<usize>,
    /// Where the pointer last was over the strip or a drag.
    pointer: Point,
    profile_menu: bool,
    /// Where the pointer was when the list of profiles was opened: the list drops from there.
    picker_at: Point,
    /// What is typed in the profile picker.
    picker: String,
    /// Reverse tunnels opened for agents: (pane, provider) to the server's port and the token.
    agent_tunnels: std::collections::HashMap<(PaneId, String), (u16, String)>,
    /// The highlighted line of the picker (counted over the lines it shows).
    picker_sel: usize,
    /// The servers sidebar stays open (otherwise it slides out when the pointer is at the left edge).
    sidebar_pinned: bool,
    rail_open: Option<usize>,
    /// Where the pointer is down the strip, and where it was when that category was pressed.
    rail_pointer: f32,
    rail_at: f32,
    ask_ai: Option<AskAi>,
    /// The last answer to a question, shown in a card until closed.
    ai_answer: Option<crate::answer::Card>,
    /// The follow-up question being typed under that answer.
    ai_follow: Option<String>,
    /// The box for writing more about a piece of text, before it is sent.
    ai_detail: Option<AiDetail>,
    /// The pane whose card of advice about servers is up, and whether it was ever given.
    tip: Option<PaneId>,
    server_tip_given: bool,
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
    /// The row the arrow keys are on.
    sidebar_sel: Option<usize>,
    /// The list was opened from the keyboard: the pointer does not close it.
    sidebar_keys: bool,
    /// Profiles opened lately, newest first.
    recent: Vec<String>,
    /// The palette's lines run last, newest first: they head the list.
    palette_recent: Vec<String>,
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
    pane_more: Option<PaneId>,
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
    /// The window of containers and pods.
    browser: Option<containers_panel::Browser>,
    insight: Option<insight::Insight>,
    /// Where the pane in front is, for the status bar.
    context: context::Context,
    group_run: Option<group_run::GroupRun>,
    /// Counts the runs, so that an answer to a closed box is not taken by the next one.
    group_ticket: u64,
    /// The window is not in front: what happens is said through the system.
    away: bool,
    /// The pane whose program was last told it has the focus.
    focus_told: Option<PaneId>,
    /// In a question with two buttons, the keyboard is on the one that goes ahead.
    picked: bool,
    /// Where Tab was last pressed (settings shown, something over the window): elsewhere the
    /// button it reached lets go of the keyboard.
    walked: Option<(bool, bool)>,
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
    /// What the screen reader was told last; `None` until the bridge is on the window.
    #[cfg(target_os = "macos")]
    heard: Option<term_access::Screen>,
    /// The words on the window, as last read for a screen reader.
    #[cfg(target_os = "macos")]
    page: Vec<String>,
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

/// The lock of the settings folder, or `None` while another program holds it.
fn first_window(root: &std::path::Path) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("instance.lock"))
        .ok()?;
    match file.try_lock() {
        // A file system without locks: as before.
        Ok(()) | Err(std::fs::TryLockError::Error(_)) => Some(file),
        Err(std::fs::TryLockError::WouldBlock) => None,
    }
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
        let paths = settings_folder()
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
            #[cfg(target_os = "macos")]
            heard: None,
            #[cfg(target_os = "macos")]
            page: Vec::new(),
            pending_paste: None,
            pending_close: None,
            reconnects: std::collections::HashMap::new(),
            tmux: Vec::new(),
            pending_mcp: None,
            agent_runs: HashMap::new(),
            load: HashMap::new(),
            search: None,
            size_asked: Instant::now(),
            divider_drag: None,
            divider_hover: None,
            tab_drag: None,
            pointer: Point::ORIGIN,
            profile_menu: false,
            picker_at: Point::ORIGIN,
            picker: String::new(),
            agent_tunnels: std::collections::HashMap::new(),
            picker_sel: 0,
            sidebar_pinned: false,
            rail_open: None,
            rail_pointer: 0.0,
            rail_at: 0.0,
            ask_ai: None,
            ai_answer: None,
            ai_follow: None,
            ai_detail: None,
            speaker: crate::speak::Speaker::default(),
            danger: None,
            tip: None,
            server_tip_given: false,
            welcome: None,
            update_state: settings_ui::Update::default(),
            agent_working: HashSet::new(),
            agent_stopped: HashMap::new(),
            switch_kick: false,
            sidebar_hover: false,
            sidebar_filter: String::new(),
            sidebar_sel: None,
            sidebar_keys: false,
            recent: Vec::new(),
            palette_recent: Vec::new(),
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
            lock: None,
            config_seen: paths
                .as_ref()
                .and_then(|p| std::fs::read_to_string(p.config()).ok()),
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
            pane_more: None,
            quick_group: None,
            quick_query: String::new(),
            tools: HashMap::new(),
            failed: HashMap::new(),
            quick_form: None,
            server_agent: None,
            browser: None,
            insight: None,
            context: context::Context::default(),
            group_run: None,
            group_ticket: 0,
            away: false,
            focus_told: None,
            picked: false,
            walked: None,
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
        app.sidebar_pinned = app.settings.config.window.server_list_open;
        // A second program started by hand is a second window, not a second owner of the
        // tabs: both would write them down, the last one winning.
        if let Some(paths) = paths.as_ref().filter(|_| !app.secondary && !cfg!(test)) {
            match first_window(paths.root()) {
                Some(lock) => app.lock = Some(lock),
                None => app.secondary = true,
            }
        }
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
        // Only with blur: without it the all but clear background would add a pale rim.
        let round = if app.settings.config.appearance.blur {
            round_the_blur()
        } else {
            Task::none()
        };
        (
            app,
            Task::batch([
                iced::system::theme().map(Msg::SystemTheme),
                title_grip(false),
                center_window_buttons(),
                round,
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
                success: crate::tokens::Tokens::for_background(look.bg).success,
                warning: crate::tokens::Tokens::for_background(look.bg).warning,
                danger: crate::tokens::Tokens::for_background(look.bg).danger,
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

    fn dock(&self) -> f32 {
        if self.sidebar_pinned {
            self.sidebar_width()
        } else {
            0.0
        }
    }

    /// Icons only when the list is kept open that way; over the terminal it is always whole.
    fn rail(&self) -> bool {
        self.sidebar_pinned && self.settings.config.window.server_icons && !self.sidebar_keys
    }

    fn sidebar_width(&self) -> f32 {
        if self.rail() { RAIL_W } else { SIDEBAR_W }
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
        let blocks = cfg.kind == "ssh"
            && cfg.command_blocks == Some(true)
            && cfg.tmux.is_none()
            && self.settings.config.terminal.shell_integration;
        // A session kept on the server with command blocks is joined in tmux's control mode.
        let in_control = blocks && cfg.persist == Some(true);
        if cfg.persist == Some(true) && cfg.kind == "ssh" && cfg.tmux.is_none() {
            // The shell runs in tmux (or screen) on the server, under a name that is the same
            // for this tab each time, so a new connection lands in the same session.
            let name = term_config::persist_session_name(profile, pane);
            let after = cfg.after_connect.as_deref();
            let command = if in_control {
                let shell = term_core::remote_shell_command();
                term_config::persist_blocks_command(&name, after, &shell)
            } else {
                term_config::persist_command(&name, after)
            };
            settings.insert("command".into(), command.into());
        } else if let Some(line) = &cfg.after_connect {
            settings.insert("after_connect".into(), line.clone().into());
        }
        // On a server too, where it is asked for.
        if blocks && !settings.contains_key("command") {
            settings.insert(
                "shell_command".into(),
                term_core::remote_shell_command().into(),
            );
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
        } else if in_control {
            let control = term_tmux::Control::when_asked(transport);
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
        self.offer_server_tip(pane, &cfg.kind);
        let mut snapshot = session.snapshot().map_err(|e| e.to_string())?;
        self.highlighter.apply(&mut snapshot);
        self.panes.insert(
            pane,
            Pane {
                wanted: None,
                reflow: Duration::ZERO,
                session: Arc::new(session),
                snapshot,
                selection: None,
                selection_done: false,
                suggestion: None,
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
                "Cannot open “{}”: {}",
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
                "Cannot open “{}”: {}",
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
        if self.pane_more == Some(pane) {
            self.pane_more = None;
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
            if self.settings.config.terminal.highlight_messages {
                let scheme = self.settings.scheme_for(&p.profile);
                let colours = palette_of(scheme, self.settings.config.appearance.min_contrast);
                term_core::mark_messages(
                    &mut s,
                    colours.foreground,
                    colours.ansi[1],
                    colours.ansi[3],
                );
            }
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
        let targets = self.targets(pane);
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
                    "Cannot open “{}”: {}",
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

    /// Puts text that a model wrote at the prompt, to be read and then run by the person.
    /// Nothing of it runs on its own: control characters are dropped, and several lines go
    /// in as one paste, or are asked about where the program there cannot take one.
    fn type_at_prompt(&mut self, pane: PaneId, text: &str) {
        let text = tidy_for_prompt(text);
        if text.is_empty() {
            return;
        }
        let targets = self.targets(pane);
        let bracketed = targets.iter().all(|id| {
            self.panes
                .get(id)
                .is_some_and(|p| p.snapshot.modes.bracketed_paste)
        });
        let several = text.contains('\n');
        // On production a question too: the guard at Enter reads only the last of the lines.
        if several && (!bracketed || targets.iter().any(|id| self.is_production(*id))) {
            self.pending_paste = Some(PendingPaste {
                pane,
                text,
                warnings: vec![Warning::MultipleLines],
            });
            return;
        }
        // Without a paste to wrap it in, a tab would ask the shell to complete.
        let bytes = if bracketed {
            paste_guard::encode(&text, true)
        } else {
            text.replace('\t', " ").into_bytes()
        };
        self.send(pane, &bytes);
    }

    /// The panes that what is typed in `pane` goes to.
    fn targets(&self, pane: PaneId) -> Vec<PaneId> {
        match self.workspace.active_tab() {
            Some(tab) if self.broadcast && tab.root.panes().contains(&pane) => tab.root.panes(),
            _ => vec![pane],
        }
    }

    /// The question on top, as what its two buttons do: stand back, or go ahead.
    fn question(&self) -> Option<(Msg, Msg)> {
        // In the order they are drawn, the top one first.
        if self.danger.is_some() {
            Some((Msg::CancelDanger, Msg::ConfirmDanger))
        } else if self.pending_mcp.is_some() {
            Some((Msg::McpAnswer(false), Msg::McpAnswer(true)))
        } else if self.pending_close.is_some() {
            Some((Msg::CancelClose, Msg::ConfirmClose))
        } else if self.pending_paste.is_some() {
            Some((Msg::CancelPaste, Msg::ConfirmPaste))
        } else {
            None
        }
    }

    /// Tells the programs that asked (vim, tmux) when their pane gains or loses the keyboard.
    fn tell_focus(&mut self) {
        let now = self.workspace.active_pane().filter(|id| {
            !self.away
                && !self.settings_active
                && self
                    .panes
                    .get(id)
                    .is_some_and(|p| p.snapshot.modes.focus_events)
        });
        if now == self.focus_told {
            return;
        }
        for (pane, report) in [(self.focus_told, b"\x1b[O"), (now, b"\x1b[I")] {
            if let Some(p) = pane.and_then(|id| self.panes.get(&id))
                && p.snapshot.modes.focus_events
                && let Err(e) = p.session.write(report)
            {
                tracing::warn!(%e, "cannot report the focus");
            }
        }
        self.focus_told = now;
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
                pause(wait).await;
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
            || self.pane_more.is_some()
            || self.welcome.is_some()
            || self.quick_form.is_some()
            || self.server_agent.is_some()
            || self.browser.is_some()
            || self.insight.is_some()
            || self.rail_open.is_some()
            || self.group_run.is_some()
            || self.everywhere.is_some()
            || self.library.is_some()
            || self.settings_active
    }

    // ---- update -----------------------------------------------------------------------------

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

    fn load_plugins(&mut self) {
        let Some(paths) = &self.paths else { return };
        let rights = self.settings.config.plugins.clone();
        let (plugins, problems) = term_plugin::load_all(&paths.plugins_dir(), |id| {
            rights.get(id).map(|r| r.allow.clone()).unwrap_or_default()
        });
        self.plugins = plugins;
        self.problems.extend(problems);
    }

    /// What the palette shows beside each command: the keys that run it.
    fn shortcut_labels(&self) -> std::collections::HashMap<String, String> {
        let mac = cfg!(target_os = "macos");
        let defaults = settings_ui::default_shortcuts(mac);
        Command::all()
            .into_iter()
            .filter_map(|(id, cmd)| {
                let spec = match self.settings.config.keys.get(id) {
                    Some(k) => Some(k.as_str())
                        .filter(|k| !k.trim().is_empty() && !k.eq_ignore_ascii_case("none")),
                    None => defaults.get(&cmd).map(String::as_str),
                };
                spec.map(|s| (id.to_string(), term_ui::keymap::pretty_spec(s, mac)))
            })
            .collect()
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
        items.push(palette::Item {
            title: crate::i18n::tr("Switch light or dark look").to_string(),
            hint: "theme.toggle".to_string(),
            action: palette::Action::ToggleLook,
        });
        // What was run last is at hand without typing, then the places to open, then the rest.
        items.sort_by_key(|i| {
            let at = self.palette_recent.iter().position(|t| *t == i.title);
            let rest = if matches!(i.action, palette::Action::Profile(_)) {
                0
            } else {
                1
            };
            (at.unwrap_or(usize::MAX), rest)
        });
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
        self.palette_recent.retain(|t| *t != item.title);
        self.palette_recent.insert(0, item.title.clone());
        self.palette_recent.truncate(5);
        let pane = self.workspace.active_pane();
        match item.action.clone() {
            palette::Action::ToggleLook => {
                let light = luma(self.look().bg) > 0.5;
                let mode = if light { "dark" } else { "light" };
                self.on_settings(settings_ui::Msg::ThemeMode(mode.into()));
                Task::none()
            }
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
                    return self.agent_here(pane, &id);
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
    ///
    /// The way back is asked of the server, which may take long to answer: it is asked for in the
    /// background, and the agent starts when it is there.
    fn agent_here(&mut self, pane: PaneId, id: &str) -> Task<Msg> {
        let Some(agent) = self.settings.agents.iter().find(|a| a.id == id).cloned() else {
            return Task::none();
        };
        let Some(transport) = self.ssh_transport(pane) else {
            self.notice = Some(crate::i18n::tr("This pane is not an SSH session.").into());
            return Task::none();
        };
        self.vault_used = std::time::Instant::now();
        let mut env: Vec<(String, String)> = Vec::new();
        let mut problem = None;
        let mut to_open = Vec::new();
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
            let Some((port, token)) = self.agent_tunnels.get(&(pane, pid.clone())).cloned() else {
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
                        term_config::KeyHeader::XGoogApiKey => term_aigate::KeyHeader::XGoogApiKey,
                    },
                    term_aigate::Upstream::Tls {
                        host: provider.upstream_host.to_string(),
                        port: 443,
                    },
                );
                to_open.push((pid.clone(), token, gate));
                continue;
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
            return Task::none();
        }
        if !to_open.is_empty() {
            let id = id.to_string();
            return Task::perform(
                blocking(move || {
                    let ssh = transport
                        .as_any()
                        .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                        .ok_or_else(|| "not an SSH session".to_string())?;
                    to_open
                        .into_iter()
                        .map(|(pid, token, gate)| {
                            let port = ssh.add_tunnel(Arc::new(GateTunnel(Arc::new(gate))))?;
                            Ok((pid, port, token))
                        })
                        .collect()
                }),
                move |opened| Msg::AgentTunnels(pane, id.clone(), opened),
            );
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
        Task::none()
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
                                // A plugin's line is asked about on production like a typed one.
                                if !self.held_back(pane, t.as_bytes()) {
                                    self.send(pane, t.as_bytes());
                                }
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
        self.notice = Some(crate::i18n::trf("Saved as the profile “{}”.", &[&name]));
    }

    fn tab_action(&mut self, i: usize, action: TabAction) -> Task<Msg> {
        let count = self.workspace.tabs().len();
        let Some(pane) = self.workspace.tabs().get(i).map(|t| t.active) else {
            return Task::none();
        };
        match action {
            TabAction::NewWithProfile => {
                self.profile_menu = true;
                self.picker_at = self.pointer;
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
        if self.settings.config.terminal.paste_newlines_as_spaces
            && text.trim().contains('\n')
            && !crate::answer::a_comment_would_swallow(text)
        {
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
                "Add the lines for your shell to its startup file and open a new tab. Each command then becomes a block: jump between them, and copy the output of the last one. For an SSH server with bash or zsh, switch on command blocks in its profile instead."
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
            TermMessage::Resize { cols, rows } => self.want_size(pane, cols, rows),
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
            Command::ResizePane(dir) => {
                // A maximized pane shows no dividers to move.
                if self.maximized.is_none()
                    && let Some(tab) = self.workspace.active_tab_mut()
                    && tab.root.nudge(pane, dir, RESIZE_STEP)
                {
                    self.save();
                }
            }
            Command::Servers => {
                self.sidebar_hover = true;
                self.sidebar_keys = true;
                self.sidebar_sel = Some(0);
                return iced::widget::operation::focus(chrome::SIDEBAR_FILTER);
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
            Command::Browse => return self.open_browser(term_config::browse::Kind::Docker),
            Command::Explain => self.explain_screen(),
            Command::Report => self.open_report(),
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
                    keys: self.shortcut_labels(),
                    query: String::new(),
                    selected: 0,
                    items: self.palette_items(),
                });
                return iced::widget::operation::focus(iced::widget::Id::new("palette"));
            }
            Command::MakeRunbook => self.make_runbook(pane),
            Command::CompareServers => return self.compare_servers(),
            Command::RunOnServers => return self.open_group_run(),
            Command::Agents => {
                let items = self.agent_items();
                if items.is_empty() {
                    self.notice = Some(crate::i18n::tr("No agent is running.").to_string());
                } else {
                    self.palette = Some(CommandPalette {
                        keys: self.shortcut_labels(),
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
                        keys: self.shortcut_labels(),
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

const FROM_SSH_CONFIG: &str = "Imported from .ssh/config";
const AI_AGENTS: &str = "AI agents";
/// Shells and containers found here.
const ON_THIS_COMPUTER: &str = "On this computer";

#[cfg(target_os = "macos")]
#[path = "app/access.rs"]
mod access;
#[path = "app/agents_access.rs"]
mod agents_access;
#[path = "app/chrome.rs"]
mod chrome;
#[path = "app/dialogs.rs"]
mod dialogs;
#[path = "app/events.rs"]
mod events;
#[path = "app/group_run.rs"]
mod group_run;
#[path = "app/panels.rs"]
mod panels;
#[path = "app/panes.rs"]
mod panes;
#[path = "app/replays.rs"]
mod replays;
#[path = "app/settings.rs"]
mod settings;
#[path = "app/sftp.rs"]
mod sftp;
#[path = "app/sizes.rs"]
mod sizes;
#[path = "app/tips.rs"]
mod tips;
#[path = "app/update.rs"]
mod update;
#[path = "app/vault.rs"]
mod vault;

#[path = "find_all.rs"]
mod find_all;

#[path = "containers_panel.rs"]
mod containers_panel;
#[path = "context.rs"]
mod context;
#[path = "insight.rs"]
mod insight;

#[path = "server_agent.rs"]
mod server_agent;

/// Text from a model as it may be put at a prompt: no control characters but line breaks and
/// tabs, and no line break at its end.
fn tidy_for_prompt(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[cfg(test)]
#[path = "pictures.rs"]
mod pictures;

#[cfg(test)]
#[path = "app/tests.rs"]
pub(super) mod tests;
