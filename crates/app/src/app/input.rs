//! What the terminal reports, and the commands of the keys.

use super::*;

impl App {
    pub(super) fn on_term(&mut self, pane: PaneId, m: TermMessage) -> Task<Msg> {
        match m {
            TermMessage::Input(bytes) => {
                // The Right arrow takes the grey suggestion: its rest is typed.
                if (bytes == b"\x1b[C" || bytes == b"\x1bOC")
                    && let Some(rest) = self.panes.get_mut(&pane).and_then(|p| p.suggestion.take())
                {
                    self.send(pane, rest.as_bytes());
                    return Task::none();
                }
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection = None;
                    if p.snapshot.display_offset > 0 {
                        let _ = p.session.scroll_to_bottom();
                        self.dirty.insert(pane);
                    }
                }
                if !self.held_back(pane, &bytes) {
                    self.send(pane, &bytes);
                }
            }
            TermMessage::MoveCursor(row, col) => {
                let on = self.settings.config.features.click_cursor;
                if let Some(keys) = self
                    .panes
                    .get(&pane)
                    .filter(|_| on)
                    .and_then(|p| arrows_to(&p.snapshot, row, col))
                {
                    self.send(pane, &keys);
                }
            }
            TermMessage::OpenLink(line, col) => {
                let url = self
                    .panes
                    .get(&pane)
                    .and_then(|p| p.session.link_at(line, col).ok().flatten());
                if let Some(url) = url {
                    open_url(&url);
                } else if let Some(p) = self.panes.get(&pane)
                    // On a server the name is a file there, not here.
                    && p.kind == "local"
                    && let Ok(Some(found)) = p.session.file_at(line, col)
                    && let Some(path) =
                        crate::open_file::resolve(p.session.cwd().as_deref(), &found.path)
                    && !crate::open_file::open(&path, found.line)
                {
                    self.notice =
                        Some(crate::i18n::tr("No editor was found to open the file.").to_string());
                }
            }
            TermMessage::Resize { cols, rows } => self.want_size(pane, cols, rows),
            TermMessage::Scroll(lines) => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll(lines);
                }
                self.refresh(pane);
            }
            TermMessage::Select(sel) => {
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection = sel;
                    // Still being dragged (or gone): no buttons yet.
                    p.selection_done = false;
                }
            }
            TermMessage::SelectionDone => {
                if let Some(p) = self.panes.get_mut(&pane) {
                    p.selection_done = true;
                }
                if self.settings.config.terminal.copy_on_select {
                    return self.copy_selection(pane);
                }
            }
            TermMessage::Focus => {
                self.chat.focused = false;
                self.runbooks.focused = false;
                self.in_player = false;
                self.workspace.focus_pane(pane);
                self.search = None;
                self.profile_menu = false;
                self.tab_menu = None;
                self.rename = None;
                self.sync_title();
            }
            TermMessage::Command(cmd) => return self.command(pane, cmd),
        }
        Task::none()
    }

    pub(super) fn command(&mut self, pane: PaneId, cmd: Command) -> Task<Msg> {
        match cmd {
            Command::NewTab => {
                let (profile, cwd) = (self.active_profile(), self.active_cwd());
                return self.begin(Pending::NewTab(profile, cwd));
            }
            Command::ClosePane => {
                if self.settings.config.features.confirm_close {
                    self.pending_close = Some(Closing::Pane(pane));
                    return Task::none();
                }
                if self.close_pane(pane) {
                    return self.quit();
                }
                self.sync_title();
                self.save();
            }
            Command::SplitColumns => return self.begin(Pending::Split(Split::Columns)),
            Command::SplitRows => return self.begin(Pending::Split(Split::Rows)),
            Command::NextTab => self.workspace.next_tab(),
            Command::PrevTab => self.workspace.prev_tab(),
            Command::SelectTab(n) => {
                let last = self.workspace.tabs().len().saturating_sub(1);
                // The ninth shortcut means "the last tab", as in browsers.
                self.workspace.activate(if n >= 8 { last } else { n });
            }
            Command::MoveTabLeft => {
                let i = self.workspace.active_index();
                if i > 0 {
                    self.workspace.move_tab(i, i - 1);
                }
            }
            Command::MoveTabRight => {
                let i = self.workspace.active_index();
                self.workspace.move_tab(i, i + 1);
            }
            Command::FocusPane(dir) => {
                let area = self.area();
                self.workspace.focus_direction(dir, area, GAP);
            }
            Command::NextPane => self.workspace.focus_next_pane(),
            Command::Find => {
                self.search = Some(Search {
                    query: String::new(),
                    case_sensitive: false,
                    whole_word: false,
                    regex: false,
                    error: None,
                    pane,
                    matches: Vec::new(),
                    current: None,
                });
                return iced::widget::operation::focus(search_id());
            }
            Command::Copy => return self.copy_selection(pane),
            Command::Paste => return clipboard::read().map(Msg::Pasted),
            Command::ScrollPage(dir) => {
                if let Some(p) = self.panes.get(&pane) {
                    let page = p.snapshot.rows.saturating_sub(1).max(1) as i32;
                    let _ = p.session.scroll(dir * page);
                }
                self.refresh(pane);
            }
            Command::ScrollTop => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll(i32::MAX / 2);
                }
                self.refresh(pane);
            }
            Command::ZoomIn | Command::ZoomOut | Command::ZoomReset => {
                let base = self.settings.config.appearance.font_size;
                self.zoom = match cmd {
                    Command::ZoomIn => (self.zoom + 1.0).min(40.0),
                    Command::ZoomOut => (self.zoom - 1.0).max(6.0 - base),
                    _ => 0.0,
                };
                self.metrics = CellMetrics::measure(self.font, base + self.zoom)
                    .with_line_padding(self.settings.config.appearance.line_padding);
            }
            Command::Clear => self.send(pane, b"\x0c"),
            Command::Fullscreen => {
                self.fullscreen = !self.fullscreen;
                let mode = if self.fullscreen {
                    window::Mode::Fullscreen
                } else {
                    window::Mode::Windowed
                };
                return window::oldest().and_then(move |id| window::set_mode(id, mode));
            }
            Command::ResizePane(dir) => {
                // A maximized pane shows no dividers to move.
                if self.maximized.is_none()
                    && let Some(tab) = self.workspace.active_tab_mut()
                    && tab.root.nudge(pane, dir, RESIZE_STEP)
                {
                    self.save();
                }
            }
            Command::Servers => {
                self.sidebar_hover = true;
                self.sidebar_keys = true;
                self.sidebar_sel = Some(0);
                return iced::widget::operation::focus(chrome::SIDEBAR_FILTER);
            }
            Command::MaximizePane => {
                self.maximized = if self.maximized.is_some() {
                    None
                } else {
                    Some(pane)
                };
            }
            Command::ExportOutput => {
                self.notice = Some(match self.export_output(pane) {
                    Ok(path) => crate::i18n::trf("Saved to {}", &[&path.display().to_string()]),
                    Err(e) => crate::i18n::trf("Cannot save the output: {}", &[&e]),
                });
            }
            Command::Broadcast => {
                self.broadcast = !self.broadcast;
                self.notice = Some(
                    crate::i18n::tr(if self.broadcast {
                        "Typing goes to every pane of this tab."
                    } else {
                        "Typing goes to one pane again."
                    })
                    .to_string(),
                );
            }
            Command::PrevPrompt => self.jump_prompt(pane, true),
            Command::NextPrompt => self.jump_prompt(pane, false),
            Command::ShellSetup => self.shell_setup_card(pane),
            Command::Record => self.toggle_recording(pane),
            Command::Containers => return find_containers(),
            Command::Browse => return self.open_browser(term_config::browse::Kind::Docker),
            Command::Explain => self.explain_screen(),
            Command::Report => self.open_report(),
            Command::NewWindow => {
                let cwd = self.active_cwd();
                open_window(None, cwd.as_deref());
            }
            Command::SyncSend | Command::SyncGet => {
                self.sync_settings(cmd == Command::SyncSend);
                if cmd == Command::SyncGet {
                    self.reload();
                }
            }
            Command::CopyOutput => {
                let text = self.panes.get(&pane).and_then(|p| {
                    let blocks = p.session.command_blocks().ok()?;
                    let i = blocks
                        .iter()
                        .rposition(|b| b.output.is_some() && !b.running)?;
                    p.session.output_text(i).ok().flatten()
                });
                match text {
                    Some(t) => {
                        self.notice = Some(crate::i18n::tr("Output copied.").to_string());
                        return clipboard::write(t);
                    }
                    None => {
                        self.notice = Some(
                            crate::i18n::tr(
                                "No commands marked yet. Use Set up command blocks first.",
                            )
                            .to_string(),
                        );
                    }
                }
            }
            Command::Settings => self.open_settings(),
            Command::Chat => return self.toggle_chat(),
            Command::Runbooks => self.toggle_runbooks(),
            Command::Recordings => return self.open_recordings(),
            Command::Changes => return self.toggle_changes(),
            Command::Palette => {
                self.palette = Some(CommandPalette {
                    keys: self.shortcut_labels(),
                    query: String::new(),
                    selected: 0,
                    items: self.palette_items(),
                });
                return iced::widget::operation::focus(iced::widget::Id::new("palette"));
            }
            Command::MakeRunbook => self.make_runbook(pane),
            Command::CompareServers => return self.compare_servers(),
            Command::RunOnServers => return self.open_group_run(),
            Command::Agents => {
                let items = self.agent_items();
                if items.is_empty() {
                    self.notice = Some(crate::i18n::tr("No agent is running.").to_string());
                } else {
                    self.palette = Some(CommandPalette {
                        keys: self.shortcut_labels(),
                        query: String::new(),
                        selected: 0,
                        items,
                    });
                    return iced::widget::operation::focus(iced::widget::Id::new("palette"));
                }
            }
            Command::History => {
                let items: Vec<palette::Item> = self
                    .history
                    .newest_first()
                    .map(|c| palette::Item {
                        title: c.to_string(),
                        hint: String::new(),
                        action: palette::Action::Recall(c.to_string()),
                    })
                    .collect();
                if items.is_empty() {
                    self.notice =
                        Some(crate::i18n::tr("No commands are remembered yet.").to_string());
                } else {
                    self.palette = Some(CommandPalette {
                        keys: self.shortcut_labels(),
                        query: String::new(),
                        selected: 0,
                        items,
                    });
                    return iced::widget::operation::focus(iced::widget::Id::new("palette"));
                }
            }
            Command::ReopenTab => {
                self.reopen_tab();
                self.save();
            }
            Command::RenameTab => {
                let index = self.workspace.active_index();
                if let Some(t) = self.workspace.tabs().get(index) {
                    self.rename = Some(Rename {
                        index,
                        text: t.shown_title().to_string(),
                    });
                    return iced::widget::operation::focus(iced::widget::Id::new("rename"));
                }
            }
            Command::ScrollBottom => {
                if let Some(p) = self.panes.get(&pane) {
                    let _ = p.session.scroll_to_bottom();
                }
                self.refresh(pane);
            }
        }
        self.sync_title();
        Task::none()
    }

    // ---- search -----------------------------------------------------------------------------
}
