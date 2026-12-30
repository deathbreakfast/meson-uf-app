//! `IsolatedLab` / SSR UI render e2e for the My Files list page chrome.

#![cfg(feature = "ssr")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::ui_render::render_html;
use leptos::prelude::*;
use meson_app::components::ErrorBar;
use meson_app::components::ScanBadge;
use meson_app::storage::view::{
    CopiesSource, HistoryState, PriceSource, SizeSource, StorageView, Totals,
};
use meson_app::StorageSummaryLine;
use uf_product::components::{Body1, ContentContainer, Title3};

/// Scan column: Clean, Scanning or Quarantined, one word a person would use.
#[test]
fn e2e_l01_my_files_scan_badges_happy() {
    let html = render_html(move || {
        view! {
            <ContentContainer data_testid="meson-my-files">
                <ScanBadge status="available" />
                <ScanBadge status="pending_virus_scan" />
                <ScanBadge status="virus_scan_complete" />
                <ScanBadge status="quarantined" />
            </ContentContainer>
        }
        .into_any()
    });
    assert!(html.contains("data-testid=\"meson-my-files\""), "{html}");
    for (scan, label) in [
        ("clean", "Clean"),
        ("scanning", "Scanning"),
        ("quarantined", "Quarantined"),
    ] {
        assert!(
            html.contains(&format!("data-scan=\"{scan}\"")),
            "{scan}: {html}"
        );
        assert!(html.contains(label), "{label}: {html}");
    }
    assert!(!html.contains("pending_virus_scan"), "{html}");
}

/// Page chrome: title and the sentence that says whose files these are.
#[test]
fn e2e_l02_my_files_title_and_subtitle_happy() {
    let html = render_html(move || {
        view! {
            <ContentContainer data_testid="meson-my-files">
                <Title3>"My Files"</Title3>
                <Body1>"Files you uploaded in any app on this site. Only you can see them here."</Body1>
            </ContentContainer>
        }
        .into_any()
    });
    assert!(html.contains("My Files"), "{html}");
    assert!(html.contains("Only you can see them here."), "{html}");
}

/// Error state: the real `ErrorBar` says what happened and never prints the raw text.
#[test]
fn e2e_l03_my_files_error_state_sad() {
    let html = render_html(move || {
        view! {
            <ContentContainer data_testid="meson-my-files">
                <ErrorBar
                    error=ServerFnError::new("io: list files failed")
                    what="your files"
                    on_retry=Callback::new(|()| {})
                />
            </ContentContainer>
        }
        .into_any()
    });
    assert!(html.contains("data-testid=\"meson-my-files\""), "{html}");
    assert!(
        html.contains("Couldn&#x27;t load your files") || html.contains("Couldn't load your files"),
        "{html}"
    );
    assert!(html.contains("Try again"), "{html}");
    assert!(
        !html.contains("io:") && !html.contains("list files failed"),
        "{html}"
    );
}

/// A broken session reads as a sign-in problem, with no backend detail.
#[test]
fn e2e_l03b_my_files_sign_in_state_sad() {
    let html = render_html(move || {
        view! {
            <ErrorBar
                error=ServerFnError::new("auth: Failed to build Valence: db down")
                what="your files"
                on_retry=Callback::new(|()| {})
            />
        }
        .into_any()
    });
    assert!(html.contains("Sign in again to see your files"), "{html}");
    assert!(html.contains("Sign in again"), "{html}");
    assert!(
        !html.contains("auth:") && !html.contains("db down"),
        "{html}"
    );
}

/// Summary line: size, cost and the link to the Storage page.
#[test]
fn e2e_l03_my_files_storage_summary_happy() {
    let storage = StorageView {
        size: SizeSource::Unavailable,
        copies: CopiesSource::Reported(3),
        copies_reported: Some(3),
        price: PriceSource::Set {
            per_gb_month: 0.023,
            currency: "USD".into(),
        },
        history: HistoryState::NoneYet,
        missing_size_files: 0,
        totals: Totals {
            files: 3,
            bytes: 18_400_000_000,
            bytes_with_copies: 55_200_000_000,
            cost_per_month: Some(1.27),
        },
        by_app: vec![],
    };
    let html = render_html(move || view! { <StorageSummaryLine view=storage /> }.into_any());
    assert!(html.contains("my-files-storage-summary"), "{html}");
    assert!(html.contains("18.4 GB used"), "{html}");
    assert!(html.contains("$1.27"), "{html}");
    assert!(html.contains("href=\"/meson/storage\""), "{html}");
}
