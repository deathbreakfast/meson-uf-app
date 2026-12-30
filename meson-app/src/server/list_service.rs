//! Server side of the paged My Files list: maps the page's search, filters and
//! sort onto [`meson::FileQueryAll::page`], counts filter choices with
//! [`meson::FilePageQuery::counts_by`] and answers type-ahead with
//! [`meson::suggest_names`]. Every query is owner-scoped and bounded by
//! [`meson::MAX_PAGE_LIMIT`] rows, so no request reads every file.

use chrono::{Duration, NaiveTime};
use meson::generated::{FileFields, FileFileStatus, FileModel, FileQueryAll};
use meson::{
    suggest_names, FileCountField, FileFilters, FilePageQuery, FileSortField, MAX_PAGE_LIMIT,
};
use valence::{DataUsePurpose, RecordId, SortDirection, Valence};

use super::helpers::MesonAppError;
use super::list::{
    AppCount, AppLabel, ChoiceCount, FileKind, MyFileCounts, MyFileListRow, MyFilesFilters,
    MyFilesPage, MyFilesQuery, MyFilesSort, NameSuggestions, ScanState, SizeBucket,
    SUGGESTION_LIMIT, SUGGEST_MIN_CHARS,
};
use crate::storage::view::app_display_name;

fn list_purpose() -> DataUsePurpose {
    valence::use_!(
        r"When you open **My Files**, we load **one page of the files you uploaded** in any app on this site, searched, filtered and sorted the way you asked: each file's **name, type, size, scan status, upload time** and the **app that stored it**. Only rows **you uploaded** are requested. They are **shown to you** in the My Files table, and nobody else sees them there."
    )
}

fn count_purpose() -> DataUsePurpose {
    valence::use_!(
        r"When you open **Filters** on **My Files**, we **count the files you uploaded** by **app, type, size and scan status** so each choice can say how many files it keeps. Only rows **you uploaded** are counted, and only the **counts** are **shown to you** in the Filters panel."
    )
}

fn suggest_purpose() -> DataUsePurpose {
    valence::use_!(
        r"While you type in the **My Files** search box, we look up the **names of files you uploaded** that start with what you typed, and count the files whose name contains it, so the box can **suggest up to three names** and say how many files match. Only rows **you uploaded** are read, and the suggestions are **shown only to you**."
    )
}

/// Meson filters for the page's search and filters.
pub(crate) fn file_filters(filters: &MyFilesFilters) -> FileFilters {
    let q = filters.q.trim();
    FileFilters {
        tables: filters.apps.clone(),
        mime_prefixes: filters
            .kinds
            .iter()
            .map(|k| k.mime_prefix().to_string())
            .collect(),
        size_min: filters.size.map(SizeBucket::min_bytes),
        size_max: None,
        uploaded_from: filters.from.map(|d| d.and_time(NaiveTime::MIN).and_utc()),
        // `to` is the last day included; Meson's bound is exclusive.
        uploaded_to: filters
            .to
            .map(|d| (d + Duration::days(1)).and_time(NaiveTime::MIN).and_utc()),
        statuses: filters.scans.iter().flat_map(|s| statuses(*s)).collect(),
        name_query: (!q.is_empty()).then(|| q.to_string()),
    }
}

/// Raw statuses one scan state covers.
fn statuses(state: ScanState) -> Vec<FileFileStatus> {
    match state {
        ScanState::Clean => vec![FileFileStatus::Available],
        ScanState::Scanning => vec![
            FileFileStatus::PendingVirusScan,
            FileFileStatus::VirusScanComplete,
        ],
        ScanState::Quarantined => vec![FileFileStatus::Quarantined],
    }
}

/// Meson sort field for a column.
pub(crate) const fn sort_field(sort: MyFilesSort) -> FileSortField {
    match sort {
        MyFilesSort::Name => FileSortField::Name,
        MyFilesSort::App => FileSortField::Table,
        MyFilesSort::Type => FileSortField::Mime,
        MyFilesSort::Size => FileSortField::Size,
        MyFilesSort::Scan => FileSortField::Status,
        MyFilesSort::Uploaded => FileSortField::Uploaded,
    }
}

/// Name of the app that stored files in `table`, never the bare table name.
#[must_use]
pub fn app_name(table: &str) -> String {
    meson::display_app_name(table).map_or_else(|| app_display_name(table), str::to_string)
}

pub(crate) fn app_labels(filters: &MyFilesFilters) -> Vec<AppLabel> {
    filters
        .apps
        .iter()
        .map(|table| AppLabel {
            table: table.clone(),
            app_name: app_name(table),
        })
        .collect()
}

fn list_row(row: &FileModel) -> Option<MyFileListRow> {
    let rid = row.id.clone()?;
    Some(MyFileListRow {
        id: rid.to_string(),
        app_name: app_name(rid.table()),
        file_name: row.file_name().clone(),
        mime_type: row.mime_type().clone(),
        size_bytes: *row.size_bytes(),
        file_status: row.file_status().to_string(),
        uploaded_at: *row.uploaded_at(),
    })
}

/// Wrap Meson's cursor with the query it belongs to and the page it opens:
/// `<fingerprint>.<page>.<meson cursor>`.
fn wrap_cursor(query: &MyFilesQuery, page: u32, inner: &str) -> String {
    format!("{}.{page}.{inner}", query.fingerprint())
}

/// Meson's cursor out of [`MyFilesQuery::cursor`], when it was made for this
/// query and opens the page asked for.
fn unwrap_cursor(query: &MyFilesQuery) -> Option<String> {
    let raw = query.cursor.as_deref()?;
    let mut parts = raw.splitn(3, '.');
    let (fp, page, inner) = (parts.next()?, parts.next()?, parts.next()?);
    (fp == query.fingerprint() && page.parse::<u32>().ok()? == query.page && !inner.is_empty())
        .then(|| inner.to_string())
}

fn base_query(owner: &RecordId, query: &MyFilesQuery) -> FilePageQuery {
    FilePageQuery {
        filters: file_filters(&query.filters),
        sort: sort_field(query.sort),
        direction: if query.desc {
            SortDirection::Desc
        } else {
            SortDirection::Asc
        },
        ..FilePageQuery::new(owner.clone())
    }
}

/// One page of `owner`'s files.
///
/// With a cursor from the previous page this is one bounded query. Without one
/// (a link straight to page 5, or a page reached by Previous) it steps forward
/// from the start in chunks of up to [`MAX_PAGE_LIMIT`] rows, each a bounded
/// keyset query; only the last chunk's rows are kept.
pub async fn list_page_for_user(
    v: &Valence,
    owner: RecordId,
    query: &MyFilesQuery,
) -> Result<MyFilesPage, MesonAppError> {
    let limit = query.limit().clamp(1, MAX_PAGE_LIMIT);
    let base = base_query(&owner, query);
    let io = |e| MesonAppError::io_source("list files page failed", e);

    let mut cursor = unwrap_cursor(query);
    if cursor.is_none() {
        let mut skip = u64::from(query.page) * u64::from(limit);
        while skip > 0 {
            let step = u32::try_from(skip.min(u64::from(MAX_PAGE_LIMIT))).unwrap_or(MAX_PAGE_LIMIT);
            let walked = FileQueryAll::page(
                v,
                list_purpose(),
                FilePageQuery {
                    limit: step,
                    cursor: cursor.clone(),
                    ..base.clone()
                },
            )
            .await
            .map_err(io)?;
            match walked.next_cursor {
                Some(next) => cursor = Some(next),
                // Past the last page: nothing to show, but keep the total.
                None => {
                    return Ok(MyFilesPage {
                        rows: Vec::new(),
                        next_cursor: None,
                        total: walked.total,
                        filtered_apps: app_labels(&query.filters),
                    })
                }
            }
            skip -= u64::from(step);
        }
    }

    let page = FileQueryAll::page(
        v,
        list_purpose(),
        FilePageQuery {
            limit,
            cursor,
            ..base
        },
    )
    .await
    .map_err(io)?;
    Ok(MyFilesPage {
        rows: page
            .rows
            .iter()
            .filter_map(|row| {
                let mapped = list_row(row);
                if mapped.is_none() {
                    tracing::warn!(outcome = "skip_row", "File row missing id; skipped");
                }
                mapped
            })
            .collect(),
        next_cursor: page
            .next_cursor
            .map(|inner| wrap_cursor(query, query.page + 1, &inner)),
        total: page.total,
        filtered_apps: app_labels(&query.filters),
    })
}

/// Rows `filters` match, read as one bounded page's total.
async fn total_for(
    v: &Valence,
    owner: &RecordId,
    filters: FileFilters,
) -> Result<u64, MesonAppError> {
    let query = FilePageQuery {
        limit: 1,
        filters,
        ..FilePageQuery::new(owner.clone())
    };
    FileQueryAll::page(v, count_purpose(), query)
        .await
        .map(|p| p.total)
        .map_err(|e| MesonAppError::io_source("count files failed", e))
}

/// Filter-choice counts under `filters` (see [`MyFileCounts`]).
pub async fn count_files_for_user(
    v: &Valence,
    owner: RecordId,
    filters: &MyFilesFilters,
) -> Result<MyFileCounts, MesonAppError> {
    let io = |e| MesonAppError::io_source("count files failed", e);
    let given = file_filters(filters);
    let query = FilePageQuery {
        filters: given.clone(),
        ..FilePageQuery::new(owner.clone())
    };

    let mut apps: Vec<AppCount> = query
        .counts_by(v, count_purpose(), FileCountField::Table)
        .await
        .map_err(io)?
        .into_iter()
        .map(|c| AppCount {
            app_name: app_name(&c.key),
            table: c.key,
            files: c.files,
        })
        .collect();
    apps.sort_by(|a, b| a.app_name.cmp(&b.app_name).then(a.table.cmp(&b.table)));

    let by_prefix = query
        .counts_by(v, count_purpose(), FileCountField::MimePrefix)
        .await
        .map_err(io)?;
    let mut kinds = Vec::new();
    for kind in FileKind::ALL {
        let files = if kind == FileKind::Pdf {
            // A sub-type: `counts_by` groups on the part before the `/`.
            let pdf = FileFilters {
                mime_prefixes: vec![kind.mime_prefix().to_string()],
                ..given.clone()
            };
            total_for(v, &owner, pdf).await?
        } else {
            by_prefix
                .iter()
                .filter(|c| c.key == kind.mime_prefix())
                .map(|c| c.files)
                .sum()
        };
        kinds.push(ChoiceCount { value: kind, files });
    }

    let mut sizes = Vec::new();
    for bucket in SizeBucket::ALL {
        let narrowed = FileFilters {
            size_min: Some(bucket.min_bytes()),
            ..given.clone()
        };
        sizes.push(ChoiceCount {
            value: bucket,
            files: total_for(v, &owner, narrowed).await?,
        });
    }

    let by_status = query
        .counts_by(v, count_purpose(), FileCountField::Status)
        .await
        .map_err(io)?;
    let scans = ScanState::ALL
        .into_iter()
        .map(|state| ChoiceCount {
            value: state,
            files: by_status
                .iter()
                .filter(|c| ScanState::from_status(&c.key) == state)
                .map(|c| c.files)
                .sum(),
        })
        .collect();

    Ok(MyFileCounts {
        total: total_for(v, &owner, given).await?,
        apps,
        kinds,
        sizes,
        scans,
    })
}

/// Up to [`SUGGESTION_LIMIT`] names starting with `prefix`, and how many
/// files contain it.
pub async fn suggest_names_for_user(
    v: &Valence,
    owner: RecordId,
    prefix: &str,
) -> Result<NameSuggestions, MesonAppError> {
    let prefix = prefix.trim();
    if prefix.chars().count() < SUGGEST_MIN_CHARS {
        return Ok(NameSuggestions::default());
    }
    let names = suggest_names(v, suggest_purpose(), &owner, prefix, SUGGESTION_LIMIT)
        .await
        .map_err(|e| MesonAppError::io_source("suggest file names failed", e))?;
    let total = total_for(
        v,
        &owner,
        FileFilters {
            name_query: Some(prefix.to_string()),
            ..FileFilters::default()
        },
    )
    .await?;
    Ok(NameSuggestions { names, total })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use chrono::{NaiveDate, TimeZone, Utc};

    use super::*;

    #[test]
    fn filters_map_onto_meson() {
        let f = MyFilesFilters {
            q: "  receipt ".into(),
            apps: vec!["e2e_meson_file".into()],
            kinds: vec![FileKind::Image, FileKind::Pdf],
            size: Some(SizeBucket::Over10Mb),
            from: NaiveDate::from_ymd_opt(2026, 10, 1),
            to: NaiveDate::from_ymd_opt(2026, 10, 31),
            scans: vec![ScanState::Scanning],
        };
        let m = file_filters(&f);
        assert_eq!(m.name_query.as_deref(), Some("receipt"));
        assert_eq!(m.tables, vec!["e2e_meson_file".to_string()]);
        assert_eq!(m.mime_prefixes, vec!["image", "application/pdf"]);
        assert_eq!(m.size_min, Some(10_000_000));
        assert_eq!(
            m.uploaded_from,
            Some(Utc.with_ymd_and_hms(2026, 10, 1, 0, 0, 0).unwrap())
        );
        assert_eq!(
            m.uploaded_to,
            Some(Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap())
        );
        assert_eq!(
            m.statuses,
            vec![
                FileFileStatus::PendingVirusScan,
                FileFileStatus::VirusScanComplete
            ]
        );
        assert_eq!(file_filters(&MyFilesFilters::default()).name_query, None);
    }

    #[test]
    fn sort_columns_map_onto_meson() {
        assert_eq!(sort_field(MyFilesSort::App), FileSortField::Table);
        assert_eq!(sort_field(MyFilesSort::Type), FileSortField::Mime);
        assert_eq!(sort_field(MyFilesSort::Scan), FileSortField::Status);
        assert_eq!(sort_field(MyFilesSort::Uploaded), FileSortField::Uploaded);
    }

    #[test]
    fn cursor_only_opens_the_page_and_query_it_was_made_for() {
        let q = MyFilesQuery {
            page: 1,
            ..MyFilesQuery::default()
        };
        let wrapped = wrap_cursor(&q, 1, "abc.def");
        let with = MyFilesQuery {
            cursor: Some(wrapped.clone()),
            ..q.clone()
        };
        assert_eq!(unwrap_cursor(&with).as_deref(), Some("abc.def"));

        let other_page = MyFilesQuery {
            page: 2,
            ..with.clone()
        };
        assert_eq!(unwrap_cursor(&other_page), None);

        let other_sort = MyFilesQuery {
            sort: MyFilesSort::Size,
            ..with.clone()
        };
        assert_eq!(unwrap_cursor(&other_sort), None);

        let junk = MyFilesQuery {
            cursor: Some("nonsense".into()),
            ..q
        };
        assert_eq!(unwrap_cursor(&junk), None);
    }

    #[test]
    fn app_names_never_fall_back_to_raw_table_names() {
        assert_eq!(app_name("receipt_scan"), "Receipt scanner");
        assert_eq!(
            app_name("some_unregistered_table"),
            "Some unregistered table"
        );
    }
}
