// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Re-delivery mode of the handoff form: a new preview, export and delivery
//! statement that an export links to an earlier, delivered export to the same
//! external target. The earlier items are chosen again at their current
//! versions, but nothing the member confirmed before carries over: every
//! confirmation is given again. The earlier records are never changed; the
//! link only adds a sentence to both exports.
use super::compare::can_redeliver;
use super::{item_key, Pick, Picks};
use dioxus::prelude::*;
use ideapot_wire::delivery::*;

pub(super) const CANCEL_REDELIVERY: &str = "Cancel re-delivery";

pub(super) fn redelivery_notice(previous: u64) -> String {
    format!("Re-delivery of Export {previous} to the same external target. Choose and confirm every item again; nothing carries over from the earlier confirmation.")
}

pub(super) fn not_available_line(title: &str) -> String {
    format!("Delivered before but not available now: {title}")
}

pub(super) fn compared_heading(previous: u64) -> String {
    format!("Compared with Export {previous}")
}

pub(super) fn identical_line(previous: u64) -> String {
    format!("This bundle is identical to the one delivered as Export {previous}.")
}

/// The form is a re-delivery of `previous`; `earlier` are the items it
/// carried, by number and by label. The items that are no longer candidates
/// are worked out from the candidates of the moment, never kept from the time
/// the form was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Redelivery {
    pub(super) previous: u64,
    pub(super) earlier: Vec<(HandoffItemWire, String)>,
}

impl Redelivery {
    /// The labels of the earlier items no candidate names now, in the earlier
    /// order.
    pub(super) fn missing(&self, candidates: &[HandoffCandidateWire]) -> Vec<String> {
        self.earlier
            .iter()
            .filter(|(item, _)| {
                !candidates
                    .iter()
                    .any(|candidate| item_key(&candidate.item) == item_key(item))
            })
            .map(|(_, label)| label.clone())
            .collect()
    }
}

/// Shown when "Prepare a re-delivery" is pressed on records that are no longer
/// the ones the screen was built from (nothing happens silently).
pub(super) const PREPARE_STALE: &str =
    "The records changed. Reload the handoff, then prepare the re-delivery again.";

/// What preparing a re-delivery fills in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Prepared {
    pub(super) redelivery: Redelivery,
    /// Every earlier item that is still a candidate, at its current version,
    /// chosen and not confirmed.
    pub(super) picks: Picks,
    /// The earlier export's target (read-only in the form).
    pub(super) target: String,
    /// The earlier purpose (editable).
    pub(super) purpose: String,
}

/// The form for re-delivering `record`, or `None` when it cannot be (it has
/// no recorded delivery, or a later export of its chain was delivered).
pub(super) fn prepare(
    record: &HandoffExportRecordWire,
    candidates: &[HandoffCandidateWire],
) -> Option<Prepared> {
    if !can_redeliver(record) {
        return None;
    }
    let mut picks = Picks::new();
    let mut earlier = Vec::new();
    for (index, item) in record.item_refs.iter().enumerate() {
        earlier.push((
            item.clone(),
            record
                .items
                .get(index)
                .cloned()
                .unwrap_or_else(|| "an item".to_owned()),
        ));
        if let Some(candidate) = candidates
            .iter()
            .find(|candidate| item_key(&candidate.item) == item_key(item))
        {
            picks.insert(
                item_key(&candidate.item),
                Pick {
                    item: candidate.item.clone(),
                    selected: true,
                    confirmed: false,
                },
            );
        }
    }
    Some(Prepared {
        redelivery: Redelivery {
            previous: record.export,
            earlier,
        },
        picks,
        target: record.target.clone(),
        purpose: record.purpose.clone(),
    })
}

/// The number between `prefix` and `suffix` when `message` is exactly
/// `prefix{n}suffix`.
fn between(message: &str, prefix: &str, suffix: &str) -> Option<u64> {
    let digits = message.strip_prefix(prefix)?.strip_suffix(suffix)?;
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// A refusal of the server that names an export number, when it is exactly
/// one of the four wordings of a re-delivery (never any other text).
pub(super) fn redelivery_message(message: &str) -> Option<String> {
    let known = between(
        message,
        "Export ",
        " can't be re-delivered because its delivery was never recorded.",
    )
    .is_some()
        || between(
            message,
            "A re-delivery goes to the same external target as Export ",
            ". Start a new handoff for a different target.",
        )
        .is_some()
        || between(
            message,
            "Export ",
            " was already re-delivered by another export. Reload the handoff.",
        )
        .is_some()
        || redelivered_as(message);
    known.then(|| message.to_owned())
}

/// `Export {n} was already re-delivered as Export {m}. Start from the latest
/// delivery.`
fn redelivered_as(message: &str) -> bool {
    let Some(rest) = message.strip_prefix("Export ") else {
        return false;
    };
    let Some((first, rest)) = rest.split_once(" was already re-delivered as Export ") else {
        return false;
    };
    let Some(second) = rest.strip_suffix(". Start from the latest delivery.") else {
        return false;
    };
    [first, second]
        .iter()
        .all(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether `message` is the refusal of a delivery statement for an export
/// whose earlier export another linked export already re-delivered.
pub(super) fn is_branch_refusal(message: &str) -> bool {
    between(
        message,
        "Export ",
        " was already re-delivered by another export. Reload the handoff.",
    )
    .is_some()
}

/// The form's re-delivery notice: which export, the target kept as it was,
/// the items the earlier export carried that are gone, and the way out.
#[component]
pub(super) fn RedeliveryNotice(
    redelivery: Redelivery,
    missing: Vec<String>,
    oncancel: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "mt-3",
            p { id: "handoff-redelivery", "{redelivery_notice(redelivery.previous)}" }
            if !missing.is_empty() {
                ul { id: "handoff-redelivery-missing",
                    for (index, title) in missing.iter().enumerate() {
                        li { key: "{index}", "{not_available_line(title)}" }
                    }
                }
            }
            button { id: "handoff-redelivery-cancel", r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3",
                onclick: move |_| oncancel.call(()),
                "{CANCEL_REDELIVERY}"
            }
        }
    }
}

/// What a re-delivery preview compares with the earlier export, after the
/// included and excluded lists.
#[component]
pub(super) fn Compared(redelivery: HandoffRedeliveryPreviewWire) -> Element {
    rsx! {
        h2 { id: "handoff-compared-heading", class: "mt-4 text-heading", "{compared_heading(redelivery.previous_export)}" }
        if !redelivery.rows.is_empty() {
            ul { id: "handoff-compared",
                for (index, row) in redelivery.rows.iter().enumerate() {
                    li { key: "{index}", "{row}" }
                }
            }
        }
        if redelivery.identical {
            p { id: "handoff-compared-identical", "{identical_line(redelivery.previous_export)}" }
        }
    }
}
