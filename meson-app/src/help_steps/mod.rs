//! Help spotlight tour inventory for Meson routes.
//!
//! Each step is a `#[help_spotlight_step]` component registered into `uf-help`
//! inventory at link time. [`ensure_help_steps_linked`] is called from
//! [`crate::MesonRoutes`] so those submissions survive linking; a host that
//! copies the route tree calls it too.
//!
//! | Route pattern | Module | Steps |
//! |---------------|--------|-------|
//! | `/meson` | `my_files` | Search, Filters, Group by, the storage line, selecting rows |
//! | `/meson/files/:id` | `file_page` | Open in its app, Download and Delete, the scan badge |
//! | `/meson/storage` | `storage` | The stats, How this is worked out, Everyone, cost settings |
//!
//! Every step has a spotlight, and the player shows a step once its element is on
//! screen. That is how the selecting-rows step waits for a selection, and how the
//! Everyone and cost-settings steps stay away from people who don't hold
//! `StorageAdmin`.

mod file_page;
mod my_files;
mod storage;

use leptos::prelude::*;
use uf_product::components::{Body1, Caption1};
use uf_product::primitives::{Flex, FlexGap};

/// Shared step body: lead paragraph, optional detail, optional legend lines.
pub(crate) fn help_stack(
    testid: &'static str,
    lead: &'static str,
    detail: Option<&'static str>,
    legend: &'static [&'static str],
) -> impl IntoView {
    view! {
        <div data-testid=testid>
            <Flex vertical=true gap=FlexGap::Small>
                <Body1>{lead}</Body1>
                {detail.map(|d| view! { <Caption1>{d}</Caption1> })}
                {legend
                    .iter()
                    .copied()
                    .map(|line| view! { <Caption1>{line}</Caption1> })
                    .collect_view()}
            </Flex>
        </div>
    }
}

/// Force-link Meson Help spotlight inventory into the host binary.
///
/// Empty body; `#[help_spotlight_step]` submissions in child modules are retained
/// when this crate is linked and this function is called from routes or the host.
pub const fn ensure_help_steps_linked() {}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use std::collections::BTreeSet;

    /// Every help-step source, with its file name for failure messages.
    const HELP_STEP_SOURCES: [(&str, &str); 3] = [
        ("my_files.rs", include_str!("my_files.rs")),
        ("file_page.rs", include_str!("file_page.rs")),
        ("storage.rs", include_str!("storage.rs")),
    ];

    const ROUTES: &str = include_str!("../lib.rs");

    /// Page sources whose `id=` attributes a help module's targets may live in.
    fn page_files(module: &str) -> Vec<&'static str> {
        match module {
            "my_files.rs" => vec![
                include_str!("../pages/my_files/search.rs"),
                include_str!("../pages/my_files/filters.rs"),
                include_str!("../pages/my_files/grouped.rs"),
                include_str!("../pages/my_files/bulk.rs"),
                include_str!("../pages/my_files/mod.rs"),
            ],
            "file_page.rs" => vec![include_str!("../pages/file_detail.rs")],
            "storage.rs" => vec![
                include_str!("../pages/storage/mod.rs"),
                include_str!("../pages/storage/cards.rs"),
            ],
            _ => Vec::new(),
        }
    }

    /// One `#[help_spotlight_step]`: its route and optional spotlight id.
    struct Step {
        route: String,
        spotlight: Option<String>,
    }

    fn quoted(block: &str, key: &str) -> Option<String> {
        let rest = block.split(&format!("{key} = \"")).nth(1)?;
        Some(rest.split('"').next()?.to_string())
    }

    fn steps(src: &str) -> Vec<Step> {
        src.split("#[help_spotlight_step(")
            .skip(1)
            .filter_map(|chunk| {
                let block = chunk.split(")]").next()?;
                Some(Step {
                    route: quoted(block, "route")?,
                    spotlight: quoted(block, "spotlight"),
                })
            })
            .collect()
    }

    /// True when `src` has an element `id="target"`, not a `data-testid`.
    fn has_id(src: &str, target: &str) -> bool {
        let needle = format!("id=\"{target}\"");
        src.match_indices(&needle)
            .any(|(at, _)| !src[..at].ends_with("test"))
    }

    /// Route shape: no `/meson` prefix, every `:name` reduced to `:`.
    fn shape(route: &str) -> String {
        let route = route.strip_prefix("/meson").unwrap_or(route);
        let route = route.strip_prefix('/').unwrap_or(route);
        route
            .split('/')
            .map(|seg| if seg.starts_with(':') { ":" } else { seg })
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Shapes of every `path!("…")` in the route table.
    fn registered_shapes(routes: &str) -> BTreeSet<String> {
        routes
            .split("path!(\"")
            .skip(1)
            .filter_map(|chunk| chunk.split('"').next())
            .map(shape)
            .collect()
    }

    /// Err names the first step whose route is not registered.
    fn check_routes(sources: &[(&str, &str)], routes: &str) -> Result<(), String> {
        let known = registered_shapes(routes);
        for (file, src) in sources {
            for step in steps(src) {
                if !known.contains(&shape(&step.route)) {
                    return Err(format!("{file}: route {:?} is not registered", step.route));
                }
            }
        }
        Ok(())
    }

    /// Err names the first step with no target, a target missing from its page, or one
    /// repeated in a tour.
    fn check_targets(file: &str, src: &str, pages: &[&str]) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for step in steps(src) {
            let Some(target) = step.spotlight else {
                return Err(format!(
                    "{file}: a step on {:?} has no spotlight",
                    step.route
                ));
            };
            if !seen.insert((step.route.clone(), target.clone())) {
                return Err(format!("{file}: target {target:?} used twice in one tour"));
            }
            if !pages.iter().any(|page| has_id(page, &target)) {
                return Err(format!("{file}: target {target:?} has no id on its page"));
            }
        }
        Ok(())
    }

    #[test]
    fn help_step_routes_exist_in_route_table_happy() {
        check_routes(&HELP_STEP_SOURCES, ROUTES).expect("every help route is registered");
    }

    #[test]
    fn help_step_unknown_route_fails_sad() {
        let fixture = "#[help_spotlight_step(\n    route = \"/meson/nowhere/:id\",\n)]";
        let err = check_routes(&[("fixture.rs", fixture)], ROUTES).unwrap_err();
        assert!(err.contains("not registered"), "{err}");
    }

    #[test]
    fn help_step_targets_exist_on_their_page_happy() {
        for (file, src) in HELP_STEP_SOURCES {
            let pages = page_files(file);
            assert!(!pages.is_empty(), "{file} has no page mapping");
            check_targets(file, src, &pages).expect("targets exist on their page");
        }
    }

    #[test]
    fn help_step_bogus_target_fails_sad() {
        let fixture =
            "#[help_spotlight_step(\n    route = \"/meson\",\n    spotlight = \"meson-bogus\",\n)]";
        let page = "<div data-testid=\"meson-bogus\">";
        let err = check_targets("fixture.rs", fixture, &[page]).unwrap_err();
        assert!(err.contains("no id"), "a testid alone is not an id: {err}");
    }

    #[test]
    fn help_step_without_spotlight_fails_sad() {
        let fixture = "#[help_spotlight_step(\n    route = \"/meson\",\n)]";
        let err = check_targets("fixture.rs", fixture, &[""]).unwrap_err();
        assert!(err.contains("no spotlight"), "{err}");
    }

    #[test]
    fn help_step_duplicate_target_in_tour_fails_sad() {
        let one = "#[help_spotlight_step(\n    route = \"/meson\",\n    spotlight = \"a\",\n)]\n";
        let fixture = format!("{one}{one}");
        let err = check_targets("fixture.rs", &fixture, &["<div id=\"a\">"]).unwrap_err();
        assert!(err.contains("twice"), "{err}");
    }

    /// Tours stay short: at most five steps per route.
    #[test]
    fn help_step_tours_stay_short_happy() {
        for (file, src) in HELP_STEP_SOURCES {
            let n = steps(src).len();
            assert!(n <= 5, "{file} has {n} steps, limit 5");
        }
    }
}
