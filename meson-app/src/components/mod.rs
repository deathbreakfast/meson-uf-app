//! Shared Meson My Files UI pieces.

mod delete_dialog;
mod download;
mod error_bar;
mod file_status_badge;
mod keeps_dialog;
mod scan_badge;

pub use delete_dialog::{DeleteDialog, DeleteTarget};
pub use download::{save_download, start_download};
pub use error_bar::{classify, ErrorBar, ErrorKind, NotInYourFiles};
pub use file_status_badge::FileStatusBadge;
pub use keeps_dialog::KeepsDialog;
pub use scan_badge::{scan_color, ScanBadge};
