//! `meson.zip.ready` → a `meson_zip_download` row and a notification, as the owner.

use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use meson::events::ZipReady;
use uf_notifications_core::{send_notification, Channels, NotificationKind, SendNotification};
use valence::{Actor, Model, RecordId, Valence};

use super::route::zip_link;
use crate::generated::MesonZipDownload;
use crate::server::MesonAppError;

/// Notification kind for a finished background zip.
pub const ZIP_READY_KIND: &str = "meson.zip_ready";

inventory::submit! {
    NotificationKind {
        id: ZIP_READY_KIND,
        app: "meson",
        label: "Zip ready",
        description: "A zip of your files finished building and is ready to download.",
        defaults: Channels::IN_APP_ONLY,
        asks_action: true,
        urgent: false,
    }
}

/// The System-started handle the subscriber narrows from, saved at boot.
static BASE: OnceLock<Valence> = OnceLock::new();

/// Turn on zip-ready notifications and download links.
///
/// `base` must be a Valence handle that started as System on the store the File
/// tables live in. The `meson.zip.ready` subscriber narrows it to the zip's owner
/// before it reads or writes anything. Hosts call this once at boot; later calls
/// keep the first handle.
pub fn register_zip_notifier(base: Valence) {
    let _ = BASE.set(base);
}

/// The owner's notification for a finished zip.
#[must_use]
pub fn zip_ready_notification(
    user_id: &str,
    task_id: &str,
    files_included: u64,
    files_skipped: u64,
) -> SendNotification {
    let files = if files_included == 1 {
        "1 file".to_string()
    } else {
        format!("{files_included} files")
    };
    let left_out = match files_skipped {
        0 => String::new(),
        1 => " 1 file was left out.".to_string(),
        n => format!(" {n} files were left out."),
    };
    SendNotification {
        user_id: RecordId::new("user", user_id),
        kind: ZIP_READY_KIND.to_string(),
        title: "Your zip is ready".to_string(),
        message: format!("{files} in one zip.{left_out} The link works for 24 hours."),
        url: Some(zip_link(task_id)),
        ..Default::default()
    }
}

/// Record the zip for its owner and tell them, as the owner.
async fn record_zip_ready(base: &Valence, event: &ZipReady) -> Result<(), MesonAppError> {
    let expires_at = DateTime::parse_from_rfc3339(&event.expires_at)
        .map_err(|e| MesonAppError::io_source("zip expiry unreadable", e))?
        .with_timezone(&Utc);
    let user_id = event
        .user_id
        .split_once(':')
        .map_or(event.user_id.as_str(), |(_, id)| id);
    // Narrow to the owner before anything else; nothing below runs as System.
    let owner_v = base.with_actor(Actor::User {
        user_id: user_id.to_string(),
    });
    let row = MesonZipDownload::new(
        RecordId::new("user", user_id),
        i64::try_from(event.files_included).unwrap_or(i64::MAX),
        i64::try_from(event.files_skipped).unwrap_or(i64::MAX),
        expires_at,
        Utc::now(),
    )
    .map_err(|e| MesonAppError::io_source("zip download row invalid", e))?;
    MesonZipDownload::upsert(&event.task_id, row, &owner_v, valence::use_!(r"When a **zip of your files** finishes building in the background, we **save who it belongs to**, how many files it holds and **when its download link stops working**, so the link only opens for **you** and only for **24 hours**."))
        .await
        .map_err(|e| MesonAppError::io_source("zip download row save failed", e))?;
    send_notification(
        zip_ready_notification(
            user_id,
            &event.task_id,
            event.files_included,
            event.files_skipped,
        ),
        &owner_v,
    )
    .await
    .map_err(|e| MesonAppError::io_source("zip ready notification failed", e))?;
    Ok(())
}

/// Tell the owner their background zip is ready.
#[photon::subscribe(topic = "meson.zip.ready", durable = "meson_app.zip.notify")]
async fn on_zip_ready(actor: Box<dyn photon::Actor>, event: ZipReady) -> photon::Result<()> {
    // The row and notification are written as the zip's owner, not the publisher.
    drop(actor);
    let Some(base) = BASE.get() else {
        tracing::debug!(target: "meson_app.zip", "zip notifier not registered");
        return Ok(());
    };
    match record_zip_ready(base, &event).await {
        Ok(()) => tracing::info!(
            target: "meson_app.zip",
            outcome = "notified",
            task_id = %event.task_id,
            "zip ready notification sent"
        ),
        Err(e) => tracing::warn!(
            target: "meson_app.zip",
            outcome = "failed",
            task_id = %event.task_id,
            error = %e,
            "could not record a ready zip"
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_names_the_files_and_the_link() {
        let n = zip_ready_notification("bulk", "t-1", 21, 0);
        assert_eq!(n.user_id, RecordId::new("user", "bulk"));
        assert_eq!(n.kind, ZIP_READY_KIND);
        assert_eq!(n.title, "Your zip is ready");
        assert_eq!(
            n.message,
            "21 files in one zip. The link works for 24 hours."
        );
        assert_eq!(n.url.as_deref(), Some("/meson/zips/t-1"));
        assert_eq!(n.subject, None);
    }

    #[test]
    fn notification_counts_files_left_out() {
        assert_eq!(
            zip_ready_notification("bulk", "t", 1, 1).message,
            "1 file in one zip. 1 file was left out. The link works for 24 hours."
        );
        assert_eq!(
            zip_ready_notification("bulk", "t", 3, 2).message,
            "3 files in one zip. 2 files were left out. The link works for 24 hours."
        );
    }
}
