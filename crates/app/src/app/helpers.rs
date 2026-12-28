//! Agents, plugins, tabs and what is written out of a pane.

use super::*;

impl App {
    /// Opens the box of "Ask AI" for the active pane.
    pub(super) fn open_ask(&mut self, question: bool) -> Task<Msg> {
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
    pub(super) fn agent_here(&mut self, pane: PaneId, id: &str) -> Task<Msg> {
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
    pub(super) fn agent_tabs(&self) -> Vec<(PaneId, String)> {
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
    pub(super) fn send_to_agent(&mut self, agent: PaneId) {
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

    pub(super) fn run_plugin(&mut self, plugin: usize, command: &str) {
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
    pub(super) fn close_tabs(&mut self, indexes: &[usize]) -> Task<Msg> {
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

    pub(super) fn close_tabs_now(&mut self, indexes: &[usize]) -> Task<Msg> {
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
    pub(super) fn save_as_profile(&mut self, pane: PaneId) {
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

    pub(super) fn tab_action(&mut self, i: usize, action: TabAction) -> Task<Msg> {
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
    pub(super) fn remember_tab(&mut self, index: usize) {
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

    pub(super) fn reopen_tab(&mut self) {
        let Some(c) = self.closed.pop() else { return };
        self.new_tab(&c.profile, c.cwd);
        let i = self.workspace.active_index();
        self.workspace.rename_tab(i, c.name);
        self.workspace.set_tab_color(i, c.color);
        if c.pinned {
            self.workspace.toggle_pin(i);
        }
    }

    /// Closes the program and starts it again, asking first when that would cut something off.
    pub(super) fn restart(&mut self) -> Task<Msg> {
        let back = !self.secondary && self.settings.config.window.restore_session != Some(false);
        if !back || self.anything_running() {
            self.settings_active = false;
            self.pending_close = Some(Closing::Restart(back));
            return Task::none();
        }
        self.restart_now()
    }

    pub(super) fn restart_now(&mut self) -> Task<Msg> {
        START_AGAIN.store(true, std::sync::atomic::Ordering::Relaxed);
        self.quit()
    }

    /// Whether closing would stop a program: a command that has not ended, an agent, or a
    /// connection that does not tell.
    fn anything_running(&self) -> bool {
        let mut shells = Vec::new();
        for (id, p) in &self.panes {
            if p.ended || self.players.contains_key(id) {
                continue;
            }
            if self.agent_of(&p.profile).is_some() || p.snapshot.modes.alt_screen {
                return true;
            }
            let marked = p.session.command_blocks().unwrap_or_default();
            match (marked.last(), p.session.process_id()) {
                (Some(last), _) if last.running => return true,
                (Some(_), _) => {}
                (None, Some(pid)) => shells.push(pid),
                (None, None) => return true,
            }
        }
        term_core::any_children(&shells)
    }

    /// What the notice on show offers to do, and the word for it.
    pub(super) fn notice_offer(&self) -> Option<(&'static str, Offer)> {
        let (words, offer) = self.offer.as_ref()?;
        (self.notice.as_ref() == Some(words)).then(|| {
            let label = match offer {
                Offer::Restart => "Restart",
                Offer::Why(_) => "Why?",
            };
            (label, offer.clone())
        })
    }

    /// Says what "No route to host" may mean on a Mac, where the system keeps an app that is
    /// new to it from the local network, and the program in the tab cannot know that.
    pub(super) fn look_for_no_route(&mut self, pane: PaneId) {
        let Some(p) = self
            .panes
            .get(&pane)
            .filter(|p| p.kind == "local" && !self.players.contains_key(&pane))
        else {
            return;
        };
        let found = insight::no_route(&p.snapshot);
        let before = self.no_route.insert(pane, found.len()).unwrap_or(0);
        // Once in a while: a log may be full of them.
        let lately = self
            .no_route_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(300));
        if found.len() <= before || lately {
            return;
        }
        let Some(line) = found.into_iter().next_back() else {
            return;
        };
        self.no_route_at = Some(std::time::Instant::now());
        let said = crate::i18n::tr(
            "No route to a machine in the local network. Right after an update macOS needs a few seconds to know Tessarum again: wait a little and repeat the command.",
        )
        .to_string();
        self.offer = Some((said.clone(), Offer::Why(line)));
        self.notice = Some(said);
    }

    /// Where a pane lies in the window, without its bar of buttons.
    pub(super) fn pane_place(&self, pane: PaneId) -> Option<Rect> {
        let tab = self.workspace.active_tab()?;
        let area = self.area();
        let r = if self.maximized == Some(pane) {
            area
        } else {
            tab.root
                .layout(area, GAP)
                .iter()
                .find(|(id, _)| *id == pane)?
                .1
        };
        let bar = if self.panes.get(&pane)?.label.is_some() {
            CONN_BAR
        } else {
            0.0
        };
        let (x, y) = self.origin();
        Some(Rect::new(r.x + x, r.y + y + bar, r.w, (r.h - bar).max(1.0)))
    }

    /// Where the answer card stands: clear of what is selected, or else of the last lines.
    pub(super) fn answer_spot(&self, pane: PaneId) -> crate::answer::Spot {
        let r = self.pane_place(pane).unwrap_or_else(|| {
            let ((x, y), area) = (self.origin(), self.area());
            Rect::new(x, y, area.w, area.h)
        });
        let asked = self.panes.get(&pane).and_then(|p| {
            let s = &p.snapshot;
            let ends = |row: usize| {
                (0..s.cols)
                    .rev()
                    .find(|&col| {
                        s.cell(row, col)
                            .is_some_and(|c| !matches!(c.ch, ' ' | '\0'))
                    })
                    .map_or(0, |col| col + 1)
            };
            let picked = p.selection.filter(|sel| !sel.is_empty()).map(|sel| {
                let (a, b) = sel.ordered();
                let row = |line: i32| {
                    (line + s.display_offset as i32).clamp(0, s.rows as i32 - 1) as usize
                };
                (row(a.0), row(b.0))
            });
            let (first, last) = picked.or_else(|| {
                let last = (0..s.rows).rev().find(|&row| ends(row) > 0)?;
                Some((last.saturating_sub(7), last))
            })?;
            let (w, h) = (self.metrics.width, self.metrics.height);
            Some(crate::answer::Asked {
                top: r.y + first as f32 * h,
                bottom: r.y + (last + 1) as f32 * h,
                right: r.x + (first..=last).map(ends).max().unwrap_or(0) as f32 * w,
            })
        });
        crate::answer::spot((r.x, r.y, r.w, r.h), asked)
    }

    pub(super) fn quit(&mut self) -> Task<Msg> {
        self.save();
        iced::exit()
    }

    pub(super) fn sync_title(&mut self) {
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
    pub(super) fn export_output(&self, pane: PaneId) -> Result<PathBuf, String> {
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
    pub(super) fn run_quick(&mut self, pane: PaneId, command: &str, enter: bool) {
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

    pub(super) fn paste(&mut self, pane: PaneId, text: &str) {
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
}
