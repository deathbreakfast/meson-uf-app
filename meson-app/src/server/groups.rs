//! My Files grouped by app or by upload month: each group's file count and
//! size under the list's search and filters ([`group_my_files`]).

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use super::list::{AppLabel, MyFilesFilters};

/// What the list is grouped by.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    /// The app (File table) that stored each file.
    App,
    /// The month (UTC) each file was uploaded.
    Month,
}

impl GroupBy {
    /// Both groupings, in the Group by menu's order.
    pub const ALL: [Self; 2] = [Self::App, Self::Month];

    /// Word in the URL (`group=app`).
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Month => "month",
        }
    }

    /// Parse a URL word.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.slug() == raw)
    }

    /// Label in the Group by menu.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::App => "App",
            Self::Month => "Month",
        }
    }
}

/// One group of files.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileGroup {
    /// File table name for an app, `2026-11` for a month.
    pub key: String,
    /// "Finance", or "November 2026".
    pub label: String,
    /// Files in the group under the search and filters.
    pub files: u64,
    /// Their size.
    pub bytes: i64,
}

impl FileGroup {
    /// First and last day of a month group (`None` for an app group).
    #[must_use]
    pub fn month_days(&self) -> Option<(NaiveDate, NaiveDate)> {
        month_days(&self.key)
    }
}

/// First and last day of the month a `2026-11` key names.
#[must_use]
pub fn month_days(key: &str) -> Option<(NaiveDate, NaiveDate)> {
    let first = NaiveDate::parse_from_str(&format!("{key}-01"), "%Y-%m-%d").ok()?;
    let next = if first.month() == 12 {
        NaiveDate::from_ymd_opt(first.year() + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1)?
    };
    Some((first, next.pred_opt()?))
}

/// "November 2026" for `2026-11`.
#[must_use]
pub fn month_label(key: &str) -> String {
    month_days(key).map_or_else(
        || key.to_string(),
        |(first, _)| first.format("%B %Y").to_string(),
    )
}

/// The groups for the list's search and filters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MyFileGroups {
    /// Apps by name, or months newest first. Empty groups are left out.
    pub groups: Vec<FileGroup>,
    /// Names of the apps the App filter picked, for its Tags.
    pub filtered_apps: Vec<AppLabel>,
}

/// The session user's files under `filters`, counted and sized per app or per month.
#[uf_product_macros::server]
pub async fn group_my_files(
    filters: MyFilesFilters,
    by: GroupBy,
) -> Result<MyFileGroups, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use super::helpers::{session_user_record_id, session_valence_from_ctx, MesonAppError};

        let ctx = higgs::Higgs::from_request().await?;
        let v = session_valence_from_ctx(&ctx).map_err(MesonAppError::into_server_fn)?;
        let user_rid = session_user_record_id(&ctx).map_err(MesonAppError::into_server_fn)?;
        ssr::groups_for_user(&v, &user_rid, &filters, by)
            .await
            .map_err(MesonAppError::into_server_fn)
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = (filters, by);
        Err(ServerFnError::new("ssr required"))
    }
}

#[cfg(feature = "ssr")]
pub(crate) mod ssr {
    use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc};
    use meson::generated::{FileFields, FileFileStatus, FileQueryAll};
    use meson::{file_tables, FileFilters, FilePageQuery, FileSortField};
    use valence::{
        DataUsePurpose, DateTimePredicate, IntPredicate, QueryCore, RecordId, RecordPredicate,
        SortDirection, StringPredicate, Valence, WhereClause,
    };

    use super::{month_label, FileGroup, GroupBy, MyFileGroups};
    use crate::server::helpers::MesonAppError;
    use crate::server::list::MyFilesFilters;
    use crate::server::list_service::{app_labels, app_name, file_filters};

    fn group_purpose() -> DataUsePurpose {
        valence::use_!(
            r"When you **group My Files** by app or by month, we **count the files you uploaded** in each app or each month and **add up their sizes**, under the search and filters you picked. Only rows **you uploaded** are counted, and only the **counts and sizes** are **shown to you** as each group's heading."
        )
    }

    fn io(e: valence::Error) -> MesonAppError {
        MesonAppError::io_source("group files failed", e)
    }

    /// `owner`'s rows in `table` under `filters`, as Meson's list and counts
    /// filter them.
    fn filtered(v: &Valence, table: &str, owner: &RecordId, filters: &FileFilters) -> QueryCore {
        let (mut base, v2) = FileQueryAll::query(v, group_purpose()).into_parts();
        base.table = table.to_string();
        let (mut core, _) = FileQueryAll::from_parts(base, v2)
            .where_uploaded_by(RecordPredicate::Equals(owner.clone()))
            .into_parts();
        if !filters.mime_prefixes.is_empty() {
            let groups = filters
                .mime_prefixes
                .iter()
                .flat_map(|p| {
                    let mime = |pred| vec![WhereClause::String("mime_type".to_string(), pred)];
                    if p.contains('/') {
                        vec![mime(StringPredicate::StartsWith(p.clone()))]
                    } else {
                        vec![
                            mime(StringPredicate::Equals(p.clone())),
                            mime(StringPredicate::StartsWith(format!("{p}/"))),
                        ]
                    }
                })
                .collect();
            core = core.where_any(groups);
        }
        if !filters.statuses.is_empty() {
            let groups = filters
                .statuses
                .iter()
                .map(|s: &FileFileStatus| {
                    vec![WhereClause::String(
                        "file_status".to_string(),
                        StringPredicate::Equals(s.as_str().to_string()),
                    )]
                })
                .collect();
            core = core.where_any(groups);
        }
        if let Some(min) = filters.size_min {
            core = core.where_int(
                "size_bytes".to_string(),
                IntPredicate::GreaterThanOrEqual(min),
            );
        }
        if let Some(max) = filters.size_max {
            core = core.where_int("size_bytes".to_string(), IntPredicate::LessThanOrEqual(max));
        }
        if let Some(from) = filters.uploaded_from {
            core = core.where_any(vec![
                vec![WhereClause::DateTime(
                    "uploaded_at".to_string(),
                    DateTimePredicate::After(from),
                )],
                vec![WhereClause::DateTime(
                    "uploaded_at".to_string(),
                    DateTimePredicate::Equals(from),
                )],
            ]);
        }
        if let Some(to) = filters.uploaded_to {
            core = core.where_datetime("uploaded_at".to_string(), DateTimePredicate::Before(to));
        }
        if let Some(q) = filters.name_query.as_deref().filter(|q| !q.is_empty()) {
            core = core.where_string(
                "file_name".to_string(),
                StringPredicate::Contains(q.to_string()),
            );
        }
        core
    }

    /// Files and bytes under `filters`, summed over the File tables it reads.
    async fn total(
        v: &Valence,
        owner: &RecordId,
        filters: &FileFilters,
        tables: &[String],
    ) -> Result<(u64, i64), MesonAppError> {
        let mut files = 0_u64;
        let mut bytes = 0_i64;
        for table in tables {
            for group in filtered(v, table, owner, filters)
                .sum_values("size_bytes", None, v, group_purpose())
                .await
                .map_err(io)?
            {
                files += group.rows;
                bytes = bytes.saturating_add(group.sum);
            }
        }
        Ok((files, bytes))
    }

    /// File tables `filters` reads, in name order.
    fn tables_for(filters: &FileFilters) -> Vec<String> {
        let mut tables = file_tables();
        if !filters.tables.is_empty() {
            tables.retain(|t| filters.tables.contains(t));
        }
        tables.sort();
        tables.dedup();
        tables
    }

    /// Upload time of the oldest or newest file under `filters`.
    async fn edge(
        v: &Valence,
        owner: &RecordId,
        filters: &FileFilters,
        direction: SortDirection,
    ) -> Result<Option<DateTime<Utc>>, MesonAppError> {
        let page = FileQueryAll::page(
            v,
            group_purpose(),
            FilePageQuery {
                limit: 1,
                filters: filters.clone(),
                sort: FileSortField::Uploaded,
                direction,
                ..FilePageQuery::new(owner.clone())
            },
        )
        .await
        .map_err(io)?;
        Ok(page.rows.first().map(|row| *row.uploaded_at()))
    }

    /// First instant of the month after `day`'s.
    fn next_month(day: NaiveDate) -> NaiveDate {
        let (y, m) = if day.month() == 12 {
            (day.year() + 1, 1)
        } else {
            (day.year(), day.month() + 1)
        };
        NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(day)
    }

    /// Month keys from `newest` back to `oldest`, both included.
    pub(crate) fn months_between(oldest: NaiveDate, newest: NaiveDate) -> Vec<String> {
        let mut out = Vec::new();
        let mut month = NaiveDate::from_ymd_opt(oldest.year(), oldest.month(), 1).unwrap_or(oldest);
        while month <= newest {
            out.push(month.format("%Y-%m").to_string());
            month = next_month(month);
        }
        out.reverse();
        out
    }

    /// `filters` narrowed to the month `key` names.
    fn in_month(filters: &FileFilters, key: &str) -> Option<FileFilters> {
        let (first, last) = super::month_days(key)?;
        let start = first.and_time(NaiveTime::MIN).and_utc();
        let end = next_month(last).and_time(NaiveTime::MIN).and_utc();
        Some(FileFilters {
            uploaded_from: Some(filters.uploaded_from.map_or(start, |f| f.max(start))),
            uploaded_to: Some(filters.uploaded_to.map_or(end, |t| t.min(end))),
            ..filters.clone()
        })
    }

    pub(crate) async fn groups_for_user(
        v: &Valence,
        owner: &RecordId,
        given: &MyFilesFilters,
        by: GroupBy,
    ) -> Result<MyFileGroups, MesonAppError> {
        let filters = file_filters(given);
        let tables = tables_for(&filters);
        let mut groups = Vec::new();
        match by {
            GroupBy::App => {
                for table in &tables {
                    let (files, bytes) =
                        total(v, owner, &filters, std::slice::from_ref(table)).await?;
                    if files > 0 {
                        groups.push(FileGroup {
                            key: table.clone(),
                            label: app_name(table),
                            files,
                            bytes,
                        });
                    }
                }
                groups.sort_by(|a, b| a.label.cmp(&b.label).then(a.key.cmp(&b.key)));
            }
            GroupBy::Month => {
                let oldest = edge(v, owner, &filters, SortDirection::Asc).await?;
                let newest = edge(v, owner, &filters, SortDirection::Desc).await?;
                if let (Some(oldest), Some(newest)) = (oldest, newest) {
                    for key in months_between(oldest.date_naive(), newest.date_naive()) {
                        let Some(month) = in_month(&filters, &key) else {
                            continue;
                        };
                        let (files, bytes) = total(v, owner, &month, &tables).await?;
                        if files > 0 {
                            groups.push(FileGroup {
                                label: month_label(&key),
                                key,
                                files,
                                bytes,
                            });
                        }
                    }
                }
            }
        }
        Ok(MyFileGroups {
            groups,
            filtered_apps: app_labels(given),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn group_words_round_trip() {
        for g in GroupBy::ALL {
            assert_eq!(GroupBy::from_slug(g.slug()), Some(g));
        }
        assert_eq!(GroupBy::from_slug("colour"), None);
    }

    #[test]
    fn months_have_days_and_names() {
        assert_eq!(
            month_days("2026-02"),
            Some((
                NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
                NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
            ))
        );
        assert_eq!(
            month_days("2026-12").map(|(_, last)| last),
            NaiveDate::from_ymd_opt(2026, 12, 31)
        );
        assert_eq!(month_days("junk"), None);
        assert_eq!(month_label("2026-11"), "November 2026");
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn months_run_newest_first() {
        let oldest = NaiveDate::from_ymd_opt(2025, 11, 20).unwrap();
        let newest = NaiveDate::from_ymd_opt(2026, 2, 3).unwrap();
        assert_eq!(
            ssr::months_between(oldest, newest),
            vec!["2026-02", "2026-01", "2025-12", "2025-11"]
        );
        assert_eq!(ssr::months_between(newest, newest), vec!["2026-02"]);
    }
}
