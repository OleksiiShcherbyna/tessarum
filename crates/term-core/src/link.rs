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
