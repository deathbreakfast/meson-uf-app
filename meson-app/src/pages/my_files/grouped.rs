//! My Files grouped by app or by month: a Group by Select kept in the URL,
//! and an Accordion with one item per group, its count and size, its first
//! rows (fetched when the item opens) and a "See all" link that applies the
//! group's filter to the paged list.

use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::task::spawn_local;
use uf_product::components::{Caption1, SpacingSize};
use uf_product::primitives::{
    Accordion, AccordionHeader, AccordionItem, Flex, FlexAlign, FlexWrap, Link, Select,
    SkeletonItem, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Timestamp,
};

use super::filters::FilterBar;
use super::row_menu::{RowFile, RowMenu};
use super::search::FileSearch;
use super::state::ListState;
use super::table::EmptyList;
use crate::components::{DeleteTarget, ErrorBar, ScanBadge};
use crate::format::type_label;
use crate::pages::storage::format::{file_href, format_bytes, format_count};
use crate::server::{
    group_my_files, list_my_files, month_days, AppLabel, FileGroup, GroupBy, MyFileListRow,
    MyFilesFilters, MyFilesQuery, ScanState,
};

/// Rows an open group shows before "See all".
const GROUP_ROWS: u32 = 5;

/// Placeholder groups while the first answer loads.
const SKELETON_GROUPS: usize = 3;

/// The list's filters narrowed to one group: its app, or its month (inside
/// any date range already set).
#[must_use]
pub fn group_filters(filters: &MyFilesFilters, by: GroupBy, key: &str) -> MyFilesFilters {
    let mut next = filters.clone();
    match by {
        GroupBy::App => next.apps = vec![key.to_string()],
        GroupBy::Month => {
            if let Some((first, last)) = month_days(key) {
                next.from = Some(filters.from.map_or(first, |f| f.max(first)));
                next.to = Some(filters.to.map_or(last, |t| t.min(last)));
            }
        }
    }
    next
}

/// "Finance · 9,812 files · 14.1 GB".
#[must_use]
pub fn group_heading(group: &FileGroup) -> String {
    let n = format_count(i64::try_from(group.files).unwrap_or(i64::MAX));
    let noun = if group.files == 1 { "file" } else { "files" };
    format!(
        "{} · {n} {noun} · {}",
        group.label,
        format_bytes(group.bytes)
    )
}

/// "See all 9,812 in Finance" or "See all 214 from November".
#[must_use]
pub fn see_all_label(group: &FileGroup, by: GroupBy) -> String {
    let n = format_count(i64::try_from(group.files).unwrap_or(i64::MAX));
    match by {
        GroupBy::App => format!("See all {n} in {}", group.label),
        GroupBy::Month => {
            let month = group.month_days().map_or_else(
                || group.label.clone(),
                |(first, _)| first.format("%B").to_string(),
            );
            format!("See all {n} from {month}")
        }
    }
}

/// "Group by" and its Select (None, App, Month).
#[component]
pub fn GroupBySelect(
    /// The list's state from the URL.
    state: Memo<ListState>,
    /// Navigate to another state.
    set_state: Callback<ListState>,
) -> impl IntoView {
    let value = RwSignal::new(String::new());
    // URL → Select.
    Effect::new(move |_| {
        let want = state.with(|s| s.group.map(|g| g.slug().to_string()).unwrap_or_default());
        if value.get_untracked() != want {
            value.set(want);
        }
    });
    // Select → URL.
    Effect::new(move |_| {
        let picked = GroupBy::from_slug(&value.get());
        let current = state.get_untracked();
        if current.group != picked {
            set_state.run(current.with_group(picked));
        }
    });

    view! {
        <div data-testid="meson-group-by">
            <Flex align=FlexAlign::Center gap=SpacingSize::Size80.flex_gap()>
                <Caption1>"Group by"</Caption1>
                <Select bind=value aria_label="Group by">
                    <option value="">"None"</option>
                    {GroupBy::ALL
                        .into_iter()
                        .map(|g| view! { <option value=g.slug()>{g.label()}</option> })
                        .collect_view()}
                </Select>
            </Flex>
        </div>
    }
}

/// The grouped view: toolbar, then one Accordion item per group.
#[component]
pub fn GroupedFiles(
    /// The list's state from the URL (its `group` is set).
    state: Memo<ListState>,
    /// Navigate to another state.
    set_state: Callback<ListState>,
    /// Changes when the files change (Photon, or a delete here).
    #[prop(into)]
    refresh: Signal<u64>,
    /// Ask to delete a file from a row's menu.
    on_delete: Callback<DeleteTarget>,
    /// Set when a download from a row menu failed.
    download_failed: RwSignal<bool>,
) -> impl IntoView {
    let groups = RwSignal::new(None::<Vec<FileGroup>>);
    let apps = RwSignal::new(Vec::<AppLabel>::new());
    let error = RwSignal::new(None::<ServerFnError>);
    let retry = RwSignal::new(0_u32);
    let open = RwSignal::new(HashSet::<String>::new());
    let rows = RwSignal::new(HashMap::<String, Vec<MyFileListRow>>::new());
    let asked = StoredValue::new(HashSet::<String>::new());
    let generation = StoredValue::new(0_u64);
    let downloading = RwSignal::new(false);
    let key = Memo::new(move |_| state.with(|s| (s.filters.clone(), s.group)));

    // Browser only: the groups for the search, filters and grouping.
    Effect::new(move |prev: Option<(MyFilesFilters, Option<GroupBy>)>| {
        let current = key.get();
        let _ = refresh.get();
        let _ = retry.get();
        let changed = prev.as_ref() != Some(&current);
        let (filters, group) = current.clone();
        let Some(by) = group else {
            return current;
        };
        let gen = generation.get_value() + 1;
        generation.set_value(gen);
        if changed {
            groups.set(None);
        }
        spawn_local(async move {
            let answer = group_my_files(filters, by).await;
            if generation.get_value() != gen {
                return;
            }
            rows.set(HashMap::new());
            asked.set_value(HashSet::new());
            match answer {
                Ok(found) => {
                    let keys: HashSet<String> =
                        found.groups.iter().map(|g| g.key.clone()).collect();
                    // Keep what's open across a refresh; a new grouping opens its first group.
                    open.update(|o| {
                        if changed {
                            o.clear();
                        }
                        o.retain(|k| keys.contains(k));
                        if o.is_empty() {
                            if let Some(first) = found.groups.first() {
                                o.insert(first.key.clone());
                            }
                        }
                    });
                    apps.set(found.filtered_apps);
                    groups.set(Some(found.groups));
                    error.set(None);
                }
                Err(e) => {
                    groups.set(Some(Vec::new()));
                    error.set(Some(e));
                }
            }
        });
        current
    });

    // Fetch an open group's first rows once.
    Effect::new(move |_| {
        let wanted = open.get();
        let Some(found) = groups.get() else {
            return;
        };
        let (filters, sort, desc, by) =
            state.with_untracked(|s| (s.filters.clone(), s.sort, s.desc, s.group));
        let Some(by) = by else {
            return;
        };
        let gen = generation.get_value();
        for group in found.iter().filter(|g| wanted.contains(&g.key)) {
            if asked.with_value(|a| a.contains(&group.key)) {
                continue;
            }
            asked.update_value(|a| {
                a.insert(group.key.clone());
            });
            let query = MyFilesQuery {
                filters: group_filters(&filters, by, &group.key),
                sort,
                desc,
                page: 0,
                page_size: GROUP_ROWS,
                cursor: None,
            };
            let group_key = group.key.clone();
            spawn_local(async move {
                let answer = list_my_files(query).await;
                if generation.get_value() != gen {
                    return;
                }
                let found = answer.map(|p| p.rows).unwrap_or_default();
                rows.update(|r| {
                    r.insert(group_key, found);
                });
            });
        }
    });

    let accordion = move || {
        let found = groups.get()?;
        let by = state.with_untracked(|s| s.group)?;
        if found.is_empty() {
            return None;
        }
        let items = found
            .into_iter()
            .map(|group| {
                let key = group.key.clone();
                let href = state.with_untracked(|s| {
                    s.with_group(None)
                        .with_filters(group_filters(&s.filters, by, &key))
                        .href()
                });
                let heading = group_heading(&group);
                let see_all = see_all_label(&group, by);
                let rows_key = key.clone();
                let header_key = key.clone();
                let panel_key = key.clone();
                let group_rows = move || rows.with(|r| r.get(&rows_key).cloned());
                view! {
                    <AccordionItem value=key>
                        <AccordionHeader slot>
                            <span data-testid="meson-group-header" data-group=header_key>{heading}</span>
                        </AccordionHeader>
                        <div data-testid="meson-group" data-group=panel_key>
                            <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                                {move || match group_rows() {
                                    None => view! { <SkeletonItem /> }.into_any(),
                                    Some(list) => view! {
                                        <GroupRows rows=list on_delete=on_delete downloading=downloading download_failed=download_failed />
                                    }
                                    .into_any(),
                                }}
                                <span data-testid="meson-group-see-all"><Link href=href>{see_all}</Link></span>
                            </Flex>
                        </div>
                    </AccordionItem>
                }
            })
            .collect_view();
        Some(view! {
            <Accordion open_items=open multiple=true collapsible=true>
                {items}
            </Accordion>
        })
    };
    let loading = move || groups.with(Option::is_none);
    let empty = move || groups.with(|g| g.as_ref().is_some_and(Vec::is_empty));

    view! {
        <Show when=move || error.with(Option::is_some)>
            {move || error.get().map(|e| view! {
                <ErrorBar
                    error=e
                    what="your files"
                    on_retry=Callback::new(move |()| retry.update(|n| *n += 1))
                />
            })}
        </Show>
        <div data-testid="meson-grouped" data-loading=move || loading().to_string()>
            <Flex vertical=true gap=SpacingSize::Size160.flex_gap()>
                <Flex align=FlexAlign::Center wrap=FlexWrap::Wrap gap=SpacingSize::Size120.flex_gap()>
                    <FileSearch state=state set_state=set_state />
                    <FilterBar state=state set_state=set_state apps=apps />
                    <GroupBySelect state=state set_state=set_state />
                </Flex>
                <Show when=loading>
                    {(0..SKELETON_GROUPS).map(|_| view! { <SkeletonItem /> }).collect_view()}
                </Show>
                <Show when=empty>
                    <EmptyList state=state set_state=set_state error=error />
                </Show>
                {accordion}
            </Flex>
        </div>
    }
}

/// An open group's first rows.
#[component]
fn GroupRows(
    rows: Vec<MyFileListRow>,
    on_delete: Callback<DeleteTarget>,
    downloading: RwSignal<bool>,
    download_failed: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHeaderCell>"Name"</TableHeaderCell>
                    <TableHeaderCell>"App"</TableHeaderCell>
                    <TableHeaderCell>"Type"</TableHeaderCell>
                    <TableHeaderCell>"Size"</TableHeaderCell>
                    <TableHeaderCell>"Scan"</TableHeaderCell>
                    <TableHeaderCell>"Uploaded"</TableHeaderCell>
                    <TableHeaderCell>""</TableHeaderCell>
                </TableRow>
            </TableHeader>
            <TableBody>
                {rows
                    .into_iter()
                    .map(|row| {
                        let file = RowFile {
                            id: row.id.clone(),
                            file_name: row.file_name.clone(),
                            app_name: row.app_name.clone(),
                            size_bytes: row.size_bytes,
                            scan: ScanState::from_status(&row.file_status),
                        };
                        view! {
                            <TableRow>
                                <TableCell>
                                    <span data-testid="meson-group-file"><Link href=file_href(&row.id)>{row.file_name.clone()}</Link></span>
                                </TableCell>
                                <TableCell>{row.app_name.clone()}</TableCell>
                                <TableCell>{type_label(&row.mime_type)}</TableCell>
                                <TableCell>{format_bytes(row.size_bytes)}</TableCell>
                                <TableCell><ScanBadge status=row.file_status.clone() /></TableCell>
                                <TableCell><Timestamp value=row.uploaded_at.to_rfc3339() /></TableCell>
                                <TableCell>
                                    <RowMenu
                                        file=file
                                        on_delete=on_delete
                                        downloading=downloading
                                        download_failed=download_failed
                                    />
                                </TableCell>
                            </TableRow>
                        }
                    })
                    .collect_view()}
            </TableBody>
        </Table>
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use chrono::NaiveDate;

    use super::*;

    fn group(key: &str, label: &str, files: u64) -> FileGroup {
        FileGroup {
            key: key.into(),
            label: label.into(),
            files,
            bytes: 14_100_000_000,
        }
    }

    #[test]
    fn labels_read_like_the_design() {
        let finance = group("finance_receipt_file", "Finance", 9_812);
        assert_eq!(group_heading(&finance), "Finance · 9,812 files · 14.1 GB");
        assert_eq!(
            see_all_label(&finance, GroupBy::App),
            "See all 9,812 in Finance"
        );
        let november = group("2026-11", "November 2026", 214);
        assert_eq!(
            see_all_label(&november, GroupBy::Month),
            "See all 214 from November"
        );
    }

    #[test]
    fn see_all_applies_the_groups_filter() {
        let base = MyFilesFilters {
            q: "rec".into(),
            ..MyFilesFilters::default()
        };
        let app = group_filters(&base, GroupBy::App, "receipt_scan");
        assert_eq!(app.apps, vec!["receipt_scan".to_string()]);
        assert_eq!(app.q, "rec");

        let month = group_filters(&base, GroupBy::Month, "2026-03");
        assert_eq!(month.from, NaiveDate::from_ymd_opt(2026, 3, 1));
        assert_eq!(month.to, NaiveDate::from_ymd_opt(2026, 3, 31));

        // Inside a date range already set, the range wins where it's narrower.
        let ranged = MyFilesFilters {
            from: NaiveDate::from_ymd_opt(2026, 3, 10),
            ..MyFilesFilters::default()
        };
        let narrowed = group_filters(&ranged, GroupBy::Month, "2026-03");
        assert_eq!(narrowed.from, NaiveDate::from_ymd_opt(2026, 3, 10));
        assert_eq!(narrowed.to, NaiveDate::from_ymd_opt(2026, 3, 31));

        let href = ListState {
            group: Some(GroupBy::App),
            ..ListState::default()
        }
        .with_group(None)
        .with_filters(group_filters(
            &MyFilesFilters::default(),
            GroupBy::App,
            "receipt_scan",
        ))
        .href();
        assert_eq!(href, "/meson?app=receipt_scan");
    }
}
