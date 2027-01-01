//! `meson.zip.ready` → the owner's `meson_zip_download` row completed and a notification sent.

use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use meson::events::ZipReady;
use uf_notifications_core::{send_notification, Channels, NotificationKind, SendNotification};
use valence::{Actor, Model, RecordId, Valence};

use super::route::zip_link;
use crate::generated::MesonZipDownload;
use crate::server::MesonAppError;

#[allow(clippy::too_many_arguments)]
#[path = "../../schemas/meson_zip_notify_spectra_schema.rs"]
mod meson_zip_notify;

pub use meson_zip_notify::{MesonZipNotify, MesonZipNotifyLogger};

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
///
/// This supports one store per host: every zip row and notification is written
/// through `base`'s store, while [`super::meson_zip_routes`] reads through the
/// request's `DatabaseRouter`. A host that routes tenants to separate stores must
/// not wire this until the subscriber resolves each event's store.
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

/// Record a queued zip for its owner, as the owner, before it's built.
///
/// [`download_my_files`](crate::server::download_my_files) calls this with the
/// session handle when Meson queues the zip. The `meson.zip.ready` subscriber only
/// completes rows made here, so an event can't give anyone a zip they didn't ask for.
pub(crate) async fn record_queued_zip(
    v: &Valence,
    owner: &RecordId,
    task_id: &str,
    files_included: usize,
    files_skipped: usize,
) -> Result<(), MesonAppError> {
    let row = MesonZipDownload::new(
        owner.clone(),
        i64::try_from(files_included).unwrap_or(i64::MAX),
        i64::try_from(files_skipped).unwrap_or(i64::MAX),
        Utc::now(),
        None,
        None,
    )
    .map_err(|e| MesonAppError::io_source("zip download row invalid", e))?;
    MesonZipDownload::upsert(task_id, row, v, valence::use_!(r"When you ask for a **zip of your files** that's too big to build right away, we **save who asked for it** and how many files it holds, so that only **you** get the download link when it's ready."))
        .await
        .map_err(|e| MesonAppError::io_source("zip download row save failed", e))?;
    Ok(())
}

/// What the subscriber did with one event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handled {
    /// The row was completed and the owner told.
    Notified,
    /// An earlier delivery already told the owner.
    AlreadyNotified,
    /// The owner was told, but marking the row failed; a redelivery could tell them again.
    NotifiedUnmarked,
}

impl Handled {
    const fn outcome(self) -> &'static str {
        match self {
            Self::Notified => "notified",
            Self::AlreadyNotified => "already_notified",
            Self::NotifiedUnmarked => "notified_unmarked",
        }
    }
}

/// A failed step; Photon retries the event.
struct Failed {
    stage: &'static str,
    error: MesonAppError,
}

fn at(stage: &'static str) -> impl FnOnce(MesonAppError) -> Failed {
    move |error| Failed { stage, error }
}

fn row_of(
    row: &MesonZipDownload,
    expires_at: Option<DateTime<Utc>>,
    notified_at: Option<DateTime<Utc>>,
    event: &ZipReady,
) -> Result<MesonZipDownload, MesonAppError> {
    MesonZipDownload::new(
        row.owner().clone(),
        i64::try_from(event.files_included).unwrap_or(i64::MAX),
        i64::try_from(event.files_skipped).unwrap_or(i64::MAX),
        *row.created_at(),
        expires_at,
        notified_at,
    )
    .map_err(|e| MesonAppError::io_source("zip download row invalid", e))
}

/// Complete the owner's row and tell them, as the owner. Safe to run again for the
/// same event: the row is keyed by task id and the notification goes out once.
async fn record_zip_ready(base: &Valence, event: &ZipReady) -> Result<Handled, Failed> {
    let expires_at = DateTime::parse_from_rfc3339(&event.expires_at)
        .map_err(|e| MesonAppError::io_source("zip expiry unreadable", e))
        .map_err(at("parse"))?
        .with_timezone(&Utc);
    let user_id = event
        .user_id
        .split_once(':')
        .map_or(event.user_id.as_str(), |(_, id)| id);
    // Narrow to the owner before anything else; nothing below runs as System.
    let owner_v = base.with_actor(Actor::User {
        user_id: user_id.to_string(),
    });
    let purpose = valence::use_!(
        r"When a **zip of your files** finishes building in the background, we load **the record saved when you asked for it** to check it's **yours**, then save **when its download link stops working** and **when we told you**, so the link only opens for **you**, for **24 hours**, and you're told once."
    );
    // Only a zip its owner asked for has a row; read as the owner, anyone else's is
    // invisible. The row can trail the event by a moment (the server fn writes it
    // after Meson queues the task), so a missing row is retried.
    let row = MesonZipDownload::get(&event.task_id, &owner_v, purpose)
        .await
        .map_err(|e| MesonAppError::io_source("zip download row read failed", e))
        .map_err(at("read"))?
        .ok_or_else(|| MesonAppError::io_msg("no queued zip for this owner"))
        .map_err(at("missing_row"))?;
    if row.notified_at().is_some() {
        return Ok(Handled::AlreadyNotified);
    }
    let ready = row_of(&row, Some(expires_at), None, event).map_err(at("save"))?;
    MesonZipDownload::upsert(&event.task_id, ready, &owner_v, purpose)
        .await
        .map_err(|e| MesonAppError::io_source("zip download row save failed", e))
        .map_err(at("save"))?;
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
    .map_err(|e| MesonAppError::io_source("zip ready notification failed", e))
    .map_err(at("notify"))?;
    let marked = match row_of(&row, Some(expires_at), Some(Utc::now()), event) {
        Ok(done) => MesonZipDownload::upsert(&event.task_id, done, &owner_v, purpose)
            .await
            .is_ok(),
        Err(_) => false,
    };
    Ok(if marked {
        Handled::Notified
    } else {
        Handled::NotifiedUnmarked
    })
}

/// Tell the owner their background zip is ready.
///
/// A failed step returns an error so Photon's durable subscription retries the
/// event with backoff (and dead-letters it after its last attempt). Each outcome
/// is logged to Spectra's `meson_zip_notify`.
#[photon::subscribe(topic = "meson.zip.ready", durable = "meson_app.zip.notify")]
async fn on_zip_ready(actor: Box<dyn photon::Actor>, event: ZipReady) -> photon::Result<()> {
    // Meson publishes this as a System stand-in, so the publisher tells us nothing
    // about the owner. Ownership comes from the row the owner's own request wrote.
    drop(actor);
    let Some(base) = BASE.get() else {
        tracing::warn!(
            target: "meson_app.zip",
            task_id = %event.task_id,
            "zip notifier not registered; call meson_app::zips::register_zip_notifier at boot"
        );
        MesonZipNotifyLogger::log(
            event.task_id.clone(),
            "dropped".to_string(),
            "not_registered".to_string(),
            String::new(),
        );
        return Ok(());
    };
    match record_zip_ready(base, &event).await {
        Ok(handled) => {
            tracing::info!(
                target: "meson_app.zip",
                outcome = handled.outcome(),
                task_id = %event.task_id,
                "zip ready handled"
            );
            MesonZipNotifyLogger::log(
                event.task_id.clone(),
                handled.outcome().to_string(),
                "done".to_string(),
                String::new(),
            );
            Ok(())
        }
        Err(Failed { stage, error }) => {
            tracing::warn!(
                target: "meson_app.zip",
                outcome = "failed",
                stage,
                task_id = %event.task_id,
                error = %error,
                "could not record a ready zip; Photon retries"
            );
            MesonZipNotifyLogger::log(
                event.task_id.clone(),
                "failed".to_string(),
                stage.to_string(),
                error.to_string(),
            );
            Err(photon::PhotonError::Internal(format!(
                "meson.zip.ready {stage}: {error}"
            )))
        }
    }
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
