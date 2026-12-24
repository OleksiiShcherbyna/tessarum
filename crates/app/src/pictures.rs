//! Every page and every box over the window as a picture, to look through by eye: a layout that
//! wraps, overlaps or hides under something else is not something a test of values finds.
//!
//! `GALLERY_OUT=/tmp/pages cargo test -p tessarum pictures_of_every_page -- --ignored`
//! writes them; `PICTURE_LANG=ru` (or `uk`) draws the other languages, whose words are longer.

use std::borrow::Cow;

use super::*;

/// The state of the window a picture is taken of.
type Scene = (&'static str, fn(&mut App, PaneId));

fn shoot(app: &App, path: &std::path::Path) {
    let font = include_bytes!("../assets/fonts/SourceSans3-Variable.ttf").as_slice();
    let symbols = include_bytes!("../assets/fonts/SymbolsNerdFontMono-Regular.ttf").as_slice();
    let settings = iced::Settings {
        fonts: vec![Cow::Borrowed(font), Cow::Borrowed(symbols)],
        default_font: Font::with_name("Source Sans 3"),
        ..iced::Settings::default()
    };
    let mut ui = iced_test::Simulator::with_size(settings, app.window, app.view());
    let shot = ui.snapshot(&app.theme()).expect("draw");
    assert!(shot.matches_image(path).expect("write"));
    let written = path.with_file_name(format!(
        "{}-tiny-skia.png",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("page")
    ));
    let _ = std::fs::rename(written, path.with_extension("png"));
}

/// Runs the animations to their end.
fn settle(app: &mut App) {
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(10));
        let _ = app.update(Msg::Frame(std::time::Instant::now()));
    }
}

/// An SSH server with long names, so that a pane has the strip of buttons above it.
fn fresh(size: Size) -> (App, PaneId) {
    let (mut app, _) = App::boot();
    app.paths = None;
    // Not the settings of whoever runs this.
    app.settings.config = term_config::Config::default();
    app.window = size;
    app.welcome = None;
    app.problems.clear();
    app.notice = None;
    app.settings.config.profiles.insert(
        "production database replica in Frankfurt".into(),
        term_config::Profile {
            kind: "ssh".into(),
            host: Some("db-replica-01.internal.example.com".into()),
            user: Some("deploy".into()),
            group: Some("Devops".into()),
            production: Some(true),
            ..term_config::Profile::default()
        },
    );
    for (name, command) in [
        ("Disk space", "df -h"),
        ("Load", "uptime"),
        ("Who is here", "who"),
        ("System", "uname -a"),
        ("Addresses", "ip -br a"),
        ("Ports", "ss -tulpn"),
        ("Kernel log", "dmesg | tail -20"),
        ("Containers", "docker ps"),
        ("Git history", "git log --oneline -10"),
        ("Memory", "free -h"),
        ("Processes", "ps aux | head -15"),
        ("Release", "cat /etc/os-release"),
        ("Failed services", "systemctl --failed"),
        ("Biggest folders", "du -sh * | sort -h | tail -10"),
        ("Find in logs", "grep -rn \"error\" $LOG_DIR # last day"),
        (
            "A command with a very long name indeed",
            "journalctl -p err -n 30 --no-pager | grep -v noise",
        ),
    ] {
        app.settings
            .config
            .quick_commands
            .push(term_config::QuickCommand {
                name: name.into(),
                command: command.into(),
                enter: true,
                group: String::new(),
            });
    }
    let pane = app.workspace.active_pane().expect("a pane");
    if let Some(p) = app.panes.get_mut(&pane) {
        p.kind = "ssh".into();
        p.profile = "production database replica in Frankfurt".into();
        p.label = Some("deploy@db-replica-01.internal.example.com".into());
    }
    // PICTURE_THEME=light draws the light look.
    if std::env::var("PICTURE_THEME").as_deref() == Ok("light") {
        app.settings.config.appearance.theme_mode = "light".into();
        let scheme = app.settings.scheme_for("shell").clone();
        if let Some(p) = app.panes.get_mut(&pane) {
            let _ = p.session.set_palette(palette_of(&scheme, 1.0));
        }
        app.refresh(pane);
    }
    (app, pane)
}

fn scenes() -> Vec<Scene> {
    vec![
        ("window", |_, _| {}),
        ("sidebar", |app, _| app.sidebar_pinned = true),
        ("commands-menu", |app, pane| app.quick_menu = Some(pane)),
        ("commands-edit", |app, _| {
            app.open_settings();
            if let Some(page) = app.settings_page.as_mut() {
                page.section = settings_ui::Section::QuickCommands;
                page.qc_open = "docker".into();
            }
        }),
        ("commands-docker", |app, pane| {
            app.quick_menu = Some(pane);
            let _ = app.update(Msg::QuickGroup("docker".into()));
        }),
        ("chat", |app, _| {
            use crate::chat::{Backend, Msg, Turn};
            app.chat
                .offer(vec![Backend::Claude, Backend::Anthropic], None);
            app.chat.open = true;
            let _ = app.chat.update(Msg::Model(crate::models::Model::new(
                "claude-sonnet-5-6",
                "Sonnet 5.6",
            )));
            app.chat.turns = vec![
                Turn {
                    mine: true,
                    attached: String::new(),
                    text: "How do I see which process holds port 80?".into(),
                    failed: false,
                },
                Turn {
                    mine: false,
                    attached: String::new(),
                    text: "Ask the system who listens there:\n\n```bash\nsudo ss -ltnp 'sport = :80'\n```\n\nThe last column names the program and its **PID**.".into(),
                    failed: false,
                },
            ];
        }),
        ("profile-menu", |app, _| {
            let _ = app.update(Msg::ProfileMenu);
        }),
        ("tab-menu", |app, _| app.tab_menu = Some(0)),
        ("palette", |app, _| {
            app.palette = Some(CommandPalette {
                query: String::new(),
                selected: 0,
                items: app.palette_items(),
            });
        }),
        ("search", |app, pane| {
            app.search = Some(Search {
                query: "error".into(),
                case_sensitive: false,
                whole_word: false,
                regex: false,
                error: None,
                pane,
                matches: Vec::new(),
                current: None,
            });
        }),
        ("rename", |app, _| {
            app.rename = Some(Rename {
                index: 0,
                text: "shop".into(),
            });
        }),
        ("paste-dialog", |app, pane| {
            app.pending_paste = Some(PendingPaste {
                pane,
                text: "cd /var/www\nrm -rf cache\nsystemctl restart nginx\n".into(),
                warnings: vec![Warning::MultipleLines],
            });
        }),
        ("close-dialog", |app, _| {
            app.pending_close = Some(Closing::Tabs(vec![app.workspace.tabs()[0].id]));
        }),
        ("danger-dialog", |app, pane| {
            app.danger = Some(Danger {
                pane,
                bytes: b"\r".to_vec(),
                server: "production database replica in Frankfurt".into(),
                command: "sudo systemctl stop postgresql && sudo rm -rf /var/lib/postgresql".into(),
                kube: false,
            });
        }),
        ("blanks", |app, pane| {
            app.quick_form = Some(QuickForm {
                pane,
                title: "Container logs".into(),
                command: "docker logs --tail {?lines} {?container}".into(),
                enter: true,
                names: vec!["lines".into(), "container".into()],
                values: vec!["50".into(), String::new()],
            });
        }),
        ("find-all", |app, pane| {
            app.everywhere = Some(find_all::Everywhere {
                query: "error".into(),
                more: false,
                hits: ["error: disk is full", "nginx: [error] 2026/12/22 connect() failed (111: Connection refused) while connecting to upstream, client: 10.0.0.1, server: example.com"]
                    .into_iter()
                    .map(|t| find_all::Hit { pane, line: 0, tab: "production database".into(), text: t.into() })
                    .collect(),
            });
        }),
        ("server-agent", |app, pane| {
            app.server_agent = Some(server_agent::Run {
                pane,
                task: "find out why the site does not open".into(),
                words: String::new(),
                steps: vec![server_agent::Step {
                    command: "systemctl is-active nginx".into(),
                    outcome: server_agent::Outcome::Printed("inactive\n[exit 3]\n".into()),
                }],
                state: server_agent::State::Proposed {
                    say: "Nginx is not running. Starting it should bring the site back.".into(),
                    command: "sudo -n systemctl restart nginx && systemctl is-active nginx".into(),
                },
                waiting: 1,
            });
        }),
        ("welcome", |app, _| app.welcome = Some(String::new())),
        ("unlock", |app, _| {
            app.unlock = Some(Unlock {
                pass: zeroize::Zeroizing::new(String::new()),
                error: None,
                then: None,
            });
        }),
        ("notice", |app, _| {
            app.notice = Some(
                "Cannot open the connection: the server did not answer in time. Check that the \
                 address and the port are right and that nothing in between blocks them."
                    .into(),
            );
        }),
        ("ai-answer", |app, pane| {
            app.ai_answer = Some(crate::answer::Card {
                ticket: 0,
                pane,
                title: None,
                fix: true,
                body: Some(Ok(
                    "# Why it fails\nThe disk is **full**.\n\n```bash\ndf -h\n```".into(),
                )),
                context: String::new(),
            });
        }),
        ("sftp", |app, pane| {
            app.sftp.insert(pane, sftp_panel::Panel::connecting());
        }),
        ("sftp-files", |app, pane| {
            let mut panel = sftp_panel::Panel::connecting();
            panel.status = sftp_panel::Status::Ready;
            panel.path = "/etc/nginx".into();
            let item = |name: &str, is_dir: bool| term_sftp::Entry {
                name: name.into(),
                is_dir,
                is_symlink: false,
                size: 2_480,
                modified: Some(1_797_000_000),
                mode: Some(if is_dir { 0o755 } else { 0o644 }),
            };
            panel.entries = vec![
                item("conf.d", true),
                item("sites-enabled", true),
                item("mime.types", false),
                item("nginx.conf", false),
            ];
            panel.change = Some(sftp_panel::Change {
                name: "nginx.conf".into(),
                field: sftp_panel::Field::Mode,
                value: "644".into(),
            });
            app.sftp.insert(pane, panel);
        }),
        ("runbook", |app, _| {
            app.runbooks.open = true;
            let mut doc = crate::runbook::Doc::new(
                "web-server.md".into(),
                "# Check a web server\n\nEach command has its own button.\n\n```bash\nsystemctl is-active {?service}\ndf -h\n```\n",
            );
            doc.values[0] = "nginx".into();
            doc.done.insert(2);
            app.runbooks.current = Some(doc);
        }),
        ("player", |app, pane| {
            let cast = term_core::Cast::parse(
                "{\"version\":2,\"width\":80,\"height\":24}\n[1.0,\"o\",\"$ uptime\\r\\n\"]\n[95.0,\"o\",\"up 3 days\\r\\n\"]\n",
                100.0,
            )
            .unwrap_or_default();
            let replay =
                std::sync::Arc::new(term_core::Replay::new(std::sync::Arc::new(cast), 0.0));
            replay.toggle();
            replay.seek(40.0);
            app.players.insert(pane, crate::replay::Player::new(replay));
        }),
        ("library", |app, _| {
            app.library = Some(crate::replay::Library {
                files: vec![
                    crate::replay::File {
                        path: "web-1798027500.cast".into(),
                        name: "web-01".into(),
                        about: "2026-12-23 12:05 UTC, 48 KB".into(),
                    },
                    crate::replay::File {
                        path: "db.cast".into(),
                        name: "db-replica".into(),
                        about: "2026-12-22 09:40 UTC, 312 KB".into(),
                    },
                ],
                ..Default::default()
            });
        }),
        ("agent-tab", |app, pane| {
            app.agent_facts.insert(pane, "feature/login  :3000".into());
        }),
        ("runbook-list", |app, _| {
            app.runbooks.open = true;
            app.runbooks.files = vec!["deploy.md".into(), "web-server.md".into()];
            app.runbooks.removing = Some("deploy.md".into());
        }),
        ("changes", |app, _| {
            app.changes.open = true;
            app.changes.top = Some("/project".into());
            app.changes.files = crate::changes::parse(
                "diff --git a/src/login.rs b/src/login.rs\n@@ -10,3 +10,4 @@ fn login()\n     let user = find(name)?;\n-    check(user);\n+    check(&user)?;\n+    audit(&user);\ndiff --git a/README.md b/README.md\nnew file mode 100644\n@@ -0,0 +1 @@\n+# Project\n",
            );
            app.changes.unfolded.insert("src/login.rs".into());
        }),
        ("command-blocks", |app, pane| {
            let mark = |m: &str| format!("\x1b]133;{m}\x07");
            let run = |command: &str, out: &str, code: i32| {
                format!(
                    "{}\x1b[32mdeploy@web-01\x1b[0m:~$ {}{command}\n{}{out}\n{}",
                    mark("A"),
                    mark("B"),
                    mark("C"),
                    mark(&format!("D;{code}"))
                )
            };
            let script = run("systemctl is-active nginx", "active", 0)
                + &run(
                    "df -h /",
                    "Filesystem      Size  Used Avail Use% Mounted on\n/dev/vda1        80G   61G   16G  80% /",
                    0,
                )
                + &run(
                    "cat /etc/nginx/missing.conf",
                    "cat: /etc/nginx/missing.conf: No such file or directory",
                    1,
                )
                + "\x1b[4:3m\x1b[58;2;255;90;90mwavy\x1b[0m \x1b[4:2mdouble\x1b[0m \x1b[4:4mdotted\x1b[0m \x1b[4:5mdashed\x1b[0m \x1b[4mplain\x1b[0m\n";
            crate::app::tests::show(app, pane, (100, 20), &script);
            app.refresh(pane);
        }),
        ("command-plugins", |app, pane| {
            app.settings.config.features.command_marks = true;
            app.settings.config.features.command_header = true;
            app.settings.config.command_marks.successful = true;
            let mut script = String::new();
            for (command, output, code) in [
                ("df -h /", "/dev/vda1  80G  61G  16G  80% /", 0),
                ("cat /etc/missing.conf", "cat: No such file or directory", 1),
            ] {
                script.push_str(&format!(
                    "\x1b]133;A\x07$ \x1b]133;B\x07{command}\n\x1b]133;C\x07{output}\n\x1b]133;D;{code}\x07"
                ));
            }
            crate::app::tests::show(app, pane, (80, 20), &script);
            app.refresh(pane);
        }),
        ("command-header", |app, pane| {
            app.settings.config.features.command_header = true;
            let mut script = String::from(
                "\x1b]133;A\x07$ \x1b]133;B\x07journalctl -u nginx -n 200 --no-pager\n\x1b]133;C\x07",
            );
            for i in 0..60 {
                script.push_str(&format!("web-01 nginx[812]: request {i} served\n"));
            }
            crate::app::tests::show(app, pane, (80, 20), &script);
            let _ = app.panes[&pane].session.scroll_to_line(-20);
            app.refresh(pane);
        }),
        ("ports", |app, pane| {
            app.ports.insert(pane, ports_panel::Panel::default());
        }),
    ]
}

#[test]
#[ignore = "writes files; run by hand"]
fn pictures_of_every_page() {
    let Some(out) = std::env::var_os("GALLERY_OUT") else {
        return;
    };
    let out = std::path::PathBuf::from(out);
    let lang = match std::env::var("PICTURE_LANG").as_deref() {
        Ok("ru") => crate::i18n::Lang::Ru,
        Ok("uk") => crate::i18n::Lang::Uk,
        _ => crate::i18n::Lang::En,
    };
    for (name, size) in [
        ("wide", Size::new(1280.0, 800.0)),
        ("small", Size::new(640.0, 420.0)),
    ] {
        for (scene, set) in scenes() {
            let (mut app, pane) = fresh(size);
            crate::i18n::set(lang);
            set(&mut app, pane);
            settle(&mut app);
            shoot(&app, &out.join(format!("{name}-{scene}")));
        }
        for (_, sections) in settings_ui::Section::GROUPS {
            for section in sections {
                let (mut app, _) = fresh(size);
                crate::i18n::set(lang);
                app.open_settings();
                if let Some(page) = app.settings_page.as_mut() {
                    page.section = *section;
                }
                settle(&mut app);
                shoot(&app, &out.join(format!("{name}-settings-{section:?}")));
            }
        }
    }
}

/// What the window says to a press: on the commands menu's own lines, and anywhere else.
#[test]
fn a_press_outside_the_commands_menu_closes_it() {
    let (mut app, pane) = fresh(Size::new(1280.0, 800.0));
    crate::i18n::set(crate::i18n::Lang::En);
    app.quick_menu = Some(pane);
    settle(&mut app);
    let pressed = |app: &App, at: Point| {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
        ui.point_at(at);
        let _ = ui.simulate(iced_test::simulator::click());
        ui.into_messages().collect::<Vec<_>>()
    };
    // The terminal, the tab bar and the bar of the pane: all outside the menu.
    for at in [(100.0, 500.0), (500.0, 15.0), (200.0, 45.0)] {
        let said = pressed(&app, Point::new(at.0, at.1));
        assert!(
            said.iter().any(|m| matches!(m, Msg::QuickClose)),
            "{at:?}: {said:?}"
        );
    }
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
    ui.click("Docker").expect("the category");
    let said: Vec<Msg> = ui.into_messages().collect();
    assert!(
        matches!(said.as_slice(), [Msg::QuickGroup(id)] if id == "docker"),
        "{said:?}"
    );
}

/// Writes demonstration text into a pane's picture, after the window has settled. A line that
/// starts with `$ ` is a prompt and its command.
fn write_in(app: &mut App, pane: PaneId, lines: &[&str]) {
    let rgb = |r, g, b| term_core::Rgb { r, g, b };
    let (plain, green, blue) = (rgb(205, 214, 228), rgb(126, 211, 140), rgb(98, 172, 255));
    let Some(p) = app.panes.get_mut(&pane) else {
        return;
    };
    let snap = &mut p.snapshot;
    let mut cell = term_core::Cell {
        ch: ' ',
        fg: plain,
        bg: snap.background,
        attrs: term_core::Attrs::default(),
    };
    snap.cells = vec![cell; snap.cols * snap.rows];
    let prompt = "deploy@web-01:~$ ";
    for (row, line) in lines.iter().take(snap.rows).enumerate() {
        let command = line.strip_prefix("$ ");
        let text = command.map_or_else(|| (*line).to_string(), |c| format!("{prompt}{c}"));
        for (col, ch) in text.chars().take(snap.cols).enumerate() {
            cell.ch = ch;
            cell.fg = match command {
                Some(_) if col < prompt.find(':').unwrap_or(0) => green,
                Some(_) if col < prompt.len() - 2 => blue,
                _ => plain,
            };
            snap.cells[row * snap.cols + col] = cell;
        }
    }
    if let Some(cursor) = snap.cursor.as_mut() {
        cursor.row = lines.len().saturating_sub(1).min(snap.rows - 1);
        cursor.col = (lines.last().map_or(0, |l| l.len()) + prompt.len() - 2).min(snap.cols - 1);
    }
}

/// The pictures of the README that show one window: run by hand, with a HOME that holds
/// nothing of yours, so that no server of your own gets into them.
#[test]
#[ignore = "writes files; run by hand"]
fn pictures_for_the_readme() {
    let Some(out) = std::env::var_os("README_OUT") else {
        return;
    };
    let out = std::path::PathBuf::from(out);
    let terminal = [
        "$ systemctl is-active nginx",
        "active",
        "$ df -h /",
        "Filesystem      Size  Used Avail Use% Mounted on",
        "/dev/vda1        80G   61G   16G  80% /",
        "$ ",
    ];
    let wanted = ["chat", "commands-menu", "sftp-files", "settings"];
    for (scene, set) in scenes() {
        if !wanted.contains(&scene) {
            continue;
        }
        let (mut app, pane) = fresh(Size::new(1280.0, 800.0));
        crate::i18n::set(crate::i18n::Lang::En);
        set(&mut app, pane);
        settle(&mut app);
        write_in(&mut app, pane, &terminal);
        shoot(&app, &out.join(scene));
    }
    let (mut app, _) = fresh(Size::new(1000.0, 640.0));
    crate::i18n::set(crate::i18n::Lang::En);
    app.open_settings();
    if let Some(page) = app.settings_page.as_mut() {
        page.section = settings_ui::Section::ColorScheme;
    }
    settle(&mut app);
    shoot(&app, &out.join("color-schemes"));
}

/// A command that failed and then a long one still being read, as the shell marks them.
fn marked_script(long: &str) -> String {
    let mut script = String::from(
        "\x1b]133;A\x07$ \x1b]133;B\x07cat /etc/missing.conf\n\x1b]133;C\x07\
         cat: /etc/missing.conf: No such file or directory\n\x1b]133;D;1\x07",
    );
    script.push_str(&format!(
        "\x1b]133;A\x07$ \x1b]133;B\x07{long}\n\x1b]133;C\x07"
    ));
    for i in 0..60 {
        script.push_str(&format!("line {i} of the output\n"));
    }
    script.push_str("\x1b]133;D;0\x07");
    script
}

/// Presses everywhere down the right edge of the window and tells what was asked for.
fn pressed_down_the_right_edge(app: &App) -> Vec<Msg> {
    let mut said = Vec::new();
    for y in (40..app.window.height as u32).step_by(6) {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
        ui.point_at(Point::new(app.window.width - 6.0, y as f32));
        let _ = ui.simulate(iced_test::simulator::click());
        said.extend(
            ui.into_messages()
                .filter(|m| matches!(m, Msg::CopyBlock(..))),
        );
    }
    said
}

fn scrolled_to(app: &mut App, pane: PaneId, line: i32) {
    app.panes[&pane]
        .session
        .scroll_to_line(line)
        .expect("scroll");
    app.refresh(pane);
}

#[test]
fn the_command_plugins_show_nothing_until_switched_on_and_then_answer_presses() {
    let (mut app, pane) = fresh(Size::new(900.0, 500.0));
    crate::i18n::set(crate::i18n::Lang::En);
    crate::app::tests::show(&mut app, pane, (100, 20), &marked_script("seq 1 60"));
    app.refresh(pane);
    let header = "↑ seq 1 60";
    let has_header = |app: &App| {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
        ui.click(header).is_ok()
    };
    // Back where the failed command's line is in view.
    let top = app.panes[&pane].session.command_blocks().expect("blocks")[0].prompt;
    scrolled_to(&mut app, pane, top);
    assert!(
        pressed_down_the_right_edge(&app).is_empty(),
        "marks are off"
    );

    app.settings.config.features.command_marks = true;
    app.settings.config.features.command_header = true;
    let said = pressed_down_the_right_edge(&app);
    assert!(
        !said.is_empty() && said.iter().all(|m| matches!(m, Msg::CopyBlock(_, 0))),
        "only the failed command has a dot: {said:?}"
    );

    // The marks lie over the terminal; beside a dot the terminal still takes the pointer, so
    // that its text can be selected there.
    let reached = |app: &App| {
        (50..200u32).step_by(8).all(|y| {
            let mut ui =
                iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
            ui.point_at(Point::new(app.window.width - 100.0, y as f32));
            let _ = ui.simulate(iced_test::simulator::click());
            ui.into_messages().any(|m| matches!(m, Msg::Term(..)))
        })
    };
    assert!(reached(&app), "text under the marks cannot be selected");

    // Deep in the long output its command is named, and a press goes there.
    scrolled_to(&mut app, pane, -20);
    assert!(app.panes[&pane].snapshot.display_offset > 0);
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
    ui.click(header).expect("the name of the command");
    let said: Vec<Msg> = ui.into_messages().collect();
    assert!(
        said.iter().any(|m| matches!(m, Msg::JumpToCommand(_, 1))),
        "{said:?}"
    );
    app.settings.config.features.command_header = false;
    assert!(!has_header(&app));
    app.settings.config.features.command_header = true;

    // At the bottom, where one works, nothing covers the screen.
    let _ = app.panes[&pane].session.scroll_to_bottom();
    app.refresh(pane);
    assert!(!has_header(&app));
}

#[test]
fn a_session_on_a_server_is_never_named_over_the_screen() {
    let (mut app, pane) = fresh(Size::new(900.0, 500.0));
    crate::i18n::set(crate::i18n::Lang::En);
    app.settings.config.features.command_header = true;
    crate::app::tests::show(
        &mut app,
        pane,
        (100, 20),
        &marked_script("ssh quix@10.0.0.1"),
    );
    app.refresh(pane);
    scrolled_to(&mut app, pane, -20);
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
    assert!(ui.click("↑ ssh quix@10.0.0.1").is_err());
}
