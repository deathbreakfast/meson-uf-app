//! Delete and download the session user's files, one at a time or many.
//!
//! Every action loads rows owner-scoped (a foreign or missing id is
//! `not_found`, or a failed or skipped file in a bulk action) and runs under the
//! session actor. Deletes go through [`meson::delete_file`] and
//! [`meson::delete_files`], so the app that stored a file can refuse and the
//! table's `delete:` policy decides. Downloads refuse files that are still
//! being scanned or were flagged; [`download_my_files`] leaves them out of the
//! zip and says which.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// What happened to a delete.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeleteResult {
    /// The row is gone. `blob_removed` is false when its bytes were left in
    /// storage (logged server-side).
    Deleted {
        /// Whether the stored bytes were removed too.
        blob_removed: bool,
    },
    /// The app that stored the file refused; nothing changed.
    Refused {
        /// The app's sentence for the person who asked.
        reason: String,
    },
}

/// A file's bytes for the browser to save.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DownloadPayload {
    /// Name to save it under.
    pub file_name: String,
    /// Mime type from the File row.
    pub mime_type: String,
    /// The bytes, base64.
    pub content_base64: String,
}

/// Most files one [`delete_my_files`] call takes; the delete dialog sends
/// smaller batches so it can show progress.
pub const DELETE_BATCH_MAX: usize = 100;

/// Most files one [`download_my_files`] call takes. Every id is looked up
/// before Meson decides how to zip, so a longer list is refused.
pub const ZIP_REQUEST_MAX: usize = 5_000;

/// What happened to one file of a [`delete_my_files`] call.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum BulkDeleteOutcome {
    /// The row is gone.
    Deleted,
    /// The app that stored the file refused; it's still there.
    Refused {
        /// The app's sentence for the person who asked.
        reason: String,
    },
    /// Meson didn't finish this delete (missing, not yours, or a storage
    /// error, logged server-side); it may still be there.
    Failed,
}

/// One file's result from [`delete_my_files`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BulkDeleteResult {
    /// Full `table:id`, as sent.
    pub id: String,
    /// What happened to it.
    pub outcome: BulkDeleteOutcome,
}

/// Why [`download_my_files`] left a file out of the zip.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum SkipWhy {
    /// The virus scan flagged it.
    Quarantined,
    /// The virus scan hasn't finished.
    Scanning,
    /// It's gone, isn't yours, or storage has no bytes for it.
    Missing,
}

/// A file left out of a zip.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkippedFile {
    /// Full `table:id`, as sent.
    pub id: String,
    /// Why it was left out.
    pub why: SkipWhy,
}

/// The zip, or the background task building it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ZipOutcome {
    /// The finished zip, for the browser to save.
    Ready {
        /// Name to save it under (`my-files-2026-11-24.zip`).
        file_name: String,
        /// The archive, base64.
        content_base64: String,
        /// Files in it.
        files: u64,
        /// Size of the archive.
        bytes: i64,
    },
    /// Too big for one request: a background task builds it and Meson
    /// announces it when it's stored.
    Queued {
        /// The background task's id.
        task_id: String,
    },
}

/// What [`download_my_files`] answers.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ZipResponse {
    /// The zip or its background task.
    pub outcome: ZipOutcome,
    /// Files left out, each with its reason.
    pub skipped: Vec<SkippedFile>,
}

/// From how many files or bytes My Files offers a background zip instead of
/// zipping while the dialog waits.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ZipLimits {
    /// More files than this zip in the background.
    pub max_files: u64,
    /// More bytes than this zip in the background.
    pub max_bytes: i64,
}

impl ZipLimits {
    /// Whether a selection of `files` files and `bytes` bytes zips in the background.
    #[must_use]
    pub const fn needs_background(&self, files: u64, bytes: i64) -> bool {
        files > self.max_files || bytes > self.max_bytes
    }
}

/// Delete one of the session user's files with its bytes.
#[uf_product_macros::server]
pub async fn delete_my_file(id: String) -> Result<DeleteResult, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        ssr::delete_file_for_user(&v, &user_rid, &id)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = id;
        Err(ServerFnError::new("ssr required"))
    }
}

/// The bytes of one of the session user's files, for Download.
#[uf_product_macros::server]
pub async fn download_my_file(id: String) -> Result<DownloadPayload, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        ssr::download_file_for_user(&v, &user_rid, &id)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = id;
        Err(ServerFnError::new("ssr required"))
    }
}

/// Delete several of the session user's files (up to [`DELETE_BATCH_MAX`]),
/// in order, with one result per id. A refusal or failure doesn't stop the rest.
#[uf_product_macros::server]
pub async fn delete_my_files(ids: Vec<String>) -> Result<Vec<BulkDeleteResult>, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        ssr::delete_files_for_user(&v, &user_rid, ids)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = ids;
        Err(ServerFnError::new("ssr required"))
    }
}

/// Zip several of the session user's files into one download. Quarantined and
/// still-scanning files are left out and listed; a selection past Meson's
/// limits is zipped by a background task instead.
#[uf_product_macros::server]
pub async fn download_my_files(ids: Vec<String>) -> Result<ZipResponse, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        let limits = ssr::inline_limits(host_zip_limits());
        ssr::zip_files_for_user(&v, &user_rid, &ids, limits, chrono::Utc::now().date_naive())
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = ids;
        Err(ServerFnError::new("ssr required"))
    }
}

/// When the Download dialog offers a background zip. Meson's own limits,
/// lowered by `MESON_APP_ZIP_BACKGROUND_FILES` and
/// `MESON_APP_ZIP_BACKGROUND_BYTES` when a host sets them.
#[uf_product_macros::server]
pub async fn get_zip_limits() -> Result<ZipLimits, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        Ok(host_zip_limits())
    }
    #[cfg(not(feature = "ssr"))]
    {
        Err(ServerFnError::new("ssr required"))
    }
}

/// Meson's zip limits, lowered by the host's `MESON_APP_ZIP_BACKGROUND_*` settings.
#[cfg(feature = "ssr")]
fn host_zip_limits() -> ZipLimits {
    ssr::zip_limits_from(
        std::env::var("MESON_APP_ZIP_BACKGROUND_FILES").ok(),
        std::env::var("MESON_APP_ZIP_BACKGROUND_BYTES").ok(),
    )
}

#[cfg(feature = "ssr")]
pub(crate) use ssr::zip_file_name;

#[cfg(feature = "ssr")]
mod ssr {
    use chrono::NaiveDate;
    use meson::generated::{FileFields, FileFileStatus};
    use meson::{
        delete_file, delete_files, get_by_id, zip_files_within, DeleteError, DeleteOutcome,
        FileBytes, SkipReason, ZipError, ZipInlineLimits, ZipOutput, ZipResult,
        ZIP_INLINE_MAX_BYTES, ZIP_INLINE_MAX_FILES,
    };
    use valence::{RecordId, Valence};

    use super::{
        BulkDeleteOutcome, BulkDeleteResult, DeleteResult, DownloadPayload, SkipWhy, SkippedFile,
        ZipLimits, ZipOutcome, ZipResponse, DELETE_BATCH_MAX, ZIP_REQUEST_MAX,
    };
    use crate::server::helpers::{not_found_error, MesonAppError};

    fn parse_id(id: &str) -> Result<RecordId, MesonAppError> {
        RecordId::parse(id).ok_or_else(|| not_found_error("Invalid file id"))
    }

    /// Map [`meson::delete_file`]'s answer onto the wire result.
    pub(super) fn delete_result(
        outcome: Result<DeleteOutcome, DeleteError>,
    ) -> Result<DeleteResult, MesonAppError> {
        match outcome {
            Ok(DeleteOutcome::Deleted { blob_removed }) => {
                Ok(DeleteResult::Deleted { blob_removed })
            }
            Ok(DeleteOutcome::Refused(refusal)) => Ok(DeleteResult::Refused {
                reason: refusal.reason,
            }),
            Ok(DeleteOutcome::NotFound) => Err(not_found_error("File not found")),
            Err(e) => Err(MesonAppError::io_source("delete failed", e)),
        }
    }

    /// Why a file in `status` can't be downloaded, if it can't.
    pub(super) fn download_refusal(status: &FileFileStatus) -> Option<&'static str> {
        match status {
            FileFileStatus::Available => None,
            FileFileStatus::PendingVirusScan | FileFileStatus::VirusScanComplete => {
                Some("The file is still being checked for viruses")
            }
            FileFileStatus::Quarantined => Some("The virus scan flagged this file"),
        }
    }

    /// Map one of [`meson::delete_files`]'s answers onto a bulk result.
    pub(super) fn bulk_outcome(outcome: &Result<DeleteOutcome, DeleteError>) -> BulkDeleteOutcome {
        match outcome {
            Ok(DeleteOutcome::Deleted { .. }) => BulkDeleteOutcome::Deleted,
            Ok(DeleteOutcome::Refused(refusal)) => BulkDeleteOutcome::Refused {
                reason: refusal.reason.clone(),
            },
            Ok(DeleteOutcome::NotFound) => BulkDeleteOutcome::Failed,
            Err(e) => {
                tracing::error!(outcome = "io", error = %e, "bulk file delete failed");
                BulkDeleteOutcome::Failed
            }
        }
    }

    pub(super) async fn delete_files_for_user(
        v: &Valence,
        owner: &RecordId,
        ids: Vec<String>,
    ) -> Result<Vec<BulkDeleteResult>, MesonAppError> {
        if ids.len() > DELETE_BATCH_MAX {
            return Err(MesonAppError::invalid(format!(
                "Delete at most {DELETE_BATCH_MAX} files at a time"
            )));
        }
        let parsed: Vec<RecordId> = ids.iter().filter_map(|id| RecordId::parse(id)).collect();
        let mut answers = delete_files(v, owner, &parsed).await.into_iter();
        // `delete_files` answers in order, one per parsed id; ids that don't
        // parse can't be anyone's file.
        Ok(ids
            .into_iter()
            .map(|id| {
                let outcome = if RecordId::parse(&id).is_some() {
                    answers
                        .next()
                        .map_or(BulkDeleteOutcome::Failed, |(_, r)| bulk_outcome(&r))
                } else {
                    BulkDeleteOutcome::Failed
                };
                BulkDeleteResult { id, outcome }
            })
            .collect())
    }

    /// The limits the dialog uses: Meson's, or lower ones from the host's settings.
    pub(super) fn zip_limits_from(files: Option<String>, bytes: Option<String>) -> ZipLimits {
        let inline_files = u64::try_from(ZIP_INLINE_MAX_FILES).unwrap_or(u64::MAX);
        let max_files = files
            .and_then(|f| f.trim().parse::<u64>().ok())
            .map_or(inline_files, |f| f.min(inline_files));
        let max_bytes = bytes
            .and_then(|b| b.trim().parse::<i64>().ok())
            .map_or(ZIP_INLINE_MAX_BYTES, |b| b.min(ZIP_INLINE_MAX_BYTES));
        ZipLimits {
            max_files,
            max_bytes,
        }
    }

    /// The dialog's limits as Meson's inline limits, so a selection the dialog
    /// offered to build in the background is queued.
    pub(super) fn inline_limits(limits: ZipLimits) -> ZipInlineLimits {
        ZipInlineLimits {
            max_files: usize::try_from(limits.max_files).unwrap_or(usize::MAX),
            max_bytes: limits.max_bytes,
        }
    }

    /// `my-files-2026-11-24.zip`.
    pub(crate) fn zip_file_name(today: NaiveDate) -> String {
        format!("my-files-{}.zip", today.format("%Y-%m-%d"))
    }

    const fn skip_why(reason: SkipReason) -> SkipWhy {
        match reason {
            SkipReason::Quarantined => SkipWhy::Quarantined,
            SkipReason::Scanning => SkipWhy::Scanning,
            SkipReason::NotFound | SkipReason::BlobMissing => SkipWhy::Missing,
        }
    }

    /// Map [`meson::zip_files`]'s answer onto the wire. `unparsed` ids never
    /// reached Meson and are listed as missing.
    pub(super) fn zip_response(
        result: ZipResult,
        unparsed: Vec<String>,
        today: NaiveDate,
    ) -> ZipResponse {
        let mut skipped: Vec<SkippedFile> = result
            .skipped
            .into_iter()
            .map(|(id, reason)| SkippedFile {
                id: id.to_string(),
                why: skip_why(reason),
            })
            .collect();
        skipped.extend(unparsed.into_iter().map(|id| SkippedFile {
            id,
            why: SkipWhy::Missing,
        }));
        let outcome = match result.output {
            ZipOutput::Bytes(bytes) => ZipOutcome::Ready {
                file_name: zip_file_name(today),
                bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
                files: u64::try_from(result.included.len()).unwrap_or(u64::MAX),
                content_base64: base64::Engine::encode(
                    &base64::engine::general_purpose::STANDARD,
                    bytes,
                ),
            },
            ZipOutput::Queued { task_id } => ZipOutcome::Queued { task_id },
        };
        ZipResponse { outcome, skipped }
    }

    /// Refuse a zip request with more than [`ZIP_REQUEST_MAX`] ids.
    pub(super) fn check_zip_request(ids: &[String]) -> Result<(), MesonAppError> {
        if ids.len() > ZIP_REQUEST_MAX {
            return Err(MesonAppError::invalid(format!(
                "Download at most {ZIP_REQUEST_MAX} files at a time"
            )));
        }
        Ok(())
    }

    pub(super) async fn zip_files_for_user(
        v: &Valence,
        owner: &RecordId,
        ids: &[String],
        limits: ZipInlineLimits,
        today: NaiveDate,
    ) -> Result<ZipResponse, MesonAppError> {
        check_zip_request(ids)?;
        let (parsed, unparsed): (Vec<_>, Vec<_>) = ids
            .iter()
            .map(|id| (id, RecordId::parse(id)))
            .partition(|(_, rid)| rid.is_some());
        let parsed: Vec<RecordId> = parsed.into_iter().filter_map(|(_, rid)| rid).collect();
        let unparsed = unparsed.into_iter().map(|(id, _)| id.clone()).collect();
        let result = zip_files_within(v, owner, &parsed, limits)
            .await
            .map_err(|e| match e {
                ZipError::BosonNotConfigured | ZipError::Enqueue(_) => {
                    MesonAppError::io_source("background zip unavailable", e)
                }
                other => MesonAppError::io_source("zip failed", other),
            })?;
        if let ZipOutput::Queued { task_id } = &result.output {
            // Recorded as the session user, so only they can open the link later.
            crate::zips::record_queued_zip(
                v,
                owner,
                task_id,
                result.included.len(),
                result.skipped.len(),
            )
            .await?;
        }
        Ok(zip_response(result, unparsed, today))
    }

    pub(super) async fn delete_file_for_user(
        v: &Valence,
        owner: &RecordId,
        id: &str,
    ) -> Result<DeleteResult, MesonAppError> {
        let want = parse_id(id)?;
        delete_result(delete_file(v, owner, &want).await)
    }

    pub(super) async fn download_file_for_user(
        v: &Valence,
        owner: &RecordId,
        id: &str,
    ) -> Result<DownloadPayload, MesonAppError> {
        let want = parse_id(id)?;
        let row = get_by_id(v, valence::use_!(r"When you press **Download** on a file in **My Files**, we load **that one file's details** (name, type and scan status) to check it is **yours** and has passed its virus check, then fetch its **contents** from storage and **hand them to your browser** to save under its name."), owner, &want)
            .await
            .map_err(|e| MesonAppError::io_source("download file get failed", e))?
            .ok_or_else(|| not_found_error("File not found"))?;
        if let Some(reason) = download_refusal(row.file_status()) {
            return Err(MesonAppError::invalid(reason));
        }
        let bytes = row
            .get_file_bytes()
            .await
            .map_err(|e| MesonAppError::io_source("blob get failed", e))?;
        Ok(DownloadPayload {
            file_name: row.file_name().clone(),
            mime_type: row.mime_type().clone(),
            content_base64: base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                bytes,
            ),
        })
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use chrono::NaiveDate;
    use meson::generated::FileFileStatus;
    use meson::{
        DeleteError, DeleteOutcome, DeleteRefusal, SkipReason, ZipOutput, ZipResult,
        ZIP_INLINE_MAX_BYTES,
    };
    use valence::RecordId;

    use super::ssr::{
        bulk_outcome, check_zip_request, delete_result, download_refusal, inline_limits,
        zip_file_name, zip_limits_from, zip_response,
    };
    use super::{BulkDeleteOutcome, DeleteResult, SkipWhy, ZipLimits, ZipOutcome};

    #[test]
    fn delete_outcomes_map_to_results() {
        assert_eq!(
            delete_result(Ok(DeleteOutcome::Deleted { blob_removed: true })).expect("ok"),
            DeleteResult::Deleted { blob_removed: true }
        );
        assert_eq!(
            delete_result(Ok(DeleteOutcome::Refused(DeleteRefusal::new(
                "It's attached to an open expense."
            ))))
            .expect("ok"),
            DeleteResult::Refused {
                reason: "It's attached to an open expense.".into()
            }
        );
        let err = delete_result(Ok(DeleteOutcome::NotFound)).expect_err("not found");
        assert!(err.to_string().starts_with("not_found:"), "{err}");
    }

    #[test]
    fn download_refused_until_the_scan_passes() {
        assert_eq!(download_refusal(&FileFileStatus::Available), None);
        assert!(download_refusal(&FileFileStatus::PendingVirusScan).is_some());
        assert!(download_refusal(&FileFileStatus::VirusScanComplete).is_some());
        assert!(download_refusal(&FileFileStatus::Quarantined).is_some());
    }

    #[test]
    fn bulk_outcomes_map_each_answer() {
        assert_eq!(
            bulk_outcome(&Ok(DeleteOutcome::Deleted {
                blob_removed: false
            })),
            BulkDeleteOutcome::Deleted
        );
        assert_eq!(
            bulk_outcome(&Ok(DeleteOutcome::Refused(DeleteRefusal::new(
                "It's attached to an open expense."
            )))),
            BulkDeleteOutcome::Refused {
                reason: "It's attached to an open expense.".into()
            }
        );
        assert_eq!(
            bulk_outcome(&Ok(DeleteOutcome::NotFound)),
            BulkDeleteOutcome::Failed
        );
        assert_eq!(
            bulk_outcome(&Err(DeleteError::Valence(valence::Error::Validation(
                "boom".into()
            )))),
            BulkDeleteOutcome::Failed
        );
    }

    #[test]
    fn dialog_limits_become_mesons_inline_limits() {
        let lab = zip_limits_from(Some("20".into()), Some("5000".into()));
        let inline = inline_limits(lab);
        assert_eq!(inline.max_files, 20);
        assert_eq!(inline.max_bytes, 5000);
        assert_eq!(
            inline_limits(zip_limits_from(None, None)),
            meson::ZipInlineLimits::default()
        );
    }

    #[test]
    fn limits_only_ever_go_down() {
        let default = zip_limits_from(None, None);
        assert_eq!(default.max_files, 500);
        assert_eq!(default.max_bytes, ZIP_INLINE_MAX_BYTES);
        let lab = zip_limits_from(Some("20".into()), Some(" 5000 ".into()));
        assert_eq!(
            lab,
            ZipLimits {
                max_files: 20,
                max_bytes: 5_000
            }
        );
        let higher = zip_limits_from(Some("100000".into()), Some("junk".into()));
        assert_eq!(higher, default);
        assert!(lab.needs_background(21, 10));
        assert!(lab.needs_background(2, 5_001));
        assert!(!lab.needs_background(20, 5_000));
    }

    #[test]
    fn zip_answers_carry_the_name_and_whats_left_out() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
        assert_eq!(zip_file_name(today), "my-files-2026-11-24.zip");
        let a = RecordId::new("e2e_meson_file", "a");
        let q = RecordId::new("e2e_meson_file", "q");
        let s = RecordId::new("e2e_meson_file", "s");
        let r = zip_response(
            ZipResult {
                output: ZipOutput::Bytes(vec![1, 2, 3]),
                included: vec![a],
                skipped: vec![(q, SkipReason::Quarantined), (s, SkipReason::Scanning)],
            },
            vec!["nonsense".into()],
            today,
        );
        match r.outcome {
            ZipOutcome::Ready {
                file_name,
                files,
                bytes,
                ..
            } => {
                assert_eq!(file_name, "my-files-2026-11-24.zip");
                assert_eq!((files, bytes), (1, 3));
            }
            ZipOutcome::Queued { .. } => panic!("expected bytes"),
        }
        let whys: Vec<SkipWhy> = r.skipped.iter().map(|s| s.why).collect();
        assert_eq!(
            whys,
            vec![SkipWhy::Quarantined, SkipWhy::Scanning, SkipWhy::Missing]
        );
        assert_eq!(r.skipped[0].id, "e2e_meson_file:q");

        let queued = zip_response(
            ZipResult {
                output: ZipOutput::Queued {
                    task_id: "t-1".into(),
                },
                included: vec![],
                skipped: vec![],
            },
            vec![],
            today,
        );
        assert_eq!(
            queued.outcome,
            ZipOutcome::Queued {
                task_id: "t-1".into()
            }
        );
    }

    #[test]
    fn zip_requests_have_a_ceiling() {
        let at_limit: Vec<String> = (0..super::ZIP_REQUEST_MAX)
            .map(|i| format!("t:{i}"))
            .collect();
        assert!(check_zip_request(&at_limit).is_ok());
        let over: Vec<String> = (0..=super::ZIP_REQUEST_MAX)
            .map(|i| format!("t:{i}"))
            .collect();
        let err = check_zip_request(&over).expect_err("too many");
        assert!(err.to_string().starts_with("invalid:"), "{err}");
    }
}
