//! Valence-backed integration tests for meson-app's My Files service logic.

#![cfg(feature = "ssr")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{as_user, owner_rid, peer_rid, seed_file, setup_valence, OWNER_USER_ID};
use meson_app::server::{
    biggest_files_for_user, get_file_for_user, list_files_for_user, preview_file_for_user,
};

/// Owner can fetch their own file by id.
#[tokio::test]
async fn meson_app_get_file_for_user_owner_happy() {
    let system = setup_valence().await;
    let file_id = seed_file(
        &system,
        "owner-1",
        owner_rid(),
        "receipt.png",
        "image/png",
        "owner-1.png",
        2048,
    )
    .await;
    let session = as_user(&system, OWNER_USER_ID);

    let row = get_file_for_user(&session, owner_rid(), &file_id)
        .await
        .expect("owner reads own file");
    assert_eq!(row.file_name, "receipt.png");
}

/// A peer's file id collapses to the same `not_found:` error as a missing id (IDOR-safe).
#[tokio::test]
async fn meson_app_get_file_for_user_peer_id_sad() {
    let system = setup_valence().await;
    let peer_file_id = seed_file(
        &system,
        "peer-1",
        peer_rid(),
        "peer-notes.txt",
        "text/plain",
        "peer-1.txt",
        128,
    )
    .await;
    let session = as_user(&system, OWNER_USER_ID);

    let peer_err = get_file_for_user(&session, owner_rid(), &peer_file_id)
        .await
        .expect_err("peer id must not resolve for a different owner");
    let missing_err = get_file_for_user(&session, owner_rid(), "e2e_meson_file:does-not-exist")
        .await
        .expect_err("missing id must not resolve");

    assert!(peer_err.to_string().contains("not_found:"), "{peer_err}");
    assert!(
        missing_err.to_string().contains("not_found:"),
        "{missing_err}"
    );
    assert_eq!(
        peer_err.to_string(),
        missing_err.to_string(),
        "foreign and missing ids must collapse to the identical wire error"
    );
}

/// Listing only returns rows owned by the requesting user.
#[tokio::test]
async fn meson_app_list_files_for_user_scoped_happy() {
    let system = setup_valence().await;
    seed_file(
        &system,
        "owner-2",
        owner_rid(),
        "owned.png",
        "image/png",
        "owner-2.png",
        4096,
    )
    .await;
    seed_file(
        &system,
        "peer-2",
        peer_rid(),
        "not-owned.png",
        "image/png",
        "peer-2.png",
        4096,
    )
    .await;
    let session = as_user(&system, OWNER_USER_ID);

    let rows = list_files_for_user(&session, owner_rid())
        .await
        .expect("list scoped to owner");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].file_name, "owned.png");
}

/// Preview answers "too big" for an oversized file before ever touching the blob store.
#[tokio::test]
async fn meson_app_preview_file_for_user_size_guard_sad() {
    const OVER_LIMIT: i64 = 5 * 1024 * 1024 + 1;
    let system = setup_valence().await;
    let file_id = seed_file(
        &system,
        "huge-1",
        owner_rid(),
        "huge.png",
        "image/png",
        "huge-1.png",
        OVER_LIMIT,
    )
    .await;
    let session = as_user(&system, OWNER_USER_ID);

    let preview = preview_file_for_user(&session, owner_rid(), &file_id)
        .await
        .expect("oversized metadata answers before blob fetch");
    assert_eq!(preview.mode, meson_app::server::PreviewMode::TooBig);
    assert!(preview.content.is_empty());
}

/// Biggest files come back largest first, capped at the limit, and only the owner's.
#[tokio::test]
async fn meson_app_biggest_files_for_user_sorted_and_scoped_happy() {
    let system = setup_valence().await;
    for (id, name, size) in [
        ("b1", "small.png", 10),
        ("b2", "big.png", 3000),
        ("b3", "mid.png", 200),
    ] {
        seed_file(
            &system,
            id,
            owner_rid(),
            name,
            "image/png",
            &format!("{id}.png"),
            size,
        )
        .await;
    }
    seed_file(
        &system,
        "b4",
        peer_rid(),
        "peer-huge.png",
        "image/png",
        "b4.png",
        99_999,
    )
    .await;
    let session = as_user(&system, OWNER_USER_ID);

    let rows = biggest_files_for_user(&session, owner_rid(), 2)
        .await
        .expect("biggest page");
    let names: Vec<&str> = rows.iter().map(|r| r.file_name.as_str()).collect();
    assert_eq!(names, ["big.png", "mid.png"]);
}

// ---------------------------------------------------------------- paged list

mod paging {
    use chrono::{Duration, TimeZone, Utc};
    use meson::generated::{E2eMesonFile, E2eMesonOwnedFile, FileFileStatus};
    use meson_app::server::{
        count_files_for_user, list_page_for_user, suggest_names_for_user, FileKind, MyFilesFilters,
        MyFilesQuery, MyFilesSort, ScanState, SizeBucket,
    };
    use valence::{Model, RecordId, Valence};

    use super::common::{as_user, owner_rid, peer_rid, setup_valence, OWNER_USER_ID};

    const MIMES: [&str; 4] = ["image/png", "application/pdf", "text/plain", "image/jpeg"];

    /// `n` rows for `owner` across both fixture tables: every third is a
    /// `receipt-…`, sizes grow with `i`, every tenth is quarantined.
    async fn seed(system: &Valence, owner: RecordId, prefix: &str, n: usize) {
        let purpose = valence::use_!(
            r"**Test:** Fixture **File** save for `meson-app server_integration` paging tests so the suite can arrange and assert persistence behavior. CI and developers running the suite only."
        );
        for i in 0..n {
            let name = if i % 3 == 0 {
                format!("receipt-{i:04}.png")
            } else {
                format!("{prefix}-{i:04}.dat")
            };
            let mime = MIMES[i % MIMES.len()].to_string();
            let size = i64::try_from(i).unwrap() * 100_000;
            let status = if i % 10 == 0 {
                FileFileStatus::Quarantined
            } else {
                FileFileStatus::Available
            };
            let at = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()
                + Duration::hours(i64::try_from(i).unwrap());
            let id = format!("{prefix}-{i:04}");
            if i % 2 == 0 {
                let row = E2eMesonFile::new(
                    name.clone(),
                    "dat".into(),
                    mime,
                    size,
                    name,
                    status,
                    owner.clone(),
                    at,
                    None,
                )
                .unwrap();
                E2eMesonFile::upsert(&id, row, system, purpose)
                    .await
                    .unwrap();
            } else {
                let row = E2eMesonOwnedFile::new(
                    name.clone(),
                    "dat".into(),
                    mime,
                    size,
                    name,
                    status,
                    owner.clone(),
                    at,
                    None,
                )
                .unwrap();
                E2eMesonOwnedFile::upsert(&id, row, system, purpose)
                    .await
                    .unwrap();
            }
        }
    }

    fn query(page: u32) -> MyFilesQuery {
        MyFilesQuery {
            page,
            page_size: 20,
            sort: MyFilesSort::Size,
            desc: true,
            ..MyFilesQuery::default()
        }
    }

    /// Pages are bounded, totals cover every page, and page 3 is the same
    /// whether it's reached by cursor or by a link straight to it.
    #[tokio::test]
    async fn meson_app_list_page_cursor_and_jump_agree_happy() {
        let system = setup_valence().await;
        seed(&system, owner_rid(), "own", 75).await;
        seed(&system, peer_rid(), "peer", 5).await;
        let session = as_user(&system, OWNER_USER_ID);

        let first = list_page_for_user(&session, owner_rid(), &query(0))
            .await
            .expect("page 1");
        assert_eq!(first.total, 75, "only the owner's rows count");
        assert_eq!(first.rows.len(), 20);
        let sizes: Vec<i64> = first.rows.iter().map(|r| r.size_bytes).collect();
        assert!(sizes.windows(2).all(|w| w[0] >= w[1]), "{sizes:?}");
        assert_eq!(first.rows[0].size_bytes, 74 * 100_000);
        assert!(first.rows.iter().all(|r| !r.app_name.contains('_')));

        // Walk with cursors to page 3.
        let mut cursor = first.next_cursor.clone();
        let mut by_cursor = first;
        for page in 1..=2 {
            by_cursor = list_page_for_user(
                &session,
                owner_rid(),
                &MyFilesQuery {
                    cursor: cursor.clone(),
                    ..query(page)
                },
            )
            .await
            .expect("next page");
            cursor = by_cursor.next_cursor.clone();
        }
        let jumped = list_page_for_user(&session, owner_rid(), &query(2))
            .await
            .expect("jump to page 3");
        let ids = |p: &meson_app::server::MyFilesPage| {
            p.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(ids(&by_cursor), ids(&jumped));
        assert_eq!(jumped.rows.len(), 20);

        // The last page is short and has no next cursor; past it is empty.
        let last = list_page_for_user(&session, owner_rid(), &query(3))
            .await
            .expect("page 4");
        assert_eq!(last.rows.len(), 15);
        assert_eq!(last.next_cursor, None);
        let past = list_page_for_user(&session, owner_rid(), &query(9))
            .await
            .expect("page 10");
        assert!(past.rows.is_empty());
        assert_eq!(past.total, 75);
    }

    /// A cursor made for another sort is ignored, not trusted.
    #[tokio::test]
    async fn meson_app_list_page_foreign_cursor_sad() {
        let system = setup_valence().await;
        seed(&system, owner_rid(), "own", 45).await;
        let session = as_user(&system, OWNER_USER_ID);
        let by_size = list_page_for_user(&session, owner_rid(), &query(0))
            .await
            .unwrap();
        let by_name = MyFilesQuery {
            sort: MyFilesSort::Name,
            desc: false,
            cursor: by_size.next_cursor,
            ..query(1)
        };
        let page = list_page_for_user(&session, owner_rid(), &by_name)
            .await
            .expect("falls back to stepping from the start");
        let names: Vec<String> = page.rows.iter().map(|r| r.file_name.clone()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        assert_eq!(page.rows.len(), 20);
    }

    /// Search, filters and their counts agree with the page totals.
    #[tokio::test]
    async fn meson_app_list_filters_and_counts_agree_happy() {
        let system = setup_valence().await;
        seed(&system, owner_rid(), "own", 60).await;
        let session = as_user(&system, OWNER_USER_ID);

        let searched = MyFilesQuery {
            filters: MyFilesFilters {
                q: "receipt".into(),
                ..MyFilesFilters::default()
            },
            ..query(0)
        };
        let page = list_page_for_user(&session, owner_rid(), &searched)
            .await
            .unwrap();
        assert_eq!(page.total, 20);
        assert!(page
            .rows
            .iter()
            .all(|r| r.file_name.starts_with("receipt-")));

        let quarantined = MyFilesFilters {
            scans: vec![ScanState::Quarantined],
            ..MyFilesFilters::default()
        };
        let page = list_page_for_user(
            &session,
            owner_rid(),
            &MyFilesQuery {
                filters: quarantined.clone(),
                ..query(0)
            },
        )
        .await
        .unwrap();
        assert_eq!(page.total, 6);

        let counts = count_files_for_user(&session, owner_rid(), &quarantined)
            .await
            .expect("counts");
        assert_eq!(counts.total, 6);
        let scan = |s: ScanState| counts.scans.iter().find(|c| c.value == s).unwrap().files;
        // The scan group ignores its own filter.
        assert_eq!(scan(ScanState::Quarantined), 6);
        assert_eq!(scan(ScanState::Clean), 54);
        let app_total: u64 = counts.apps.iter().map(|a| a.files).sum();
        assert_eq!(app_total, 6);
        assert!(counts.apps.iter().all(|a| !a.app_name.contains('_')));
        let kind = |k: FileKind| counts.kinds.iter().find(|c| c.value == k).unwrap().files;
        assert_eq!(
            kind(FileKind::Pdf),
            0,
            "quarantined rows are i % 10 == 0, all PNG/text"
        );
        let size = |b: SizeBucket| counts.sizes.iter().find(|c| c.value == b).unwrap().files;
        assert_eq!(size(SizeBucket::Over1Mb), 5, "{counts:?}");

        let everything = count_files_for_user(&session, owner_rid(), &MyFilesFilters::default())
            .await
            .unwrap();
        assert_eq!(everything.total, 60);
        let kinds_total: u64 = everything.kinds.iter().map(|c| c.files).sum();
        assert_eq!(kinds_total, 60);
    }

    /// Type-ahead: up to three names after two characters, and the total.
    #[tokio::test]
    async fn meson_app_suggest_names_happy() {
        let system = setup_valence().await;
        seed(&system, owner_rid(), "own", 30).await;
        seed(&system, peer_rid(), "peer", 30).await;
        let session = as_user(&system, OWNER_USER_ID);

        let short = suggest_names_for_user(&session, owner_rid(), "r")
            .await
            .unwrap();
        assert!(short.names.is_empty());

        let found = suggest_names_for_user(&session, owner_rid(), "rec")
            .await
            .unwrap();
        assert_eq!(found.names.len(), 3);
        assert!(found.names.iter().all(|n| n.starts_with("receipt-")));
        assert_eq!(found.total, 10, "the owner's ten receipts, not the peer's");
    }
}
