//! Spotlight steps for Storage at `/meson/storage`. The last two steps point at
//! elements only site owners get, so members never see them.

use leptos::prelude::*;
use uf_help_macros::help_spotlight_step;

use super::help_stack;

/// The stat cards.
#[help_spotlight_step(
    route = "/meson/storage",
    feature_highlight = "meson-storage-stats",
    title = "Your storage",
    spotlight = "storage-stats",
    position = "bottom",
    order = 10
)]
#[component]
pub fn MesonStorageStatsHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-storage-stats",
        "These figures come from a daily count of your files, so today's uploads can be missing until the next run.",
        Some("The change figure compares today with 30 days ago."),
        &[],
    )
}

/// How this is worked out.
#[help_spotlight_step(
    route = "/meson/storage",
    feature_highlight = "meson-storage-how",
    title = "It's an estimate",
    spotlight = "storage-how",
    position = "top",
    order = 20
)]
#[component]
pub fn MesonStorageHowHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-storage-how",
        "The cost is your size times the copies kept times the site's price per GB a month. It isn't a bill.",
        None,
        &[],
    )
}

/// The Everyone tab, for site owners.
#[help_spotlight_step(
    route = "/meson/storage",
    feature_highlight = "meson-storage-everyone",
    title = "Everyone's storage",
    spotlight = "storage-everyone-tab",
    position = "bottom",
    order = 30
)]
#[component]
pub fn MesonStorageEveryoneHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-storage-everyone",
        "Site owners see totals for the whole site, use by app and by person, and the last daily run, which can be run now.",
        None,
        &[],
    )
}

/// Cost settings, for site owners on the Everyone tab.
#[help_spotlight_step(
    route = "/meson/storage",
    feature_highlight = "meson-storage-settings",
    title = "Cost settings",
    spotlight = "storage-change-settings",
    position = "bottom",
    order = 40
)]
#[component]
pub fn MesonStorageSettingsHelp() -> impl IntoView {
    help_stack(
        "help-step-meson-storage-settings",
        "Set how many copies the storage keeps and the price per GB a month. Every member's estimate uses these.",
        None,
        &[],
    )
}
