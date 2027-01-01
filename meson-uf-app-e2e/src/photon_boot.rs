//! In-process mem Photon for the Meson lab host (`/ws/meson-files`).

use std::sync::Arc;

use anyhow::Result;
use photon::{configure, Photon};

/// Lab-only transport key (same as the photon-leptos examples). Not for production.
const DEV_TRANSPORT_KEY: &str = "cGhvdG9uLWRldi10cmFuc3BvcnQta2V5LTMyYnl0ZXM=";

/// Build and configure the process-wide [`Photon`] instance (required for publish + WS).
pub fn build_photon() -> Result<Arc<Photon>> {
    if std::env::var_os("PHOTON_TRANSPORT_KEY").is_none() {
        // SAFETY: lab host boot only; runs before the Photon builder and any other thread.
        unsafe {
            std::env::set_var("PHOTON_TRANSPORT_KEY", DEV_TRANSPORT_KEY);
        }
    }
    let photon = Photon::builder().auto_registry().build()?;
    // Runs `#[photon::subscribe]` handlers, such as meson-app's zip-ready notifier.
    photon.start_executor(Arc::new(photon::JsonIdentityFactory))?;
    configure(photon.clone());
    Ok(Arc::new(photon))
}
