//! Bulk actions on My Files: the selection across pages, the toolbar that
//! replaces search and filters while rows are selected, and the Download
//! dialog that zips the selection.
//!
//! The selection lives on the page, keyed by file id, so it survives paging:
//! the table only ever holds the ids on its current page, and a change there
//! is merged back in. Changing the search, a filter or the grouping clears it.

use std::collections::{BTreeMap, HashSet};

use leptos::prelude::*;
use leptos::task::spawn_local;
use uf_product::components::{Body1, Body1Strong, Caption1, SpacingSize};
use uf_product::primitives::{
    Button, ButtonAppearance, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface,
    DialogTitle, Flex, FlexAlign, FlexWrap, MessageBar, MessageBarBody, MessageBarIntent,
    MessageBarLayout, MessageBarTitle, Spinner,
};

use crate::components::{save_download, DeleteTarget};
use crate::format::size_label;
use crate::pages::storage::format::format_count;
use crate::server::{
    download_my_files, DownloadPayload, MyFileListRow, ScanState, SkipWhy, SkippedFile, ZipLimits,
    ZipOutcome,
};

/// Names a note lists before "and N more".
const NAMED_FILES: usize = 5;

/// What the bulk actions need to know about a selected file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedFile {
    /// Full `table:id`.
    pub id: String,
    /// Original upload name.
    pub file_name: String,
    /// The app that stored it.
    pub app_name: String,
    /// Size in bytes.
    pub size_bytes: i64,
    /// Where its virus scan is.
    pub scan: ScanState,
}

impl From<&MyFileListRow> for SelectedFile {
    fn from(row: &MyFileListRow) -> Self {
        Self {
            id: row.id.clone(),
            file_name: row.file_name.clone(),
            app_name: row.app_name.clone(),
            size_bytes: row.size_bytes,
            scan: ScanState::from_status(&row.file_status),
        }
    }
}

impl SelectedFile {
    /// The file as the delete dialog takes it.
    #[must_use]
    pub fn delete_target(&self) -> DeleteTarget {
        DeleteTarget {
            id: self.id.clone(),
            file_name: self.file_name.clone(),
            app_name: self.app_name.clone(),
            size_bytes: self.size_bytes,
            quarantined: self.scan == ScanState::Quarantined,
        }
    }
}

/// Every selected file, across pages, by id.
pub type Selection = BTreeMap<String, SelectedFile>;

/// Fold the table's checked ids for the rows on this page into the selection.
/// Rows on other pages keep their state.
pub fn merge_page(selection: &mut Selection, page: &[SelectedFile], checked: &HashSet<String>) {
    for file in page {
        if checked.contains(&file.id) {
            selection
                .entry(file.id.clone())
                .or_insert_with(|| file.clone());
        } else {
            selection.remove(&file.id);
        }
    }
}

/// The ids on this page that are selected, for the table's checkboxes.
#[must_use]
pub fn page_selection(selection: &Selection, page: &[SelectedFile]) -> HashSet<String> {
    page.iter()
        .filter(|f| selection.contains_key(&f.id))
        .map(|f| f.id.clone())
        .collect()
}

fn count(n: usize) -> String {
    format_count(i64::try_from(n).unwrap_or(i64::MAX))
}

/// "1 file" or "2,671 files".
fn files_label(n: usize) -> String {
    if n == 1 {
        "1 file".to_string()
    } else {
        format!("{} files", count(n))
    }
}

/// "a.png, b.png" or "a.png, …, e.png and 3 more".
fn names(list: &[String]) -> String {
    let shown = list
        .iter()
        .take(NAMED_FILES)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match list.len().saturating_sub(NAMED_FILES) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Before zipping: which selected files won't be in it.
#[must_use]
pub fn left_out_before(files: &[SelectedFile]) -> Option<String> {
    let out: Vec<&SelectedFile> = files
        .iter()
        .filter(|f| f.scan != ScanState::Clean)
        .collect();
    match out.as_slice() {
        [] => None,
        [one] => Some(match one.scan {
            ScanState::Quarantined => {
                format!("{} is quarantined, so it isn't included.", one.file_name)
            }
            _ => format!(
                "{} is still being scanned, so it isn't included.",
                one.file_name
            ),
        }),
        many => Some(format!(
            "{} are quarantined or still being scanned, so they aren't included.",
            files_label(many.len())
        )),
    }
}

/// After zipping: one sentence per reason, naming the files.
#[must_use]
pub fn left_out_after(skipped: &[SkippedFile], selection: &Selection) -> Vec<String> {
    let name_of = |id: &str| {
        selection
            .get(id)
            .map_or_else(|| id.to_string(), |f| f.file_name.clone())
    };
    [SkipWhy::Quarantined, SkipWhy::Scanning, SkipWhy::Missing]
        .into_iter()
        .filter_map(|why| {
            let list: Vec<String> = skipped
                .iter()
                .filter(|s| s.why == why)
                .map(|s| name_of(&s.id))
                .collect();
            let n = list.len();
            if n == 0 {
                return None;
            }
            let what = match why {
                SkipWhy::Quarantined => "quarantined",
                SkipWhy::Scanning => "still being scanned",
                SkipWhy::Missing => "no longer in storage",
            };
            let noun = if n == 1 { "file was" } else { "files were" };
            Some(match why {
                SkipWhy::Quarantined => format!(
                    "{} quarantined {noun} left out: {}.",
                    count(n),
                    names(&list)
                ),
                _ => format!(
                    "{} {noun} left out because {} {what}: {}.",
                    count(n),
                    if n == 1 { "it's" } else { "they're" },
                    names(&list)
                ),
            })
        })
        .collect()
}

/// "4 selected", Download, Delete and Clear selection.
#[component]
pub fn SelectionBar(
    /// The selection.
    selection: RwSignal<Selection>,
    /// Open the Download dialog.
    on_download: Callback<()>,
    /// Open the Delete dialog.
    on_delete: Callback<()>,
) -> impl IntoView {
    let label = move || format!("{} selected", count(selection.with(BTreeMap::len)));
    view! {
        <div id="meson-selection-bar" data-testid="meson-selection-bar">
            <Flex align=FlexAlign::Center wrap=FlexWrap::Wrap gap=SpacingSize::Size120.flex_gap()>
                <span data-testid="meson-selection-count"><Body1Strong>{label}</Body1Strong></span>
                <Button
                    appearance=ButtonAppearance::Secondary
                    icon=icondata::AiDownloadOutlined
                    attr:data-testid="meson-bulk-download"
                    on_click=Callback::new(move |_| on_download.run(()))
                >
                    "Download"
                </Button>
                <Button
                    appearance=ButtonAppearance::Secondary
                    icon=icondata::AiDeleteOutlined
                    attr:data-testid="meson-bulk-delete"
                    on_click=Callback::new(move |_| on_delete.run(()))
                >
                    "Delete"
                </Button>
                <Button
                    appearance=ButtonAppearance::Subtle
                    attr:data-testid="meson-selection-clear"
                    on_click=Callback::new(move |_| selection.set(Selection::new()))
                >
                    "Clear selection"
                </Button>
            </Flex>
        </div>
    }
}

/// Where the Download dialog is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ZipPhase {
    /// Past the limits: asking before building in the background.
    AskBackground,
    /// Zipping while the dialog waits.
    Preparing,
    /// The zip is here.
    Ready {
        payload: DownloadPayload,
        files: u64,
        bytes: i64,
        left_out: Vec<String>,
    },
    /// The background task took it.
    Queued,
    /// Meson didn't make the zip.
    Failed,
}

/// The Download dialog for the selection.
#[component]
pub fn DownloadDialog(
    /// Open state.
    open: RwSignal<bool>,
    /// The selection to zip.
    selection: RwSignal<Selection>,
    /// When to offer a background zip; `None` until the server answers.
    #[prop(into)]
    limits: Signal<Option<ZipLimits>>,
) -> impl IntoView {
    let phase = RwSignal::new(ZipPhase::Preparing);
    // A newer start or a Cancel makes an older answer stale.
    let generation = StoredValue::new(0_u64);
    let files = Memo::new(move |_| selection.with(|s| s.values().cloned().collect::<Vec<_>>()));
    let total_bytes = move || files.with(|f| f.iter().map(|f| f.size_bytes).sum::<i64>());

    let start = move || {
        let gen = generation.get_value() + 1;
        generation.set_value(gen);
        phase.set(ZipPhase::Preparing);
        let ids: Vec<String> = files.get_untracked().into_iter().map(|f| f.id).collect();
        spawn_local(async move {
            let answer = download_my_files(ids).await;
            if generation.get_value() != gen {
                return;
            }
            phase.set(match answer {
                Ok(r) => {
                    let left_out = selection.with_untracked(|s| left_out_after(&r.skipped, s));
                    match r.outcome {
                        ZipOutcome::Ready {
                            file_name,
                            content_base64,
                            files,
                            bytes,
                        } => ZipPhase::Ready {
                            payload: DownloadPayload {
                                file_name,
                                mime_type: "application/zip".to_string(),
                                content_base64,
                            },
                            files,
                            bytes,
                            left_out,
                        },
                        ZipOutcome::Queued { .. } => ZipPhase::Queued,
                    }
                }
                Err(_) => ZipPhase::Failed,
            });
        });
    };

    // Each open decides: ask about a background zip, or start zipping.
    Effect::new(move |was_open: Option<bool>| {
        let is_open = open.get();
        if is_open && was_open != Some(true) {
            let big = limits.get_untracked().is_some_and(|l| {
                l.needs_background(
                    u64::try_from(files.with_untracked(Vec::len)).unwrap_or(u64::MAX),
                    files.with_untracked(|f| f.iter().map(|f| f.size_bytes).sum()),
                )
            });
            if big {
                phase.set(ZipPhase::AskBackground);
            } else {
                start();
            }
        } else if !is_open {
            generation.set_value(generation.get_value() + 1);
        }
        is_open
    });

    let title = move || format!("Download {}", files_label(files.with(Vec::len)));
    let save = Callback::new(move |_| {
        if let ZipPhase::Ready { payload, .. } = phase.get_untracked() {
            if save_download(&payload).is_ok() {
                open.set(false);
            } else {
                phase.set(ZipPhase::Failed);
            }
        }
    });

    let body = move || {
        match phase.get() {
        ZipPhase::AskBackground => view! {
            <div data-testid="meson-zip-background">
                <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                    <Body1>{format!(
                        "{}, {}. A zip this size takes a few minutes to build.",
                        files_label(files.with(Vec::len)),
                        size_label(total_bytes())
                    )}</Body1>
                    <Caption1>"You'll get a notification with the link when it's ready. The link works for 24 hours."</Caption1>
                </Flex>
            </div>
        }
        .into_any(),
        ZipPhase::Preparing => view! {
            <div data-testid="meson-zip-preparing">
                <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                    <Spinner label=format!(
                        "Zipping {} ({})…",
                        files_label(files.with(Vec::len)),
                        size_label(total_bytes())
                    ) />
                    {files.with(|f| left_out_before(f)).map(|note| view! { <Caption1>{note}</Caption1> })}
                </Flex>
            </div>
        }
        .into_any(),
        ZipPhase::Ready {
            payload,
            files: n,
            bytes,
            left_out,
        } => view! {
            <div data-testid="meson-zip-ready">
                <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                    <Body1>{format!(
                        "{} is ready: {}, {}.",
                        payload.file_name,
                        files_label(usize::try_from(n).unwrap_or(usize::MAX)),
                        size_label(bytes)
                    )}</Body1>
                    {left_out
                        .into_iter()
                        .map(|line| view! { <span data-testid="meson-zip-left-out"><Caption1>{line}</Caption1></span> })
                        .collect_view()}
                </Flex>
            </div>
        }
        .into_any(),
        ZipPhase::Queued => view! {
            <div data-testid="meson-zip-queued">
                <MessageBar intent=MessageBarIntent::Success layout=MessageBarLayout::Multiline>
                    <MessageBarTitle>"Building your zip"</MessageBarTitle>
                    <MessageBarBody>"You'll get a notification with the link when it's ready. The link works for 24 hours."</MessageBarBody>
                </MessageBar>
            </div>
        }
        .into_any(),
        ZipPhase::Failed => view! {
            <div data-testid="meson-zip-failed">
                <MessageBar intent=MessageBarIntent::Error layout=MessageBarLayout::Multiline>
                    <MessageBarTitle>"Couldn't make the zip"</MessageBarTitle>
                    <MessageBarBody>"Meson didn't finish the zip. Nothing was changed. Try again."</MessageBarBody>
                </MessageBar>
            </div>
        }
        .into_any(),
    }
    };

    let close_label = move || match phase.get() {
        ZipPhase::AskBackground | ZipPhase::Preparing => "Cancel",
        _ => "Close",
    };

    view! {
        <Dialog open=open>
            <DialogSurface>
                <DialogBody>
                    <DialogTitle>{title}</DialogTitle>
                    <DialogContent>
                        <div data-testid="meson-download-dialog">{body}</div>
                    </DialogContent>
                    <DialogActions>
                        <Button
                            appearance=ButtonAppearance::Secondary
                            attr:data-testid="meson-zip-close"
                            on_click=Callback::new(move |_| open.set(false))
                        >
                            {close_label}
                        </Button>
                        <Show when=move || phase.with(|p| matches!(p, ZipPhase::AskBackground))>
                            <Button
                                appearance=ButtonAppearance::Primary
                                attr:data-testid="meson-zip-build"
                                on_click=Callback::new(move |_| start())
                            >
                                "Build the zip"
                            </Button>
                        </Show>
                        <Show when=move || phase.with(|p| matches!(p, ZipPhase::Ready { .. }))>
                            <Button
                                appearance=ButtonAppearance::Primary
                                icon=icondata::AiDownloadOutlined
                                attr:data-testid="meson-zip-save"
                                on_click=save
                            >
                                "Download zip"
                            </Button>
                        </Show>
                    </DialogActions>
                </DialogBody>
            </DialogSurface>
        </Dialog>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: &str, scan: ScanState) -> SelectedFile {
        SelectedFile {
            id: id.into(),
            file_name: format!("{id}.png"),
            app_name: "Finance".into(),
            size_bytes: 10,
            scan,
        }
    }

    #[test]
    fn selection_survives_other_pages() {
        let page1 = vec![file("a", ScanState::Clean), file("b", ScanState::Clean)];
        let page2 = vec![
            file("c", ScanState::Clean),
            file("d", ScanState::Quarantined),
        ];
        let mut sel = Selection::new();
        merge_page(&mut sel, &page1, &HashSet::from(["a".to_string()]));
        merge_page(
            &mut sel,
            &page2,
            &HashSet::from(["c".to_string(), "d".to_string()]),
        );
        assert_eq!(sel.keys().cloned().collect::<Vec<_>>(), vec!["a", "c", "d"]);
        // Back on page 1 the table shows only page 1's checks.
        assert_eq!(
            page_selection(&sel, &page1),
            HashSet::from(["a".to_string()])
        );
        // Unchecking on page 2 leaves page 1 alone.
        merge_page(&mut sel, &page2, &HashSet::from(["c".to_string()]));
        assert_eq!(sel.keys().cloned().collect::<Vec<_>>(), vec!["a", "c"]);
    }

    #[test]
    fn notes_say_whats_left_out() {
        assert_eq!(left_out_before(&[file("a", ScanState::Clean)]), None);
        assert_eq!(
            left_out_before(&[
                file("a", ScanState::Clean),
                file("statement", ScanState::Quarantined)
            ]),
            Some("statement.png is quarantined, so it isn't included.".into())
        );
        assert_eq!(
            left_out_before(&[
                file("a", ScanState::Scanning),
                file("b", ScanState::Quarantined)
            ]),
            Some("2 files are quarantined or still being scanned, so they aren't included.".into())
        );

        let sel: Selection = [
            file("q", ScanState::Quarantined),
            file("s", ScanState::Scanning),
        ]
        .into_iter()
        .map(|f| (f.id.clone(), f))
        .collect();
        let lines = left_out_after(
            &[
                SkippedFile {
                    id: "q".into(),
                    why: SkipWhy::Quarantined,
                },
                SkippedFile {
                    id: "s".into(),
                    why: SkipWhy::Scanning,
                },
            ],
            &sel,
        );
        assert_eq!(
            lines,
            vec![
                "1 quarantined file was left out: q.png.".to_string(),
                "1 file was left out because it's still being scanned: s.png.".to_string(),
            ]
        );
    }

    #[test]
    fn long_name_lists_stop_at_five() {
        let list: Vec<String> = (1..=7).map(|i| format!("f{i}")).collect();
        assert_eq!(names(&list), "f1, f2, f3, f4, f5 and 2 more");
        assert_eq!(files_label(1), "1 file");
        assert_eq!(files_label(2_671), "2,671 files");
    }
}
