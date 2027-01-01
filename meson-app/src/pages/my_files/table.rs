//! The My Files DataTable: one server page at a time, sorted, searched and
//! filtered on the server, with a card list on narrow screens.
//!
//! The table renders once and stays mounted. A change to the URL state or a
//! Photon refresh fetches the page in the background and swaps the rows in, so
//! filtering, sorting, paging and selecting never drop the page into a
//! fallback. The rows already come in the server's order, so every column
//! compares as equal and the table keeps that order. Checked rows feed the
//! page's selection, which outlives the page they were checked on.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use leptos::prelude::*;
use leptos::task::spawn_local;
use uf_product::components::{
    Caption1, EmptyState, EmptyStateCallToAction, Paginator, SpacingSize,
};
use uf_product::primitives::{
    Button, ButtonAppearance, DataRecord, DataTable, DataTableColumnDef, DataTableEmptyView,
    DataTableEvents, DataTableFeatures, DataTableFooterSlot, DataTableHeaderChromeConfig,
    DataTableLoadingStyle, DataTableRowModel, DataTableSelectionMode, DataTableSort,
    DataTableToolbarSlot, DataValue, Flex, FlexAlign, FlexJustify, FlexWrap, Link, ListViewConfig,
    PagingMode, SortDirection, SortRule, Timestamp,
};

use super::bulk::{merge_page, page_selection, SelectedFile, Selection, SelectionBar};
use super::filters::FilterBar;
use super::grouped::GroupBySelect;
use super::row_menu::{RowFile, RowMenu};
use super::search::FileSearch;
use super::state::ListState;
use crate::components::{DeleteTarget, ErrorBar, ScanBadge};
use crate::format::type_label;
use crate::pages::storage::format::{file_href, format_bytes, format_count};
use crate::server::{
    list_my_files, AppLabel, MyFileListRow, MyFilesSort, ScanState, MY_FILES_PAGE_SIZE,
};

/// Below this table width the rows become cards.
const CARD_LIST_BELOW_PX: u32 = 720;

/// Skeleton rows while a page loads.
const SKELETON_ROWS: usize = 8;

/// `1–50 of 2,600 files`; `0 files` when nothing matched.
#[must_use]
pub fn range_label(page: u32, page_size: u32, total: u64) -> String {
    let noun = if total == 1 { "file" } else { "files" };
    let count = |n: u64| format_count(i64::try_from(n).unwrap_or(i64::MAX));
    let first = u64::from(page) * u64::from(page_size) + 1;
    if total == 0 || first > total {
        return format!("{} {noun}", count(total));
    }
    let last = (first + u64::from(page_size) - 1).min(total);
    format!(
        "{}–{} of {} {noun}",
        count(first),
        count(last),
        count(total)
    )
}

/// One row as the table holds it. Everything is text; the cells turn it back
/// into links, badges and times.
fn row_model(row: &MyFileListRow) -> DataTableRowModel {
    let cells = HashMap::from([
        ("name".to_string(), row.file_name.clone()),
        ("app".to_string(), row.app_name.clone()),
        ("type".to_string(), type_label(&row.mime_type)),
        ("size".to_string(), row.size_bytes.to_string()),
        ("scan".to_string(), row.file_status.clone()),
        ("uploaded".to_string(), row.uploaded_at.to_rfc3339()),
    ]);
    DataTableRowModel::from_text_cells(row.id.clone(), cells)
}

fn text(record: &DataRecord, field: &str) -> String {
    record
        .get(field)
        .map(DataValue::display_string)
        .unwrap_or_default()
}

fn size_of(record: &DataRecord) -> i64 {
    text(record, "size").parse().unwrap_or(0)
}

type CellView = Arc<dyn Fn(DataRecord) -> AnyView + Send + Sync>;

/// The columns. Sorting happens on the server, so every compare is equal.
fn columns(
    on_delete: Callback<DeleteTarget>,
    downloading: RwSignal<bool>,
    download_failed: RwSignal<bool>,
) -> Vec<DataTableColumnDef> {
    let keep_order = Callback::new(|(_, _): (DataValue, DataValue)| Ordering::Equal);
    let col = |field: &str, label: &str, view: CellView| {
        DataTableColumnDef::new(field, label)
            .with_cell_view(view)
            .with_compare_values(keep_order)
    };
    let name: CellView = Arc::new(|r: DataRecord| {
        let href = file_href(&r.id);
        let name = text(&r, "name");
        view! {
            <span data-testid="meson-file-link"><Link href=href>{name}</Link></span>
        }
        .into_any()
    });
    let app: CellView = Arc::new(|r: DataRecord| text(&r, "app").into_any());
    let kind: CellView = Arc::new(|r: DataRecord| text(&r, "type").into_any());
    let size: CellView = Arc::new(|r: DataRecord| {
        let bytes = size_of(&r);
        view! { <span data-testid="meson-file-size" data-bytes=bytes>{format_bytes(bytes)}</span> }
            .into_any()
    });
    let scan: CellView =
        Arc::new(|r: DataRecord| view! { <ScanBadge status=text(&r, "scan") /> }.into_any());
    let uploaded: CellView = Arc::new(|r: DataRecord| {
        view! { <span data-testid="meson-file-uploaded"><Timestamp value=text(&r, "uploaded") /></span> }
            .into_any()
    });
    let more: CellView = Arc::new(move |r: DataRecord| {
        let file = RowFile {
            id: r.id.clone(),
            file_name: text(&r, "name"),
            app_name: text(&r, "app"),
            size_bytes: size_of(&r),
            scan: ScanState::from_status(&text(&r, "scan")),
        };
        view! {
            <RowMenu
                file=file
                on_delete=on_delete
                downloading=downloading
                download_failed=download_failed
            />
        }
        .into_any()
    });
    vec![
        col("name", "Name", name),
        col("app", "App", app),
        col("type", "Type", kind),
        col("size", "Size", size),
        col("scan", "Scan", scan),
        col("uploaded", "Uploaded", uploaded),
        DataTableColumnDef::new("more", "")
            .with_cell_view(more)
            .with_sortable(false),
    ]
}

/// The table's sort model for the URL state.
fn sort_model(state: &ListState) -> DataTableSort {
    DataTableSort {
        items: vec![SortRule {
            field: state.sort.field().to_string(),
            direction: if state.desc {
                SortDirection::Desc
            } else {
                SortDirection::Asc
            },
        }],
    }
}

/// The URL state after a header click.
fn after_sort_click(state: &ListState, sort: &DataTableSort) -> ListState {
    match sort.items.first() {
        Some(rule) => state.with_sort(
            MyFilesSort::from_field(&rule.field).unwrap_or_default(),
            rule.direction == SortDirection::Desc,
        ),
        // A third click clears the sort: back to newest first.
        None => {
            let default = ListState::default();
            state.with_sort(default.sort, default.desc)
        }
    }
}

/// The list: toolbar, table or cards, and the paged footer.
#[component]
pub fn FilesTable(
    /// The list's state from the URL.
    state: Memo<ListState>,
    /// Navigate to another state.
    set_state: Callback<ListState>,
    /// Changes when the files change (Photon, or a delete here).
    #[prop(into)]
    refresh: Signal<u64>,
    /// Ask to delete a file.
    on_delete: Callback<DeleteTarget>,
    /// Set when a download from a row menu failed.
    download_failed: RwSignal<bool>,
    /// Checked files across pages.
    selection: RwSignal<Selection>,
    /// Open the Download dialog for the selection.
    on_download: Callback<()>,
    /// Open the Delete dialog for the selection.
    on_bulk_delete: Callback<()>,
) -> impl IntoView {
    let items = RwSignal::new(Vec::<DataTableRowModel>::new());
    let page_files = RwSignal::new(Vec::<SelectedFile>::new());
    let loading = RwSignal::new(true);
    let total = RwSignal::new(None::<u64>);
    let apps = RwSignal::new(Vec::<AppLabel>::new());
    let error = RwSignal::new(None::<ServerFnError>);
    let retry = RwSignal::new(0_u32);
    let downloading = RwSignal::new(false);

    // Next-page cursors by (query fingerprint, page), so Next and Previous
    // continue from where a page stopped instead of stepping from the start.
    let cursors = StoredValue::new(HashMap::<(String, u32), String>::new());
    let generation = StoredValue::new(0_u64);

    // Browser only: the server renders the skeleton.
    Effect::new(move |_| {
        let mut query = state.get().query();
        let _ = refresh.get();
        let _ = retry.get();
        let fingerprint = query.fingerprint();
        query.cursor = cursors.with_value(|c| c.get(&(fingerprint.clone(), query.page)).cloned());
        let gen = generation.get_value() + 1;
        generation.set_value(gen);
        loading.set(true);
        spawn_local(async move {
            let page_index = query.page;
            let result = list_my_files(query).await;
            if generation.get_value() != gen {
                return;
            }
            match result {
                Ok(page) => {
                    if let Some(next) = page.next_cursor.clone() {
                        cursors.update_value(|c| {
                            c.insert((fingerprint, page_index + 1), next);
                        });
                    }
                    page_files.set(page.rows.iter().map(SelectedFile::from).collect());
                    items.set(page.rows.iter().map(row_model).collect());
                    total.set(Some(page.total));
                    apps.set(page.filtered_apps);
                    error.set(None);
                }
                Err(e) => {
                    page_files.set(Vec::new());
                    items.set(Vec::new());
                    total.set(None);
                    error.set(Some(e));
                }
            }
            loading.set(false);
        });
    });

    let on_sort_change = Callback::new(move |sort: DataTableSort| {
        let current = state.get_untracked();
        let next = after_sort_click(&current, &sort);
        if next != current {
            set_state.run(next);
        }
    });

    // The table holds only this page's checks; the page holds the rest.
    let checked =
        Signal::derive(move || Some(selection.with(|s| page_files.with(|p| page_selection(s, p)))));
    let on_selection_change = Callback::new(move |ids: std::collections::HashSet<String>| {
        page_files.with_untracked(|p| selection.update(|s| merge_page(s, p, &ids)));
    });
    let any_selected = move || selection.with(|s| !s.is_empty());

    let list_view = ListViewConfig {
        actions_field: Some("more".to_string()),
        ..ListViewConfig::new("name")
            .with_secondary_fields(vec![
                "app".into(),
                "type".into(),
                "size".into(),
                "scan".into(),
                "uploaded".into(),
            ])
            .with_breakpoint_px(CARD_LIST_BELOW_PX)
    };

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
        <div data-testid="meson-files-table" data-loading=move || loading.get().to_string()>
            <DataTable
                items=items
                columns=columns(on_delete, downloading, download_failed)
                paging=PagingMode::None
                sortable=true
                sort=Signal::derive(move || Some(sort_model(&state.get())))
                selection_mode=DataTableSelectionMode::Multiselect
                selection=checked
                features=DataTableFeatures::LIST_VIEW
                list_view=list_view
                loading=loading
                loading_style=DataTableLoadingStyle::SkeletonRows(SKELETON_ROWS)
                header_chrome=DataTableHeaderChromeConfig {
                    column_menu: false,
                    column_filter_button: false,
                    column_hide: false,
                    show_table_grid: true,
                }
                data_table_events=DataTableEvents {
                    on_sort_change: Some(on_sort_change),
                    on_selection_change: Some(on_selection_change),
                    ..Default::default()
                }
            >
                <DataTableToolbarSlot slot>
                    <Show
                        when=any_selected
                        fallback=move || view! {
                            <Flex align=FlexAlign::Center wrap=FlexWrap::Wrap gap=SpacingSize::Size120.flex_gap()>
                                <FileSearch state=state set_state=set_state />
                                <FilterBar state=state set_state=set_state apps=apps />
                                <GroupBySelect state=state set_state=set_state />
                            </Flex>
                        }
                    >
                        <SelectionBar selection=selection on_download=on_download on_delete=on_bulk_delete />
                    </Show>
                </DataTableToolbarSlot>
                <DataTableEmptyView slot>
                    <EmptyList state=state set_state=set_state error=error />
                </DataTableEmptyView>
                <DataTableFooterSlot slot>
                    <Footer state=state set_state=set_state total=total />
                </DataTableFooterSlot>
            </DataTable>
        </div>
    }
}

/// "No files yet" for an empty account, "No files match …" for a search or
/// filters that matched nothing.
#[component]
pub(super) fn EmptyList(
    state: Memo<ListState>,
    set_state: Callback<ListState>,
    error: RwSignal<Option<ServerFnError>>,
) -> impl IntoView {
    move || {
        if error.with(Option::is_some) {
            return ().into_any();
        }
        let filters = state.with(|s| s.filters.clone());
        if !filters.is_active() {
            return view! {
                <div data-testid="meson-no-files">
                    <EmptyState
                        message="No files yet"
                        description="When you add a receipt in Finance, a profile photo, or any other upload, it shows up here."
                        icon=icondata::AiFolderOutlined
                    >
                        <EmptyStateCallToAction slot:call_to_action>
                            <Link href="/finance">
                                <Button appearance=ButtonAppearance::Secondary>"Open Finance"</Button>
                            </Link>
                        </EmptyStateCallToAction>
                    </EmptyState>
                </div>
            }
            .into_any();
        }
        let q = filters.q.trim().to_string();
        let message = if q.is_empty() {
            "No files match these filters".to_string()
        } else {
            format!("No files match “{q}”")
        };
        let clear = Callback::new(move |_| {
            let current = state.get_untracked();
            set_state.run(current.with_filters(Default::default()));
        });
        view! {
            <div data-testid="meson-no-match">
                <EmptyState
                    message=message
                    description="Check the spelling, or clear the search and filters to see all your files."
                    icon=icondata::AiSearchOutlined
                >
                    <EmptyStateCallToAction slot:call_to_action>
                        <Button
                            appearance=ButtonAppearance::Secondary
                            attr:data-testid="meson-clear-search"
                            on_click=clear
                        >
                            "Clear search and filters"
                        </Button>
                    </EmptyStateCallToAction>
                </EmptyState>
            </div>
        }
        .into_any()
    }
}

/// "1–50 of 2,600 files" and the Paginator.
#[component]
fn Footer(
    state: Memo<ListState>,
    set_state: Callback<ListState>,
    total: RwSignal<Option<u64>>,
) -> impl IntoView {
    let limit = MY_FILES_PAGE_SIZE;
    let offset = RwSignal::new(state.with_untracked(|s| s.page) * limit);
    // URL → Paginator.
    Effect::new(move |_| {
        let want = state.with(|s| s.page) * limit;
        if offset.get_untracked() != want {
            offset.set(want);
        }
    });
    // Paginator → URL.
    Effect::new(move |_| {
        let page = offset.get() / limit;
        let current = state.get_untracked();
        if current.page != page {
            set_state.run(current.with_page(page));
        }
    });
    let label = move || {
        total
            .get()
            .map(|t| range_label(state.with(|s| s.page), limit, t))
    };
    let several_pages = move || total.get().is_some_and(|t| t > u64::from(limit));

    view! {
        <div data-testid="meson-files-footer">
            <Flex justify=FlexJustify::SpaceBetween align=FlexAlign::Center wrap=FlexWrap::Wrap gap=SpacingSize::Size120.flex_gap()>
                <span data-testid="meson-files-count"><Caption1>{label}</Caption1></span>
                <Show when=several_pages>
                    <Paginator offset=offset limit=limit total_count=total />
                </Show>
            </Flex>
        </div>
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use chrono::{TimeZone, Utc};

    use super::*;

    #[test]
    fn range_reads_like_the_design() {
        assert_eq!(range_label(0, 50, 12_486), "1–50 of 12,486 files");
        assert_eq!(range_label(1, 50, 2_600), "51–100 of 2,600 files");
        assert_eq!(range_label(51, 50, 2_600), "2,551–2,600 of 2,600 files");
        assert_eq!(range_label(0, 50, 3), "1–3 of 3 files");
        assert_eq!(range_label(0, 50, 1), "1–1 of 1 file");
        assert_eq!(range_label(0, 50, 0), "0 files");
        assert_eq!(range_label(9, 50, 20), "20 files");
    }

    #[test]
    fn rows_keep_what_the_cells_need_and_no_table_name() {
        let row = MyFileListRow {
            id: "e2e_meson_file:abc".into(),
            app_name: "Meson test files".into(),
            file_name: "receipt.png".into(),
            mime_type: "image/png".into(),
            size_bytes: 248_311,
            file_status: "available".into(),
            uploaded_at: Utc.with_ymd_and_hms(2026, 10, 24, 18, 42, 7).unwrap(),
        };
        let model = row_model(&row);
        assert_eq!(model.id(), "e2e_meson_file:abc");
        let cell = |f: &str| {
            model
                .get(f)
                .map(DataValue::display_string)
                .unwrap_or_default()
        };
        assert_eq!(cell("app"), "Meson test files");
        assert_eq!(cell("type"), "PNG image");
        assert_eq!(cell("size"), "248311");
        assert_eq!(cell("uploaded"), "2026-10-24T18:42:07+00:00");
        assert!(!cell("app").contains("e2e_meson_file"));
    }

    #[test]
    fn header_clicks_map_to_url_sorts() {
        let state = ListState::default().with_page(3);
        let by_size = DataTableSort {
            items: vec![SortRule {
                field: "size".into(),
                direction: SortDirection::Desc,
            }],
        };
        let next = after_sort_click(&state, &by_size);
        assert_eq!(next.sort, MyFilesSort::Size);
        assert!(next.desc);
        assert_eq!(next.page, 0);
        assert_eq!(sort_model(&next), by_size);

        let cleared = after_sort_click(&next, &DataTableSort { items: vec![] });
        assert_eq!(cleared.sort, MyFilesSort::Uploaded);
        assert!(cleared.desc);
    }
}
