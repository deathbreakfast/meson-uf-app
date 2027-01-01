//! Filters: a button that opens an overlay drawer (App, Type, Size, Uploaded
//! range, Virus scan, each choice with how many files it keeps, and "Show N
//! files"), and a dismissible Tag per active filter.
//!
//! The drawer owns its counts: they load only while it's open and follow the
//! choices drafted in it, so opening it never refetches the list.

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::task::spawn_local;
use uf_product::components::{SpacingSize, Tag, TagAppearance, TagSize};
use uf_product::primitives::{
    Button, ButtonAppearance, Checkbox, DatePicker, DatetimeTimezone, DrawerBody, DrawerHeader,
    DrawerHeaderTitle, DrawerPosition, DrawerSize, Field, Flex, FlexAlign, FlexWrap,
    OrbitalDateTime, OverlayDrawer, Select,
};

use super::state::ListState;
use crate::pages::storage::format::format_count;
use crate::server::{
    count_my_files, AppLabel, FileKind, MyFileCounts, MyFilesFilters, ScanState, SizeBucket,
};
use crate::storage::view::app_display_name;

/// `Images (11,904)`.
fn with_count(label: &str, files: Option<u64>) -> String {
    match files {
        Some(n) => format!(
            "{label} ({})",
            format_count(i64::try_from(n).unwrap_or(i64::MAX))
        ),
        None => label.to_string(),
    }
}

/// "Show 9,812 files".
#[must_use]
pub fn show_label(total: Option<u64>) -> String {
    match total {
        Some(1) => "Show 1 file".to_string(),
        Some(n) => format!(
            "Show {} files",
            format_count(i64::try_from(n).unwrap_or(i64::MAX))
        ),
        None => "Show files".to_string(),
    }
}

/// One active filter: its Tag label and the state without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveFilter {
    /// Stable key for the Tag.
    pub key: String,
    /// What the Tag says.
    pub label: String,
    /// The list with this filter removed.
    pub without: ListState,
}

fn day(d: NaiveDate) -> String {
    d.format("%b %-d, %Y").to_string()
}

/// Every active drawer filter, in drawer order. `apps` names the File tables.
#[must_use]
pub fn active_filters(state: &ListState, apps: &[AppLabel]) -> Vec<ActiveFilter> {
    let f = &state.filters;
    let drop = |edit: &dyn Fn(&mut MyFilesFilters)| {
        let mut next = f.clone();
        edit(&mut next);
        state.with_filters(next)
    };
    let mut out = Vec::new();
    for table in &f.apps {
        let name = apps
            .iter()
            .find(|a| &a.table == table)
            .map_or_else(|| app_display_name(table), |a| a.app_name.clone());
        out.push(ActiveFilter {
            key: format!("app:{table}"),
            label: name,
            without: drop(&|n| n.apps.retain(|t| t != table)),
        });
    }
    for kind in &f.kinds {
        out.push(ActiveFilter {
            key: format!("type:{}", kind.slug()),
            label: kind.label().to_string(),
            without: drop(&|n| n.kinds.retain(|k| k != kind)),
        });
    }
    if let Some(size) = f.size {
        out.push(ActiveFilter {
            key: "size".into(),
            label: size.label().to_string(),
            without: drop(&|n| n.size = None),
        });
    }
    if let Some(from) = f.from {
        out.push(ActiveFilter {
            key: "from".into(),
            label: format!("Uploaded since {}", day(from)),
            without: drop(&|n| n.from = None),
        });
    }
    if let Some(to) = f.to {
        out.push(ActiveFilter {
            key: "to".into(),
            label: format!("Uploaded by {}", day(to)),
            without: drop(&|n| n.to = None),
        });
    }
    for scan in &f.scans {
        out.push(ActiveFilter {
            key: format!("scan:{}", scan.slug()),
            label: scan.label().to_string(),
            without: drop(&|n| n.scans.retain(|s| s != scan)),
        });
    }
    out
}

/// The Filters button, the drawer and the Tags for active filters.
#[component]
pub fn FilterBar(
    /// The list's state from the URL.
    state: Memo<ListState>,
    /// Navigate to another state.
    set_state: Callback<ListState>,
    /// Names of the apps the App filter picked.
    #[prop(into)]
    apps: Signal<Vec<AppLabel>>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let active = Memo::new(move |_| active_filters(&state.get(), &apps.get()));
    let button_label = move || match active.with(Vec::len) {
        0 => "Filters".to_string(),
        n => format!("Filters ({n})"),
    };

    view! {
        <Flex align=FlexAlign::Center wrap=FlexWrap::Wrap gap=SpacingSize::Size80.flex_gap()>
            <Button
                appearance=ButtonAppearance::Secondary
                icon=icondata::AiFilterOutlined
                attr:id="meson-filters-open"
                attr:data-testid="meson-filters-open"
                on_click=Callback::new(move |_| open.set(true))
            >
                {button_label}
            </Button>
            <For each=move || active.get() key=|a| a.key.clone() let:filter>
                {
                    let without = filter.without.clone();
                    view! {
                        <span data-testid="meson-filter-tag" data-filter=filter.key.clone()>
                            <Tag
                                appearance=TagAppearance::Outline
                                size=TagSize::Small
                                dismissible=true
                                dismiss_label=format!("Remove {}", filter.label)
                                on_dismiss=move |_| set_state.run(without.clone())
                            >
                                {filter.label.clone()}
                            </Tag>
                        </span>
                    }
                }
            </For>
        </Flex>
        <FiltersDrawer open=open state=state set_state=set_state />
    }
}

/// A checkbox bound to "is `value` in this list of the draft".
#[component]
fn ListChoice<T>(
    draft: RwSignal<MyFilesFilters>,
    value: T,
    pick: fn(&mut MyFilesFilters) -> &mut Vec<T>,
    #[prop(into)] label: Signal<String>,
    test_id: String,
) -> impl IntoView
where
    T: Clone + PartialEq + Send + Sync + 'static,
{
    let checked = RwSignal::new(false);
    let mine = value.clone();
    Effect::new(move |_| {
        let on = draft.with(|d| pick(&mut d.clone()).contains(&mine));
        if checked.get_untracked() != on {
            checked.set(on);
        }
    });
    let on_change = Callback::new(move |on: bool| {
        draft.update(|d| {
            let list = pick(d);
            list.retain(|v| v != &value);
            if on {
                list.push(value.clone());
            }
        });
    });
    view! {
        <span data-testid=test_id>
            <Checkbox checked=checked label=label on_change=on_change />
        </span>
    }
}

/// Date picker bound to one day of the draft.
#[component]
fn DayPicker(
    draft: RwSignal<MyFilesFilters>,
    pick: fn(&mut MyFilesFilters) -> &mut Option<NaiveDate>,
    label: &'static str,
) -> impl IntoView {
    let value = RwSignal::new(None::<OrbitalDateTime>);
    Effect::new(move |_| {
        let day = draft.with(|d| *pick(&mut d.clone()));
        let shown = value.get_untracked().map(|v| v.instant().date_naive());
        if shown != day {
            value.set(day.and_then(|d| OrbitalDateTime::from_naive_date(d, DatetimeTimezone::Utc)));
        }
    });
    Effect::new(move |_| {
        let day = value.get().map(|v| v.instant().date_naive());
        if draft.with_untracked(|d| *pick(&mut d.clone())) != day {
            draft.update(|d| *pick(d) = day);
        }
    });
    view! { <DatePicker bind=value attr:aria-label=label /> }
}

/// The drawer. Choices are a draft until "Show N files".
#[component]
fn FiltersDrawer(
    open: RwSignal<bool>,
    state: Memo<ListState>,
    set_state: Callback<ListState>,
) -> impl IntoView {
    let draft = RwSignal::new(MyFilesFilters::default());
    let counts = RwSignal::new(None::<MyFileCounts>);
    let generation = StoredValue::new(0_u64);

    // Each opening starts from the list as it is.
    Effect::new(move |_| {
        if open.get() {
            draft.set(state.get_untracked().filters);
        }
    });
    // Counts follow the draft while the drawer is open.
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        let filters = draft.get();
        let gen = generation.get_value() + 1;
        generation.set_value(gen);
        spawn_local(async move {
            let result = count_my_files(filters).await;
            if generation.get_value() == gen {
                counts.set(result.ok());
            }
        });
    });

    let count_of = move |find: &dyn Fn(&MyFileCounts) -> Option<u64>| {
        counts.with(|c| c.as_ref().and_then(find))
    };

    let size_value = RwSignal::new(String::new());
    Effect::new(move |_| {
        let want = draft.with(|d| d.size.map(|s| s.slug().to_string()).unwrap_or_default());
        if size_value.get_untracked() != want {
            size_value.set(want);
        }
    });
    Effect::new(move |_| {
        let picked = SizeBucket::from_slug(&size_value.get());
        if draft.with_untracked(|d| d.size) != picked {
            draft.update(|d| d.size = picked);
        }
    });

    let apply = Callback::new(move |_| {
        let current = state.get_untracked();
        let mut next = draft.get_untracked();
        next.q.clone_from(&current.filters.q);
        open.set(false);
        set_state.run(current.with_filters(next));
    });
    let clear = Callback::new(move |_| {
        draft.update(|d| {
            *d = MyFilesFilters {
                q: d.q.clone(),
                ..MyFilesFilters::default()
            };
        });
    });

    view! {
        <OverlayDrawer open=open position=DrawerPosition::Right size=DrawerSize::Small close_on_esc=true>
            <DrawerHeader>
                <DrawerHeaderTitle>"Filters"</DrawerHeaderTitle>
            </DrawerHeader>
            <DrawerBody>
                <div data-testid="meson-filters-drawer">
                    <Flex vertical=true gap=SpacingSize::Size240.flex_gap()>
                        <Field label="App">
                            <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                                <For
                                    each=move || counts.with(|c| c.as_ref().map(|c| c.apps.clone()).unwrap_or_default())
                                    key=|a| a.table.clone()
                                    let:app
                                >
                                    {
                                        let table = app.table.clone();
                                        let name = app.app_name.clone();
                                        let label = Signal::derive(move || {
                                            with_count(&name, count_of(&|c| c.apps.iter().find(|a| a.table == table).map(|a| a.files)))
                                        });
                                        view! {
                                            <ListChoice
                                                draft=draft
                                                value=app.table.clone()
                                                pick=|d| &mut d.apps
                                                label=label
                                                test_id=format!("meson-filter-app-{}", app.table)
                                            />
                                        }
                                    }
                                </For>
                            </Flex>
                        </Field>
                        <Field label="Type">
                            <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                                {FileKind::ALL
                                    .into_iter()
                                    .map(|kind| {
                                        let label = Signal::derive(move || {
                                            with_count(kind.label(), count_of(&|c| c.kinds.iter().find(|k| k.value == kind).map(|k| k.files)))
                                        });
                                        view! {
                                            <ListChoice
                                                draft=draft
                                                value=kind
                                                pick=|d| &mut d.kinds
                                                label=label
                                                test_id=format!("meson-filter-type-{}", kind.slug())
                                            />
                                        }
                                    })
                                    .collect_view()}
                            </Flex>
                        </Field>
                        <Field label="Size">
                            <div data-testid="meson-filter-size">
                                <Select bind=size_value aria_label="Size">
                                    <option value="">"Any size"</option>
                                    {SizeBucket::ALL
                                        .into_iter()
                                        .map(|bucket| {
                                            let text = move || {
                                                with_count(bucket.label(), count_of(&|c| c.sizes.iter().find(|s| s.value == bucket).map(|s| s.files)))
                                            };
                                            view! { <option value=bucket.slug()>{text}</option> }
                                        })
                                        .collect_view()}
                                </Select>
                            </div>
                        </Field>
                        <Field label="Uploaded">
                            <Flex wrap=FlexWrap::Wrap gap=SpacingSize::Size80.flex_gap()>
                                <DayPicker draft=draft pick=|d| &mut d.from label="From" />
                                <DayPicker draft=draft pick=|d| &mut d.to label="To" />
                            </Flex>
                        </Field>
                        <Field label="Virus scan">
                            <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                                {ScanState::ALL
                                    .into_iter()
                                    .map(|scan| {
                                        let label = Signal::derive(move || {
                                            with_count(scan.label(), count_of(&|c| c.scans.iter().find(|s| s.value == scan).map(|s| s.files)))
                                        });
                                        view! {
                                            <ListChoice
                                                draft=draft
                                                value=scan
                                                pick=|d| &mut d.scans
                                                label=label
                                                test_id=format!("meson-filter-scan-{}", scan.slug())
                                            />
                                        }
                                    })
                                    .collect_view()}
                            </Flex>
                        </Field>
                        <Flex gap=SpacingSize::Size80.flex_gap()>
                            <Button
                                appearance=ButtonAppearance::Primary
                                attr:data-testid="meson-filters-apply"
                                on_click=apply
                            >
                                {move || show_label(count_of(&|c| Some(c.total)))}
                            </Button>
                            <Button
                                appearance=ButtonAppearance::Subtle
                                attr:data-testid="meson-filters-clear"
                                on_click=clear
                            >
                                "Clear all"
                            </Button>
                        </Flex>
                    </Flex>
                </div>
            </DrawerBody>
        </OverlayDrawer>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_carry_counts() {
        assert_eq!(with_count("Images", Some(11_904)), "Images (11,904)");
        assert_eq!(with_count("Images", None), "Images");
        assert_eq!(show_label(Some(9_812)), "Show 9,812 files");
        assert_eq!(show_label(Some(1)), "Show 1 file");
    }

    #[test]
    fn each_active_filter_gets_a_tag_that_removes_it() {
        let state = ListState::default().with_filters(MyFilesFilters {
            q: "receipt".into(),
            apps: vec!["e2e_meson_file".into()],
            kinds: vec![FileKind::Pdf],
            size: Some(SizeBucket::Over1Mb),
            from: NaiveDate::from_ymd_opt(2026, 10, 1),
            to: None,
            scans: vec![ScanState::Quarantined],
        });
        let labels = [AppLabel {
            table: "e2e_meson_file".into(),
            app_name: "Meson test files".into(),
        }];
        let tags = active_filters(&state, &labels);
        let names: Vec<&str> = tags.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(
            names,
            [
                "Meson test files",
                "PDFs",
                "Over 1 MB",
                "Uploaded since Oct 1, 2026",
                "Quarantined"
            ]
        );
        let without_app = &tags[0].without;
        assert!(without_app.filters.apps.is_empty());
        assert_eq!(without_app.filters.q, "receipt", "the search stays");
        assert_eq!(without_app.filters.kinds, vec![FileKind::Pdf]);
    }

    #[test]
    fn unknown_app_tables_still_read_as_app_names() {
        let state = ListState::default().with_filters(MyFilesFilters {
            apps: vec!["receipt_scan".into()],
            ..MyFilesFilters::default()
        });
        assert_eq!(active_filters(&state, &[])[0].label, "Receipt scan");
    }
}
