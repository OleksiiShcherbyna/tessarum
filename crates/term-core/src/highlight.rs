//! Highlight rules: regular expressions that recolour matching text on the screen.
//!
//! The rules are applied to a [`Snapshot`], never to the text itself, so copying, searching and
//! the program's own colours are untouched. The `regex` crate matches in linear time, so no rule
//! can make a line hang the window.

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
            // The text of the row and, for each character, the cell it sits in.
            let mut text = String::with_capacity(snap.cols);
            let mut starts: Vec<(usize, usize)> = Vec::with_capacity(snap.cols);
            for col in 0..snap.cols {
                let cell = &snap.cells[base + col];
                if cell.attrs.spacer {
                    continue;
                }
                starts.push((text.len(), col));
                text.push(if cell.ch == '\0' { ' ' } else { cell.ch });
            }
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
