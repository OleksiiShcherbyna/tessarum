//! The frame around the panes: the window, the side list, the status bar and the tabs.

use super::*;
use iced::widget::column;

/// The filter of the server list.
pub(super) const SIDEBAR_FILTER: &str = "sidebar-filter";

/// One heading of the server list with what is under it.
pub(super) struct SidebarSection {
    pub title: Option<String>,
    /// The group that "Open all" opens.
    pub group: Option<String>,
    /// Name, address or program, kind.
    pub entries: Vec<(String, String, String)>,
}

impl App {
    pub(super) fn view(&self) -> Element<'_, Msg> {
        let look = self.look();
        let panes: Element<'_, Msg> = match (&self.settings_page, self.settings_active) {
            (Some(page), true) => {
                let fg = crate::tokens::Tokens::for_background(look.bg).text_primary;
                let names = self.scheme_names();
                let vault_info = self.vault_info();
                settings_ui::view(
                    page,
                    &self.settings.config,
                    &names,
                    &self.problems,
                    &vault_info,
                    settings_ui::Colors {
                        bg: Color { a: 1.0, ..look.bg },
                        fg,
                        preview: {
                            // On the colour scheme page: the side whose tab is open.
                            let s = match &self.settings_page {
                                Some(page) if page.section == settings_ui::Section::ColorScheme => {
                                    self.settings.side_scheme(page.scheme_light_tab)
                                }
                                _ => self
                                    .settings
                                    .scheme_for(&self.settings.config.default_profile),
                            };
                            settings_ui::Preview {
                                fg: rgb(s.foreground),
                                bg: rgb(s.background),
                                cursor: rgb(s.cursor),
                                selection: rgb(s.selection),
                                ansi: s.ansi.map(rgb),
                            }
                        },
                    },
                    &self.settings_extras(),
                )
                .map(Msg::Settings)
            }
            _ => responsive(move |size| self.panes_view(size)).into(),
        };
        // Pinning gives the panes their new width at once and only slides them there: a size
        // that changed with every frame would have the programs in them redraw all the way.
        let shift = self.sidebar_width() * self.anim.get(AnimKey::Dock);
        let panes: Element<'_, Msg> = if self.sidebar_pinned || shift > 0.0 {
            let ground = look.bg;
            let filled = move |_: &Theme| container::Style {
                background: Some(Background::Color(ground)),
                ..container::Style::default()
            };
            // The settings simply take what is left; the panes keep one width while they slide.
            let settings = self.settings_page.is_some() && self.settings_active;
            let (width, rest) = if settings {
                (Fill, Length::Shrink)
            } else {
                (Length::Fixed(self.area().w), Fill)
            };
            row![
                container(text("")).width(shift).height(Fill).style(filled),
                container(panes).width(width).height(Fill),
                container(text("")).width(rest).height(Fill).style(filled),
            ]
            .width(Fill)
            .height(Fill)
            .into()
        } else {
            panes
        };
        let panes: Element<'_, Msg> = if self.chat_dock() > 0.0 {
            let pane = self.workspace.active_pane().unwrap_or_default();
            let chat = if self.settings.config.features.changes && self.changes.open {
                container(
                    self.changes
                        .view(&self.theme(), self.font)
                        .map(Msg::Changes),
                )
                .width(self.chat_dock())
                .height(Fill)
                .into()
            } else if self.settings.config.features.runbooks && self.runbooks.open {
                container(
                    self.runbooks
                        .view(&self.theme(), self.font)
                        .map(Msg::Runbook),
                )
                .width(self.chat_dock())
                .height(Fill)
                .into()
            } else {
                self.chat
                    .view(&self.theme(), self.font, pane, self.chat_dock())
                    .map(Msg::Chat)
            };
            let chat = mouse_area(chat)
                .on_enter(Msg::OverDock(true))
                .on_exit(Msg::OverDock(false));
            row![container(panes).width(Fill).height(Fill), chat]
                .width(Fill)
                .height(Fill)
                .into()
        } else {
            panes
        };
        let strip = self.tab_strip(&look);
        let inset = self.title_inset();
        let panes: Element<'_, Msg> =
            if inset > 0.0 {
                let chrome = look.chrome;
                let grip = mouse_area(container(text("")).width(Fill).height(inset).style(
                    move |_| container::Style {
                        background: Some(Background::Color(chrome)),
                        ..container::Style::default()
                    },
                ))
                .on_press(Msg::DragWindow)
                .on_enter(Msg::TitleGrip(true))
                .on_exit(Msg::TitleGrip(false));
                column![grip, panes].width(Fill).into()
            } else {
                panes
            };
        let body: Element<'_, Msg> = match self.settings.config.window.tab_position {
            TabPosition::Top => column![strip, panes].into(),
            TabPosition::Bottom => column![panes, strip].into(),
            TabPosition::Left => row![strip, panes].into(),
            TabPosition::Right => row![panes, strip].into(),
        };
        let body: Element<'_, Msg> = if self.settings.config.window.status_bar
            || self.settings.config.features.server_load
        {
            column![body, self.status_bar(&look)].into()
        } else {
            body
        };
        let mut layers: Vec<Element<'_, Msg>> = vec![body];
        // The servers sidebar slides in over the terminal; a thin strip at the left edge wakes it.
        let t = self.anim.get(AnimKey::Sidebar);
        let (left, top) = self.origin();
        if t > 0.01 {
            layers.push(
                pin(mouse_area(iced::widget::opaque(self.sidebar_view(&look)))
                    .on_enter(Msg::SidebarHover(true))
                    .on_exit(Msg::SidebarHover(false)))
                .x(left - self.dock() - self.sidebar_width() * (1.0 - t))
                .y(top)
                .into(),
            );
        } else {
            layers.push(
                pin(
                    mouse_area(container(text("")).width(6).height(Length::Fixed(
                        (self.window.height - TAB_BAR - 16.0).max(40.0),
                    )))
                    .on_enter(Msg::SidebarHover(true)),
                )
                .x(left)
                .y(top + 8.0)
                .into(),
            );
        }
        if self.rail()
            && let Some(flyout) = self.rail_flyout(&look)
        {
            // A click anywhere else closes it.
            // `left` is already past the strip, which stays pressable.
            layers.push(
                pin(mouse_area(container(text("")).width(Fill).height(Fill))
                    .on_press(Msg::RailOpen(None)))
                .x(left)
                .into(),
            );
            layers.push(
                pin(iced::widget::opaque(flyout))
                    .x(left + 4.0)
                    .y(top + self.rail_flyout_y())
                    .into(),
            );
        }
        if let Some((menu, x, y)) = self.pane_more_layer() {
            // A click anywhere else closes it.
            layers.push(
                mouse_area(container(text("")).width(Fill).height(Fill))
                    .on_press(Msg::PaneMoreClose)
                    .on_right_press(Msg::PaneMoreClose)
                    .into(),
            );
            layers.push(pin(menu).x(x).y(y).into());
        }
        if let Some((menu, x, y)) = self.quick_menu_layer() {
            layers.push(
                mouse_area(container(text("")).width(Fill).height(Fill))
                    .on_press(Msg::QuickClose)
                    .on_right_press(Msg::QuickClose)
                    .into(),
            );
            layers.push(pin(menu).x(x).y(y).into());
        }
        if self.profile_menu
            || self.tab_menu.is_some()
            || self.rename.is_some()
            || self.ask_ai.is_some()
            || self.ai_answer.is_some()
            || self.palette.is_some()
        {
            // A click anywhere outside the open box closes it.
            layers.push(
                mouse_area(container(text("")).width(Fill).height(Fill))
                    .on_press(Msg::Dismiss)
                    .into(),
            );
        }
        if self.profile_menu {
            layers.push(self.profile_menu_view());
        }
        if let Some(i) = self.tab_menu {
            layers.push(self.tab_menu_view(i));
        }
        let window = self.window;
        if let Some(search) = &self.search {
            layers.push(self.search_bar(search));
        }
        if let Some((_, text)) = &self.zsend {
            layers.push(zsend_bar(text));
        }
        if let Some(r) = &self.rename {
            layers.push(rename_bar(r));
        }
        if let Some(a) = self.ask_ai.as_ref().filter(|a| a.screen.is_none()) {
            layers.push(ask_bar(a));
        }
        if let Some(card) = &self.ai_answer {
            layers.push(crate::answer::view(
                card,
                crate::kit::tk(&self.theme()),
                self.font,
                self.answer_spot(card.pane),
                Msg::CloseAnswer,
                Msg::AiType,
                Msg::AiCopy,
                self.ai_follow.as_deref(),
                Msg::AiFollow,
                Msg::AiFollowGo,
            ));
        }
        if let Some(p) = &self.pending_paste {
            layers.push(paste_dialog(p, window, self.picked));
        }
        if let Some(c) = &self.pending_close {
            layers.push(close_dialog(c, self.picked));
        }
        if let Some(m) = &self.pending_mcp {
            layers.push(mcp_dialog(m, window, self.picked));
        }
        if let Some(p) = &self.palette {
            layers.push(palette_view(
                p,
                window,
                self.settings.config.appearance.density,
            ));
        }
        if let Some(imported) = &self.welcome {
            let card = crate::welcome::view(
                crate::welcome::Facts {
                    ssh_hosts: self.settings.ssh_hosts.len(),
                    scheme: &self.settings.config.appearance.scheme,
                    ai: self.answers_now(false),
                    imported: (!imported.is_empty()).then_some(imported.as_str()),
                },
                Msg::Welcome,
            );
            layers.push(modal(crate::tokens::vscroll(card), 520.0));
        }
        if let Some(found) = &self.everywhere {
            layers.push(self.everywhere_box(found));
        }
        if let Some(library) = &self.library {
            let view = crate::replay::library_view(library, &self.theme()).map(Msg::Replay);
            layers.push(modal(view, 620.0));
        }
        if let Some(f) = &self.quick_form {
            layers.push(quick_dialog(f));
        }
        if let Some(run) = &self.group_run {
            layers.push(self.group_run_box(run));
        }
        if let Some(b) = &self.browser {
            layers.push(self.browser_box(b));
        }
        if let Some(open) = &self.insight {
            layers.push(self.insight_box(open));
        }
        if let Some(run) = &self.server_agent {
            layers.push(self.server_agent_box(run));
        }
        if let Some(d) = &self.danger {
            layers.push(danger_dialog(d, self.picked));
        }
        if let Some(u) = &self.unlock {
            layers.push(unlock_dialog(u));
        }
        // A notice is about now, so it goes before advice.
        if let Some(banner) = self.banner() {
            layers.push(banner);
        } else if let Some(tip) = self.server_tip() {
            layers.push(tip);
        }
        stack(layers).into()
    }

    /// The heading of a profile that is not one of your own, by where it comes from.
    pub(super) fn found_under(&self, name: &str) -> Option<&'static str> {
        if self.settings.config.profiles.contains_key(name) {
            None
        } else if self.settings.ssh_hosts.contains_key(name) {
            Some(FROM_SSH_CONFIG)
        } else if name.starts_with(term_config::AGENT_PROFILE_PREFIX) {
            Some(AI_AGENTS)
        } else {
            Some(ON_THIS_COMPUTER)
        }
    }

    pub(super) fn folded(&self, title: &str) -> bool {
        self.settings
            .config
            .window
            .folded_groups
            .iter()
            .any(|f| f == title)
    }

    /// The categories as the wide list draws them and the arrow keys walk them: a folded one
    /// holds nothing, unless something is being looked for.
    pub(super) fn shown_sections(&self) -> Vec<SidebarSection> {
        let mut sections = self.sidebar_sections();
        if self.sidebar_filter.trim().is_empty() {
            for s in &mut sections {
                if s.title.as_deref().is_some_and(|t| self.folded(t)) {
                    s.entries.clear();
                }
            }
        }
        sections
    }

    /// What the server list shows, in order: favorites, connections of no group, each group,
    /// then those found on this computer. The arrow keys walk the same order.
    pub(super) fn sidebar_sections(&self) -> Vec<SidebarSection> {
        let mut favorites = Vec::new();
        let mut groups: std::collections::BTreeMap<String, Vec<(String, String, String)>> =
            std::collections::BTreeMap::new();
        let mut found: std::collections::BTreeMap<&str, Vec<(String, String, String)>> =
            std::collections::BTreeMap::new();
        for e in self.picker_matches(self.sidebar_filter.trim()) {
            if self.settings.config.favorites.contains(&e.0) {
                favorites.push(e);
                continue;
            }
            match self.found_under(&e.0) {
                Some(heading) => found.entry(heading).or_default().push(e),
                None => {
                    let group = self.settings.config.profiles.get(&e.0);
                    let group = group.and_then(|p| p.group.clone()).unwrap_or_default();
                    groups.entry(group).or_default().push(e);
                }
            }
        }
        let favorites_shown = favorites.len();
        let mut sections = Vec::new();
        if !favorites.is_empty() {
            sections.push(SidebarSection {
                title: Some(crate::i18n::tr("Favorites").to_string()),
                group: None,
                entries: favorites,
            });
        }
        // The map keeps the nameless group first. Under favorites it needs a heading of its own,
        // or it reads as more of them.
        let alone = favorites_shown == 0 && groups.len() == 1 && found.is_empty();
        for (group, entries) in groups {
            let named = !group.is_empty();
            sections.push(SidebarSection {
                title: if named {
                    Some(group.clone())
                } else {
                    (!alone).then(|| crate::i18n::tr("Servers").to_string())
                },
                group: named.then_some(group),
                entries,
            });
        }
        for title in [FROM_SSH_CONFIG, AI_AGENTS, ON_THIS_COMPUTER] {
            if let Some(entries) = found.remove(title) {
                sections.push(SidebarSection {
                    title: Some(crate::i18n::tr(title).to_string()),
                    group: None,
                    entries,
                });
            }
        }
        sections
    }

    /// The places under the wide list, each by name.
    fn places_list(&self, look: &Look) -> Element<'_, Msg> {
        let fg = if luma(look.bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let edge = look.divider;
        let line = move |_: &Theme| container::Style {
            background: Some(Background::Color(edge)),
            ..container::Style::default()
        };
        // A low window keeps its room for the servers: the signs alone, named on hover.
        if self.window.height < 560.0 {
            let mut signs = Row::new().spacing(4);
            for (glyph, name, _, press) in self.places() {
                signs = signs.push(
                    container(crate::kit::hint(
                        button(icon(glyph, 14.0).center())
                            .width(Fill)
                            .height(28)
                            .padding(0)
                            .style(flat(fg))
                            .on_press(press),
                        name,
                        None,
                    ))
                    .width(Fill),
                );
            }
            return column![container(text("")).height(1).width(Fill).style(line), signs]
                .spacing(4)
                .into();
        }
        let mut grid = Column::new().spacing(4);
        let mut places = self.places().into_iter().peekable();
        while places.peek().is_some() {
            let mut line = Row::new().spacing(4);
            for _ in 0..2 {
                line = match places.next() {
                    Some((glyph, _, name, press)) => line.push(
                        button(
                            row![
                                icon(glyph, 13.0).width(16).center(),
                                text(crate::i18n::tr(name))
                                    .size(12)
                                    .wrapping(text::Wrapping::None)
                            ]
                            .spacing(8)
                            .align_y(iced::Center),
                        )
                        .width(Fill)
                        .padding([7, 8])
                        .clip(true)
                        .style(move |theme: &Theme, status| {
                            let mut style = flat(fg)(theme, status);
                            if style.background.is_none() {
                                style.background = Some(Background::Color(Color { a: 0.05, ..fg }));
                            }
                            style.border.radius = 8.0.into();
                            style
                        })
                        .on_press(press),
                    ),
                    None => line.push(container(text("")).width(Fill)),
                };
            }
            grid = grid.push(line);
        }
        column![container(text("")).height(1).width(Fill).style(line), grid]
            .spacing(8)
            .into()
    }

    /// One server of the list: its sign, its name, the star and the pencil.
    fn server_row<'a>(
        &'a self,
        look: &Look,
        (name, detail, kind): (String, String, String),
        editable: bool,
        chosen: Option<&str>,
    ) -> Element<'a, Msg> {
        let fg = if luma(look.bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let density = self.settings.config.appearance.density;
        let compact = density == term_config::Density::Compact;
        // The server of the pane in front is tinted with the scheme's accent.
        let here = self
            .workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.profile.clone());
        let accent = crate::tokens::Tokens::for_background(look.bg).accent;
        let current = here.as_deref() == Some(name.as_str());
        // Where the arrow keys are.
        let marked = chosen == Some(name.as_str());
        let favorite = self.settings.config.favorites.contains(&name);
        let production = self
            .settings
            .config
            .profiles
            .get(&name)
            .is_some_and(|p| p.production == Some(true));
        let glyph = if kind == "ssh" {
            Icon::Server
        } else {
            Icon::Terminal
        };
        // The second line only when there is one: an empty line kept under a lone name
        // would push the name above its icon.
        // One line each, cut at the edge: a long name that wrapped ran into the next row.
        // The heading already says which were read from the SSH configuration.
        let shown = self.agent_of(&name).map_or_else(
            || {
                name.strip_suffix(term_config::SSH_CONFIG_SUFFIX)
                    .unwrap_or(&name)
                    .to_string()
            },
            |a| a.name.clone(),
        );
        let mut words =
            column![crate::kit::fitted(shown, 14.0, iced::widget::text::default)].spacing(1);
        if !detail.is_empty() && !compact {
            words = words.push(crate::kit::fitted(detail, 11.0, crate::kit::muted));
        }
        let words = container(words).width(Fill).clip(true);
        let open = button(
            container(
                row![
                    icon(glyph, 13.0).style(move |t: &Theme| iced::widget::text::Style {
                        color: Some(if production {
                            crate::kit::tk(t).danger
                        } else if current {
                            accent
                        } else {
                            crate::kit::tk(t).text_muted
                        }),
                    }),
                    words,
                    // Said in words too: the red of the icon alone is not enough.
                    production.then(|| { text("PROD").size(10).style(crate::kit::danger_text) }),
                ]
                .spacing(8)
                .align_y(iced::Center),
            )
            .center_y(Fill),
        )
        .width(Fill)
        .height(density.pick(30, 44, 54))
        // The star and the pencil come with the pointer, over the end of the words; the name
        // has the room until then.
        .padding(
            iced::Padding::ZERO
                .left(14)
                .right(if favorite { 34.0 } else { 12.0 }),
        )
        .style(move |_: &Theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            // The current one: the accent fading out to the right, inside a thin line.
            let fill = if current {
                let strong = if hovered { 0.28 } else { 0.20 };
                Some(Background::Gradient(
                    iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                        .add_stop(
                            0.0,
                            Color {
                                a: strong,
                                ..accent
                            },
                        )
                        .add_stop(1.0, Color { a: 0.04, ..accent })
                        .into(),
                ))
            } else {
                (hovered || marked).then_some(Background::Color(Color { a: 0.08, ..fg }))
            };
            button::Style {
                background: fill,
                text_color: fg,
                border: Border {
                    color: Color {
                        a: if marked {
                            0.9
                        } else if current {
                            0.22
                        } else {
                            0.0
                        },
                        ..accent
                    },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..button::Style::default()
            }
        })
        .on_press(Msg::NewTabProfile(name.clone()));
        let mut actions = Row::new().spacing(2).align_y(iced::Center);
        actions = actions.push(crate::kit::hint(
            button(
                icon(if favorite { Icon::StarFull } else { Icon::Star }, 12.0)
                    .center()
                    .style(move |t: &Theme| iced::widget::text::Style {
                        color: Some(if favorite {
                            crate::kit::tk(t).warning
                        } else {
                            Color {
                                a: 0.6,
                                ..crate::kit::tk(t).text_muted
                            }
                        }),
                    }),
            )
            .width(26)
            .height(26)
            .padding(0)
            .style(flat(fg))
            .on_press(Msg::SidebarFavorite(name.clone())),
            if favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            },
            None,
        ));
        if editable {
            actions = actions.push(crate::kit::hint(
                button(icon(Icon::Highlighter, 11.0).center())
                    .width(26)
                    .height(26)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::SidebarEdit(name)),
                "Edit",
                None,
            ));
        }
        // Solid, so that a long name does not show through the buttons.
        let under = if current {
            crate::tokens::mix(look.chrome, accent, 0.14)
        } else {
            crate::tokens::mix(look.chrome, fg, 0.08)
        };
        let actions = container(actions)
            .padding(iced::Padding::ZERO.left(4))
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(under)),
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
        let actions = container(actions)
            .align_right(Fill)
            .center_y(Fill)
            // Beside the word PROD, which is never covered.
            .padding(iced::Padding::ZERO.right(match (production, favorite) {
                (true, true) => 70.0,
                (true, false) => 48.0,
                (false, _) => 8.0,
            }));
        // A favorite keeps its star in sight.
        let marked: Element<'a, Msg> = if favorite {
            let star = container(icon(Icon::StarFull, 12.0).style(|t: &Theme| {
                iced::widget::text::Style {
                    color: Some(crate::kit::tk(t).warning),
                }
            }))
            .align_right(Fill)
            .center_y(Fill)
            .padding(iced::Padding::ZERO.right(14));
            iced::widget::stack![open, star].into()
        } else {
            open.into()
        };
        iced::widget::hover(marked, actions)
    }

    /// The kept-open list folded into a strip: a button for each of your categories, which
    /// opens its servers beside it, and the other places of the window. Each says what it is.
    fn rail_view(&self, look: &Look) -> Element<'_, Msg> {
        let fg = if luma(look.bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let mut categories = Column::new().spacing(2).align_x(iced::Center);
        for (n, section) in self.sidebar_sections().into_iter().enumerate() {
            let glyph = section_icon(&section);
            let name = section_caption(&section);
            categories = categories.push(rail_tile(
                fg,
                glyph,
                name,
                self.rail_open == Some(n),
                Msg::RailOpen(Some(n)),
            ));
        }
        let line = look.divider;
        let mut places = Column::new().spacing(2).align_x(iced::Center).push(
            container(text(""))
                .height(1)
                .width(Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(line)),
                    ..container::Style::default()
                }),
        );
        places = places.push(rail_tile(
            fg,
            Icon::Plus,
            crate::i18n::tr("New").to_string(),
            false,
            Msg::RailDo(Box::new(Msg::SidebarNew)),
        ));
        for (glyph, _, short, press) in self.places() {
            places = places.push(rail_tile(
                fg,
                glyph,
                crate::i18n::tr(short).to_string(),
                false,
                Msg::RailDo(Box::new(press)),
            ));
        }
        let height = (self.window.height - self.origin().1).max(120.0);
        let expand = rail_tile(
            fg,
            Icon::ChevronRight,
            crate::i18n::tr("Expand").to_string(),
            false,
            Msg::SidebarIcons,
        );
        // With no room to hold the places at the bottom, all of it scrolls.
        let tiles = self.sidebar_sections().len() + self.places().len() + 2;
        let content: Element<'_, Msg> = if height < tiles as f32 * RAIL_TILE {
            column![
                expand,
                crate::tokens::vscroll(column![categories, places].spacing(12)).height(Fill)
            ]
            .spacing(8)
            .align_x(iced::Center)
            .into()
        } else {
            column![
                expand,
                crate::tokens::vscroll(categories).height(Fill),
                places
            ]
            .spacing(8)
            .align_x(iced::Center)
            .into()
        };
        let chrome = Color {
            a: 1.0,
            ..look.chrome
        };
        let edge = look.divider;
        mouse_area(
            container(content)
                .padding([8, 4])
                .width(RAIL_W)
                .height(Length::Fixed(height))
                .style(move |_| container::Style {
                    background: Some(Background::Color(chrome)),
                    border: Border {
                        color: edge,
                        width: 1.0,
                        radius: 0.0.into(),
                    },
                    ..container::Style::default()
                }),
        )
        .on_move(|at| Msg::RailPointer(at.y))
        .into()
    }

    /// How far down the strip's list stands: its heading level with the button that was pressed,
    /// and higher only as much as it takes to stay inside the window.
    fn rail_flyout_y(&self) -> f32 {
        let room = (self.window.height - self.origin().1 - 8.0).max(120.0);
        let density = self.settings.config.appearance.density;
        let rows = self
            .rail_open
            .and_then(|n| self.sidebar_sections().into_iter().nth(n))
            .map_or(0, |s| s.entries.len());
        // Its padding, its heading and the gap under it, then the rows.
        let tall = 56.0 + rows as f32 * (density.pick(30.0, 44.0, 54.0) + 1.0);
        (self.rail_at - RAIL_TILE / 2.0).min(room - tall).max(8.0)
    }

    /// The servers of the category pressed in the strip, beside it.
    pub(super) fn rail_flyout(&self, look: &Look) -> Option<Element<'_, Msg>> {
        let section = self.sidebar_sections().into_iter().nth(self.rail_open?)?;
        let mut head = row![
            text(section_caption(&section)).size(15),
            text(section.entries.len().to_string())
                .size(12)
                .style(crate::kit::muted),
            iced::widget::space::horizontal(),
        ]
        .align_y(iced::Center)
        .spacing(8);
        if let Some(group) = section.group.clone() {
            head = head.push(
                button(text(crate::i18n::tr("Open all")).size(11))
                    .padding([2, 8])
                    .style(crate::kit::secondary)
                    .on_press(Msg::OpenGroup(group)),
            );
        }
        let mut list = Column::new()
            .spacing(1)
            .padding(iced::Padding::ZERO.right(4));
        for e in section.entries {
            let editable = self.found_under(&e.0).is_none();
            list = list.push(self.server_row(look, e, editable, None));
        }
        let room = (self.window.height - self.origin().1 - 16.0).max(120.0);
        Some(
            container(
                column![head, crate::tokens::vscroll(list).height(Length::Shrink)].spacing(8),
            )
            .padding(12)
            .width(SIDEBAR_W)
            .max_height(room)
            .style(crate::tokens::raised)
            .into(),
        )
    }

    /// The other places of the window the list leads to: sign, name, short name, what opens it.
    /// The containers are only here; the rest stand in the top bar unless the list is kept open.
    fn places(&self) -> Vec<(Icon, &'static str, &'static str, Msg)> {
        use term_config::browse::Kind;
        let features = &self.settings.config.features;
        let mut places = vec![
            (
                Icon::Package,
                "Docker containers",
                "Docker",
                Msg::BrowseContainers(Kind::Docker),
            ),
            (
                Icon::Cluster,
                "Kubernetes pods",
                "Kubernetes",
                Msg::BrowseContainers(Kind::Kubernetes),
            ),
        ];
        if self.sidebar_pinned {
            if features.chat {
                places.push((Icon::Chat, "AI chat", "Chat", Msg::ToggleChat));
            }
            if features.runbooks {
                places.push((Icon::Book, "Runbooks", "Runbooks", Msg::ToggleRunbooks));
            }
            if features.changes {
                places.push((Icon::Diff, "Changes", "Changes", Msg::ToggleChanges));
            }
            places.push((Icon::Gear, "Settings", "Settings", Msg::OpenSettings));
        }
        places
    }

    /// The servers sidebar: your profiles by group, with a filter. Names and groups are the ones
    /// you gave in the profile editor.
    pub(super) fn sidebar_view(&self, look: &Look) -> Element<'_, Msg> {
        if self.rail() {
            return self.rail_view(look);
        }
        let fg = if luma(look.bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let query = self.sidebar_filter.trim().to_string();
        let sections = self.shown_sections();
        let chosen = self.sidebar_sel.and_then(|n| {
            sections
                .iter()
                .flat_map(|s| s.entries.iter())
                .nth(n)
                .map(|e| e.0.clone())
        });
        let mut list = Column::new()
            .spacing(1)
            .padding(iced::Padding::ZERO.right(4));
        let has_servers = !self.settings.ssh_hosts.is_empty()
            || self
                .settings
                .config
                .profiles
                .values()
                .any(|p| p.kind == "ssh");
        if query.is_empty() && !has_servers {
            list = list.push(
                container(
                    column![
                        text(crate::i18n::tr("No saved connections")).size(14),
                        text(crate::i18n::tr(
                            "Add a server, or take the ones another program has."
                        ))
                        .size(12)
                        .style(crate::kit::muted),
                        crate::kit::button(text(crate::i18n::tr("New connection")).size(12))
                            .on_press(Msg::SidebarNew),
                        crate::kit::button(text(crate::i18n::tr("Import...")).size(12))
                            .style(crate::kit::secondary)
                            .on_press(Msg::Settings(settings_ui::Msg::ImportServers)),
                    ]
                    .spacing(8),
                )
                .padding(iced::Padding::ZERO.left(12).top(4).bottom(8)),
            );
        }
        if !query.is_empty() && sections.is_empty() {
            list = list.push(
                container(
                    text(crate::i18n::tr("Nothing matches"))
                        .size(13)
                        .style(crate::kit::muted),
                )
                .padding(12),
            );
        }
        // How many each holds, folded ones included.
        let counts: Vec<usize> = self
            .sidebar_sections()
            .iter()
            .map(|s| s.entries.len())
            .collect();
        for (section, count) in sections.into_iter().zip(counts) {
            if let Some(title) = section.title.clone() {
                let folded = query.is_empty() && self.folded(&title);
                let head = button(
                    row![
                        icon(
                            if folded {
                                Icon::ChevronRight
                            } else {
                                Icon::ChevronDown
                            },
                            10.0
                        ),
                        icon(section_icon(&section), 12.0),
                        text(title.clone()).size(12),
                        text(count.to_string()).size(11).style(crate::kit::muted),
                    ]
                    .spacing(6)
                    .align_y(iced::Center),
                )
                .width(Fill)
                .padding([5, 6])
                .style(flat(fg))
                .on_press(Msg::FoldGroup(title));
                let mut line = row![head].align_y(iced::Center);
                if let Some(group) = section.group {
                    line = line.push(
                        button(text(crate::i18n::tr("Open all")).size(11))
                            .padding([3, 8])
                            .style(flat(fg))
                            .on_press(Msg::OpenGroup(group)),
                    );
                }
                list = list.push(container(line).padding(iced::Padding::ZERO.top(6)));
            }
            for e in section.entries {
                // Those read from elsewhere have nothing of ours to edit.
                let editable = self.found_under(&e.0).is_none();
                list = list.push(self.server_row(look, e, editable, chosen.as_deref()));
            }
        }
        let header = row![
            text(crate::i18n::tr("Servers")).size(15).width(Fill),
            crate::kit::hint(
                button(icon(Icon::Plus, 12.0).center())
                    .width(26)
                    .height(26)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::SidebarNew),
                "New connection",
                None
            ),
            crate::kit::hint(
                button(icon(Icon::ChevronLeft, 12.0).center())
                    .width(26)
                    .height(26)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::SidebarIcons),
                "Fold into a strip",
                None
            ),
            crate::kit::hint(
                button(icon(Icon::Pin, 12.0).center())
                    .width(26)
                    .height(26)
                    .padding(0)
                    .style(flat(if self.sidebar_pinned {
                        crate::tokens::Tokens::for_background(look.bg).accent
                    } else {
                        fg
                    }))
                    .on_press(Msg::SidebarToggle),
                "Keep the list open",
                None
            ),
        ]
        .spacing(2)
        .align_y(iced::Center);
        let t = self.anim.get(AnimKey::Sidebar);
        let chrome = Color {
            a: 1.0,
            ..look.chrome
        };
        let edge = look.divider;
        container(
            column![
                header,
                crate::kit::text_input(crate::i18n::tr("Filter"), &self.sidebar_filter)
                    .id(SIDEBAR_FILTER)
                    .on_input(Msg::SidebarFilter)
                    .on_submit(Msg::SidebarOpen)
                    .size(13)
                    .padding([6, 10]),
                crate::tokens::vscroll(list).height(Fill),
                self.places_list(look),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(SIDEBAR_W)
        .height(Length::Fixed(
            (self.window.height - self.origin().1).max(120.0),
        ))
        .style(move |_| container::Style {
            background: Some(Background::Color(chrome)),
            border: Border {
                color: Color { a: t, ..edge },
                width: 1.0,
                radius: 0.0.into(),
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35 * t),
                offset: iced::Vector::new(6.0, 0.0),
                blur_radius: 18.0,
            },
            ..container::Style::default()
        })
        .into()
    }

    /// The optional strip at the bottom: profile and connection on the left, grid size and state
    /// on the right.
    pub(super) fn status_bar(&self, look: &Look) -> Element<'_, Msg> {
        let fg = if luma(look.chrome) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let soft = Color { a: 0.7, ..fg };
        let (left, right) = match self
            .workspace
            .active_pane()
            .and_then(|id| self.panes.get(&id))
        {
            Some(p) => {
                let mut left = p.profile.clone();
                if let Some(l) = &p.label {
                    left = format!("{left}  {l}");
                }
                let state = crate::i18n::tr(if p.ended { "ended" } else { "connected" });
                let mut right = format!("{} \u{d7} {}   {state}", p.snapshot.cols, p.snapshot.rows);
                if self.settings.config.features.server_load
                    && let Some((r, cpu)) = self
                        .workspace
                        .active_pane()
                        .and_then(|id| self.load.get(&id))
                {
                    let cpu = cpu.map_or(String::new(), |c| format!("   CPU {c:.0}%"));
                    right = format!(
                        "{} {:.2}{cpu}   {} {:.0}%   {} {:.0}%   {right}",
                        crate::i18n::tr("load"),
                        r.load,
                        crate::i18n::tr("memory"),
                        r.memory,
                        crate::i18n::tr("disk"),
                        r.disk
                    );
                }
                let place = self.context.line();
                if !place.is_empty() {
                    left = format!("{left}   {place}");
                }
                if self.is_production(self.workspace.active_pane().unwrap_or_default()) {
                    left = format!("PRODUCTION   {left}");
                }
                (left, right)
            }
            None => (String::new(), String::new()),
        };
        let bar = row![
            container(
                text(left)
                    .size(12)
                    .color(soft)
                    .wrapping(text::Wrapping::None)
            )
            .width(Fill)
            .clip(true),
            text(right).size(12).color(soft),
        ]
        .spacing(12);
        let chrome = look.chrome;
        let edge = look.divider;
        container(bar)
            .padding([4, 12])
            .width(Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                border: Border {
                    color: edge,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// A strip at the bottom with config problems or other notices; click to dismiss.
    pub(super) fn banner(&self) -> Option<Element<'_, Msg>> {
        let mut lines: Vec<String> = self.problems.clone();
        lines.extend(self.notice.clone());
        for pane in &self.transfers {
            if let Some(p) = self
                .panes
                .get(pane)
                .and_then(|p| p.session.zmodem_progress())
            {
                let name = p.name.lock().map(|n| n.clone()).unwrap_or_default();
                let done = p.done.load(std::sync::atomic::Ordering::Relaxed);
                let total = p.total.load(std::sync::atomic::Ordering::Relaxed);
                let percent = (done * 100).checked_div(total).unwrap_or(0);
                lines.push(crate::i18n::trf(
                    "Transfer {}: {} of {} KiB ({}%)",
                    &[
                        &name,
                        &(done / 1024).to_string(),
                        &(total / 1024).to_string(),
                        &percent.to_string(),
                    ],
                ));
            }
        }
        if lines.is_empty() {
            return None;
        }
        let body = container(
            row![
                container(
                    crate::tokens::vscroll(text(lines.join("\n")).size(13)).height(Length::Shrink)
                )
                .width(Fill),
                self.notice_offer().map(|(label, act)| {
                    button(text(crate::i18n::tr(label)).size(13))
                        .padding([4, 12])
                        .style(crate::kit::primary)
                        .on_press(Msg::NoticeDo(act))
                }),
                button(icon(Icon::Close, 11.0).center())
                    .style(button::text)
                    .on_press(Msg::DismissNotice),
            ]
            .align_y(iced::Center)
            .spacing(8),
        )
        .padding(10)
        .max_width(720)
        .max_height((self.window.height * 0.4).max(80.0))
        .style(crate::tokens::raised);
        Some(
            container(iced::widget::opaque(body))
                .width(Fill)
                .height(Fill)
                .align_bottom(Fill)
                .center_x(Fill)
                .padding(12)
                .into(),
        )
    }

    pub(super) fn tab_strip(&self, look: &Look) -> Element<'_, Msg> {
        let vertical = matches!(
            self.settings.config.window.tab_position,
            TabPosition::Left | TabPosition::Right
        );
        let active = self.workspace.active_index();
        // The strip stays solid; only the terminal's own area is see-through.
        let (chrome, bg) = (look.chrome, Color { a: 1.0, ..look.bg });
        let fg = if luma(bg) > 0.5 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let dim = Color { a: 0.45, ..fg };
        // Many tabs share the strip, each narrower, so the buttons after them stay in reach.
        let tab_width = self.tab_width();
        let mut cells: Vec<Element<'_, Msg>> = Vec::new();
        for (i, tab) in self.workspace.tabs().iter().enumerate() {
            let selected = i == active && !self.settings_active;
            let hovered = self.hover_tab == Some(i);
            let title: String = tab.shown_title().chars().take(40).collect();
            let mut label = Row::new().spacing(8).align_y(iced::Center);
            // On macOS the number is shown at the right end as the shortcut (`⌘1`), as a
            // terminal's tabs do; elsewhere it stays at the left.
            let mac_strip = cfg!(target_os = "macos") && !vertical;
            let numbered = !self.settings.config.window.hide_tab_numbers;
            // A narrow tab keeps its room for the title.
            let roomy = tab_width >= HINT_MIN_TAB_WIDTH;
            let hint = mac_strip && numbered && roomy && i < 9;
            if numbered && !mac_strip && (vertical || roomy) {
                label = label.push(
                    text(format!("{}", i + 1))
                        .size(12)
                        .color(dim)
                        .width(18)
                        .center(),
                );
            }
            if tab.pinned {
                label = label.push(icon(Icon::Pin, 11.0).color(dim));
            }
            let mark = self.agent_mark(&tab.root.panes()).filter(|_| !selected);
            if let Some(mark) = mark {
                // An assistant: a ring while it works, a dot when it waits or has finished.
                let tk = crate::tokens::Tokens::for_background(bg);
                let (colour, filled) = match mark {
                    AgentMark::Working => (tk.accent, false),
                    AgentMark::Waiting => (tk.warning, true),
                    AgentMark::Done => (tk.success, true),
                };
                label = label.push(container(text("")).width(8).height(8).style(move |_| {
                    container::Style {
                        background: filled.then_some(Background::Color(colour)),
                        border: Border {
                            radius: 4.0.into(),
                            width: 1.5,
                            color: colour,
                        },
                        ..container::Style::default()
                    }
                }));
            } else if !selected && tab.root.panes().iter().any(|p| self.alerts.contains(p)) {
                // A dot: something rang the bell in this tab while you were elsewhere.
                let dot = crate::tokens::Tokens::for_background(bg).accent;
                label = label.push(container(text("")).width(8).height(8).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(dot)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                }));
            }
            // The title is clipped and fades out to the tab's colour on the right, so it never
            // runs under the buttons; they take their own room and show on hover.
            let held = self.tab_drag == Some(i);
            let tab_bg = if held {
                // The tab in the hand is lifted: a little lighter than the others.
                shifted(bg, 0.08)
            } else if selected {
                bg
            } else {
                mix_colour(
                    chrome,
                    shifted(chrome, 0.06),
                    self.anim.get(AnimKey::Tab(i)),
                )
            };
            let fade =
                container(text(""))
                    .width(64)
                    .height(Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Gradient(
                            iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                                .add_stop(0.0, Color { a: 0.0, ..tab_bg })
                                .add_stop(1.0, tab_bg)
                                .into(),
                        )),
                        ..container::Style::default()
                    });
            let facts = tab
                .root
                .panes()
                .iter()
                .find_map(|p| self.agent_facts.get(p))
                .filter(|f| self.settings.config.features.agent_info && !f.is_empty())
                .map(|f| {
                    text(f.as_str())
                        .size(11)
                        .color(dim)
                        .wrapping(iced::widget::text::Wrapping::None)
                });
            let title_text = container(
                Row::new()
                    .spacing(8)
                    .align_y(iced::Center)
                    .push(
                        text(title.clone())
                            .size(13)
                            .color(if selected { fg } else { Color { a: 0.7, ..fg } })
                            .wrapping(iced::widget::text::Wrapping::None),
                    )
                    .push(facts),
            )
            .width(Fill)
            .clip(true);
            // Like a browser: the whole title shows; the dots and the cross are laid over its
            // right end only while the pointer is on the tab (or it is the selected one), with
            // the title fading out beneath them.
            let tiny = |g: Icon, msg: Msg| -> Element<'_, Msg> {
                button(icon(g, 8.0).center().width(Fill).height(Fill))
                    .width(16)
                    .height(16)
                    .padding(0)
                    .style(tab_button(fg))
                    .on_press(msg)
                    .into()
            };
            let mut layers: Vec<Element<'_, Msg>> = vec![title_text.into()];
            if hovered {
                let mut controls = Row::new()
                    .spacing(2)
                    .push(tiny(Icon::Dots, Msg::TabMenu(i)));
                if !tab.pinned && !self.settings.config.window.hide_tab_close {
                    controls = controls.push(tiny(Icon::Close, Msg::CloseTab(i)));
                }
                layers.push(
                    container(fade)
                        .width(Fill)
                        .height(Fill)
                        .align_right(Fill)
                        .into(),
                );
                layers.push(
                    container(
                        container(controls)
                            .padding(iced::Padding::ZERO.left(4))
                            .style(move |_| container::Style {
                                background: Some(Background::Color(tab_bg)),
                                ..container::Style::default()
                            }),
                    )
                    .width(Fill)
                    .height(Fill)
                    .align_right(Fill)
                    .center_y(Fill)
                    .into(),
                );
            }
            label = label.push(iced::widget::Stack::with_children(layers).width(
                if self.settings.config.window.tab_width == "dynamic" {
                    Length::Shrink
                } else {
                    Fill
                },
            ));
            // The shortcut has room of its own beside the title; the dots and the cross take
            // its place while the pointer is on the tab.
            if hint && !hovered {
                label = label.push(text(format!("\u{2318}{}", i + 1)).size(12).color(dim));
            }
            let accent: Option<Color> = tab.color.as_deref().and_then(parse_hex);
            // A line along the whole bottom edge of the tab.
            let bar = |c: Color| {
                container(container(text("")).height(3.0).width(Fill).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(c)),
                        ..container::Style::default()
                    }
                }))
                .height(3.0)
                .width(Fill)
            };
            let activity = self.activity.contains(&tab.id) && !selected;
            let body = container(label)
                .padding([if vertical { 8 } else { 9 }, 10])
                .width(if self.settings.config.window.tab_width == "dynamic" {
                    Length::Shrink
                } else {
                    Fill
                })
                .height(if vertical { Length::Shrink } else { Fill })
                .align_y(iced::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tab_bg)),
                    border: Border {
                        radius: iced::border::top(8),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            let progress = tab
                .root
                .panes()
                .iter()
                .find_map(|p| self.progress.get(p).copied());
            // In a column of tabs the line appears only when it says something.
            let line: Option<Element<'_, Msg>> = match progress {
                Some(report) => Some(progress_bar(report, bg)),
                None if vertical && accent.is_none() && !activity => None,
                None => Some(
                    bar(accent.unwrap_or(if selected {
                        crate::tokens::Tokens::for_background(bg).accent
                    } else if activity {
                        Color { a: 0.25, ..fg }
                    } else {
                        Color { a: 0.12, ..fg }
                    }))
                    .into(),
                ),
            };
            let stack_item: Element<'_, Msg> = Column::new().push(body).push(line).into();
            let tip = match mark {
                Some(AgentMark::Waiting) => format!(
                    "{}\n{}",
                    tab.shown_title(),
                    crate::i18n::tr("The assistant waits for your answer")
                ),
                Some(AgentMark::Done) => format!(
                    "{}\n{}",
                    tab.shown_title(),
                    crate::i18n::tr("The assistant has finished")
                ),
                _ => tab.shown_title().to_string(),
            };
            let stack_item: Element<'_, Msg> = if self.tab_drag.is_some() {
                stack_item
            } else {
                iced::widget::tooltip(
                    stack_item,
                    container(text(tip).size(12))
                        .padding([4, 8])
                        .style(crate::tokens::raised),
                    iced::widget::tooltip::Position::Bottom,
                )
                .gap(4)
                .into()
            };
            let cell = mouse_area(stack_item)
                .on_press(Msg::TabPress(i))
                .on_middle_press(Msg::CloseTab(i))
                .on_right_press(Msg::TabMenu(i))
                .on_enter(Msg::TabHover(i))
                .on_exit(Msg::TabLeave)
                .interaction(if held {
                    mouse::Interaction::Grabbing
                } else {
                    mouse::Interaction::Grab
                });
            cells.push(
                container(cell)
                    .width(
                        match (vertical, self.settings.config.window.tab_width.as_str()) {
                            (true, _) => Fill,
                            (false, "dynamic") => Length::Shrink,
                            // "fill" and "fixed": a short tab of a set width, like a browser's.
                            _ => Length::Fixed(tab_width),
                        },
                    )
                    .max_width(if vertical { f32::INFINITY } else { tab_width })
                    .into(),
            );
        }
        if self.settings_page.is_some() {
            let selected = self.settings_active;
            let n = self.workspace.tabs().len() + 1;
            let label = row![
                text(format!("{n}")).size(12).color(dim).width(18).center(),
                text(crate::i18n::tr("Settings"))
                    .size(13)
                    .color(if selected { fg } else { Color { a: 0.7, ..fg } })
                    .width(Fill),
                button(icon(Icon::Close, 8.0).center().width(Fill).height(Fill))
                    .width(16)
                    .height(16)
                    .padding(0)
                    .style(tab_button(fg))
                    .on_press(Msg::CloseSettings),
            ]
            .spacing(8)
            .align_y(iced::Center);
            let body = container(label)
                .padding([9, 10])
                .width(Fill)
                .height(Fill)
                .align_y(iced::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(if selected { bg } else { chrome })),
                    border: Border {
                        radius: iced::border::top(8),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            // The same line under it as under every other tab.
            let line = if selected {
                crate::tokens::Tokens::for_background(bg).accent
            } else {
                Color { a: 0.12, ..fg }
            };
            let bar = container(text(""))
                .height(if vertical { 0.0 } else { 3.0 })
                .width(Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(line)),
                    ..container::Style::default()
                });
            cells.push(
                container(mouse_area(column![body, bar]).on_press(Msg::SettingsTabPress))
                    .width(if vertical {
                        Fill
                    } else {
                        Length::Fixed(tab_width)
                    })
                    .into(),
            );
        }
        let gear = crate::kit::hint(
            button(icon(Icon::Gear, 15.0).center())
                .width(32)
                .height(28)
                .padding(0)
                .style(flat(fg))
                .on_press(Msg::OpenSettings),
            "Settings",
            None,
        );
        let chat = self.settings.config.features.chat.then(|| {
            crate::kit::hint(
                button(icon(Icon::Chat, 14.0).center())
                    .width(32)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ToggleChat),
                "AI chat",
                None,
            )
        });
        let changes = self.settings.config.features.changes.then(|| {
            crate::kit::hint(
                button(icon(Icon::Diff, 14.0).center())
                    .width(32)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ToggleChanges),
                "Changes",
                None,
            )
        });
        let runbooks = self.settings.config.features.runbooks.then(|| {
            crate::kit::hint(
                button(icon(Icon::Book, 14.0).center())
                    .width(32)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ToggleRunbooks),
                "Runbooks",
                None,
            )
        });
        // A list kept open holds these: twice on one screen is once too many.
        let docked = self.sidebar_pinned;
        let gear = (!docked).then_some(gear);
        let chat = chat.filter(|_| !docked);
        let changes = changes.filter(|_| !docked);
        let runbooks = runbooks.filter(|_| !docked);
        let controls = row![
            crate::kit::hint(
                button(icon(Icon::Plus, 13.0).center())
                    .width(30)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::NewTab),
                "New tab",
                None
            ),
            crate::kit::hint(
                button(icon(Icon::ChevronDown, 11.0).center())
                    .width(24)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::ProfileMenu),
                "New with profile",
                None
            ),
        ]
        .spacing(2)
        .padding([0, 6])
        .align_y(iced::Center);
        let strip: Element<'_, Msg> = if vertical {
            let mut col = Column::new().spacing(1);
            for c in cells {
                col = col.push(c);
            }
            // Tabs on the left start below the window buttons, which lie over this corner.
            if self.settings.config.window.tab_position == TabPosition::Left {
                col = Column::new()
                    .push(container(text("")).height(self.buttons_height()))
                    .push(col);
            }
            container(
                col.push(controls)
                    .push(changes)
                    .push(runbooks)
                    .push(chat)
                    .push(gear),
            )
            .width(SIDE_TABS)
            .height(Fill)
            .padding(4)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                ..container::Style::default()
            })
            .into()
        } else {
            let mut r = Row::new().align_y(iced::Center).height(Fill);
            r = r.push(container(text("")).width(traffic_lights()));
            r = r.push(crate::kit::hint(
                button(icon(Icon::Sidebar, 13.0).center())
                    .width(30)
                    .height(28)
                    .padding(0)
                    .style(flat(fg))
                    .on_press(Msg::SidebarToggle),
                "Show the list of servers",
                None,
            ));
            for c in cells {
                r = r.push(c);
            }
            r = r.push(controls);
            // Empty strip space drags the window, as a title bar does.
            let drag = mouse_area(container(text("")).width(Fill).height(Fill))
                .on_press(Msg::DragWindow)
                .on_enter(Msg::TitleGrip(true))
                .on_exit(Msg::TitleGrip(false));
            container(
                r.push(drag)
                    .push(changes)
                    .push(runbooks)
                    .push(chat)
                    .push(gear.map(|g| container(g).padding([0, 8]))),
            )
            .width(Fill)
            .height(TAB_BAR)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                ..container::Style::default()
            })
            .into()
        };
        // The strip itself reports where the pointer is, so a held tab follows it whether or not
        // the window-wide pointer subscription is delivering.
        if vertical {
            strip
        } else {
            mouse_area(strip)
                .on_move(Msg::PointerMoved)
                .on_release(Msg::PointerReleased)
                .into()
        }
    }

    pub(super) fn tab_menu_view(&self, index: usize) -> Element<'_, Msg> {
        let Some(tab) = self.workspace.tabs().get(index) else {
            return container(text("")).into();
        };
        let count = self.workspace.tabs().len();
        let is_ssh = self
            .panes
            .get(&tab.active)
            .is_some_and(|p| p.kind == "ssh" && !p.ended);
        let item = |label: &'static str, action: TabAction| -> Element<'_, Msg> {
            button(text(crate::i18n::tr(label)).size(13))
                .width(Fill)
                .padding([5, 10])
                .style(button::text)
                .on_press(Msg::TabAction(index, action))
                .into()
        };
        let line = || -> Element<'_, Msg> {
            container(text(""))
                .width(Fill)
                .height(1)
                .style(|t: &Theme| container::Style {
                    background: Some(Background::Color(Color {
                        a: 0.12,
                        ..t.palette().text
                    })),
                    ..container::Style::default()
                })
                .into()
        };
        let mut swatches = Row::new().spacing(6).padding([2, 10]);
        for (name, hex) in TAB_COLORS {
            let c = parse_hex(hex).unwrap_or(Color::WHITE);
            swatches = swatches.push(
                button(text(""))
                    .width(16)
                    .height(16)
                    .padding(0)
                    .style(move |t: &Theme, status| button::Style {
                        background: Some(Background::Color(c)),
                        border: Border {
                            radius: 8.0.into(),
                            width: if matches!(status, button::Status::Hovered) {
                                2.0
                            } else {
                                0.0
                            },
                            color: t.palette().text,
                        },
                        ..button::Style::default()
                    })
                    .on_press(Msg::TabAction(
                        index,
                        TabAction::Color(Some((*hex).to_string())),
                    )),
            );
            let _ = name;
        }
        swatches = swatches.push(
            button(text(crate::i18n::tr("none")).size(11))
                .padding([0, 6])
                .style(button::text)
                .on_press(Msg::TabAction(index, TabAction::Color(None))),
        );
        let mut col = Column::new()
            .spacing(1)
            .push(item("Rename", TabAction::Rename))
            .push(item("Duplicate", TabAction::Duplicate))
            .push(item(
                if tab.pinned { "Unpin" } else { "Pin" },
                TabAction::TogglePin,
            ));
        col = col
            .push(
                text(crate::i18n::tr("Color"))
                    .size(11)
                    .style(crate::kit::muted),
            )
            .push(swatches);
        if is_ssh {
            col = col
                .push(line())
                .push(item("Open SFTP panel", TabAction::OpenSftp));
        }
        col = col
            .push(line())
            .push(item("Split side by side", TabAction::SplitColumns))
            .push(item("Split top and bottom", TabAction::SplitRows))
            .push(item("New terminal", TabAction::NewTerminal))
            .push(item("Open in new window", TabAction::NewWindow))
            .push(item("New with profile", TabAction::NewWithProfile))
            .push(line())
            .push(item("Close", TabAction::Close));
        if count > 1 {
            col = col.push(item("Close other tabs", TabAction::CloseOthers));
        }
        if index + 1 < count {
            col = col.push(item("Close tabs to the right", TabAction::CloseRight));
        }
        if index > 0 {
            col = col.push(item("Close tabs to the left", TabAction::CloseLeft));
        }
        col = col
            .push(line())
            .push(item("Copy current path", TabAction::CopyPath))
            .push(line())
            .push(item("Save as profile", TabAction::SaveAsProfile))
            .push(item("Save output to a file", TabAction::Export))
            .push(item("Type into all panes", TabAction::Broadcast));
        let (w, h) = (self.window.width, self.window.height);
        let position = self.settings.config.window.tab_position;
        let under_tab = if self.settings.config.window.tab_width == "dynamic" {
            // Tabs are as wide as their titles: the menu opens where the pointer is.
            self.pointer.x - 20.0
        } else {
            strip_lead() + self.tab_width() * index as f32
        };
        let (x, y, room) = match position {
            TabPosition::Top => (under_tab, TAB_BAR, h - TAB_BAR),
            TabPosition::Bottom => (under_tab, 0.0, h - TAB_BAR),
            TabPosition::Left | TabPosition::Right => {
                let y = self.buttons_height() * f32::from(position == TabPosition::Left)
                    + SIDE_ROW * index as f32;
                let x = if position == TabPosition::Left {
                    SIDE_TABS
                } else {
                    w - SIDE_TABS - MENU_WIDTH
                };
                (x, y.min(h - MENU_HEIGHT).max(4.0), h - 8.0)
            }
        };
        let menu = container(iced::widget::opaque(
            container(crate::tokens::vscroll(col).height(Length::Shrink))
                .padding(6)
                .width(MENU_WIDTH)
                .max_height((room - 4.0).max(120.0))
                .style(crate::tokens::raised),
        ));
        let backdrop = mouse_area(container(text("")).width(Fill).height(Fill))
            .on_press(Msg::CloseTabMenu)
            .on_right_press(Msg::CloseTabMenu);
        let placed = container(menu)
            .width(Fill)
            .height(Fill)
            .padding(iced::Padding {
                top: y,
                left: x.min(w - MENU_WIDTH - 8.0).max(0.0),
                bottom: if position == TabPosition::Bottom {
                    TAB_BAR
                } else {
                    0.0
                },
                right: 0.0,
            });
        let placed = if position == TabPosition::Bottom {
            placed.align_bottom(Fill)
        } else {
            placed
        };
        stack![backdrop, placed].into()
    }
}

/// The sign of a category of the server list.
fn section_icon(section: &SidebarSection) -> Icon {
    match section.title.as_deref() {
        Some(t) if t == crate::i18n::tr("Favorites") => Icon::StarFull,
        Some(t) if t == crate::i18n::tr(AI_AGENTS) => Icon::Agent,
        Some(t) if t == crate::i18n::tr(ON_THIS_COMPUTER) => Icon::Terminal,
        Some(t) if t == crate::i18n::tr(FROM_SSH_CONFIG) => Icon::Key,
        Some(_) => Icon::Folder,
        None => Icon::Server,
    }
}

/// Its name; the connections of no group are just servers.
fn section_caption(section: &SidebarSection) -> String {
    if section.title.as_deref() == Some(crate::i18n::tr(FROM_SSH_CONFIG)) {
        return "SSH config".to_string();
    }
    if section.title.as_deref() == Some(crate::i18n::tr(ON_THIS_COMPUTER)) {
        return crate::i18n::tr("Local").to_string();
    }
    section
        .title
        .clone()
        .unwrap_or_else(|| crate::i18n::tr("Servers").to_string())
}

/// The height one button of the strip takes, its gap included.
const RAIL_TILE: f32 = 46.0;

/// A button of the strip: the sign, and under it what it is.
fn rail_tile<'a>(fg: Color, glyph: Icon, name: String, on: bool, press: Msg) -> Element<'a, Msg> {
    // A long name is cut with dots; the whole of it heads the list it opens.
    let short = crate::kit::elide(&name, 10.0, RAIL_W - 10.0);
    button(
        column![
            icon(glyph, 15.0).center(),
            text(short).size(10).wrapping(text::Wrapping::None)
        ]
        .spacing(2)
        .width(Fill)
        .align_x(iced::Center),
    )
    .width(Fill)
    .padding([4, 0])
    .clip(true)
    .style(move |theme: &Theme, status| {
        let mut style = flat(fg)(theme, status);
        if on {
            style.background = Some(Background::Color(Color { a: 0.14, ..fg }));
        }
        style
    })
    .on_press(press)
    .into()
}
