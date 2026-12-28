//! The log of a container with its failures and warnings in colour, a whole line at a time.

use std::sync::LazyLock;

use iced::widget::text::Span;
use iced::{Element, Font, Theme};
use regex::Regex;

use crate::tokens::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Warning,
    Failure,
}

/// Levels as servers write them, statuses of HTTP, and what reads as a failure anywhere. Narrow
/// on purpose: `0 errors` and `error.html` are not failures.
const FAILURE: &str = concat!(
    r#"\[(?i:error|crit|alert|emerg|fatal)\]|\b(?i:level|severity)"?\s*[=:]\s*"?(?i:error|fatal|panic|critical)\b"#,
    r#"|\b(?:ERROR|FATAL|FAILED|PANIC|CRITICAL)\b|\b(?i:error|fatal|panic|exception):"#,
    r#"|^[EF]\d{4} \d\d:|" 5\d\d\b"#,
);
const WARNING: &str = concat!(
    r#"\[(?i:warn|warning)\]|\b(?i:level|severity)"?\s*[=:]\s*"?(?i:warn|warning)\b"#,
    r#"|\b(?:WARN|WARNING)\b|\b(?i:warning):|\bWarning\s{2,}|^W\d{4} \d\d:|" 4\d\d\b"#,
);

fn tone(line: &str) -> Tone {
    static FOUND: LazyLock<[(Option<Regex>, Tone); 2]> = LazyLock::new(|| {
        [
            (Regex::new(FAILURE).ok(), Tone::Failure),
            (Regex::new(WARNING).ok(), Tone::Warning),
        ]
    });
    FOUND
        .iter()
        .find(|(r, _)| r.as_ref().is_some_and(|r| r.is_match(line)))
        .map_or(Tone::Plain, |(_, tone)| *tone)
}

/// The text cut where its tone changes.
fn runs(text: &str) -> Vec<(Tone, String)> {
    let mut out: Vec<(Tone, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        let tone = tone(line);
        match out.last_mut() {
            Some((last, all)) if *last == tone => all.push_str(line),
            _ => out.push((tone, line.to_string())),
        }
    }
    out
}

pub fn view<'a, M: Clone + 'a>(text: &str, tk: Tokens, mono: Font) -> Element<'a, M> {
    let spans: Vec<Span<'static, (), Font>> = runs(text)
        .into_iter()
        .map(|(tone, words)| {
            iced::widget::span(words).color(match tone {
                Tone::Plain => tk.text_primary,
                Tone::Warning => tk.warning,
                Tone::Failure => tk.danger,
            })
        })
        .collect();
    let all: iced::widget::text::Rich<'a, (), M, Theme> = iced::widget::rich_text(spans);
    all.size(12).font(mono).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_that_tell_of_trouble_are_told_apart() {
        for (line, expected) in [
            ("2026/12/28 [error] 7#7: connect() failed", Tone::Failure),
            (r#"{"level":"error","msg":"no disk"}"#, Tone::Failure),
            ("time=x level=warn msg=slow", Tone::Warning),
            ("E1228 09:12:04.1 reflector.go:1] timed out", Tone::Failure),
            (r#"10.0.0.1 - "GET /old HTTP/1.1" 404 153"#, Tone::Warning),
            (r#"10.0.0.1 - "GET /pay HTTP/1.1" 502 0"#, Tone::Failure),
            ("2m   Warning   BackOff   pod/web", Tone::Warning),
            (r#"10.0.0.1 - "GET / HTTP/1.1" 200 5120"#, Tone::Plain),
            ("compiled with 0 errors", Tone::Plain),
            ("GET /error.html served", Tone::Plain),
        ] {
            assert_eq!(tone(line), expected, "{line}");
        }
    }

    #[test]
    fn the_text_stays_whole() {
        let text = "a\nb\nERROR c\n\nd";
        let runs = runs(text);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs.into_iter().map(|(_, t)| t).collect::<String>(), text);
    }
}
