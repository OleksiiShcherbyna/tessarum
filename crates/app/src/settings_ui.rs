//! The Settings page: a sidebar of sections and the controls of each.
//!
//! The model is plain data: [`change`] edits a [`Config`] for one message, so the rules (limits,
//! steps) are tested without a window. [`view`] draws it.

use iced::widget::{Column, column, container, row, text, text_editor};
use iced::{Background, Border, Color, Element, Fill, Font, Length, Theme};
use term_config::{Config, TabPosition};
use term_ui::Command;
use zeroize::Zeroizing;

use crate::icons::{Icon, icon};
use crate::kit::{self, button, pick_list, text_input};

/// A sidebar section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Application,
    Appearance,
    Terminal,
    ColorScheme,
    Highlight,
    QuickCommands,
    Workspaces,
    Window,
    Hotkeys,
    Profiles,
    Vault,
    Agents,
    Plugins,
    Ssh,
    ConfigFile,
}

impl Section {
    /// The sections as the sidebar groups them.
    pub const GROUPS: [(&'static str, &'static [Section]); 4] = [
        (
            "General",
            &[
                Section::Application,
                Section::Appearance,
                Section::Terminal,
                Section::ColorScheme,
                Section::Window,
                Section::Hotkeys,
            ],
        ),
        (
            "Connections",
            &[
                Section::Profiles,
                Section::Ssh,
                Section::Vault,
                Section::Agents,
            ],
        ),
        (
            "Tools",
            &[
                Section::Highlight,
                Section::QuickCommands,
                Section::Workspaces,
                Section::Plugins,
            ],
        ),
        ("Advanced", &[Section::ConfigFile]),
    ];

    pub fn title(self) -> &'static str {
        crate::i18n::tr(match self {
            Section::Application => "Application",
            Section::Appearance => "Appearance",
            Section::Terminal => "Terminal",
            Section::ColorScheme => "Color scheme",
            Section::Highlight => "Highlight",
            Section::QuickCommands => "Quick commands",
            Section::Workspaces => "Workspaces",
            Section::Window => "Window",
            Section::Hotkeys => "Hotkeys",
            Section::Profiles => "Profiles",
            Section::Vault => "Vault",
            Section::Agents => "AI agents",
            Section::Plugins => "Plugins",
            Section::Ssh => "SSH",
            Section::ConfigFile => "Config file",
        })
    }

    /// The icon in the sidebar.
    pub fn icon(self) -> Icon {
        match self {
            Section::Application => Icon::Window,
            Section::Appearance => Icon::Brush,
            Section::Terminal => Icon::Terminal,
            Section::ColorScheme => Icon::Palette,
            Section::Highlight => Icon::Highlighter,
            Section::QuickCommands => Icon::Play,
            Section::Workspaces => Icon::Layout,
            Section::Window => Icon::Window,
            Section::Hotkeys => Icon::Keyboard,
            Section::Profiles => Icon::Profiles,
            Section::Vault => Icon::Key,
            Section::Agents => Icon::Agent,
            Section::Plugins => Icon::Puzzle,
            Section::Ssh => Icon::Server,
            Section::ConfigFile => Icon::Code,
        }
    }
}

/// What the user can do on the page.
#[derive(Debug, Clone)]
pub enum Msg {
    Section(Section),
    Scheme(String),
    FontFamily(String),
    FontSize(f32),
    Contrast(f32),
    Ligatures(bool),
    ReducedMotion(bool),
    TabPosition(String),
    Scrollback(usize),
    CopyOnSelect(bool),
    RightClickPaste(bool),
    PasteWarnings(bool),
    Cursor(String),
    CursorBlink(bool),
    WordSeparators(String),
    TrimPaste(bool),
    PasteNewlines(bool),
    RestoreSession(bool),
    CheckAtStart(bool),
    CheckUpdates,
    InstallUpdate,
    SyncFolder(String),
    SftpEditor(String),
    RunbooksDir(String),
    PlayerSpeed(u32),
    PlayerPause(u32),
    PlayerDir(String),
    /// Copy the settings to the sync folder (`true`) or take them from it.
    SyncNow(bool),
    Edit(text_editor::Action),
    SaveRaw,
    ReloadRaw,
    VaultFirst(String),
    VaultSecond(String),
    VaultCreate,
    VaultUnlock,
    VaultLock,
    VaultName(String),
    VaultKind(String),
    VaultValue(String),
    VaultAdd,
    /// Open an agent in a new tab.
    AgentOpen(String),
    /// Text typed in a provider's key field.
    AiKeyInput(String, String),
    AiKeySave(String),
    AiKeyRemove(String),
    SchemeLight(String),
    Search(String),
    ProfileFilter(String),
    SchemeFilter(String),
    ShowDefaults,
    DefaultProfile(String),
    ProfileNew(String),
    ProfileEdit(String),
    ProfileField(crate::profile_form::Key, String),
    ProfileSave,
    ProfileAgent(bool),
    ProfileX11(bool),
    ProfileProduction(bool),
    ProfilePersist(bool),
    ProfileTab(bool),
    /// Window opacity, in percent.
    Opacity(f32),
    /// The picture behind the text: a file path, empty for none.
    BackgroundImage(String),
    /// How much the colour scheme covers the picture, in percent.
    BackgroundCover(f32),
    Blur(bool),
    /// A switch of the Plugins page: the feature id and the new state.
    Feature(&'static str, bool),
    /// Does nothing; lets a row react to the pointer.
    ProfileDelete,
    ProfileCancel,
    HighlightPattern(String),
    HighlightColor(String),
    HighlightBold(bool),
    HighlightAdd,
    QcName(String),
    QcCommand(String),
    QcEnter(bool),
    /// The category of the command being written.
    QcPick(CategoryChoice),
    /// A category is unfolded in the list, or folded.
    QcOpen(String),
    QcEdit(term_config::QuickCommand),
    QcDelete(term_config::QuickCommand),
    QcCancel,
    QcCatName(String),
    QcCatAdd,
    QcCatRename(String),
    QcCatRenameText(String),
    QcCatRenameDone,
    QcCatDelete(String),
    QcCatRestore(String),
    QcAdd,
    WsName(String),
    WsSave,
    WsOpen(String),
    WsDelete(String),
    HighlightRemove(usize),
    RevealConfig,
    SchemeTab(bool),
    ThemeMode(String),
    StatusBar(bool),
    HideTabNumbers(bool),
    HideTabClose(bool),
    Bell(bool),
    FlashTaskbar(bool),
    LongCommandAlert(bool),
    Notifications(bool),
    SuggestCommands(bool),
    ShellIntegration(bool),
    InputMethod(bool),
    HighlightMessages(bool),
    MarkSuccessful(bool),
    QuietFor(String),
    Padding(String),
    TabWidth(String),
    ResetSection,
    LinePadding(String),
    FontWeight(String),
    BoldWeight(String),
    Language(String),
    Open(Section),
    VaultKeychain(bool),
    VaultAutolock(String),
    VaultFile(String),
    VaultFilePass(String),
    VaultExport,
    VaultImport,
    VaultDelete(String),
    /// Start (Some) or stop (None) listening for a new shortcut for a command id.
    HotkeyCapture(Option<String>),
    /// Give a command this shortcut (id, spec).
    HotkeySet(String, String),
    /// Turn a command's shortcut off.
    HotkeyOff(String),
    /// Back to the built-in shortcut.
    HotkeyReset(String),
    AskProvider(String),
    AskModel(String),
    ChatProvider(crate::chat::Choice),
    ChatModel(crate::models::Model),
    ChatKeep(bool),
    /// Open one of the project's web pages in the browser.
    OpenUrl(String),
    /// Typing the name of a new group.
    GroupName(String),
    /// Make the group named in the box.
    GroupAdd,
    /// Remove a group; its connections go to the top level.
    GroupDelete(String),
    /// A new connection of a kind inside a group (group, kind).
    ProfileNewIn(String, String),
    /// Pick a file of another program and take its servers.
    ImportServers,
    /// Take the machines a cloud's command line tool lists.
    ImportCloud(&'static str),
}

/// Page state that is not part of the config.
pub struct State {
    pub section: Section,
    /// The command whose new shortcut is being typed on the Hotkeys page.
    pub capturing: Option<String>,
    /// The name typed for a new group.
    pub group_name: String,
    pub raw: text_editor::Content,
    /// Why the raw text was not saved.
    pub raw_error: Option<String>,
    pub vault: VaultForm,
    /// Keys being typed on the AI agents page, by provider id.
    pub ai_keys: std::collections::BTreeMap<String, Zeroizing<String>>,
    /// What is typed in the search box.
    pub search: String,
    /// What is typed in the filter on the Profiles page.
    pub profile_filter: String,
    /// What is typed in the scheme search on the Color scheme page.
    pub scheme_filter: String,
    /// The Color scheme page is showing the light set.
    pub scheme_light_tab: bool,
    /// The new highlight rule being typed: pattern, colour, bold.
    pub hl_pattern: String,
    pub hl_color: String,
    pub hl_bold: bool,
    /// Why the rule was not added.
    pub hl_error: Option<String>,
    /// The profile being edited or created.
    pub profile_form: Option<crate::profile_form::ProfileForm>,
    /// The quick command being typed.
    pub qc_name: String,
    /// The category id picked in the form; empty: by the command.
    pub qc_group: String,
    /// The category unfolded in the list.
    pub qc_open: String,
    /// The command the form is changing.
    pub qc_editing: Option<term_config::QuickCommand>,
    /// The category being renamed and what is typed for it.
    pub qc_renaming: Option<(String, String)>,
    pub qc_cat_name: String,
    pub qc_cat_error: Option<String>,
    pub qc_command: String,
    pub qc_enter: bool,
    pub qc_error: Option<String>,
    pub ws_name: String,
    pub ws_error: Option<String>,
}

/// What is typed on the Vault page. Wiped when dropped.
#[derive(Default)]
pub struct VaultForm {
    pub first: Zeroizing<String>,
    pub second: Zeroizing<String>,
    pub name: String,
    pub kind: String,
    pub value: Zeroizing<String>,
    /// Backup file path and its passphrase.
    pub file: String,
    pub file_pass: Zeroizing<String>,
    pub error: Option<String>,
    pub info: Option<String>,
}

/// The vault as the page needs to see it. Never contains a secret.
pub enum VaultInfo {
    /// No vault file yet.
    Missing,
    /// There is a file, but it is not open.
    Locked,
    /// Open: names and kinds of the entries.
    Open(Vec<(String, String)>),
}

impl State {
    /// Empties the form of the commands.
    pub fn forget_command(&mut self) {
        self.qc_name.clear();
        self.qc_command.clear();
        self.qc_group.clear();
        self.qc_enter = true;
        self.qc_editing = None;
        self.qc_error = None;
    }

    pub fn new(config_text: &str) -> Self {
        Self {
            section: Section::Appearance,
            search: String::new(),
            profile_filter: String::new(),
            scheme_filter: String::new(),
            scheme_light_tab: false,
            hl_pattern: String::new(),
            hl_color: "#ff5555".into(),
            hl_bold: false,
            hl_error: None,
            profile_form: None,
            qc_name: String::new(),
            qc_group: String::new(),
            qc_open: String::new(),
            qc_editing: None,
            qc_renaming: None,
            qc_cat_name: String::new(),
            qc_cat_error: None,
            qc_command: String::new(),
            qc_enter: true,
            qc_error: None,
            ws_name: String::new(),
            ws_error: None,
            ai_keys: std::collections::BTreeMap::new(),
            capturing: None,
            group_name: String::new(),
            raw: text_editor::Content::with_text(config_text),
            raw_error: None,
            vault: VaultForm {
                kind: "password".into(),
                ..VaultForm::default()
            },
        }
    }
}

pub const SCROLLBACK_CHOICES: [usize; 6] = [1_000, 10_000, 25_000, 50_000, 100_000, 500_000];

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

/// Puts the settings of one page back to their defaults. Returns true when something changed.
pub fn reset_section(config: &mut Config, section: Section) -> bool {
    let before = config.clone();
    let d = Config::default();
    match section {
        Section::Appearance => config.appearance = d.appearance,
        Section::Terminal => config.terminal = d.terminal,
        Section::Window => config.window = d.window,
        _ => {}
    }
    *config != before
}

/// Applies a settings message to the config. Returns true when the config changed.
/// Messages about the page itself (sections, the raw editor) do nothing here.
pub fn change(config: &mut Config, msg: &Msg) -> bool {
    let before = config.clone();
    match msg {
        Msg::Scheme(s) => config.appearance.scheme = s.clone(),
        Msg::StatusBar(v) => config.window.status_bar = *v,
        Msg::HideTabNumbers(v) => config.window.hide_tab_numbers = *v,
        Msg::HideTabClose(v) => config.window.hide_tab_close = *v,
        Msg::Bell(v) => config.terminal.bell = *v,
        Msg::FlashTaskbar(v) => config.terminal.flash_taskbar = *v,
        Msg::LongCommandAlert(v) => config.terminal.long_command_alert = *v,
        Msg::Notifications(v) => config.terminal.notifications = *v,
        Msg::SuggestCommands(v) => config.terminal.suggest_commands = *v,
        Msg::ShellIntegration(v) => config.terminal.shell_integration = *v,
        Msg::InputMethod(v) => config.terminal.input_method = *v,
        Msg::HighlightMessages(v) => config.terminal.highlight_messages = *v,
        Msg::MarkSuccessful(v) => config.command_marks.successful = *v,
        Msg::QuietFor(v) => config.command_header.quiet_for.clone_from(v),
        Msg::FontWeight(v) => config.appearance.font_weight = v.clone(),
        Msg::BoldWeight(v) => config.appearance.bold_weight = v.clone(),
        Msg::LinePadding(v) => {
            config.appearance.line_padding = v.parse().unwrap_or(0.0_f32).clamp(0.0, 12.0);
        }
        Msg::ResetSection => {}
        Msg::TabWidth(v) => config.window.tab_width = v.clone(),
        Msg::Padding(v) => config.terminal.padding = v.parse().unwrap_or(8).min(48),
        Msg::Language(l) => config.appearance.language = l.clone(),
        Msg::Search(_)
        | Msg::ProfileFilter(_)
        | Msg::SchemeFilter(_)
        | Msg::ShowDefaults
        | Msg::ProfileNew(_)
        | Msg::ProfileEdit(_)
        | Msg::ProfileField(..)
        | Msg::ProfileSave
        | Msg::ProfileAgent(_)
        | Msg::CheckUpdates
        | Msg::SyncNow(_)
        | Msg::InstallUpdate
        | Msg::ProfileX11(_)
        | Msg::ProfileProduction(_)
        | Msg::ProfilePersist(_)
        | Msg::ProfileTab(_)
        | Msg::ProfileDelete
        | Msg::ProfileCancel
        | Msg::HighlightPattern(_)
        | Msg::HighlightColor(_)
        | Msg::HighlightBold(_)
        | Msg::HighlightAdd
        | Msg::QcName(_)
        | Msg::QcCommand(_)
        | Msg::QcEnter(_)
        | Msg::QcPick(_)
        | Msg::QcOpen(_)
        | Msg::QcEdit(_)
        | Msg::QcDelete(_)
        | Msg::QcCancel
        | Msg::QcAdd
        | Msg::QcCatName(_)
        | Msg::QcCatAdd
        | Msg::QcCatRename(_)
        | Msg::QcCatRenameText(_)
        | Msg::QcCatRenameDone
        | Msg::QcCatDelete(_)
        | Msg::QcCatRestore(_)
        | Msg::WsName(_)
        | Msg::WsSave
        | Msg::WsOpen(_)
        | Msg::WsDelete(_)
        | Msg::RevealConfig
        | Msg::SchemeTab(_)
        | Msg::HotkeyCapture(_)
        | Msg::OpenUrl(_)
        | Msg::GroupName(_)
        | Msg::ProfileNewIn(..)
        | Msg::Open(_) => {}
        Msg::HotkeySet(id, spec) => {
            // One shortcut, one command: whoever had it loses it.
            let taken: Vec<String> = config
                .keys
                .iter()
                .filter(|(k, v)| *k != id && v.eq_ignore_ascii_case(spec))
                .map(|(k, _)| k.clone())
                .collect();
            for k in taken {
                config.keys.insert(k, "none".to_string());
            }
            config.keys.insert(id.clone(), spec.clone());
        }
        Msg::AskProvider(p) => config.ask_ai.provider = p.clone(),
        Msg::AskModel(m) => config.ask_ai.model = m.clone(),
        Msg::ChatProvider(choice) => {
            config.ai_chat.provider = choice.0.map_or("auto", |b| b.id()).to_string();
            // A model of somebody else would not be known to this one.
            config.ai_chat.model.clear();
        }
        Msg::ChatKeep(on) => config.ai_chat.keep = *on,
        Msg::ChatModel(m) => {
            config.ai_chat.model = m.id.clone();
        }
        Msg::GroupAdd => {}
        Msg::GroupDelete(name) => {
            config.groups.retain(|g| g != name);
            for p in config.profiles.values_mut() {
                if p.group.as_deref() == Some(name.as_str()) {
                    p.group = None;
                }
            }
        }
        Msg::HotkeyOff(id) => {
            config.keys.insert(id.clone(), "none".to_string());
        }
        Msg::HotkeyReset(id) => {
            config.keys.remove(id);
        }
        Msg::ThemeMode(m) => {
            let a = &mut config.appearance;
            a.theme_mode = m.clone();
            if m == "dark" && built_in_light(&a.scheme) {
                let light = std::mem::replace(&mut a.scheme, "dark".into());
                a.scheme_light.get_or_insert(light);
            }
        }
        Msg::DefaultProfile(n) => config.default_profile = n.clone(),
        Msg::HighlightRemove(i) => {
            if *i < config.highlight.len() {
                config.highlight.remove(*i);
            }
        }
        Msg::SchemeLight(s) => {
            config.appearance.scheme_light =
                (s != FOLLOW_OFF && s != crate::i18n::tr(FOLLOW_OFF)).then(|| s.clone());
        }
        Msg::FontFamily(f) => config.appearance.font_family = f.trim().to_string(),
        Msg::FontSize(delta) => {
            config.appearance.font_size =
                round1((config.appearance.font_size + delta).clamp(6.0, 72.0));
        }
        Msg::Contrast(delta) => {
            config.appearance.min_contrast =
                round1((config.appearance.min_contrast + delta).clamp(1.0, 21.0));
        }
        Msg::Blur(v) => config.appearance.blur = *v,
        Msg::Feature(id, on) => config.features.set(id, *on),
        Msg::BackgroundImage(path) => config.appearance.background_image = path.trim().to_string(),
        Msg::BackgroundCover(percent) => {
            config.appearance.background_cover = (percent / 100.0).clamp(0.2, 1.0);
        }
        Msg::Opacity(percent) => {
            config.appearance.opacity = (percent / 100.0).clamp(0.2, 1.0);
        }
        Msg::Ligatures(v) => config.appearance.ligatures = *v,
        Msg::ReducedMotion(v) => config.appearance.reduced_motion = *v,
        Msg::TabPosition(p) => {
            config.window.tab_position = match p.as_str() {
                "bottom" => TabPosition::Bottom,
                "left" => TabPosition::Left,
                "right" => TabPosition::Right,
                _ => TabPosition::Top,
            };
        }
        Msg::Scrollback(n) => config.terminal.scrollback = *n,
        Msg::CopyOnSelect(v) => config.terminal.copy_on_select = *v,
        Msg::RightClickPaste(v) => config.terminal.right_click_paste = *v,
        Msg::PasteWarnings(v) => config.terminal.paste_warnings = *v,
        Msg::Cursor(v) => config.terminal.cursor.clone_from(v),
        Msg::CursorBlink(v) => config.terminal.cursor_blink = *v,
        Msg::WordSeparators(v) => config.terminal.word_separators.clone_from(v),
        Msg::TrimPaste(v) => config.terminal.trim_paste = *v,
        Msg::PasteNewlines(v) => config.terminal.paste_newlines_as_spaces = *v,
        Msg::VaultKeychain(v) => config.vault.use_keychain = *v,
        Msg::VaultAutolock(v) => {
            config.vault.autolock_minutes = v
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        }
        Msg::RestoreSession(v) => config.window.restore_session = Some(*v),
        Msg::CheckAtStart(v) => config.window.check_updates = Some(*v),
        Msg::SyncFolder(v) => config.sync_folder = (!v.is_empty()).then(|| v.clone()),
        Msg::SftpEditor(v) => config.sftp_editor = (!v.is_empty()).then(|| v.clone()),
        Msg::PlayerSpeed(v) => config.player.speed = *v,
        Msg::PlayerPause(v) => config.player.longest_pause = *v,
        Msg::PlayerDir(v) => config.player.dir = (!v.is_empty()).then(|| v.clone()),
        Msg::RunbooksDir(v) => config.runbooks_dir = (!v.is_empty()).then(|| v.clone()),
        // The page itself and the vault are handled by the window.
        _ => {}
    }
    *config != before
}

/// A host of `~/.ssh/config` as it is shown: the heading above already says where it is from.
fn without_suffix(name: &str) -> String {
    name.trim_end_matches(term_config::SSH_CONFIG_SUFFIX)
        .to_string()
}

/// A list of fixed words, shown in the language of the window. The message carries the word
/// itself, whatever was shown.
fn translated_pick<'a, const N: usize>(
    words: [&'static str; N],
    chosen: &str,
    message: fn(String) -> Msg,
) -> iced::widget::PickList<'a, String, Vec<String>, String, Msg> {
    let shown = |w: &'static str| crate::i18n::tr(w).to_string();
    pick_list(
        words.map(shown).to_vec(),
        words.into_iter().find(|w| *w == chosen).map(shown),
        move |picked| {
            let word = words.into_iter().find(|w| crate::i18n::tr(w) == picked);
            message(word.map_or(picked, str::to_string))
        },
    )
}

fn position_name(p: TabPosition) -> &'static str {
    match p {
        TabPosition::Top => "top",
        TabPosition::Bottom => "bottom",
        TabPosition::Left => "left",
        TabPosition::Right => "right",
    }
}

fn muted(fg: Color) -> Color {
    Color { a: 0.6, ..fg }
}

/// One setting: title and description on the left, the control on the right.
/// Every setting on the pages, for the search box: section, title, extra words (config keys and
/// synonyms).
pub const INDEX: &[(Section, &str, &str)] = &[
    (
        Section::Application,
        "Sync folder",
        "sync dropbox icloud syncthing sync_folder",
    ),
    (
        Section::Application,
        "Look for updates at start",
        "update version check_updates",
    ),
    (
        Section::Application,
        "Restore tabs on start",
        "restore session window",
    ),
    (
        Section::Application,
        "Reduce motion",
        "animations accessibility reduced_motion",
    ),
    (Section::Appearance, "Color scheme", "theme colors scheme"),
    (
        Section::Appearance,
        "Window transparency",
        "opacity transparent see-through blur",
    ),
    (
        Section::Workspaces,
        "Workspaces",
        "layout save restore session tabs panes",
    ),
    (
        Section::QuickCommands,
        "Quick commands",
        "snippets macros send command run",
    ),
    (
        Section::Highlight,
        "Highlight rules",
        "highlight regex pattern colour color error warning",
    ),
    (
        Section::ColorScheme,
        "Switch color scheme",
        "theme_mode dark light system always",
    ),
    (
        Section::Appearance,
        "Scheme in light mode",
        "light dark system scheme_light",
    ),
    (Section::Appearance, "Font", "font_family typeface"),
    (
        Section::Appearance,
        "Other font",
        "font_family name ubuntu arial",
    ),
    (Section::Appearance, "Font size", "font_size zoom"),
    (
        Section::Appearance,
        "Minimum contrast",
        "min_contrast readable",
    ),
    (
        Section::Appearance,
        "Language",
        "language locale russian ukrainian english",
    ),
    (
        Section::Appearance,
        "Text weight",
        "font_weight bold_weight light bold",
    ),
    (
        Section::Appearance,
        "Line spacing",
        "line_padding leading height",
    ),
    (Section::Appearance, "Ligatures", "ligatures arrows"),
    (Section::Terminal, "Scrollback", "history lines buffer"),
    (
        Section::Terminal,
        "Copy on select",
        "copy_on_select clipboard",
    ),
    (
        Section::Terminal,
        "Right click pastes",
        "right_click_paste mouse",
    ),
    (
        Section::Terminal,
        "Warn before risky paste",
        "paste_warnings bracketed",
    ),
    (
        Section::Terminal,
        "Trim pasted text",
        "trim_paste whitespace",
    ),
    (
        Section::Terminal,
        "Line breaks in paste become spaces",
        "paste_newlines_as_spaces",
    ),
    (
        Section::Terminal,
        "Text padding",
        "padding margin terminal.padding",
    ),
    (
        Section::Terminal,
        "Cursor shape",
        "cursor block beam underline",
    ),
    (Section::Terminal, "Blinking cursor", "cursor_blink"),
    (
        Section::Terminal,
        "Word separators",
        "word_separators double click",
    ),
    (
        Section::Window,
        "Tab bar position",
        "tabs top bottom left right",
    ),
    (Section::Window, "Tab width", "tab_width fixed dynamic fill"),
    (Section::Window, "Status bar", "status_bar footer grid size"),
    (
        Section::Window,
        "Hide tab numbers",
        "hide_tab_numbers shortcut digits",
    ),
    (
        Section::Window,
        "Hide the close button on tabs",
        "hide_tab_close cross x",
    ),
    (
        Section::Terminal,
        "Mark tabs when the bell rings",
        "bell dot alert",
    ),
    (
        Section::Terminal,
        "Flash the taskbar on the bell",
        "flash_taskbar dock bounce attention",
    ),
    (
        Section::Terminal,
        "Tell me when a long command ends",
        "long_command_alert finished background notify",
    ),
    (
        Section::Terminal,
        "System notifications",
        "notifications system away background agent finished osc",
    ),
    (
        Section::Terminal,
        "Suggest commands while typing",
        "suggest_commands history autocomplete grey",
    ),
    (
        Section::Terminal,
        "Command blocks",
        "shell_integration zsh marks prompt exit",
    ),
    (
        Section::Terminal,
        "Colour errors and warnings",
        "highlight_messages error warning command not found red yellow",
    ),
    (
        Section::Terminal,
        "Input methods",
        "input_method ime chinese japanese korean compose dead keys",
    ),
    (Section::Vault, "Lock after", "autolock_minutes idle"),
    (
        Section::Vault,
        "Use the system keychain",
        "use_keychain passphrase",
    ),
];

/// The entries that match every word typed (case ignored), in page order.
pub fn search(query: &str) -> Vec<(Section, &'static str)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    INDEX
        .iter()
        .filter(|(s, title, extra)| {
            let hay =
                format!("{} {title} {} {extra}", s.title(), crate::i18n::tr(title)).to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .map(|(s, t, _)| (*s, *t))
        .collect()
}

/// The entry that turns the light-mode scheme off.
const FOLLOW_OFF: &str = "automatic";

fn built_in_light(name: &str) -> bool {
    term_config::builtin_schemes()
        .iter()
        .any(|s| s.name == name && term_config::is_light(s))
}

/// The choices for the vault's idle lock, as shown.
const AUTOLOCK_CHOICES: [&str; 5] = [
    "never",
    "5 minutes",
    "15 minutes",
    "30 minutes",
    "60 minutes",
];

fn autolock_label(minutes: u32) -> String {
    if minutes == 0 {
        "never".into()
    } else {
        format!("{minutes} minutes")
    }
}

/// The idle time as the list shows it; a time set by hand in the file shows as it is.
fn shown_autolock(minutes: u32) -> String {
    let label = autolock_label(minutes);
    AUTOLOCK_CHOICES
        .into_iter()
        .find(|c| *c == label)
        .map_or(label, |c| crate::i18n::tr(c).to_string())
}

/// A switch: a quiet track with a grey knob when off, the accent with a white knob when on.
/// The extra features of the Plugins page: title, what it does, and the id of its switch under
/// `[features]`. What is always there is not listed: there is nothing to turn on.
const CATALOG: [(&str, &str, &str); 22] = [
    (
        "Command marks",
        "A dot at the right of the line of a command that failed; a click copies what it printed. Needs command blocks (Settings, Terminal).",
        "command_marks",
    ),
    (
        "Command header",
        "While you scroll back through a long output, the command it belongs to is named in the upper right corner; a click goes to it. Needs command blocks.",
        "command_header",
    ),
    (
        "AI chat",
        "A panel on the right, opened by the button beside the settings. Only what you write in it is sent.",
        "chat",
    ),
    (
        "Server load",
        "Load, CPU, memory and disk of the SSH server in the status bar. Linux servers only.",
        "server_load",
    ),
    (
        "Move the cursor by click",
        "Option-click (Alt-click) in the line you are typing puts the cursor there.",
        "click_cursor",
    ),
    (
        "Runbooks",
        "Markdown files whose commands run one at a time by button, in a panel on the right.",
        "runbooks",
    ),
    (
        "Session player",
        "Recordings play back in a tab, with search through them and a summary of what was done.",
        "replay",
    ),
    (
        "Continue agent conversations",
        "An agent tab brought back at launch goes on where it was, in the same folder.",
        "agent_resume",
    ),
    (
        "Branch and ports on agent tabs",
        "An agent's tab shows the git branch of its folder and the ports its programs listen on.",
        "agent_info",
    ),
    (
        "Password managers",
        "A profile can take its password from 1Password (op://...) or Bitwarden (bw:name).",
        "password_managers",
    ),
    (
        "Changes panel",
        "What changed in the folder of the tab since the last commit, file by file, on the right.",
        "changes",
    ),
    (
        "Confirm before closing",
        "Asks before a tab or all tabs are closed.",
        "confirm_close",
    ),
    (
        "Automatic sudo password",
        "Types the vault entry named sudo when sudo asks for a password.",
        "auto_sudo",
    ),
    (
        "One-time codes (TOTP)",
        "Types the code for two-step logins from the vault entry totp:<profile>, a secret in base32.",
        "one_time_codes",
    ),
    (
        "Backups of settings",
        "Keeps dated copies of the settings file, the last twenty, in a backups folder next to it.",
        "backups",
    ),
    (
        "Keep scrollback on clear",
        "Clear pushes the screen into history instead of erasing it.",
        "keep_scrollback",
    ),
    (
        "Control from agents (MCP)",
        "An agent can list and read terminals; typing needs your yes each time. Add the command tessarum mcp to the agent as an MCP server.",
        "mcp",
    ),
    (
        "Read aloud",
        "A Read button by selected text, and a palette command, speak it with the system's voice. Nothing leaves the computer.",
        "read_aloud",
    ),
    (
        "Explain failed commands",
        "When a command ends with an error, a button to ask what went wrong appears. Needs command blocks. Nothing is sent until you press it.",
        "explain_failed",
    ),
    (
        "Ask before dangerous Kubernetes commands",
        "In a local terminal too, when the current context looks like production (prod, prd, live).",
        "kube_guard",
    ),
    (
        "Record production sessions",
        "What a server marked as production prints is written to the recordings folder. What you type is not.",
        "record_production",
    ),
    (
        "Commands that fit the server",
        "Opening the Commands menu asks the server which tools it has, and shows their categories first.",
        "server_tools",
    ),
];

fn toggler(is_checked: bool) -> crate::switch::Switch {
    crate::switch::switch(is_checked)
}

/// The logo's image handle, made once: a new handle on every redraw makes the picture load
/// again and blink.
fn logo_handle() -> iced::widget::image::Handle {
    static HANDLE: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    HANDLE
        .get_or_init(|| {
            iced::widget::image::Handle::from_bytes(
                include_bytes!("../../../packaging/icon/icon-128.png").as_slice(),
            )
        })
        .clone()
}

/// The built-in shortcuts, worked out once (the search through every key is not cheap).
fn default_shortcuts(mac: bool) -> &'static std::collections::HashMap<Command, String> {
    static DEFAULTS: std::sync::OnceLock<std::collections::HashMap<Command, String>> =
        std::sync::OnceLock::new();
    DEFAULTS.get_or_init(|| term_ui::keymap::default_specs(mac))
}

/// A small heading that groups the settings under it.
fn group<'a>(title: &'static str) -> Element<'a, Msg> {
    container(
        text(crate::i18n::tr(title).to_uppercase())
            .size(12)
            .color(Color {
                a: 0.62,
                ..Color::WHITE
            })
            .style(|theme: &Theme| iced::widget::text::Style {
                color: Some(kit::tk(theme).text_muted),
            }),
    )
    .padding(iced::Padding::ZERO.top(24).bottom(4))
    .into()
}

thread_local! {
    /// The window is too narrow for the page's usual rows. Set as the page is built.
    static NARROW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Width of the window under which rows of the page fold.
pub const NARROW_WINDOW: f32 = 860.0;

fn narrow() -> bool {
    NARROW.with(std::cell::Cell::get)
}

/// The colours a shell line is highlighted with, on a page whose text is `fg`.
fn shell_colors(fg: Color) -> crate::tokens::Tokens {
    use crate::tokens::{DAYLIGHT, MIDNIGHT, Tokens, luminance};
    let page = if luminance(fg) > 0.5 {
        MIDNIGHT.surface_0
    } else {
        DAYLIGHT.surface_0
    };
    Tokens::for_background(page)
}

/// Under the switch of the AI chat: who answers there, and with which model.
fn chat_options<'a>(
    col: Column<'a, Msg>,
    config: &Config,
    models: &[crate::models::Model],
    fg: Color,
) -> Column<'a, Msg> {
    use crate::chat::{Backend, Choice};
    let chosen = Backend::from_id(&config.ai_chat.provider);
    let mut everybody = vec![Choice(None)];
    everybody.extend(Backend::ALL.map(|b| Choice(Some(b))));
    let col = col.push(setting(
        fg,
        crate::i18n::tr("Who answers in the chat"),
        crate::i18n::tr(
            "Automatic is whoever answers the other questions. One that is not on this computer is passed over.",
        ),
        pick_list(everybody, Some(Choice(chosen)), Msg::ChatProvider).text_size(13),
    ));
    let col = col.push(setting(
        fg,
        crate::i18n::tr("Keep the conversation"),
        crate::i18n::tr(
            "It is there after a restart, in a private file on this computer. New chat removes it.",
        ),
        toggler(config.ai_chat.keep).on_toggle(Msg::ChatKeep),
    ));
    if chosen.is_none() {
        return col;
    }
    let model = models
        .iter()
        .find(|m| m.id == config.ai_chat.model)
        .cloned()
        .unwrap_or_else(|| {
            crate::models::Model::new(&*config.ai_chat.model, &*config.ai_chat.model)
        });
    col.push(setting(
        fg,
        crate::i18n::tr("Chat model"),
        crate::i18n::tr("default leaves the choice to the program or provider."),
        pick_list(models.to_vec(), Some(model), Msg::ChatModel).text_size(13),
    ))
}

/// Between buttons that are choices of one thing: close enough to read as a set, far enough to
/// read as separate buttons.
const BETWEEN_CHOICES: f32 = 10.0;

/// A category of the list of commands in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryChoice {
    /// Empty: by the command.
    pub id: String,
    title: String,
}

impl std::fmt::Display for CategoryChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.id.is_empty() {
            f.write_str(crate::i18n::tr("Category by the command"))
        } else {
            f.write_str(&self.title)
        }
    }
}

/// A small button with an icon and a hint.
fn tool<'a>(glyph: Icon, label: &'static str, msg: Msg) -> Element<'a, Msg> {
    crate::kit::hint(
        button(icon(glyph, 12.0).center())
            .padding([4, 8])
            .style(kit::ghost)
            .on_press(msg),
        label,
        None,
    )
}

/// The page of the commands: the categories with what is in them, and a form to write one.
fn quick_page<'a>(state: &'a State, config: &'a Config, fg: Color) -> Element<'a, Msg> {
    let listed = crate::quick::all(config);
    let groups = crate::quick::groups(config, &listed);
    let mut choices = vec![CategoryChoice {
        id: String::new(),
        title: String::new(),
    }];
    choices.extend(groups.iter().map(|g| CategoryChoice {
        id: g.id.clone(),
        title: g.title.clone(),
    }));
    let picked = choices.iter().find(|c| c.id == state.qc_group).cloned();

    let mut list = Column::new().spacing(2);
    for group in groups {
        let open = state.qc_open == group.id;
        let renaming = state.qc_renaming.as_ref().filter(|(id, _)| *id == group.id);
        let head: Element<'a, Msg> = match renaming {
            Some((_, name)) => row![
                text_input(crate::i18n::tr("Name"), name)
                    .on_input(Msg::QcCatRenameText)
                    .on_submit(Msg::QcCatRenameDone)
                    .padding([4, 10])
                    .width(Fill),
                tool(Icon::Check, "Save", Msg::QcCatRenameDone),
            ]
            .spacing(6)
            .align_y(iced::Center)
            .into(),
            None => row![
                button(
                    row![
                        icon(
                            if open {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            11.0
                        ),
                        text(group.title).size(14).width(Fill),
                        text(group.commands.len().to_string())
                            .size(11)
                            .color(muted(fg)),
                    ]
                    .spacing(8)
                    .align_y(iced::Center)
                )
                .width(Fill)
                .padding([5, 8])
                .style(kit::ghost)
                .on_press(Msg::QcOpen(group.id.clone())),
                tool(Icon::Pencil, "Rename", Msg::QcCatRename(group.id.clone())),
                tool(Icon::Trash, "Delete", Msg::QcCatDelete(group.id.clone())),
            ]
            .spacing(8)
            .align_y(iced::Center)
            .into(),
        };
        list = list.push(head);
        if !open {
            continue;
        }
        for &i in &group.commands {
            let q = &listed[i];
            list = list.push(
                row![
                    // One line in any window: a narrow one gives the name less room.
                    text(q.name.clone())
                        .size(13)
                        .width(if narrow() { 100.0 } else { 160.0 }),
                    container(
                        iced::widget::rich_text(crate::answer::shell_spans(
                            &q.command,
                            shell_colors(fg),
                            Font::MONOSPACE,
                        ))
                        .size(12),
                    )
                    .width(Fill),
                    text(if q.enter {
                        ""
                    } else {
                        crate::i18n::tr("no Enter")
                    })
                    .size(11)
                    .color(muted(fg)),
                    tool(Icon::Pencil, "Change", Msg::QcEdit(q.clone())),
                    tool(Icon::Trash, "Delete", Msg::QcDelete(q.clone())),
                ]
                .spacing(8)
                .padding(iced::Padding::ZERO.left(26))
                .align_y(iced::Center),
            );
        }
        if group.commands.is_empty() {
            list = list.push(
                container(
                    text(crate::i18n::tr("No commands yet."))
                        .size(12)
                        .color(muted(fg)),
                )
                .padding(iced::Padding::ZERO.left(26)),
            );
        }
        if crate::quick::has_removed(config, &group.id) {
            list = list.push(
                container(
                    button(text(crate::i18n::tr("Bring back ready commands")).size(12))
                        .padding([3, 8])
                        .style(kit::secondary)
                        .on_press(Msg::QcCatRestore(group.id.clone())),
                )
                .padding(iced::Padding::ZERO.left(26)),
            );
        }
    }

    let add_category = row![
        text_input(crate::i18n::tr("New category"), &state.qc_cat_name)
            .on_input(Msg::QcCatName)
            .on_submit(Msg::QcCatAdd)
            .padding([8, 12])
            .width(Fill),
        button(text(crate::i18n::tr("Add category")).size(14))
            .style(kit::secondary)
            .on_press(Msg::QcCatAdd),
    ]
    .spacing(8)
    .align_y(iced::Center);
    // Adding comes first: under a long list it would be out of sight.
    let mut categories = Column::new().spacing(10).push(add_category).push(list);
    if let Some(e) = &state.qc_cat_error {
        categories = categories.push(text(e.as_str()).size(13).color(crate::tokens::DANGER));
    }
    let gone = crate::quick::removed(config);
    if !gone.is_empty() {
        let mut back = iced::widget::Row::new().spacing(8);
        for (id, title) in gone {
            back = back.push(
                button(text(title).size(12))
                    .padding([3, 10])
                    .style(kit::secondary)
                    .on_press(Msg::QcCatRestore(id.to_string())),
            );
        }
        categories = categories
            .push(
                text(crate::i18n::tr("Removed; press one to bring it back:"))
                    .size(12)
                    .color(muted(fg)),
            )
            .push(back.wrap());
    }

    let editing = state.qc_editing.is_some();
    let mut buttons = row![
        pick_list(choices, picked, Msg::QcPick).text_size(13),
        toggler(state.qc_enter).on_toggle(Msg::QcEnter),
        text(crate::i18n::tr("Enter")).size(13),
        button(
            text(crate::i18n::tr(if editing {
                "Save"
            } else {
                "Add command"
            }))
            .size(14)
        )
        .style(crate::kit::primary)
        .on_press(Msg::QcAdd),
    ]
    .spacing(8)
    .align_y(iced::Center);
    if editing {
        buttons = buttons.push(
            button(text(crate::i18n::tr("Cancel")).size(14))
                .style(kit::secondary)
                .on_press(Msg::QcCancel),
        );
    }
    let mut form = Column::new()
        .spacing(10)
        .push(folding(
            text_input(crate::i18n::tr("Name"), &state.qc_name)
                .on_input(Msg::QcName)
                .padding([8, 12])
                .width(180),
            text_input("sudo systemctl status nginx", &state.qc_command)
                .on_input(Msg::QcCommand)
                .on_submit(Msg::QcAdd)
                .font(Font::MONOSPACE)
                .padding([8, 12])
                .width(Fill),
        ))
        .push(buttons.wrap());
    if let Some(e) = &state.qc_error {
        form = form.push(text(e.as_str()).size(13).color(crate::tokens::DANGER));
    }
    column![
        setting(
            fg,
            "Quick commands",
            "Commands you send to a session from the Commands button above an SSH pane, or from the command palette in any pane. They are typed for you, as if from the keyboard. A part written as {?name} is asked for before the command runs.",
            text(""),
        ),
        // The form first: it is there without scrolling, and a pencil below fills it.
        form,
        container(categories)
            .padding(12)
            .width(Fill)
            .style(kit::card),
    ]
    .spacing(14)
    .into()
}

/// Two parts of a row: side by side, or one under the other in a narrow window.
fn folding<'a>(
    lead: impl Into<Element<'a, Msg>>,
    tail: impl Into<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    if narrow() {
        column![lead.into(), tail.into()].spacing(8).into()
    } else {
        row![lead.into(), tail.into()]
            .spacing(8)
            .align_y(iced::Center)
            .into()
    }
}

/// One setting as a flat row with a line under it: title and hint on the left, the control on
/// the right.
fn setting<'a>(
    fg: Color,
    title: &'static str,
    hint: &'static str,
    control: impl Into<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let (title, hint) = (crate::i18n::tr(title), crate::i18n::tr(hint));
    // In a narrow window the control gives way, so the words beside it keep their room.
    let limit = if narrow() { 160.0 } else { f32::INFINITY };
    let mut label = Column::new()
        .spacing(4)
        .width(Fill)
        .push(text(title).size(14));
    if !hint.is_empty() {
        label = label.push(
            text(hint)
                .size(12)
                .color(muted(fg))
                .width(Length::FillPortion(1)),
        );
    }
    column![
        container(
            row![
                label,
                container(control.into())
                    .max_width(limit)
                    .align_right(Length::Shrink)
            ]
            .spacing(24)
            .align_y(iced::Center),
        )
        .padding([11, 0])
        .width(Fill),
        kit::hline(),
    ]
    .into()
}

fn stepper<'a>(label: String, down: Msg, up: Msg) -> Element<'a, Msg> {
    row![
        button(icon(Icon::Minus, 12.0).center())
            .width(30)
            .style(kit::secondary)
            .on_press(down),
        container(text(label).size(14).center())
            .width(56)
            .center_x(56),
        button(icon(Icon::Plus, 12.0).center())
            .width(30)
            .style(kit::secondary)
            .on_press(up),
    ]
    .spacing(6)
    .align_y(iced::Center)
    .into()
}

/// The three colours the page is drawn with: sidebar, page and text.
#[derive(Clone, Copy)]
pub struct Colors {
    pub bg: Color,
    pub fg: Color,
    /// The scheme in use, for the preview.
    pub preview: Preview,
}

/// Where looking for and installing a newer version stands.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub enum Update {
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Available(term_update::Found),
    Installing,
    Installed(String),
    Failed(String),
}

/// The words and the button for an [`Update`] state.
fn update_row<'a>(state: &Update, fg: Color) -> Element<'a, Msg> {
    let tr = crate::i18n::tr;
    let (line, label, press) = match state {
        Update::Unknown => (
            String::new(),
            tr("Check for updates"),
            Some(Msg::CheckUpdates),
        ),
        Update::Checking => (String::new(), tr("Checking..."), None),
        Update::UpToDate => (
            tr("This is the newest version.").to_string(),
            tr("Check for updates"),
            Some(Msg::CheckUpdates),
        ),
        Update::Available(found) => (
            crate::i18n::trf("Version {} is out.", &[&found.version]),
            tr("Install update"),
            Some(Msg::InstallUpdate),
        ),
        Update::Installing => (String::new(), tr("Installing..."), None),
        Update::Installed(version) => (
            crate::i18n::trf(
                "Version {} is installed. It starts the next time you open Tessarum.",
                &[version],
            ),
            tr("Check for updates"),
            None,
        ),
        Update::Failed(why) => (
            why.clone(),
            tr("Check for updates"),
            Some(Msg::CheckUpdates),
        ),
    };
    let button = button(
        row![icon(Icon::Refresh, 13.0), text(label).size(14)]
            .spacing(8)
            .align_y(iced::Center),
    )
    .padding([8, 14])
    .style(kit::secondary)
    .on_press_maybe(press);
    let mut all = column![button].spacing(6);
    if !line.is_empty() {
        all = all.push(text(line).size(12).color(muted(fg)));
    }
    all.into()
}

/// Facts for the Plugins and SSH pages, gathered by the app.
#[derive(Default, Clone)]
pub struct Extras {
    /// The models of whoever is chosen to answer in the chat.
    pub chat_models: Vec<crate::models::Model>,
    /// Whether a newer version is out.
    pub update: Update,
    /// Every colour scheme with the colours the list draws.
    pub schemes: Vec<SchemeSwatch>,
    /// Name, version, what it asks for, what is granted.
    pub plugins: Vec<(String, String, Vec<String>, Vec<String>)>,
    /// Hosts offered from the OpenSSH config.
    pub ssh_hosts: Vec<String>,
    /// Names of the saved workspaces.
    pub workspaces: Vec<String>,
    /// SSH profiles in the settings file.
    pub ssh_profiles: Vec<String>,
    /// Agents on offer: id, name, found on this machine, provider ids.
    pub agents: Vec<(String, String, bool, Vec<String>)>,
    /// Who answers Explain, Fix and Ask AI now.
    pub answers: String,
    /// The window is narrow: rows fold.
    pub narrow: bool,
}

/// One scheme as the Color scheme page lists it.
#[derive(Clone)]
pub struct SchemeSwatch {
    pub name: String,
    pub fg: Color,
    pub bg: Color,
    pub ansi: [Color; 16],
}

/// What the colour scheme preview draws.
#[derive(Clone, Copy)]
pub struct Preview {
    pub fg: Color,
    pub bg: Color,
    pub cursor: Color,
    pub selection: Color,
    pub ansi: [Color; 16],
}

/// A sample of the scheme: the 16 colours, a line with a selection and a cursor, and a line of
/// text that is hard to read on purpose, so low contrast shows.
fn scheme_preview<'a>(p: Preview) -> Element<'a, Msg> {
    let swatch = |c: Color| -> Element<'a, Msg> {
        container(text(""))
            .width(28)
            .height(20)
            .style(move |_| container::Style {
                background: Some(Background::Color(c)),
                border: Border {
                    radius: crate::tokens::radius::XS.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    };
    let mut normal = iced::widget::Row::new().spacing(4);
    let mut bright = iced::widget::Row::new().spacing(4);
    for (i, c) in p.ansi.iter().enumerate() {
        if i < 8 {
            normal = normal.push(swatch(*c));
        } else {
            bright = bright.push(swatch(*c));
        }
    }
    let mono = iced::Font::MONOSPACE;
    let on = |t: iced::widget::Text<'a>, c: Color| -> Element<'a, Msg> {
        container(t)
            .style(move |_| container::Style {
                background: Some(Background::Color(c)),
                ..container::Style::default()
            })
            .into()
    };
    let line = |content: Element<'a, Msg>| content;
    let sample = column![
        line(
            row![
                text("$ ls -la ").font(mono).size(13).color(p.fg),
                on(
                    text("selected").font(mono).size(13).color(p.fg),
                    p.selection
                ),
                on(text(" ").font(mono).size(13), p.cursor),
            ]
            .into()
        ),
        line(
            text("error: not found")
                .font(mono)
                .size(13)
                .color(p.ansi[1])
                .into()
        ),
        line(
            text("ok  done  https://example.org")
                .font(mono)
                .size(13)
                .color(p.ansi[2])
                .into()
        ),
        line(
            text("dim text on the background")
                .font(mono)
                .size(13)
                .color(p.ansi[8])
                .into()
        ),
    ]
    .spacing(2);
    container(column![normal, bright, sample].spacing(8))
        .padding(12)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg)),
            border: Border {
                color: Color { a: 0.2, ..p.fg },
                width: 1.0,
                radius: crate::tokens::radius::MD.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Draws the whole page. `bg` is the colour of the page and of the sidebar.
pub fn view<'a>(
    state: &'a State,
    config: &'a Config,
    schemes: &[String],
    problems: &'a [String],
    vault: &VaultInfo,
    colors: Colors,
    extras: &Extras,
) -> Element<'a, Msg> {
    let Colors { bg, fg, preview } = colors;
    NARROW.with(|n| n.set(extras.narrow));
    let mut nav = Column::new().spacing(1).padding([16, 10]).width(208);
    nav = nav.push(
        text_input(crate::i18n::tr("Search settings"), &state.search)
            .on_input(Msg::Search)
            .size(13),
    );
    for (title, members) in Section::GROUPS {
        nav = nav.push(
            container(text(crate::i18n::tr(title).to_uppercase()).size(11).style(
                |theme: &Theme| iced::widget::text::Style {
                    color: Some(kit::tk(theme).text_muted),
                },
            ))
            .padding(iced::Padding::ZERO.top(16).bottom(4).left(10)),
        );
        for s in members {
            let selected = *s == state.section;
            nav = nav.push(
                iced::widget::button(
                    row![
                        icon(s.icon(), 14.0).width(20).center(),
                        text(s.title()).size(13)
                    ]
                    .spacing(10)
                    .align_y(iced::Center),
                )
                .width(Fill)
                .padding([6, 10])
                .on_press(Msg::Section(*s))
                .style(move |theme: &Theme, status| {
                    let t = kit::tk(theme);
                    iced::widget::button::Style {
                        background: if selected {
                            Some(Background::Color(t.accent_subtle))
                        } else if matches!(
                            status,
                            iced::widget::button::Status::Hovered
                                | iced::widget::button::Status::Pressed
                        ) {
                            Some(Background::Color(t.surface_2))
                        } else {
                            None
                        },
                        text_color: if selected {
                            t.accent
                        } else if matches!(status, iced::widget::button::Status::Hovered) {
                            t.text_primary
                        } else {
                            t.text_secondary
                        },
                        border: Border {
                            radius: crate::tokens::radius::MD.into(),
                            ..Border::default()
                        },
                        ..iced::widget::button::Style::default()
                    }
                }),
            );
        }
    }
    let sidebar = container(
        iced::widget::scrollable(nav).direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(0)
                .scroller_width(0),
        )),
    )
    .height(Fill);
    let found = search(&state.search);
    let page: Element<'a, Msg> = if state.search.trim().is_empty() {
        page_for(state, config, schemes, vault, fg, preview, extras)
    } else {
        let mut col = Column::new().spacing(6);
        if found.is_empty() {
            col = col.push(
                text(crate::i18n::tr(
                    "Nothing matches. Try a shorter word, or edit by key in Config file.",
                ))
                .size(13)
                .color(muted(fg)),
            );
        }
        for (section, title) in found {
            col = col.push(
                button(
                    row![
                        text(crate::i18n::tr(title)).size(14).width(Fill),
                        text(section.title()).size(12),
                    ]
                    .spacing(12),
                )
                .width(Fill)
                .padding([8, 12])
                .style(kit::secondary)
                .on_press(Msg::Open(section)),
            );
        }
        col.into()
    };
    let mut content = Column::new().spacing(0).padding([28, 40]).push(
        column![
            row![
                text(state.section.title()).size(22).width(Fill),
                if matches!(
                    state.section,
                    Section::Appearance | Section::Terminal | Section::Window
                ) {
                    Element::from(
                        button(text(crate::i18n::tr("Reset to defaults")).size(13))
                            .style(kit::secondary)
                            .on_press(Msg::ResetSection),
                    )
                } else {
                    Element::from(container(text("")))
                },
            ]
            .align_y(iced::Center),
            container(kit::hline()).padding(iced::Padding::ZERO.top(12)),
        ]
        .spacing(0),
    );
    if !problems.is_empty() && state.section != Section::ConfigFile {
        content = content.push(
            text(crate::i18n::trf(
                "Config problems: {}",
                &[&problems.join("; ")],
            ))
            .size(12)
            .color(crate::tokens::WARNING),
        );
    }
    let content = content
        .push(container(page).padding(iced::Padding::ZERO.top(18)))
        .max_width(720);
    // The config file page gives its height to the editor. In a narrow window the buttons under
    // it take most of that, so there the page scrolls and the editor has a height of its own.
    let body: Element<'a, Msg> = if state.section == Section::ConfigFile && !narrow() {
        content.height(Fill).into()
    } else {
        crate::tokens::vscroll(content).width(Fill).into()
    };
    container(row![
        sidebar,
        kit::vline(),
        container(body).width(Fill).height(Fill)
    ])
    .width(Fill)
    .height(Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        ..container::Style::default()
    })
    .into()
}

/// The controls of the page `state.section` is on.
/// The form for one profile.
fn profile_editor<'a>(
    form: &'a crate::profile_form::ProfileForm,
    schemes: &[String],
    fg: Color,
) -> Element<'a, Msg> {
    use crate::profile_form::Key;
    let mut col = Column::new().spacing(4).push(
        text(format!(
            "{} · {}",
            if form.original.is_some() {
                crate::i18n::tr("Edit profile")
            } else {
                crate::i18n::tr("New profile")
            },
            form.kind
        ))
        .size(18),
    );
    // Two tabs: the everyday fields, and the rest.
    let tab = |label: &'static str, advanced: bool| {
        let on = form.advanced == advanced;
        button(text(crate::i18n::tr(label)).size(13))
            .padding([5, 14])
            .style(move |theme: &Theme, status| {
                if on {
                    kit::primary(theme, status)
                } else {
                    kit::secondary(theme, status)
                }
            })
            .on_press(Msg::ProfileTab(advanced))
    };
    col = col.push(
        container(row![tab("General", false), tab("Advanced", true)].spacing(BETWEEN_CHOICES))
            .padding([8, 0]),
    );
    let shown = if form.advanced {
        form.advanced_keys()
    } else {
        form.general_keys()
    };
    for (key, label) in shown {
        let value: &str = match key {
            Key::Name => &form.name,
            Key::Program => &form.program,
            Key::Args => &form.args,
            Key::Cwd => &form.cwd,
            Key::Scheme => &form.scheme,
            Key::Host => &form.host,
            Key::User => &form.user,
            Key::Port => &form.port,
            Key::Identity => &form.identity,
            Key::VaultPassword => &form.vault_password,
            Key::Jump => &form.jump,
            Key::Device => &form.device,
            Key::Baud => &form.baud,
            Key::Group => &form.group,
            Key::Color => &form.color,
            Key::Env => &form.env,
            Key::Forwards => &form.forwards,
            Key::AfterConnect => &form.after_connect,
            Key::VaultPassphrase => &form.vault_passphrase,
            Key::DataBits => &form.data_bits,
            Key::Parity => &form.parity,
            Key::StopBits => &form.stop_bits,
            Key::Flow => &form.flow,
        };
        let control: Element<'a, Msg> = if matches!(key, Key::Parity | Key::Flow) {
            let options: Vec<String> = if key == Key::Parity {
                ["", "none", "even", "odd"].map(String::from).to_vec()
            } else {
                ["", "none", "software", "hardware"]
                    .map(String::from)
                    .to_vec()
            };
            pick_list(options, Some(value.to_string()), move |v| {
                Msg::ProfileField(key, v)
            })
            .width(260)
            .into()
        } else if key == Key::Scheme {
            pick_list(
                std::iter::once(String::new())
                    .chain(schemes.iter().cloned())
                    .collect::<Vec<_>>(),
                Some(form.scheme.clone()),
                move |v| Msg::ProfileField(Key::Scheme, v),
            )
            .width(260)
            .into()
        } else {
            text_input("", value)
                .on_input(move |v| Msg::ProfileField(key, v))
                .padding([6, 10])
                .width(260)
                .into()
        };
        col = col.push(setting(fg, crate::i18n::tr(label), "", control));
    }
    if form.kind == "ssh" || form.kind == "mosh" {
        col = col.push(setting(
            fg,
            crate::i18n::tr("Keep working when the connection drops"),
            crate::i18n::tr(
                "Runs the shell in tmux (or screen) on the server and reconnects by itself, back into the same session.",
            ),
            toggler(form.persist).on_toggle(Msg::ProfilePersist),
        ));
    }
    if (form.kind == "ssh" || form.kind == "mosh") && !form.advanced {
        col = col.push(setting(
            fg,
            crate::i18n::tr("Production server"),
            crate::i18n::tr(
                "Marked in red. Commands that delete, stop or restart something are asked about before they run.",
            ),
            toggler(form.production).on_toggle(Msg::ProfileProduction),
        ));
    }
    if (form.kind == "ssh" || form.kind == "mosh") && form.advanced {
        col = col.push(setting(
            fg,
            crate::i18n::tr("Use the SSH agent"),
            "",
            toggler(form.agent).on_toggle(Msg::ProfileAgent),
        ));
    }
    if form.kind == "ssh" && form.advanced {
        col = col.push(setting(
            fg,
            crate::i18n::tr("X11 forwarding"),
            crate::i18n::tr(
                "Shows windows of graphical programs from the server. Needs an X server on this computer (XQuartz on macOS). Only for servers you trust.",
            ),
            toggler(form.x11).on_toggle(Msg::ProfileX11),
        ));
    }
    if let Some(e) = &form.error {
        col = col.push(text(e.as_str()).size(13).color(crate::tokens::DANGER));
    }
    let mut buttons = row![
        button(text(crate::i18n::tr("Save")).size(14))
            .style(crate::kit::primary)
            .on_press(Msg::ProfileSave),
        button(text(crate::i18n::tr("Cancel")).size(14))
            .style(kit::secondary)
            .on_press(Msg::ProfileCancel),
    ]
    .spacing(8);
    if form.original.is_some() {
        buttons = buttons.push(
            button(text(crate::i18n::tr("Delete")).size(14))
                .style(kit::danger)
                .on_press(Msg::ProfileDelete),
        );
    }
    col.push(container(buttons).padding(iced::Padding::ZERO.top(12)))
        .into()
}

fn page_for<'a>(
    state: &'a State,
    config: &'a Config,
    schemes: &[String],
    vault: &VaultInfo,
    fg: Color,
    preview: Preview,
    extras: &Extras,
) -> Element<'a, Msg> {
    crate::switch::begin_page(state.section as u8);
    let a = &config.appearance;
    let t = &config.terminal;
    match state.section {

        Section::Application => {
            let link = |glyph: Icon, title: &'static str, hint: &'static str, url: &'static str| {
                button(
                    row![
                        icon(glyph, 18.0).width(26).center().color(muted(fg)),
                        column![
                            text(crate::i18n::tr(title)).size(15),
                            text(crate::i18n::tr(hint)).size(12).color(muted(fg)),
                        ]
                        .spacing(1),
                    ]
                    .spacing(10)
                    .align_y(iced::Center),
                )
                .padding([6, 8])
                .style(kit::ghost)
                .on_press(Msg::OpenUrl(url.to_string()))
            };
            let about = column![
                iced::widget::image(logo_handle())
                .width(72)
                .height(72),
                text("Tessarum").size(34),
                text(format!("{} {}", crate::i18n::tr("Version"), env!("CARGO_PKG_VERSION")))
                    .size(13)
                    .color(muted(fg)),
                update_row(&extras.update, fg),
            ]
            .spacing(8);
            let links = column![
                link(
                    Icon::Bug,
                    "Report a problem",
                    "Open the issue page on GitHub",
                    "https://github.com/OleksiiShcherbyna/tessarum/issues/new",
                ),
                link(
                    Icon::Github,
                    "GitHub",
                    "Source code",
                    "https://github.com/OleksiiShcherbyna/tessarum",
                ),
                link(
                    Icon::Book,
                    "What's new",
                    "See the changes in each release",
                    "https://github.com/OleksiiShcherbyna/tessarum/releases",
                ),
            ]
            .spacing(6);
            column![
                row![about.width(Fill), links.width(Fill)].spacing(24),
                group("Application settings"),
                setting(
                    fg,
                    "Look for updates at start",
                    "Asks GitHub whether a newer version is out. Nothing is installed without your click.",
                    toggler(config.window.check_updates != Some(false))
                        .on_toggle(Msg::CheckAtStart),
                ),
                setting(
                    fg,
                    "Sync folder",
                    "A folder that Dropbox, iCloud Drive or Syncthing keeps the same on your computers, such as ~/Dropbox/tessarum. Settings, colour schemes and the encrypted vault are copied there.",
                    column![
                        text_input(
                            "~/Dropbox/tessarum",
                            config.sync_folder.as_deref().unwrap_or_default()
                        )
                        .on_input(Msg::SyncFolder)
                        .width(240),
                        row![
                            button(text(crate::i18n::tr("Send from here")).size(13))
                                .style(kit::secondary)
                                .on_press(Msg::SyncNow(true)),
                            button(text(crate::i18n::tr("Get to here")).size(13))
                                .style(kit::secondary)
                                .on_press(Msg::SyncNow(false)),
                        ]
                        .spacing(6),
                    ]
                    .spacing(6),
                ),
                setting(
                    fg,
                    "Restore tabs on start",
                    "Reopen the tabs and panes from last time, in the same folders.",
                    toggler(config.window.restore_session != Some(false))
                        .on_toggle(Msg::RestoreSession),
                ),
                setting(
                    fg,
                    "Reduce motion",
                    "Turn off animations.",
                    toggler(a.reduced_motion).on_toggle(Msg::ReducedMotion),
                ),
                text(crate::i18n::tr(
                    "Settings live in config.toml (Config file); the encrypted vault, known hosts and plugins sit next to it."
                ))
                .size(12)
                .color(muted(fg)),
            ]
            .spacing(12)
            .into()
        }
        Section::Appearance => column![
            group("Colors"),
            setting(
                fg,
                "Color scheme",
                "Built-in and your own from the schemes folder.",
                pick_list(schemes.to_vec(), Some(a.scheme.clone()), Msg::Scheme).width(220),
            ),
            scheme_preview(preview),
            setting(
                fg,
                "Scheme in light mode",
                "Used when the look is light. \"automatic\" takes the built-in light scheme.",
                pick_list(
                    std::iter::once(crate::i18n::tr(FOLLOW_OFF).to_string())
                        .chain(schemes.iter().cloned())
                        .collect::<Vec<_>>(),
                    Some(
                        a.scheme_light
                            .clone()
                            .unwrap_or_else(|| crate::i18n::tr(FOLLOW_OFF).to_string()),
                    ),
                    Msg::SchemeLight,
                )
                .width(220),
            ),
            group("Text"),
            setting(
                fg,
                "Font",
                "Pick an installed font, or type any name below. Empty means the system monospace font.",
                pick_list(
                    std::iter::once(crate::i18n::tr("System default").to_string())
                        .chain(crate::fonts::installed().iter().cloned())
                        .collect::<Vec<_>>(),
                    Some(if a.font_family.is_empty() {
                        crate::i18n::tr("System default").to_string()
                    } else {
                        a.font_family.clone()
                    }),
                    |f: String| {
                        Msg::FontFamily(if f == crate::i18n::tr("System default") {
                            String::new()
                        } else {
                            f
                        })
                    },
                )
                .width(220),
            ),
            setting(
                fg,
                "Other font",
                "The name of any installed font.",
                text_input(crate::i18n::tr("system default"), &a.font_family)
                    .on_input(Msg::FontFamily)
                    .width(220),
            ),
            setting(
                fg,
                "Font size",
                "In points. Cmd/Ctrl with + and - zoom the current session.",
                stepper(
                    format!("{}", a.font_size),
                    Msg::FontSize(-1.0),
                    Msg::FontSize(1.0)
                ),
            ),
            group("Window"),
            setting(
                fg,
                "Window transparency",
                "How see-through the window is: 100% is solid.",
                row![
                    iced::widget::slider(20.0..=100.0, a.opacity * 100.0, Msg::Opacity)
                        .step(5.0_f32)
                        .width(180),
                    text(format!("{:.0}%", a.opacity * 100.0))
                        .size(14)
                        .width(44)
                        .center(),
                ]
                .spacing(10)
                .align_y(iced::Center),
            ),
            setting(
                fg,
                "Background picture",
                "The path of a PNG or JPEG file shown behind the text. Empty means none.",
                text_input("/path/to/picture.png", &a.background_image)
                    .on_input(Msg::BackgroundImage)
                    .width(260),
            ),
            setting(
                fg,
                "Picture cover",
                "How much of the colour scheme covers the picture: 100% hides it.",
                row![
                    iced::widget::slider(20.0..=100.0, a.background_cover * 100.0, Msg::BackgroundCover)
                        .step(5.0_f32)
                        .width(180),
                    text(format!("{:.0}%", a.background_cover * 100.0))
                        .size(14)
                        .width(44)
                        .center(),
                ]
                .spacing(10)
                .align_y(iced::Center),
            ),
            setting(
                fg,
                "Blur behind the window",
                "Blurs the desktop showing through a see-through window. Takes effect the next time the app starts. Works on macOS and on KDE Wayland; elsewhere it does nothing.",
                toggler(a.blur).on_toggle(Msg::Blur),
            ),
            setting(
                fg,
                "Minimum contrast",
                "1 is off; 4.5 keeps text readable on any background.",
                stepper(
                    format!("{}", a.min_contrast),
                    Msg::Contrast(-0.5),
                    Msg::Contrast(0.5)
                ),
            ),
            setting(
                fg,
                "Language",
                "The language of the interface. Auto follows the system.",
                pick_list(
                    vec!["auto".to_string(), "en".into(), "ru".into(), "uk".into()],
                    Some(a.language.clone()),
                    Msg::Language,
                )
                .width(120),
            ),
            setting(
                fg,
                "Text weight",
                "How heavy ordinary text is, and how heavy bold text is.",
                row![
                    pick_list(
                        ["light", "normal", "medium", "semibold"].map(String::from).to_vec(),
                        Some(a.font_weight.clone()),
                        Msg::FontWeight,
                    )
                    .width(110),
                    pick_list(
                        ["semibold", "bold", "extrabold", "black"].map(String::from).to_vec(),
                        Some(a.bold_weight.clone()),
                        Msg::BoldWeight,
                    )
                    .width(110),
                ]
                .spacing(8),
            ),
            setting(
                fg,
                "Line spacing",
                "Extra space between lines, in points.",
                pick_list(
                    ["0", "1", "2", "3", "4", "6"].map(String::from).to_vec(),
                    Some(format!("{}", a.line_padding)),
                    Msg::LinePadding,
                )
                .width(100),
            ),
            setting(
                fg,
                "Ligatures",
                "Draw => and != as single symbols when the font has them.",
                toggler(a.ligatures).on_toggle(Msg::Ligatures),
            ),
        ]
        .spacing(12)
        .into(),
        Section::Terminal => column![
            group("Display"),
            setting(
                fg,
                "Scrollback",
                "Lines kept per pane. Applies to new panes.",
                pick_list(
                    SCROLLBACK_CHOICES.map(|n| n.to_string()).to_vec(),
                    Some(t.scrollback.to_string()),
                    |s: String| Msg::Scrollback(s.parse().unwrap_or(100_000)),
                )
                .width(140),
            ),
            group("Bell"),
            setting(
                fg,
                "Mark tabs when the bell rings",
                "A dot on a tab whose program rang the bell while you were in another tab.",
                toggler(t.bell).on_toggle(Msg::Bell),
            ),
            setting(
                fg,
                "Flash the taskbar on the bell",
                "Asks the system to draw attention to the window when it is not in front.",
                toggler(t.flash_taskbar).on_toggle(Msg::FlashTaskbar),
            ),
            setting(
                fg,
                "Tell me when a long command ends",
                "A dot on a tab whose command ran for 10 seconds or more and ended while you were in another tab. Needs command blocks.",
                toggler(t.long_command_alert).on_toggle(Msg::LongCommandAlert),
            ),
            setting(
                fg,
                "System notifications",
                "While the window is not in front: an assistant waits or has finished, a long command ended, or a program asks to say something.",
                toggler(t.notifications).on_toggle(Msg::Notifications),
            ),
            setting(
                fg,
                "Command blocks",
                "A new local zsh marks its commands by itself: jump between them, copy their output, Explain a failed one. Your files are not changed. For other shells use Set up command blocks in the command palette.",
                toggler(t.shell_integration).on_toggle(Msg::ShellIntegration),
            ),
            setting(
                fg,
                "Colour errors and warnings",
                "Words such as error:, warning: and command not found are coloured in output that has no colour of its own. Copying gives the text as it is.",
                toggler(t.highlight_messages).on_toggle(Msg::HighlightMessages),
            ),
            setting(
                fg,
                "Input methods",
                "Type Chinese, Japanese, Korean and accented letters with the input method of your system. New: switch off if typing misbehaves.",
                toggler(t.input_method).on_toggle(Msg::InputMethod),
            ),
            setting(
                fg,
                "Suggest commands while typing",
                "Shows the rest of a command you ran before in grey; the Right arrow accepts it. Needs command blocks. Commands that look like they hold a secret are never kept.",
                toggler(t.suggest_commands).on_toggle(Msg::SuggestCommands),
            ),
            group("Mouse and paste"),
            setting(
                fg,
                "Copy on select",
                "Selecting text copies it at once.",
                toggler(t.copy_on_select).on_toggle(Msg::CopyOnSelect),
            ),
            setting(
                fg,
                "Right click pastes",
                "Unless the running program takes the mouse.",
                toggler(t.right_click_paste).on_toggle(Msg::RightClickPaste),
            ),
            setting(
                fg,
                "Warn before risky paste",
                "Ask first when the text has control characters or several lines.",
                toggler(t.paste_warnings).on_toggle(Msg::PasteWarnings),
            ),
            setting(
                fg,
                "Trim pasted text",
                "Remove blank space and the final line break around pasted text.",
                toggler(t.trim_paste).on_toggle(Msg::TrimPaste),
            ),
            setting(
                fg,
                "Line breaks in paste become spaces",
                "Keeps a pasted multi-line command on one line.",
                toggler(t.paste_newlines_as_spaces).on_toggle(Msg::PasteNewlines),
            ),
            group("Text and cursor"),
            setting(
                fg,
                "Text padding",
                "Space between the edge of a pane and its text, in points.",
                pick_list(
                    ["0", "4", "8", "12", "16", "24"].map(String::from).to_vec(),
                    Some(t.padding.to_string()),
                    Msg::Padding,
                )
                .width(100),
            ),
            setting(
                fg,
                "Cursor shape",
                "program keeps what the running program asks for.",
                pick_list(
                    vec![
                        "program".to_string(),
                        "block".into(),
                        "beam".into(),
                        "underline".into()
                    ],
                    Some(t.cursor.clone()),
                    Msg::Cursor,
                )
                .width(140),
            ),
            setting(
                fg,
                "Blinking cursor",
                "Blink the cursor in the focused pane.",
                toggler(t.cursor_blink).on_toggle(Msg::CursorBlink),
            ),
            setting(
                fg,
                "Word separators",
                "Characters that end a word when you double click. Spaces always do.",
                text_input("", &t.word_separators)
                    .on_input(Msg::WordSeparators)
                    .width(200),
            ),
        ]
        .spacing(12)
        .into(),
        Section::ColorScheme => {
            let mode = a.theme_mode.as_str();
            let seg = |label: &'static str, value: &'static str| -> Element<'a, Msg> {
                button(text(crate::i18n::tr(label)).size(13))
                    .padding([8, 16])
                    .style(if mode == value {
                        kit::primary
                    } else {
                        kit::secondary
                    })
                    .on_press(Msg::ThemeMode(value.into()))
                    .into()
            };
            let light_tab = state.scheme_light_tab;
            let tab = |label: &'static str, light: bool| -> Element<'a, Msg> {
                button(text(crate::i18n::tr(label)).size(13))
                    .padding([8, 16])
                    .style(if light_tab == light {
                        kit::primary
                    } else {
                        kit::secondary
                    })
                    .on_press(Msg::SchemeTab(light))
                    .into()
            };
            let current = if light_tab {
                a.scheme_light.clone().unwrap_or_else(|| {
                    if built_in_light(&a.scheme) {
                        a.scheme.clone()
                    } else {
                        "light".into()
                    }
                })
            } else {
                a.scheme.clone()
            };
            let query = state.scheme_filter.trim().to_lowercase();
            let mut list = Column::new().spacing(10);
            for sw in extras
                .schemes
                .iter()
                .filter(|s| query.is_empty() || s.name.to_lowercase().contains(&query))
            {
                let chosen = sw.name == current;
                let dots = |from: usize| -> Element<'a, Msg> {
                    let mut r = row![].spacing(4);
                    for c in &sw.ansi[from..from + 8] {
                        let c = *c;
                        r = r.push(container(text("")).width(10).height(10).style(move |_| {
                            container::Style {
                                background: Some(Background::Color(c)),
                                border: Border {
                                    radius: 5.0.into(),
                                    ..Border::default()
                                },
                                ..container::Style::default()
                            }
                        }));
                    }
                    r.into()
                };
                let (fg2, bg2, a2) = (sw.fg, sw.bg, sw.ansi);
                let sample = container(
                    column![
                        row![
                            text("john").font(Font::MONOSPACE).size(12).color(a2[2]),
                            text("@doe-pc").font(Font::MONOSPACE).size(12).color(a2[4]),
                            text("$ ls").font(Font::MONOSPACE).size(12).color(fg2),
                        ],
                        row![
                            text("Documents ").font(Font::MONOSPACE).size(12).color(a2[3]),
                            text("Music ").font(Font::MONOSPACE).size(12).color(a2[6]),
                            text("error").font(Font::MONOSPACE).size(12).color(a2[1]),
                        ],
                    ]
                    .spacing(2),
                )
                .padding(10)
                .width(Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(bg2)),
                    border: Border {
                        radius: crate::tokens::radius::SM.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
                let name = sw.name.clone();
                let body = column![
                    row![
                        text(sw.name.clone()).size(14).width(Fill),
                        column![dots(0), dots(8)].spacing(4),
                    ]
                    .align_y(iced::Center),
                    sample,
                ]
                .spacing(8);
                list = list.push(
                    button(body)
                        .width(Fill)
                        .padding(12)
                        .style(move |theme: &Theme, status| {
                            let mut st = kit::secondary(theme, status);
                            st.background = Some(Background::Color(Color { a: 0.06, ..fg }));
                            st.text_color = fg;
                            st.border = Border {
                                radius: crate::tokens::radius::MD.into(),
                                ..Border::default()
                            };
                            if chosen {
                                st.border = Border {
                                    color: theme.palette().primary,
                                    width: 2.0,
                                    radius: crate::tokens::radius::MD.into(),
                                };
                            }
                            st
                        })
                        .on_press(if light_tab {
                            Msg::SchemeLight(name)
                        } else {
                            Msg::Scheme(name)
                        }),
                );
            }
            column![
                folding(
                    column![
                        text(crate::i18n::tr("Switch color scheme")).size(14),
                        text(crate::i18n::tr(
                            "System follows the light or dark mode of the computer."
                        ))
                        .size(12)
                        .color(muted(fg)),
                    ]
                    .spacing(4)
                    .width(Fill),
                    row![
                        seg("System", "system"),
                        seg("Always dark", "dark"),
                        seg("Always light", "light"),
                    ]
                    .spacing(BETWEEN_CHOICES),
                ),
                row![tab("Dark theme", false), tab("Light theme", true)].spacing(BETWEEN_CHOICES),
                row![
                    text(crate::i18n::tr("Current color scheme")).size(14),
                    text(current).size(14).color(muted(fg)),
                ]
                .spacing(10),
                scheme_preview(preview),
                text_input(crate::i18n::tr("Search color schemes"), &state.scheme_filter)
                    .on_input(Msg::SchemeFilter)
                    .padding([8, 12]),
                list,
            ]
            .spacing(14)
            .into()
        }
        Section::Highlight => {
            let mut rules = Column::new().spacing(8);
            for (i, r) in config.highlight.iter().enumerate() {
                let swatch = term_config::parse_hex_color(&r.color)
                    .map_or(fg, |(rr, gg, bb)| Color::from_rgb8(rr, gg, bb));
                rules = rules.push(
                    row![
                        container(text("")).width(14).height(14).style(move |_| {
                            container::Style {
                                background: Some(Background::Color(swatch)),
                                border: Border {
                                    radius: 7.0.into(),
                                    ..Border::default()
                                },
                                ..container::Style::default()
                            }
                        }),
                        text(r.pattern.as_str()).font(Font::MONOSPACE).size(13).width(Fill),
                        text(if r.bold { crate::i18n::tr("bold") } else { "" })
                            .size(12)
                            .color(muted(fg)),
                        crate::kit::hint(button(icon(Icon::Trash, 12.0).center())
                            .padding([4, 8])
                            .style(kit::secondary)
                            .on_press(Msg::HighlightRemove(i)), "Delete", None),
                    ]
                    .spacing(12)
                    .align_y(iced::Center),
                );
            }
            if config.highlight.is_empty() {
                rules = rules.push(
                    text(crate::i18n::tr("No rules yet."))
                        .size(13)
                        .color(muted(fg)),
                );
            }
            let mut form = Column::new().spacing(10).push(
                folding(
                    text_input("ERROR|FAIL", &state.hl_pattern)
                        .on_input(Msg::HighlightPattern)
                        .font(Font::MONOSPACE)
                        .padding([8, 12])
                        .width(Fill),
                    row![
                    text_input("#ff5555", &state.hl_color)
                        .on_input(Msg::HighlightColor)
                        .padding([8, 12])
                        .width(110),
                    pick_list(
                        vec![
                            crate::i18n::tr("normal").to_string(),
                            crate::i18n::tr("bold").to_string(),
                        ],
                        Some(
                            if state.hl_bold {
                                crate::i18n::tr("bold")
                            } else {
                                crate::i18n::tr("normal")
                            }
                            .to_string(),
                        ),
                        |v| Msg::HighlightBold(v == crate::i18n::tr("bold")),
                    ),
                    button(text(crate::i18n::tr("Add rule")).size(14)).style(crate::kit::primary).on_press(Msg::HighlightAdd),
                    ]
                    .spacing(8)
                    .align_y(iced::Center),
                ),
            );
            if let Some(e) = &state.hl_error {
                form = form.push(text(e.as_str()).size(13).color(crate::tokens::DANGER));
            }
            column![
                setting(
                    fg,
                    "Highlight rules",
                    "Text matching a regular expression is drawn in the colour you choose. The first rule that matches wins. Only the picture changes: copying and search see the original text.",
                    text(""),
                ),
                container(rules).padding(16).width(Fill).style(kit::card),
                form,
            ]
            .spacing(14)
            .into()
        }
        Section::QuickCommands => quick_page(state, config, fg),
        Section::Workspaces => {
            let mut list = Column::new().spacing(8);
            for name in &extras.workspaces {
                list = list.push(
                    row![
                        text(name.clone()).size(14).width(Fill),
                        button(text(crate::i18n::tr("Open")).size(13)).style(crate::kit::primary)
                            .padding([4, 12])
                            .on_press(Msg::WsOpen(name.clone())),
                        crate::kit::hint(button(icon(Icon::Trash, 12.0).center())
                            .padding([4, 8])
                            .style(kit::secondary)
                            .on_press(Msg::WsDelete(name.clone())), "Delete", None),
                    ]
                    .spacing(10)
                    .align_y(iced::Center),
                );
            }
            if extras.workspaces.is_empty() {
                list = list.push(
                    text(crate::i18n::tr("No saved workspaces yet."))
                        .size(13)
                        .color(muted(fg)),
                );
            }
            let mut form = Column::new().spacing(10).push(
                folding(
                    text_input(crate::i18n::tr("Name of this layout"), &state.ws_name)
                        .on_input(Msg::WsName)
                        .on_submit(Msg::WsSave)
                        .padding([8, 12])
                        .width(Fill),
                    button(text(crate::i18n::tr("Save current tabs")).size(14)).style(crate::kit::primary)
                        .on_press(Msg::WsSave),
                ),
            );
            if let Some(e) = &state.ws_error {
                form = form.push(text(e.as_str()).size(13).color(crate::tokens::DANGER));
            }
            column![
                setting(
                    fg,
                    "Workspaces",
                    "Save the tabs and splits you have open (with their profiles and folders) and bring them back later. Opening one replaces the tabs you have now.",
                    text(""),
                ),
                container(list).padding(16).width(Fill).style(kit::card),
                form,
            ]
            .spacing(14)
            .into()
        }
        Section::Window => column![
            group("Tabs"),
            setting(
                fg,
                "Tab bar position",
                "Where the tabs sit.",
                translated_pick(
                    ["top", "bottom", "left", "right"],
                    position_name(config.window.tab_position),
                    Msg::TabPosition,
                )
                .width(140),
            ),
            setting(
                fg,
                "Tab width",
                "fill shares the strip, fixed gives every tab the same width, dynamic fits the title.",
                translated_pick(
                    ["fill", "fixed", "dynamic"],
                    &config.window.tab_width,
                    Msg::TabWidth,
                )
                .width(180),
            ),
            setting(
                fg,
                "Hide tab numbers",
                "No shortcut digit on the tabs.",
                toggler(config.window.hide_tab_numbers).on_toggle(Msg::HideTabNumbers),
            ),
            setting(
                fg,
                "Hide the close button on tabs",
                "Close a tab with its shortcut or the tab menu.",
                toggler(config.window.hide_tab_close).on_toggle(Msg::HideTabClose),
            ),
            group("Window"),
            setting(
                fg,
                "Status bar",
                "A strip at the bottom with the profile, the connection and the size of the grid.",
                toggler(config.window.status_bar).on_toggle(Msg::StatusBar),
            ),
        ]
        .spacing(12)
        .into(),
        Section::Agents => {
            let saved = |id: &str| match vault {
                VaultInfo::Open(entries) => {
                    let name = term_config::ai_vault_entry(id);
                    entries.iter().any(|(n, _)| *n == name)
                }
                _ => false,
            };
            let mut col = Column::new().spacing(10).push(
                container(
                    text(crate::i18n::tr(
                        "Pick how an agent pays: an API key kept in the vault, or the subscription login the agent itself offers. A key stays on this computer: an agent started here gets it in its environment, and an agent started on an SSH server (palette: Agent here) reaches the provider through a tunnel and sees only a throw-away token.",
                    ))
                    .size(13)
                    .color(muted(fg)),
                )
                .padding([12, 16])
                .width(Fill)
                .style(kit::card_raised),
            );
            col = col.push(group("Ask AI"));
            if !extras.answers.is_empty() {
                col = col.push(
                    container(text(extras.answers.clone()).size(14))
                        .padding([12, 16])
                        .width(Fill)
                        .style(kit::card),
                );
            }
            col = col.push(setting(
                fg,
                "Provider",
                "Who answers a question or a command asked from the palette. Without a key, anthropic uses the Claude subscription (Claude Code) and openai the ChatGPT one (Codex). Auto takes the first that is there.",
                pick_list(
                    std::iter::once("auto".to_string())
                        .chain(crate::ai_ask::PROVIDERS.iter().map(|p| p.to_string()))
                        .collect::<Vec<_>>(),
                    Some(config.ask_ai.provider.clone()),
                    Msg::AskProvider,
                )
                .width(160),
            ));
            col = col.push(setting(
                fg,
                "Model",
                "Empty uses a default for the provider. OpenRouter lists free models; their names end in :free.",
                text_input("default", &config.ask_ai.model)
                    .on_input(Msg::AskModel)
                    .width(260),
            ));
            col = col.push(group("Agents"));
            if extras.agents.is_empty() {
                col = col.push(
                    text(crate::i18n::tr(
                        "No agent programs found on PATH. Install one, or add your own under [agents.<id>] in the config file.",
                    ))
                    .size(13)
                    .color(muted(fg)),
                );
            }
            for (id, name, installed, providers) in &extras.agents {
                let uses_key = providers.iter().any(|p| saved(p));
                let (how, tone) = if !*installed {
                    ("not found on PATH", kit::Tone::Warn)
                } else if uses_key {
                    ("API key", kit::Tone::Good)
                } else {
                    ("subscription login", kit::Tone::Info)
                };
                let mut open = button(text(crate::i18n::tr("Open")).size(13)).style(kit::secondary);
                if *installed {
                    open = open.on_press(Msg::AgentOpen(id.clone()));
                }
                col = col.push(
                    container(
                        row![
                            icon(Icon::Agent, 15.0).color(muted(fg)).width(22),
                            text(name.clone()).size(15).width(Fill),
                            kit::badge(crate::i18n::tr(how).to_string(), tone),
                            open,
                        ]
                        .spacing(14)
                        .align_y(iced::Center),
                    )
                    .padding([10, 18])
                    .width(Fill)
                    .style(kit::card),
                );
            }
            col = col.push(group("API keys"));
            match vault {
                VaultInfo::Missing => {
                    col = col.push(
                        setting(
                            fg,
                            crate::i18n::tr("Keys are kept in the vault. Create it first."),
                            "",
                            button(text(crate::i18n::tr("Open the Vault page")).size(13)).style(crate::kit::primary)
                                .on_press(Msg::Section(Section::Vault)),
                        ),
                    );
                }
                VaultInfo::Locked => {
                    col = col.push(
                        setting(
                            fg,
                            crate::i18n::tr("The vault is locked."),
                            "",
                            button(text(crate::i18n::tr("Unlock")).size(13)).style(crate::kit::primary).on_press(Msg::VaultUnlock),
                        ),
                    );
                }
                VaultInfo::Open(_) => {
                    for p in term_config::PROVIDERS {
                        let has = saved(p.id);
                        let typed = state
                            .ai_keys
                            .get(p.id)
                            .map(|k| k.as_str())
                            .unwrap_or_default();
                        let id = p.id.to_string();
                        let mut save = button(text(crate::i18n::tr("Save key")).size(13)).style(crate::kit::primary);
                        if !typed.is_empty() {
                            save = save.on_press(Msg::AiKeySave(id.clone()));
                        }
                        let remove: Element<'_, Msg> = if has {
                            crate::kit::hint(button(icon(Icon::Trash, 13.0).center())
                                .style(kit::danger)
                                .padding([8, 11])
                                .on_press(Msg::AiKeyRemove(id.clone())), "Delete", None)
                        } else {
                            container(text("")).width(36).into()
                        };
                        let line = row![
                            text_input(
                                if has { "key saved; type to replace" } else { "API key" },
                                typed,
                            )
                            .secure(true)
                            .on_input({
                                let id = id.clone();
                                move |t| Msg::AiKeyInput(id.clone(), t)
                            })
                            .width(250),
                            save,
                            remove,
                        ]
                        .spacing(8)
                        .align_y(iced::Center);
                        col = col.push(setting(fg, p.name, p.key_env, line));
                    }
                }
            }
            if let Some(e) = &state.vault.error {
                col = col.push(text(e.as_str()).size(13).color(crate::tokens::DANGER));
            }
            col.into()
        }
        Section::Plugins => {
            let mut col = Column::new().spacing(8).push(group("Built in"));
            for (title, hint, id) in CATALOG {
                col = col.push(setting(
                    fg,
                    crate::i18n::tr(title),
                    crate::i18n::tr(hint),
                    toggler(config.features.get(id)).on_toggle(move |on| Msg::Feature(id, on)),
                ));
                if id == "runbooks" && config.features.runbooks {
                    col = col.push(setting(
                        fg,
                        "Folder of runbooks",
                        "For example a repository of your team. Empty: the runbooks folder beside the settings file.",
                        text_input("", config.runbooks_dir.as_deref().unwrap_or_default())
                            .on_input(Msg::RunbooksDir)
                            .width(240),
                    ));
                }
                if id == "replay" && config.features.replay {
                    col = col.push(setting(
                        fg,
                        "Playing speed",
                        "What playing starts with; the button of the player changes it for one tab.",
                        pick_list(vec![1, 2, 4, 16], Some(config.player.speed), Msg::PlayerSpeed)
                            .text_size(13),
                    ));
                    col = col.push(setting(
                        fg,
                        "Longest pause, seconds",
                        "Longer waiting in a recording is cut to this.",
                        pick_list(
                            vec![1, 2, 5, 10, 60],
                            Some(config.player.longest_pause),
                            Msg::PlayerPause,
                        )
                        .text_size(13),
                    ));
                    col = col.push(setting(
                        fg,
                        "Folder of recordings",
                        "Where they are written and read. Empty: the recordings folder beside the settings file.",
                        text_input("", config.player.dir.as_deref().unwrap_or_default())
                            .on_input(Msg::PlayerDir)
                            .width(240),
                    ));
                }
                if id == "command_marks" && config.features.command_marks {
                    col = col.push(setting(
                        fg,
                        "Mark successful commands too",
                        "Off: only commands that failed have a dot.",
                        toggler(config.command_marks.successful).on_toggle(Msg::MarkSuccessful),
                    ));
                }
                if id == "command_header" && config.features.command_header {
                    col = col.push(setting(
                        fg,
                        "Stay quiet for",
                        "Programs you work in rather than read, with spaces between them: everything printed there would be that one command.",
                        text_input("", &config.command_header.quiet_for)
                            .on_input(Msg::QuietFor)
                            .width(240),
                    ));
                }
                if id == "chat" && config.features.chat {
                    col = chat_options(col, config, &extras.chat_models, fg);
                }
            }
            col = col.push(group("Third-party plugins")).push(
                text(crate::i18n::tr(
                    "Plugins are folders with a manifest and a .wasm file in the plugins folder. They can do nothing until you allow it under [plugins.<id>] in the config file.",
                ))
                .size(12)
                .color(muted(fg)),
            );
            if extras.plugins.is_empty() {
                col = col.push(text(crate::i18n::tr("None installed. They are not needed for anything above.")).size(13));
            }
            for (name, version, asked, granted) in &extras.plugins {
                let mut line = format!("{name} {version}");
                if !asked.is_empty() {
                    line.push_str(&format!("   asks: {}", asked.join(", ")));
                }
                line.push_str(&format!(
                    "   allowed: {}",
                    if granted.is_empty() {
                        "nothing".to_string()
                    } else {
                        granted.join(", ")
                    }
                ));
                col = col.push(setting(fg, "Plugin", "", text(line).size(12)));
            }
            col.into()
        }
        Section::Ssh => {
            let editor = setting(
                fg,
                "Editor for server files",
                "Edit in the file panel opens a copy in it, and each save goes back. Empty: the system's text editor. For example: code -w",
                text_input("code -w", config.sftp_editor.as_deref().unwrap_or_default())
                    .on_input(Msg::SftpEditor)
                    .width(240),
            );
            let mut col = Column::new().spacing(8).push(editor).push(
                text(crate::i18n::tr(
                    "Connections are profiles with kind = \"ssh\" in the config file. Hosts from your OpenSSH config are added automatically.",
                ))
                .size(12)
                .color(muted(fg)),
            );
            col = col.push(text(crate::i18n::trf("Profiles in the config: {}", &[&extras.ssh_profiles.len().to_string()])).size(13));
            for n in &extras.ssh_profiles {
                col = col.push(text(n.clone()).size(12));
            }
            col = col.push(text(crate::i18n::trf("Hosts from ~/.ssh/config: {}", &[&extras.ssh_hosts.len().to_string()])).size(13));
            for n in &extras.ssh_hosts {
                col = col.push(text(without_suffix(n)).size(12));
            }
            col.into()
        }
        Section::Hotkeys => {
            let mac = cfg!(target_os = "macos");
            let defaults = default_shortcuts(mac);
            let mut col = Column::new().spacing(12).push(
                text(crate::i18n::tr(
                    "Click a shortcut, then press the keys you want. Escape cancels.",
                ))
                .size(12)
                .color(muted(fg)),
            );
            let mut table = Column::new();
            for (n, (id, cmd)) in Command::all().into_iter().enumerate() {
                let custom = config.keys.get(id).cloned();
                let spec: Option<String> = match &custom {
                    Some(k) if k.trim().is_empty() || k.eq_ignore_ascii_case("none") => None,
                    Some(k) => Some(k.clone()),
                    None => defaults.get(&cmd).cloned(),
                };
                let listening = state.capturing.as_deref() == Some(id);
                let chip: Element<'a, Msg> = if listening {
                    button(text(crate::i18n::tr("Press the keys…")).size(13))
                        .padding([5, 12])
                        .style(kit::primary)
                        .on_press(Msg::HotkeyCapture(None))
                        .into()
                } else {
                    let label = spec
                        .as_deref()
                        .map(|s| term_ui::keymap::pretty_spec(s, mac))
                        .unwrap_or_else(|| crate::i18n::tr("Add…").to_string());
                    let mut r = iced::widget::Row::new().spacing(6).align_y(iced::Center).push(
                        button(text(label).size(13))
                            .padding([5, 12])
                            .style(if spec.is_some() { kit::secondary } else { kit::ghost })
                            .on_press(Msg::HotkeyCapture(Some(id.to_string()))),
                    );
                    if spec.is_some() {
                        r = r.push(
                            button(icon(Icon::Close, 10.0).center())
                                .padding(5)
                                .style(kit::ghost)
                                .on_press(Msg::HotkeyOff(id.to_string())),
                        );
                    }
                    if custom.is_some() {
                        r = r.push(
                            button(text(crate::i18n::tr("Reset")).size(12))
                                .padding([4, 8])
                                .style(kit::ghost)
                                .on_press(Msg::HotkeyReset(id.to_string())),
                        );
                    }
                    r.into()
                };
                if n > 0 {
                    table = table.push(kit::hline());
                }
                table = table.push(
                    container(
                        row![
                            text(crate::i18n::tr(cmd.title())).size(14).width(Fill),
                            chip,
                        ]
                        .spacing(12)
                        .align_y(iced::Center),
                    )
                    .padding([8, 18]),
                );
            }
            col = col.push(container(table).width(Fill).style(kit::card));
            col.into()
        }
        Section::Profiles => {
            if let Some(form) = &state.profile_form {
                return profile_editor(form, schemes, fg);
            }
            let query = state.profile_filter.trim().to_lowercase();
            let shown = |name: &str, detail: &str| {
                query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || detail.to_lowercase().contains(&query)
            };
            let badge = |kind: &str| -> Element<'a, Msg> {
                kit::badge(kind.to_uppercase(), kit::Tone::Quiet)
            };
            // A group's title row: its name, then a menu for a new connection inside it and a
            // button that removes the group (its connections stay, at the top level).
            let group_title = |title: String, real: bool| -> Element<'a, Msg> {
                let mut r = row![icon(Icon::Folder, 14.0).color(muted(fg)), text(title.clone()).size(15), container(text("")).width(Fill)]
                    .spacing(10)
                    .align_y(iced::Center);
                if real {
                    let name = title.clone();
                    r = r.push(
                        pick_list(
                            crate::profile_form::KINDS.map(String::from).to_vec(),
                            None::<String>,
                            move |k| Msg::ProfileNewIn(name.clone(), k),
                        )
                        .placeholder(format!("+ {}", crate::i18n::tr("Connection")))
                        .width(150),
                    );
                    r = r.push(
                        crate::kit::hint(button(icon(Icon::Trash, 12.0).center())
                            .padding(6)
                            .style(kit::ghost)
                            .on_press(Msg::GroupDelete(title)), "Delete", None),
                    );
                }
                r.into()
            };
            let item = |name: String, detail: String, kind: String, default: bool, edit: bool| -> Element<'a, Msg> {
                let r = row![
                    text(name.clone()).size(14),
                    text(detail).size(12).color(muted(fg)),
                    text(if default { crate::i18n::tr("default") } else { "" })
                        .size(11)
                        .color(muted(fg)),
                    container(text("")).width(Fill),
                    badge(&kind),
                ]
                .spacing(10)
                .align_y(iced::Center);
                if edit {
                    button(r)
                        .width(Fill)
                        .padding([6, 8])
                        .style(kit::ghost)
                        .on_press(Msg::ProfileEdit(name))
                        .into()
                } else {
                    container(r).padding([6, 8]).width(Fill).into()
                }
            };
            // Profiles by group; the ones without a group come first.
            let mut groups: std::collections::BTreeMap<String, Vec<Element<'a, Msg>>> =
                std::collections::BTreeMap::new();
            if query.is_empty() {
                for g in &config.groups {
                    groups.entry(g.clone()).or_default();
                }
            }
            for (name, p) in &config.profiles {
                let detail = p
                    .host
                    .clone()
                    .or_else(|| p.program.clone())
                    .or_else(|| p.device.clone())
                    .unwrap_or_default();
                if shown(name, &detail) {
                    groups
                        .entry(p.group.clone().unwrap_or_default())
                        .or_default()
                        .push(item(
                            name.clone(),
                            detail,
                            p.kind.clone(),
                            *name == config.default_profile,
                            true,
                        ));
                }
            }
            let imported: Vec<Element<'a, Msg>> = extras
                .ssh_hosts
                .iter()
                .filter(|h| shown(h, ""))
                .map(|h| item(without_suffix(h), String::new(), "ssh".into(), false, false))
                .collect();
            let mut names: Vec<String> = config.profiles.keys().cloned().collect();
            names.extend(extras.ssh_hosts.iter().cloned());
            let top = folding(
                text(crate::i18n::tr("Default profile for new tabs"))
                    .size(15)
                    .width(Fill),
                pick_list(names, Some(config.default_profile.clone()), Msg::DefaultProfile)
                    .width(240),
            );
            let filter = text_input(crate::i18n::tr("Filter"), &state.profile_filter)
                    .on_input(Msg::ProfileFilter)
                    .padding([8, 12])
                    .width(Fill);
            let buttons = row![
                pick_list(
                    crate::profile_form::KINDS.map(String::from).to_vec(),
                    None::<String>,
                    Msg::ProfileNew,
                )
                .placeholder(format!("+ {}", crate::i18n::tr("New")))
                .width(130),
                crate::kit::hint(
                    button(text(crate::i18n::tr("Import...")).size(13))
                        .padding([8, 14])
                        .style(kit::secondary)
                        .on_press(Msg::ImportServers),
                    "PuTTY (.reg), MobaXterm (.mxtsessions), CSV, Ansible inventory or config.yaml",
                    None,
                ),
                pick_list(
                    term_config::Cloud::ALL.map(term_config::Cloud::name).to_vec(),
                    None::<&'static str>,
                    Msg::ImportCloud,
                )
                .placeholder(crate::i18n::tr("From a cloud"))
                .width(170),
            ]
            .spacing(10)
            .align_y(iced::Center);
            // In a narrow window the filter keeps a line of its own.
            let bar: Element<'a, Msg> = if narrow() {
                column![filter, buttons].spacing(10).into()
            } else {
                row![filter, buttons]
                    .spacing(10)
                    .align_y(iced::Center)
                    .into()
            };
            let new_group = row![
                text_input(crate::i18n::tr("New group name"), &state.group_name)
                    .on_input(Msg::GroupName)
                    .on_submit(Msg::GroupAdd)
                    .padding([8, 12])
                    .width(Fill),
                button(text(crate::i18n::tr("Add group")).size(13))
                    .padding([8, 14])
                    .style(kit::secondary)
                    .on_press_maybe(
                        (!state.group_name.trim().is_empty()).then_some(Msg::GroupAdd)
                    ),
            ]
            .spacing(10)
            .align_y(iced::Center);
            let mut list = Column::new().spacing(6);
            let mut first = true;
            for (group, entries) in groups {
                if !first {
                    list = list.push(container(text("")).height(8));
                }
                first = false;
                let title = if group.is_empty() {
                    crate::i18n::tr("Profiles").to_string()
                } else {
                    group.clone()
                };
                list = list.push(group_title(title, !group.is_empty()));
                for e in entries {
                    list = list.push(container(e).padding(iced::Padding::ZERO.left(24)));
                }
            }
            if !imported.is_empty() {
                list = list.push(container(text("")).height(8));
                list = list.push(group_title(
                    crate::i18n::tr("Imported from .ssh/config").into(),
                    false,
                ));
                for e in imported {
                    list = list.push(container(e).padding(iced::Padding::ZERO.left(24)));
                }
            }
            column![
                container(top).padding([12, 18]).width(Fill).style(kit::card),
                bar,
                new_group,
                container(list)
                    .padding(16)
                    .width(Fill)
                    .style(kit::card),
                text(crate::i18n::tr("Click a profile to edit it. Hosts from your SSH config are read-only here."))
                    .size(12)
                    .color(muted(fg)),
            ]
            .spacing(14)
            .into()
        }
        Section::Vault => {
            let f = &state.vault;
            let secret = |label: &'static str, v: &str, on: fn(String) -> Msg| {
                text_input(crate::i18n::tr(label), v).secure(true).on_input(on).width(260)
            };
            let mut col = Column::new().spacing(16).push(
                text(crate::i18n::tr("Passwords and key passphrases, encrypted with a passphrase of your own. Profiles refer to an entry by name, for example vault_password = \"work\"."))
                    .size(12)
                    .color(muted(fg)),
            );
            col = col
                .push(setting(
                    fg,
                    "Lock after",
                    "The vault locks itself after this much time without use.",
                    pick_list(
                        AUTOLOCK_CHOICES
                            .map(|c| crate::i18n::tr(c).to_string())
                            .to_vec(),
                        Some(shown_autolock(config.vault.autolock_minutes)),
                        |shown| {
                            // The message carries the English choice, whatever was shown.
                            let choice = AUTOLOCK_CHOICES
                                .into_iter()
                                .find(|c| crate::i18n::tr(c) == shown);
                            Msg::VaultAutolock(choice.map_or(shown, str::to_string))
                        },
                    )
                    .width(150),
                ))
                .push(setting(
                    fg,
                    "Use the system keychain",
                    "Saves the passphrase at your next unlock, so later unlocks need no typing. Anyone who can use your account can then open the vault.",
                    toggler(config.vault.use_keychain).on_toggle(Msg::VaultKeychain),
                ));
            let mut body = Column::new().spacing(12);
            match vault {
                VaultInfo::Missing => {
                    body = body
                        .push(text(crate::i18n::tr("There is no vault yet. Choose a passphrase; it cannot be recovered if you forget it.")).size(13))
                        .push(secret("Passphrase", &f.first, Msg::VaultFirst))
                        .push(secret("Repeat the passphrase", &f.second, Msg::VaultSecond))
                        .push(button(text(crate::i18n::tr("Create the vault")).size(14)).style(crate::kit::primary).on_press(Msg::VaultCreate));
                }
                VaultInfo::Locked => {
                    body = body
                        .push(text(crate::i18n::tr("The vault is locked.")).size(13))
                        .push(button(text(crate::i18n::tr("Unlock")).size(14)).style(crate::kit::primary).on_press(Msg::VaultUnlock));
                }
                VaultInfo::Open(entries) => {
                    body = body.push(
                        row![
                            text(crate::i18n::tr("The vault is open.")).size(13).width(Fill),
                            button(text(crate::i18n::tr("Lock")).size(13))
                                .style(kit::secondary)
                                .on_press(Msg::VaultLock),
                        ]
                        .align_y(iced::Center),
                    );
                    if entries.is_empty() {
                        body = body.push(text(crate::i18n::tr("No entries yet.")).size(13).color(muted(fg)));
                    }
                    for (name, kind) in entries {
                        body = body.push(
                            row![
                                text(name.clone()).size(14).width(Fill),
                                text(kind.clone()).size(12).color(muted(fg)),
                                crate::kit::hint(button(icon(Icon::Trash, 12.0).center())
                                    .style(kit::ghost)
                                    .on_press(Msg::VaultDelete(name.clone())), "Delete", None),
                            ]
                            .spacing(10)
                            .align_y(iced::Center),
                        );
                    }
                    body = body
                        .push(text(crate::i18n::tr("Add an entry")).size(15))
                        .push(
                            row![
                                text_input(crate::i18n::tr("Name, e.g. work"), &f.name)
                                    .on_input(Msg::VaultName)
                                    .width(160),
                                pick_list(
                                    vec![
                                        "password".to_string(),
                                        "passphrase".into(),
                                        "note".into()
                                    ],
                                    Some(f.kind.clone()),
                                    Msg::VaultKind,
                                )
                                .width(120),
                            ]
                            .spacing(8),
                        )
                        .push(secret("The secret", &f.value, Msg::VaultValue))
                        .push(button(text(crate::i18n::tr("Add")).size(14)).style(crate::kit::primary).on_press(Msg::VaultAdd))
                        .push(text(crate::i18n::tr("Backup and move")).size(15))
                        .push(
                            text(crate::i18n::tr("Export writes a copy under its own passphrase. Import adds the entries of such a copy; entries you already have are kept."))
                                .size(12)
                                .color(muted(fg)),
                        )
                        .push(text_input(crate::i18n::tr("File, e.g. ~/vault-backup.bin"), &f.file).on_input(Msg::VaultFile).width(300))
                        .push(secret("Passphrase of the file", &f.file_pass, Msg::VaultFilePass))
                        .push(
                            row![
                                button(text(crate::i18n::tr("Export")).size(14)).style(crate::kit::primary).on_press(Msg::VaultExport),
                                button(text(crate::i18n::tr("Import")).size(14)).style(kit::secondary).on_press(Msg::VaultImport),
                            ]
                            .spacing(8),
                        );
                }
            }
            col = col.push(container(body).padding(18).width(Fill).style(kit::card));
            if let Some(i) = &f.info {
                col = col.push(
                    text(i.as_str())
                        .size(13)
                        .color(crate::tokens::OK),
                );
            }
            if let Some(e) = &f.error {
                col = col.push(
                    text(e.as_str())
                        .size(13)
                        .color(crate::tokens::DANGER),
                );
            }
            col.into()
        }
        Section::ConfigFile => {
            let (page, editor) = if narrow() {
                (Length::Shrink, Length::Fixed(240.0))
            } else {
                (Length::Fill, Length::Fill)
            };
            let mut col = Column::new().spacing(10).height(page).push(
                text(crate::i18n::tr("The raw settings file. Save checks it first; mistakes are shown here and nothing is overwritten."))
                    .size(12)
                    .color(muted(fg)),
            );
            col = col.push(
                text_editor(&state.raw)
                    .on_action(Msg::Edit)
                    .font(Font::MONOSPACE)
                    .size(13)
                    .height(editor),
            );
            if let Some(e) = &state.raw_error {
                col = col.push(
                    text(e.as_str())
                        .size(13)
                        .color(crate::tokens::DANGER),
                );
            }
            let buttons = row![
                button(
                    row![
                        icon(Icon::Check, 13.0),
                        text(crate::i18n::tr("Save and apply")).size(14)
                    ]
                    .spacing(8)
                    .align_y(iced::Center)
                ).style(crate::kit::primary)
                .on_press(Msg::SaveRaw),
                button(text(crate::i18n::tr("Reload from disk")).size(14))
                    .on_press(Msg::ReloadRaw)
                    .style(kit::secondary),
                button(text(crate::i18n::tr("Show defaults")).size(14))
                    .on_press(Msg::ShowDefaults)
                    .style(kit::secondary),
                button(text(crate::i18n::tr("Show config file")).size(14))
                    .on_press(Msg::RevealConfig)
                    .style(kit::secondary),
            ]
            .spacing(8);
            col.push(buttons.wrap()).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_dark_over_a_light_scheme_keeps_it_for_the_light_side() {
        let mut c = Config::default();
        c.appearance.scheme = "github-light".into();
        change(&mut c, &Msg::ThemeMode("dark".into()));
        assert_eq!(c.appearance.scheme, "dark");
        assert_eq!(c.appearance.scheme_light.as_deref(), Some("github-light"));
        let mut own = Config::default();
        own.appearance.scheme = "nord".into();
        change(&mut own, &Msg::ThemeMode("dark".into()));
        assert_eq!(own.appearance.scheme, "nord", "a dark scheme is left alone");
    }

    #[test]
    fn steppers_stay_inside_their_limits_and_round() {
        let mut c = Config::default();
        for _ in 0..100 {
            change(&mut c, &Msg::FontSize(-1.0));
        }
        assert_eq!(c.appearance.font_size, 6.0);
        for _ in 0..200 {
            change(&mut c, &Msg::FontSize(1.0));
        }
        assert_eq!(c.appearance.font_size, 72.0);
        for _ in 0..10 {
            change(&mut c, &Msg::Contrast(0.5));
        }
        assert_eq!(c.appearance.min_contrast, 6.0);
        for _ in 0..50 {
            change(&mut c, &Msg::Contrast(-0.5));
        }
        assert_eq!(c.appearance.min_contrast, 1.0);
    }

    #[test]
    fn terminal_settings_are_changed_by_their_messages() {
        let mut c = Config::default();
        change(&mut c, &Msg::Cursor("beam".into()));
        change(&mut c, &Msg::CursorBlink(true));
        change(&mut c, &Msg::WordSeparators(" ,".into()));
        change(&mut c, &Msg::TrimPaste(false));
        change(&mut c, &Msg::PasteNewlines(true));
        let t = &c.terminal;
        assert_eq!(
            (
                t.cursor.as_str(),
                t.cursor_blink,
                t.word_separators.as_str()
            ),
            ("beam", true, " ,")
        );
        assert!(!t.trim_paste && t.paste_newlines_as_spaces);
    }

    #[test]
    fn vault_settings_change_through_their_messages() {
        let mut c = Config::default();
        assert!(!c.vault.use_keychain);
        change(&mut c, &Msg::VaultKeychain(true));
        assert!(c.vault.use_keychain);
        change(&mut c, &Msg::VaultAutolock("30 minutes".into()));
        assert_eq!(c.vault.autolock_minutes, 30);
        change(&mut c, &Msg::VaultAutolock("never".into()));
        assert_eq!(c.vault.autolock_minutes, 0);
        for m in [5, 15, 30, 60] {
            assert_eq!(autolock_label(m), format!("{m} minutes"));
        }
        assert!(AUTOLOCK_CHOICES.contains(&autolock_label(15).as_str()));
    }

    #[test]
    fn changing_a_setting_reports_whether_anything_changed() {
        let mut c = Config::default();
        assert!(change(&mut c, &Msg::Ligatures(false)));
        assert!(!change(&mut c, &Msg::Ligatures(false)));
        assert!(!change(&mut c, &Msg::Section(Section::Hotkeys)));
        assert!(change(&mut c, &Msg::TabPosition("left".into())));
        assert_eq!(c.window.tab_position, TabPosition::Left);
        assert!(change(&mut c, &Msg::RestoreSession(false)));
        assert_eq!(c.window.restore_session, Some(false));
        assert!(change(&mut c, &Msg::FontFamily("  Menlo ".into())));
        assert_eq!(c.appearance.font_family, "Menlo");
    }

    #[test]
    fn every_scrollback_choice_is_accepted_by_validation() {
        for n in SCROLLBACK_CHOICES {
            let mut c = Config::default();
            change(&mut c, &Msg::Scrollback(n));
            assert!(c.validate(&["dark"]).is_empty(), "{n}");
        }
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn a_page_can_be_put_back_to_its_defaults() {
        let mut c = Config::default();
        c.appearance.font_size = 20.0;
        c.terminal.padding = 0;
        c.vault.autolock_minutes = 1;
        assert!(reset_section(&mut c, Section::Appearance));
        assert_eq!(c.appearance, Config::default().appearance);
        assert_eq!(c.terminal.padding, 0, "other pages are left alone");
        assert!(reset_section(&mut c, Section::Terminal));
        assert_eq!(c.terminal.padding, 12);
        assert!(!reset_section(&mut c, Section::Vault));
        assert_eq!(c.vault.autolock_minutes, 1, "the vault page is not reset");
    }

    #[test]
    fn search_finds_by_title_key_section_and_every_word() {
        assert_eq!(
            search("scrollback"),
            vec![(Section::Terminal, "Scrollback")]
        );
        assert_eq!(search("USE_KEYCHAIN")[0].1, "Use the system keychain");
        assert!(search("cursor").len() >= 2);
        assert!(
            search("cursor blink")
                .iter()
                .all(|(_, t)| t.contains("cursor") || t.contains("Cursor"))
        );
        assert_eq!(
            search("vault").len(),
            2,
            "a section name matches its settings"
        );
        assert!(search("   ").is_empty());
        assert!(search("zzzz").is_empty());
    }

    #[test]
    fn every_index_title_is_a_real_setting_on_its_page() {
        let source = include_str!("settings_ui.rs").replace("\r\n", "\n");
        for (_, title, _) in INDEX {
            let quoted = format!("\"{title}\",\n");
            assert!(source.contains(&quoted), "{title} is not on a page");
        }
    }
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    fn render(section: Section, dark: bool) -> iced_test::simulator::Snapshot {
        render_with(
            section,
            dark,
            &VaultInfo::Missing,
            Extras::default(),
            1000.0,
        )
    }

    fn render_with(
        section: Section,
        dark: bool,
        vault: &VaultInfo,
        extras: Extras,
        height: f32,
    ) -> iced_test::simulator::Snapshot {
        let t = if dark {
            crate::tokens::MIDNIGHT
        } else {
            crate::tokens::DAYLIGHT
        };
        render_tokens(section, t, vault, extras, height)
    }

    fn render_tokens(
        section: Section,
        t: crate::tokens::Tokens,
        vault: &VaultInfo,
        extras: Extras,
        height: f32,
    ) -> iced_test::simulator::Snapshot {
        use std::borrow::Cow;
        let mut state = State::new("");
        state.section = section;
        let config = Config::default();
        let schemes: Vec<String> = term_config::builtin_schemes()
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let swatch = |c: term_config::Color| Color {
            r: f32::from(c.r) / 255.0,
            g: f32::from(c.g) / 255.0,
            b: f32::from(c.b) / 255.0,
            a: 1.0,
        };
        let builtin = term_config::builtin_schemes();
        let sample = builtin
            .iter()
            .find(|s| s.name == "dark")
            .unwrap_or(&builtin[0]);
        let ansi = sample.ansi.map(swatch);
        let colors = Colors {
            bg: t.surface_0,
            fg: t.text_primary,
            preview: Preview {
                fg: t.text_primary,
                bg: t.surface_0,
                cursor: t.accent,
                selection: t.selection,
                ansi,
            },
        };
        let extras = Extras {
            chat_models: Vec::new(),
            narrow: false,
            update: Update::default(),
            schemes: builtin
                .iter()
                .map(|s| SchemeSwatch {
                    name: s.name.clone(),
                    fg: swatch(s.foreground),
                    bg: swatch(s.background),
                    ansi: s.ansi.map(swatch),
                })
                .collect(),
            ..extras
        };
        let element = view(&state, &config, &schemes, &[], vault, colors, &extras);
        let font = include_bytes!("../assets/fonts/SourceSans3-Variable.ttf").as_slice();
        let symbols = include_bytes!("../assets/fonts/SymbolsNerdFontMono-Regular.ttf").as_slice();
        let settings = iced::Settings {
            fonts: vec![Cow::Borrowed(font), Cow::Borrowed(symbols)],
            default_font: iced::Font::with_name("Source Sans 3"),
            ..iced::Settings::default()
        };
        let mut ui = iced_test::Simulator::with_size(
            settings,
            iced::Size::new(1000.0, height),
            element.map(|_| ()),
        );
        let theme = Theme::custom(
            "t".to_string(),
            iced::theme::Palette {
                background: t.surface_0,
                text: t.text_primary,
                primary: t.accent,
                success: t.success,
                warning: t.warning,
                danger: t.danger,
            },
        );
        ui.snapshot(&theme).expect("draw")
    }

    /// The settings pages keep their look; see the gallery test for how records are kept.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_settings_pages_look_the_same_as_before() {
        for (section, name, dark) in [
            (Section::Appearance, "settings-appearance-dark", true),
            (Section::Terminal, "settings-terminal-dark", true),
            (Section::Appearance, "settings-appearance-light", false),
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/golden")
                .join(name);
            let picture = render(section, dark);
            // Compared only on the machine that recorded them; see the gallery test.
            if std::env::var_os("TESSARUM_GOLDEN").is_none() {
                continue;
            }
            assert!(
                picture.matches_hash(path).expect("compare"),
                "{name} changed: delete crates/app/tests/golden/{name}-*.sha256 to accept"
            );
        }
    }

    /// The pictures in the README: `GALLERY_OUT=assets/readme cargo test -p tessarum
    /// pictures_for_the_readme -- --ignored`. Drawn by the real widgets, with sample data.
    #[test]
    #[ignore = "writes files; run by hand"]
    fn pictures_for_the_readme() {
        let Some(out) = std::env::var_os("GALLERY_OUT") else {
            return;
        };
        let agents = [
            ("claude", "Claude Code", true, ["anthropic"].as_slice()),
            ("codex", "Codex", true, ["openai"].as_slice()),
            ("gemini", "Gemini CLI", true, ["gemini"].as_slice()),
            (
                "aider",
                "Aider",
                true,
                ["anthropic", "openai", "gemini"].as_slice(),
            ),
            ("goose", "Goose", false, ["anthropic", "openai"].as_slice()),
        ]
        .map(|(i, n, f, p)| {
            (
                i.to_string(),
                n.to_string(),
                f,
                p.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
        })
        .to_vec();
        let vault = VaultInfo::Open(vec![("ai:anthropic".into(), "password".into())]);
        let extras = Extras {
            chat_models: Vec::new(),
            agents,
            ..Extras::default()
        };
        let shots = [
            (Section::Agents, "ai-agents", vault, extras, 640.0),
            (
                Section::ColorScheme,
                "color-schemes",
                VaultInfo::Missing,
                Extras::default(),
                640.0,
            ),
            (
                Section::Appearance,
                "appearance",
                VaultInfo::Missing,
                Extras::default(),
                760.0,
            ),
            (
                Section::Hotkeys,
                "hotkeys",
                VaultInfo::Missing,
                Extras::default(),
                640.0,
            ),
            (
                Section::Application,
                "application",
                VaultInfo::Missing,
                Extras::default(),
                560.0,
            ),
        ];
        for (section, name, vault, extras, height) in shots {
            let path = std::path::Path::new(&out).join(name);
            assert!(
                render_with(section, true, &vault, extras, height)
                    .matches_image(&path)
                    .expect("write")
            );
            // The renderer adds its name to the file; the README refers to the plain name.
            let written = path.with_file_name(format!("{name}-tiny-skia.png"));
            let _ = std::fs::rename(written, path.with_extension("png"));
        }
    }

    /// A page in a scheme that is not one of the two built-in looks: the surfaces follow it.
    #[test]
    #[ignore = "writes files; run by hand"]
    fn picture_of_a_custom_scheme_page() {
        let Some(out) = std::env::var_os("GALLERY_OUT") else {
            return;
        };
        let bg = iced::color!(0x282a36);
        let fg = iced::color!(0xf8f8f2);
        let accent = iced::color!(0xbd93f9);
        crate::tokens::use_scheme(bg, fg, accent);
        let t = crate::tokens::Tokens::for_background(bg);
        let path = std::path::Path::new(&out).join("settings-custom");
        assert!(
            render_tokens(
                Section::Appearance,
                t,
                &VaultInfo::Missing,
                Extras::default(),
                760.0
            )
            .matches_image(path)
            .expect("write")
        );
    }

    /// One page in the light theme, to check the shared styles hold there too.
    #[test]
    #[ignore = "writes files; run by hand"]
    fn picture_of_a_light_page() {
        let Some(out) = std::env::var_os("GALLERY_OUT") else {
            return;
        };
        let path = std::path::Path::new(&out).join("settings-light");
        assert!(
            render_with(
                Section::Appearance,
                false,
                &VaultInfo::Missing,
                Extras::default(),
                760.0
            )
            .matches_image(path)
            .expect("write")
        );
    }

    #[test]
    #[ignore = "writes files; run by hand"]
    fn pictures_of_the_settings() {
        let Some(out) = std::env::var_os("GALLERY_OUT") else {
            return;
        };
        for (section, name) in [
            (Section::Appearance, "settings-appearance"),
            (Section::Terminal, "settings-terminal"),
            (Section::Window, "settings-window"),
            (Section::Profiles, "settings-profiles"),
            (Section::ColorScheme, "settings-colorscheme"),
            (Section::Highlight, "settings-highlight"),
            (Section::Application, "settings-application"),
            (Section::Hotkeys, "settings-hotkeys"),
            (Section::QuickCommands, "settings-quick"),
            (Section::Vault, "settings-vault"),
            (Section::Ssh, "settings-ssh"),
            (Section::Plugins, "settings-plugins"),
        ] {
            let path = std::path::Path::new(&out).join(name);
            assert!(render(section, true).matches_image(path).expect("write"));
        }
    }
}
