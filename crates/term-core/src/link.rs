//! Finding links in terminal text: web addresses printed by programs, and the checks that make
//! them safe to open.

/// Schemes a click may open. Anything else (`file:`, `javascript:`, custom handlers) is refused:
/// the text came from a program that may not be trusted.
const SCHEMES: [&str; 4] = ["http://", "https://", "ftp://", "mailto:"];

/// Longest link taken; anything longer is not a link a person clicks.
const MAX_LEN: usize = 2048;

/// True when `url` may be opened by a click: a known scheme, no control characters or spaces.
pub fn is_safe(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    url.len() <= MAX_LEN
        && SCHEMES.iter().any(|s| lower.starts_with(s))
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// The link under character `at` of `cells` (one char per terminal column), if any. A bare
/// `www.` address gets `https://` in front.
pub fn find(cells: &[char], at: usize) -> Option<String> {
    let stops = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`' | '\0');
    if at >= cells.len() || stops(cells[at]) {
        return None;
    }
    let mut start = at;
    while start > 0 && !stops(cells[start - 1]) {
        start -= 1;
    }
    let mut end = at + 1;
    while end < cells.len() && !stops(cells[end]) {
        end += 1;
    }
    // The word may start with brackets that wrap the link: "(https://x.org)".
    while start < end && matches!(cells[start], '(' | '[' | '{') {
        start += 1;
    }
    let mut word: Vec<char> = cells[start..end].to_vec();
    // Punctuation after the link belongs to the sentence; a closing bracket only when it has no
    // opening partner inside the link.
    loop {
        match word.last() {
            Some('.' | ',' | ';' | ':' | '!' | '?') => {
                word.pop();
            }
            Some(&close @ (')' | ']' | '}')) => {
                let open = match close {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                let opens = word.iter().filter(|c| **c == open).count();
                let closes = word.iter().filter(|c| **c == close).count();
                if closes > opens {
                    word.pop();
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
    let text: String = word.iter().collect();
    // The click has to be on the link, not on the trimmed punctuation after it.
    if at >= start + word.len() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let url = if SCHEMES.iter().any(|s| lower.starts_with(s)) {
        text
    } else if lower.starts_with("www.") && text.len() > 4 {
        format!("https://{text}")
    } else {
        // A scheme can follow other characters ("see:https://x.org", "url=https://x.org").
        let at_scheme = ["https://", "http://", "ftp://"]
            .iter()
            .filter_map(|s| lower.find(s))
            .min()?;
        // `at` and `start` count characters; `at_scheme` counts bytes.
        if start + text[..at_scheme].chars().count() > at {
            return None;
        }
        text[at_scheme..].to_string()
    };
    is_safe(&url).then_some(url)
}

/// A file named in the text: what compilers and tests print as `src/main.rs:12:5`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRef {
    /// The path as written.
    pub path: String,
    /// The line in it, when one is given.
    pub line: Option<u32>,
}

/// The file named under character `at` of `cells`. It only looks like a file: whether there is
/// one is for the caller to see.
pub fn find_file(cells: &[char], at: usize) -> Option<FileRef> {
    let stops = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '<' | '>' | '`' | '\0' | '[' | ']' | '{' | '}'
            )
    };
    if at >= cells.len() || stops(cells[at]) {
        return None;
    }
    let start = cells[..at]
        .iter()
        .rposition(|c| stops(*c))
        .map_or(0, |i| i + 1);
    let end = cells[at..]
        .iter()
        .position(|c| stops(*c))
        .map_or(cells.len(), |i| at + i);
    let word: String = cells[start..end].iter().collect();
    let word = word
        .trim_start_matches(['(', '='])
        .trim_end_matches(['.', ',', ';', ':', '!', '?']);
    if word.len() > MAX_LEN || word.contains("://") || word.chars().any(char::is_control) {
        return None;
    }
    // `path(12,5)` as C# and TypeScript print it, else `path:12:5`.
    let (path, line) = match word.split_once('(') {
        Some((path, rest)) => (
            path,
            rest.split([',', ')', ':'])
                .next()
                .and_then(|n| n.parse().ok()),
        ),
        None => {
            let word = word.trim_end_matches(')');
            // A drive letter is part of the path.
            let from = if word.as_bytes().get(1) == Some(&b':') {
                2
            } else {
                0
            };
            match word[from..].find(':') {
                Some(i) => (
                    &word[..from + i],
                    word[from + i + 1..]
                        .split(':')
                        .next()
                        .and_then(|n| n.parse().ok()),
                ),
                None => (word, None),
            }
        }
    };
    (path.contains(['/', '\\', '.']) || line.is_some()).then(|| FileRef {
        path: path.to_string(),
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_glued_to_words_that_are_not_latin_is_found_at_its_first_letter() {
        assert_eq!(
            at("см:https://x.org", "https").as_deref(),
            Some("https://x.org")
        );
    }

    fn at(line: &str, needle: &str) -> Option<String> {
        let cells: Vec<char> = line.chars().collect();
        let i = line.find(needle)?;
        find(&cells, line[..i].chars().count())
    }

    #[test]
    fn a_web_address_is_found_under_any_of_its_characters() {
        let line = "see https://example.org/a?b=1#c for more";
        let cells: Vec<char> = line.chars().collect();
        for i in 4..cells.len() - 9 {
            assert_eq!(
                find(&cells, i).as_deref(),
                Some("https://example.org/a?b=1#c"),
                "at {i}"
            );
        }
        assert_eq!(find(&cells, 0), None);
        assert_eq!(find(&cells, cells.len() - 1), None);
    }

    #[test]
    fn sentence_punctuation_and_wrapping_brackets_are_not_part_of_it() {
        assert_eq!(
            at("go to https://a.org/x.", "a.org").as_deref(),
            Some("https://a.org/x")
        );
        assert_eq!(
            at("(see https://a.org/x), ok", "a.org").as_deref(),
            Some("https://a.org/x")
        );
        assert_eq!(
            at("https://en.wikipedia.org/wiki/Rust_(language)", "wiki").as_deref(),
            Some("https://en.wikipedia.org/wiki/Rust_(language)")
        );
        // The click on the trailing full stop is not on the link.
        assert_eq!(at("https://a.org/x.", "x."), Some("https://a.org/x".into()));
        let cells: Vec<char> = "https://a.org.".chars().collect();
        assert_eq!(find(&cells, cells.len() - 1), None);
    }

    #[test]
    fn bare_www_and_prefixed_links_work() {
        assert_eq!(
            at("open www.example.com now", "example").as_deref(),
            Some("https://www.example.com")
        );
        assert_eq!(
            at("url=https://a.org/p", "a.org").as_deref(),
            Some("https://a.org/p")
        );
        assert_eq!(
            at("mail mailto:me@a.org", "me@").as_deref(),
            Some("mailto:me@a.org")
        );
    }

    #[test]
    fn files_with_lines_are_found_as_tools_print_them() {
        let file = |text: &str, needle: &str| {
            let cells: Vec<char> = text.chars().collect();
            let at = text[..text.find(needle)?].chars().count();
            find_file(&cells, at).map(|f| (f.path, f.line))
        };
        let some = |p: &str, l| Some((p.to_string(), l));
        assert_eq!(
            file("  --> src/main.rs:12:5", "main"),
            some("src/main.rs", Some(12))
        );
        assert_eq!(
            file("at app.ts(3,7): error", "app"),
            some("app.ts", Some(3))
        );
        assert_eq!(file("(see /tmp/a.log).", "tmp"), some("/tmp/a.log", None));
        assert_eq!(file("Makefile:8: stop", "Make"), some("Makefile", Some(8)));
        assert_eq!(file("plain words", "plain"), None);
        assert_eq!(file("https://a.org/x", "a.org"), None);
    }

    #[test]
    fn dangerous_or_odd_things_are_not_links() {
        assert!(!is_safe("file:///etc/passwd"));
        assert!(!is_safe("javascript:alert(1)"));
        assert!(!is_safe("https://a.org/ x"));
        assert!(!is_safe("https://a.org/\u{1b}[31m"));
        assert!(is_safe("HTTPS://A.ORG/x"));
        assert_eq!(at("run file:///etc/passwd", "etc"), None);
        assert_eq!(at("plain words here", "words"), None);
    }
}
