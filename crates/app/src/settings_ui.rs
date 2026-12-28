//! The Settings page: a sidebar of sections and the controls of each.
//!
//! The model is plain data: [`change`] edits a [`Config`] for one message, so the rules (limits,
//! steps) are tested without a window. [`view`] draws it.

use iced::widget::{Column, column, container, row, text, text_editor};
use iced::{Background, Border, Color, Element, Fill, Font, Length, Theme};
use term_config::{Config, Density, TabPosition};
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
    Density(DensityChoice),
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
    /// Start the installed update.
    Restart,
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
    ProfileBlocks(bool),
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
    /// Show the line for a new group's name.
    GroupAsk,
}

/// Page state that is not part of the config.
pub struct State {
    pub section: Section,
    /// The command whose new shortcut is being typed on the Hotkeys page.
    pub capturing: Option<String>,
    /// The name typed for a new group.
    pub group_name: String,
    /// The line for a new group's name is shown.
    pub naming_group: bool,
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
            naming_group: false,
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
        Section::Ssh => config.sftp_editor = d.sftp_editor,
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
        | Msg::Restart
        | Msg::ProfileX11(_)
        | Msg::ProfileProduction(_)
        | Msg::ProfilePersist(_)
        | Msg::ProfileBlocks(_)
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
        Msg::GroupAsk | Msg::GroupAdd => {}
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
        Msg::Density(v) => config.appearance.density = v.0,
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

/// A density as the list of the setting shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DensityChoice(Density);

const DENSITIES: [DensityChoice; 3] = [
    DensityChoice(Density::Compact),
    DensityChoice(Density::Comfortable),
    DensityChoice(Density::Spacious),
];

impl std::fmt::Display for DensityChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::i18n::tr(self.0.pick(
            "Compact",
            "Comfortable",
            "Spacious",
        )))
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
    (
        Section::Application,
        "Row height",
        "density compact spacious rows",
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
const CATALOG: [(&str, &str, &str); 20] = [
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
pub(crate) fn default_shortcuts(mac: bool) -> &'static std::collections::HashMap<Command, String> {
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
    let mut categories = Column::new().spacing(8).push(add_category).push(list);
    if let Some(e) = &state.qc_cat_error {
        categories = categories.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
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
        .spacing(8)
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
        form = form.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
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
            .padding([8, 0])
            .width(Fill)
            .style(kit::card),
    ]
    .spacing(12)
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

/// What is said once a newer version is in place.
pub fn installed_words(version: &str) -> String {
    crate::i18n::trf(
        "Update {} is installed. Restart Tessarum to use the new version.",
        &[version],
    )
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
        Update::Installed(version) => {
            let said = row![
                container(icon(Icon::Check, 13.0)).padding(iced::Padding::ZERO.top(3)),
                text(installed_words(version)).size(14).width(Fill)
            ]
            .spacing(8);
            let again = button(text(tr("Restart")).size(14))
                .padding([8, 14])
                .style(kit::primary)
                .on_press(Msg::Restart);
            return column![said, again].spacing(12).into();
        }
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
                crate::press::button(
                    row![
                        icon(s.icon(), 14.0).width(20).center(),
                        text(s.title()).size(13)
                    ]
                    .spacing(8)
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
                    Section::Appearance | Section::Terminal | Section::Window | Section::Ssh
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
            .style(crate::kit::warning_text),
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
    if form.kind == "ssh" && !form.advanced {
        col = col.push(setting(
            fg,
            crate::i18n::tr("Command blocks on this server"),
            crate::i18n::tr(
                "For bash and zsh: jump between commands, copy their output, Explain a failed one. With the option above it needs tmux on the server, not screen. Leave it off for routers and restricted shells.",
            ),
            toggler(form.blocks).on_toggle(Msg::ProfileBlocks),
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
        col = col.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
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
    match state.section {
        Section::Application => page_application(config, fg, extras),
        Section::Appearance => page_appearance(config, schemes, fg, preview),
        Section::Terminal => page_terminal(config, fg),
        Section::ColorScheme => page_color_scheme(state, config, fg, preview, extras),
        Section::Highlight => page_highlight(state, config, fg),
        Section::QuickCommands => quick_page(state, config, fg),
        Section::Workspaces => page_workspaces(state, fg, extras),
        Section::Window => page_window(config, fg),
        Section::Agents => page_agents(state, config, vault, fg, extras),
        Section::Plugins => page_plugins(config, fg, extras),
        Section::Ssh => page_ssh(config, fg, extras),
        Section::Hotkeys => page_hotkeys(state, config, fg),
        Section::Profiles => page_profiles(state, config, schemes, fg, extras),
        Section::Vault => page_vault(state, config, vault, fg),
        Section::ConfigFile => page_config_file(state, fg),
    }
}

mod connections;
mod general;

use connections::*;
use general::*;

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
        let source = crate::sources::SETTINGS.replace("\r\n", "\n");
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
