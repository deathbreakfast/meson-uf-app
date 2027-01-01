//! SSR server functions for My Files.

mod actions;
mod get;
mod groups;
mod helpers;
mod list;
#[cfg(feature = "ssr")]
mod list_service;
mod preview;
#[cfg(feature = "ssr")]
mod service;
mod storage;
#[cfg(feature = "ssr")]
mod storage_service;

pub use actions::{
    delete_my_file, delete_my_files, download_my_file, download_my_files, get_zip_limits,
    BulkDeleteOutcome, BulkDeleteResult, DeleteResult, DownloadPayload, SkipWhy, SkippedFile,
    ZipLimits, ZipOutcome, ZipResponse, DELETE_BATCH_MAX, ZIP_REQUEST_MAX,
};
pub use get::{file_storage, get_my_file, FileStorage, MyFileDetail};
pub use groups::{group_my_files, month_days, month_label, FileGroup, GroupBy, MyFileGroups};
pub use list::{
    count_my_files, list_all_my_files, list_my_biggest_files, list_my_files,
    subscribe_list_all_my_files, suggest_file_names, AppCount, AppLabel, ChoiceCount, FileKind,
    MyFileCounts, MyFileListRow, MyFileRow, MyFilesFilters, MyFilesPage, MyFilesQuery, MyFilesSort,
    NameSuggestions, ScanState, SizeBucket, MY_FILES_PAGE_SIZE, SUGGESTION_LIMIT,
    SUGGEST_MIN_CHARS,
};
pub use preview::{get_my_file_preview, FilePreviewPayload, PreviewMode, PREVIEW_LIMIT_BYTES};
pub use storage::{get_my_storage, get_site_storage, get_storage_settings, save_storage_settings};

#[cfg(feature = "ssr")]
pub(crate) use actions::zip_file_name;
#[cfg(feature = "ssr")]
pub use helpers::MesonAppError;
#[cfg(feature = "ssr")]
pub use list_service::{
    app_name, count_files_for_user, list_page_for_user, suggest_names_for_user,
};
#[cfg(feature = "ssr")]
pub use service::{
    biggest_files_for_user, get_file_for_user, list_files_for_user, preview_file_for_user,
};
#[cfg(feature = "ssr")]
pub use storage_service::{my_storage, save_settings, site_storage, storage_settings};
