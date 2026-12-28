//! The settings page, the configuration file and what comes from it.

use super::*;

impl App {
    pub(super) fn config_text(&self) -> String {
        self.paths
            .as_ref()
            .and_then(|p| term_config::read_private(&p.config()).ok().flatten())
            .unwrap_or_else(|| term_config::DEFAULT_CONFIG.to_string())
    }

    pub(super) fn open_settings(&mut self) {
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
    pub(super) fn on_welcome(&mut self, act: crate::welcome::Act) -> Task<Msg> {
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
    pub(super) fn import_from(&mut self, path: &std::path::Path) -> String {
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

    pub(super) fn add_imported(&mut self, imported: &term_config::Imported) -> String {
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
    pub(super) fn on_update_message(&mut self, m: &settings_ui::Msg) -> Option<Task<Msg>> {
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
            settings_ui::Msg::Restart => Some(self.restart()),
            settings_ui::Msg::InstallUpdate => {
                let settings_ui::Update::Available(found) = self.update_state.clone() else {
                    return Some(Task::none());
                };
                self.update_state = settings_ui::Update::Installing;
                let guard = crate::executor::must_finish();
                Some(Task::perform(
                    blocking(move || {
                        let _guard = guard;
                        let exe = own_exe().ok_or("the program cannot find its own file")?;
                        term_update::install(&found, &exe).map_err(|e| e.to_string())?;
                        Ok(found.version)
                    }),
                    Msg::UpdateInstalled,
                ))
            }
            _ => None,
        }
    }

    pub(super) fn on_settings(&mut self, m: settings_ui::Msg) {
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
            S::GroupAsk => page.naming_group = true,
            S::GroupAdd => {
                page.naming_group = false;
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
            S::ProfileBlocks(on) => {
                if let Some(f) = &mut page.profile_form {
                    f.blocks = *on;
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

    pub(super) fn scheme_names(&self) -> Vec<String> {
        self.settings
            .schemes
            .iter()
            .map(|s| s.name.clone())
            .collect()
    }

    /// Writes the current config to disk and applies it.
    pub(super) fn save_config(&mut self) {
        let Some(paths) = self.paths.clone() else {
            return;
        };
        let schemes = self.scheme_names();
        let names: Vec<&str> = schemes.iter().map(String::as_str).collect();
        if let Some(why) = term_config::unreadable(&paths, &names) {
            self.notice = Some(crate::i18n::trf(
                "Not saved, so that your settings file stays as it is. Fix it first: {}",
                &[&why],
            ));
            return;
        }
        // Another window or an editor wrote the file a moment ago: writing over it would lose
        // that.
        let on_disk = std::fs::read_to_string(paths.config()).ok();
        if self.config_seen.is_some() && on_disk.is_some() && on_disk != self.config_seen {
            self.reload();
            self.notice = Some(
                crate::i18n::tr(
                    "The settings file was changed elsewhere and has been read again. Make your change once more.",
                )
                .into(),
            );
            return;
        }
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

    pub(super) fn reload(&mut self) {
        if let Some(paths) = self.paths.clone() {
            self.config_seen = std::fs::read_to_string(paths.config()).ok();
            let mut loaded = load(&paths, Some(&self.settings));
            loaded.settings.ssh_hosts = term_config::read_ssh_hosts();
            self.apply_settings(loaded);
        }
    }

    /// What the Plugins and SSH pages list.
    /// Who would answer Explain, Fix and Ask AI as things are now, in words. The same order as
    /// when a question is sent: a key in the vault, a key in the environment, a signed-in
    /// program.
    /// Who answers, in words; `with_path` adds where the program is.
    pub(super) fn answers_now(&self, with_path: bool) -> String {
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
                if with_path {
                    crate::i18n::trf(
                        "Now answering: {}, through its own sign-in. Program: {}",
                        &[name, &program.display().to_string()],
                    )
                } else {
                    crate::i18n::trf("Now answering: {}, through its own sign-in.", &[name])
                }
            }
            None => crate::i18n::tr(
                "Nobody can answer yet: no API key, and no claude or codex program was found.",
            )
            .to_string(),
        }
    }

    pub(super) fn settings_extras(&self) -> settings_ui::Extras {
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
                Some(p) if p.section == settings_ui::Section::Agents => self.answers_now(true),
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

    /// Copies the settings to (`send`) or from the sync folder and says what happened.
    pub(super) fn sync_settings(&mut self, send: bool) {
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
}
