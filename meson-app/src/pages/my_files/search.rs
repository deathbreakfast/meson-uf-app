//! Search by file name with type-ahead: after two characters a menu offers up
//! to three names and "See all N files named …". Enter, or picking an entry,
//! runs the search on the server.

use std::time::Duration;

use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use uf_product::primitives::{
    AutoComplete, AutoCompleteAppearance, AutoCompleteEvents, AutoCompleteOption,
};

use super::state::ListState;
use crate::pages::storage::format::format_count;
use crate::server::{suggest_file_names, NameSuggestions, SUGGEST_MIN_CHARS};

/// Wait this long after the last key before asking for suggestions.
const SUGGEST_DEBOUNCE: Duration = Duration::from_millis(150);

/// "See all 3,402 files named “receipt”".
#[must_use]
pub fn see_all_label(total: u64, typed: &str) -> String {
    let noun = if total == 1 { "file" } else { "files" };
    format!(
        "See all {} {noun} named “{typed}”",
        format_count(i64::try_from(total).unwrap_or(i64::MAX))
    )
}

/// The search box. Typing only changes the box; the list changes when the
/// search runs.
#[component]
pub fn FileSearch(
    /// The list's state from the URL.
    state: Memo<ListState>,
    /// Navigate to another state.
    set_state: Callback<ListState>,
) -> impl IntoView {
    let draft = RwSignal::new(state.with_untracked(|s| s.filters.q.clone()));
    // Clear search and the back button change the URL; follow them.
    Effect::new(move |prev: Option<String>| {
        let q = state.with(|s| s.filters.q.clone());
        if prev.is_some_and(|p| p != q) {
            draft.set(q.clone());
        }
        q
    });

    // Suggestions for `for_text`; empty until two characters are typed.
    let suggestions = RwSignal::new(NameSuggestions::default());
    let for_text = RwSignal::new(String::new());
    let timer = StoredValue::new(None::<TimeoutHandle>);
    Effect::new(move |_| {
        let text = draft.get().trim().to_string();
        if let Some(handle) = timer.get_value() {
            handle.clear();
        }
        if text.chars().count() < SUGGEST_MIN_CHARS {
            for_text.set(String::new());
            suggestions.set(NameSuggestions::default());
            return;
        }
        let handle = set_timeout_with_handle(
            move || {
                spawn_local(async move {
                    if let Ok(found) = suggest_file_names(text.clone()).await {
                        // A later key wins over a slow answer.
                        if draft.get_untracked().trim() == text {
                            suggestions.set(found);
                            for_text.set(text);
                        }
                    }
                });
            },
            SUGGEST_DEBOUNCE,
        )
        .ok();
        timer.set_value(handle);
    });

    let run = move |text: String| {
        let text = text.trim().to_string();
        let current = state.get_untracked();
        if current.filters.q != text {
            let mut filters = current.filters.clone();
            filters.q = text;
            set_state.run(current.with_filters(filters));
        }
    };
    let on_keydown = move |e: KeyboardEvent| {
        if e.key() == "Enter" {
            run(draft.get_untracked());
        }
    };

    view! {
        <div id="meson-file-search" data-testid="meson-file-search" on:keydown=on_keydown>
            <AutoComplete
                bind=draft
                appearance=AutoCompleteAppearance::with_placeholder("Search file names")
                events=AutoCompleteEvents { on_select: Some((move |value: String| run(value)).into()) }
            >
                {move || {
                    let typed = for_text.get();
                    if typed.is_empty() {
                        return None;
                    }
                    let found = suggestions.get();
                    let names = found
                        .names
                        .into_iter()
                        .map(|name| {
                            view! {
                                <AutoCompleteOption value=name.clone()>
                                    <span data-testid="meson-search-suggestion">{name}</span>
                                </AutoCompleteOption>
                            }
                        })
                        .collect_view();
                    Some(view! {
                        {names}
                        <AutoCompleteOption value=typed.clone()>
                            <span data-testid="meson-search-see-all">{see_all_label(found.total, &typed)}</span>
                        </AutoCompleteOption>
                    })
                }}
            </AutoComplete>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn see_all_reads_like_the_design() {
        assert_eq!(
            see_all_label(3_402, "receipt"),
            "See all 3,402 files named “receipt”"
        );
        assert_eq!(see_all_label(1, "lease"), "See all 1 file named “lease”");
    }
}
