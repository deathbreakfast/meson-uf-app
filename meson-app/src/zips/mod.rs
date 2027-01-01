//! Background zips: the notification when one is ready, and its download link.
//!
//! When a My Files selection is too big to zip in the request, Meson's
//! `meson_zip_files` Boson task builds it into the available store under
//! [`meson::zip_object_key`] and publishes Photon `meson.zip.ready`. Here:
//!
//! - When Meson queues the zip, `download_my_files` records a `meson_zip_download`
//!   row for the session user, keyed by the task id.
//! - [`register_zip_notifier`] completes that row when `meson.zip.ready` arrives
//!   (expiry, final file counts) and sends a `meson.zip_ready` notification whose
//!   link is `/meson/zips/<task_id>`. It only completes rows that already exist,
//!   reading as the event's owner, so an event can't hand anyone a zip they didn't
//!   ask for. Every write runs as the zip's owner. Failures return an error so
//!   Photon retries, and each outcome is logged to Spectra's `meson_zip_notify`.
//! - [`meson_zip_routes`] serves `GET /meson/zips/{task_id}` to that owner until
//!   the link expires, [`meson::ZIP_LINK_TTL_HOURS`] hours after the zip was stored.
//!
//! A host wires both at boot:
//!
//! ```rust,ignore
//! // `system` started as System on the store the File tables live in.
//! meson_app::zips::register_zip_notifier(system.clone());
//! let app = Router::new()
//!     .merge(meson_app::zips::meson_zip_routes())
//!     // ...
//!     .layer(Extension(higgs_config))   // Arc<higgs::HiggsConfig>
//!     .layer(Extension(db_router));     // Arc<valence::DatabaseRouter>
//! ```
//!
//! The route also needs session middleware that inserts
//! `higgs_identity::SessionSnapshot`, and the host's Photon needs its executor
//! started so the subscriber runs.
//!
//! One store per host: the subscriber writes through the handle given to
//! [`register_zip_notifier`]. Don't wire it on a host that routes tenants to
//! separate stores.

mod notify;
mod route;

pub(crate) use notify::record_queued_zip;
pub use notify::{
    register_zip_notifier, zip_ready_notification, MesonZipNotify, MesonZipNotifyLogger,
    ZIP_READY_KIND,
};
pub use route::{link_state, meson_zip_routes, zip_link, LinkState};

use valence::privacy_policies::owner::check_owner_by_field;
use valence::{Actor, PrivacyRule};

/// Allows the user in a `meson_zip_download` row's `owner` field (and System).
pub const ZIP_OWNER: PrivacyRule = PrivacyRule {
    name: "meson_app_zip_owner",
    description: Some("Allow the user in owner"),
    check: zip_owner_check,
};

fn zip_owner_check(record: &serde_json::Value, viewer: &Actor) -> bool {
    check_owner_by_field(record, viewer, "owner")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_owner_passes_the_zip_rule() {
        let row = serde_json::json!({ "owner": "user:bulk" });
        let bulk = Actor::User {
            user_id: "bulk".into(),
        };
        let prefixed = Actor::User {
            user_id: "user:bulk".into(),
        };
        let peer = Actor::User {
            user_id: "peer".into(),
        };
        assert!((ZIP_OWNER.check)(&row, &bulk));
        assert!((ZIP_OWNER.check)(&row, &prefixed));
        assert!(!(ZIP_OWNER.check)(&row, &peer));
        assert!(!(ZIP_OWNER.check)(&row, &Actor::Anonymous));
    }
}
