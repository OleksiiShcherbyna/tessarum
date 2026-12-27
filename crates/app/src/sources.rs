//! The source of the screens, for the tests that read it.

/// `app.rs` and what was taken out of it.
pub const APP: &str = concat!(
    include_str!("app.rs"),
    include_str!("app/opening.rs"),
    include_str!("app/palette_run.rs"),
    include_str!("app/helpers.rs"),
    include_str!("app/assist.rs"),
    include_str!("app/input.rs"),
);

/// The settings and their pages.
pub const SETTINGS: &str = concat!(
    include_str!("settings_ui.rs"),
    include_str!("settings_ui/general.rs"),
    include_str!("settings_ui/connections.rs"),
);
