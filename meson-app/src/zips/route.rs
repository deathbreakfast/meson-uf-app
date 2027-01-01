//! `GET /meson/zips/{task_id}`: a background zip, for its owner, until it expires.

use std::sync::Arc;

use axum::extract::{Extension, Path};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use chrono::{DateTime, Utc};
use higgs_host::HostRequestCtx;
use higgs_identity::SessionSnapshot;
use meson::{installed_blob_store, zip_object_key, FileStoreError};
use valence::{DatabaseRouter, Model};

use crate::generated::MesonZipDownload;
use crate::server::zip_file_name;

/// The download link for a background zip.
#[must_use]
pub fn zip_link(task_id: &str) -> String {
    format!("/meson/zips/{task_id}")
}

/// What a zip link answers, before the bytes are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// The session user's zip, still in date.
    Open,
    /// The session user's zip, past its expiry.
    Expired,
    /// The session user's zip, not built yet.
    Building,
    /// No such zip for the session user (missing, or someone else's).
    NotFound,
}

/// Decide a link from the row the session user can see, if any.
///
/// `owner` is the row's owner and `user` the session user, either as `user:<id>`
/// or a bare id. `expires_at` is unset until the zip is built.
#[must_use]
pub fn link_state(
    row: Option<(&str, Option<DateTime<Utc>>)>,
    user: &str,
    now: DateTime<Utc>,
) -> LinkState {
    let bare = |id: &str| id.split_once(':').map_or(id, |(_, id)| id).to_string();
    match row {
        Some((owner, _)) if bare(owner) != bare(user) => LinkState::NotFound,
        Some((_, None)) => LinkState::Building,
        Some((_, Some(expires_at))) if now > expires_at => LinkState::Expired,
        Some(_) => LinkState::Open,
        None => LinkState::NotFound,
    }
}

/// Zips read into memory at once, process-wide. Each can be up to about 1 GB
/// until the blob store can stream.
const CONCURRENT_ZIP_DOWNLOADS: usize = 2;

static ZIP_DOWNLOADS: tokio::sync::Semaphore =
    tokio::sync::Semaphore::const_new(CONCURRENT_ZIP_DOWNLOADS);

/// Router with `GET /meson/zips/{task_id}`.
///
/// Hosts layer `Extension(Arc<higgs::HiggsConfig>)`, `Extension(Arc<DatabaseRouter>)`
/// and session middleware that inserts `Extension<SessionSnapshot>`. Without a
/// session it answers 401. A zip that's missing or someone else's is 404 either
/// way, so ids can't be probed; one still building is 404 with its own message,
/// and an expired link is 410. At most two zips are read into memory at once;
/// past that it answers 503 with `Retry-After`.
pub fn meson_zip_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new().route("/meson/zips/{task_id}", get(download_zip))
}

fn answer(status: StatusCode, text: &'static str) -> Response {
    (status, text).into_response()
}

async fn download_zip(
    Extension(config): Extension<Arc<higgs::HiggsConfig>>,
    Extension(database_router): Extension<Arc<DatabaseRouter>>,
    session: Option<Extension<SessionSnapshot>>,
    Path(task_id): Path<String>,
) -> Response {
    let host = HostRequestCtx {
        database_router,
        session: session.map(|Extension(s)| s),
        explicit_actor: None,
    };
    let ctx = higgs::Higgs::from_parts(host, config);
    let Some(user) = ctx.session_user_id().map(ToString::to_string) else {
        return answer(StatusCode::UNAUTHORIZED, "Sign in to download this zip.");
    };
    let v = match ctx.valence() {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(target: "meson_app.zip", outcome = "io", error = %e, "zip link: no Valence");
            return answer(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't open this zip.");
        }
    };
    let row = match MesonZipDownload::get(&task_id, &v, valence::use_!(r"When you open the **download link** from a **Your zip is ready** notification, we load **that zip's record** to check it is **yours** and that the link is **less than 24 hours old** before sending the zip to your browser.")).await {
        Ok(row) => row,
        Err(valence::Error::Privacy(_)) => None,
        Err(e) => {
            tracing::error!(target: "meson_app.zip", outcome = "io", error = %e, "zip link: row read failed");
            return answer(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't open this zip.");
        }
    };
    let seen = row.as_ref().map(|r| {
        (
            r.owner().to_string(),
            r.expires_at().copied(),
            *r.created_at(),
        )
    });
    let state = link_state(
        seen.as_ref()
            .map(|(owner, expires, _)| (owner.as_str(), *expires)),
        &user,
        Utc::now(),
    );
    match state {
        LinkState::NotFound => return answer(StatusCode::NOT_FOUND, "No such zip."),
        LinkState::Building => {
            return answer(
                StatusCode::NOT_FOUND,
                "This zip is still being built. You'll get a notification when it's ready.",
            )
        }
        LinkState::Expired => {
            return answer(
                StatusCode::GONE,
                "This download link has expired. Zip the files again from My Files.",
            )
        }
        LinkState::Open => {}
    }
    let Ok(_permit) = ZIP_DOWNLOADS.try_acquire() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "30")],
            "Other zips are downloading. Try again in a minute.",
        )
            .into_response();
    };
    let created = seen.map_or_else(Utc::now, |(_, _, created)| created);
    let bytes = match installed_blob_store() {
        Ok(store) => store.get(&zip_object_key(&task_id)).await,
        Err(e) => Err(e),
    };
    match bytes {
        Ok(bytes) => {
            tracing::info!(target: "meson_app.zip", outcome = "served", "zip link served");
            let disposition = format!(
                "attachment; filename=\"{}\"",
                zip_file_name(created.date_naive())
            );
            (
                [
                    (header::CONTENT_TYPE, "application/zip".to_string()),
                    (header::CONTENT_DISPOSITION, disposition),
                ],
                bytes,
            )
                .into_response()
        }
        Err(FileStoreError::NotFound) => answer(StatusCode::NOT_FOUND, "No such zip."),
        Err(e) => {
            tracing::error!(target: "meson_app.zip", outcome = "io", error = %e, "zip link: store read failed");
            answer(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't open this zip.")
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn links_open_for_their_owner_until_they_expire() {
        let now = Utc::now();
        let later = now + Duration::hours(1);
        assert_eq!(
            link_state(Some(("user:bulk", Some(later))), "user:bulk", now),
            LinkState::Open
        );
        assert_eq!(
            link_state(Some(("user:bulk", Some(later))), "bulk", now),
            LinkState::Open
        );
        assert_eq!(
            link_state(
                Some(("user:bulk", Some(now - Duration::seconds(1)))),
                "user:bulk",
                now
            ),
            LinkState::Expired
        );
    }

    #[test]
    fn someone_elses_or_a_missing_zip_is_not_found() {
        let now = Utc::now();
        let later = now + Duration::hours(1);
        assert_eq!(
            link_state(Some(("user:bulk", Some(later))), "user:peer", now),
            LinkState::NotFound
        );
        assert_eq!(link_state(None, "user:bulk", now), LinkState::NotFound);
        // An expired zip that isn't yours still says nothing about it.
        assert_eq!(
            link_state(
                Some(("user:bulk", Some(now - Duration::hours(1)))),
                "user:peer",
                now
            ),
            LinkState::NotFound
        );
    }

    #[test]
    fn a_zip_not_built_yet_is_building_for_its_owner_only() {
        let now = Utc::now();
        assert_eq!(
            link_state(Some(("user:bulk", None)), "user:bulk", now),
            LinkState::Building
        );
        assert_eq!(
            link_state(Some(("user:bulk", None)), "user:peer", now),
            LinkState::NotFound
        );
    }

    #[test]
    fn zip_link_is_under_meson() {
        assert_eq!(zip_link("abc"), "/meson/zips/abc");
    }
}
