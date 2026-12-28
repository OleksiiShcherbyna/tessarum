//! The panes, their bars and menus.

use super::*;
use iced::widget::column;

/// The thin bar under a tab that shows what a program reports: a filled part for a known fraction,
/// a full dim bar when it is only busy, red for failure, amber for a warning.
pub(super) fn progress_bar(report: term_core::ProgressReport, bg: Color) -> Element<'static, Msg> {
    use term_core::ProgressReport as P;
    let look = crate::tokens::Tokens::for_background(bg);
    let accent = look.accent;
    let (fraction, color) = match report {
        P::Percent(p) => (f32::from(p) / 100.0, accent),
        P::Busy => (1.0, Color { a: 0.5, ..accent }),
        P::Error(p) => (f32::from(p.max(10)) / 100.0, look.danger),
        P::Warning(p) => (f32::from(p.max(10)) / 100.0, look.warning),
        P::Off => (0.0, Color::TRANSPARENT),
    };
    let done = (fraction * 1000.0).round() as u16;
    let part = |c: Color| {
        container(text(""))
            .height(3)
            .style(move |_| container::Style {
                background: Some(Background::Color(c)),
                ..container::Style::default()
            })
    };
    row![
        part(color).width(Length::FillPortion(done.max(1))),
        part(Color::TRANSPARENT).width(Length::FillPortion(1000u16.saturating_sub(done).max(1))),
    ]
    .into()
}

/// The width of the list of profiles.
const PICKER_WIDTH: f32 = 400.0;

/// Where the left edge of the list goes when it was opened with the pointer at `x`: its own left
/// edge just before the button, and all of it inside the window.
fn picker_left(x: f32, width: f32, window: f32) -> f32 {
    (x - 24.0).min(window - width - 8.0).max(8.0)
}

impl App {
    pub(super) fn profile_menu_view(&self) -> Element<'_, Msg> {
        // Lines are counted as they are built, in the order of `picker_order`.
        let line = std::cell::Cell::new(0_usize);
        let fg_c = if luma(self.look().bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let row_for =
            |name: String, detail: String, kind: String, recent: bool| -> Element<'_, Msg> {
                let selected = line.replace(line.get() + 1) == self.picker_sel;
                let is_agent = name.starts_with(term_config::AGENT_PROFILE_PREFIX);
                let shown = self.agent_of(&name).map_or_else(
                    || {
                        name.strip_suffix(term_config::SSH_CONFIG_SUFFIX)
                            .unwrap_or(&name)
                            .to_string()
                    },
                    |a| a.name.clone(),
                );
                let glyph = if is_agent {
                    Icon::Agent
                } else if recent {
                    Icon::Refresh
                } else if kind == "ssh" {
                    Icon::Server
                } else {
                    Icon::Terminal
                };
                button(
                    container(
                        row![
                            icon(glyph, 12.0)
                                .width(16)
                                .center()
                                .style(crate::kit::muted),
                            text(shown)
                                .size(13)
                                .wrapping(iced::widget::text::Wrapping::None),
                            // The address takes what the name leaves, and ends in "…".
                            crate::kit::fitted(detail, 11.0, crate::kit::muted),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .clip(true),
                )
                .width(Fill)
                .padding([5, 10])
                .style(move |_: &Theme, status| button::Style {
                    background: (selected
                        || matches!(status, button::Status::Hovered | button::Status::Pressed))
                    .then_some(Background::Color(Color {
                        a: if selected { 0.12 } else { 0.07 },
                        ..fg_c
                    })),
                    text_color: fg_c,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Msg::NewTabProfile(name))
                .into()
            };
        let heading = |t: &'static str| -> Element<'_, Msg> {
            container(
                text(crate::i18n::tr(t).to_uppercase())
                    .size(10)
                    .style(crate::kit::muted),
            )
            .padding(iced::Padding::ZERO.top(8).bottom(1).left(10))
            .into()
        };
        let query = self.picker.trim();
        let all = self.picker_matches(query);
        let mut list = Column::new().spacing(0);
        if query.is_empty() {
            let recents: Vec<_> = self
                .recent
                .iter()
                .filter_map(|r| all.iter().find(|(n, _, _)| n == r).cloned())
                .collect();
            if !recents.is_empty() {
                list = list.push(heading("Recent"));
                for (n, d, k) in recents {
                    list = list.push(row_for(n, d, k, true));
                }
                list = list.push(
                    button(
                        row![
                            icon(Icon::Trash, 12.0)
                                .width(16)
                                .center()
                                .style(crate::kit::muted),
                            text(crate::i18n::tr("Clear recent profiles")).size(13)
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .padding([5, 10])
                    .style(button::text)
                    .on_press(Msg::PickerClearRecent),
                );
            }
        }
        let mut by_group: std::collections::BTreeMap<String, Vec<(String, String, String)>> =
            std::collections::BTreeMap::new();
        for entry in all
            .iter()
            .filter(|(n, _, _)| self.settings.config.profiles.contains_key(n))
        {
            let group = self
                .settings
                .config
                .profiles
                .get(&entry.0)
                .and_then(|p| p.group.clone())
                .unwrap_or_default();
            by_group.entry(group).or_default().push(entry.clone());
        }
        let agents: Vec<_> = all
            .iter()
            .filter(|(n, _, _)| n.starts_with(term_config::AGENT_PROFILE_PREFIX))
            .cloned()
            .collect();
        let found = |heading: &str| -> Vec<(String, String, String)> {
            all.iter()
                .filter(|(n, _, _)| self.found_under(n) == Some(heading))
                .cloned()
                .collect()
        };
        let (imported, local) = (found(FROM_SSH_CONFIG), found(ON_THIS_COMPUTER));
        for (group, entries) in by_group {
            list = list.push(if group.is_empty() {
                heading("Profiles")
            } else {
                container(text(group.to_uppercase()).size(10).style(crate::kit::muted))
                    .padding(iced::Padding::ZERO.top(8).bottom(1).left(10))
                    .into()
            });
            for (n, d, k) in entries {
                list = list.push(row_for(n, d, k, false));
            }
        }
        if !agents.is_empty() {
            list = list.push(heading("AI agents"));
            for (n, d, k) in agents {
                list = list.push(row_for(n, d, k, false));
            }
        }
        for (title, entries) in [(FROM_SSH_CONFIG, imported), (ON_THIS_COMPUTER, local)] {
            if !entries.is_empty() {
                list = list.push(heading(title));
                for (n, d, k) in entries {
                    list = list.push(row_for(n, d, k, false));
                }
            }
        }
        if all.is_empty() {
            let hint = if profile_from_address(query).is_some() {
                crate::i18n::trf("Press Enter to connect to {}", &[query])
            } else {
                crate::i18n::tr("Nothing matches").to_string()
            };
            list = list.push(container(text(hint).size(13).style(crate::kit::muted)).padding(12));
        }
        let t = self.anim.get(AnimKey::Picker);
        let footer = container(
            text(crate::i18n::tr(
                "Up and Down to choose, Enter to open, Esc to close",
            ))
            .size(10)
            .style(crate::kit::muted),
        )
        .padding([4, 10]);
        let panel = container(
            column![
                crate::kit::text_input(
                    crate::i18n::tr("Choose a profile or type an address"),
                    &self.picker
                )
                .id(iced::widget::Id::new("picker"))
                .on_input(Msg::PickerInput)
                .on_submit(Msg::PickerSubmit)
                .size(13)
                .padding([6, 10]),
                crate::tokens::vscroll(list).height(Length::Shrink),
                footer,
            ]
            .spacing(4),
        )
        .padding(8)
        .width(PICKER_WIDTH.min(self.window.width - 16.0))
        .max_height(460)
        .style(move |theme: &Theme| {
            // Fades in as it slides down.
            let mut s = crate::tokens::raised(theme);
            s.border.radius = 12.0.into();
            s.background = s.background.map(|b| match b {
                Background::Color(c) => Background::Color(c.scale_alpha(t)),
                other => other,
            });
            s.border.color = s.border.color.scale_alpha(t);
            s.shadow.color = s.shadow.color.scale_alpha(t);
            s
        });
        // It drops from the button that was pressed, next to the strip of tabs wherever that is.
        let slide = 14.0 * (1.0 - t);
        let window = self.window.width;
        let width = PICKER_WIDTH.min(window - 16.0);
        let position = self.settings.config.window.tab_position;
        let place = container(panel).width(Fill).height(Fill);
        let at = self.picker_at;
        match position {
            TabPosition::Top => place.padding(
                iced::Padding::ZERO
                    .top(TAB_BAR + 4.0 - slide)
                    .left(picker_left(at.x, width, window)),
            ),
            TabPosition::Bottom => place.align_bottom(Fill).padding(
                iced::Padding::ZERO
                    .bottom(TAB_BAR + 4.0 - slide)
                    .left(picker_left(at.x, width, window)),
            ),
            TabPosition::Left => {
                place.padding(iced::Padding::ZERO.top(8.0 - slide).left(SIDE_TABS + 4.0))
            }
            TabPosition::Right => place
                .align_right(Fill)
                .padding(iced::Padding::ZERO.top(8.0 - slide).right(SIDE_TABS + 4.0)),
        }
        .into()
    }

    /// The strip above an SSH pane: status dot, who and where, and what can be done.
    pub(super) fn connection_bar<'a>(
        &'a self,
        id: PaneId,
        p: &'a Pane,
        width: f32,
        chrome: Color,
    ) -> Element<'a, Msg> {
        let fg = if luma(chrome) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        if let Some(player) = self.players.get(&id) {
            let bar = crate::replay::bar(id, player, width, fg).map(Msg::Replay);
            return mouse_area(
                container(bar)
                    .width(Length::Fixed(width))
                    .height(Length::Fixed(CONN_BAR))
                    .align_y(iced::Center)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(chrome)),
                        ..container::Style::default()
                    }),
            )
            .on_enter(Msg::OverPlayer(true))
            .on_exit(Msg::OverPlayer(false))
            .into();
        }
        let ended = p.ended;
        let state = crate::i18n::tr(if ended { "disconnected" } else { "connected" });
        // In a narrow pane the buttons keep their pictures and drop the words.
        let wide = width >= CONN_WORDS_WIDTH;
        let word = move |t: &'static str| wide.then(|| text(crate::i18n::tr(t)).size(12));
        // Narrower still (a pane beside an open panel): which server this is comes before the
        // buttons that are also in the palette or the tab's menu.
        let cramped = width < CONN_CRAMPED_WIDTH;
        // And narrowest (three panes in a small window): the name, and all the rest in the menu.
        let tiny = width < CONN_TINY_WIDTH;
        let name = p.label.as_deref().unwrap_or_default();
        let name = if cramped {
            name.split_once('@').map_or(name, |(_, host)| host)
        } else {
            name
        };
        let mut r = Row::new()
            .spacing(8)
            .align_y(iced::Center)
            .push(icon(Icon::Grip, 13.0).color(Color { a: 0.4, ..fg }))
            .push(
                container(text(""))
                    .width(8)
                    .height(8)
                    .style(move |t: &Theme| container::Style {
                        background: Some(Background::Color(if ended {
                            crate::kit::tk(t).danger
                        } else {
                            crate::kit::tk(t).success
                        })),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
            )
            // The name takes what the buttons leave, and is elided to it; the state is said only
            // where it fits whole, the dot says it otherwise.
            .push({
                let name = name.to_string();
                iced::widget::responsive(move |room| {
                    let fits = crate::kit::text_width(&name, 13.0)
                        + 8.0
                        + crate::kit::text_width(state, 12.0)
                        <= room.width;
                    Row::new()
                        .spacing(8)
                        .align_y(iced::Center)
                        .push(
                            text(crate::kit::elide(&name, 13.0, room.width))
                                .size(13)
                                .wrapping(iced::widget::text::Wrapping::None),
                        )
                        .push((wide && fits).then(|| {
                            text(state)
                                .size(12)
                                .color(Color { a: 0.5, ..fg })
                                .wrapping(iced::widget::text::Wrapping::None)
                        }))
                        .into()
                })
                .width(Fill)
                .height(18)
            });
        // Only once there is something to run: an empty menu is a button that does nothing.
        if !tiny && !crate::quick::all(&self.settings.config).is_empty() {
            let commands = button(
                Row::new()
                    .push(icon(Icon::Play, 11.0))
                    .push(word("Commands"))
                    .spacing(6)
                    .align_y(iced::Center),
            )
            .padding([3, 8])
            .style(flat(fg))
            .on_press(Msg::QuickMenu(id));
            r = r.push(if self.quick_menu == Some(id) {
                commands.into()
            } else {
                crate::kit::hint(
                    commands,
                    "Commands",
                    Some("Send a saved command to this pane"),
                )
            });
        }
        if p.ended && self.explainable(id) {
            r = r.push(crate::kit::hint(
                button(word("Why?"))
                    .padding([3, 8])
                    .style(flat(fg))
                    .on_press(Msg::ExplainPane(id)),
                "Why?",
                Some("What the error means and how to make sure"),
            ));
        }
        if p.ended {
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Refresh, 11.0))
                        .push(word("Reconnect"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(flat(fg))
                .on_press(Msg::Reconnect(id)),
                "Reconnect",
                Some("Open the connection again"),
            ));
        }
        if !tiny && self.is_production(id) {
            let word = if cramped {
                "PROD"
            } else {
                crate::i18n::tr("PRODUCTION")
            };
            r = r.push(crate::kit::badge(word.to_string(), crate::kit::Tone::Bad));
        }
        if p.kind == "ssh" && !p.ended && !cramped {
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Terminal, 11.0))
                        .push(word("Agent"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 10])
                .style(flat(fg))
                .on_press(Msg::ServerAgentOpen(id)),
                "Agent",
                Some("Give the model a task on this server"),
            ));
        }
        if p.kind == "ssh" && !p.ended && !cramped {
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Agent, 11.0))
                        .push(word("Check server"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(flat(fg))
                .on_press(Msg::ServerCheck(id)),
                "Check server",
                Some("Look over its state and ask the model what is wrong"),
            ));
        }
        if p.kind == "ssh" && !p.ended && !tiny {
            let open = self.sftp.contains_key(&id);
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Folder, 11.0))
                        .push(word("SFTP"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(move |t: &Theme, s| {
                    let mut st = flat(fg)(t, s);
                    if open {
                        st.background = Some(Background::Color(Color { a: 0.16, ..fg }));
                    }
                    st
                })
                .on_press(Msg::SftpToggle(id)),
                "SFTP",
                Some("Files on the server"),
            ));
        }
        // Ports and the pin are pressed rarely: they live in the menu, and are on the line only
        // while they are in use.
        if p.kind == "ssh" && !p.ended && !tiny && self.ports.contains_key(&id) {
            let open = true;
            r = r.push(crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Plug, 11.0))
                        .push(word("Ports"))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(move |t: &Theme, s| {
                    let mut st = flat(fg)(t, s);
                    if open {
                        st.background = Some(Background::Color(Color { a: 0.16, ..fg }));
                    }
                    st
                })
                .on_press(Msg::PortsToggle(id)),
                "Ports",
                Some("Forward ports through this connection"),
            ));
        }
        let pinned = self
            .workspace
            .tabs()
            .iter()
            .any(|t| t.pinned && t.root.panes().contains(&id));
        r = r.push((!cramped && pinned).then(|| {
            crate::kit::hint(
                button(
                    Row::new()
                        .push(icon(Icon::Pin, 11.0))
                        .push(word(if pinned { "Unpin" } else { "Pin" }))
                        .spacing(6)
                        .align_y(iced::Center),
                )
                .padding([3, 8])
                .style(flat(fg))
                .on_press(Msg::TogglePinPane(id)),
                if pinned { "Unpin" } else { "Pin" },
                Some("A pinned tab stays at the front and is not closed by accident"),
            )
        }));
        // What a narrow pane has no room for stays one press away, and says that it is there.
        r = r.push({
            let more = button(icon(Icon::Dots, 13.0))
                .padding([3, 8])
                .style(flat(fg))
                .on_press(Msg::PaneMore(id));
            if self.pane_more == Some(id) {
                Element::from(more)
            } else {
                crate::kit::hint(more, "More", Some("Other things to do with this pane"))
            }
        });
        // The bar of a production server is tinted red: seen without reading, in each pane of a
        // split, and clear of the line under the tab.
        let production = self.is_production(id);
        container(container(r).padding([0, 12]).center_y(Fill))
            .width(Length::Fixed(width))
            .height(Length::Fixed(CONN_BAR))
            .align_y(iced::Center)
            .style(move |t: &Theme| {
                let tint = |share: f32| Color {
                    a: chrome.a,
                    ..crate::tokens::mix(chrome, crate::kit::tk(t).danger, share)
                };
                container::Style {
                    background: Some(if production {
                        Background::Gradient(
                            iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                                .add_stop(0.0, tint(0.20))
                                .add_stop(1.0, tint(0.08))
                                .into(),
                        )
                    } else {
                        Background::Color(chrome)
                    }),
                    ..container::Style::default()
                }
            })
            .into()
    }

    /// The menu of quick commands, and how wide it is: as wide as what is in it. A long list goes
    /// in two columns when the pane has room for them.
    /// The categories of the commands menu.
    pub(super) fn quick_groups(
        &self,
    ) -> (Vec<term_config::QuickCommand>, Vec<crate::quick::Group>) {
        let commands = crate::quick::all(&self.settings.config);
        let mut groups = crate::quick::groups(&self.settings.config, &commands);
        groups.retain(|g| !g.commands.is_empty());
        // What the server has comes first; your own categories count as had.
        if let Some(found) = self.quick_menu.and_then(|p| self.tools.get(&p)) {
            groups.sort_by_key(|g| !has(found, &g.id));
        }
        (commands, groups)
    }

    /// Asks an SSH server which tools it has, once for a pane.
    pub(super) fn ask_tools(&self, pane: PaneId) -> Task<Msg> {
        if !self.settings.config.features.server_tools || self.tools.contains_key(&pane) {
            return Task::none();
        }
        let Some(t) = self.ssh_transport(pane) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let ssh = t.as_any()?.downcast_ref::<term_ssh::SshTransport>()?;
                    let out = ssh.exec(crate::quick::PROBE).ok()?;
                    Some(crate::quick::present(&out))
                })
                .await
                .ok()
                .flatten()
            },
            move |found| Msg::Tools(pane, found),
        )
    }

    /// The last command of a pane with what it printed, secrets hidden, for the model.
    pub(super) fn failed_command(&self, pane: PaneId) -> Option<String> {
        let code = self.failed.get(&pane)?;
        let p = self.panes.get(&pane)?;
        let blocks = p.session.command_blocks().ok()?;
        let i = blocks.iter().rposition(|b| !b.running)?;
        let command = p.session.command_text(i).ok().flatten().unwrap_or_default();
        let output = p.session.output_text(i).ok().flatten().unwrap_or_default();
        let text = format!("$ {command}\n{output}\n\nThe command ended with code {code}.");
        let text = crate::redact::redact(&text);
        let skip = text.chars().count().saturating_sub(24_000);
        Some(text.chars().skip(skip).collect())
    }

    /// The id of the open category; empty when all are closed.
    pub(super) fn open_category(&self) -> String {
        match &self.quick_group {
            Some(id) => id.clone(),
            None => self
                .quick_groups()
                .1
                .first()
                .map(|g| g.id.clone())
                .unwrap_or_default(),
        }
    }

    /// Unfolds the open category and folds the others, a little at each frame.
    pub(super) fn aim_groups(&mut self) {
        if self.quick_menu.is_none() {
            for i in 0..64 {
                if self.anim.get(AnimKey::Group(i)) > 0.0 {
                    self.anim.aim(AnimKey::Group(i), 0.0);
                }
            }
            return;
        }
        let open = self.open_category();
        for (i, group) in self.quick_groups().1.iter().enumerate() {
            let target = if group.id == open { 1.0 } else { 0.0 };
            if target > 0.0 || self.anim.get(AnimKey::Group(i)) > 0.0 {
                self.anim.aim(AnimKey::Group(i), target);
            }
        }
    }

    /// The menu behind the three dots of a narrow pane's bar, and where it goes: the actions the
    /// bar left out, each by name.
    pub(super) fn pane_more_layer(&self) -> Option<(Element<'_, Msg>, f32, f32)> {
        const WIDTH: f32 = 220.0;
        let id = self.pane_more?;
        if self.settings_active {
            return None;
        }
        let tab = self.workspace.active_tab()?;
        let area = self.area();
        let r = match self.maximized {
            Some(m) if m == id => area,
            _ => {
                let placed = tab.root.layout(area, GAP);
                placed.iter().find(|(p, _)| *p == id)?.1
            }
        };
        let p = self.panes.get(&id)?;
        let pinned = self
            .workspace
            .tabs()
            .iter()
            .any(|t| t.pinned && t.root.panes().contains(&id));
        // In the narrowest pane the menu holds what the others still show on the line.
        let tiny = r.w < CONN_TINY_WIDTH;
        let mut items = Vec::new();
        if tiny && !crate::quick::all(&self.settings.config).is_empty() {
            items.push((Icon::Play, "Commands", Msg::QuickMenu(id)));
        }
        if tiny && p.kind == "ssh" && !p.ended {
            items.push((Icon::Folder, "SFTP", Msg::SftpToggle(id)));
        }
        if p.kind == "ssh" && !p.ended {
            items.push((Icon::Plug, "Ports", Msg::PortsToggle(id)));
        }
        // On a wide line these two are beside the menu already.
        if r.w < CONN_CRAMPED_WIDTH && p.kind == "ssh" && !p.ended {
            items.push((Icon::Terminal, "Agent", Msg::ServerAgentOpen(id)));
            items.push((Icon::Agent, "Check server", Msg::ServerCheck(id)));
        }
        items.push((
            Icon::Pin,
            if pinned { "Unpin" } else { "Pin" },
            Msg::TogglePinPane(id),
        ));
        let mut list = Column::new().spacing(2);
        for (glyph, name, press) in items {
            list = list.push(
                button(
                    Row::new()
                        .push(icon(glyph, 13.0).width(18).center())
                        .push(text(crate::i18n::tr(name)).size(13))
                        .spacing(8)
                        .align_y(iced::Center),
                )
                .width(Fill)
                .padding([6, 8])
                .style(crate::kit::ghost)
                .on_press(Msg::PaneMoreDo(Box::new(press))),
            );
        }
        let menu = iced::widget::opaque(
            container(list)
                .padding(6)
                .width(WIDTH)
                .style(crate::tokens::raised),
        );
        let (left, mut top) = self.origin();
        if self.settings.config.window.tab_position == TabPosition::Left {
            top += self.title_inset();
        }
        let x = left + (r.x + r.w - WIDTH - 8.0).max(r.x);
        Some((menu, x, top + r.y + CONN_BAR + 4.0))
    }

    /// The open commands menu and where it goes in the window: under the bar of its pane.
    pub(super) fn quick_menu_layer(&self) -> Option<(Element<'_, Msg>, f32, f32)> {
        let id = self.quick_menu?;
        if self.settings_active {
            return None;
        }
        let tab = self.workspace.active_tab()?;
        let area = self.area();
        let r = match self.maximized {
            Some(m) if m == id => area,
            _ => {
                let placed = tab.root.layout(area, GAP);
                placed.iter().find(|(p, _)| *p == id)?.1
            }
        };
        let bar = if self.panes.get(&id)?.label.is_some() {
            CONN_BAR
        } else {
            0.0
        };
        let (left, mut top) = self.origin();
        if self.settings.config.window.tab_position == TabPosition::Left {
            top += self.title_inset();
        }
        let (menu, width) = self.quick_menu_view(id, r.w - 16.0);
        let menu = iced::widget::opaque(
            container(crate::tokens::vscroll(menu).height(Length::Shrink))
                .padding(6)
                .width(width)
                .max_height((r.h - bar - 16.0).max(40.0))
                .style(crate::tokens::raised),
        );
        let x = left + (r.x + r.w - width - 8.0).max(r.x);
        Some((menu, x, top + r.y + bar + 4.0))
    }

    /// The commands of a pane by category, one category unfolded, and how wide that is.
    pub(super) fn quick_menu_view(&self, id: PaneId, room: f32) -> (Element<'_, Msg>, f32) {
        /// About the width of a letter of the terminal font at the size used here.
        const LETTER: f32 = 7.3;
        /// The name, the gap after it and the padding around a line.
        const AROUND: f32 = 34.0;
        /// The height of one command, fixed so that a category unfolds by plain arithmetic.
        const LINE: f32 = 25.0;
        let (commands, groups) = self.quick_groups();
        let measure = |part: &[usize]| {
            let names = part
                .iter()
                .map(|&i| short_name(&commands[i].name).chars().count());
            let name = (names.max().unwrap_or(0) as f32 * 8.0).clamp(24.0, 190.0);
            let lengths = part.iter().map(|&i| commands[i].command.chars().count());
            let command = lengths.max().unwrap_or(0).clamp(8, 46) as f32 * LETTER;
            (name, command)
        };
        // One column as wide as the longest line of any category: the menu keeps its width as
        // they open and close, with no empty half beside a short one.
        let everything: Vec<usize> = (0..commands.len()).collect();
        let (name_width, command) = measure(&everything);
        /// What the letters may take beyond their reckoned width: a command is to end in
        /// "…", not under the edge of the menu.
        const SPARE: f32 = 16.0;
        let width = (name_width + command + AROUND + SPARE)
            .min(room - 12.0)
            .max(1.0);
        let fits = ((width - name_width - AROUND - SPARE) / LETTER).max(8.0) as usize;
        // With no room to read them, the commands are left out: the names say enough.
        let names_only = width - name_width - AROUND < 12.0 * LETTER;
        let tk = crate::kit::tk(&self.theme());
        let no_wrap = iced::widget::text::Wrapping::None;
        let open = self.open_category();
        let line_of = |i: usize| -> Element<'_, Msg> {
            let q = &commands[i];
            let mut lines = q.command.lines();
            let mut first = lines.next().unwrap_or_default().to_string();
            let more = lines.next().is_some();
            if first.chars().count() > fits {
                first = first.chars().take(fits - 1).collect();
                first.push('…');
            } else if more {
                first.push_str(" …");
            }
            let mut line = row![
                container(text(short_name(&q.name)).size(13).wrapping(no_wrap))
                    .width(if names_only {
                        Fill
                    } else {
                        Length::Fixed(name_width)
                    })
                    .clip(true),
            ]
            .spacing(12)
            .align_y(iced::Center);
            if !names_only {
                line = line.push(
                    container(
                        iced::widget::rich_text(crate::answer::shell_spans(&first, tk, self.font))
                            .size(12)
                            .wrapping(no_wrap),
                    )
                    .width(Fill)
                    .clip(true),
                );
            }
            button(line)
                .width(Fill)
                .height(LINE)
                .padding([4, 10])
                .style(button::text)
                .on_press(Msg::QuickRun(id, i))
                .into()
        };
        let search = crate::kit::text_input(crate::i18n::tr("Search commands"), &self.quick_query)
            .id(quick_search_id())
            .on_input(Msg::QuickQuery)
            .on_submit(Msg::QuickFirst)
            .size(13)
            .padding([6, 10]);
        let mut menu = Column::new().spacing(2).width(Fill).push(search);
        // While something is typed: one list of what matches, whatever its category.
        if !self.quick_query.trim().is_empty() {
            let found = matching(&commands, &self.quick_query);
            if found.is_empty() {
                menu = menu.push(
                    container(
                        text(crate::i18n::tr("Nothing matches."))
                            .size(12)
                            .color(tk.text_muted),
                    )
                    .padding([6, 10]),
                );
            }
            for i in found.into_iter().take(30) {
                menu = menu.push(line_of(i));
            }
            return (menu.into(), width + 12.0);
        }
        let found = self.tools.get(&id);
        for (n, group) in groups.into_iter().enumerate() {
            let is_open = group.id == open;
            let chevron = if is_open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            let ink = if is_open {
                tk.accent
            } else if found.is_some_and(|f| !has(f, &group.id)) {
                tk.text_muted
            } else {
                tk.text_primary
            };
            menu = menu.push(
                button(
                    row![
                        icon(chevron, 11.0).color(ink),
                        text(group.title.clone()).size(13).color(ink).width(Fill),
                        text(group.commands.len().to_string())
                            .size(11)
                            .color(tk.text_muted),
                    ]
                    .spacing(8)
                    .align_y(iced::Center),
                )
                .width(Fill)
                .padding([5, 10])
                .style(crate::kit::ghost)
                .on_press(Msg::QuickGroup(group.id.clone())),
            );
            let unfolded = self.anim.get(AnimKey::Group(n));
            if unfolded <= 0.0 {
                continue;
            }
            let rows = group.commands.len();
            let mut column = Column::new().width(Fill);
            for i in group.commands {
                column = column.push(line_of(i));
            }
            menu = menu.push(
                container(column)
                    .width(Fill)
                    .height(Length::Fixed(rows as f32 * LINE * unfolded))
                    .clip(true),
            );
        }
        (menu.into(), width + 12.0)
    }

    pub(super) fn panes_view(&self, size: Size) -> Element<'_, Msg> {
        let look = self.look();
        let Some(tab) = self.workspace.active_tab() else {
            return center(text(crate::i18n::tr("No tabs"))).into();
        };
        let area = Rect::new(0.0, 0.0, size.width, size.height);
        let overlay = self.overlay_open() || self.profile_menu;
        let t = &self.settings.config.terminal;
        let mut layers: Vec<Element<'_, Msg>> = Vec::new();
        // Cards over the panes (the transfer card, the ports window): drawn last, over the text.
        let mut floating: Vec<Element<'_, Msg>> = Vec::new();
        let many = tab.root.panes().len() > 1;
        let mut placed = tab.root.layout(area, GAP);
        // A maximized pane takes the whole area; the others wait, hidden.
        if let Some(m) = self.maximized
            && placed.iter().any(|(id, _)| *id == m)
        {
            placed = vec![(m, area)];
        }
        for (id, r) in placed {
            let Some(p) = self.panes.get(&id) else {
                continue;
            };
            let r = if p.label.is_some() {
                layers.push(
                    pin(self.connection_bar(id, p, r.w, look.chrome))
                        .x(r.x)
                        .y(r.y)
                        .into(),
                );
                Rect::new(r.x, r.y + CONN_BAR, r.w, (r.h - CONN_BAR).max(1.0))
            } else {
                r
            };
            // Text is selected: two small buttons appear at the right edge to explain it or to
            // suggest a fix, so a confusing piece of output is one gesture away from an answer.
            let selected = p
                .selection
                .is_some_and(|sel| !sel.is_empty() && !self.settings_active)
                && p.selection_done;
            if self.workspace.active_pane() == Some(id)
                && selected
                && self.ask_ai.is_none()
                && self.ai_answer.is_none()
                && self.ai_detail.is_none()
            {
                // Right by the end of the selection: below its last cell, or above its first one
                // when there is no room below; sideways it follows the end of the text.
                let offset = p.snapshot.display_offset as i32;
                let (first, last) = p.selection.map_or(((0, 0), (0, 0)), |sel| sel.ordered());
                let (w, h) = (self.metrics.width, self.metrics.height);
                let below = r.y + (last.0 + offset + 1) as f32 * h + 10.0;
                let above = r.y + (first.0 + offset) as f32 * h - 42.0;
                let y = if below + 42.0 <= r.y + r.h {
                    below
                } else {
                    above.max(r.y)
                };
                let x = (r.x + last.1 as f32 * w - 20.0)
                    .min(r.x + r.w - 190.0)
                    .max(r.x);
                let label = |name: &'static str| -> Element<'_, Msg> {
                    row![
                        icon(Icon::Agent, 11.0),
                        text(crate::i18n::tr(name)).size(12)
                    ]
                    .spacing(6)
                    .align_y(iced::Center)
                    .into()
                };
                let mut buttons = vec![
                    (label("Explain"), Msg::AiScreen(id, false)),
                    (label("Fix"), Msg::AiScreen(id, true)),
                    (
                        crate::kit::hint(icon(Icon::ChevronDown, 12.0), "More detail", None),
                        Msg::AiDetail(id),
                    ),
                ];
                if self.settings.config.features.read_aloud {
                    buttons.push((
                        text(crate::i18n::tr("Read")).size(12).into(),
                        Msg::ReadAloud(id),
                    ));
                }
                floating.push(
                    pin(mouse_area(crate::segments::segmented(buttons)).on_press(Msg::Noop))
                        .x(x)
                        .y(y)
                        .into(),
                );
            }
            if let Some(d) = self.ai_detail.as_ref().filter(|d| d.pane == id) {
                let (width, height) = (400.0_f32.min(r.w - 16.0).max(240.0), 176.0);
                let at = p.selection.filter(|_| selected).map(|sel| sel.ordered().1);
                let (x, y) = match at {
                    Some((line, col)) => {
                        let row = (line + p.snapshot.display_offset as i32 + 1) as f32;
                        (
                            r.x + col as f32 * self.metrics.width - 20.0,
                            r.y + row * self.metrics.height + 10.0,
                        )
                    }
                    None => (r.x + r.w - width - 8.0, r.y + r.h - height - 8.0),
                };
                floating.push(
                    pin(iced::widget::opaque(detail_box(d, width)))
                        .x(x.min(r.x + r.w - width - 8.0).max(r.x))
                        .y(y.min(r.y + r.h - height - 8.0).max(r.y))
                        .into(),
                );
            }
            if p.session.is_recording() {
                floating.push(
                    pin(container(
                        row![
                            container(text("")).width(8).height(8).style(|t: &Theme| {
                                container::Style {
                                    background: Some(Background::Color(crate::kit::tk(t).danger)),
                                    border: Border {
                                        radius: 4.0.into(),
                                        ..Border::default()
                                    },
                                    ..container::Style::default()
                                }
                            }),
                            text(crate::i18n::tr("Recording")).size(12),
                            button(text(crate::i18n::tr("Stop")).size(12))
                                .padding([3, 10])
                                .style(crate::kit::secondary)
                                .on_press(Msg::ToggleRecord(id)),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([6, 12])
                    .style(crate::tokens::raised))
                    .x((r.x + r.w - 190.0).max(r.x))
                    .y(r.y + 8.0)
                    .into(),
                );
            }
            // The rest of a command you ran before, in grey after the cursor.
            if self.workspace.active_pane() == Some(id)
                && !self.settings_active
                && p.snapshot.display_offset == 0
                && let (Some(rest), Some(cur)) = (&p.suggestion, p.snapshot.cursor)
            {
                let (w, h) = (self.metrics.width, self.metrics.height);
                floating.push(
                    pin(text(rest.clone())
                        .font(self.font)
                        .size(self.settings.config.appearance.font_size + self.zoom)
                        .color(Color {
                            a: 0.4,
                            ..crate::tokens::Tokens::for_background(look.bg).text_primary
                        }))
                    .x(r.x + cur.col as f32 * w)
                    .y(r.y + cur.row as f32 * h)
                    .into(),
                );
            }
            // Drawn with the cards over the panes: pushed here into `layers` it lay under this
            // pane's own background and text.
            if let Some(code) = self.failed.get(&id)
                && !overlay
                && !p.snapshot.modes.alt_screen
            {
                let chip = container(
                    row![
                        button(
                            row![
                                icon(Icon::Bug, 11.0).style(crate::kit::danger_text),
                                text(crate::i18n::trf(
                                    "Code {}: what went wrong?",
                                    &[&code.to_string()]
                                ))
                                .size(12),
                            ]
                            .spacing(6)
                            .align_y(iced::Center),
                        )
                        .padding([3, 8])
                        .style(crate::kit::ghost)
                        .on_press(Msg::ExplainFailed(id)),
                        button(icon(Icon::Close, 10.0))
                            .padding([3, 6])
                            .style(crate::kit::ghost)
                            .on_press(Msg::DismissFailed(id)),
                    ]
                    .spacing(2),
                )
                .padding(3)
                .width(Length::Fixed(250.0))
                .style(crate::tokens::raised);
                floating.push(
                    pin(iced::widget::opaque(chip))
                        .x((r.x + r.w - 262.0).max(r.x))
                        .y((r.y + r.h - 38.0).max(r.y))
                        .into(),
                );
            }
            if let Some(card) = self.sftp.get(&id).and_then(sftp_panel::Panel::card) {
                let fg = crate::tokens::Tokens::for_background(look.bg).text_primary;
                let w = 380.0_f32.min(r.w - 20.0);
                floating.push(
                    pin(sftp_panel::toast(&card, fg))
                        .x(r.x + (r.w - w) / 2.0)
                        .y(r.y + 10.0)
                        .into(),
                );
            }
            let r = if let Some(panel) = self.sftp.get(&id) {
                let h = (r.h * sftp_panel::HEIGHT_SHARE)
                    .max(sftp_panel::MIN_HEIGHT)
                    .min(r.h * 0.8);
                let fg = if luma(look.bg) > 0.5 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
                // Over the text, so that lines the pane has not yet given up stay under it.
                floating.push(
                    pin(iced::widget::opaque(
                        container(
                            sftp_panel::view(
                                panel,
                                fg,
                                look.chrome,
                                (r.w, h),
                                self.settings.config.appearance.density,
                            )
                            .map(move |m| Msg::Sftp(id, m)),
                        )
                        .width(r.w),
                    ))
                    .x(r.x)
                    .y(r.y + r.h - h)
                    .into(),
                );
                Rect::new(r.x, r.y, r.w, (r.h - h).max(1.0))
            } else {
                r
            };
            if let Some(panel) = self.ports.get(&id) {
                let w = ports_panel::WIDTH.min(r.w - 20.0);
                let fg = crate::tokens::Tokens::for_background(look.bg).text_primary;
                let forwards = self
                    .ssh_transport(id)
                    .and_then(|t| {
                        t.as_any()
                            .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                            .map(term_ssh::SshTransport::forwards)
                    })
                    .unwrap_or_default();
                // A click anywhere else closes it; it is drawn over everything, solid.
                floating.push(
                    mouse_area(container(text("")).width(Fill).height(Fill))
                        .on_press(Msg::Ports(id, ports_panel::Msg::Close))
                        .into(),
                );
                floating.push(
                    pin(mouse_area(
                        container(
                            ports_panel::view(panel, forwards, fg, r.h - 20.0, w)
                                .map(move |m| Msg::Ports(id, m)),
                        )
                        .width(w),
                    )
                    // Presses on the window itself stay on it.
                    .on_press(Msg::Noop))
                    .x(r.x + (r.w - w) / 2.0)
                    .y(r.y + 10.0)
                    .into(),
                );
            }
            let (matches, current): (&[Match], Option<usize>) = match &self.search {
                Some(s) if s.pane == id => (&s.matches, s.current),
                _ => (&[], None),
            };
            let scheme = self.settings.scheme_for(&p.profile);
            let picture = {
                let a = &self.settings.config.appearance;
                (!a.background_image.is_empty()).then(|| a.background_image.clone())
            };
            // The keys go to this pane.
            let typing = id == tab.active
                && !overlay
                && !((self.chat.focused || self.runbooks.focused) && self.chat_dock() > 0.0)
                // The arrow keys walk the server list, not the shell.
                && !self.sidebar_keys
                && !(self.in_player && self.players.contains_key(&id));
            let view = TerminalView {
                // The pane's background is painted once, over all of it, below: painted again
                // under the text it would be less see-through there than around it.
                opacity: 0.0,
                snapshot: &p.snapshot,
                metrics: self.metrics,
                selection: p.selection,
                font: self.font,
                cursor_color: palette_of(scheme, 1.0).cursor,
                selection_color: Rgb {
                    r: scheme.selection.r,
                    g: scheme.selection.g,
                    b: scheme.selection.b,
                },
                focused: typing,
                bindings: &self.bindings,
                right_click_paste: t.right_click_paste,
                middle_click_paste: true,
                ligatures: self.settings.config.appearance.ligatures,
                cursor_shape: match t.cursor.as_str() {
                    "block" => Some(term_core::CursorShape::Block),
                    "beam" => Some(term_core::CursorShape::Beam),
                    "underline" => Some(term_core::CursorShape::Underline),
                    _ => None,
                },
                cursor_on: self.blink_on || !t.cursor_blink,
                word_separators: &t.word_separators,
                weights: font_weights(&self.settings.config.appearance),
                matches,
                current_match: current,
            };
            // The pane's own background fills the whole rectangle; the text sits inside the padding.
            let pad = (t.padding as f32).min(r.w / 4.0).min(r.h / 4.0);
            // A program may set a background of its own (OSC 11): the edges take it too.
            let screen = p.snapshot.background;
            let pane_bg = Color {
                a: self.settings.config.appearance.opacity,
                ..Color::from_rgb8(screen.r, screen.g, screen.b)
            };
            layers.push(
                pin(container(text(""))
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(pane_bg)),
                        ..container::Style::default()
                    }))
                .x(r.x)
                .y(r.y)
                .into(),
            );
            if let Some(path) = picture {
                layers.push(
                    pin(iced::widget::image(path)
                        .width(Length::Fixed(r.w))
                        .height(Length::Fixed(r.h))
                        .content_fit(iced::ContentFit::Cover))
                    .x(r.x)
                    .y(r.y)
                    .into(),
                );
                // Over the picture, so that the text can be read.
                let cover = Color {
                    a: self.settings.config.appearance.background_cover,
                    ..pane_bg
                };
                layers.push(
                    pin(container(text(""))
                        .width(Length::Fixed(r.w))
                        .height(Length::Fixed(r.h))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(cover)),
                            ..container::Style::default()
                        }))
                    .x(r.x)
                    .y(r.y)
                    .into(),
                );
            }
            let canvas: Element<'_, TermMessage> = Canvas::new(view)
                .width(Length::Fixed(r.w - 2.0 * pad))
                .height(Length::Fixed(r.h - 2.0 * pad))
                .into();
            let keyboard = t.input_method && typing;
            if keyboard && let Some(c) = &p.snapshot.cursor {
                let cell = iced::Rectangle::new(
                    Point::new(
                        c.col as f32 * self.metrics.width,
                        c.row as f32 * self.metrics.height,
                    ),
                    Size::new(self.metrics.width, self.metrics.height),
                );
                let ime = term_ui::ImeInput::new(cell, move |text| {
                    Msg::Term(id, TermMessage::Input(text.into_bytes()))
                });
                layers.push(pin(ime).x(r.x + pad).y(r.y + pad).into());
            }
            layers.push(
                pin(canvas.map(move |m| Msg::Term(id, m)))
                    .x(r.x + pad)
                    .y(r.y + pad)
                    .into(),
            );
            if many && id != tab.active {
                // The other panes sit back: darker, with no frame anywhere.
                let veil = Color::BLACK.scale_alpha(if luma(look.bg) > 0.5 { 0.14 } else { 0.32 });
                layers.push(
                    pin(container(text(""))
                        .width(Length::Fixed(r.w))
                        .height(Length::Fixed(r.h))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(veil)),
                            ..container::Style::default()
                        }))
                    .x(r.x)
                    .y(r.y)
                    .into(),
                );
            }
        }
        // One thin line between two panes, each reaching right up to it: a wider gap shows a
        // see-through window's background as a stripe of another shade on either side.
        let tokens = crate::tokens::Tokens::for_background(look.bg);
        let divider = Color {
            a: 0.45,
            ..tokens.text_secondary
        };
        // The line lights up under the pointer or while dragging.
        let accent = tokens.text_primary;
        for (i, d) in tab.root.dividers(area, GAP).into_iter().enumerate() {
            let interaction = match d.split {
                Split::Columns => mouse::Interaction::ResizingHorizontally,
                Split::Rows => mouse::Interaction::ResizingVertically,
            };
            let colour = mix_colour(divider, accent, self.anim.get(AnimKey::Divider(i)));
            let line = container(text(""))
                .width(Length::Fixed(d.rect.w))
                .height(Length::Fixed(d.rect.h))
                .style(move |_| container::Style {
                    background: Some(Background::Color(colour)),
                    ..container::Style::default()
                });
            // Too thin to aim at: it is taken hold of anywhere near.
            let (w, h) = match d.split {
                Split::Columns => (GRIP, d.rect.h),
                Split::Rows => (d.rect.w, GRIP),
            };
            let bar = container(line)
                .center_x(Length::Fixed(w))
                .center_y(Length::Fixed(h));
            layers.push(
                pin(mouse_area(bar)
                    .on_press(Msg::DividerPress(i))
                    .on_enter(Msg::DividerHover(Some(i)))
                    .on_exit(Msg::DividerHover(None))
                    .interaction(interaction))
                .x(d.rect.x - (w - d.rect.w) / 2.0)
                .y(d.rect.y - (h - d.rect.h) / 2.0)
                .into(),
            );
        }
        layers.extend(floating);
        let bg = look.bg;
        container(stack(layers))
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                ..container::Style::default()
            })
            .into()
    }

    pub(super) fn search_bar<'a>(&'a self, s: &'a Search) -> Element<'a, Msg> {
        let count = match s.current {
            _ if s.error.is_some() => crate::i18n::tr("bad pattern").into(),
            Some(i) => format!("{}/{}", i + 1, s.matches.len()),
            None if s.query.is_empty() => String::new(),
            None => crate::i18n::tr("no matches").into(),
        };
        // In a narrow window the buttons go under the field: in one line they would be cut off.
        let narrow = self.window.width < 560.0;
        let field = crate::kit::text_input(crate::i18n::tr("Find in scrollback"), &s.query)
            .id(search_id())
            .on_input(Msg::SearchInput)
            .on_submit(Msg::SearchNext)
            .width(if narrow { Fill } else { Length::Fixed(220.0) });
        let count = text(count)
            .size(if narrow { 11.5 } else { 13.0 })
            .width(if narrow { Fill } else { Length::Fixed(96.0) })
            .wrapping(iced::widget::text::Wrapping::None);
        let close = crate::kit::hint(
            button(icon(Icon::Close, 11.0).center())
                .style(button::text)
                .on_press(Msg::SearchClose),
            "Close",
            None,
        );
        let steps = row![
            crate::kit::hint(
                button(icon(Icon::ArrowUp, 12.0).center())
                    .style(crate::kit::ghost)
                    .on_press(Msg::SearchPrev),
                "Previous match",
                None
            ),
            crate::kit::hint(
                button(icon(Icon::ArrowDown, 12.0).center())
                    .style(crate::kit::ghost)
                    .on_press(Msg::SearchNext),
                "Next match",
                None
            ),
            crate::kit::hint(
                button(text("Aa").size(13))
                    .style(switch_style(s.case_sensitive))
                    .on_press(Msg::SearchCase),
                "Match case",
                None
            ),
            crate::kit::hint(
                button(text("W").size(13))
                    .style(switch_style(s.whole_word))
                    .on_press(Msg::SearchWord),
                "Whole words",
                None
            ),
            crate::kit::hint(
                button(text(".*").size(13))
                    .style(switch_style(s.regex))
                    .on_press(Msg::SearchRegex),
                "Regular expression",
                None
            ),
        ]
        .spacing(6)
        .align_y(iced::Center);
        let content: Element<'a, Msg> = if narrow {
            Column::new()
                .spacing(6)
                .push(row![field, close].spacing(6).align_y(iced::Center))
                .push(row![count, steps].spacing(6).align_y(iced::Center))
                .into()
        } else {
            row![field, count, steps, close]
                .spacing(6)
                .align_y(iced::Center)
                .into()
        };
        let bar = container(content)
            .padding(8)
            .width(if narrow { Fill } else { Length::Shrink })
            .style(crate::tokens::raised);
        container(iced::widget::opaque(bar))
            .width(Fill)
            .padding([TAB_BAR + 8.0, 12.0])
            .align_right(Fill)
            .align_top(Fill)
            .into()
    }
}

#[cfg(test)]
mod picker_tests {
    use super::picker_left;

    #[test]
    fn the_list_drops_from_the_button_and_stays_in_the_window() {
        assert_eq!(picker_left(360.0, 400.0, 1400.0), 336.0);
        assert_eq!(picker_left(1390.0, 400.0, 1400.0), 992.0);
        assert_eq!(picker_left(4.0, 400.0, 1400.0), 8.0);
        assert_eq!(picker_left(100.0, 304.0, 320.0), 8.0);
    }
}
