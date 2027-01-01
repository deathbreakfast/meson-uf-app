//! Spotlight steps for a file's page at `/meson/files/:id`.

use leptos::prelude::*;
use uf_help_macros::help_spotlight_step;

use super::help_stack;

/// Open in its app.
#[help_spotlight_step(
    route = "/meson/files/:id",
    feature_highlight = "meson-file-open",
    title = "Open it where it belongs",
    spotlight = "meson-file-open",
    position = "bottom",
    order = 10
)]
#[component]
pub fn MesonFileOpenHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-file-open",
        "This takes you to the file in the app that uploaded it. It stays off until the virus check finishes.",
        None,
        &[],
    )
}

/// Download and Delete.
#[help_spotlight_step(
    route = "/meson/files/:id",
    feature_highlight = "meson-file-download",
    title = "Download or delete",
    spotlight = "meson-file-download",
    position = "bottom",
    order = 20
)]
#[component]
pub fn MesonFileDownloadHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-file-download",
        "Download saves the original file. Delete, next to it, removes it from storage for good, and the app that uploaded it may refuse with a reason.",
        None,
        &[],
    )
}

/// The scan badge.
#[help_spotlight_step(
    route = "/meson/files/:id",
    feature_highlight = "meson-file-scan",
    title = "Virus check",
    spotlight = "meson-file-scan-badge",
    position = "bottom",
    order = 30
)]
#[component]
pub fn MesonFileScanHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-file-scan",
        "Every upload is checked before anyone can use it.",
        None,
        &[
            "Scanning: preview, download and Open turn on when the check ends.",
            "Quarantined: the scan flagged it. Meson keeps it locked, and you can only delete it.",
        ],
    )
}
