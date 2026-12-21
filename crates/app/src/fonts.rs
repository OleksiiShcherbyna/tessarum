//! The fonts installed on this computer, for the font picker in the settings.

use std::sync::OnceLock;

/// Well known families offered even though they are not fixed-width, if they are installed.
const ALSO: [&str; 6] = [
    "Ubuntu",
    "Arial",
    "Helvetica",
    "Verdana",
    "Tahoma",
    "Segoe UI",
];

/// Family names worth offering for the terminal: every fixed-width family found, plus the
/// well known ones above. Sorted, without repeats. Read from the system once.
pub fn installed() -> &'static [String] {
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut names = std::collections::BTreeSet::new();
        // The window's own font system already read every installed font; ask it instead of
        // reading them all a second time.
        if let Ok(mut system) = iced::advanced::graphics::text::font_system().write() {
            for face in system.raw().db().faces() {
                let Some((family, _)) = face.families.first() else {
                    continue;
                };
                if face.monospaced || ALSO.contains(&family.as_str()) {
                    names.insert(family.clone());
                }
            }
        }
        names.into_iter().collect()
    })
}

/// Starts reading the installed fonts on a thread of its own, so the work overlaps with creating
/// the window and loading the settings instead of holding up the first tab.
pub fn warm_up() {
    let _ = std::thread::Builder::new()
        .name("tessarum-fonts".into())
        .spawn(|| {
            let _ = iced::advanced::graphics::text::font_system();
        });
}
