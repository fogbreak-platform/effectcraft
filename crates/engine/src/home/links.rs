//! Community and project links (shown in Help ▸, the About dialog, and the start screen).

pub const APP_NAME: &str = "Fogbreak Effect";
pub const APP_SLUG: &str = "fogbreak-effect";
pub const DISCORD: &str = "https://fogbreak.io";
pub const WEBSITE: &str = "https://fogbreak.io";
pub const APP_PAGE: &str = "https://fogbreak.io/effect";
pub const GITHUB: &str = "https://github.com/fogbreak-platform/fogbreak-effect";
pub const ISSUES: &str = "https://github.com/fogbreak-platform/fogbreak-effect/issues";

/// Sibling apps: (name, slug).
pub const SIBLINGS: &[(&str, &str)] = &[
    ("Fogbreak Photo", "fogbreak-photo"),
    ("Fogbreak Vector", "fogbreak-vector"),
    ("Fogbreak Film", "fogbreak-film"),
    ("Fogbreak Light", "fogbreak-light"),
    ("Fogbreak PDF", "fogbreak-pdf"),
    ("Fogbreak Design", "fogbreak-design"),
];

pub fn github_of(slug: &str) -> String {
    format!("https://github.com/fogbreak-platform/{slug}")
}
pub fn page_of(slug: &str) -> String {
    format!("https://fogbreak.io/{slug}")
}
