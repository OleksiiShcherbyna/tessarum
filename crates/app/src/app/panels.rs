//! The panels beside the terminal: changes, runbooks and the chat; agents and servers compared.

use super::*;

impl App {
    /// One line for each pane with an agent: those that wait for you first, then those that
    /// finished, then those at work.
    pub(super) fn agent_items(&self) -> Vec<palette::Item> {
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
    pub(super) fn compare_servers(&mut self) -> Task<Msg> {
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
    pub(super) fn make_runbook(&mut self, pane: PaneId) {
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
    pub(super) fn folder_of(&self, chosen: Option<&str>, usual: &str) -> Option<PathBuf> {
        match chosen {
            Some(dir) => Some(match (dir.strip_prefix("~/"), dirs::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => PathBuf::from(dir),
            }),
            None => Some(self.paths.as_ref()?.root().join(usual)),
        }
    }

    pub(super) fn toggle_changes(&mut self) -> Task<Msg> {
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
    pub(super) fn read_changes(&mut self) -> Task<Msg> {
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

    pub(super) fn on_changes(&mut self, msg: crate::changes::Msg) -> Task<Msg> {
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

    pub(super) fn toggle_runbooks(&mut self) {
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

    pub(super) fn on_runbook(&mut self, msg: crate::runbook::Msg) -> Task<Msg> {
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
    pub(super) fn toggle_chat(&mut self) -> Task<Msg> {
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
        if self.chat.is_empty()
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
    pub(super) fn api_key(&self, id: &str) -> Option<String> {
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
    pub(super) fn terminal_part(&self, source: crate::chat::Source) -> Option<String> {
        const MOST: usize = 24_000;
        let p = self.panes.get(&self.workspace.active_pane()?)?;
        let text = match source {
            crate::chat::Source::Selection => {
                let (a, b) = p.selection.filter(|sel| !sel.is_empty())?.ordered();
                p.session.text_in_range(a, b).ok()?
            }
            crate::chat::Source::Screen => {
                // The screen and a few screens above it.
                const ABOVE: i32 = 150;
                let end = (p.snapshot.rows as i32 - 1, p.snapshot.cols);
                p.session.text_in_range((-ABOVE, 0), end).ok()?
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

    pub(super) fn chat_file(&self) -> Option<PathBuf> {
        Some(self.paths.as_ref()?.root().join("chat.json"))
    }

    /// Keeps the conversation for the next launch, or removes what was kept.
    pub(super) fn save_chat(&self) {
        let Some(file) = self.chat_file() else {
            return;
        };
        if self.settings.config.ai_chat.keep && !self.chat.is_empty() {
            let _ = term_config::write_private(&file, &self.chat.to_text());
        } else {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Asks every provider there is a key for which models it has now.
    pub(super) fn fetch_models(&self) -> Task<Msg> {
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

    /// Puts a command of the chat to the person; after a yes it runs in the terminal in front,
    /// and what it printed goes back to the chat.
    fn run_from_chat(&mut self, command: String, conversation: u64) -> Task<Msg> {
        let Some(pane) = self.workspace.active_pane() else {
            return Task::none();
        };
        let (reply, printed) = tokio::sync::oneshot::channel();
        let ready = !command.trim().is_empty()
            && !command.chars().any(char::is_control)
            && self.at_empty_prompt(pane).is_ok()
            && self.ask_person(pane, command, true, reply).is_ok();
        if !ready {
            // A saved server that does not mark its commands can be switched on from here.
            self.chat.unmarked = self
                .panes
                .get(&pane)
                .map(|p| p.profile.clone())
                .filter(|n| {
                    self.settings
                        .config
                        .profiles
                        .get(n)
                        .is_some_and(|c| c.kind == "ssh" && c.command_blocks != Some(true))
                });
            self.notice = Some(
                crate::i18n::tr(
                    "It cannot run there now: the terminal in front needs an empty prompt with marked commands.",
                )
                .to_string(),
            );
            return Task::none();
        }
        if let Some(send) = self.pending_mcp.as_mut() {
            send.chat = true;
        }
        Task::perform(printed, move |printed| match printed {
            Ok(Ok(printed)) => Msg::Chat(crate::chat::Msg::Ran(conversation, printed)),
            // Declined, or the terminal went away: the chat stays as it was.
            _ => Msg::Noop,
        })
    }

    pub(super) fn on_chat(&mut self, msg: crate::chat::Msg) -> Task<Msg> {
        use crate::chat::Action;
        // A choice made in the panel is the one it opens with next time.
        let picked = matches!(msg, crate::chat::Msg::Pick(_) | crate::chat::Msg::Model(_));
        use crate::chat::Msg as Said;
        let ended = matches!(
            msg,
            Said::Answer(..) | Said::Clear | Said::New | Said::Open(_)
        );
        if self.chat.wants_screen(&msg) {
            let screen = self.terminal_part(crate::chat::Source::Screen);
            self.chat.update(crate::chat::Msg::Attached(screen));
        }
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
                            // Not one of the buttons: it goes along by itself, or not at all.
                            crate::chat::Source::Screen => "Nothing is selected.",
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
            Some(Action::Run {
                command,
                conversation,
            }) => return self.run_from_chat(command, conversation),
            Some(Action::MarkCommands(name)) => {
                if let Some(profile) = self.settings.config.profiles.get_mut(&name) {
                    profile.command_blocks = Some(true);
                    self.save_config();
                    self.notice = Some(
                        crate::i18n::tr("Switched on. Open a new tab to the server.").to_string(),
                    );
                }
            }
            Some(Action::Settings) => self.open_settings(),
            Some(Action::Closed) | None => {}
        }
        Task::none()
    }
}
