//! The list's search, filters, sort and page, kept in the URL query so a
//! filtered list can be linked: `/meson?q=receipt&app=e2e_meson_file&type=image,pdf
//! &size=10mb&from=2026-10-01&to=2026-10-31&scan=clean&sort=size&dir=desc&page=2`, plus
//! `group=app` or `group=month` for the grouped view.

use chrono::NaiveDate;
use leptos_router::params::ParamsMap;

use crate::server::{
    FileKind, GroupBy, MyFilesFilters, MyFilesQuery, MyFilesSort, ScanState, SizeBucket,
    MY_FILES_PAGE_SIZE,
};

/// Everything about the list a link carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListState {
    /// Search and filters.
    pub filters: MyFilesFilters,
    /// Sort column.
    pub sort: MyFilesSort,
    /// Descending.
    pub desc: bool,
    /// 0-based page.
    pub page: u32,
    /// Grouped by app or month instead of the paged table.
    pub group: Option<GroupBy>,
}

impl Default for ListState {
    fn default() -> Self {
        Self {
            filters: MyFilesFilters::default(),
            sort: MyFilesSort::Uploaded,
            desc: default_desc(MyFilesSort::Uploaded),
            page: 0,
            group: None,
        }
    }
}

/// Newest and largest first; names, apps, types and scan states A to Z.
const fn default_desc(sort: MyFilesSort) -> bool {
    matches!(sort, MyFilesSort::Uploaded | MyFilesSort::Size)
}

fn list<T>(raw: Option<String>, parse: impl Fn(&str) -> Option<T>) -> Vec<T> {
    raw.map(|r| r.split(',').filter_map(|w| parse(w.trim())).collect())
        .unwrap_or_default()
}

fn date(raw: Option<String>) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw?.trim(), "%Y-%m-%d").ok()
}

/// Percent-encode a query value (everything but unreserved characters).
fn enc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl ListState {
    /// Read the state from the URL query; anything unknown falls back to the default.
    #[must_use]
    pub fn from_params(params: &ParamsMap) -> Self {
        let sort = params
            .get("sort")
            .and_then(|s| MyFilesSort::from_field(&s))
            .unwrap_or_default();
        let desc = match params.get("dir").as_deref() {
            Some("asc") => false,
            Some("desc") => true,
            _ => default_desc(sort),
        };
        let page = params
            .get("page")
            .and_then(|p| p.trim().parse::<u32>().ok())
            .map_or(0, |p| p.saturating_sub(1));
        Self {
            filters: MyFilesFilters {
                q: params.get("q").unwrap_or_default().trim().to_string(),
                apps: list(params.get("app"), |w| {
                    (!w.is_empty()).then(|| w.to_string())
                }),
                kinds: list(params.get("type"), FileKind::from_slug),
                size: params.get("size").and_then(|s| SizeBucket::from_slug(&s)),
                from: date(params.get("from")),
                to: date(params.get("to")),
                scans: list(params.get("scan"), ScanState::from_slug),
            },
            sort,
            desc,
            page,
            group: params
                .get("group")
                .and_then(|g| GroupBy::from_slug(g.trim())),
        }
    }

    /// The query string for this state, `""` for the default list.
    #[must_use]
    pub fn query_string(&self) -> String {
        let f = &self.filters;
        let join = |words: Vec<&str>| words.iter().map(|w| enc(w)).collect::<Vec<_>>().join(",");
        let mut parts: Vec<String> = Vec::new();
        if !f.q.is_empty() {
            parts.push(format!("q={}", enc(&f.q)));
        }
        if !f.apps.is_empty() {
            parts.push(format!(
                "app={}",
                join(f.apps.iter().map(String::as_str).collect())
            ));
        }
        if !f.kinds.is_empty() {
            parts.push(format!(
                "type={}",
                join(f.kinds.iter().map(|k| k.slug()).collect())
            ));
        }
        if let Some(size) = f.size {
            parts.push(format!("size={}", size.slug()));
        }
        if let Some(from) = f.from {
            parts.push(format!("from={}", from.format("%Y-%m-%d")));
        }
        if let Some(to) = f.to {
            parts.push(format!("to={}", to.format("%Y-%m-%d")));
        }
        if !f.scans.is_empty() {
            parts.push(format!(
                "scan={}",
                join(f.scans.iter().map(|s| s.slug()).collect())
            ));
        }
        if self.sort != MyFilesSort::default() {
            parts.push(format!("sort={}", self.sort.field()));
        }
        if self.desc != default_desc(self.sort) {
            parts.push(format!("dir={}", if self.desc { "desc" } else { "asc" }));
        }
        if self.page > 0 {
            parts.push(format!("page={}", self.page + 1));
        }
        if let Some(group) = self.group {
            parts.push(format!("group={}", group.slug()));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("?{}", parts.join("&"))
        }
    }

    /// Link to My Files in this state.
    #[must_use]
    pub fn href(&self) -> String {
        format!("/meson{}", self.query_string())
    }

    /// The server request for this state's page (no cursor yet).
    #[must_use]
    pub fn query(&self) -> MyFilesQuery {
        MyFilesQuery {
            filters: self.filters.clone(),
            sort: self.sort,
            desc: self.desc,
            page: self.page,
            page_size: MY_FILES_PAGE_SIZE,
            cursor: None,
        }
    }

    /// Same sort, new search and filters, back on page 1.
    #[must_use]
    pub fn with_filters(&self, filters: MyFilesFilters) -> Self {
        Self {
            filters,
            page: 0,
            ..self.clone()
        }
    }

    /// New sort, back on page 1.
    #[must_use]
    pub fn with_sort(&self, sort: MyFilesSort, desc: bool) -> Self {
        Self {
            sort,
            desc,
            page: 0,
            ..self.clone()
        }
    }

    /// Same search, filters and sort, grouped another way (or not), on page 1.
    #[must_use]
    pub fn with_group(&self, group: Option<GroupBy>) -> Self {
        Self {
            group,
            page: 0,
            ..self.clone()
        }
    }

    /// Same list, another page.
    #[must_use]
    pub fn with_page(&self, page: u32) -> Self {
        Self {
            page,
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn params(pairs: &[(&str, &str)]) -> ParamsMap {
        let mut map = ParamsMap::new();
        for (k, v) in pairs {
            map.insert((*k).to_string(), (*v).to_string());
        }
        map
    }

    #[test]
    fn default_state_has_an_empty_query() {
        let s = ListState::from_params(&params(&[]));
        assert_eq!(s, ListState::default());
        assert_eq!(s.query_string(), "");
        assert_eq!(s.href(), "/meson");
        assert!(s.desc, "newest first");
    }

    #[test]
    fn every_param_round_trips() {
        let s = ListState {
            filters: MyFilesFilters {
                q: "tax & receipts".into(),
                apps: vec!["e2e_meson_file".into(), "receipt_scan".into()],
                kinds: vec![FileKind::Image, FileKind::Pdf],
                size: Some(SizeBucket::Over10Mb),
                from: NaiveDate::from_ymd_opt(2026, 10, 1),
                to: NaiveDate::from_ymd_opt(2026, 10, 31),
                scans: vec![ScanState::Clean, ScanState::Quarantined],
            },
            sort: MyFilesSort::Size,
            desc: false,
            page: 3,
            group: Some(GroupBy::Month),
        };
        let qs = s.query_string();
        assert!(qs.contains("q=tax%20%26%20receipts"), "{qs}");
        assert!(qs.contains("type=image,pdf"), "{qs}");
        assert!(qs.contains("dir=asc"), "{qs}");
        assert!(qs.contains("page=4"), "{qs}");
        assert!(qs.contains("group=month"), "{qs}");

        // The router hands values back decoded.
        let decoded = params(&[
            ("q", "tax & receipts"),
            ("app", "e2e_meson_file,receipt_scan"),
            ("type", "image,pdf"),
            ("size", "10mb"),
            ("from", "2026-10-01"),
            ("to", "2026-10-31"),
            ("scan", "clean,quarantined"),
            ("sort", "size"),
            ("dir", "asc"),
            ("page", "4"),
            ("group", "month"),
        ]);
        assert_eq!(ListState::from_params(&decoded), s);
    }

    #[test]
    fn junk_falls_back_to_defaults() {
        let s = ListState::from_params(&params(&[
            ("sort", "colour"),
            ("dir", "sideways"),
            ("page", "zero"),
            ("type", "image,hologram"),
            ("size", "huge"),
            ("from", "yesterday"),
            ("group", "colour"),
        ]));
        assert_eq!(s.group, None);
        assert_eq!(s.sort, MyFilesSort::Uploaded);
        assert!(s.desc);
        assert_eq!(s.page, 0);
        assert_eq!(s.filters.kinds, vec![FileKind::Image]);
        assert_eq!(s.filters.size, None);
        assert_eq!(s.filters.from, None);
    }

    #[test]
    fn changing_filters_or_sort_goes_back_to_page_one() {
        let s = ListState::default().with_page(5);
        assert_eq!(s.page, 5);
        assert_eq!(s.with_sort(MyFilesSort::Name, false).page, 0);
        assert_eq!(s.with_filters(MyFilesFilters::default()).page, 0);
        let grouped = s.with_group(Some(GroupBy::App));
        assert_eq!((grouped.page, grouped.group), (0, Some(GroupBy::App)));
        let q = s.query();
        assert_eq!(q.page, 5);
        assert_eq!(q.limit(), MY_FILES_PAGE_SIZE);
    }
}
