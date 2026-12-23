//! Words said by crates that have no translations of their own. The window that shows them
//! plugs its table in; without one (tests, tools) they stay English.

use std::sync::OnceLock;

type Translator = fn(&'static str) -> &'static str;

static TRANSLATOR: OnceLock<Translator> = OnceLock::new();

/// Sets who translates. The first call wins.
pub fn set_translator(translator: Translator) {
    let _ = TRANSLATOR.set(translator);
}

/// `english` in the language in use.
pub fn tr(english: &'static str) -> &'static str {
    TRANSLATOR.get().map_or(english, |t| t(english))
}

/// Like [`tr`] for a text with blanks: each `{}` is filled with the next of `args`, in order.
pub fn trf(english: &'static str, args: &[&str]) -> String {
    fill(tr(english), args)
}

fn fill(text: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = text;
    for a in args {
        let Some((head, tail)) = rest.split_once("{}") else {
            break;
        };
        out.push_str(head);
        out.push_str(a);
        rest = tail;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blanks_are_filled_in_order_and_braces_in_a_value_stay() {
        assert_eq!(
            fill("{}:{} said {}", &["h{}", "22", "no"]),
            "h{}:22 said no"
        );
        assert_eq!(tr("Unchanged"), "Unchanged");
    }
}
