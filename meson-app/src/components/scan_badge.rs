//! The list's Scan column: Clean, Scanning or Quarantined as a tinted Badge.

use leptos::prelude::*;
use uf_product::primitives::{Badge, BadgeAppearance, BadgeColor, BadgeSize};

use crate::server::ScanState;

/// Badge color for a scan state.
#[must_use]
pub const fn scan_color(state: ScanState) -> BadgeColor {
    match state {
        ScanState::Clean => BadgeColor::Success,
        ScanState::Scanning => BadgeColor::Informative,
        ScanState::Quarantined => BadgeColor::Danger,
    }
}

/// Scan result of a file from its raw `file_status`.
#[component]
pub fn ScanBadge(
    /// Raw status from the File row (`available`, `pending_virus_scan`, …).
    #[prop(into)]
    status: String,
) -> impl IntoView {
    let state = ScanState::from_status(&status);
    view! {
        <span data-testid="meson-scan-badge" data-scan=state.slug()>
            <Badge appearance=BadgeAppearance::Tint color=scan_color(state) size=BadgeSize::Small>
                {state.label()}
            </Badge>
        </span>
    }
}
