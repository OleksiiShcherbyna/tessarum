//! The compact storage of history lines must be invisible: the same input, with and without it,
//! gives the same screen, history, selection text and cursor, through scrolling, resizing,
//! clearing and the alternate screen.

use crate::event::VoidListener;
use crate::grid::{Dimensions, GridCell};
use crate::index::{Column, Line, Point};
use crate::term::{Config, Term};
use vte::ansi::Processor;

struct Size(usize, usize);
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const PARTS: &[&str] = &[
    "hello world ",
    "x",
    "1234567",
    "Привет мир ",
    "日本語 ",
    "e\u{301} ",
    "\r\n",
    "\r\n",
    "\r\n",
    "\n",
    "\r",
    "\t",
    "\x08",
    "\x1b[31m",
    "\x1b[41m",
    "\x1b[1;4m",
    "\x1b[7m",
    "\x1b[0m",
    "\x1b[38;2;1;2;3m",
    "\x1b[K",
    "\x1b[1K",
    "\x1b[2K",
    "\x1b[J",
    "\x1b[2J",
    "\x1b[3J",
    "\x1b[H",
    "\x1b[5;7H",
    "\x1b[3A",
    "\x1b[2B",
    "\x1b[4C",
    "\x1b[2L",
    "\x1b[2M",
    "\x1b[3@",
    "\x1b[2P",
    "\x1b[3S",
    "\x1b[2T",
    "\x1b[2;6r",
    "\x1b[r",
    "\x1b[?1049h",
    "\x1b[?1049l",
    "\x1b[?7l",
    "\x1b[?7h",
    "\x1b]8;;http://x\x07link\x1b]8;;\x07",
    "\x1bM",
    "\x1bc",
];

fn make(compact: bool, cols: usize, lines: usize, history: usize) -> Term<VoidListener> {
    let cfg = Config {
        scrolling_history: history,
        ..Config::default()
    };
    let mut t = Term::new(cfg, &Size(cols, lines), VoidListener);
    t.grid_mut().set_compact_history(compact);
    t
}

fn dump(t: &Term<VoidListener>) -> String {
    let g = t.grid();
    let mut out = format!(
        "hist={} off={} cur={:?} wrap={} cols={} lines={}\n",
        g.history_size(),
        g.display_offset(),
        g.cursor.point,
        g.cursor.input_needs_wrap,
        t.columns(),
        t.screen_lines()
    );
    let top = -(g.history_size() as i32);
    for l in top..t.screen_lines() as i32 {
        for c in 0..t.columns() {
            let cell = &g[Line(l)][Column(c)];
            out.push_str(&format!(
                "{:?}/{:?}/{:?}/{:?}/{:?};",
                cell.c, cell.fg, cell.bg, cell.flags, cell.extra
            ));
        }
        out.push('\n');
    }
    // Link ids come from a counter shared by all terminals: not part of what is compared.
    while let Some(at) = out.find("id: \"") {
        let end = out[at + 5..].find('"').map_or(out.len(), |e| at + 5 + e);
        out.replace_range(at..end, "id: ");
    }
    out.push_str(&t.bounds_to_string(
        Point::new(Line(top), Column(0)),
        Point::new(Line(t.screen_lines() as i32 - 1), Column(t.columns() - 1)),
    ));
    out
}

/// Returns false when both terminals fail the same way (a quirk of the model itself).
fn check(
    seed: u64,
    step: usize,
    script: &str,
    a: &Term<VoidListener>,
    b: &Term<VoidListener>,
) -> bool {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let (ra, rb) = (
        catch_unwind(AssertUnwindSafe(|| dump(a))),
        catch_unwind(AssertUnwindSafe(|| dump(b))),
    );
    let (da, db) = match (ra, rb) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(_), Err(_)) => return false,
        (Ok(_), Err(_)) => panic!("seed {seed} step {step}: only the full history fails\n{script}"),
        (Err(_), Ok(_)) => {
            panic!("seed {seed} step {step}: only the compact history fails\n{script}")
        }
    };
    if da != db {
        let (la, lb): (Vec<_>, Vec<_>) = (da.lines().collect(), db.lines().collect());
        let at = la.iter().zip(&lb).position(|(x, y)| x != y).unwrap_or(0);
        panic!(
            "seed {seed} step {step}\n{script}\nfirst difference at line {at}\ncompact: {}\nfull:    {}",
            la.get(at).unwrap_or(&""),
            lb.get(at).unwrap_or(&"")
        );
    }
    true
}

#[test]
fn compact_history_looks_the_same_as_full_history() {
    let mut skipped = 0;
    'seeds: for seed in 1..=200u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let cols = 5 + rng.below(30);
        let lines = 3 + rng.below(8);
        let history = [0usize, 5, 40, 300][rng.below(4)];
        let mut a = make(true, cols, lines, history);
        let mut b = make(false, cols, lines, history);
        let (mut pa, mut pb): (Processor, Processor) = (Processor::new(), Processor::new());
        let mut script = String::new();
        for step in 0..60 {
            for _ in 0..(1 + rng.below(12)) {
                let piece = PARTS[rng.below(PARTS.len())];
                script.push_str(&format!("{piece:?} "));
                pa.advance(&mut a, piece.as_bytes());
                pb.advance(&mut b, piece.as_bytes());
                if !check(seed, step, &script, &a, &b) {
                    {
                        skipped += 1;
                        continue 'seeds;
                    }
                }
            }
            script.push('\n');
            if rng.below(9) == 0 {
                let (c, l) = (4 + rng.below(35), 2 + rng.below(10));
                script.push_str(&format!("resize {c}x{l}\n"));
                a.resize(Size(c, l));
                b.resize(Size(c, l));
            }
            if rng.below(11) == 0 {
                use crate::grid::Scroll;
                let s = [
                    Scroll::PageUp,
                    Scroll::Top,
                    Scroll::Bottom,
                    Scroll::Delta(3),
                ][rng.below(4)];
                a.scroll_display(s);
                b.scroll_display(s);
            }
            if !check(seed, step, &script, &a, &b) {
                {
                    skipped += 1;
                    continue 'seeds;
                }
            }
        }
    }
    assert!(skipped < 60, "too many runs ended early: {skipped}");
}

#[test]
fn compact_history_takes_less_room() {
    let mut a = make(true, 120, 30, 10_000);
    let mut b = make(false, 120, 30, 10_000);
    let mut p: Processor = Processor::new();
    let mut q: Processor = Processor::new();
    for n in 0..30_000 {
        let line = format!("{n}\r\n");
        p.advance(&mut a, line.as_bytes());
        q.advance(&mut b, line.as_bytes());
    }
    let (ca, cb) = (
        a.grid().stored_history_cells(),
        b.grid().stored_history_cells(),
    );
    assert!(ca * 10 < cb, "compact {ca} full {cb}");
    assert_eq!(dump(&a), dump(&b));
}

#[test]
fn coloured_lines_take_less_room_and_read_back_the_same() {
    // The table of styles is one for the whole process and other tests fill it, after which
    // nothing more is packed: the room is measured in a process of its own.
    const ALONE: &str = "TESSARUM_TEST_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let name = "grid::compact_tests::coloured_lines_take_less_room_and_read_back_the_same";
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let mut a = make(true, 80, 10, 5_000);
    let mut b = make(false, 80, 10, 5_000);
    let mut p: Processor = Processor::new();
    let mut q: Processor = Processor::new();
    for n in 0..3_000 {
        // Short, exactly full and wrapped lines, with colours and attributes.
        let pad = "y".repeat(n % 100);
        // Cyrillic, box drawing, wide characters and many true colours as well.
        let other = ["ok", "готово ✓", "├── lib", "日本語 text", "🎉 done"][n % 5];
        let line = format!(
            "\x1b[32m{n}\x1b[0m GET \x1b[1;33;44m{pad}\x1b[0m \x1b[38;2;{};9;9m{other}\x1b[0m\r\n",
            n % 2000
        );
        p.advance(&mut a, line.as_bytes());
        q.advance(&mut b, line.as_bytes());
    }
    let (ca, cb) = (a.grid().stored_capacity(), b.grid().stored_capacity());
    assert!(ca * 5 < cb, "compact {ca} full {cb}");
    assert_eq!(dump(&a), dump(&b));
    // Narrower, then wider again: the lines are made whole and reflowed.
    for columns in [33, 80] {
        a.resize(Size(columns, 10));
        b.resize(Size(columns, 10));
        assert_eq!(dump(&a), dump(&b), "at {columns} columns");
    }
}

#[test]
fn rows_with_content_to_the_last_column_are_kept_whole() {
    let mut a = make(true, 10, 3, 50);
    let mut p: Processor = Processor::new();
    for _ in 0..20 {
        p.advance(&mut a, b"0123456789\r\nabc\r\n");
    }
    let g = a.grid();
    let (mut whole, mut short) = (0, 0);
    for l in 1..=g.history_size() as i32 {
        let row = &g[Line(-l)];
        if row[Column(9)].c == '9' {
            whole += 1;
            assert_eq!(row.len(), 10);
        } else {
            short += 1;
            assert!(row.len() < 10);
            assert_eq!(row[Column(0)].c, 'a');
        }
    }
    assert!(whole > 5 && short > 5, "whole {whole} short {short}");
    let _ = <crate::term::cell::Cell as GridCell>::blank();
}

#[test]
#[ignore = "measurement"]
fn cost_of_moving_a_row_into_the_history() {
    use crate::grid::Row;
    use crate::term::cell::Cell;
    let columns = 120;
    for used in [7usize, 56, 100] {
        let mut top: Row<Cell> = Row::new(columns);
        let mut bottom: Row<Cell> = Row::from_vec(Vec::new(), 0);
        let n = 2_000_000;
        let t = std::time::Instant::now();
        for _ in 0..n {
            for c in 0..used {
                top[Column(c)].c = 'x';
            }
            Row::swap_in_compact(&mut top, &mut bottom, columns);
            // The roles swap back, as the ring does: the compact copy goes away, the full row
            // comes round again at the top.
            std::mem::swap(&mut top, &mut bottom);
            bottom.grow(columns);
            top.reset_for_test();
            std::mem::swap(&mut top, &mut bottom);
            std::mem::swap(&mut top, &mut bottom);
        }
        println!(
            "{used:>3} cells: {:>5.0} ns per line",
            t.elapsed().as_nanos() as f64 / n as f64
        );
    }
}

#[test]
fn short_lines_after_long_ones_do_not_keep_big_buffers() {
    let mut a = make(true, 200, 10, 5_000);
    let mut p: Processor = Processor::new();
    // Long lines first, so recycled buffers are big, then short ones.
    for _ in 0..6_000 {
        p.advance(&mut a, "x".repeat(190).as_bytes());
        p.advance(&mut a, b"\r\n");
    }
    for n in 0..20_000 {
        p.advance(&mut a, format!("{n}\r\n").as_bytes());
    }
    // 5,000 short lines hold a few cells each, not 190.
    let cells = a.grid().stored_history_cells();
    assert!(cells < 5_000 * 20, "history holds {cells} cells");
    // The room taken counts too, not only what is used.
    let room = a.grid().stored_capacity() - 10 * 200;
    assert!(room < 5_000 * 40, "history has room for {room} cells");
}
