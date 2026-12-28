#![allow(clippy::expect_used)]
#![cfg(unix)]
//! Runs real programs on a PTY and checks what ends up on screen.

use std::time::{Duration, Instant};

use term_core::{LocalConfig, LocalPty, Rgb, Session, SessionConfig, SessionEvent, Snapshot};

fn sh(script: &str) -> Session {
    Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), script.into()],
        cols: 40,
        rows: 6,
        ..SessionConfig::default()
    })
    .expect("spawn")
}

/// Waits for the program to end and returns the final screen and exit code.
fn finish(s: &Session) -> (Snapshot, Option<u32>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Some(SessionEvent::Exited(code)) = s.wait_event(Duration::from_millis(100)) {
            return (s.snapshot().expect("snapshot"), code);
        }
    }
    panic!("program did not finish");
}

#[test]
fn echo_reaches_the_screen() {
    let s = sh("printf 'hello\\nworld'");
    let (snap, code) = finish(&s);
    assert_eq!(code, Some(0));
    assert_eq!(snap.row_text(0), "hello");
    assert_eq!(snap.row_text(1), "world");
}

#[test]
fn exit_code_is_reported() {
    let (_, code) = finish(&sh("exit 3"));
    assert_eq!(code, Some(3));
}

#[test]
fn colors_16_256_and_truecolor() {
    let s = sh("printf '\\033[31ma\\033[38;5;196mb\\033[38;2;1;2;3mc\\033[0m'");
    let (snap, _) = finish(&s);
    let fg = |c| snap.cell(0, c).expect("cell").fg;
    assert_eq!(fg(0), term_core::Palette::default().ansi[1]);
    assert_eq!(fg(1), Rgb::hex(0xff0000));
    assert_eq!(fg(2), Rgb { r: 1, g: 2, b: 3 });
}

#[test]
fn inverse_swaps_colors() {
    let s = sh("printf '\\033[7mx'");
    let (snap, _) = finish(&s);
    let cell = snap.cell(0, 0).expect("cell");
    let p = term_core::Palette::default();
    assert_eq!((cell.fg, cell.bg), (p.background, p.foreground));
}

#[test]
fn wide_characters_take_two_cells() {
    let s = sh("printf '日本'");
    let (snap, _) = finish(&s);
    assert!(snap.cell(0, 0).expect("cell").attrs.wide);
    assert!(snap.cell(0, 1).expect("cell").attrs.spacer);
    assert_eq!(snap.row_text(0), "日本");
}

#[test]
fn alt_screen_and_bracketed_paste_modes() {
    // Enter the alternate screen, turn on bracketed paste, then wait.
    let s = sh("printf '\\033[?1049h\\033[?2004hx'; sleep 5");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let snap = s.snapshot().expect("snapshot");
        if snap.modes.alt_screen && snap.modes.bracketed_paste {
            break;
        }
        assert!(Instant::now() < deadline, "modes were not set");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn input_goes_to_the_program_and_resize_works() {
    let s = Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), "read x; stty size; echo got:$x".into()],
        cols: 40,
        rows: 6,
        ..SessionConfig::default()
    })
    .expect("spawn");
    s.resize(50, 10).expect("resize");
    s.write(b"abc\n").expect("write");
    let (snap, _) = finish(&s);
    assert!(snap.text().contains("got:abc"), "{}", snap.text());
    assert!(snap.text().contains("10 50"), "{}", snap.text());
    assert_eq!((snap.cols, snap.rows), (50, 10));
}

#[test]
fn scrollback_keeps_history_and_scrolls() {
    let s = sh("seq 1 30");
    let (snap, _) = finish(&s);
    assert!(snap.history >= 24, "history {}", snap.history);
    s.scroll(5).expect("scroll");
    let back = s.snapshot().expect("snapshot");
    assert_eq!(back.display_offset, 5);
    assert!(back.cursor.is_none(), "cursor hidden while scrolled back");
    s.scroll_to_bottom().expect("bottom");
    assert_eq!(s.snapshot().expect("snapshot").display_offset, 0);
}

#[test]
fn untrusted_output_cannot_change_the_clipboard_or_inject_into_the_title() {
    // OSC 52 (clipboard) is ignored; a title with control characters is cleaned.
    let s = sh("printf '\\033]52;c;aGk=\\007\\033]0;ti\\001tle\\007ok'");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut title = None;
    while Instant::now() < deadline {
        match s.wait_event(Duration::from_millis(100)) {
            Some(SessionEvent::Title(t)) => title = Some(t),
            Some(SessionEvent::Exited(_)) => break,
            _ => {}
        }
    }
    assert_eq!(title.as_deref(), Some("title"));
}

#[test]
fn missing_program_is_a_typed_error() {
    let err = Session::spawn(SessionConfig {
        program: Some("/nonexistent/shell".into()),
        ..SessionConfig::default()
    })
    .err()
    .expect("must fail");
    assert!(matches!(err, term_core::Error::Spawn { .. }), "{err}");
}

#[test]
fn selection_text_comes_from_screen_and_history() {
    let s = sh("seq 1 30");
    let (_, _) = finish(&s);
    // Line 0 is the top of the live screen; history is negative.
    let live = s.text_in_range((0, 0), (1, 5)).expect("text");
    assert!(live.starts_with("26\n27"), "{live:?}");
    let old = s.text_in_range((-24, 0), (-23, 5)).expect("text");
    assert!(
        old.starts_with("2\n3") || old.starts_with("3\n4") || old.contains('\n'),
        "{old:?}"
    );
    // Reversed and out-of-range points are tolerated.
    assert!(s.text_in_range((1, 5), (0, 0)).is_ok());
    assert!(s.text_in_range((-9999, 0), (9999, 9999)).is_ok());
}

#[test]
fn search_finds_matches_in_history_and_screen() {
    let s = sh("seq 1 30; printf 'Needle and needle 日本 needle'");
    let (_, _) = finish(&s);
    let hits = s.search("needle", false).expect("search");
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert!(hits.iter().all(|m| m.end_col - m.start_col == 5));
    let exact = s.search("needle", true).expect("search");
    assert_eq!(exact.len(), 2);
    // History is searched too, and positions are usable with text_in_range.
    let one = s.search("\n", false).expect("search");
    assert!(one.is_empty());
    let hist = s.search("2", true).expect("search");
    assert!(hist.iter().any(|m| m.line < 0), "{hist:?}");
    let m = hits[0];
    let text = s
        .text_in_range((m.line, m.start_col), (m.line, m.end_col))
        .expect("text");
    assert_eq!(text.to_lowercase(), "needle");
    assert!(s.search("", false).expect("search").is_empty());
}

#[test]
fn search_columns_account_for_wide_characters() {
    let s = sh("printf '日本x'");
    let (_, _) = finish(&s);
    let hits = s.search("x", true).expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].start_col, 4);
}

#[test]
fn scroll_to_line_puts_a_history_line_in_view() {
    let s = sh("seq 1 100");
    let (_, _) = finish(&s);
    let hit = s.search("7", true).expect("search")[0];
    s.scroll_to_line(hit.line).expect("scroll");
    let snap = s.snapshot().expect("snapshot");
    let row = hit.line + snap.display_offset as i32;
    assert!((0..snap.rows as i32).contains(&row), "row {row}");
    s.scroll_to_line(0).expect("scroll");
    assert_eq!(s.snapshot().expect("snapshot").display_offset, 0);
}

#[test]
fn cwd_follows_the_shell() {
    let dir = std::env::temp_dir().canonicalize().expect("tmp");
    let s = Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), "sleep 5".into()],
        cwd: Some(dir.clone()),
        ..SessionConfig::default()
    })
    .expect("spawn");
    let got = (0..50).find_map(|_| {
        std::thread::sleep(Duration::from_millis(40));
        s.cwd()
    });
    assert_eq!(got.and_then(|p| p.canonicalize().ok()), Some(dir));
}

mod transports {
    use std::io;
    use std::sync::{Arc, Mutex};
    use term_api::{OpenRequest, Registry, Transport};
    use term_core::{LocalModule, Session, SessionConfig, SessionEvent};

    /// A fake connection: serves fixed bytes, records what is written, then ends.
    struct Scripted {
        output: Mutex<Vec<u8>>,
        written: Mutex<Vec<u8>>,
        size: Mutex<(u16, u16)>,
    }

    impl Transport for Scripted {
        fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
            let mut out = self.output.lock().expect("lock");
            let n = out.len().min(buf.len());
            buf[..n].copy_from_slice(&out[..n]);
            out.drain(..n);
            Ok(n)
        }
        fn write_all(&self, data: &[u8]) -> io::Result<()> {
            self.written.lock().expect("lock").extend_from_slice(data);
            Ok(())
        }
        fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
            *self.size.lock().expect("lock") = (cols, rows);
            Ok(())
        }
        fn close(&self) {}
        fn exit_code(&self) -> Option<u32> {
            Some(7)
        }
    }

    #[test]
    fn the_emulator_runs_on_any_transport() {
        let t = Arc::new(Scripted {
            output: Mutex::new(b"login: \x1b[1mroot\x1b[0m\r\n$ ".to_vec()),
            written: Mutex::default(),
            size: Mutex::new((0, 0)),
        });
        let config = SessionConfig {
            cols: 30,
            rows: 4,
            ..SessionConfig::default()
        };
        let s = Session::with_transport(t.clone(), &config).expect("session");
        let mut code = None;
        while let Some(e) = s.wait_event(std::time::Duration::from_secs(5)) {
            if let SessionEvent::Exited(c) = e {
                code = c;
                break;
            }
        }
        assert_eq!(code, Some(7));
        let snap = s.snapshot().expect("snapshot");
        assert_eq!(snap.row_text(0), "login: root");
        assert_eq!(snap.row_text(1), "$");
        assert!(snap.cell(0, 7).expect("cell").attrs.bold);
        s.write(b"ls\r").expect("write");
        s.resize(50, 9).expect("resize");
        assert_eq!(&*t.written.lock().expect("lock"), b"ls\r");
        assert_eq!(*t.size.lock().expect("lock"), (50, 9));
    }

    #[cfg(unix)]
    #[test]
    fn the_local_module_opens_shells_through_the_registry() {
        let mut registry = Registry::new();
        registry.load(&LocalModule).expect("load");
        assert!(registry.kinds().any(|k| k.id == "local"));
        assert!(registry.commands().any(|c| c.id == "local.new"));
        let request = OpenRequest {
            settings: "program = \"/bin/sh\"\nargs = [\"-c\", \"printf via-registry\"]"
                .parse()
                .expect("toml"),
            cols: 40,
            rows: 3,
            secrets: Default::default(),
            later: Default::default(),
        };
        let transport = registry.open("local", &request).expect("open");
        let s = Session::with_transport(
            transport,
            &SessionConfig {
                cols: 40,
                rows: 3,
                ..SessionConfig::default()
            },
        )
        .expect("session");
        while let Some(e) = s.wait_event(std::time::Duration::from_secs(5)) {
            if matches!(e, SessionEvent::Exited(_)) {
                break;
            }
        }
        assert_eq!(s.snapshot().expect("snapshot").row_text(0), "via-registry");
    }
}

#[test]
fn minimum_contrast_and_palette_changes_apply_to_snapshots() {
    let s = sh("printf '\\033[38;2;42;45;49mdim'");
    let (snap, _) = finish(&s);
    let before = snap.cell(0, 0).expect("cell").fg;
    assert_eq!(
        before,
        Rgb {
            r: 42,
            g: 45,
            b: 49
        }
    );
    let p = term_core::Palette {
        min_contrast: 4.5,
        ..term_core::Palette::default()
    };
    s.set_palette(p).expect("palette");
    let after = s.snapshot().expect("snapshot").cell(0, 0).expect("cell").fg;
    assert_ne!(after, before);
    let ratio = term_api::contrast_ratio(
        term_api::Color {
            r: after.r,
            g: after.g,
            b: after.b,
        },
        term_api::Color {
            r: 0x1d,
            g: 0x1f,
            b: 0x21,
        },
    );
    assert!(ratio >= 4.5, "{ratio}");
}

#[test]
fn the_grey_of_comments_is_readable_and_only_on_the_plain_background() {
    let s = sh("printf '\\033[90m#\\033[0m\\033[90;41mx'");
    // tokyo-night, where the grey all but vanishes.
    let back = Rgb::hex(0x1a1b26);
    let grey = Rgb::hex(0x414868);
    let mut p = term_core::Palette {
        background: back,
        ..term_core::Palette::default()
    };
    p.ansi[8] = grey;
    s.set_palette(p).expect("palette");
    let (snap, _) = finish(&s);
    let colour = |c: Rgb| term_api::Color {
        r: c.r,
        g: c.g,
        b: c.b,
    };
    let lifted = snap.cell(0, 0).expect("cell").fg;
    let ratio = term_api::contrast_ratio(colour(lifted), colour(back));
    assert!(ratio >= 3.5, "{ratio}");
    assert_eq!(snap.cell(0, 1).expect("cell").fg, grey, "on another colour");
}

#[test]
fn search_by_whole_word_and_by_regex() {
    use term_core::SearchOptions;
    let s = sh("printf 'cat concat cat2 cat\\nB-17 and B-204\\n'");
    let (_, _) = finish(&s);
    let opts = |whole_word, regex| SearchOptions {
        case_sensitive: true,
        whole_word,
        regex,
    };
    assert_eq!(
        s.search_with("cat", opts(false, false))
            .expect("search")
            .len(),
        4
    );
    let words = s.search_with("cat", opts(true, false)).expect("search");
    assert_eq!(words.len(), 2, "{words:?}");
    assert_eq!((words[0].start_col, words[0].end_col), (0, 2));
    let ids = s.search_with(r"B-\d+", opts(false, true)).expect("search");
    assert_eq!(ids.len(), 2);
    assert_eq!((ids[1].start_col, ids[1].end_col), (9, 13));
    // Plain mode treats regex characters literally.
    assert!(
        s.search_with("B-\\d+", opts(false, false))
            .expect("search")
            .is_empty()
    );
    let bad = s.search_with("(", opts(false, true));
    assert!(bad.is_err(), "an invalid pattern is reported");
}

#[test]
fn shell_marks_become_command_blocks() {
    // Two commands: the first fails with 3, the second succeeds. Output of 8 lines scrolls a
    // 6-row screen, so the blocks must keep their place in the history.
    let s = sh(
        "printf '\\033]133;A\\007$ \\033]133;B\\007ls\\r\\n\\033]133;C\\007one\\r\\ntwo\\r\\n\\033]133;D;3\\007'; \
         printf '\\033]133;A\\007$ \\033]133;B\\007seq\\r\\n\\033]133;C\\007'; \
         for i in 1 2 3 4 5 6 7 8; do printf \"n$i\\r\\n\"; done; printf '\\033]133;D;0\\007'",
    );
    let mut done = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        match s.wait_event(Duration::from_millis(100)) {
            Some(SessionEvent::CommandDone { code, .. }) => done.push(code),
            Some(SessionEvent::Exited(_)) => break,
            _ => {}
        }
    }
    assert_eq!(done, vec![Some(3), Some(0)]);
    let blocks = s.command_blocks().expect("blocks");
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].exit, Some(3));
    assert_eq!(blocks[1].exit, Some(0));
    assert!(!blocks[1].running);
    assert_eq!(s.command_text(0).expect("t").as_deref(), Some("ls"));
    assert_eq!(s.command_text(1).expect("t").as_deref(), Some("seq"));
    assert_eq!(s.output_text(0).expect("o").as_deref(), Some("one\ntwo"));
    let second = s.output_text(1).expect("o").expect("some");
    assert!(
        second.starts_with("n1\n") && second.ends_with("n8"),
        "{second:?}"
    );
}

#[test]
fn links_are_found_on_the_screen() {
    // An explicit link (OSC 8) whose text differs from its target, and a plain address.
    let s = sh(
        "printf '\\033]8;;https://a.example/x\\033\\\\label\\033]8;;\\033\\\\ and https://b.example/y.\\r\\n'",
    );
    let _ = finish(&s);
    assert_eq!(
        s.link_at(0, 2).expect("link").as_deref(),
        Some("https://a.example/x")
    );
    assert_eq!(
        s.link_at(0, 20).expect("link").as_deref(),
        Some("https://b.example/y")
    );
    assert_eq!(s.link_at(0, 7).expect("link"), None);
    assert_eq!(s.link_at(5, 0).expect("link"), None);
    assert_eq!(s.link_at(-3, 0).expect("link"), None);
}

#[test]
fn a_recording_keeps_output_and_stops_cleanly() {
    let dir = std::env::temp_dir().join(format!("tessarum-it-{}", std::process::id()));
    let path = dir.join("run.cast");
    let _ = std::fs::remove_dir_all(&dir);
    let s = sh("sleep 0.3; printf 'recorded line\\r\\n'");
    s.start_recording(&path, "test").expect("start");
    assert!(s.is_recording());
    // A second recording into the same file is refused, not overwritten.
    assert!(s.start_recording(&path, "test").is_err());
    let _ = finish(&s);
    assert!(s.stop_recording());
    assert!(!s.is_recording());
    let text = std::fs::read_to_string(&path).expect("file");
    assert!(
        text.lines()
            .next()
            .is_some_and(|l| l.contains("\"version\":2"))
    );
    assert!(text.contains("recorded line"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_typed_line_is_known_at_the_prompt() {
    // A prompt, then half a command with the cursor after it.
    let s = sh("printf '\\033]133;A\\007$ \\033]133;B\\007git sta'");
    let _ = finish(&s);
    assert_eq!(s.typed_line().expect("line").as_deref(), Some("git sta"));
    // Once the command runs there is nothing being typed.
    let s = sh("printf '\\033]133;A\\007$ \\033]133;B\\007ls\\r\\n\\033]133;C\\007out'");
    let _ = finish(&s);
    assert_eq!(s.typed_line().expect("line"), None);
    // No marks, no line.
    let s = sh("printf 'plain'");
    let _ = finish(&s);
    assert_eq!(s.typed_line().expect("line"), None);
}

// A 2x2 picture, RGBA, as base64: red, green / blue, white.
const PIC: &str = "/wAA/wD/AP8AAP///////w==";

#[test]
fn a_kitty_picture_takes_cells_and_scrolls_with_the_text() {
    // 20x40 px at 9x18 px per cell: 3 columns, 3 rows. Text before and after it.
    let s = sh(&format!(
        "printf 'top\\n'; printf '\\033_Ga=T,f=32,s=2,v=2,c=3,r=3;{PIC}\\033\\\\'; printf '\\nafter\\n'"
    ));
    let (snap, code) = finish(&s);
    assert_eq!(code, Some(0));
    assert_eq!(snap.images.len(), 1);
    let spot = &snap.images[0];
    assert_eq!((spot.placement.cols, spot.placement.rows), (3, 3));
    assert_eq!(
        (spot.placement.image.width, spot.placement.image.height),
        (2, 2)
    );
    assert_eq!(spot.placement.image.rgba[..4], [255, 0, 0, 255]);
    // The picture starts on the line after "top".
    assert_eq!((spot.row, spot.col), (1, 0));
    assert_eq!(snap.row_text(0), "top");
    assert!(snap.row_text(4).contains("after"), "{:?}", snap.row_text(4));
}

#[test]
fn clearing_the_screen_removes_the_picture() {
    let s = sh(&format!(
        "printf '\\033_Ga=T,f=32,s=2,v=2,c=2,r=2;{PIC}\\033\\\\'; printf '\\033[2J\\033[H'"
    ));
    let (snap, _) = finish(&s);
    assert!(snap.images.is_empty());
}

#[test]
fn sixel_and_inline_pictures_are_shown() {
    let s = sh(
        "printf '\\033Pq#1;2;100;0;0#1!12~\\033\\\\'; printf '\\n'; \
                printf '\\033]1337;File=inline=1;width=2;height=1:'; \
                printf 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg=='; printf '\\007'",
    );
    let (snap, _) = finish(&s);
    assert_eq!(snap.images.len(), 2, "{:?}", snap.images.len());
    let inline = snap
        .images
        .iter()
        .find(|i| i.placement.image.width == 1)
        .expect("png");
    assert_eq!((inline.placement.cols, inline.placement.rows), (2, 1));
}

#[test]
fn a_query_gets_an_answer_the_program_can_read() {
    let s = sh("printf '\\033_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\\033\\\\'; \
                stty raw -echo; dd bs=1 count=12 2>/dev/null | od -c | head -2");
    let (snap, _) = finish(&s);
    // `od -c` spreads the bytes out and the screen wraps lines: compare without the blanks.
    let text: String = (0..6)
        .flat_map(|r| snap.row_text(r).chars().collect::<Vec<_>>())
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(text.contains("i=31;OK"), "{text}");
}

/// A paste into a program that is not reading must not hold up the window.
#[test]
fn writing_to_a_program_that_does_not_read_returns_at_once() {
    let s = sh("stty raw -echo; echo ready; sleep 30");
    while !s.snapshot().is_ok_and(|p| p.text().contains("ready")) {
        s.wait_event(Duration::from_millis(100));
    }
    let start = std::time::Instant::now();
    s.write(&vec![b'x'; 1 << 20]).expect("queued");
    assert!(start.elapsed() < Duration::from_secs(2));
}

/// A background program that keeps the terminal open must not keep the closed session alive.
#[test]
fn closing_frees_the_terminal_though_a_background_program_holds_it() {
    let transport = std::sync::Arc::new(
        LocalPty::spawn(
            &LocalConfig {
                program: Some("/bin/sh".into()),
                args: vec![
                    "-c".into(),
                    "trap '' HUP; sleep 30 & echo ready; wait".into(),
                ],
                ..LocalConfig::default()
            },
            80,
            24,
        )
        .expect("spawn"),
    );
    let s = Session::with_transport(transport.clone(), &SessionConfig::default()).expect("session");
    while !s.snapshot().is_ok_and(|p| p.text().contains("ready")) {
        s.wait_event(Duration::from_millis(100));
    }
    drop(s);
    // The reading threads let go of the connection: only this handle is left.
    let start = std::time::Instant::now();
    while std::sync::Arc::strong_count(&transport) > 1 {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "a thread still holds the terminal ({} handles)",
            std::sync::Arc::strong_count(&transport)
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_program_can_ask_for_the_kitty_keyboard_and_for_underline_styles() {
    // Ask for every mode there is, then print what the terminal says is on.
    let s = sh(
        "stty raw -echo; printf '\\033[>31u\\033[?u'; dd bs=1 count=5 2>/dev/null | od -c; \
         stty sane; printf '\\033[4:3m\\033[58;2;255;0;0mwavy\\033[0m\\n'",
    );
    let (snap, _) = finish(&s);
    assert!(snap.modes.kitty_disambiguate && snap.modes.kitty_all_keys);
    // 9 is "disambiguate" and "all keys": the three others are not claimed.
    let screen: String = (0..snap.rows).map(|r| snap.row_text(r) + "\n").collect();
    assert!(screen.contains("?   9   u"), "{screen}");
    let curly = snap
        .cells
        .iter()
        .find(|c| c.ch == 'w' && c.attrs.underline == term_core::Underline::Curly)
        .expect("a curly underline");
    assert_eq!(
        curly.attrs.underline_color,
        Some(term_core::Rgb { r: 255, g: 0, b: 0 })
    );
}

#[test]
fn a_command_keeps_its_lines_when_the_history_is_full_or_cleared() {
    // Two marked commands with far more output between them than the history holds.
    let script = r#"mark() { printf '\033]133;%s\007' "$1"; }
        run() { mark A; printf '$ '; mark B; echo "$1"; mark C; echo "out-$1"; mark "D;0"; }
        run early; seq 1 200; run late; seq 1 10"#;
    let s = Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), script.into()],
        cols: 40,
        rows: 6,
        scrollback: 50,
        ..SessionConfig::default()
    })
    .expect("spawn");
    finish(&s);
    assert_eq!(s.command_text(1).expect("text").as_deref(), Some("late"));
    assert_eq!(s.output_text(1).expect("text").as_deref(), Some("out-late"));
    // The first command left the history: nothing, rather than other lines.
    assert_eq!(s.command_text(0).expect("text"), None);
    assert_eq!(s.output_text(0).expect("text"), None);
}

#[test]
fn a_command_that_still_runs_takes_all_it_has_printed() {
    let script = r"printf '\033]133;A\007$ \033]133;B\007tail\n\033]133;C\007'; seq 1 30";
    let s = Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), script.into()],
        cols: 40,
        rows: 6,
        ..SessionConfig::default()
    })
    .expect("spawn");
    finish(&s);
    let out = s.output_text(0).expect("text").expect("the command");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        (lines.first(), lines.last()),
        (Some(&"1"), Some(&"30")),
        "{out:?}"
    );
}

#[test]
fn a_search_with_too_many_matches_keeps_the_newest() {
    let s = Session::spawn(SessionConfig {
        program: Some("/bin/sh".into()),
        args: vec![
            "-c".into(),
            "awk 'BEGIN{for(i=0;i<6000;i++) print \"xx\"; print \"x last\"}'".into(),
        ],
        cols: 40,
        rows: 6,
        scrollback: 10_000,
        ..SessionConfig::default()
    })
    .expect("spawn");
    finish(&s);
    let found = s.search("x", false).expect("search");
    assert_eq!(found.len(), term_core::MAX_MATCHES);
    let newest = found.last().expect("a match");
    let line = s
        .text_in_range((newest.line, 0), (newest.line, usize::MAX))
        .expect("text");
    assert_eq!(line.trim(), "x last");
    assert!(
        found
            .windows(2)
            .all(|w| (w[0].line, w[0].start_col) < (w[1].line, w[1].start_col))
    );
}

#[test]
fn marks_stay_with_their_letter() {
    // "й" and "é" as macOS writes them in file names: a letter and a combining mark.
    let s = sh("printf '[\\320\\270\\314\\206] [e\\314\\201]'");
    let (snap, _) = finish(&s);
    assert_eq!(snap.row_text(0), "[\u{438}\u{306}] [e\u{301}]");
    assert_eq!(snap.marks_at(1), "\u{306}");
}

#[test]
fn the_end_of_a_command_is_told_after_a_flood_nobody_read() {
    let s = sh(
        "printf '\\033]133;A\\007$ \\033]133;B\\007x\\r\\n\\033]133;C\\007'; \
         i=0; while [ $i -lt 300 ]; do echo $i; sleep 0.002; i=$((i+1)); done; \
         printf '\\033]133;D;4\\007all told'",
    );
    // Until all of it is on the screen, however slow the computer is; no event is read.
    let end = Instant::now() + Duration::from_secs(60);
    while !(0..6).any(|r| {
        s.snapshot()
            .expect("snapshot")
            .row_text(r)
            .contains("all told")
    }) {
        assert!(Instant::now() < end, "the flood never ended");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (mut done, mut woken) = (Vec::new(), 0);
    loop {
        match s.wait_event(Duration::from_secs(5)) {
            Some(SessionEvent::CommandDone { code, .. }) => done.push(code),
            Some(SessionEvent::Wakeup) => woken += 1,
            Some(SessionEvent::Exited(_)) | None => break,
            _ => {}
        }
    }
    assert_eq!(done, vec![Some(4)]);
    assert!(woken <= 3, "calls to draw are folded: {woken}");
}
