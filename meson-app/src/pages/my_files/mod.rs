//! My Files: every file the viewer uploaded in any app on this site, as a
//! server-paged DataTable with search, filters and sort kept in the URL.

mod filters;
mod row_menu;
mod search;
mod state;
mod table;

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::NavigateOptions;
use uf_product::components::{Body1, ContentContainer, SpacingSize, Title3};
use uf_product::primitives::{
    Flex, Link, MessageBar, MessageBarBody, MessageBarIntent, MessageBarLayout, MessageBarTitle,
};

pub use state::ListState;

use crate::components::{DeleteDialog, DeleteTarget, KeepsDialog};
use crate::pages::storage::format::storage_summary;
use crate::server::{get_my_storage, subscribe_list_all_my_files};
use crate::storage::view::{SizeSource, StorageView};
use table::FilesTable;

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

    let delete_open = RwSignal::new(false);
    let delete_files = RwSignal::new(Vec::<DeleteTarget>::new());
    let on_delete = Callback::new(move |target: DeleteTarget| {
        delete_files.set(vec![target]);
        delete_open.set(true);
    });
    let on_deleted = Callback::new(move |()| deleted.update(|n| *n += 1));
    let download_failed = RwSignal::new(false);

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

                <FilesTable
                    state=state
                    set_state=set_state
                    refresh=refresh
                    on_delete=on_delete
                    download_failed=download_failed
                />
            </Flex>
            <DeleteDialog open=delete_open files=delete_files on_deleted=on_deleted />
        </ContentContainer>
    }
}

/// "18.4 GB used · about $1.27 a month" with a link to the Storage page.
#[component]
pub fn StorageSummaryLine(view: StorageView) -> impl IntoView {
    view! {
        <div data-testid="my-files-storage-summary">
            <Flex gap=SpacingSize::Size120.flex_gap()>
                <Body1>{storage_summary(&view)}</Body1>
                <Link href="/meson/storage">"See storage"</Link>
            </Flex>
        </div>
    }
}
