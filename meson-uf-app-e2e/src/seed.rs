//! Harness-only seed endpoint for Playwright.

use std::sync::{Arc, Mutex, OnceLock};

use axum::http::StatusCode;
use axum::Json;
use chrono::{Duration, Utc};
use serde::Deserialize;
use serde_json::json;
use spectra::spectra_core::{EventStorageBackend, SharedEventBackend, SharedMetricsBackend};
use spectra::{MemEventsBackend, MemMetricsBackend, SpectraRouter};
use valence::{Model, RecordId};

use meson_app::pages::storage::{
    install_storage_run_hook, LastStorageRun, RunOutcome, StorageRunHook,
};

use crate::e2e_valence::{
    e2e_fixtures, e2e_system_valence, seed_bulk_files, seed_fresh_files, BULK_FILES,
};
use crate::gate_demos::{write_e2e_auth_kind, E2eAuthKind};

#[derive(Debug, Deserialize)]
pub struct SeedRequest {
    /// `anonymous` | `owner` | `peer` | `unverified` | `broken_session` | `site_owner`
    /// | `bulk` | `empty`
    #[serde(default = "default_auth")]
    pub auth: String,
    /// Replaces the `meson_storage_daily` rows and the cost settings when set.
    #[serde(default)]
    pub storage: Option<StorageSeed>,
    /// New deletable rows to create for this spec: `plain` | `quarantined` | `keep` |
    /// `scanning` | `big` | `big-keep`.
    #[serde(default)]
    pub fresh: Vec<String>,
    /// Give the `bulk` user its 2,600 files (once per process).
    #[serde(default)]
    pub bulk: bool,
    /// Forget the persona's saved Help tour progress so its tours play again.
    #[serde(default)]
    pub help_tour: bool,
}

fn default_auth() -> String {
    E2eAuthKind::Anonymous.as_str().to_string()
}

/// What the Storage specs put in Spectra and the settings row.
#[derive(Debug, Deserialize)]
pub struct StorageSeed {
    /// Daily runs to write; none leaves the table empty.
    #[serde(default)]
    pub partitions: Vec<PartitionSeed>,
    /// Cost settings; `None` saves a row with no copies and no price.
    #[serde(default)]
    pub settings: Option<SettingsSeed>,
    /// What the run hook reports as Chronon's last run; `None` reports none.
    #[serde(default)]
    pub last_run: Option<LastRunSeed>,
}

/// The last `meson.storage-daily` run the e2e run hook reports.
#[derive(Debug, Deserialize)]
pub struct LastRunSeed {
    /// `succeeded` | `failed` | `running`
    pub outcome: String,
    /// Error text for a failed run.
    #[serde(default)]
    pub reason: String,
    /// How long it ran; `None` while running.
    #[serde(default)]
    pub minutes: Option<i64>,
    /// How long ago it started.
    pub hours_ago: i64,
}

impl LastRunSeed {
    fn into_run(self, now: chrono::DateTime<Utc>) -> LastStorageRun {
        let outcome = match self.outcome.as_str() {
            "failed" => RunOutcome::Failed {
                reason: self.reason,
            },
            "running" => RunOutcome::Running,
            _ => RunOutcome::Succeeded,
        };
        LastStorageRun {
            started_at: now - Duration::hours(self.hours_ago),
            duration_secs: self.minutes.map(|m| m * 60),
            outcome,
        }
    }
}

/// Stand-in for a host's Chronon-backed run hook: reports whatever the last
/// Storage seed put in [`LAST_RUN`].
struct E2eStorageRunHook;

static LAST_RUN: Mutex<Option<LastStorageRun>> = Mutex::new(None);

#[async_trait::async_trait]
impl StorageRunHook for E2eStorageRunHook {
    fn schedule(&self) -> String {
        "Every day at 3:00 AM".to_string()
    }

    fn chronon_href(&self) -> String {
        "/chronon/jobs/meson.storage-daily".to_string()
    }

    async fn run_now(&self) -> Result<(), String> {
        Ok(())
    }

    async fn last_run(&self) -> Result<Option<LastStorageRun>, String> {
        LAST_RUN
            .lock()
            .map(|run| run.clone())
            .map_err(|e| e.to_string())
    }
}

/// One daily run: every row shares its `ds`, `measured_at` and `run_id`.
#[derive(Debug, Deserialize)]
pub struct PartitionSeed {
    /// How long ago the run measured; `ds` is that moment's UTC date.
    pub hours_old: i64,
    pub run_id: String,
    pub rows: Vec<RowSeed>,
}

/// One `meson_storage_daily` row (see meson-app `storage::schema`).
#[derive(Debug, Deserialize)]
pub struct RowSeed {
    pub owner_kind: String,
    pub owner_id: String,
    #[serde(default = "all")]
    pub app_table: String,
    #[serde(default = "all")]
    pub file_status: String,
    pub files: i64,
    pub bytes: i64,
    #[serde(default)]
    pub missing_size_files: i64,
    #[serde(default)]
    pub copies_reported: i64,
}

fn all() -> String {
    "*".to_string()
}

/// Site owner settings to save.
#[derive(Debug, Deserialize)]
pub struct SettingsSeed {
    pub copies_override: Option<i64>,
    pub price_per_gb_month: Option<f64>,
}

static STORAGE_EVENTS: OnceLock<Arc<MemEventsBackend>> = OnceLock::new();

const STORAGE_TABLE: &str = "meson_storage_daily";

/// Install the process-wide Spectra router (mem backend) the Storage page
/// reads and the stand-in run hook, and make the site owner a Gauge Super User so the settings row's
/// `StorageAdmin` write rule lets them save.
pub async fn init_e2e_storage() {
    let events = Arc::new(MemEventsBackend::new());
    let router = SpectraRouter::with_defaults(
        Arc::new(MemMetricsBackend::new()) as SharedMetricsBackend,
        Arc::clone(&events) as SharedEventBackend,
    );
    SpectraRouter::set_global(Arc::new(router));
    let _ = STORAGE_EVENTS.set(events);
    let _ = install_storage_run_hook(Arc::new(E2eStorageRunHook));

    let system = e2e_system_valence();
    let ensured = gauge::super_user::ensure_super_user_group(&system)
        .await
        .expect("ensure super user group");
    let principal = gauge::generated::PermissionUserPrincipal::upsert(
        "user:siteowner",
        gauge::generated::PermissionUserPrincipal::new(
            RecordId::new("user", "siteowner"),
            "siteowner".to_string(),
        )
        .expect("new user principal"),
        &system,
        valence::use_!(r"**Test:** Fixture **Permission User Principal** save so the Storage specs can act as a site owner. CI and developers running the suite only."),
    )
    .await
    .expect("upsert user principal");
    ensured
        .relate_to_member_record(
            principal.id().expect("principal id"),
            &system,
            valence::use_!(r"**Test:** Fixture member-edge relate so the Storage specs can act as a site owner. CI and developers running the suite only."),
        )
        .await
        .expect("relate member");
}

async fn seed_storage(seed: StorageSeed) -> anyhow::Result<()> {
    let events = STORAGE_EVENTS
        .get()
        .ok_or_else(|| anyhow::anyhow!("init_e2e_storage must run first"))?;
    let now = Utc::now();
    *LAST_RUN
        .lock()
        .map_err(|e| anyhow::anyhow!("last run lock: {e}"))? =
        seed.last_run.map(|run| run.into_run(now));
    // Empty the table: drop every row older than a year from now.
    events
        .prune_before(STORAGE_TABLE, now + Duration::days(365), u32::MAX)
        .await?;
    for partition in seed.partitions {
        let measured_at = now - Duration::hours(partition.hours_old);
        let ds = measured_at.date_naive().format("%Y-%m-%d").to_string();
        for row in partition.rows {
            let fields = json!({
                "ds": ds,
                "measured_at": measured_at.to_rfc3339(),
                "run_id": partition.run_id,
                "owner_kind": row.owner_kind,
                "owner_id": row.owner_id,
                "app_table": row.app_table,
                "file_status": row.file_status,
                "files": row.files,
                "bytes": row.bytes,
                "missing_size_files": row.missing_size_files,
                "copies_reported": row.copies_reported,
            });
            events
                .append_row(STORAGE_TABLE, &fields, measured_at, None)
                .await?;
        }
    }

    let settings = seed.settings.unwrap_or(SettingsSeed {
        copies_override: None,
        price_per_gb_month: None,
    });
    let row = meson_app::generated::MesonStorageSettings::new(
        settings.copies_override,
        settings.price_per_gb_month,
        "USD".to_string(),
        None,
        now,
    )?;
    meson_app::generated::MesonStorageSettings::upsert(
        meson_app::storage::settings::SETTINGS_ID,
        row,
        &e2e_system_valence(),
        valence::use_!(r"**Test:** Fixture **Meson Storage Settings** save so the Storage specs start from known copies and price. CI and developers running the suite only."),
    )
    .await?;
    Ok(())
}

pub async fn seed_data(
    session: tower_sessions::Session,
    Json(body): Json<SeedRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let kind = E2eAuthKind::parse(&body.auth);
    write_e2e_auth_kind(&session, kind)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if let Some(storage) = body.storage {
        seed_storage(storage).await.map_err(|e| {
            log::error!("storage seed failed: {e}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    }

    if body.help_tour {
        if let Some(user_id) = kind.session_user_id() {
            let bare = user_id.strip_prefix("user:").unwrap_or(user_id);
            let cleared = crate::e2e_valence::wipe_help_tour_visits(bare)
                .await
                .map_err(|e| {
                    log::error!("wipe help tour visits failed: {e:#}");
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;
            log::info!("e2e seed: cleared {cleared} help tour visits");
        }
    }

    if body.bulk {
        seed_bulk_files().await;
    }

    let fixtures = e2e_fixtures();
    let fresh: serde_json::Map<String, serde_json::Value> = seed_fresh_files(&body.fresh)
        .await
        .into_iter()
        .map(|(kind, id)| (kind, serde_json::Value::String(id)))
        .collect();

    Ok(Json(serde_json::json!({
        "ok": true,
        "auth": kind.as_str(),
        "fixtures": {
            "owner_image_file_id": fixtures.owner_image_file_id,
            "owner_text_file_id": fixtures.owner_text_file_id,
            "peer_file_id": fixtures.peer_file_id,
            "owner_scanning_file_id": fixtures.owner_scanning_file_id,
            "owner_slow_scan_file_id": fixtures.owner_slow_scan_file_id,
            "owner_quarantined_file_id": fixtures.owner_quarantined_file_id,
            "owner_big_file_id": fixtures.owner_big_file_id,
            "owner_pdf_file_id": fixtures.owner_pdf_file_id,
        },
        "fresh": fresh,
        "bulk_files": BULK_FILES,
    })))
}
