//! Who watches the agents, what is asked about the screen, and recordings.

use super::*;

impl App {
    /// Follows an assistant by the spinner it turns in the window title.
    /// True when the spinner has just stopped.
    pub(super) fn note_agent(&mut self, pane: PaneId, title: &str) -> bool {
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
    pub(super) fn tab_name(&self, pane: PaneId) -> String {
        self.workspace
            .tabs()
            .iter()
            .find(|t| t.root.panes().contains(&pane))
            .map(|t| t.shown_title().to_string())
            .unwrap_or_default()
    }

    /// A notification of the system about a pane, at most one in five seconds for each.
    pub(super) fn tell(&mut self, pane: PaneId, title: &str, body: &str) {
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
    pub(super) fn asks(&self, pane: PaneId) -> bool {
        self.panes
            .get(&pane)
            .and_then(|p| p.session.snapshot().ok())
            .is_some_and(|s| crate::agent_state::asks(&s.text()))
    }

    /// The mark of a tab for the assistant in it: waiting comes before finished, and finished
    /// before working.
    pub(super) fn agent_mark(&self, panes: &[PaneId]) -> Option<AgentMark> {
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
    pub(super) fn follow_up(&mut self) -> Task<Msg> {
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
    pub(super) fn screen_text(&self, pane: PaneId) -> Option<String> {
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
    pub(super) fn start_ai(&mut self, pane: PaneId, fix: bool, tail: String) -> Task<Msg> {
        self.ask_about(pane, detail_instruction(fix, ""), !fix, tail)
    }

    /// Opens the answer card and asks `text` about `screen`; `question`: a free answer, else one
    /// command.
    pub(super) fn ask_about(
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
    pub(super) fn jump_prompt(&mut self, pane: PaneId, back: bool) {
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
    pub(super) fn toggle_recording(&mut self, pane: PaneId) {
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
    pub(super) fn record_production(&mut self, pane: PaneId) {
        if self.settings.config.features.record_production && self.is_production(pane) {
            self.toggle_recording(pane);
        }
    }

    /// The card that explains how to switch command blocks on in a shell.
    pub(super) fn shell_setup_card(&mut self, pane: PaneId) {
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
}
