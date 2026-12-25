//! Highlight rules: regular expressions that recolour matching text on the screen.
//!
//! The rules are applied to a [`Snapshot`], never to the text itself, so copying, searching and
//! the program's own colours are untouched. The `regex` crate matches in linear time, so no rule
//! can make a line hang the window.

use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

use crate::{Rgb, Snapshot};

/// The longest pattern accepted, in bytes.
pub const MAX_PATTERN: usize = 500;
/// The most rules used.
pub const MAX_RULES: usize = 64;

/// What the user wrote for one rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSpec {
    /// The regular expression.
    pub pattern: String,
    /// Colour of matching text.
    pub color: Rgb,
    /// Draw matching text bold.
    pub bold: bool,
}

struct Rule {
    regex: Regex,
    color: Rgb,
    bold: bool,
}

/// Compiled rules. The first rule that matches a character decides its colour.
#[derive(Default)]
pub struct Highlighter {
    rules: Vec<Rule>,
}

impl Highlighter {
    /// Compiles the rules. A rule that does not compile is skipped and reported in the second
    /// part of the result, so one typo never switches the others off.
    pub fn new(specs: &[RuleSpec]) -> (Self, Vec<String>) {
        let mut rules = Vec::new();
        let mut problems = Vec::new();
        for (i, s) in specs.iter().enumerate() {
            if i >= MAX_RULES {
                problems.push(format!(
                    "only the first {MAX_RULES} highlight rules are used"
                ));
                break;
            }
            match compile(&s.pattern) {
                Ok(regex) => rules.push(Rule {
                    regex,
                    color: s.color,
                    bold: s.bold,
                }),
                Err(e) => problems.push(format!("highlight rule {}: {e}", i + 1)),
            }
        }
        (Self { rules }, problems)
    }

    /// No rules, nothing to do.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Recolours the matches on the screen.
    pub fn apply(&self, snap: &mut Snapshot) {
        if self.rules.is_empty() {
            return;
        }
        for row in 0..snap.rows {
            let base = row * snap.cols;
            let (text, starts) = row_text(snap, row);
            if text.trim().is_empty() {
                continue;
            }
            let mut done = vec![false; snap.cols];
            for rule in &self.rules {
                for m in rule.regex.find_iter(&text) {
                    if m.start() == m.end() {
                        continue;
                    }
                    let first = starts.partition_point(|(b, _)| *b < m.start());
                    let last = starts.partition_point(|(b, _)| *b < m.end());
                    for &(_, col) in &starts[first..last] {
                        let wide = snap.cells[base + col].attrs.wide;
                        let width = if wide { 2 } else { 1 };
                        for c in col..(col + width).min(snap.cols) {
                            if done[c] {
                                continue;
                            }
                            done[c] = true;
                            let cell = &mut snap.cells[base + c];
                            cell.fg = rule.color;
                            if rule.bold {
                                cell.attrs.bold = true;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The text of a row and, for each character, the byte it starts at and the cell it sits in.
fn row_text(snap: &Snapshot, row: usize) -> (String, Vec<(usize, usize)>) {
    let base = row * snap.cols;
    let mut text = String::with_capacity(snap.cols);
    let mut starts = Vec::with_capacity(snap.cols);
    for col in 0..snap.cols {
        let cell = &snap.cells[base + col];
        if cell.attrs.spacer {
            continue;
        }
        starts.push((text.len(), col));
        text.push(if cell.ch == '\0' { ' ' } else { cell.ch });
    }
    (text, starts)
}

/// What reads as something gone wrong. Narrow on purpose: `error.rs` or `0 errors` are not it.
const ERRORS: &str = concat!(
    r"(?i:\bcommand not found\b|\bno such file or directory\b|\bpermission denied\b",
    r"|\boperation not permitted\b|\bconnection (?:refused|timed out|reset by peer)\b",
    r"|\bsegmentation fault\b|\bfailed to\b|\bfatal:|\berror(?:\[\w+\])?:|\bpanicked at\b)",
    r"|\b(?:ERROR|FATAL|FAILED|FAILURE|PANIC|CRITICAL)\b",
);
/// And what reads as a warning.
const WARNINGS: &str = r"(?i:\bwarn(?:ing)?(?:\[\w+\])?:|\bdeprecated\b)|\b(?:WARN|WARNING)\b";

/// Colours the words of errors and warnings, where the program gave the text no colour of its
/// own (`plain`). Nothing is done on a full-screen program such as an editor.
pub fn mark_messages(snap: &mut Snapshot, plain: Rgb, error: Rgb, warning: Rgb) {
    static FOUND: LazyLock<Vec<(Option<Regex>, bool)>> = LazyLock::new(|| {
        vec![
            (Regex::new(ERRORS).ok(), true),
            (Regex::new(WARNINGS).ok(), false),
        ]
    });
    if snap.modes.alt_screen {
        return;
    }
    for row in 0..snap.rows {
        let base = row * snap.cols;
        let (text, starts) = row_text(snap, row);
        if text.trim().is_empty() {
            continue;
        }
        for (regex, bad) in FOUND.iter() {
            let Some(regex) = regex else {
                continue;
            };
            for m in regex.find_iter(&text) {
                let first = starts.partition_point(|(b, _)| *b < m.start());
                let last = starts.partition_point(|(b, _)| *b < m.end());
                for &(_, col) in &starts[first..last] {
                    let cell = &mut snap.cells[base + col];
                    if cell.fg == plain {
                        cell.fg = if *bad { error } else { warning };
                    }
                }
            }
        }
    }
}

fn compile(pattern: &str) -> Result<Regex, String> {
    if pattern.is_empty() {
        return Err("the pattern is empty".into());
    }
    if pattern.len() > MAX_PATTERN {
        return Err(format!("the pattern is longer than {MAX_PATTERN} bytes"));
    }
    RegexBuilder::new(pattern)
        .size_limit(1 << 20)
        .build()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attrs, Cell, Modes};

    fn screen(line: &str) -> Snapshot {
        let cells = line
            .chars()
            .map(|ch| Cell {
                ch,
                fg: Rgb { r: 1, g: 1, b: 1 },
                bg: Rgb::default(),
                attrs: Attrs::default(),
            })
            .collect::<Vec<_>>();
        Snapshot {
            cols: cells.len(),
            rows: 1,
            cells,
            marks: Vec::new(),
            cursor: None,
            display_offset: 0,
            history: 0,
            background: Rgb::default(),
            modes: Modes::default(),
            images: Vec::new(),
        }
    }

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
    const GREEN: Rgb = Rgb { r: 0, g: 255, b: 0 };

    fn spec(p: &str, color: Rgb, bold: bool) -> RuleSpec {
        RuleSpec {
            pattern: p.into(),
            color,
            bold,
        }
    }

    #[test]
    fn matching_text_is_recoloured_and_the_rest_is_left_alone() {
        let (h, problems) = Highlighter::new(&[spec("ERROR", RED, true)]);
        assert!(problems.is_empty());
        let mut s = screen("ok ERROR ok");
        h.apply(&mut s);
        assert_eq!(s.cells[3].fg, RED);
        assert!(s.cells[3].attrs.bold);
        assert_eq!(s.cells[7].fg, RED);
        assert_ne!(s.cells[2].fg, RED);
        assert_ne!(s.cells[8].fg, RED);
        assert!(!s.cells[0].attrs.bold);
    }

    #[test]
    fn errors_and_warnings_are_coloured_only_where_the_text_is_plain() {
        let plain = Rgb { r: 1, g: 1, b: 1 };
        let painted = |line: &str| {
            let mut s = screen(line);
            mark_messages(&mut s, plain, RED, GREEN);
            s.cells
                .iter()
                .map(|c| match c.fg {
                    RED => 'e',
                    GREEN => 'w',
                    _ => '.',
                })
                .collect::<String>()
        };
        assert_eq!(
            painted("zsh: command not found: x"),
            ".....eeeeeeeeeeeeeeeee..."
        );
        assert_eq!(painted("error[E0282]: no"), "eeeeeeeeeeeee...");
        assert_eq!(painted("WARNING: old"), "wwwwwwww....");
        assert_eq!(painted("warning: old"), "wwwwwwww....");
        for quiet in ["src/error.rs", "0 errors, 0 warnings", "passed 3 failed 0"] {
            assert!(painted(quiet).chars().all(|c| c == '.'), "{quiet}");
        }
        // A colour the program chose stays, and so does an editor's screen.
        let mut s = screen("ERROR");
        s.cells[0].fg = Rgb { r: 9, g: 9, b: 9 };
        mark_messages(&mut s, plain, RED, GREEN);
        assert_eq!(s.cells[0].fg, Rgb { r: 9, g: 9, b: 9 });
        assert_eq!(s.cells[1].fg, RED);
        let mut s = screen("ERROR");
        s.modes.alt_screen = true;
        mark_messages(&mut s, plain, RED, GREEN);
        assert_eq!(s.cells[0].fg, plain);
    }

    #[test]
    fn the_first_rule_wins_where_two_overlap() {
        let (h, _) = Highlighter::new(&[spec("ERR", RED, false), spec("ERROR", GREEN, false)]);
        let mut s = screen("ERROR");
        h.apply(&mut s);
        assert_eq!(s.cells[0].fg, RED);
        assert_eq!(s.cells[2].fg, RED);
        assert_eq!(s.cells[3].fg, GREEN);
    }

    #[test]
    fn a_broken_rule_is_reported_and_the_others_still_work() {
        let (h, problems) = Highlighter::new(&[spec("(", RED, false), spec("x", GREEN, false)]);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("rule 1"));
        let mut s = screen("axb");
        h.apply(&mut s);
        assert_eq!(s.cells[1].fg, GREEN);
    }

    #[test]
    fn empty_and_huge_patterns_are_refused_and_empty_matches_are_ignored() {
        let (_, p) = Highlighter::new(&[spec("", RED, false)]);
        assert_eq!(p.len(), 1);
        let (_, p) = Highlighter::new(&[spec(&"a".repeat(MAX_PATTERN + 1), RED, false)]);
        assert_eq!(p.len(), 1);
        let (h, p) = Highlighter::new(&[spec("x*", RED, false)]);
        assert!(p.is_empty());
        let mut s = screen("abc");
        h.apply(&mut s);
        assert_ne!(s.cells[0].fg, RED);
    }

    #[test]
    fn no_rules_means_no_work_and_too_many_rules_are_cut() {
        let (h, _) = Highlighter::new(&[]);
        assert!(h.is_empty());
        let many: Vec<RuleSpec> = (0..MAX_RULES + 3)
            .map(|i| spec(&format!("a{i}"), RED, false))
            .collect();
        let (h, p) = Highlighter::new(&many);
        assert_eq!(h.rules.len(), MAX_RULES);
        assert_eq!(p.len(), 1);
    }
}
