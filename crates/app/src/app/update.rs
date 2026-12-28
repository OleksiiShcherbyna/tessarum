//! The answer to every message.

use super::*;

impl App {
    /// Closes the server list if the keyboard opened it.
    fn close_keyboard_list(&mut self) -> bool {
        if !std::mem::take(&mut self.sidebar_keys) {
            return false;
        }
        self.sidebar_hover = false;
        self.sidebar_sel = None;
        true
    }

    pub(super) fn update(&mut self, msg: Msg) -> Task<Msg> {
        // The system puts the window buttons back where it had them when it lays the title bar
        // out again: after a resize or a new title. The tick catches whatever else does. A new
        // title and the buttons go together, or they would be seen jumping.
        let resized = matches!(msg, Msg::Resized(_) | Msg::Autosave | Msg::TitleGrip(_));
        let title = self.title.clone();
        let front = self.workspace.active_pane();
        #[cfg(target_os = "macos")]
        let reread = !matches!(msg, Msg::Words(_) | Msg::Heard(_));
        let mut task = self.update_inner(msg);
        if front != self.workspace.active_pane() && self.settings.config.window.status_bar {
            self.refresh_context();
        }
        self.tell_focus();
        if self
            .walked
            .is_some_and(|at| at != (self.settings_active, self.overlay_open()))
        {
            self.walked = None;
            task = Task::batch([
                task,
                iced::advanced::widget::operate(
                    iced::advanced::widget::operation::focusable::unfocus(),
                ),
            ]);
        }
        // The next question starts on the safe button again.
        if self.question().is_none() {
            self.picked = false;
        }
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
        self.keep_shortcut();
        self.tell_seen();
        #[cfg(target_os = "macos")]
        {
            task = Task::batch([task, self.tell_screen_reader()]);
            // Not after its own answers, which would read for ever.
            if reread {
                task = Task::batch([task, self.read_window()]);
            }
        }
        task
    }

    /// Makes the global shortcut the one in the settings, an emptied one given back to the system.
    fn keep_shortcut(&mut self) {
        if self.secondary {
            return;
        }
        let wanted = self.settings.config.window.quake_hotkey.as_deref();
        if let Err(e) = self.quake.ensure(wanted) {
            // Said once: a shortcut that cannot be set is not asked for again.
            self.settings.config.window.quake_hotkey = None;
            self.notice = Some(crate::i18n::trf(
                "Cannot set the global shortcut: {}",
                &[&e],
            ));
        }
    }

    /// Tells each pane whether it can be seen; one that comes into sight is drawn as it is now.
    pub(super) fn tell_seen(&mut self) {
        let shown = match self.workspace.active_tab() {
            Some(t) if !self.settings_active => t.root.panes(),
            _ => Vec::new(),
        };
        let mut fresh = Vec::new();
        for (id, p) in &self.panes {
            let now = shown.contains(id);
            if p.seen.swap(now, std::sync::atomic::Ordering::Relaxed) != now && now {
                fresh.push(*id);
            }
        }
        for id in fresh {
            self.refresh(id);
        }
    }

    pub(super) fn update_inner(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            msg @ (Msg::ToggleChat
            | Msg::ToggleRunbooks
            | Msg::ToggleChanges
            | Msg::ConfirmPaste
            | Msg::CancelPaste
            | Msg::CancelClose
            | Msg::ConfirmClose
            | Msg::TabPress { .. }
            | Msg::TabLeave
            | Msg::ConfirmDanger
            | Msg::CancelDanger
            | Msg::ToggleRecord { .. }
            | Msg::CloseAnswer
            | Msg::RenameInput { .. }
            | Msg::RenameDone
            | Msg::TogglePinPane { .. }
            | Msg::Dropped { .. }
            | Msg::CloseSettings
            | Msg::DragWindow
            | Msg::TabMenu { .. }
            | Msg::CloseTabMenu
            | Msg::DividerHover { .. }
            | Msg::TabAction { .. }
            | Msg::TabHover { .. }
            | Msg::CloseTab { .. }
            | Msg::DividerPress { .. }
            | Msg::CloseRequested) => return self.on_layout_msg(msg),
            msg @ (Msg::AgentSettled { .. }
            | Msg::McpCall { .. }
            | Msg::McpAnswer { .. }
            | Msg::AgentFacts { .. }
            | Msg::ServersCompared { .. }
            | Msg::AgentTunnels { .. }
            | Msg::ServerAgentOpen { .. }
            | Msg::ServerAgent { .. }
            | Msg::ServerCheck { .. }
            | Msg::ServerChecked { .. }) => return self.on_agents_msg(msg),
            msg @ (Msg::AskInput { .. }
            | Msg::AiScreen { .. }
            | Msg::AiDetail { .. }
            | Msg::AiDetailEdit { .. }
            | Msg::AiDetailGo { .. }
            | Msg::AiDetailClose
            | Msg::AskGo
            | Msg::AskAnswer { .. }
            | Msg::AiType { .. }
            | Msg::AiCopy { .. }
            | Msg::AiFollow { .. }
            | Msg::AiFollowGo
            | Msg::QuickClose
            | Msg::PaneMore { .. }
            | Msg::PaneMoreClose
            | Msg::PaneMoreDo { .. }
            | Msg::QuickGroup { .. }
            | Msg::QuickMenu { .. }
            | Msg::QuickQuery { .. }
            | Msg::QuickFirst
            | Msg::ExplainFailed { .. }
            | Msg::QuickRun { .. }
            | Msg::QuickValue { .. }
            | Msg::QuickSubmit
            | Msg::QuickCancel) => return self.on_asking_msg(msg),
            msg @ (Msg::Reconnect { .. }
            | Msg::UnlockInput { .. }
            | Msg::UnlockCancel
            | Msg::UnlockSubmit) => return self.on_connections_msg(msg),
            msg @ (Msg::SftpToggle { .. }
            | Msg::PortsToggle { .. }
            | Msg::Ports { .. }
            | Msg::PortsDone { .. }
            | Msg::Sftp { .. }
            | Msg::SftpReady { .. }
            | Msg::SftpEditReady { .. }
            | Msg::SftpEditSaved { .. }
            | Msg::SftpEditSent { .. }
            | Msg::SftpListed { .. }
            | Msg::SftpDone { .. }
            | Msg::SftpChanged { .. }
            | Msg::SftpSavePicked { .. }
            | Msg::SftpUploadPicked { .. }) => return self.on_files_msg(msg),
            Msg::Term(pane, m) => return self.on_term(pane, m),
            Msg::Chat(m) => return self.on_chat(m),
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
            Msg::Changes(m) => return self.on_changes(m),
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
            Msg::Away(away) => {
                self.away = away;
                self.blink_on = true;
                #[cfg(target_os = "macos")]
                term_access::focused(!away);
            }
            // The words are put together after every message, this one included.
            #[cfg(target_os = "macos")]
            Msg::Watched => self.heard = Some(term_access::Screen::default()),
            #[cfg(target_os = "macos")]
            Msg::Heard(screen) => self.heard = Some(screen),
            #[cfg(target_os = "macos")]
            Msg::Words(words) => self.page = words,
            Msg::Tip(tip) => return self.on_tip(tip),
            Msg::GroupRun(m) => return self.on_group_run(m),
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
            Msg::ApplySizes => self.apply_sizes(Instant::now()),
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
            Msg::DialogKey(enter) => {
                if let Some((back, ahead)) = self.question() {
                    if !enter {
                        self.picked = !self.picked;
                    } else {
                        let chosen = if self.picked { ahead } else { back };
                        self.picked = false;
                        return self.update_inner(chosen);
                    }
                }
            }
            Msg::Walk(back) => {
                if self.question().is_some() {
                    return self.update_inner(Msg::DialogKey(false));
                } else {
                    self.walked = Some((self.settings_active, self.overlay_open()));
                    return if back {
                        iced::widget::operation::focus_previous()
                    } else {
                        iced::widget::operation::focus_next()
                    };
                }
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
                    Ok(version) => {
                        // Whoever went back to work while it was downloading hears of it too.
                        if !self.settings_active {
                            let said = settings_ui::installed_words(&version);
                            self.offer = Some((said.clone(), Offer::Restart));
                            self.notice = Some(said);
                        }
                        settings_ui::Update::Installed(version)
                    }
                    Err(why) => settings_ui::Update::Failed(why),
                };
            }
            Msg::Welcome(act) => return self.on_welcome(act),
            Msg::OpenGroup(group) => {
                self.sidebar_hover = false;
                self.open_group(&group);
            }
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
            Msg::QuakePressed(id) => {
                if self.quake.is(id) {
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
            Msg::Browser(m) => return self.on_browser(m),
            Msg::Insight(m) => return self.on_insight(m),
            Msg::ContextTick => self.refresh_context(),
            Msg::ExplainPane(pane) => self.explain_pane(pane),
            Msg::Noop => {}
            Msg::Dismiss => {
                self.profile_menu = false;
                self.tab_menu = None;
                self.rename = None;
                self.ask_ai = None;
                self.ai_answer = None;
                self.palette = None;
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
            Msg::OpenSettings => self.open_settings(),
            Msg::SettingsTabPress => self.settings_active = true,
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
            Msg::TitleGrip(on) => return title_grip(on),
            Msg::Fullscreen => {
                let pane = self.workspace.active_tab().map(|t| t.active);
                if let Some(pane) = pane {
                    return self.command(pane, Command::Fullscreen);
                }
            }
            Msg::Tools(pane, found) => {
                if let Some(found) = found {
                    self.tools.insert(pane, found);
                }
            }
            Msg::DismissFailed(pane) => {
                self.failed.remove(&pane);
            }
            Msg::EverywhereInput(q) => self.find_everywhere(q),
            Msg::EverywhereGo(i) => self.go_to_hit(i),
            Msg::NewTab => {
                let (profile, cwd) = (
                    self.settings.config.default_profile.clone(),
                    self.active_cwd(),
                );
                return self.begin(Pending::NewTab(profile, cwd));
            }
            Msg::ProfileMenu => {
                self.profile_menu = !self.profile_menu;
                self.picker_at = self.pointer;
                self.picker.clear();
                if self.profile_menu {
                    return iced::widget::operation::focus(iced::widget::Id::new("picker"));
                }
            }
            Msg::PickerInput(t) => {
                self.picker = t;
                self.picker_sel = 0;
            }
            Msg::SidebarToggle => {
                self.sidebar_pinned = !self.sidebar_pinned;
                self.rail_open = None;
                self.settings.config.window.server_list_open = self.sidebar_pinned;
                self.save_config();
                self.save();
            }
            Msg::BrowseContainers(kind) => {
                self.rail_open = None;
                return self.open_browser(kind);
            }
            Msg::FoldGroup(title) => {
                let folded = &mut self.settings.config.window.folded_groups;
                match folded.iter().position(|f| *f == title) {
                    Some(n) => {
                        folded.remove(n);
                    }
                    None => folded.push(title),
                }
                self.sidebar_sel = None;
                self.save_config();
            }
            Msg::RailOpen(n) => {
                self.rail_open = n.filter(|n| self.rail_open != Some(*n));
                self.rail_at = self.rail_pointer;
            }
            Msg::RailPointer(y) => self.rail_pointer = y,
            Msg::RailDo(press) => {
                self.rail_open = None;
                return self.update_inner(*press);
            }
            Msg::SidebarIcons => {
                // From the whole list, folding also keeps it open.
                let window = &mut self.settings.config.window;
                window.server_icons = !(self.sidebar_pinned && window.server_icons);
                window.server_list_open = true;
                self.sidebar_pinned = true;
                self.rail_open = None;
                self.sidebar_filter.clear();
                self.save_config();
                // The terminals get the room, or give it back.
                self.save();
            }
            Msg::SidebarHover(on) => self.sidebar_hover = on || self.sidebar_keys,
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
                if !self.sidebar_keys && (p.x > self.sidebar_width() || p.y < TAB_BAR) {
                    self.sidebar_hover = false;
                }
            }
            Msg::SidebarFilter(t) => {
                self.sidebar_filter = t;
                // Enter opens the first match.
                self.sidebar_sel = self.sidebar_keys.then_some(0);
            }
            Msg::SidebarMove(d) => {
                let n: usize = self.shown_sections().iter().map(|s| s.entries.len()).sum();
                if n > 0 {
                    let at = self.sidebar_sel.map_or(0, |i| i as i32 + d);
                    self.sidebar_sel = Some(at.rem_euclid(n as i32) as usize);
                }
            }
            Msg::SidebarOpen => {
                let name = self
                    .shown_sections()
                    .into_iter()
                    .flat_map(|s| s.entries)
                    .nth(self.sidebar_sel.unwrap_or(0))
                    .map(|e| e.0);
                if let Some(name) = name {
                    self.close_keyboard_list();
                    return self.update(Msg::NewTabProfile(name));
                }
            }
            Msg::SidebarFavorite(name) => {
                self.rail_open = None;
                let favorites = &mut self.settings.config.favorites;
                if let Some(i) = favorites.iter().position(|f| *f == name) {
                    favorites.remove(i);
                } else {
                    favorites.push(name);
                }
                self.sidebar_sel = None;
                self.save_config();
            }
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
                self.close_keyboard_list();
                self.recent.retain(|r| r != &name);
                self.recent.insert(0, name.clone());
                self.recent.truncate(5);
                self.save_recent();
                return self.begin(Pending::NewTab(name, None));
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
                self.speaker.stop();
                // One press closes what is on top, and nothing else.
                if self.danger.take().is_some() || self.welcome.take().is_some() {
                    return Task::none();
                }
                if let Some(m) = self.pending_mcp.take() {
                    let _ = m.reply.send(Err("the person declined".to_string()));
                } else {
                    let closed = self.close_keyboard_list()
                        || self.server_agent.take().is_some()
                        || self.browser_back()
                        || self.insight.take().is_some()
                        || self.rail_open.take().is_some()
                        || self.group_run.take().is_some()
                        || self.quick_form.take().is_some()
                        || self.everywhere.take().is_some()
                        || self.library.take().is_some()
                        || self.pending_close.take().is_some()
                        || self.pending_paste.take().is_some()
                        || self
                            .workspace
                            .active_pane()
                            .and_then(|p| self.sftp.get_mut(&p))
                            .is_some_and(|p| p.conflict.take().is_some())
                        || self.unlock.take().is_some()
                        || std::mem::take(&mut self.chat.focused)
                        || self.ai_follow.take().is_some()
                        || self.ai_detail.take().is_some()
                        || self.pane_more.take().is_some()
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
            Msg::NoticeDo(offer) => {
                self.notice = None;
                match offer {
                    Offer::Restart => return self.restart(),
                    Offer::Why(line) => {
                        self.insight =
                            term_config::diagnose::diagnose(&line).map(insight::Insight::Why);
                    }
                }
            }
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
        }
        Task::none()
    }

    /// Messages about tabs, panes and what is shown.
    fn on_layout_msg(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::ToggleChat => return self.toggle_chat(),
            Msg::ToggleRunbooks => self.toggle_runbooks(),
            Msg::ToggleChanges => return self.toggle_changes(),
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
                Some(Closing::Restart(_)) => return self.restart_now(),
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

            Msg::ConfirmDanger => {
                if let Some(d) = self.danger.take() {
                    self.send(d.pane, &d.bytes);
                }
            }
            Msg::CancelDanger => self.danger = None,
            Msg::ToggleRecord(pane) => self.toggle_recording(pane),
            Msg::CloseAnswer => {
                self.ai_answer = None;
                self.ai_follow = None;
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
            Msg::Dropped(path) => return self.sftp_upload(path),
            Msg::CloseSettings => {
                self.settings_page = None;
                self.settings_active = false;
            }
            Msg::DragWindow => return window::oldest().and_then(window::drag),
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
            Msg::CloseRequested => return self.quit(),
            _ => {}
        }
        Task::none()
    }

    /// Messages about agents on servers and on this computer.
    fn on_agents_msg(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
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
            Msg::AgentFacts(found) => self.agent_facts = found.into_iter().collect(),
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
            Msg::AgentTunnels(pane, id, opened) => {
                if !self.panes.contains_key(&pane) {
                    return Task::none();
                }
                match opened {
                    Ok(tunnels) => {
                        for (provider, port, token) in tunnels {
                            self.agent_tunnels.insert((pane, provider), (port, token));
                        }
                        return self.agent_here(pane, &id);
                    }
                    Err(e) => {
                        self.notice = Some(crate::i18n::trf(
                            "Cannot give the agent a key through the connection: {}",
                            &[&e],
                        ));
                    }
                }
            }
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
            _ => {}
        }
        Task::none()
    }

    /// Messages about questions to a model and saved commands.
    fn on_asking_msg(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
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
                    Ok(cmd) => self.type_at_prompt(pane, &cmd),
                    Err(e) => {
                        self.notice = Some(crate::i18n::trf("Ask AI: {}", &[&e]));
                    }
                }
            }
            Msg::AiType(pane, cmd) => {
                self.ai_answer = None;
                self.type_at_prompt(pane, &cmd);
            }
            Msg::AiCopy(text) => return clipboard::write(text),
            Msg::AiFollow(typed) => {
                let open = self.ai_follow.is_some();
                self.ai_follow = Some(typed);
                if !open {
                    return iced::widget::operation::focus(iced::widget::Id::new("follow"));
                }
            }
            Msg::AiFollowGo => return self.follow_up(),
            Msg::QuickClose => self.quick_menu = None,
            Msg::PaneMore(p) => {
                self.quick_menu = None;
                self.pane_more = (self.pane_more != Some(p)).then_some(p);
            }
            Msg::PaneMoreClose => self.pane_more = None,
            Msg::PaneMoreDo(msg) => {
                self.pane_more = None;
                return self.update_inner(*msg);
            }
            Msg::QuickGroup(id) => {
                let open = self.open_category();
                self.quick_group = Some(if open == id { String::new() } else { id });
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
            Msg::ExplainFailed(pane) => {
                if let Some(tail) = self.failed_command(pane) {
                    self.failed.remove(&pane);
                    return self.start_ai(pane, false, tail);
                }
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
            _ => {}
        }
        Task::none()
    }

    /// Messages about connections and the vault.
    fn on_connections_msg(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Reconnect(pane) => return self.begin(Pending::Reconnect(pane)),
            Msg::UnlockInput(t) => {
                if let Some(u) = &mut self.unlock {
                    *u.pass = t;
                }
            }
            Msg::UnlockCancel => self.unlock = None,
            Msg::UnlockSubmit => return self.try_unlock(),
            _ => {}
        }
        Task::none()
    }

    /// Messages about the file panel and the forwarded ports.
    fn on_files_msg(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SftpToggle(pane) => return self.sftp_toggle(pane),
            Msg::PortsToggle(pane) => {
                if self.ports.remove(&pane).is_none() {
                    self.ports.insert(pane, ports_panel::Panel::default());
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
            Msg::SftpUploadPicked(pane, paths) if !paths.is_empty() => {
                return self.sftp_send(pane, paths);
            }
            Msg::SftpUploadPicked(..) => {}
            _ => {}
        }
        Task::none()
    }
}
