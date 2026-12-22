//! Blanks in a saved command: `docker logs {?container}` asks for `container` when it is run.
//!
//! The mark is `{?name}` because the shell and the template languages people run through it
//! already use `{x}`, `${x}` and `{{x}}`.

/// The next blank at or after `from`: where it starts, where it ends, and its name.
fn next(command: &str, from: usize) -> Option<(usize, usize, &str)> {
    let mut at = from;
    while let Some(found) = command[at..].find("{?") {
        let start = at + found;
        let inside = &command[start + 2..];
        let end = inside.find('}')?;
        let name = &inside[..end];
        let named = !name.trim().is_empty() && !name.contains(['{', '?']);
        if named {
            return Some((start, start + 2 + end + 1, name.trim()));
        }
        at = start + 2;
    }
    None
}

/// The names asked for, each once, in the order they first appear.
pub fn names(command: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while let Some((_, end, name)) = next(command, at) {
        if !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
        at = end;
    }
    out
}

/// The command with each blank replaced by the value of its name. A name without a value stays
/// as it was written. What is filled in is not read again for blanks.
pub fn fill(command: &str, names: &[String], values: &[String]) -> String {
    let mut out = String::new();
    let mut at = 0;
    while let Some((start, end, name)) = next(command, at) {
        out.push_str(&command[at..start]);
        match names
            .iter()
            .position(|n| n == name)
            .and_then(|i| values.get(i))
        {
            Some(v) if !v.is_empty() => out.push_str(v),
            _ => out.push_str(&command[start..end]),
        }
        at = end;
    }
    out.push_str(&command[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn blanks_are_found_once_each_in_order() {
        assert_eq!(
            names("cp {?from} {?to} && ls {?to} # {? from }"),
            list(&["from", "to"])
        );
        assert_eq!(names("ssh {?имя сервера}"), list(&["имя сервера"]));
    }

    #[test]
    fn braces_of_the_shell_and_of_templates_are_left_alone() {
        for c in [
            "echo ${HOME} {a,b} {1..5}",
            "find . -exec rm {} \\;",
            "docker ps --format '{{.Names}}'",
            "awk '{print $1}'",
            "echo {?} {? } {?{x} unfinished {?name",
        ] {
            assert!(names(c).is_empty(), "{c}");
            assert_eq!(fill(c, &[], &[]), c);
        }
    }

    #[test]
    fn values_go_where_their_names_are_and_are_not_read_again() {
        let n = list(&["a", "b"]);
        assert_eq!(
            fill("x {?a} y {?b} z {?a}", &n, &list(&["{?b}", "2"])),
            "x {?b} y 2 z {?b}"
        );
        assert_eq!(fill("x {?a} {?b}", &n, &list(&["", "2"])), "x {?a} 2");
    }
}
