//! My Files: every file the viewer uploaded in any app on this site, as a
//! server-paged DataTable with search, filters, sort and grouping kept in the
//! URL, and bulk Download and Delete for the rows selected across pages.

mod bulk;
mod filters;
mod grouped;
mod row_menu;
mod search;
mod state;
mod table;

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::NavigateOptions;
use uf_product::components::{Body1, ContentContainer, SpacingSize, Title3};
use uf_product::primitives::{
    Button, ButtonAppearance, Flex, Link, MessageBar, MessageBarActions, MessageBarBody,
    MessageBarIntent, MessageBarLayout, MessageBarTitle,
};

pub use state::ListState;

use crate::components::{DeleteDialog, DeleteTarget, KeepsDialog};
use crate::pages::storage::format::format_count;
use crate::pages::storage::format::storage_summary;
use crate::server::{get_my_storage, get_zip_limits, subscribe_list_all_my_files, ZipLimits};
use crate::storage::view::{SizeSource, StorageView};
use bulk::{DownloadDialog, Selection};
use grouped::GroupedFiles;
use table::FilesTable;

/// "4 files deleted" or "receipt.png deleted".
fn deleted_title(files: &[DeleteTarget]) -> String {
    match files {
        [one] => format!("{} deleted", one.file_name),
        many => format!(
            "{} files deleted",
            format_count(i64::try_from(many.len()).unwrap_or(i64::MAX))
        ),
    }
}

/// My Files list across all File-trait tables for the signed-in user.
#[component]
pub fn MyFilesPage() -> impl IntoView {
    let query = use_query_map();
    let state = Memo::new(move |_| ListState::from_params(&query.read()));
    let navigate = use_navigate();
    let set_state = Callback::new(move |next: ListState| {
        navigate(
            &next.href(),
            NavigateOptions {
                scroll: false,
                ..Default::default()
            },
        );
    });

    // A scan finishing or a file arriving (Photon), or a delete here, reloads
    // the page of rows in place.
    let live = subscribe_list_all_my_files(|| {});
    let deleted = RwSignal::new(0_u64);
    let refresh = Signal::derive(move || live.get().wrapping_add(deleted.get()));

    let storage_res = Resource::new(|| (), |()| get_my_storage());

    // Checked files across pages; a new search, filter or grouping clears it.
    let selection = RwSignal::new(Selection::new());
    let list_key = Memo::new(move |_| state.with(|s| (s.filters.clone(), s.group)));
    Effect::new(move |prev: Option<()>| {
        let _ = list_key.get();
        if prev.is_some() {
            selection.set(Selection::new());
        }
    });

    let delete_open = RwSignal::new(false);
    let delete_files = RwSignal::new(Vec::<DeleteTarget>::new());
    let deleted_notice = RwSignal::new(None::<String>);
    let on_delete = Callback::new(move |target: DeleteTarget| {
        delete_files.set(vec![target]);
        delete_open.set(true);
    });
    let on_bulk_delete = Callback::new(move |()| {
        delete_files
            .set(selection.with(|s| s.values().map(bulk::SelectedFile::delete_target).collect()));
        deleted_notice.set(None);
        delete_open.set(true);
    });
    // Whatever was deleted leaves the selection and the list, in place.
    let on_settled = Callback::new(move |gone: Vec<String>| {
        if !gone.is_empty() {
            selection.update(|s| s.retain(|id, _| !gone.contains(id)));
            deleted.update(|n| *n += 1);
        }
    });
    let on_deleted = Callback::new(move |()| {
        deleted_notice.set(Some(delete_files.with_untracked(|f| deleted_title(f))));
    });
    let download_failed = RwSignal::new(false);

    let download_open = RwSignal::new(false);
    let zip_limits = RwSignal::new(None::<ZipLimits>);
    // Browser only: when the Download dialog offers a background zip.
    Effect::new(move |_| {
        spawn_local(async move {
            if let Ok(limits) = get_zip_limits().await {
                zip_limits.set(Some(limits));
            }
        });
    });
    let on_download = Callback::new(move |()| download_open.set(true));
    let grouped = move || state.with(|s| s.group.is_some());

    view! {
        <ContentContainer data_testid="meson-my-files">
            <Flex vertical=true gap=SpacingSize::Size240.flex_gap()>
                <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                    <Title3>"My Files"</Title3>
                    <Body1>"Files you uploaded in any app on this site. Only you can see them here."</Body1>
                    <div><KeepsDialog /></div>
                </Flex>

                // The estimate never blocks the list; without a daily
                // measurement there's nothing to say yet, so the line hides.
                <Transition fallback=|| ()>
                    {move || {
                        let view = storage_res.get()?.ok()?;
                        (view.size != SizeSource::Unavailable)
                            .then(|| view! { <StorageSummaryLine view=view /> })
                    }}
                </Transition>

                <Show when=move || download_failed.get()>
                    <div data-testid="meson-download-failed">
                        <MessageBar intent=MessageBarIntent::Error layout=MessageBarLayout::Multiline>
                            <MessageBarTitle>"Couldn't download this file"</MessageBarTitle>
                            <MessageBarBody>"Storage didn't send its contents. Nothing was changed. Try again."</MessageBarBody>
                        </MessageBar>
                    </div>
                </Show>

                {move || deleted_notice.get().map(|title| view! {
                    <div data-testid="meson-bulk-deleted">
                        <MessageBar intent=MessageBarIntent::Success layout=MessageBarLayout::Multiline>
                            <MessageBarTitle>{title}</MessageBarTitle>
                            <MessageBarBody>"They're gone from My Files and from the apps that stored them."</MessageBarBody>
                            <MessageBarActions>
                                <Button
                                    appearance=ButtonAppearance::Secondary
                                    attr:data-testid="meson-bulk-deleted-done"
                                    on_click=Callback::new(move |_| deleted_notice.set(None))
                                >
                                    "Done"
                                </Button>
                            </MessageBarActions>
                        </MessageBar>
                    </div>
                })}

                <Show
                    when=grouped
                    fallback=move || view! {
                        <FilesTable
                            state=state
                            set_state=set_state
                            refresh=refresh
                            on_delete=on_delete
                            download_failed=download_failed
                            selection=selection
                            on_download=on_download
                            on_bulk_delete=on_bulk_delete
                        />
                    }
                >
                    <GroupedFiles
                        state=state
                        set_state=set_state
                        refresh=refresh
                        on_delete=on_delete
                        download_failed=download_failed
                    />
                </Show>
            </Flex>
            <DeleteDialog
                open=delete_open
                files=delete_files
                on_deleted=on_deleted
                on_settled=on_settled
            />
            <DownloadDialog open=download_open selection=selection limits=zip_limits />
        </ContentContainer>
    }
}

/// "18.4 GB used · about $1.27 a month" with a link to the Storage page.
#[component]
pub fn StorageSummaryLine(view: StorageView) -> impl IntoView {
    view! {
        <div id="my-files-storage-summary" data-testid="my-files-storage-summary">
            <Flex gap=SpacingSize::Size120.flex_gap()>
                <Body1>{storage_summary(&view)}</Body1>
                <Link href="/meson/storage">"See storage"</Link>
            </Flex>
        </div>
    }
}
