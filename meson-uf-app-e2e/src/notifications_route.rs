//! Lab-only `GET /api/test/notifications`: the session user's notifications,
//! newest first, so a spec can follow one to its link. This host mounts no bell.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use uf_notifications_core::Notification;
use valence::{RecordId, RecordPredicate};

use crate::e2e_valence::e2e_system_valence;
use crate::gate_demos::e2e_session_user_id;

pub async fn list_notifications(session: tower_sessions::Session) -> Response {
    let Some(user) = e2e_session_user_id(&session).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(rid) = RecordId::parse(user) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let rows = Notification::query(
        &e2e_system_valence(),
        valence::use_!("**Test:** Fixture **Notification** load for the lab host's `/api/test/notifications` so Playwright can follow a notification's link. CI and developers running the suite only."),
    )
    .where_user(RecordPredicate::Equals(rid))
    .await;
    let Ok(mut rows) = rows else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    rows.sort_by(|a, b| b.created_at().cmp(a.created_at()));
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|n| {
            serde_json::json!({
                "kind": n.kind(),
                "title": n.title(),
                "message": n.message(),
                "url": n.url(),
            })
        })
        .collect();
    Json(out).into_response()
}
