//! List My Files: one server-paged page at a time ([`list_my_files`]), filter
//! counts for the Filters drawer ([`count_my_files`]), file-name type-ahead
//! ([`suggest_file_names`]), and every row at once for the Storage page
//! ([`list_all_my_files`]).

use chrono::{DateTime, NaiveDate, Utc};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// One row in the My Files table (trait projection + source table).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MyFileRow {
    /// Full `table:id` record id.
    pub id: String,
    /// Source Valence table (e.g. `profile_photo`).
    pub source_table: String,
    /// Original upload name.
    pub file_name: String,
    /// Mime type.
    pub mime_type: String,
    /// Size in bytes.
    pub size_bytes: i64,
    /// File status enum as string.
    pub file_status: String,
    /// Uploaded-at ISO timestamp.
    pub uploaded_at: String,
    /// When the virus scan finished (ISO timestamp); `None` while pending or
    /// when the file was never scanned.
    pub scanned_at: Option<String>,
}

/// Rows per page on My Files.
pub const MY_FILES_PAGE_SIZE: u32 = 50;

/// Names the type-ahead menu shows at most.
pub const SUGGESTION_LIMIT: usize = 3;

/// Characters typed before the type-ahead asks the server.
pub const SUGGEST_MIN_CHARS: usize = 2;

/// A kind of file the Type filter offers, matched on the MIME type.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// `image/*`.
    Image,
    /// `application/pdf`.
    Pdf,
    /// `text/*` (plain text, CSV, …).
    Text,
    /// `video/*`.
    Video,
    /// `audio/*`.
    Audio,
}

impl FileKind {
    /// Every kind, in the order the drawer lists them.
    pub const ALL: [Self; 5] = [Self::Image, Self::Pdf, Self::Text, Self::Video, Self::Audio];

    /// MIME prefix the server filters on.
    #[must_use]
    pub const fn mime_prefix(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "application/pdf",
            Self::Text => "text",
            Self::Video => "video",
            Self::Audio => "audio",
        }
    }

    /// Word in the URL (`type=image,pdf`).
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Text => "text",
            Self::Video => "video",
            Self::Audio => "audio",
        }
    }

    /// Parse a URL word.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.slug() == raw)
    }

    /// Label in the drawer and on its Tag.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "Images",
            Self::Pdf => "PDFs",
            Self::Text => "Text and CSV",
            Self::Video => "Videos",
            Self::Audio => "Audio",
        }
    }
}

/// The Size filter's choices.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SizeBucket {
    /// 1 MB or more.
    Over1Mb,
    /// 10 MB or more.
    Over10Mb,
    /// 100 MB or more.
    Over100Mb,
}

impl SizeBucket {
    /// Every bucket, smallest first.
    pub const ALL: [Self; 3] = [Self::Over1Mb, Self::Over10Mb, Self::Over100Mb];

    /// Smallest size in the bucket, in bytes (decimal megabytes).
    #[must_use]
    pub const fn min_bytes(self) -> i64 {
        match self {
            Self::Over1Mb => 1_000_000,
            Self::Over10Mb => 10_000_000,
            Self::Over100Mb => 100_000_000,
        }
    }

    /// Word in the URL (`size=10mb`).
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Over1Mb => "1mb",
            Self::Over10Mb => "10mb",
            Self::Over100Mb => "100mb",
        }
    }

    /// Parse a URL word.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.slug() == raw)
    }

    /// Label in the drawer and on its Tag.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Over1Mb => "Over 1 MB",
            Self::Over10Mb => "Over 10 MB",
            Self::Over100Mb => "Over 100 MB",
        }
    }
}

/// Where a file is in its virus scan, as the list and its filter name it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ScanState {
    /// The scan passed (`available`).
    Clean,
    /// Not scanned yet, or scanned and not yet promoted.
    Scanning,
    /// The scan flagged it.
    Quarantined,
}

impl ScanState {
    /// Every state, in the order the drawer lists them.
    pub const ALL: [Self; 3] = [Self::Clean, Self::Scanning, Self::Quarantined];

    /// State of a raw `file_status`.
    #[must_use]
    pub fn from_status(status: &str) -> Self {
        match status {
            "available" => Self::Clean,
            "quarantined" => Self::Quarantined,
            _ => Self::Scanning,
        }
    }

    /// Word in the URL (`scan=clean`).
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Scanning => "scanning",
            Self::Quarantined => "quarantined",
        }
    }

    /// Parse a URL word.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.slug() == raw)
    }

    /// Label on the badge, in the drawer and on its Tag.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::Scanning => "Scanning",
            Self::Quarantined => "Quarantined",
        }
    }
}

/// Column the list sorts on.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum MyFilesSort {
    /// File name.
    Name,
    /// The app (File table) that stored it.
    App,
    /// MIME type.
    Type,
    /// Size.
    Size,
    /// Virus scan status.
    Scan,
    /// Upload time, the default.
    #[default]
    Uploaded,
}

impl MyFilesSort {
    /// Every sort, in column order.
    pub const ALL: [Self; 6] = [
        Self::Name,
        Self::App,
        Self::Type,
        Self::Size,
        Self::Scan,
        Self::Uploaded,
    ];

    /// The column's field key, also the word in the URL (`sort=size`).
    #[must_use]
    pub const fn field(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::App => "app",
            Self::Type => "type",
            Self::Size => "size",
            Self::Scan => "scan",
            Self::Uploaded => "uploaded",
        }
    }

    /// Parse a field key.
    #[must_use]
    pub fn from_field(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.field() == raw)
    }
}

/// Search and filters; every page and count applies them.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct MyFilesFilters {
    /// Part of the file name, any case. Empty searches nothing.
    #[serde(default)]
    pub q: String,
    /// Only files from these File tables.
    #[serde(default)]
    pub apps: Vec<String>,
    /// Only these kinds.
    #[serde(default)]
    pub kinds: Vec<FileKind>,
    /// Only files at least this big.
    #[serde(default)]
    pub size: Option<SizeBucket>,
    /// Uploaded on or after this day (UTC).
    #[serde(default)]
    pub from: Option<NaiveDate>,
    /// Uploaded on or before this day (UTC).
    #[serde(default)]
    pub to: Option<NaiveDate>,
    /// Only files in these scan states.
    #[serde(default)]
    pub scans: Vec<ScanState>,
}

impl MyFilesFilters {
    /// Whether the search or any filter narrows the list.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.q.trim().is_empty() || self.has_filters()
    }

    /// Whether any drawer filter (not the search) is set.
    #[must_use]
    pub fn has_filters(&self) -> bool {
        !self.apps.is_empty()
            || !self.kinds.is_empty()
            || self.size.is_some()
            || self.from.is_some()
            || self.to.is_some()
            || !self.scans.is_empty()
    }
}

/// One page request for [`list_my_files`].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MyFilesQuery {
    /// Search and filters.
    #[serde(default)]
    pub filters: MyFilesFilters,
    /// Sort column.
    #[serde(default)]
    pub sort: MyFilesSort,
    /// Largest, newest or last first.
    #[serde(default)]
    pub desc: bool,
    /// 0-based page index.
    #[serde(default)]
    pub page: u32,
    /// Rows per page; 0 means [`MY_FILES_PAGE_SIZE`].
    #[serde(default)]
    pub page_size: u32,
    /// [`MyFilesPage::next_cursor`] from the page before this one, when the
    /// caller has it. Without it the server pages forward from the start.
    #[serde(default)]
    pub cursor: Option<String>,
}

impl MyFilesQuery {
    /// Rows per page this query asks for.
    #[must_use]
    pub fn limit(&self) -> u32 {
        if self.page_size == 0 {
            MY_FILES_PAGE_SIZE
        } else {
            self.page_size
        }
    }

    /// Stable key for the search, filters, sort and page size, which a cursor
    /// belongs to (the page and cursor are left out).
    #[must_use]
    pub fn fingerprint(&self) -> String {
        let key = serde_json::to_string(&(&self.filters, self.sort, self.desc, self.limit()))
            .unwrap_or_default();
        format!("{:016x}", fnv1a64(key.as_bytes()))
    }
}

/// FNV-1a, 64-bit: stable across builds and targets, which is all a cursor
/// fingerprint needs.
fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes
        .iter()
        .fold(OFFSET, |h, b| (h ^ u64::from(*b)).wrapping_mul(PRIME))
}

/// One file on the list.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MyFileListRow {
    /// Full `table:id` record id.
    pub id: String,
    /// The app that stored it ("Receipt scanner").
    pub app_name: String,
    /// Original upload name.
    pub file_name: String,
    /// MIME type.
    pub mime_type: String,
    /// Size in bytes.
    pub size_bytes: i64,
    /// Raw `file_status`.
    pub file_status: String,
    /// When it was uploaded.
    pub uploaded_at: DateTime<Utc>,
}

/// One page of the list.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MyFilesPage {
    /// Rows in sort order.
    pub rows: Vec<MyFileListRow>,
    /// Pass back as [`MyFilesQuery::cursor`] to get the next page cheaply;
    /// `None` on the last page.
    pub next_cursor: Option<String>,
    /// Files matching the search and filters, across every page.
    pub total: u64,
    /// Names of the apps the App filter picked, for its Tags.
    #[serde(default)]
    pub filtered_apps: Vec<AppLabel>,
}

/// A File table and the name of its app.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppLabel {
    /// File table name (the value in the URL).
    pub table: String,
    /// The app's name.
    pub app_name: String,
}

/// How many files one filter choice would keep.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChoiceCount<T> {
    /// The choice.
    pub value: T,
    /// Matching files.
    pub files: u64,
}

/// One app in the App filter.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppCount {
    /// File table name (the value in the URL).
    pub table: String,
    /// The app's name.
    pub app_name: String,
    /// Matching files.
    pub files: u64,
}

/// Counts for the Filters drawer. Each group applies every filter except its
/// own, so a choice's count is what picking it would show.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MyFileCounts {
    /// Files the filters as given match ("Show N files").
    pub total: u64,
    /// Per app that has files, by name.
    pub apps: Vec<AppCount>,
    /// Per kind, in [`FileKind::ALL`] order.
    pub kinds: Vec<ChoiceCount<FileKind>>,
    /// Per size bucket, in [`SizeBucket::ALL`] order.
    pub sizes: Vec<ChoiceCount<SizeBucket>>,
    /// Per scan state, in [`ScanState::ALL`] order.
    pub scans: Vec<ChoiceCount<ScanState>>,
}

/// What the search box offers while typing.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NameSuggestions {
    /// Up to [`SUGGESTION_LIMIT`] file names starting with what was typed.
    pub names: Vec<String>,
    /// Files whose name contains what was typed ("See all N files named …").
    pub total: u64,
}

/// Photon live list: refetches when `meson.file.updated` fires for the session user.
///
/// Returns every row the user owns, which only the Storage page reads; My Files
/// pages with [`list_my_files`] and uses [`subscribe_list_all_my_files`] as its
/// refresh trigger. Detail pages reuse the same trigger (parameterized server fns
/// cannot carry `#[synced]` hydrate hooks). Hosts must mount Photon WS at
/// `/ws/meson-files` (inventory from this attribute).
#[cfg_attr(
    any(feature = "ssr", feature = "hydrate"),
    photon_leptos::synced(
        topic = "meson.file.updated",
        ws = "/ws/meson-files",
        strategy = "refetch",
        auth = "user",
        key = "self"
    )
)]
#[uf_product_macros::server]
pub async fn list_all_my_files() -> Result<Vec<MyFileRow>, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};
        use super::service::list_files_for_user;

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        list_files_for_user(&v, user_rid)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        Err(ServerFnError::new("ssr required"))
    }
}

/// One page of the session user's files, searched, filtered and sorted on the server.
#[uf_product_macros::server]
pub async fn list_my_files(query: MyFilesQuery) -> Result<MyFilesPage, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};
        use super::list_service::list_page_for_user;

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        list_page_for_user(&v, user_rid, &query)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = query;
        Err(ServerFnError::new("ssr required"))
    }
}

/// Counts for the Filters drawer under `filters` (see [`MyFileCounts`]).
#[uf_product_macros::server]
pub async fn count_my_files(filters: MyFilesFilters) -> Result<MyFileCounts, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};
        use super::list_service::count_files_for_user;

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        count_files_for_user(&v, user_rid, &filters)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = filters;
        Err(ServerFnError::new("ssr required"))
    }
}

/// Type-ahead: names of the session user's files starting with `prefix`.
///
/// Answers nothing under [`SUGGEST_MIN_CHARS`] characters.
#[uf_product_macros::server]
pub async fn suggest_file_names(prefix: String) -> Result<NameSuggestions, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};
        use super::list_service::suggest_names_for_user;

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        suggest_names_for_user(&v, user_rid, &prefix)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = prefix;
        Err(ServerFnError::new("ssr required"))
    }
}

/// Fallback when neither `ssr` nor `hydrate` is enabled (no WebSocket).
#[cfg(not(any(feature = "ssr", feature = "hydrate")))]
pub fn subscribe_list_all_my_files(_on_event: impl Fn() + Send + Sync + 'static) -> RwSignal<u64> {
    RwSignal::new(0u64)
}

/// The member's biggest files, largest first (up to `limit`, at most 50).
///
/// Reads one size-sorted page, so Storage doesn't load every file to find them.
/// Refetches with [`subscribe_list_all_my_files`] like [`list_all_my_files`].
#[uf_product_macros::server]
pub async fn list_my_biggest_files(limit: u32) -> Result<Vec<MyFileRow>, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};
        use super::service::biggest_files_for_user;

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        biggest_files_for_user(&v, user_rid, limit.clamp(1, 50))
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = limit;
        Err(ServerFnError::new("ssr required"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_words_round_trip() {
        for k in FileKind::ALL {
            assert_eq!(FileKind::from_slug(k.slug()), Some(k));
        }
        for b in SizeBucket::ALL {
            assert_eq!(SizeBucket::from_slug(b.slug()), Some(b));
        }
        for s in ScanState::ALL {
            assert_eq!(ScanState::from_slug(s.slug()), Some(s));
        }
        for s in MyFilesSort::ALL {
            assert_eq!(MyFilesSort::from_field(s.field()), Some(s));
        }
        assert_eq!(FileKind::from_slug("nope"), None);
    }

    #[test]
    fn scan_state_reads_raw_status() {
        assert_eq!(ScanState::from_status("available"), ScanState::Clean);
        assert_eq!(
            ScanState::from_status("pending_virus_scan"),
            ScanState::Scanning
        );
        assert_eq!(
            ScanState::from_status("virus_scan_complete"),
            ScanState::Scanning
        );
        assert_eq!(
            ScanState::from_status("quarantined"),
            ScanState::Quarantined
        );
    }

    #[test]
    fn fingerprint_ignores_page_and_cursor_only() {
        let base = MyFilesQuery::default();
        let later = MyFilesQuery {
            page: 4,
            cursor: Some("x".into()),
            ..base.clone()
        };
        assert_eq!(base.fingerprint(), later.fingerprint());
        let sorted = MyFilesQuery {
            sort: MyFilesSort::Size,
            ..base.clone()
        };
        assert_ne!(base.fingerprint(), sorted.fingerprint());
        let searched = MyFilesQuery {
            filters: MyFilesFilters {
                q: "receipt".into(),
                ..MyFilesFilters::default()
            },
            ..base.clone()
        };
        assert_ne!(base.fingerprint(), searched.fingerprint());
    }

    #[test]
    fn filters_report_whether_they_narrow() {
        let mut f = MyFilesFilters::default();
        assert!(!f.is_active());
        f.q = "  ".into();
        assert!(!f.is_active());
        f.scans.push(ScanState::Clean);
        assert!(f.is_active() && f.has_filters());
        let search_only = MyFilesFilters {
            q: "rec".into(),
            ..MyFilesFilters::default()
        };
        assert!(search_only.is_active() && !search_only.has_filters());
    }
}
