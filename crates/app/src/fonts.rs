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
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut names = std::collections::BTreeSet::new();
        for face in db.faces() {
            let Some((family, _)) = face.families.first() else {
                continue;
            };
            if face.monospaced || ALSO.contains(&family.as_str()) {
                names.insert(family.clone());
            }
        }
        names.into_iter().collect()
    })
}
