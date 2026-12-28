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
    // PICTURE_THEME=light draws the light look, PICTURE_SCHEME=slate a scheme by name.
    let named = std::env::var("PICTURE_SCHEME").ok();
    let light = std::env::var("PICTURE_THEME").as_deref() == Ok("light");
    if light || named.is_some() {
        app.settings.config.appearance.theme_mode = if light { "light" } else { "dark" }.into();
        if let Some(name) = named {
            app.settings.config.appearance.scheme = name;
        }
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
                keys: app.shortcut_labels(),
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
        ("server-tip", |app, pane| app.tip = Some(pane)),
        ("group-run", |app, pane| {
            let transport = app.panes[&pane].session.transport();
            let said = |name: &str| (name.to_string(), transport.clone());
            app.group_run = Some(group_run::GroupRun {
                servers: ["web-1", "web-2", "web-3"].map(said).into(),
                command: "systemctl restart nginx".into(),
                warned: Some("systemctl restart nginx".into()),
                running: None,
                answers: group_run::grouped(vec![
                    ("web-1".into(), "nginx/1.24.0\n[exit 0]".into()),
                    ("web-2".into(), "nginx/1.18.0\n[exit 0]".into()),
                    ("web-3".into(), "nginx/1.24.0\n[exit 0]".into()),
                ]),
            });
        }),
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
            panel.local = sample_local(&item);
            app.sftp.insert(pane, panel);
        }),
        ("containers", |app, _| {
            let rows = term_config::browse::parse(
                term_config::browse::Kind::Docker,
                "web\tnginx:1.27\trunning\tUp 2 hours\ndb\tpostgres:17\trunning\tUp 2 hours (healthy)\nworker\tapp:latest\texited\tExited (1) 3 minutes ago\n",
            );
            app.fake_browser(rows, false);
        }),
        ("containers-missing", |app, _| {
            app.fake_browser(Vec::new(), false);
            if let Some(b) = app.browser.as_mut() {
                b.kind = term_config::browse::Kind::Kubernetes;
                b.rows = Some(Err(crate::i18n::trf(
                    "“{}” is not installed here",
                    &["kubectl"],
                )));
            }
        }),
        ("containers-deployments", |app, _| {
            use term_config::browse::{Kind, parse};
            app.fake_browser(
                parse(
                    Kind::Deployments,
                    "default  web  2/2  2  2  29d\nshop  api  1/3  3  1  4d\nshop  old  0/0  0  0  90d\n",
                ),
                false,
            );
            if let Some(b) = app.browser.as_mut() {
                b.kind = Kind::Deployments;
            }
        }),
        ("containers-ask", |app, _| {
            let rows = term_config::browse::parse(
                term_config::browse::Kind::Docker,
                "web\tnginx:1.27\trunning\tUp 2 hours\n",
            );
            app.fake_browser(rows, true);
        }),
        ("containers-detail", |app, _| {
            let rows = term_config::browse::parse(
                term_config::browse::Kind::Docker,
                "web\tnginx:1.27\trunning\tUp 2 hours (healthy)\t0.0.0.0:8080->80/tcp\n",
            );
            app.fake_browser(rows, false);
            app.fake_detail(term_config::browse::View::Overview, "");
        }),
        ("rail", |app, _| {
            sample_groups(app);
            app.sidebar_pinned = true;
            app.settings.config.window.server_icons = true;
        }),
        ("rail-open", |app, _| {
            app.settings
                .config
                .favorites
                .extend(app.settings.config.profiles.keys().next().cloned());
            sample_groups(app);
            app.sidebar_pinned = true;
            app.settings.config.window.server_icons = true;
            // The fourth button down, pressed: its list stands beside it.
            app.rail_open = Some(3);
            app.rail_at = 223.0;
        }),
        ("docked", |app, _| {
            sample_groups(app);
            app.sidebar_pinned = true;
        }),
        ("narrow-pane-more", |app, pane| {
            let _ = app.command(pane, term_ui::Command::SplitColumns);
            let _ = app.command(pane, term_ui::Command::SplitColumns);
            app.pane_more = Some(pane);
        }),
        ("why", |app, _| {
            app.insight =
                term_config::diagnose::diagnose("Authentication failed. (web.example.com:22)")
                    .map(insight::Insight::Why);
        }),
        ("report", |app, _| {
            app.open_report();
        }),
        ("sftp-conflict", |app, pane| {
            let mut panel = sftp_panel::Panel::connecting();
            panel.status = sftp_panel::Status::Ready;
            panel.path = "/etc/nginx".into();
            panel.conflict = Some(sftp_panel::Conflict {
                paths: vec!["/Users/me/nginx.conf".into()],
                taken: vec!["nginx.conf".into()],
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
        ("ports", |app, pane| {
            app.ports.insert(pane, ports_panel::Panel::default());
        }),
    ]
}

/// Servers in categories of the person's own, and one favorite.
fn sample_groups(app: &mut App) {
    for (name, group) in [
        ("api-01", "Production"),
        ("worker-01", "Production"),
        ("staging-01", "Staging"),
        ("gateway", "Home lab"),
    ] {
        app.settings.config.profiles.insert(
            name.into(),
            term_config::Profile {
                kind: "ssh".into(),
                host: Some(format!("{name}.example.com")),
                user: Some("deploy".into()),
                group: Some(group.into()),
                production: Some(group == "Production"),
                ..Default::default()
            },
        );
    }
    app.settings.config.favorites = vec!["gateway".into()];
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
        ("ultrawide", Size::new(2560.0, 1080.0)),
    ] {
        // PICTURE_SIZE=wide draws that size alone.
        if std::env::var("PICTURE_SIZE").is_ok_and(|only| only != name) {
            continue;
        }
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

/// The strip's list stands against the strip, level with what was pressed.
#[test]
fn the_list_of_a_category_stands_beside_the_strip() {
    let (mut app, _) = fresh(Size::new(1280.0, 800.0));
    crate::i18n::set(crate::i18n::Lang::En);
    sample_groups(&mut app);
    app.sidebar_pinned = true;
    app.settings.config.window.server_icons = true;
    app.rail_open = Some(3);
    app.rail_at = 223.0;
    settle(&mut app);
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
    let row = ui
        .find("api-01")
        .expect("a server of the category")
        .bounds();
    // The strip is 80 wide; the list's padding and the row's sign come before the name.
    assert!((80.0..170.0).contains(&row.x), "{row:?}");
    assert!((200.0..320.0).contains(&row.y), "{row:?}");
}

/// Presses what reads `what` and gives the window what it said to that.
fn click(app: &mut App, what: &str) {
    let messages: Vec<Msg> = {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
        ui.click(what)
            .unwrap_or_else(|e| panic!("{what} is not there to press: {e:?}"));
        ui.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
}

/// The strip by hand: a category opens, another takes its place at one press, and a place
/// under them closes the list.
#[test]
fn the_strip_answers_presses() {
    let (mut app, _) = fresh(Size::new(1280.0, 800.0));
    crate::i18n::set(crate::i18n::Lang::En);
    sample_groups(&mut app);
    app.sidebar_pinned = true;
    app.settings.config.window.server_icons = true;
    settle(&mut app);
    click(&mut app, "Production");
    let first = app.rail_open.expect("the category opened");
    click(&mut app, "Staging");
    let second = app.rail_open.expect("the other took its place");
    assert_ne!(first, second);
    click(&mut app, "Staging");
    assert_eq!(app.rail_open, None, "pressed again, it closes");
    click(&mut app, "Production");
    click(&mut app, "Docker");
    assert_eq!(app.rail_open, None, "the list goes when a place is opened");
    assert!(app.browser.is_some(), "and the place opens");
}

/// Where `kubectl` is not, the window says why one may be looking at the wrong computer, and
/// leads to adding the server.
#[test]
fn a_missing_program_leads_to_adding_the_server() {
    let (mut app, _) = fresh(Size::new(1280.0, 800.0));
    crate::i18n::set(crate::i18n::Lang::En);
    app.fake_browser(Vec::new(), false);
    if let Some(b) = app.browser.as_mut() {
        b.rows = Some(Err(crate::i18n::trf(
            "“{}” is not installed here",
            &["docker"],
        )));
    }
    settle(&mut app);
    click(&mut app, "Add a server");
    assert!(app.browser.is_none());
    let _ = app.update(Msg::SidebarNew);
    assert!(app.settings_page.is_some(), "the form of a new server");
}

/// The three dots of the narrowest pane lead to what the line has no room for.
#[test]
fn the_dots_of_a_narrow_pane_open_what_did_not_fit() {
    let (mut app, pane) = fresh(Size::new(640.0, 420.0));
    crate::i18n::set(crate::i18n::Lang::En);
    let _ = app.command(pane, term_ui::Command::SplitColumns);
    let _ = app.command(pane, term_ui::Command::SplitColumns);
    app.pane_more = Some(pane);
    settle(&mut app);
    click(&mut app, "Commands");
    assert_eq!(app.pane_more, None);
    assert_eq!(app.quick_menu, Some(pane));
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
    let logs = [
        "$ journalctl -u nginx -n 3",
        "systemd[1]: Starting nginx...",
        "nginx[812]: configuration file test is successful",
        "systemd[1]: Started nginx.",
        "$ ",
    ];
    for (name, scene) in [
        ("chat", "chat"),
        ("commands", "commands-menu"),
        ("files", "sftp-files"),
        ("server-list", "docked"),
        ("server-strip", "rail-open"),
        ("containers", "containers-detail"),
        ("explain", "why"),
        ("window", "docked"),
        ("ai-answer", "ai-answer"),
    ] {
        let set = scenes()
            .into_iter()
            .find_map(|(n, set)| (n == scene).then_some(set))
            .expect("the scene");
        let (mut app, pane) = fresh(Size::new(1280.0, 800.0));
        crate::i18n::set(crate::i18n::Lang::En);
        set(&mut app, pane);
        let split = name == "window";
        if split {
            let _ = app.command(pane, term_ui::Command::SplitColumns);
        }
        app.tip = None;
        settle(&mut app);
        let panes: Vec<PaneId> = app.panes.keys().copied().collect();
        for other in panes {
            write_in(
                &mut app,
                other,
                if other == pane { &terminal } else { &logs },
            );
        }
        shoot(&app, &out.join(name));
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

/// Files of "this computer" for the picture, so that no real folder is shown.
fn sample_local(item: &dyn Fn(&str, bool) -> term_sftp::Entry) -> sftp_panel::Local {
    sftp_panel::Local {
        path: "/Users/me/site".into(),
        entries: vec![item("dist", true), item("nginx.conf", false)],
        error: None,
    }
}
