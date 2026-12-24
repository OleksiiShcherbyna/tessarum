//! Keyboard and mouse input turned into the bytes a terminal program expects (xterm style).

use iced::keyboard::key::{Named, Physical};
use iced::keyboard::{Key, Modifiers};
use term_core::Modes;

/// `1 + shift + 2*alt + 4*ctrl`: xterm's modifier parameter, or `None` when no modifier is held.
fn modifier_param(m: Modifiers) -> Option<u8> {
    let v = u8::from(m.shift()) + 2 * u8::from(m.alt()) + 4 * u8::from(m.control());
    (v != 0).then_some(v + 1)
}

fn csi(final_byte: u8, m: Modifiers, number: Option<u8>) -> Vec<u8> {
    match (modifier_param(m), number) {
        (None, None) => vec![0x1b, b'[', final_byte],
        (None, Some(n)) => format!("\x1b[{n}{}", final_byte as char).into_bytes(),
        (Some(p), n) => format!("\x1b[{};{p}{}", n.unwrap_or(1), final_byte as char).into_bytes(),
    }
}

fn ss3_or_csi(final_byte: u8, m: Modifiers, application: bool) -> Vec<u8> {
    if application && modifier_param(m).is_none() {
        vec![0x1b, b'O', final_byte]
    } else {
        csi(final_byte, m, None)
    }
}

fn function_key(n: u8, m: Modifiers) -> Option<Vec<u8>> {
    Some(match n {
        1..=4 => {
            let f = b'P' + (n - 1);
            if modifier_param(m).is_none() {
                vec![0x1b, b'O', f]
            } else {
                csi(f, m, None)
            }
        }
        5 => csi(b'~', m, Some(15)),
        6 => csi(b'~', m, Some(17)),
        7 => csi(b'~', m, Some(18)),
        8 => csi(b'~', m, Some(19)),
        9 => csi(b'~', m, Some(20)),
        10 => csi(b'~', m, Some(21)),
        11 => csi(b'~', m, Some(23)),
        12 => csi(b'~', m, Some(24)),
        _ => return None,
    })
}

fn named(key: Named, m: Modifiers, modes: &Modes) -> Option<Vec<u8>> {
    let app = modes.app_cursor;
    Some(match key {
        // A new line instead of "send": `ESC CR`, the same as Meta+Enter, which line editors and
        // AI assistants take as such. Alt+Enter always says it. Shift+Enter says it only at a
        // line editor (bracketed paste, not the alternate screen): full-screen editors would
        // read the `ESC` as leaving insert mode, and plain readers would see a stray `ESC`.
        Named::Enter if m.alt() || (m.shift() && modes.bracketed_paste && !modes.alt_screen) => {
            vec![0x1b, b'\r']
        }
        Named::Enter => vec![b'\r'],
        Named::Backspace => {
            if m.alt() {
                vec![0x1b, 0x7f]
            } else if m.control() {
                vec![0x08]
            } else {
                vec![0x7f]
            }
        }
        Named::Tab => {
            if m.shift() {
                b"\x1b[Z".to_vec()
            } else {
                vec![b'\t']
            }
        }
        Named::Escape => vec![0x1b],
        Named::Space => {
            if m.control() {
                vec![0]
            } else if m.alt() {
                vec![0x1b, b' ']
            } else {
                vec![b' ']
            }
        }
        Named::ArrowUp => ss3_or_csi(b'A', m, app),
        Named::ArrowDown => ss3_or_csi(b'B', m, app),
        Named::ArrowRight => ss3_or_csi(b'C', m, app),
        Named::ArrowLeft => ss3_or_csi(b'D', m, app),
        Named::Home => ss3_or_csi(b'H', m, app),
        Named::End => ss3_or_csi(b'F', m, app),
        Named::PageUp => csi(b'~', m, Some(5)),
        Named::PageDown => csi(b'~', m, Some(6)),
        Named::Insert => csi(b'~', m, Some(2)),
        Named::Delete => csi(b'~', m, Some(3)),
        Named::F1 => function_key(1, m)?,
        Named::F2 => function_key(2, m)?,
        Named::F3 => function_key(3, m)?,
        Named::F4 => function_key(4, m)?,
        Named::F5 => function_key(5, m)?,
        Named::F6 => function_key(6, m)?,
        Named::F7 => function_key(7, m)?,
        Named::F8 => function_key(8, m)?,
        Named::F9 => function_key(9, m)?,
        Named::F10 => function_key(10, m)?,
        Named::F11 => function_key(11, m)?,
        Named::F12 => function_key(12, m)?,
        _ => return None,
    })
}

fn control_byte(c: char) -> Option<u8> {
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        'A'..='Z' => Some(c as u8 - b'A' + 1),
        '@' | ' ' | '2' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

/// The key a shortcut is looked up by. With Ctrl, Alt or Cmd held, a key of a layout that is not
/// Latin stands for the Latin letter at the same place: Ctrl+С in the Russian layout is Ctrl+C.
/// Without them the key is what it types.
pub fn shortcut_key(key: &Key, physical: Physical, m: Modifiers) -> Key {
    if (m.control() || m.alt() || m.logo())
        && let Some(latin) = key.to_latin(physical)
    {
        return Key::Character(latin.to_string().into());
    }
    key.clone()
}

/// A key in the form of the kitty keyboard protocol, `CSI code ; modifiers u`, for the keys
/// that form is used for. `None` leaves the key to the usual encoding: text typed without Ctrl or
/// Alt, plain Enter, Tab and Backspace, and the arrows and function keys (whose usual forms
/// already say which modifiers are held).
fn kitty_key(key: &Key, m: Modifiers, all_keys: bool) -> Option<Vec<u8>> {
    let held = m.shift() || m.alt() || m.control();
    let code = match key {
        Key::Named(Named::Escape) => 27,
        Key::Named(Named::Enter) if held || all_keys => 13,
        Key::Named(Named::Tab) if held || all_keys => 9,
        Key::Named(Named::Backspace) if held || all_keys => 127,
        Key::Named(Named::Space) if m.alt() || m.control() || all_keys => 32,
        // Where the usual form would be taken for the answer to "where is the cursor".
        Key::Named(Named::F3) if held => {
            let p = modifier_param(m)?;
            return Some(format!("\x1b[13;{p}~").into_bytes());
        }
        Key::Character(s) if m.alt() || m.control() || all_keys => {
            // The key itself, not what it types with the modifiers.
            u32::from(s.chars().next()?.to_lowercase().next()?)
        }
        _ => return None,
    };
    Some(match modifier_param(m) {
        Some(p) => format!("\x1b[{code};{p}u").into_bytes(),
        None => format!("\x1b[{code}u").into_bytes(),
    })
}

/// The bytes to send for a key press, or `None` if the key sends nothing (a bare modifier, or a
/// shortcut the app handles itself such as Cmd+C).
///
/// `key` is the key without modifiers applied, `text` what the system says it types.
pub fn key_bytes(key: &Key, text: Option<&str>, m: Modifiers, modes: &Modes) -> Option<Vec<u8>> {
    if m.logo() {
        return None;
    }
    if (modes.kitty_disambiguate || modes.kitty_all_keys)
        && let Some(bytes) = kitty_key(key, m, modes.kitty_all_keys)
    {
        return Some(bytes);
    }
    match key {
        Key::Named(n) => named(*n, m, modes),
        Key::Character(s) => {
            let mut chars = s.chars();
            let c = chars.next()?;
            let single = chars.next().is_none();
            if m.control()
                && single
                && let Some(b) = control_byte(c)
            {
                return Some(if m.alt() { vec![0x1b, b] } else { vec![b] });
            }
            if m.alt() {
                // Option/Alt acts as Meta: ESC plus the plain key, not the composed character.
                let plain = if m.shift() {
                    s.to_uppercase()
                } else {
                    s.to_lowercase()
                };
                let mut out = vec![0x1b];
                out.extend_from_slice(plain.as_bytes());
                return Some(out);
            }
            let typed = text.filter(|t| !t.is_empty()).unwrap_or(s.as_str());
            if typed.chars().any(|ch| ch.is_control()) {
                return None;
            }
            Some(typed.as_bytes().to_vec())
        }
        Key::Unidentified => text
            .filter(|t| !t.is_empty() && !t.chars().any(char::is_control))
            .map(|t| t.as_bytes().to_vec()),
    }
}

/// A mouse button as terminals number it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    /// Left, 0.
    Left,
    /// Middle, 1.
    Middle,
    /// Right, 2.
    Right,
    /// Wheel up, 64.
    WheelUp,
    /// Wheel down, 65.
    WheelDown,
}

impl MouseButton {
    fn code(self) -> u32 {
        match self {
            Self::Left => 0,
            Self::Middle => 1,
            Self::Right => 2,
            Self::WheelUp => 64,
            Self::WheelDown => 65,
        }
    }
}

/// Encodes a mouse press or release for a program that asked for mouse reports.
/// `col` and `row` are zero-based cells. Returns `None` when the legacy encoding cannot hold them.
pub fn mouse_report(
    button: MouseButton,
    pressed: bool,
    col: usize,
    row: usize,
    m: Modifiers,
    modes: &Modes,
) -> Option<Vec<u8>> {
    let mods = 4 * u32::from(m.shift()) + 8 * u32::from(m.alt()) + 16 * u32::from(m.control());
    if modes.sgr_mouse {
        let cb = button.code() + mods;
        let end = if pressed { 'M' } else { 'm' };
        Some(format!("\x1b[<{cb};{};{}{end}", col + 1, row + 1).into_bytes())
    } else {
        // Legacy X10/normal: release is button 3; coordinates are bytes offset by 32.
        let cb = if pressed { button.code() } else { 3 } + mods;
        let (x, y) = (col + 33, row + 33);
        if x > 255 || y > 255 {
            return None;
        }
        Some(vec![0x1b, b'[', b'M', (cb + 32) as u8, x as u8, y as u8])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(s: &str) -> Key {
        Key::Character(s.into())
    }

    fn bytes(key: Key, text: Option<&str>, m: Modifiers) -> Option<Vec<u8>> {
        key_bytes(&key, text, m, &Modes::default())
    }

    #[test]
    fn a_shortcut_in_a_layout_that_is_not_latin_is_the_letter_at_the_same_place() {
        use iced::keyboard::key::{Code, Physical};
        let es = Key::Character("с".into());
        let c = Physical::Code(Code::KeyC);
        assert_eq!(
            shortcut_key(&es, c, Modifiers::CTRL),
            Key::Character("c".into())
        );
        // Typing is not touched.
        assert_eq!(shortcut_key(&es, c, Modifiers::empty()), es);
    }

    #[test]
    fn shift_enter_is_a_new_line_at_a_line_editor_and_enter_elsewhere() {
        let enter = |m, modes: &Modes| key_bytes(&Key::Named(Named::Enter), None, m, modes);
        let editor = Modes {
            bracketed_paste: true,
            ..Modes::default()
        };
        let vim = Modes {
            alt_screen: true,
            ..editor
        };
        assert_eq!(enter(Modifiers::empty(), &editor), Some(b"\r".to_vec()));
        assert_eq!(enter(Modifiers::SHIFT, &editor), Some(b"\x1b\r".to_vec()));
        assert_eq!(enter(Modifiers::SHIFT, &vim), Some(b"\r".to_vec()));
        assert_eq!(
            enter(Modifiers::SHIFT, &Modes::default()),
            Some(b"\r".to_vec())
        );
        assert_eq!(enter(Modifiers::ALT, &vim), Some(b"\x1b\r".to_vec()));
    }

    #[test]
    fn plain_text_and_unicode() {
        assert_eq!(
            bytes(ch("a"), Some("a"), Modifiers::empty()),
            Some(b"a".to_vec())
        );
        assert_eq!(
            bytes(ch("A"), Some("A"), Modifiers::SHIFT),
            Some(b"A".to_vec())
        );
        assert_eq!(
            bytes(ch("я"), Some("я"), Modifiers::empty()),
            Some("я".as_bytes().to_vec())
        );
    }

    #[test]
    fn control_letters() {
        assert_eq!(bytes(ch("c"), Some("c"), Modifiers::CTRL), Some(vec![3]));
        assert_eq!(bytes(ch("d"), None, Modifiers::CTRL), Some(vec![4]));
        assert_eq!(bytes(ch("["), None, Modifiers::CTRL), Some(vec![0x1b]));
        assert_eq!(
            bytes(Key::Named(Named::Space), None, Modifiers::CTRL),
            Some(vec![0])
        );
    }

    #[test]
    fn alt_is_meta() {
        assert_eq!(
            bytes(ch("b"), Some("∫"), Modifiers::ALT),
            Some(vec![0x1b, b'b'])
        );
    }

    #[test]
    fn command_key_sends_nothing() {
        assert_eq!(bytes(ch("c"), Some("c"), Modifiers::LOGO), None);
    }

    #[test]
    fn arrows_follow_application_mode() {
        let up = Key::Named(Named::ArrowUp);
        assert_eq!(
            bytes(up.clone(), None, Modifiers::empty()),
            Some(b"\x1b[A".to_vec())
        );
        let app = Modes {
            app_cursor: true,
            ..Modes::default()
        };
        assert_eq!(
            key_bytes(&up, None, Modifiers::empty(), &app),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            key_bytes(&up, None, Modifiers::CTRL, &app),
            Some(b"\x1b[1;5A".to_vec())
        );
    }

    #[test]
    fn editing_and_function_keys() {
        let n = |k| bytes(Key::Named(k), None, Modifiers::empty());
        assert_eq!(n(Named::Enter), Some(b"\r".to_vec()));
        assert_eq!(n(Named::Backspace), Some(vec![0x7f]));
        assert_eq!(n(Named::Delete), Some(b"\x1b[3~".to_vec()));
        assert_eq!(n(Named::PageUp), Some(b"\x1b[5~".to_vec()));
        assert_eq!(n(Named::F1), Some(b"\x1bOP".to_vec()));
        assert_eq!(n(Named::F5), Some(b"\x1b[15~".to_vec()));
        assert_eq!(n(Named::F12), Some(b"\x1b[24~".to_vec()));
        assert_eq!(
            bytes(Key::Named(Named::Tab), None, Modifiers::SHIFT),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(n(Named::Shift), None);
    }

    #[test]
    fn mouse_sgr_and_legacy() {
        let sgr = Modes {
            sgr_mouse: true,
            mouse_report: true,
            ..Modes::default()
        };
        assert_eq!(
            mouse_report(MouseButton::Left, true, 0, 0, Modifiers::empty(), &sgr),
            Some(b"\x1b[<0;1;1M".to_vec())
        );
        assert_eq!(
            mouse_report(MouseButton::Left, false, 9, 4, Modifiers::empty(), &sgr),
            Some(b"\x1b[<0;10;5m".to_vec())
        );
        assert_eq!(
            mouse_report(MouseButton::WheelUp, true, 1, 1, Modifiers::CTRL, &sgr),
            Some(b"\x1b[<80;2;2M".to_vec())
        );
        let legacy = Modes::default();
        assert_eq!(
            mouse_report(MouseButton::Left, true, 0, 0, Modifiers::empty(), &legacy),
            Some(vec![0x1b, b'[', b'M', 32, 33, 33])
        );
        assert_eq!(
            mouse_report(MouseButton::Left, true, 300, 0, Modifiers::empty(), &legacy),
            None
        );
    }

    #[test]
    fn kitty_keyboard_tells_apart_what_the_old_encoding_cannot() {
        let modes = Modes {
            kitty_disambiguate: true,
            bracketed_paste: true,
            ..Modes::default()
        };
        let send = |k, text, m| key_bytes(&k, text, m, &modes).expect("bytes");
        let named = |n, m| send(Key::Named(n), None, m);
        assert_eq!(named(Named::Escape, Modifiers::empty()), b"\x1b[27u");
        assert_eq!(named(Named::Enter, Modifiers::empty()), b"\r");
        assert_eq!(named(Named::Enter, Modifiers::SHIFT), b"\x1b[13;2u");
        assert_eq!(named(Named::Tab, Modifiers::empty()), b"\t");
        assert_eq!(named(Named::Tab, Modifiers::CTRL), b"\x1b[9;5u");
        assert_eq!(named(Named::Backspace, Modifiers::CTRL), b"\x1b[127;5u");
        assert_eq!(named(Named::ArrowUp, Modifiers::empty()), b"\x1b[A");
        assert_eq!(named(Named::F3, Modifiers::SHIFT), b"\x1b[13;2~");
        // Ctrl+I and Tab are one byte in the old encoding.
        assert_eq!(send(ch("i"), None, Modifiers::CTRL), b"\x1b[105;5u");
        assert_eq!(
            send(ch("a"), None, Modifiers::ALT | Modifiers::SHIFT),
            b"\x1b[97;4u"
        );
        assert_eq!(send(ch("a"), Some("A"), Modifiers::SHIFT), b"A");
        assert_eq!(send(ch("ж"), Some("ж"), Modifiers::empty()), "ж".as_bytes());

        let all = Modes {
            kitty_all_keys: true,
            ..Modes::default()
        };
        let got = key_bytes(&ch("a"), Some("a"), Modifiers::empty(), &all);
        assert_eq!(got.as_deref(), Some(&b"\x1b[97u"[..]));
    }
}
