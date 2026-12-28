//! The pages about what is connected to: agents, servers, profiles, the vault; and the rest.

use super::*;
use iced::widget::column;

/// The Agents page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_agents<'a>(
    state: &'a State,
    config: &'a Config,
    vault: &VaultInfo,
    fg: Color,
    extras: &Extras,
) -> Element<'a, Msg> {
    let saved = |id: &str| match vault {
        VaultInfo::Open(entries) => {
            let name = term_config::ai_vault_entry(id);
            entries.iter().any(|(n, _)| *n == name)
        }
        _ => false,
    };
    let mut col = Column::new().spacing(8).push(
                container(
                    text(crate::i18n::tr(
                        "Pick how an agent pays: an API key kept in the vault, or the subscription login the agent itself offers. A key stays on this computer: an agent started here gets it in its environment, and an agent started on an SSH server (palette: Agent here) reaches the provider through a tunnel and sees only a throw-away token.",
                    ))
                    .size(13)
                    .color(muted(fg)),
                )
                .padding([12, 16])
                .width(Fill)
                .style(kit::card_raised),
            );
    col = col.push(group("Ask AI"));
    if !extras.answers.is_empty() {
        col = col.push(
            container(text(extras.answers.clone()).size(14))
                .padding([12, 0])
                .width(Fill)
                .style(kit::card),
        );
    }
    col = col.push(setting(
                fg,
                "Provider",
                "Who answers a question or a command asked from the palette. Without a key, anthropic uses the Claude subscription (Claude Code) and openai the ChatGPT one (Codex). Auto takes the first that is there.",
                pick_list(
                    std::iter::once("auto".to_string())
                        .chain(crate::ai_ask::PROVIDERS.iter().map(|p| p.to_string()))
                        .collect::<Vec<_>>(),
                    Some(config.ask_ai.provider.clone()),
                    Msg::AskProvider,
                )
                .width(160),
            ));
    col = col.push(setting(
                fg,
                "Model",
                "Empty uses a default for the provider. OpenRouter lists free models; their names end in :free.",
                text_input("default", &config.ask_ai.model)
                    .on_input(Msg::AskModel)
                    .width(260),
            ));
    col = col.push(group("Agents"));
    if extras.agents.is_empty() {
        col = col.push(
                    text(crate::i18n::tr(
                        "No agent programs found on PATH. Install one, or add your own under [agents.<id>] in the config file.",
                    ))
                    .size(13)
                    .color(muted(fg)),
                );
    }
    for (id, name, installed, providers) in &extras.agents {
        let uses_key = providers.iter().any(|p| saved(p));
        let (how, tone) = if !*installed {
            ("not found on PATH", kit::Tone::Warn)
        } else if uses_key {
            ("API key", kit::Tone::Good)
        } else {
            ("subscription login", kit::Tone::Info)
        };
        let mut open = button(text(crate::i18n::tr("Open")).size(13)).style(kit::secondary);
        if *installed {
            open = open.on_press(Msg::AgentOpen(id.clone()));
        }
        col = col.push(
            container(
                row![
                    icon(Icon::Agent, 15.0).color(muted(fg)).width(22),
                    text(name.clone()).size(15).width(Fill),
                    kit::badge(crate::i18n::tr(how).to_string(), tone),
                    open,
                ]
                .spacing(12)
                .align_y(iced::Center),
            )
            .padding([10, 0])
            .width(Fill)
            .style(kit::card),
        );
    }
    col = col.push(group("API keys"));
    match vault {
        VaultInfo::Missing => {
            col = col.push(setting(
                fg,
                crate::i18n::tr("Keys are kept in the vault. Create it first."),
                "",
                button(text(crate::i18n::tr("Open the Vault page")).size(13))
                    .style(crate::kit::primary)
                    .on_press(Msg::Section(Section::Vault)),
            ));
        }
        VaultInfo::Locked => {
            col = col.push(setting(
                fg,
                crate::i18n::tr("The vault is locked."),
                "",
                button(text(crate::i18n::tr("Unlock")).size(13))
                    .style(crate::kit::primary)
                    .on_press(Msg::VaultUnlock),
            ));
        }
        VaultInfo::Open(_) => {
            for p in term_config::PROVIDERS {
                let has = saved(p.id);
                let typed = state
                    .ai_keys
                    .get(p.id)
                    .map(|k| k.as_str())
                    .unwrap_or_default();
                let id = p.id.to_string();
                let mut save =
                    button(text(crate::i18n::tr("Save key")).size(13)).style(crate::kit::primary);
                if !typed.is_empty() {
                    save = save.on_press(Msg::AiKeySave(id.clone()));
                }
                let remove: Element<'_, Msg> = if has {
                    crate::kit::hint(
                        button(icon(Icon::Trash, 13.0).center())
                            .style(kit::danger)
                            .padding([8, 11])
                            .on_press(Msg::AiKeyRemove(id.clone())),
                        "Delete",
                        None,
                    )
                } else {
                    container(text("")).width(36).into()
                };
                let line = row![
                    text_input(
                        if has {
                            "key saved; type to replace"
                        } else {
                            "API key"
                        },
                        typed,
                    )
                    .secure(true)
                    .on_input({
                        let id = id.clone();
                        move |t| Msg::AiKeyInput(id.clone(), t)
                    })
                    .width(250),
                    save,
                    remove,
                ]
                .spacing(8)
                .align_y(iced::Center);
                col = col.push(setting(fg, p.name, p.key_env, line));
            }
        }
    }
    if let Some(e) = &state.vault.error {
        col = col.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
    }
    col.into()
}

/// The Plugins page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_plugins<'a>(config: &'a Config, fg: Color, extras: &Extras) -> Element<'a, Msg> {
    let mut col = Column::new().spacing(8).push(group("Built in"));
    for (title, hint, id) in CATALOG {
        col = col.push(setting(
            fg,
            crate::i18n::tr(title),
            crate::i18n::tr(hint),
            toggler(config.features.get(id)).on_toggle(move |on| Msg::Feature(id, on)),
        ));
        if id == "runbooks" && config.features.runbooks {
            col = col.push(setting(
                        fg,
                        "Folder of runbooks",
                        "For example a repository of your team. Empty: the runbooks folder beside the settings file.",
                        text_input("", config.runbooks_dir.as_deref().unwrap_or_default())
                            .on_input(Msg::RunbooksDir)
                            .width(240),
                    ));
        }
        if id == "replay" && config.features.replay {
            col = col.push(setting(
                fg,
                "Playing speed",
                "What playing starts with; the button of the player changes it for one tab.",
                pick_list(
                    vec![1, 2, 4, 16],
                    Some(config.player.speed),
                    Msg::PlayerSpeed,
                )
                .text_size(13),
            ));
            col = col.push(setting(
                fg,
                "Longest pause, seconds",
                "Longer waiting in a recording is cut to this.",
                pick_list(
                    vec![1, 2, 5, 10, 60],
                    Some(config.player.longest_pause),
                    Msg::PlayerPause,
                )
                .text_size(13),
            ));
            col = col.push(setting(
                        fg,
                        "Folder of recordings",
                        "Where they are written and read. Empty: the recordings folder beside the settings file.",
                        text_input("", config.player.dir.as_deref().unwrap_or_default())
                            .on_input(Msg::PlayerDir)
                            .width(240),
                    ));
        }
        if id == "chat" && config.features.chat {
            col = chat_options(col, config, &extras.chat_models, fg);
        }
    }
    col = col.push(group("Third-party plugins")).push(
                text(crate::i18n::tr(
                    "Plugins are folders with a manifest and a .wasm file in the plugins folder. They can do nothing until you allow it under [plugins.<id>] in the config file.",
                ))
                .size(12)
                .color(muted(fg)),
            );
    if extras.plugins.is_empty() {
        col = col.push(
            text(crate::i18n::tr(
                "None installed. They are not needed for anything above.",
            ))
            .size(13),
        );
    }
    for (name, version, asked, granted) in &extras.plugins {
        let mut line = format!("{name} {version}");
        if !asked.is_empty() {
            line.push_str(&format!("   asks: {}", asked.join(", ")));
        }
        line.push_str(&format!(
            "   allowed: {}",
            if granted.is_empty() {
                "nothing".to_string()
            } else {
                granted.join(", ")
            }
        ));
        col = col.push(setting(fg, "Plugin", "", text(line).size(12)));
    }
    col.into()
}

/// The Ssh page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_ssh<'a>(config: &'a Config, fg: Color, extras: &Extras) -> Element<'a, Msg> {
    let row_of = |name: String, detail: String| -> Element<'a, Msg> {
        row![
            text(name).size(13).width(Fill),
            text(detail).size(12).color(muted(fg))
        ]
        .spacing(12)
        .padding([6, 0])
        .align_y(iced::Center)
        .into()
    };
    let note = |words: &'static str| -> Element<'a, Msg> {
        text(crate::i18n::tr(words))
            .size(12)
            .color(muted(fg))
            .into()
    };
    let mut col = column![
        group("Files"),
        setting(
            fg,
            "Editor for server files",
            "Edit in the file panel opens a copy in it, and each save goes back. Empty: the system's text editor. For example: code -w",
            text_input("code -w", config.sftp_editor.as_deref().unwrap_or_default())
                .on_input(Msg::SftpEditor)
                .width(240),
        ),
        group("Profiles"),
    ]
    .spacing(8);
    if extras.ssh_profiles.is_empty() {
        col = col.push(note("No SSH profiles yet. Add one on the Profiles page."));
    }
    for name in &extras.ssh_profiles {
        let address = config.profiles.get(name).map_or_else(String::new, |p| {
            let host = p.host.clone().unwrap_or_default();
            match &p.user {
                Some(user) => format!("{user}@{host}"),
                None => host,
            }
        });
        col = col.push(row_of(name.clone(), address));
    }
    col = col.push(group("From ~/.ssh/config"));
    if extras.ssh_hosts.is_empty() {
        col = col.push(note("No hosts found there."));
    }
    for name in &extras.ssh_hosts {
        col = col.push(row_of(without_suffix(name), String::new()));
    }
    col.into()
}

/// The Hotkeys page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_hotkeys<'a>(
    state: &'a State,
    config: &'a Config,
    fg: Color,
) -> Element<'a, Msg> {
    let mac = cfg!(target_os = "macos");
    let defaults = default_shortcuts(mac);
    let mut col = Column::new().spacing(12).push(
        text(crate::i18n::tr(
            "Click a shortcut, then press the keys you want. Escape cancels.",
        ))
        .size(12)
        .color(muted(fg)),
    );
    let mut table = Column::new();
    for (n, (id, cmd)) in Command::all().into_iter().enumerate() {
        let custom = config.keys.get(id).cloned();
        let spec: Option<String> = match &custom {
            Some(k) if k.trim().is_empty() || k.eq_ignore_ascii_case("none") => None,
            Some(k) => Some(k.clone()),
            None => defaults.get(&cmd).cloned(),
        };
        let listening = state.capturing.as_deref() == Some(id);
        let chip: Element<'a, Msg> = if listening {
            button(text(crate::i18n::tr("Press the keys…")).size(13))
                .padding([5, 12])
                .style(kit::primary)
                .on_press(Msg::HotkeyCapture(None))
                .into()
        } else {
            let label = spec
                .as_deref()
                .map(|s| term_ui::keymap::pretty_spec(s, mac))
                .unwrap_or_else(|| crate::i18n::tr("Add…").to_string());
            let mut r = iced::widget::Row::new()
                .spacing(6)
                .align_y(iced::Center)
                .push(
                    button(text(label).size(13))
                        .padding([5, 12])
                        .style(if spec.is_some() {
                            kit::secondary
                        } else {
                            kit::ghost
                        })
                        .on_press(Msg::HotkeyCapture(Some(id.to_string()))),
                );
            if spec.is_some() {
                r = r.push(
                    button(icon(Icon::Close, 10.0).center())
                        .padding(5)
                        .style(kit::ghost)
                        .on_press(Msg::HotkeyOff(id.to_string())),
                );
            }
            if custom.is_some() {
                r = r.push(
                    button(text(crate::i18n::tr("Reset")).size(12))
                        .padding([4, 8])
                        .style(kit::ghost)
                        .on_press(Msg::HotkeyReset(id.to_string())),
                );
            }
            r.into()
        };
        if n > 0 {
            table = table.push(kit::hline());
        }
        table = table.push(
            container(
                row![
                    text(crate::i18n::tr(cmd.title())).size(14).width(Fill),
                    chip,
                ]
                .spacing(12)
                .align_y(iced::Center),
            )
            .padding([8, 0]),
        );
    }
    col = col.push(container(table).width(Fill).style(kit::card));
    col.into()
}

/// The Profiles page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_profiles<'a>(
    state: &'a State,
    config: &'a Config,
    schemes: &[String],
    fg: Color,
    extras: &Extras,
) -> Element<'a, Msg> {
    if let Some(form) = &state.profile_form {
        return profile_editor(form, schemes, fg);
    }
    let query = state.profile_filter.trim().to_lowercase();
    let shown = |name: &str, detail: &str| {
        query.is_empty()
            || name.to_lowercase().contains(&query)
            || detail.to_lowercase().contains(&query)
    };
    let badge =
        |kind: &str| -> Element<'a, Msg> { kit::badge(kind.to_uppercase(), kit::Tone::Quiet) };
    // A group's title row: its name, then a menu for a new connection inside it and a
    // button that removes the group (its connections stay, at the top level).
    let group_title = |title: String, real: bool| -> Element<'a, Msg> {
        let mut r = row![
            icon(Icon::Folder, 14.0).color(muted(fg)),
            text(title.clone()).size(15),
            container(text("")).width(Fill)
        ]
        .spacing(8)
        .align_y(iced::Center);
        if real {
            let name = title.clone();
            r = r.push(
                pick_list(
                    crate::profile_form::KINDS.map(String::from).to_vec(),
                    None::<String>,
                    move |k| Msg::ProfileNewIn(name.clone(), k),
                )
                .placeholder(format!("+ {}", crate::i18n::tr("Connection")))
                .width(150),
            );
            r = r.push(crate::kit::hint(
                button(icon(Icon::Trash, 12.0).center())
                    .padding(6)
                    .style(kit::ghost)
                    .on_press(Msg::GroupDelete(title)),
                "Delete",
                None,
            ));
        }
        r.into()
    };
    let item = |name: String,
                detail: String,
                kind: String,
                default: bool,
                edit: bool|
     -> Element<'a, Msg> {
        let r = row![
            text(name.clone()).size(14),
            text(detail).size(12).color(muted(fg)),
            text(if default {
                crate::i18n::tr("default")
            } else {
                ""
            })
            .size(11)
            .color(muted(fg)),
            container(text("")).width(Fill),
            badge(&kind),
        ]
        .spacing(8)
        .align_y(iced::Center);
        if edit {
            button(r)
                .width(Fill)
                .padding([6, 8])
                .style(kit::ghost)
                .on_press(Msg::ProfileEdit(name))
                .into()
        } else {
            container(r).padding([6, 8]).width(Fill).into()
        }
    };
    // Profiles by group; the ones without a group come first.
    let mut groups: std::collections::BTreeMap<String, Vec<Element<'a, Msg>>> =
        std::collections::BTreeMap::new();
    if query.is_empty() {
        for g in &config.groups {
            groups.entry(g.clone()).or_default();
        }
    }
    for (name, p) in &config.profiles {
        let detail = p
            .host
            .clone()
            .or_else(|| p.program.clone())
            .or_else(|| p.device.clone())
            .unwrap_or_default();
        if shown(name, &detail) {
            groups
                .entry(p.group.clone().unwrap_or_default())
                .or_default()
                .push(item(
                    name.clone(),
                    detail,
                    p.kind.clone(),
                    *name == config.default_profile,
                    true,
                ));
        }
    }
    let imported: Vec<Element<'a, Msg>> = extras
        .ssh_hosts
        .iter()
        .filter(|h| shown(h, ""))
        .map(|h| item(without_suffix(h), String::new(), "ssh".into(), false, false))
        .collect();
    let mut names: Vec<String> = config.profiles.keys().cloned().collect();
    names.extend(extras.ssh_hosts.iter().cloned());
    let top = folding(
        text(crate::i18n::tr("Default profile for new tabs"))
            .size(15)
            .width(Fill),
        pick_list(
            names,
            Some(config.default_profile.clone()),
            Msg::DefaultProfile,
        )
        .width(240),
    );
    let filter = text_input(crate::i18n::tr("Filter"), &state.profile_filter)
        .on_input(Msg::ProfileFilter)
        .padding([8, 12])
        .width(Fill);
    // Everything that adds is under one button.
    let adds: Vec<Add> = crate::profile_form::KINDS
        .into_iter()
        .map(Add::Profile)
        .chain([Add::Group, Add::File])
        .chain(
            term_config::Cloud::ALL
                .into_iter()
                .map(|c| Add::Cloud(c.name())),
        )
        .collect();
    let add = pick_list(adds, None::<Add>, |add| match add {
        Add::Profile(kind) => Msg::ProfileNew(kind.to_string()),
        Add::Group => Msg::GroupAsk,
        Add::File => Msg::ImportServers,
        Add::Cloud(name) => Msg::ImportCloud(name),
    })
    .placeholder(format!("+ {}", crate::i18n::tr("Add")))
    .width(150);
    // In a narrow window the filter keeps a line of its own.
    let bar: Element<'a, Msg> = if narrow() {
        column![filter, add].spacing(8).into()
    } else {
        row![filter, add].spacing(8).align_y(iced::Center).into()
    };
    let new_group = row![
        text_input(crate::i18n::tr("New group name"), &state.group_name)
            .on_input(Msg::GroupName)
            .on_submit(Msg::GroupAdd)
            .padding([8, 12])
            .width(Fill),
        button(text(crate::i18n::tr("Add group")).size(13))
            .padding([8, 14])
            .style(kit::secondary)
            .on_press_maybe((!state.group_name.trim().is_empty()).then_some(Msg::GroupAdd)),
    ]
    .spacing(8)
    .align_y(iced::Center);
    let new_group = state.naming_group.then_some(new_group);
    let mut list = Column::new().spacing(6);
    let mut first = true;
    for (group, entries) in groups {
        if !first {
            list = list.push(container(text("")).height(8));
        }
        first = false;
        let title = if group.is_empty() {
            crate::i18n::tr("Profiles").to_string()
        } else {
            group.clone()
        };
        list = list.push(group_title(title, !group.is_empty()));
        for e in entries {
            list = list.push(container(e).padding(iced::Padding::ZERO.left(24)));
        }
    }
    if !imported.is_empty() {
        list = list.push(container(text("")).height(8));
        list = list.push(group_title(
            crate::i18n::tr("Imported from .ssh/config").into(),
            false,
        ));
        for e in imported {
            list = list.push(container(e).padding(iced::Padding::ZERO.left(24)));
        }
    }
    column![
        container(top).padding([12, 0]).width(Fill).style(kit::card),
        bar,
        new_group,
        container(list).padding([8, 0]).width(Fill).style(kit::card),
        text(crate::i18n::tr(
            "Click a profile to edit it. Hosts from your SSH config are read-only here."
        ))
        .size(12)
        .color(muted(fg)),
    ]
    .spacing(12)
    .into()
}

/// The Vault page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_vault<'a>(
    state: &'a State,
    config: &'a Config,
    vault: &VaultInfo,
    fg: Color,
) -> Element<'a, Msg> {
    let f = &state.vault;
    let secret = |label: &'static str, v: &str, on: fn(String) -> Msg| {
        text_input(crate::i18n::tr(label), v)
            .secure(true)
            .on_input(on)
            .width(260)
    };
    let mut col = Column::new().spacing(16).push(
                text(crate::i18n::tr("Passwords and key passphrases, encrypted with a passphrase of your own. Profiles refer to an entry by name, for example vault_password = \"work\"."))
                    .size(12)
                    .color(muted(fg)),
            );
    col = col
                .push(setting(
                    fg,
                    "Lock after",
                    "The vault locks itself after this much time without use.",
                    pick_list(
                        AUTOLOCK_CHOICES
                            .map(|c| crate::i18n::tr(c).to_string())
                            .to_vec(),
                        Some(shown_autolock(config.vault.autolock_minutes)),
                        |shown| {
                            // The message carries the English choice, whatever was shown.
                            let choice = AUTOLOCK_CHOICES
                                .into_iter()
                                .find(|c| crate::i18n::tr(c) == shown);
                            Msg::VaultAutolock(choice.map_or(shown, str::to_string))
                        },
                    )
                    .width(150),
                ))
                .push(setting(
                    fg,
                    "Use the system keychain",
                    "Saves the passphrase at your next unlock, so later unlocks need no typing. Anyone who can use your account can then open the vault.",
                    toggler(config.vault.use_keychain).on_toggle(Msg::VaultKeychain),
                ));
    let mut body = Column::new().spacing(12);
    match vault {
        VaultInfo::Missing => {
            body = body
                        .push(text(crate::i18n::tr("There is no vault yet. Choose a passphrase; it cannot be recovered if you forget it.")).size(13))
                        .push(secret("Passphrase", &f.first, Msg::VaultFirst))
                        .push(secret("Repeat the passphrase", &f.second, Msg::VaultSecond))
                        .push(button(text(crate::i18n::tr("Create the vault")).size(14)).style(crate::kit::primary).on_press(Msg::VaultCreate));
        }
        VaultInfo::Locked => {
            body = body
                .push(text(crate::i18n::tr("The vault is locked.")).size(13))
                .push(
                    button(text(crate::i18n::tr("Unlock")).size(14))
                        .style(crate::kit::primary)
                        .on_press(Msg::VaultUnlock),
                );
        }
        VaultInfo::Open(entries) => {
            body = body.push(
                row![
                    text(crate::i18n::tr("The vault is open."))
                        .size(13)
                        .width(Fill),
                    button(text(crate::i18n::tr("Lock")).size(13))
                        .style(kit::secondary)
                        .on_press(Msg::VaultLock),
                ]
                .align_y(iced::Center),
            );
            if entries.is_empty() {
                body = body.push(
                    text(crate::i18n::tr("No entries yet."))
                        .size(13)
                        .color(muted(fg)),
                );
            }
            for (name, kind) in entries {
                body = body.push(
                    row![
                        text(name.clone()).size(14).width(Fill),
                        text(kind.clone()).size(12).color(muted(fg)),
                        crate::kit::hint(
                            button(icon(Icon::Trash, 12.0).center())
                                .style(kit::ghost)
                                .on_press(Msg::VaultDelete(name.clone())),
                            "Delete",
                            None
                        ),
                    ]
                    .spacing(8)
                    .align_y(iced::Center),
                );
            }
            body = body
                        .push(text(crate::i18n::tr("Add an entry")).size(15))
                        .push(
                            row![
                                text_input(crate::i18n::tr("Name, e.g. work"), &f.name)
                                    .on_input(Msg::VaultName)
                                    .width(160),
                                pick_list(
                                    vec![
                                        "password".to_string(),
                                        "passphrase".into(),
                                        "note".into()
                                    ],
                                    Some(f.kind.clone()),
                                    Msg::VaultKind,
                                )
                                .width(120),
                            ]
                            .spacing(8),
                        )
                        .push(secret("The secret", &f.value, Msg::VaultValue))
                        .push(button(text(crate::i18n::tr("Add")).size(14)).style(crate::kit::primary).on_press(Msg::VaultAdd))
                        .push(text(crate::i18n::tr("Backup and move")).size(15))
                        .push(
                            text(crate::i18n::tr("Export writes a copy under its own passphrase. Import adds the entries of such a copy; entries you already have are kept."))
                                .size(12)
                                .color(muted(fg)),
                        )
                        .push(text_input(crate::i18n::tr("File, e.g. ~/vault-backup.bin"), &f.file).on_input(Msg::VaultFile).width(300))
                        .push(secret("Passphrase of the file", &f.file_pass, Msg::VaultFilePass))
                        .push(
                            row![
                                button(text(crate::i18n::tr("Export")).size(14)).style(crate::kit::primary).on_press(Msg::VaultExport),
                                button(text(crate::i18n::tr("Import")).size(14)).style(kit::secondary).on_press(Msg::VaultImport),
                            ]
                            .spacing(8),
                        );
        }
    }
    col = col.push(container(body).padding([8, 0]).width(Fill).style(kit::card));
    if let Some(i) = &f.info {
        col = col.push(text(i.as_str()).size(13).style(crate::kit::success_text));
    }
    if let Some(e) = &f.error {
        col = col.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
    }
    col.into()
}

/// The ConfigFile page.
#[allow(clippy::elidable_lifetime_names)]
pub(super) fn page_config_file<'a>(state: &'a State, fg: Color) -> Element<'a, Msg> {
    let (page, editor) = if narrow() {
        (Length::Shrink, Length::Fixed(240.0))
    } else {
        (Length::Fill, Length::Fill)
    };
    let mut col = Column::new().spacing(8).height(page).push(
                text(crate::i18n::tr("The raw settings file. Save checks it first; mistakes are shown here and nothing is overwritten."))
                    .size(12)
                    .color(muted(fg)),
            );
    col = col.push(
        text_editor(&state.raw)
            .on_action(Msg::Edit)
            .font(Font::MONOSPACE)
            .size(13)
            .padding([8, 10])
            .style(kit::editor)
            .height(editor),
    );
    if let Some(e) = &state.raw_error {
        col = col.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
    }
    let buttons = row![
        button(
            row![
                icon(Icon::Check, 13.0),
                text(crate::i18n::tr("Save and apply")).size(14)
            ]
            .spacing(8)
            .align_y(iced::Center)
        )
        .style(crate::kit::primary)
        .on_press(Msg::SaveRaw),
        button(text(crate::i18n::tr("Reload from disk")).size(14))
            .on_press(Msg::ReloadRaw)
            .style(kit::secondary),
        button(text(crate::i18n::tr("Show defaults")).size(14))
            .on_press(Msg::ShowDefaults)
            .style(kit::secondary),
        button(text(crate::i18n::tr("Show config file")).size(14))
            .on_press(Msg::RevealConfig)
            .style(kit::secondary),
    ]
    .spacing(8);
    col.push(buttons.wrap()).into()
}

/// What the button that adds offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Add {
    Profile(&'static str),
    Group,
    File,
    Cloud(&'static str),
}

impl std::fmt::Display for Add {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let tr = crate::i18n::tr;
        match self {
            Add::Profile(kind) => write!(f, "{kind}"),
            Add::Group => f.write_str(tr("Group")),
            Add::File => f.write_str(tr("Import from a file...")),
            Add::Cloud(name) => write!(f, "{}: {name}", tr("From a cloud")),
        }
    }
}
