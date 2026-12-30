//! Hand a downloaded file to the browser.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::server::{download_my_file, DownloadPayload};

/// Hand the bytes to the browser as a download under the file's name.
pub fn save_download(payload: &DownloadPayload) -> Result<(), wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;

    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        &payload.content_base64,
    )
    .map_err(|_| wasm_bindgen::JsValue::from_str("bad base64"))?;
    let array = js_sys::Uint8Array::from(bytes.as_slice());
    let parts = js_sys::Array::of1(&array);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(&payload.mime_type);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let anchor: web_sys::HtmlAnchorElement = document().create_element("a")?.unchecked_into();
    anchor.set_href(&url);
    anchor.set_download(&payload.file_name);
    anchor.click();
    web_sys::Url::revoke_object_url(&url)?;
    Ok(())
}

/// Download one of the viewer's files: fetch it, then save it. `busy` is true
/// while it runs; `failed` turns true when the server or the browser refused.
pub fn start_download(id: String, busy: RwSignal<bool>, failed: RwSignal<bool>) {
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    failed.set(false);
    spawn_local(async move {
        match download_my_file(id).await {
            Ok(payload) => {
                if save_download(&payload).is_err() {
                    failed.set(true);
                }
            }
            Err(_) => failed.set(true),
        }
        busy.set(false);
    });
}
