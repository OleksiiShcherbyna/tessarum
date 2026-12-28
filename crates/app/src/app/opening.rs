//! Opening sessions and agents, and closing what was opened.

use super::*;

impl App {
    /// Opens a shell for `pane` from a profile, through the module registry.
    /// Opens a shell for `pane`, and starts what a new session starts with.
    pub(super) fn spawn_pane(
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

    pub(super) fn open_session(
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
    pub(super) fn attach(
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
                seen: Arc::new(std::sync::atomic::AtomicBool::new(true)),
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

    pub(super) fn active_cwd(&self) -> Option<PathBuf> {
        let id = self.workspace.active_pane()?;
        self.panes.get(&id)?.session.cwd()
    }

    /// Who answers questions: the provider named in the settings or the first with a key (in the
    /// vault, else in the environment), else a signed-in Claude Code or Codex.
    pub(super) fn who_answers(&self) -> Option<Who> {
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
    pub(super) fn project_folder(&self) -> Option<PathBuf> {
        let pane = self.panes.get(&self.workspace.active_pane()?)?;
        if matches!(pane.kind.as_str(), "ssh" | "mosh" | "telnet" | "serial") {
            return None;
        }
        pane.session
            .cwd()
            .filter(|d| crate::worktree::in_repository(d))
    }

    pub(super) fn active_profile(&self) -> String {
        self.workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.profile.clone())
            .unwrap_or_else(|| self.settings.config.default_profile.clone())
    }

    /// Environment variables carrying the stored API keys of these providers (`ai:<provider>`
    /// entries of the vault). Empty when the vault is locked or holds no such key.
    pub(super) fn agent_keys(&self, providers: &[String]) -> Vec<(String, String)> {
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
    pub(super) fn agent_panes(&self) -> Vec<(PaneId, Option<PathBuf>, u32)> {
        if !self.settings.config.features.agent_info {
            return Vec::new();
        }
        self.panes
            .iter()
            .filter(|(_, p)| !p.ended && self.agent_of(&p.profile).is_some())
            .filter_map(|(id, p)| Some((*id, p.session.cwd(), p.session.process_id()?)))
            .collect()
    }

    pub(super) fn agent_of(&self, profile: &str) -> Option<&term_config::Agent> {
        let id = profile.strip_prefix(term_config::AGENT_PROFILE_PREFIX)?;
        self.settings.agents.iter().find(|a| a.id == id)
    }

    pub(super) fn new_tab(&mut self, profile: &str, cwd: Option<PathBuf>) {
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

    pub(super) fn split(&mut self, split: Split) {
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
    pub(super) fn close_pane(&mut self, pane: PaneId) -> bool {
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
    pub(super) fn forget_pane(&mut self, pane: PaneId) {
        self.panes.remove(&pane);
        self.players.remove(&pane);
        self.sftp.remove(&pane);
        self.ports.remove(&pane);
        // An agent or the chat waits for a command that will not end any more.
        if let Some(reply) = self.agent_runs.remove(&pane) {
            let _ = reply.send(Err("the terminal was closed".to_string()));
        }
        if let Some(send) = self.pending_mcp.take_if(|m| m.pane == pane) {
            let _ = send.reply.send(Err("the terminal was closed".to_string()));
        }
        self.danger.take_if(|d| d.pane == pane);
        self.pending_paste.take_if(|p| p.pane == pane);
        self.quick_form.take_if(|f| f.pane == pane);
        self.agent_facts.remove(&pane);
        self.tools.remove(&pane);
        self.failed.remove(&pane);
        self.resuming.remove(&pane);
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
}
