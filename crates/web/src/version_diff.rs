// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05 difference view: what changed between the version of an online
//! document in use and the newer version found at its source, drawn from the
//! registrant's on-demand read of the two stored texts. The read is asked for
//! by the button only (never with the page's live reads) and its answer names
//! both versions, so a panel whose versions changed since is dropped for a
//! sentence instead of showing rows that no longer describe the page. Every
//! line is a text node of its own bidirectional isolate; nothing is rendered
//! as markup, and the retained adoption request is never touched.
use crate::controls::{ActionControl, ActionKind};
use crate::form::record_anchor;
use crate::git_material::short_commit;
use crate::i18n::{use_text, Msg};
use crate::online_material::OnlineMaterial;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::connector::{
    DiffComparisonWire, DiffRowWire, NewerOnlineVersionWire, OnlineVersionDiffWire,
};
use std::collections::HashMap;

/// What one material's panel holds, and which request it belongs to.
#[derive(Clone, PartialEq)]
pub(crate) struct DiffRead {
    pub(crate) attempt: u64,
    pub(crate) panel: DiffPanel,
}

#[derive(Clone, PartialEq)]
pub(crate) enum DiffPanel {
    Loading,
    Failed,
    Ready(OnlineVersionDiffWire),
    /// A comparison that stopped describing the listing and was discarded.
    Stale,
}

/// What the panel shows for the page's current listing.
#[derive(Debug, PartialEq)]
pub(crate) enum DiffView<'a> {
    Closed,
    Loading,
    Failed,
    Ready(&'a OnlineVersionDiffWire),
    /// The newer version or the version in use is not the one compared.
    Stale,
    /// The newer version is gone from the listing.
    NoNewer,
}

/// The panel for `read` against the listing: the newer version now listed
/// (`None` when none is) and the version in use. Rows are shown only while
/// the digest and the commit of the newer version and the version in use are
/// still what the answer names.
pub(crate) fn diff_view<'a>(
    read: Option<&'a DiffRead>,
    version: u64,
    listed_newer: Option<&NewerOnlineVersionWire>,
) -> DiffView<'a> {
    let Some(read) = read else {
        return DiffView::Closed;
    };
    let Some(listed) = listed_newer else {
        return DiffView::NoNewer;
    };
    match &read.panel {
        DiffPanel::Loading => DiffView::Loading,
        DiffPanel::Failed => DiffView::Failed,
        DiffPanel::Ready(answer) if describes(answer, version, listed) => DiffView::Ready(answer),
        DiffPanel::Ready(_) | DiffPanel::Stale => DiffView::Stale,
    }
}

fn describes(
    answer: &OnlineVersionDiffWire,
    version: u64,
    listed: &NewerOnlineVersionWire,
) -> bool {
    answer.latest.sha256 == listed.sha256
        && answer.reviewed.version == Some(version)
        && answer.latest.commit.as_ref().map(|commit| &commit.sha)
            == listed.commit.as_ref().map(|commit| &commit.sha)
}

/// Whether the panel holds an answer that no longer describes the listing.
pub(crate) fn needs_discard(
    reads: &HashMap<Uuid, DiffRead>,
    material_id: Uuid,
    version: u64,
    listed_newer: Option<&NewerOnlineVersionWire>,
) -> bool {
    matches!(
        reads.get(&material_id).map(|read| &read.panel),
        Some(DiffPanel::Ready(answer))
            if !listed_newer.is_some_and(|listed| describes(answer, version, listed))
    )
}

/// Drops a saved answer that no longer describes the listing, so it cannot
/// come back (when the listing returns to what it was) without another
/// comparison.
pub(crate) fn discard_stale(
    reads: &mut HashMap<Uuid, DiffRead>,
    material_id: Uuid,
    version: u64,
    listed_newer: Option<&NewerOnlineVersionWire>,
) {
    if needs_discard(reads, material_id, version, listed_newer) {
        if let Some(read) = reads.get_mut(&material_id) {
            read.panel = DiffPanel::Stale;
        }
    }
}

/// The next request id of the page. Ids come from one counter that outlives
/// the panels, so a panel closed and opened again never reuses an id an
/// earlier request still waits under.
pub(crate) fn next_attempt(counter: &mut u64) -> u64 {
    *counter += 1;
    *counter
}

/// Opens (or reopens) the panel as loading, waiting for request `attempt`.
pub(crate) fn begin_diff(reads: &mut HashMap<Uuid, DiffRead>, material_id: Uuid, attempt: u64) {
    reads.insert(
        material_id,
        DiffRead {
            attempt,
            panel: DiffPanel::Loading,
        },
    );
}

/// Lands the answer of request `attempt`; an answer for a panel that was
/// closed or asked again since is dropped. Returns whether it landed.
pub(crate) fn finish_diff(
    reads: &mut HashMap<Uuid, DiffRead>,
    material_id: Uuid,
    attempt: u64,
    answer: Option<OnlineVersionDiffWire>,
) -> bool {
    match reads.get_mut(&material_id) {
        Some(read) if read.attempt == attempt => {
            read.panel = match answer {
                Some(answer) => DiffPanel::Ready(answer),
                None => DiffPanel::Failed,
            };
            true
        }
        _ => false,
    }
}

fn heading_id(material_id: &Uuid) -> String {
    format!("{}-diff-heading", record_anchor("material", material_id))
}

pub(crate) fn compare_id(material_id: &Uuid) -> String {
    format!("{}-compare", record_anchor("material", material_id))
}

/// Moves the focus to the panel's heading when the panel opens.
pub(crate) fn focus_panel(material_id: &Uuid) {
    crate::section_scroll::focus_element_in_view_when_settled(&heading_id(material_id));
}

/// The button that asks for the comparison; asking again reads it again.
#[component]
pub(crate) fn CompareAction(material_id: Uuid) -> Element {
    let t = use_text();
    let Some(online) = try_use_context::<OnlineMaterial>() else {
        return rsx! {};
    };
    let loading = online.comparing(material_id);
    rsx! {
        ActionControl {
            id: compare_id(&material_id),
            label: t.get(Msg::DiffCompare).into_owned(),
            kind: ActionKind::Secondary,
            busy: loading,
            busy_label: t.get(Msg::DiffComparing).into_owned(),
            // A read only: the simple view keeps it.
            stays_in_simple: true,
            controls: format!("{}-diff", record_anchor("material", &material_id)),
            onclick: move |_| online.compare_versions(material_id),
        }
    }
}

/// The comparison panel of one material, drawn under its newer-version block
/// while the registrant keeps it open.
#[component]
pub(crate) fn VersionDiff(
    material_id: Uuid,
    /// The version in use.
    version: u64,
    /// Its marker text as the record shows it.
    in_use: String,
    /// The newer version the listing shows now.
    newer: Option<NewerOnlineVersionWire>,
) -> Element {
    let t = use_text();
    let Some(online) = try_use_context::<OnlineMaterial>() else {
        return rsx! {};
    };
    let anchor = record_anchor("material", &material_id);
    use_effect(use_reactive!(|version, newer| {
        let stale = needs_discard(&online.diffs.read(), material_id, version, newer.as_ref());
        if stale {
            let mut diffs = online.diffs;
            discard_stale(&mut diffs.write(), material_id, version, newer.as_ref());
        }
    }));
    let reads = online.diffs.read();
    let view = diff_view(reads.get(&material_id), version, newer.as_ref());
    if view == DiffView::Closed {
        return rsx! {};
    }
    let body = match (view, newer.as_ref()) {
        (DiffView::Loading, _) => rsx! {
            p { role: "status", "{t.get(Msg::DiffLoading)}" }
        },
        (DiffView::Failed, _) => rsx! {
            p { role: "status", "{t.get(Msg::DiffFailed)}" }
        },
        (DiffView::Stale, _) => rsx! {
            p { role: "status", "{t.get(Msg::DiffStale)}" }
        },
        (DiffView::Ready(answer), Some(newer)) => rsx! {
            DiffAnswer { answer: answer.clone(), version, in_use: in_use.clone(), latest: newer.revision.clone() }
        },
        _ => rsx! {
            p { role: "status", "{t.get(Msg::DiffNoNewer)}" }
        },
    };
    rsx! {
        section {
            id: "{anchor}-diff",
            role: "group",
            "aria-labelledby": "{anchor}-diff-heading",
            "data-component": "version-diff",
            class: "version-diff",
            h4 { id: "{anchor}-diff-heading", tabindex: "-1", class: "type-label focus-target", "{t.get(Msg::DiffHeading)}" }
            {body}
            ActionControl {
                id: "{anchor}-diff-close",
                label: t.get(Msg::DiffClose).into_owned(),
                kind: ActionKind::Secondary,
                stays_in_simple: true,
                onclick: move |_| online.close_diff(material_id),
            }
        }
    }
}

/// The two versions' headers, the summary and the rows (or the budget's
/// reason and no rows).
#[component]
fn DiffAnswer(
    answer: OnlineVersionDiffWire,
    version: u64,
    in_use: String,
    latest: String,
) -> Element {
    let t = use_text();
    // A Git document names its commits; a web document its markers.
    let (reviewed_header, latest_header) = match (&answer.reviewed.commit, &answer.latest.commit) {
        (Some(reviewed), Some(newer)) => (
            t.get(Msg::DiffReviewedHeader {
                version,
                marker: short_commit(&reviewed.sha),
            })
            .into_owned(),
            t.get(Msg::DiffLatestHeader {
                marker: short_commit(&newer.sha),
            })
            .into_owned(),
        ),
        _ => (
            t.get(Msg::DiffInUseHeader {
                version,
                marker: in_use,
            })
            .into_owned(),
            t.get(Msg::DiffLatestHeader { marker: latest }).into_owned(),
        ),
    };
    match answer.comparison {
        DiffComparisonWire::TooLong { max_lines } => rsx! {
            p { "{reviewed_header}" }
            p { "{latest_header}" }
            p { role: "status", {t.get(Msg::DiffTooLong { max: max_lines }).into_owned()} }
        },
        DiffComparisonWire::TooDifferent { max_changed_lines } => rsx! {
            p { "{reviewed_header}" }
            p { "{latest_header}" }
            p { role: "status", {t.get(Msg::DiffTooDifferent { max: max_changed_lines }).into_owned()} }
        },
        DiffComparisonWire::Lines {
            added,
            removed,
            changed,
            rows,
        } => rsx! {
            p { {t.get(Msg::DiffSummary { added, removed, changed }).into_owned()} }
            table { class: "version-diff__table", "aria-label": t.get(Msg::DiffLabel).into_owned(),
                thead {
                    tr {
                        th { scope: "col", class: "version-diff__mark",
                            span { class: "visually-hidden", "{t.get(Msg::DiffChangeHeader)}" }
                        }
                        th { scope: "col", "{reviewed_header}" }
                        th { scope: "col", "{latest_header}" }
                    }
                }
                tbody {
                    for (index, row) in rows.into_iter().enumerate() {
                        DiffRowView { key: "{index}", row }
                    }
                }
            }
        },
    }
}

/// One line of a version: its number and its text as written, isolated from
/// the lines around it.
#[component]
fn DiffLine(number: u32, text: String) -> Element {
    let t = use_text();
    rsx! {
        div { class: "version-diff__line",
            span { class: "version-diff__number", "{number}" }
            span { class: "version-diff__text", dir: "auto",
                if text.is_empty() {
                    span { class: "visually-hidden", "{t.get(Msg::DiffEmptyLine)}" }
                } else {
                    "{text}"
                }
            }
        }
    }
}

/// One row: its state as a word first (the symbol and colour come from the
/// stylesheet), then each side's line or nothing.
#[component]
fn DiffRowView(row: DiffRowWire) -> Element {
    let t = use_text();
    match row {
        DiffRowWire::Skipped { count } => rsx! {
            tr {
                td { colspan: "3", class: "version-diff__skipped", {t.get(Msg::DiffSkipped { count }).into_owned()} }
            }
        },
        DiffRowWire::Same { left, right, text } => rsx! {
            tr { class: "version-diff__row--same",
                td { class: "version-diff__mark", span { class: "visually-hidden", "{t.get(Msg::DiffRowSame)}" } }
                td { DiffLine { number: left, text: text.clone() } }
                td { DiffLine { number: right, text } }
            }
        },
        DiffRowWire::Changed {
            left,
            left_text,
            right,
            right_text,
        } => rsx! {
            tr { class: "version-diff__row--changed",
                td { class: "version-diff__mark", span { class: "visually-hidden", "{t.get(Msg::DiffRowChanged)}" } }
                td { DiffLine { number: left, text: left_text } }
                td { DiffLine { number: right, text: right_text } }
            }
        },
        DiffRowWire::Removed { left, text } => rsx! {
            tr { class: "version-diff__row--removed",
                td { class: "version-diff__mark", span { class: "visually-hidden", "{t.get(Msg::DiffRowRemoved)}" } }
                td { DiffLine { number: left, text } }
                td {}
            }
        },
        DiffRowWire::Added { right, text } => rsx! {
            tr { class: "version-diff__row--added",
                td { class: "version-diff__mark", span { class: "visually-hidden", "{t.get(Msg::DiffRowAdded)}" } }
                td {}
                td { DiffLine { number: right, text } }
            }
        },
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use ideapot_wire::connector::{DiffSideWire, GitCommitWire};
    use ideapot_wire::UiLocale;

    const MATERIAL: u128 = 7;
    const NEWER_SHA: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const OLD_SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const REVIEWED_COMMIT: &str = "1111111111111111111111111111111111111111";
    const LATEST_COMMIT: &str = "2222222222222222222222222222222222222222";
    const MARKUP: &str = "<b>raw</b> & <script>alert(1)</script> \u{202E}evil\u{2066}";

    fn id() -> Uuid {
        Uuid::from_u128(MATERIAL)
    }

    fn side(version: Option<u64>, sha: &str, commit: Option<&str>) -> DiffSideWire {
        DiffSideWire {
            version,
            sha256: sha.into(),
            lines: 3,
            commit: commit.map(|sha| GitCommitWire {
                sha: sha.into(),
                committed_at_micros: 1_700_000_000_000_000,
            }),
        }
    }

    fn answer(comparison: DiffComparisonWire, git: bool) -> OnlineVersionDiffWire {
        OnlineVersionDiffWire {
            reviewed: side(Some(1), OLD_SHA, git.then_some(REVIEWED_COMMIT)),
            latest: side(None, NEWER_SHA, git.then_some(LATEST_COMMIT)),
            comparison,
        }
    }

    fn lines() -> DiffComparisonWire {
        DiffComparisonWire::Lines {
            added: 1,
            removed: 0,
            changed: 1,
            rows: vec![
                DiffRowWire::Skipped { count: 4 },
                DiffRowWire::Same {
                    left: 5,
                    right: 5,
                    text: "kept".into(),
                },
                DiffRowWire::Changed {
                    left: 6,
                    left_text: "before".into(),
                    right: 6,
                    right_text: "after".into(),
                },
                DiffRowWire::Removed {
                    left: 7,
                    text: MARKUP.into(),
                },
                DiffRowWire::Added {
                    right: 7,
                    text: String::new(),
                },
                DiffRowWire::Skipped { count: 1 },
            ],
        }
    }

    fn newer(sha: &str) -> NewerOnlineVersionWire {
        NewerOnlineVersionWire {
            observed_at_micros: 1_700_000_000_000_000,
            version_kind: "ETag".into(),
            version: 1,
            revision: "v2-tag".into(),
            sha256: sha.into(),
            commit: None,
        }
    }

    fn ready(answer: OnlineVersionDiffWire) -> DiffRead {
        DiffRead {
            attempt: 1,
            panel: DiffPanel::Ready(answer),
        }
    }

    #[derive(Clone, PartialEq)]
    struct Shown {
        locale: UiLocale,
        read: Option<DiffRead>,
        newer: Option<NewerOnlineVersionWire>,
        version: u64,
    }

    #[component]
    fn Harness(shown: Shown) -> Element {
        use_context_provider(|| shown.locale);
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let data = fixtures::topic_data(vec![]);
        let frame = crate::test_support::provide_frame(&data);
        let online =
            crate::online_material::use_online_material(data.topic_id, 0, frame.workbench_revision);
        let read = shown.read.clone();
        use_hook(move || {
            if let Some(read) = read {
                let mut diffs = online.diffs;
                diffs.write().insert(id(), read);
            }
        });
        rsx! {
            CompareAction { material_id: id() }
            VersionDiff {
                material_id: id(),
                version: shown.version,
                in_use: "v1-tag".to_owned(),
                newer: shown.newer.clone(),
            }
        }
    }

    fn render_in(shown: Shown) -> String {
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn render(read: Option<DiffRead>, newer_sha: Option<&str>) -> String {
        render_in(Shown {
            locale: UiLocale::En,
            read,
            newer: newer_sha.map(newer),
            version: 1,
        })
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let mut from = 0;
        for text in texts {
            let at = html[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
            from += at + text.len();
        }
    }

    fn listed(sha: &str) -> NewerOnlineVersionWire {
        newer(sha)
    }

    fn listed_at(sha: &str, commit: &str) -> NewerOnlineVersionWire {
        NewerOnlineVersionWire {
            commit: Some(GitCommitWire {
                sha: commit.into(),
                committed_at_micros: 1_700_000_000_000_000,
            }),
            ..newer(sha)
        }
    }

    #[test]
    fn the_panel_follows_the_listing_and_rows_stay_only_while_both_versions_are_the_ones_compared()
    {
        let read = ready(answer(lines(), false));
        let current = listed(NEWER_SHA);
        assert_eq!(diff_view(None, 1, Some(&current)), DiffView::Closed);
        assert_eq!(diff_view(None, 1, None), DiffView::Closed);
        assert!(matches!(
            diff_view(Some(&read), 1, Some(&current)),
            DiffView::Ready(_)
        ));
        // Another newer version was observed, or the version in use moved.
        assert_eq!(
            diff_view(Some(&read), 1, Some(&listed(OLD_SHA))),
            DiffView::Stale
        );
        assert_eq!(diff_view(Some(&read), 2, Some(&current)), DiffView::Stale);
        // The newer version is gone: whatever the panel held, there is nothing
        // to compare.
        let loading = DiffRead {
            attempt: 1,
            panel: DiffPanel::Loading,
        };
        let failed = DiffRead {
            attempt: 1,
            panel: DiffPanel::Failed,
        };
        for held in [&read, &loading, &failed] {
            assert_eq!(diff_view(Some(held), 1, None), DiffView::NoNewer);
        }
        assert_eq!(
            diff_view(Some(&loading), 1, Some(&current)),
            DiffView::Loading
        );
        assert_eq!(
            diff_view(Some(&failed), 1, Some(&current)),
            DiffView::Failed
        );
    }

    #[test]
    fn a_newer_commit_with_the_same_text_drops_the_comparison_and_it_does_not_come_back() {
        let mut reads = HashMap::new();
        reads.insert(id(), ready(answer(lines(), true)));
        let same = listed_at(NEWER_SHA, LATEST_COMMIT);
        assert!(matches!(
            diff_view(reads.get(&id()), 1, Some(&same)),
            DiffView::Ready(_)
        ));
        // Same digest, another commit (a rewritten branch tip).
        let moved = listed_at(NEWER_SHA, REVIEWED_COMMIT);
        assert_eq!(
            diff_view(reads.get(&id()), 1, Some(&moved)),
            DiffView::Stale
        );
        assert!(needs_discard(&reads, id(), 1, Some(&moved)));
        discard_stale(&mut reads, id(), 1, Some(&moved));
        // The listing returns to what was compared: no rows without asking again.
        assert_eq!(diff_view(reads.get(&id()), 1, Some(&same)), DiffView::Stale);
        assert!(!needs_discard(&reads, id(), 1, Some(&same)));
        // The newer version vanishing discards too.
        reads.insert(id(), ready(answer(lines(), true)));
        discard_stale(&mut reads, id(), 1, None);
        assert_eq!(diff_view(reads.get(&id()), 1, Some(&same)), DiffView::Stale);
        // A current answer, and a panel still loading, are left alone.
        reads.insert(id(), ready(answer(lines(), true)));
        discard_stale(&mut reads, id(), 1, Some(&same));
        assert!(matches!(
            diff_view(reads.get(&id()), 1, Some(&same)),
            DiffView::Ready(_)
        ));
        begin_diff(&mut reads, id(), 9);
        discard_stale(&mut reads, id(), 1, Some(&moved));
        assert!(reads[&id()].panel == DiffPanel::Loading);
    }

    #[test]
    fn an_answer_lands_only_for_the_request_the_panel_still_waits_for() {
        let mut reads = HashMap::new();
        let mut counter = 0;
        let first = next_attempt(&mut counter);
        begin_diff(&mut reads, id(), first);
        let second = next_attempt(&mut counter);
        begin_diff(&mut reads, id(), second);
        assert_ne!(first, second);
        // The first request was asked again: its late answer is dropped.
        assert!(!finish_diff(
            &mut reads,
            id(),
            first,
            Some(answer(lines(), false))
        ));
        assert!(reads[&id()].panel == DiffPanel::Loading);
        assert!(finish_diff(&mut reads, id(), second, None));
        assert!(reads[&id()].panel == DiffPanel::Failed);
        // Asking again after a failure is a new request and shows loading.
        let third = next_attempt(&mut counter);
        begin_diff(&mut reads, id(), third);
        assert!(reads[&id()].panel == DiffPanel::Loading);
        // A panel that was closed gets no answer.
        reads.remove(&id());
        assert!(!finish_diff(
            &mut reads,
            id(),
            third,
            Some(answer(lines(), false))
        ));
        assert!(reads.is_empty());
    }

    #[test]
    fn a_reopened_panel_never_takes_the_answer_of_its_earlier_opening() {
        let mut reads = HashMap::new();
        let mut counter = 0;
        let first = next_attempt(&mut counter);
        begin_diff(&mut reads, id(), first);
        // Closed while loading, then opened again.
        reads.remove(&id());
        let second = next_attempt(&mut counter);
        begin_diff(&mut reads, id(), second);
        assert_ne!(first, second);
        // The second opening answers first, then the first one fails late.
        assert!(finish_diff(
            &mut reads,
            id(),
            second,
            Some(answer(lines(), false))
        ));
        assert!(!finish_diff(&mut reads, id(), first, None));
        assert!(matches!(reads[&id()].panel, DiffPanel::Ready(_)));
        // Out of order the other way: the late first answer cannot land either.
        reads.remove(&id());
        let third = next_attempt(&mut counter);
        begin_diff(&mut reads, id(), third);
        assert!(!finish_diff(
            &mut reads,
            id(),
            first,
            Some(answer(lines(), false))
        ));
        assert!(reads[&id()].panel == DiffPanel::Loading);
    }

    #[test]
    fn a_closed_panel_draws_nothing_and_the_button_names_the_read() {
        let html = render(None, Some(NEWER_SHA));
        assert!(!html.contains("data-component=\"version-diff\""), "{html}");
        assert!(html.contains(">Compare with the newer version<"), "{html}");
        assert!(
            html.contains(&format!(
                "aria-controls=\"{}-diff\"",
                record_anchor("material", &id())
            )),
            "{html}"
        );
        // A read in flight is a busy button, not a second request.
        let loading = DiffRead {
            attempt: 1,
            panel: DiffPanel::Loading,
        };
        let html = render(Some(loading), Some(NEWER_SHA));
        assert!(html.contains("aria-busy=\"true\""), "{html}");
        assert!(html.contains(">Comparing…<"), "{html}");
        assert!(html.contains("Loading the comparison…"), "{html}");
    }

    #[test]
    fn rows_are_text_with_the_state_named_the_numbers_and_each_line_isolated() {
        let html = render(Some(ready(answer(lines(), false))), Some(NEWER_SHA));
        assert_in_order(
            &html,
            &[
                "data-component=\"version-diff\"",
                "Comparison with the newer version",
                "1 added · 0 removed · 1 changed",
                "aria-label=\"Reviewed and latest versions side by side\"",
                "Change",
                "Version in use · v1 · v1-tag",
                "Latest at the source · v2-tag",
                "4 unchanged lines",
                ">unchanged<",
                ">kept<",
                ">changed<",
                ">before<",
                ">after<",
                ">removed<",
                ">added<",
                "(empty line)",
                "1 unchanged line<",
            ],
        );
        // Two real column headers, and the row state is a word, not a colour.
        assert_eq!(html.matches("scope=\"col\"").count(), 3, "{html}");
        for kind in ["same", "changed", "removed", "added"] {
            assert!(
                html.contains(&format!("version-diff__row--{kind}")),
                "{kind}: {html}"
            );
        }
        // The text is a text node whatever it looks like, and each line is its
        // own isolate.
        assert!(
            html.contains(
                "&#60;b&#62;raw&#60;/b&#62; &#38; &#60;script&#62;alert(1)&#60;/script&#62;"
            ),
            "{html}"
        );
        for raw in ["<b>", "<script", "</script>"] {
            assert!(!html.contains(raw), "{raw}: {html}");
        }
        assert!(html.contains("\u{202E}evil\u{2066}"), "{html}");
        assert_eq!(
            html.matches("class=\"version-diff__text\" dir=\"auto\"")
                .count(),
            6,
            "{html}"
        );
        // Line numbers, each side's own.
        assert_in_order(
            &html,
            &[
                "version-diff__number\">5<",
                "version-diff__number\">5<",
                "version-diff__number\">6<",
                "version-diff__number\">6<",
                "version-diff__number\">7<",
                "version-diff__number\">7<",
            ],
        );
        assert!(html.contains(">Close the comparison<"), "{html}");
    }

    #[test]
    fn a_git_comparison_names_its_commits_and_the_budget_reasons_give_no_rows() {
        let git_newer = listed_at(NEWER_SHA, LATEST_COMMIT);
        let render_git = |read: DiffRead| {
            render_in(Shown {
                locale: UiLocale::En,
                read: Some(read),
                newer: Some(git_newer.clone()),
                version: 1,
            })
        };
        let html = render_git(ready(answer(lines(), true)));
        assert_in_order(
            &html,
            &[
                "Reviewed version · v1 · 111111111111<",
                "Latest at the source · 222222222222<",
            ],
        );
        assert!(!html.contains("Version in use"), "{html}");
        let long = render_git(ready(answer(
            DiffComparisonWire::TooLong { max_lines: 5000 },
            true,
        )));
        assert!(
            long.contains("These versions are too long to compare line by line (5000 lines each at most). Use Show the newer version to read it in full."),
            "{long}"
        );
        let different = render_git(ready(answer(
            DiffComparisonWire::TooDifferent {
                max_changed_lines: 1000,
            },
            true,
        )));
        assert!(
            different.contains("These versions differ in more than 1000 lines, too many to compare line by line. Use Show the newer version to read it in full."),
            "{different}"
        );
        // Another pending commit with the same text is not the one compared.
        let moved = render_in(Shown {
            locale: UiLocale::En,
            read: Some(ready(answer(lines(), true))),
            newer: Some(listed_at(NEWER_SHA, REVIEWED_COMMIT)),
            version: 1,
        });
        assert!(
            moved.contains("A newer version was found since this comparison"),
            "{moved}"
        );
        assert!(!moved.contains("<table"), "{moved}");
        for html in [&long, &different] {
            assert!(!html.contains("<table"), "{html}");
            assert!(html.contains("Latest at the source"), "{html}");
        }
    }

    #[test]
    fn a_stale_panel_a_failed_read_and_a_vanished_newer_version_say_so_and_draw_no_rows() {
        let held = ready(answer(lines(), false));
        let stale = render(Some(held.clone()), Some(OLD_SHA));
        assert!(
            stale.contains("A newer version was found since this comparison. Compare again."),
            "{stale}"
        );
        let gone = render(Some(held), None);
        assert!(
            gone.contains("There is no newer version to compare."),
            "{gone}"
        );
        let failed = render(
            Some(DiffRead {
                attempt: 1,
                panel: DiffPanel::Failed,
            }),
            Some(NEWER_SHA),
        );
        assert!(
            failed.contains("The comparison could not be loaded. Try again."),
            "{failed}"
        );
        for html in [&stale, &gone, &failed] {
            assert!(!html.contains("<table"), "{html}");
            assert!(!html.contains("kept"), "{html}");
            assert!(html.contains("role=\"status\""), "{html}");
            // The panel can always be closed.
            assert!(html.contains(">Close the comparison<"), "{html}");
        }
    }

    #[test]
    fn the_korean_panel_is_translated_and_equals_nothing_in_english() {
        let korean = render_in(Shown {
            locale: UiLocale::Ko,
            read: Some(ready(answer(lines(), false))),
            newer: Some(newer(NEWER_SHA)),
            version: 1,
        });
        for text in [
            "새 버전과 비교",
            "새 버전과의 비교",
            "검토한 버전과 최신 버전을 나란히 보기",
            "사용 중인 버전 · v1 · v1-tag",
            "원본의 최신 버전 · v2-tag",
            "추가 1줄 · 삭제 0줄 · 변경 1줄",
            "바뀌지 않은 4줄",
            "(빈 줄)",
            "비교 닫기",
        ] {
            assert!(korean.contains(text), "{text}: {korean}");
        }
        let stale = render_in(Shown {
            locale: UiLocale::Ko,
            read: Some(ready(answer(lines(), false))),
            newer: Some(newer(OLD_SHA)),
            version: 1,
        });
        assert!(
            stale.contains("이 비교 뒤에 더 새로운 버전을 찾았습니다. 다시 비교하세요."),
            "{stale}"
        );
    }

    #[test]
    fn the_english_equals_the_wire_sentences_and_no_markup_is_injected() {
        let en = crate::i18n::Text::new(UiLocale::En);
        assert_eq!(
            en.get(Msg::DiffNoNewer),
            ideapot_wire::connector::ONLINE_COMPARE_NO_NEWER
        );
        // Text nodes only: the module draws the texts and neither of the two
        // modules that carry them to the page may inject markup.
        let needle = ["dangerous", "inner_html"].join("_");
        for source in [
            include_str!("version_diff.rs"),
            include_str!("online_material.rs"),
            include_str!("git_material.rs"),
        ] {
            assert!(!source.contains(&needle));
        }
    }
}
