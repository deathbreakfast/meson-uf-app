//! Lab-only `POST /api/test/promote-file`: finish a File's virus scan as Clean.
//!
//! Stands in for the scan worker so a spec can watch an open file page flip
//! from Scanning to Clean. It commits Available the way `meson_virus_scan`
//! does, then publishes `meson.file.updated` for the owner.

use axum::http::StatusCode;
use axum::Json;
use meson::generated::{FileFields, FileFileStatus, FileQueryAll};
use meson::{commit_file_available, find_file_in_owned_rows};
use serde::Deserialize;
use valence::{RecordId, RecordPredicate};

use crate::e2e_valence::e2e_system_valence;
use crate::gate_demos::e2e_session_user_id;

#[derive(Debug, Deserialize)]
pub struct PromoteRequest {
    /// File id, bare or `table:id`.
    pub id: String,
}

pub async fn promote_file(
    session: tower_sessions::Session,
    Json(body): Json<PromoteRequest>,
) -> StatusCode {
    let Some(user) = e2e_session_user_id(&session).await else {
        return StatusCode::UNAUTHORIZED;
    };
    let (Some(owner), Some(want)) = (
        RecordId::parse(user),
        RecordId::parse(&body.id)
            .or_else(|| RecordId::parse(&format!("e2e_meson_file:{}", body.id))),
    ) else {
        return StatusCode::NOT_FOUND;
    };

    let system = e2e_system_valence();
    let rows = FileQueryAll::query(
        &system,
        valence::use_!(r"**Test:** Lab host `/api/test/promote-file` lists the session user's File rows so a spec can finish a virus scan. CI and developers running the suite only."),
    )
    .where_uploaded_by(RecordPredicate::Equals(owner.clone()))
    .await;
    let Ok(rows) = rows else {
        return StatusCode::INTERNAL_SERVER_ERROR;
    };
    let Some(row) = find_file_in_owned_rows(rows, &want) else {
        return StatusCode::NOT_FOUND;
    };
    if !matches!(row.file_status(), FileFileStatus::PendingVirusScan) {
        return StatusCode::CONFLICT;
    }

    // The fixture blob already sits at its storage path, so promoting only
    // flips the status; the scan worker would move the bytes first.
    if commit_file_available(&system, want.table(), want.id(), row.storage_path().clone())
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    meson::events::publish_file_updated(
        &owner.to_string(),
        want.id(),
        FileFileStatus::Available.as_str(),
    )
    .await;
    StatusCode::NO_CONTENT
}
