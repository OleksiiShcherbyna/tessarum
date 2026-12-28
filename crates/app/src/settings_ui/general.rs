//! The pages about the program itself: application, looks, terminal, colours, window.

use super::*;
use iced::widget::column;

/// The Application page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_application<'a>(
    config: &'a Config,
    fg: Color,
    extras: &Extras,
) -> Element<'a, Msg> {
    let a = &config.appearance;
    let link = |glyph: Icon, title: &'static str, hint: &'static str, url: &'static str| {
        button(
            row![
                icon(glyph, 18.0).width(26).center().color(muted(fg)),
                column![
                    text(crate::i18n::tr(title)).size(15),
                    text(crate::i18n::tr(hint)).size(12).color(muted(fg)),
                ]
                .spacing(1),
            ]
            .spacing(8)
            .align_y(iced::Center),
        )
        .padding([6, 8])
        .style(kit::ghost)
        .on_press(Msg::OpenUrl(url.to_string()))
    };
    let about = column![
        iced::widget::image(logo_handle()).width(72).height(72),
        text("Tessarum").size(34),
        text(format!(
            "{} {}",
            crate::i18n::tr("Version"),
            env!("CARGO_PKG_VERSION")
        ))
        .size(13)
        .color(muted(fg)),
        update_row(&extras.update, fg),
    ]
    .spacing(8);
    let links = column![
        link(
            Icon::Bug,
            "Report a problem",
            "Open the issue page on GitHub",
            "https://github.com/OleksiiShcherbyna/tessarum/issues/new",
        ),
        link(
            Icon::Github,
            "GitHub",
            "Source code",
            "https://github.com/OleksiiShcherbyna/tessarum",
        ),
        link(
            Icon::Book,
            "What's new",
            "See the changes in each release",
            "https://github.com/OleksiiShcherbyna/tessarum/releases",
        ),
    ]
    .spacing(6);
    column![
                row![about.width(Fill), links.width(Fill)].spacing(24),
                group("Application settings"),
                setting(
                    fg,
                    "Look for updates at start",
                    "Asks GitHub whether a newer version is out. Nothing is installed without your click.",
                    toggler(config.window.check_updates != Some(false))
                        .on_toggle(Msg::CheckAtStart),
                ),
                setting(
                    fg,
                    "Sync folder",
                    "A folder that Dropbox, iCloud Drive or Syncthing keeps the same on your computers, such as ~/Dropbox/tessarum. Settings, colour schemes and the encrypted vault are copied there.",
                    column![
                        text_input(
                            "~/Dropbox/tessarum",
                            config.sync_folder.as_deref().unwrap_or_default()
                        )
                        .on_input(Msg::SyncFolder)
                        .width(240),
                        row![
                            button(text(crate::i18n::tr("Send from here")).size(13))
                                .style(kit::secondary)
                                .on_press(Msg::SyncNow(true)),
                            button(text(crate::i18n::tr("Get to here")).size(13))
                                .style(kit::secondary)
                                .on_press(Msg::SyncNow(false)),
                        ]
                        .spacing(6),
                    ]
                    .spacing(6),
                ),
                setting(
                    fg,
                    "Restore tabs on start",
                    "Reopen the tabs and panes from last time, in the same folders.",
                    toggler(config.window.restore_session != Some(false))
                        .on_toggle(Msg::RestoreSession),
                ),
                setting(
                    fg,
                    "Reduce motion",
                    "Turn off animations.",
                    toggler(a.reduced_motion).on_toggle(Msg::ReducedMotion),
                ),
                setting(
                    fg,
                    "Row height",
                    "Of the server list, the file panel and the command palette.",
                    pick_list(
                        DENSITIES,
                        Some(DensityChoice(a.density)),
                        Msg::Density,
                    )
                    .text_size(13),
                ),
                text(crate::i18n::tr(
                    "Settings live in config.toml (Config file); the encrypted vault, known hosts and plugins sit next to it."
                ))
                .size(12)
                .color(muted(fg)),
            ]
            .spacing(12)
            .into()
}

/// The Appearance page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_appearance<'a>(
    config: &'a Config,
    schemes: &[String],
    fg: Color,
    preview: Preview,
) -> Element<'a, Msg> {
    let a = &config.appearance;
    column![
            group("Colors"),
            setting(
                fg,
                "Color scheme",
                "Built-in and your own from the schemes folder.",
                pick_list(schemes.to_vec(), Some(a.scheme.clone()), Msg::Scheme).width(220),
            ),
            scheme_preview(preview),
            setting(
                fg,
                "Scheme in light mode",
                "Used when the look is light. \"automatic\" takes the built-in light scheme.",
                pick_list(
                    std::iter::once(crate::i18n::tr(FOLLOW_OFF).to_string())
                        .chain(schemes.iter().cloned())
                        .collect::<Vec<_>>(),
                    Some(
                        a.scheme_light
                            .clone()
                            .unwrap_or_else(|| crate::i18n::tr(FOLLOW_OFF).to_string()),
                    ),
                    Msg::SchemeLight,
                )
                .width(220),
            ),
            group("Text"),
            setting(
                fg,
                "Font",
                "Pick an installed font, or type any name below. Empty means the system monospace font.",
                pick_list(
                    std::iter::once(crate::i18n::tr("System default").to_string())
                        .chain(crate::fonts::installed().iter().cloned())
                        .collect::<Vec<_>>(),
                    Some(if a.font_family.is_empty() {
                        crate::i18n::tr("System default").to_string()
                    } else {
                        a.font_family.clone()
                    }),
                    |f: String| {
                        Msg::FontFamily(if f == crate::i18n::tr("System default") {
                            String::new()
                        } else {
                            f
                        })
                    },
                )
                .width(220),
            ),
            setting(
                fg,
                "Other font",
                "The name of any installed font.",
                text_input(crate::i18n::tr("system default"), &a.font_family)
                    .on_input(Msg::FontFamily)
                    .width(220),
            ),
            setting(
                fg,
                "Font size",
                "In points. Cmd/Ctrl with + and - zoom the current session.",
                stepper(
                    format!("{}", a.font_size),
                    Msg::FontSize(-1.0),
                    Msg::FontSize(1.0)
                ),
            ),
            group("Window"),
            setting(
                fg,
                "Window transparency",
                "How see-through the window is: 100% is solid.",
                row![
                    iced::widget::slider(20.0..=100.0, a.opacity * 100.0, Msg::Opacity)
                        .step(5.0_f32)
                        .width(180),
                    text(format!("{:.0}%", a.opacity * 100.0))
                        .size(14)
                        .width(44)
                        .center(),
                ]
                .spacing(8)
                .align_y(iced::Center),
            ),
            setting(
                fg,
                "Background picture",
                "The path of a PNG or JPEG file shown behind the text. Empty means none.",
                text_input("/path/to/picture.png", &a.background_image)
                    .on_input(Msg::BackgroundImage)
                    .width(260),
            ),
            setting(
                fg,
                "Picture cover",
                "How much of the colour scheme covers the picture: 100% hides it.",
                row![
                    iced::widget::slider(20.0..=100.0, a.background_cover * 100.0, Msg::BackgroundCover)
                        .step(5.0_f32)
                        .width(180),
                    text(format!("{:.0}%", a.background_cover * 100.0))
                        .size(14)
                        .width(44)
                        .center(),
                ]
                .spacing(8)
                .align_y(iced::Center),
            ),
            setting(
                fg,
                "Blur behind the window",
                "Blurs the desktop showing through a see-through window. Takes effect the next time the app starts. Works on macOS and on KDE Wayland; elsewhere it does nothing.",
                toggler(a.blur).on_toggle(Msg::Blur),
            ),
            setting(
                fg,
                "Minimum contrast",
                "1 is off; 4.5 keeps text readable on any background.",
                stepper(
                    format!("{}", a.min_contrast),
                    Msg::Contrast(-0.5),
                    Msg::Contrast(0.5)
                ),
            ),
            setting(
                fg,
                "Language",
                "The language of the interface. Auto follows the system.",
                pick_list(
                    vec!["auto".to_string(), "en".into(), "ru".into(), "uk".into()],
                    Some(a.language.clone()),
                    Msg::Language,
                )
                .width(120),
            ),
            setting(
                fg,
                "Text weight",
                "How heavy ordinary text is, and how heavy bold text is.",
                row![
                    pick_list(
                        ["light", "normal", "medium", "semibold"].map(String::from).to_vec(),
                        Some(a.font_weight.clone()),
                        Msg::FontWeight,
                    )
                    .width(110),
                    pick_list(
                        ["semibold", "bold", "extrabold", "black"].map(String::from).to_vec(),
                        Some(a.bold_weight.clone()),
                        Msg::BoldWeight,
                    )
                    .width(110),
                ]
                .spacing(8),
            ),
            setting(
                fg,
                "Line spacing",
                "Extra space between lines, in points.",
                pick_list(
                    ["0", "1", "2", "3", "4", "6"].map(String::from).to_vec(),
                    Some(format!("{}", a.line_padding)),
                    Msg::LinePadding,
                )
                .width(100),
            ),
            setting(
                fg,
                "Ligatures",
                "Draw => and != as single symbols when the font has them.",
                toggler(a.ligatures).on_toggle(Msg::Ligatures),
            ),
        ]
        .spacing(12)
        .into()
}

/// The Terminal page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_terminal<'a>(config: &'a Config, fg: Color) -> Element<'a, Msg> {
    let t = &config.terminal;
    column![
            group("Display"),
            setting(
                fg,
                "Scrollback",
                "Lines kept per pane. Applies to new panes.",
                pick_list(
                    SCROLLBACK_CHOICES.map(|n| n.to_string()).to_vec(),
                    Some(t.scrollback.to_string()),
                    |s: String| Msg::Scrollback(s.parse().unwrap_or(100_000)),
                )
                .width(140),
            ),
            group("Bell"),
            setting(
                fg,
                "Mark tabs when the bell rings",
                "A dot on a tab whose program rang the bell while you were in another tab.",
                toggler(t.bell).on_toggle(Msg::Bell),
            ),
            setting(
                fg,
                "Flash the taskbar on the bell",
                "Asks the system to draw attention to the window when it is not in front.",
                toggler(t.flash_taskbar).on_toggle(Msg::FlashTaskbar),
            ),
            setting(
                fg,
                "Tell me when a long command ends",
                "A dot on a tab whose command ran for 10 seconds or more and ended while you were in another tab. Needs command blocks.",
                toggler(t.long_command_alert).on_toggle(Msg::LongCommandAlert),
            ),
            setting(
                fg,
                "System notifications",
                "While the window is not in front: an assistant waits or has finished, a long command ended, or a program asks to say something.",
                toggler(t.notifications).on_toggle(Msg::Notifications),
            ),
            setting(
                fg,
                "Command blocks",
                "A new local zsh marks its commands by itself: jump between them, copy their output, Explain a failed one. Your files are not changed. For other shells use Set up command blocks in the command palette.",
                toggler(t.shell_integration).on_toggle(Msg::ShellIntegration),
            ),
            setting(
                fg,
                "Colour errors and warnings",
                "Words such as error:, warning: and command not found are coloured in output that has no colour of its own. Copying gives the text as it is.",
                toggler(t.highlight_messages).on_toggle(Msg::HighlightMessages),
            ),
            setting(
                fg,
                "Input methods",
                "Type Chinese, Japanese, Korean and accented letters with the input method of your system. New: switch off if typing misbehaves.",
                toggler(t.input_method).on_toggle(Msg::InputMethod),
            ),
            setting(
                fg,
                "Suggest commands while typing",
                "Shows the rest of a command you ran before in grey; the Right arrow accepts it. Needs command blocks. Commands that look like they hold a secret are never kept.",
                toggler(t.suggest_commands).on_toggle(Msg::SuggestCommands),
            ),
            group("Mouse and paste"),
            setting(
                fg,
                "Copy on select",
                "Selecting text copies it at once.",
                toggler(t.copy_on_select).on_toggle(Msg::CopyOnSelect),
            ),
            setting(
                fg,
                "Right click pastes",
                "Unless the running program takes the mouse.",
                toggler(t.right_click_paste).on_toggle(Msg::RightClickPaste),
            ),
            setting(
                fg,
                "Warn before risky paste",
                "Ask first when the text has control characters or several lines.",
                toggler(t.paste_warnings).on_toggle(Msg::PasteWarnings),
            ),
            setting(
                fg,
                "Trim pasted text",
                "Remove blank space and the final line break around pasted text.",
                toggler(t.trim_paste).on_toggle(Msg::TrimPaste),
            ),
            setting(
                fg,
                "Line breaks in paste become spaces",
                "Keeps a pasted multi-line command on one line.",
                toggler(t.paste_newlines_as_spaces).on_toggle(Msg::PasteNewlines),
            ),
            group("Text and cursor"),
            setting(
                fg,
                "Text padding",
                "Space between the edge of a pane and its text, in points.",
                pick_list(
                    ["0", "4", "8", "12", "16", "24"].map(String::from).to_vec(),
                    Some(t.padding.to_string()),
                    Msg::Padding,
                )
                .width(100),
            ),
            setting(
                fg,
                "Cursor shape",
                "program keeps what the running program asks for.",
                pick_list(
                    vec![
                        "program".to_string(),
                        "block".into(),
                        "beam".into(),
                        "underline".into()
                    ],
                    Some(t.cursor.clone()),
                    Msg::Cursor,
                )
                .width(140),
            ),
            setting(
                fg,
                "Blinking cursor",
                "Blink the cursor in the focused pane.",
                toggler(t.cursor_blink).on_toggle(Msg::CursorBlink),
            ),
            setting(
                fg,
                "Word separators",
                "Characters that end a word when you double click. Spaces always do.",
                text_input("", &t.word_separators)
                    .on_input(Msg::WordSeparators)
                    .width(200),
            ),
        ]
        .spacing(12)
        .into()
}

/// The ColorScheme page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_color_scheme<'a>(
    state: &'a State,
    config: &'a Config,
    fg: Color,
    preview: Preview,
    extras: &Extras,
) -> Element<'a, Msg> {
    let a = &config.appearance;
    let mode = a.theme_mode.as_str();
    let seg = |label: &'static str, value: &'static str| -> Element<'a, Msg> {
        button(text(crate::i18n::tr(label)).size(13))
            .padding([8, 16])
            .style(if mode == value {
                kit::primary
            } else {
                kit::secondary
            })
            .on_press(Msg::ThemeMode(value.into()))
            .into()
    };
    let light_tab = state.scheme_light_tab;
    let tab = |label: &'static str, light: bool| -> Element<'a, Msg> {
        button(text(crate::i18n::tr(label)).size(13))
            .padding([8, 16])
            .style(if light_tab == light {
                kit::primary
            } else {
                kit::secondary
            })
            .on_press(Msg::SchemeTab(light))
            .into()
    };
    let current = if light_tab {
        a.scheme_light.clone().unwrap_or_else(|| {
            if built_in_light(&a.scheme) {
                a.scheme.clone()
            } else {
                "light".into()
            }
        })
    } else {
        a.scheme.clone()
    };
    let query = state.scheme_filter.trim().to_lowercase();
    let mut list = Column::new().spacing(8);
    for sw in extras
        .schemes
        .iter()
        .filter(|s| query.is_empty() || s.name.to_lowercase().contains(&query))
    {
        let chosen = sw.name == current;
        let dots = |from: usize| -> Element<'a, Msg> {
            let mut r = row![].spacing(4);
            for c in &sw.ansi[from..from + 8] {
                let c = *c;
                r = r.push(container(text("")).width(10).height(10).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(c)),
                        border: Border {
                            radius: 6.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                }));
            }
            r.into()
        };
        let (fg2, bg2, a2) = (sw.fg, sw.bg, sw.ansi);
        let sample = container(
            column![
                row![
                    text("john").font(Font::MONOSPACE).size(12).color(a2[2]),
                    text("@doe-pc").font(Font::MONOSPACE).size(12).color(a2[4]),
                    text("$ ls").font(Font::MONOSPACE).size(12).color(fg2),
                ],
                row![
                    text("Documents ")
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(a2[3]),
                    text("Music ").font(Font::MONOSPACE).size(12).color(a2[6]),
                    text("error").font(Font::MONOSPACE).size(12).color(a2[1]),
                ],
            ]
            .spacing(2),
        )
        .padding(10)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg2)),
            border: Border {
                radius: crate::tokens::radius::SM.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
        let name = sw.name.clone();
        let body = column![
            row![
                text(sw.name.clone()).size(14).width(Fill),
                column![dots(0), dots(8)].spacing(4),
            ]
            .align_y(iced::Center),
            sample,
        ]
        .spacing(8);
        list = list.push(
            button(body)
                .width(Fill)
                .padding(12)
                .style(move |theme: &Theme, status| {
                    let mut st = kit::secondary(theme, status);
                    st.background = Some(Background::Color(Color { a: 0.06, ..fg }));
                    st.text_color = fg;
                    st.border = Border {
                        radius: crate::tokens::radius::MD.into(),
                        ..Border::default()
                    };
                    if chosen {
                        st.border = Border {
                            color: theme.palette().primary,
                            width: 2.0,
                            radius: crate::tokens::radius::MD.into(),
                        };
                    }
                    st
                })
                .on_press(if light_tab {
                    Msg::SchemeLight(name)
                } else {
                    Msg::Scheme(name)
                }),
        );
    }
    column![
        folding(
            column![
                text(crate::i18n::tr("Switch color scheme")).size(14),
                text(crate::i18n::tr(
                    "System follows the light or dark mode of the computer."
                ))
                .size(12)
                .color(muted(fg)),
            ]
            .spacing(4)
            .width(Fill),
            row![
                seg("System", "system"),
                seg("Always dark", "dark"),
                seg("Always light", "light"),
            ]
            .spacing(BETWEEN_CHOICES),
        ),
        row![tab("Dark theme", false), tab("Light theme", true)].spacing(BETWEEN_CHOICES),
        row![
            text(crate::i18n::tr("Current color scheme")).size(14),
            text(current).size(14).color(muted(fg)),
        ]
        .spacing(8),
        scheme_preview(preview),
        text_input(
            crate::i18n::tr("Search color schemes"),
            &state.scheme_filter
        )
        .on_input(Msg::SchemeFilter)
        .padding([8, 12]),
        list,
    ]
    .spacing(12)
    .into()
}

/// The Highlight page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_highlight<'a>(
    state: &'a State,
    config: &'a Config,
    fg: Color,
) -> Element<'a, Msg> {
    let mut rules = Column::new().spacing(8);
    for (i, r) in config.highlight.iter().enumerate() {
        let swatch = term_config::parse_hex_color(&r.color)
            .map_or(fg, |(rr, gg, bb)| Color::from_rgb8(rr, gg, bb));
        rules = rules.push(
            row![
                container(text("")).width(14).height(14).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(swatch)),
                        border: Border {
                            radius: 8.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                }),
                text(r.pattern.as_str())
                    .font(Font::MONOSPACE)
                    .size(13)
                    .width(Fill),
                text(if r.bold { crate::i18n::tr("bold") } else { "" })
                    .size(12)
                    .color(muted(fg)),
                crate::kit::hint(
                    button(icon(Icon::Trash, 12.0).center())
                        .padding([4, 8])
                        .style(kit::secondary)
                        .on_press(Msg::HighlightRemove(i)),
                    "Delete",
                    None
                ),
            ]
            .spacing(12)
            .align_y(iced::Center),
        );
    }
    if config.highlight.is_empty() {
        rules = rules.push(
            text(crate::i18n::tr("No rules yet."))
                .size(13)
                .color(muted(fg)),
        );
    }
    let mut form = Column::new().spacing(8).push(folding(
        text_input("ERROR|FAIL", &state.hl_pattern)
            .on_input(Msg::HighlightPattern)
            .font(Font::MONOSPACE)
            .padding([8, 12])
            .width(Fill),
        row![
            text_input("#ff5555", &state.hl_color)
                .on_input(Msg::HighlightColor)
                .padding([8, 12])
                .width(110),
            pick_list(
                vec![
                    crate::i18n::tr("normal").to_string(),
                    crate::i18n::tr("bold").to_string(),
                ],
                Some(
                    if state.hl_bold {
                        crate::i18n::tr("bold")
                    } else {
                        crate::i18n::tr("normal")
                    }
                    .to_string(),
                ),
                |v| Msg::HighlightBold(v == crate::i18n::tr("bold")),
            ),
            button(text(crate::i18n::tr("Add rule")).size(14))
                .style(crate::kit::primary)
                .on_press(Msg::HighlightAdd),
        ]
        .spacing(8)
        .align_y(iced::Center),
    ));
    if let Some(e) = &state.hl_error {
        form = form.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
    }
    column![
                setting(
                    fg,
                    "Highlight rules",
                    "Text matching a regular expression is drawn in the colour you choose. The first rule that matches wins. Only the picture changes: copying and search see the original text.",
                    text(""),
                ),
                container(rules).padding([8, 0]).width(Fill).style(kit::card),
                form,
            ]
            .spacing(12)
            .into()
}

/// The Workspaces page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_workspaces<'a>(
    state: &'a State,
    fg: Color,
    extras: &Extras,
) -> Element<'a, Msg> {
    let mut list = Column::new().spacing(8);
    for name in &extras.workspaces {
        list = list.push(
            row![
                text(name.clone()).size(14).width(Fill),
                button(text(crate::i18n::tr("Open")).size(13))
                    .style(crate::kit::primary)
                    .padding([4, 12])
                    .on_press(Msg::WsOpen(name.clone())),
                crate::kit::hint(
                    button(icon(Icon::Trash, 12.0).center())
                        .padding([4, 8])
                        .style(kit::secondary)
                        .on_press(Msg::WsDelete(name.clone())),
                    "Delete",
                    None
                ),
            ]
            .spacing(8)
            .align_y(iced::Center),
        );
    }
    if extras.workspaces.is_empty() {
        list = list.push(
            text(crate::i18n::tr("No saved workspaces yet."))
                .size(13)
                .color(muted(fg)),
        );
    }
    let mut form = Column::new().spacing(8).push(folding(
        text_input(crate::i18n::tr("Name of this layout"), &state.ws_name)
            .on_input(Msg::WsName)
            .on_submit(Msg::WsSave)
            .padding([8, 12])
            .width(Fill),
        button(text(crate::i18n::tr("Save current tabs")).size(14))
            .style(crate::kit::primary)
            .on_press(Msg::WsSave),
    ));
    if let Some(e) = &state.ws_error {
        form = form.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
    }
    column![
                setting(
                    fg,
                    "Workspaces",
                    "Save the tabs and splits you have open (with their profiles and folders) and bring them back later. Opening one replaces the tabs you have now.",
                    text(""),
                ),
                container(list).padding([8, 0]).width(Fill).style(kit::card),
                form,
            ]
            .spacing(12)
            .into()
}

/// The Window page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_window<'a>(config: &'a Config, fg: Color) -> Element<'a, Msg> {
    column![
        group("Tabs"),
        setting(
            fg,
            "Tab bar position",
            "Where the tabs sit.",
            translated_pick(
                ["top", "bottom", "left", "right"],
                position_name(config.window.tab_position),
                Msg::TabPosition,
            )
            .width(140),
        ),
        setting(
            fg,
            "Tab width",
            "fill shares the strip, fixed gives every tab the same width, dynamic fits the title.",
            translated_pick(
                ["fill", "fixed", "dynamic"],
                &config.window.tab_width,
                Msg::TabWidth,
            )
            .width(180),
        ),
        setting(
            fg,
            "Hide tab numbers",
            "No shortcut digit on the tabs.",
            toggler(config.window.hide_tab_numbers).on_toggle(Msg::HideTabNumbers),
        ),
        setting(
            fg,
            "Hide the close button on tabs",
            "Close a tab with its shortcut or the tab menu.",
            toggler(config.window.hide_tab_close).on_toggle(Msg::HideTabClose),
        ),
        group("Window"),
        setting(
            fg,
            "Status bar",
            "A strip at the bottom with the profile, the connection and the size of the grid.",
            toggler(config.window.status_bar).on_toggle(Msg::StatusBar),
        ),
    ]
    .spacing(12)
    .into()
}
