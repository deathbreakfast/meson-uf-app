//! Spotlight steps for My Files at `/meson`.

use leptos::prelude::*;
use uf_help_macros::help_spotlight_step;

use super::help_stack;

/// Search and type-ahead.
#[help_spotlight_step(
    route = "/meson",
    feature_highlight = "meson-search",
    title = "Find a file",
    spotlight = "meson-file-search",
    position = "bottom",
    order = 10
)]
#[component]
pub fn MesonSearchHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-search",
        "Type part of a name and matching files appear under the box. Pick one to open it, or press Enter to filter the whole list.",
        None,
        &[],
    )
}

/// Filters button.
#[help_spotlight_step(
    route = "/meson",
    feature_highlight = "meson-filters",
    title = "Narrow the list",
    spotlight = "meson-filters-open",
    position = "bottom",
    order = 20
)]
#[component]
pub fn MesonFiltersHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-filters",
        "Filter by app, type, size or upload date. Each filter you apply becomes a tag you can dismiss.",
        Some("The address bar keeps your filters, so you can link a filtered list."),
        &[],
    )
}

/// Group by.
#[help_spotlight_step(
    route = "/meson",
    feature_highlight = "meson-group-by",
    title = "Group the list",
    spotlight = "meson-group-by",
    position = "bottom",
    order = 30
)]
#[component]
pub fn MesonGroupByHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-group-by",
        "Group files by the app that holds them or by the month you uploaded them, with a count and size for each group.",
        None,
        &[],
    )
}

/// The storage line.
#[help_spotlight_step(
    route = "/meson",
    feature_highlight = "meson-storage-line",
    title = "What you're using",
    spotlight = "my-files-storage-summary",
    position = "top",
    order = 40
)]
#[component]
pub fn MesonStorageLineHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-storage-line",
        "This line is your total use and an estimated monthly cost. Storage shows where it comes from and which files are biggest.",
        None,
        &[],
    )
}

/// Selection bar, once rows are selected.
#[help_spotlight_step(
    route = "/meson",
    feature_highlight = "meson-selection",
    title = "Act on several files",
    spotlight = "meson-selection-bar",
    position = "bottom",
    order = 50
)]
#[component]
pub fn MesonSelectionHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-selection",
        "Download zips the selected files; Delete removes them for good. Files still being scanned or flagged are left out of a zip.",
        Some("A large selection is zipped in the background, and you get a notification when it's ready."),
        &[],
    )
}
