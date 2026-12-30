//! Confirm-and-delete dialog for one or more of the viewer's files.
//!
//! Says what the app that stored each file loses, how much space it frees and
//! that it can't be undone, adds a note for files the virus scan flagged, and
//! shows the app's reason when it refuses. The file page uses it for one file;
//! bulk actions pass several, which delete in batches with a progress bar the
//! person can close while the rest keep deleting.

use leptos::prelude::*;
use leptos::task::spawn_local;
use uf_product::components::{Body1, Caption1, SpacingSize};
use uf_product::primitives::{
    Button, ButtonAppearance, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface,
    DialogTitle, Flex, MessageBar, MessageBarBody, MessageBarIntent, MessageBarLayout,
    MessageBarTitle, ProgressBar, Table, TableBody, TableCell, TableHeader, TableHeaderCell,
    TableRow,
};

use crate::format::size_label;
use crate::pages::storage::format::format_count;
use crate::server::{delete_my_files, BulkDeleteOutcome};

/// Files per [`delete_my_files`] call, so the progress bar moves.
const DELETE_BATCH: usize = 25;

/// Files the confirm step lists by name.
const LISTED_FILES: usize = 5;

/// One file to delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteTarget {
    /// Full `table:id`.
    pub id: String,
    /// Name shown in the dialog.
    pub file_name: String,
    /// App that stored it ("Receipt scanner").
    pub app_name: String,
    /// Size freed.
    pub size_bytes: i64,
    /// The virus scan flagged it.
    pub quarantined: bool,
}

/// How one file came out.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FileResult {
    file: DeleteTarget,
    outcome: BulkDeleteOutcome,
}

/// Where the dialog is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    /// Asking.
    Confirm,
    /// `done` of `total` files answered so far.
    Deleting { done: usize, total: usize },
    /// Something was kept or failed; one row per file.
    Results(Vec<FileResult>),
}

/// "2 deleted, 1 kept" (and "1 not deleted" when Meson failed some).
fn summary(results: &[FileResult]) -> String {
    let count =
        |want: fn(&BulkDeleteOutcome) -> bool| results.iter().filter(|r| want(&r.outcome)).count();
    let deleted = count(|o| matches!(o, BulkDeleteOutcome::Deleted));
    let kept = count(|o| matches!(o, BulkDeleteOutcome::Refused { .. }));
    let failed = count(|o| matches!(o, BulkDeleteOutcome::Failed));
    let n = |n: usize| format_count(i64::try_from(n).unwrap_or(i64::MAX));
    let mut parts = vec![format!("{} deleted", n(deleted))];
    if kept > 0 {
        parts.push(format!("{} kept", n(kept)));
    }
    if failed > 0 {
        parts.push(format!("{} not deleted", n(failed)));
    }
    parts.join(", ")
}

/// "Deleted", "Kept by Finance" or "Not deleted".
fn outcome_label(result: &FileResult) -> String {
    match &result.outcome {
        BulkDeleteOutcome::Deleted => "Deleted".to_string(),
        BulkDeleteOutcome::Refused { .. } => format!("Kept by {}", result.file.app_name),
        BulkDeleteOutcome::Failed => "Not deleted".to_string(),
    }
}

/// The dialog. `open` is owned by the caller; `on_deleted` runs once every
/// file is gone (the dialog closes itself first). `on_settled` runs when a
/// delete finishes, with the ids that are gone, whatever else happened.
#[component]
pub fn DeleteDialog(
    /// Open state.
    open: RwSignal<bool>,
    /// Files to delete.
    #[prop(into)]
    files: Signal<Vec<DeleteTarget>>,
    /// Called after every file was deleted.
    on_deleted: Callback<()>,
    /// Called when a delete finishes, with the ids that were deleted.
    #[prop(optional)]
    on_settled: Option<Callback<Vec<String>>>,
) -> impl IntoView {
    let phase = RwSignal::new(Phase::Confirm);
    // Set when the dialog reopens itself to show what a closed delete left.
    let reopened = StoredValue::new(false);

    // A fresh open starts at the question, unless a delete is still running
    // or the dialog reopened itself with results.
    Effect::new(move |_| {
        if open.get() {
            let keep = reopened.get_value()
                || phase.with_untracked(|p| matches!(p, Phase::Deleting { .. }));
            reopened.set_value(false);
            if !keep {
                phase.set(Phase::Confirm);
            }
        }
    });

    let title = move || {
        let files = files.get();
        match files.as_slice() {
            [one] => format!("Delete {}?", one.file_name),
            many => format!("Delete {} files?", many.len()),
        }
    };
    let confirm_label = move || {
        let files = files.get();
        match files.as_slice() {
            [one] => format!("Delete {}", one.file_name),
            many => format!("Delete {} files", many.len()),
        }
    };
    let body = move || {
        let files = files.get();
        let freed: i64 = files.iter().map(|f| f.size_bytes).sum();
        let mut apps: Vec<&str> = files.iter().map(|f| f.app_name.as_str()).collect();
        apps.sort_unstable();
        apps.dedup();
        let loses = match (files.as_slice(), apps.as_slice()) {
            ([one], _) => format!("{} will no longer have this file.", one.app_name),
            (_, [app]) => format!("{app} will no longer have them."),
            _ => format!("{} will no longer have them.", apps.join(", ")),
        };
        format!(
            "{loses} This frees {} and can't be undone.",
            size_label(freed)
        )
    };
    let any_quarantined = move || files.with(|f| f.iter().any(|f| f.quarantined));
    let several = move || files.with(|f| f.len() > 1);
    let confirming = move || phase.with(|p| matches!(p, Phase::Confirm));
    let deleting = move || phase.with(|p| matches!(p, Phase::Deleting { .. }));
    let results = move || match phase.get() {
        Phase::Results(r) => r,
        _ => Vec::new(),
    };
    let refusals = move || {
        results()
            .into_iter()
            .filter_map(|r| match r.outcome {
                BulkDeleteOutcome::Refused { reason } => Some((r.file, reason)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let failed = move || {
        results()
            .iter()
            .filter(|r| r.outcome == BulkDeleteOutcome::Failed)
            .count()
    };

    let confirm = Callback::new(move |_| {
        if !phase.with_untracked(|p| matches!(p, Phase::Confirm)) {
            return;
        }
        let targets = files.get_untracked();
        let total = targets.len();
        phase.set(Phase::Deleting { done: 0, total });
        spawn_local(async move {
            let mut out = Vec::with_capacity(total);
            for batch in targets.chunks(DELETE_BATCH) {
                let ids = batch.iter().map(|t| t.id.clone()).collect();
                match delete_my_files(ids).await {
                    Ok(answers) => {
                        for t in batch {
                            let outcome = answers
                                .iter()
                                .find(|a| a.id == t.id)
                                .map_or(BulkDeleteOutcome::Failed, |a| a.outcome.clone());
                            out.push(FileResult {
                                file: t.clone(),
                                outcome,
                            });
                        }
                    }
                    Err(_) => out.extend(batch.iter().map(|t| FileResult {
                        file: t.clone(),
                        outcome: BulkDeleteOutcome::Failed,
                    })),
                }
                phase.set(Phase::Deleting {
                    done: out.len(),
                    total,
                });
            }
            let gone: Vec<String> = out
                .iter()
                .filter(|r| r.outcome == BulkDeleteOutcome::Deleted)
                .map(|r| r.file.id.clone())
                .collect();
            let all_gone = gone.len() == total;
            if let Some(settled) = on_settled {
                settled.run(gone);
            }
            if all_gone {
                phase.set(Phase::Confirm);
                open.set(false);
                on_deleted.run(());
            } else {
                phase.set(Phase::Results(out));
                if !open.get_untracked() {
                    reopened.set_value(true);
                    open.set(true);
                }
            }
        });
    });

    let progress = move || match phase.get() {
        Phase::Deleting { done, total } => (done, total),
        _ => (0, 0),
    };

    view! {
        <Dialog open=open>
            <DialogSurface>
                <DialogBody>
                    <DialogTitle>{title}</DialogTitle>
                    <DialogContent>
                        <div data-testid="meson-delete-dialog">
                            <Flex vertical=true gap=SpacingSize::Size160.flex_gap()>
                                <Show when=confirming>
                                    <Body1>{body}</Body1>
                                    <Show when=several>
                                        <div data-testid="meson-delete-files">
                                            <Table>
                                                <TableBody>
                                                    {move || files.get().into_iter().take(LISTED_FILES).map(|f| view! {
                                                        <TableRow>
                                                            <TableCell>{f.file_name}</TableCell>
                                                            <TableCell>{f.app_name}</TableCell>
                                                            <TableCell>{size_label(f.size_bytes)}</TableCell>
                                                        </TableRow>
                                                    }).collect_view()}
                                                </TableBody>
                                            </Table>
                                        </div>
                                        {move || {
                                            let more = files.with(Vec::len).saturating_sub(LISTED_FILES);
                                            (more > 0).then(|| view! { <Caption1>{format!("and {more} more")}</Caption1> })
                                        }}
                                    </Show>
                                    <Show when=any_quarantined>
                                        <Caption1>
                                            {move || if several() {
                                                "The virus scan flagged some of these files. Deleting them removes the locked copies from storage."
                                            } else {
                                                "The virus scan flagged this file. Deleting it removes the locked copy from storage."
                                            }}
                                        </Caption1>
                                    </Show>
                                </Show>
                                <Show when=deleting>
                                    <div data-testid="meson-delete-progress">
                                        <Flex vertical=true gap=SpacingSize::Size80.flex_gap()>
                                            <Body1>{move || {
                                                let (done, total) = progress();
                                                format!("Deleting {done} of {total}…")
                                            }}</Body1>
                                            <ProgressBar
                                                value=Signal::derive(move || {
                                                    let (done, _) = progress();
                                                    f64::from(u32::try_from(done).unwrap_or(u32::MAX))
                                                })
                                                max=Signal::derive(move || {
                                                    let (_, total) = progress();
                                                    f64::from(u32::try_from(total.max(1)).unwrap_or(u32::MAX))
                                                })
                                            />
                                            <Caption1>
                                                "You can close this. The files keep deleting, and My Files updates when they're gone."
                                            </Caption1>
                                        </Flex>
                                    </div>
                                </Show>
                                <Show when=move || several() && !results().is_empty()>
                                    <div data-testid="meson-delete-summary"><Body1>{move || summary(&results())}</Body1></div>
                                </Show>
                                <For
                                    each=refusals
                                    key=|(f, _)| f.id.clone()
                                    let:refusal
                                >
                                    <div data-testid="meson-delete-refused">
                                        <MessageBar intent=MessageBarIntent::Warning layout=MessageBarLayout::Multiline>
                                            <MessageBarTitle>{format!("{} kept {}", refusal.0.app_name, refusal.0.file_name)}</MessageBarTitle>
                                            <MessageBarBody>
                                                {if several() {
                                                    refusal.1.clone()
                                                } else {
                                                    format!("{} Nothing was deleted.", refusal.1)
                                                }}
                                            </MessageBarBody>
                                        </MessageBar>
                                    </div>
                                </For>
                                <Show when=move || { failed() > 0 }>
                                    <div data-testid="meson-delete-failed">
                                        <MessageBar intent=MessageBarIntent::Error layout=MessageBarLayout::Multiline>
                                            <MessageBarTitle>"Couldn't delete"</MessageBarTitle>
                                            <MessageBarBody>
                                                {move || if several() {
                                                    "Meson didn't finish deleting some files, so they may still be there. Try again."
                                                } else {
                                                    "Meson didn't finish the delete, so the file is still there. Try again."
                                                }}
                                            </MessageBarBody>
                                        </MessageBar>
                                    </div>
                                </Show>
                                <Show when=move || several() && !results().is_empty()>
                                    <div data-testid="meson-delete-results">
                                        <Table>
                                            <TableHeader>
                                                <TableRow>
                                                    <TableHeaderCell>"File"</TableHeaderCell>
                                                    <TableHeaderCell>"Result"</TableHeaderCell>
                                                </TableRow>
                                            </TableHeader>
                                            <TableBody>
                                                {move || results().into_iter().map(|r| {
                                                    let label = outcome_label(&r);
                                                    view! {
                                                        <TableRow>
                                                            <TableCell>{r.file.file_name.clone()}</TableCell>
                                                            <TableCell>{label}</TableCell>
                                                        </TableRow>
                                                    }
                                                }).collect_view()}
                                            </TableBody>
                                        </Table>
                                    </div>
                                </Show>
                            </Flex>
                        </div>
                    </DialogContent>
                    <DialogActions>
                        <Button
                            appearance=ButtonAppearance::Secondary
                            attr:data-testid="meson-delete-cancel"
                            on_click=Callback::new(move |_| open.set(false))
                        >
                            {move || match phase.get() {
                                Phase::Confirm => "Cancel",
                                Phase::Deleting { .. } => "Close",
                                Phase::Results(_) => if several() { "Done" } else { "Close" },
                            }}
                        </Button>
                        <Show when=confirming>
                            <Button
                                appearance=ButtonAppearance::Danger
                                attr:data-testid="meson-delete-confirm"
                                on_click=confirm
                            >
                                {confirm_label}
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

    fn result(name: &str, outcome: BulkDeleteOutcome) -> FileResult {
        FileResult {
            file: DeleteTarget {
                id: format!("t:{name}"),
                file_name: name.into(),
                app_name: "Finance".into(),
                size_bytes: 1,
                quarantined: false,
            },
            outcome,
        }
    }

    #[test]
    fn results_read_like_the_design() {
        let r = vec![
            result("receipt.png", BulkDeleteOutcome::Deleted),
            result("notes.txt", BulkDeleteOutcome::Deleted),
            result(
                "lease-2026.pdf",
                BulkDeleteOutcome::Refused {
                    reason: "It's attached to an open expense.".into(),
                },
            ),
        ];
        assert_eq!(summary(&r), "2 deleted, 1 kept");
        assert_eq!(outcome_label(&r[2]), "Kept by Finance");
        assert_eq!(outcome_label(&r[0]), "Deleted");
        let with_failure = vec![
            result("a", BulkDeleteOutcome::Deleted),
            result("b", BulkDeleteOutcome::Failed),
        ];
        assert_eq!(summary(&with_failure), "1 deleted, 1 not deleted");
    }
}
