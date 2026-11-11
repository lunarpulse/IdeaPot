// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a delivered export looks like next to the topic now, and how the
//! exports of one chain point at each other. Everything here is derived by the
//! server on each read from the recorded facts (nothing is stored or sent
//! outside); the screen only words it. The statements about copies are fixed:
//! IdeaPot told no one outside, cannot recall, change or delete a copy that
//! was given outside, and what happens to records here does not reach copies
//! (how long they are kept is not decided yet).
use dioxus::prelude::*;
use ideapot_wire::delivery::*;

pub(super) const COMPARE_HEADING: &str = "Delivered version vs current";
pub(super) const COMPARE_SCOPE: &str = "Only recorded changes to the delivered items are compared.";
pub(super) const NO_CHANGE: &str = "No recorded change to the delivered items since export.";
pub(super) const CHANGED: &str =
    "Changed since delivery. The recipient still has the delivered version.";
pub(super) const COMPARE_UNAVAILABLE: &str =
    "The comparison with the current topic is unavailable. Reload the handoff.";
pub(super) const NO_RECALL: &str = "IdeaPot did not notify anyone outside and cannot recall, change or delete copies already given outside. A re-delivery adds a new copy; it does not replace earlier ones.";
pub(super) const COPIES_KEPT: &str = "Withdrawing or deleting something here does not remove it from copies already given outside. How long records are kept and how they are deleted is not decided yet.";
pub(super) const PREPARE_REDELIVERY: &str = "Prepare a re-delivery";

pub(super) fn redelivers_line(previous: u64) -> String {
    format!("Re-delivers Export {previous}.")
}

/// `others_delivered` is the number of another export linked to the same
/// earlier export whose delivery is recorded: this successor can then never be
/// recorded as delivered, and says so instead of reading as pending.
pub(super) fn redelivered_as_line(
    successor: &HandoffSuccessorWire,
    others_delivered: Option<u64>,
) -> String {
    match (successor.delivered, others_delivered) {
        (true, _) => format!("Re-delivered as Export {}.", successor.export),
        (false, None) => format!(
            "A re-delivery was exported as Export {}; its delivery is not recorded yet.",
            successor.export
        ),
        (false, Some(other)) => format!(
            "A re-delivery was exported as Export {}; its delivery cannot be recorded because Export {other} was recorded as delivered.",
            successor.export
        ),
    }
}

/// The delivered export, other than `export`, that is linked to the same
/// earlier export as it; `None` when there is none or the earlier export is
/// not among the listed records.
pub(super) fn delivered_sibling(
    record: &HandoffExportRecordWire,
    records: &[HandoffExportRecordWire],
) -> Option<u64> {
    let earlier = records
        .iter()
        .find(|candidate| Some(candidate.export) == record.redelivers)?;
    earlier
        .redelivered_as
        .iter()
        .find(|successor| successor.delivered && successor.export != record.export)
        .map(|successor| successor.export)
}

/// The sentence of an undelivered export whose delivery can no longer be
/// recorded.
pub(super) fn blocked_line(other: u64) -> String {
    format!("Its delivery cannot be recorded because Export {other} was recorded as delivered.")
}

/// The affected part line of a draft that needs review.
pub(super) fn part_line(part: &str) -> String {
    format!("Affected part: {part}")
}

/// The chain lines of one record, in the order the plan words them: what it
/// re-delivers, then each later export that re-delivers it.
pub(super) fn chain_lines(record: &HandoffExportRecordWire) -> Vec<String> {
    let delivered_successor = |except: u64| {
        record
            .redelivered_as
            .iter()
            .find(|successor| successor.delivered && successor.export != except)
            .map(|successor| successor.export)
    };
    record
        .redelivers
        .map(redelivers_line)
        .into_iter()
        .chain(
            record.redelivered_as.iter().map(|successor| {
                redelivered_as_line(successor, delivered_successor(successor.export))
            }),
        )
        .collect()
}

/// Whether a record offers a re-delivery: it has a recorded delivery and no
/// export that re-delivers it has one (the server sends its items only then).
pub(super) fn can_redeliver(record: &HandoffExportRecordWire) -> bool {
    record.delivery.is_some() && !record.item_refs.is_empty()
}

/// The comparison, the fixed statements about copies, and (only when a
/// recorded input was withdrawn or can no longer be read) the retention
/// statement. Shown for an export with a recorded delivery only. A comparison
/// that could not be assessed says so; it is never "no change".
#[component]
pub(super) fn Comparison(export: u64, comparison: HandoffComparisonWire) -> Element {
    rsx! {
        div { id: "handoff-record-{export}-compare", class: "mt-3",
            h3 { class: "font-semibold", "{COMPARE_HEADING}" }
            p { id: "handoff-record-{export}-compare-scope", class: "handoff-compare-scope", "{COMPARE_SCOPE}" }
            if comparison.unavailable {
                p { id: "handoff-record-{export}-compare-unavailable", role: "alert", "{COMPARE_UNAVAILABLE}" }
            } else if comparison.changes.is_empty() {
                p { id: "handoff-record-{export}-compare-none", "{NO_CHANGE}" }
            } else {
                p { id: "handoff-record-{export}-compare-changed", "{CHANGED}" }
                ul { id: "handoff-record-{export}-changes",
                    for (index, change) in comparison.changes.iter().enumerate() {
                        li { key: "{index}",
                            span { "{change.text}" }
                            if let Some(part) = &change.part {
                                " "
                                span { "{part_line(part)}" }
                            }
                        }
                    }
                }
            }
            if comparison.withdrawn_sources {
                p { id: "handoff-record-{export}-copies-kept", class: "handoff-copies-kept", "{COPIES_KEPT}" }
            }
            p { id: "handoff-record-{export}-no-recall", class: "handoff-no-recall", "{NO_RECALL}" }
        }
    }
}
