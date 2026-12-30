//! A row's More menu: Open in its app, Download and Delete. Open and Download
//! stay off until the virus scan passes.

use leptos::prelude::*;
use uf_product::primitives::{Button, ButtonAppearance, ButtonSize, Menu, MenuItem, MenuTrigger};

use crate::components::{start_download, DeleteTarget};
use crate::server::ScanState;

/// What the menu needs to know about its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowFile {
    /// Full `table:id`.
    pub id: String,
    /// Name, for labels and the delete dialog.
    pub file_name: String,
    /// The app that stored it.
    pub app_name: String,
    /// Size, for the delete dialog.
    pub size_bytes: i64,
    /// Where its virus scan is.
    pub scan: ScanState,
}

/// The More button and its menu.
#[component]
pub fn RowMenu(
    /// The row's file.
    file: RowFile,
    /// Ask to delete it (the page owns the dialog).
    on_delete: Callback<DeleteTarget>,
    /// Set while a download from this list runs.
    downloading: RwSignal<bool>,
    /// Set when a download failed.
    download_failed: RwSignal<bool>,
) -> impl IntoView {
    let ready = file.scan == ScanState::Clean;
    let target = DeleteTarget {
        id: file.id.clone(),
        file_name: file.file_name.clone(),
        app_name: file.app_name.clone(),
        size_bytes: file.size_bytes,
        quarantined: file.scan == ScanState::Quarantined,
    };
    let id = file.id.clone();
    let on_select = move |action: String| match action.as_str() {
        "download" => start_download(id.clone(), downloading, download_failed),
        "delete" => on_delete.run(target.clone()),
        _ => {}
    };
    let open_label = format!("Open in {}", file.app_name);

    view! {
        <span data-testid="meson-row-menu">
            <Menu on_select=on_select data_testid="meson-row-menu-items">
                <MenuTrigger slot>
                    <Button
                        appearance=ButtonAppearance::Subtle
                        size=ButtonSize::Small
                        icon=icondata::AiMoreOutlined
                        attr:aria-label=format!("More actions for {}", file.file_name)
                        attr:data-testid="meson-row-more"
                    />
                </MenuTrigger>
                // Apps can't register where their files open yet, so this
                // stays off, as on the file page.
                <MenuItem value="open".to_string() disabled=true icon=icondata::AiExportOutlined>
                    {open_label}
                </MenuItem>
                <MenuItem value="download".to_string() disabled=!ready icon=icondata::AiDownloadOutlined>
                    "Download"
                </MenuItem>
                <MenuItem value="delete".to_string() icon=icondata::AiDeleteOutlined>
                    "Delete"
                </MenuItem>
            </Menu>
        </span>
    }
}
