//! The vault of passwords and the settings messages about agents and the vault.

use super::*;

impl App {
    pub(super) fn profile_needs_vault(&self, profile: &str) -> bool {
        self.settings.profile(profile).is_some_and(|p| {
            [&p.vault_password, &p.vault_passphrase]
                .into_iter()
                .flatten()
                // A password manager's entry is not in our vault.
                .any(|e| crate::password_manager::reference(e).is_none())
        })
    }

    pub(super) fn vault_exists(&self) -> bool {
        self.paths.as_ref().is_some_and(|p| p.vault().exists())
    }

    /// Does the action now, or first asks for the vault passphrase when the profile uses the vault
    /// and the vault is locked.
    pub(super) fn begin(&mut self, action: Pending) -> Task<Msg> {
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

    pub(super) fn run_pending(&mut self, action: Pending) {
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

    pub(super) fn try_unlock(&mut self) -> Task<Msg> {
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

    pub(super) fn vault_info(&self) -> settings_ui::VaultInfo {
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
    pub(super) fn on_agent_message(&mut self, m: &settings_ui::Msg) -> Option<Task<Msg>> {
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
    pub(super) fn on_vault_message(&mut self, m: &settings_ui::Msg) -> Option<Task<Msg>> {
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
}
