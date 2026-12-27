//! The lines of the command palette and what each does.

use super::*;

impl App {
    pub(super) fn palette_items(&self) -> Vec<palette::Item> {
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

    pub(super) fn run_palette(&mut self, choice: Option<usize>) -> Task<Msg> {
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
}
