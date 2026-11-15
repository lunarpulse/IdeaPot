// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Re-delivery mode of the handoff choice: a new preview, export and delivery
//! statement that an export links to an earlier, delivered export to the same
//! external target. The earlier items are chosen again at their current
//! versions, but nothing the member confirmed before carries over: every
//! confirmation is given again. The earlier records are never changed; the
//! link only adds a sentence to both exports. The notice and the comparison
//! are drawn by `handoff_area`.
use super::compare::can_redeliver;
use crate::handoff_forms::{item_key, Pick, Picks};
use crate::i18n::{Msg, Text};
use ideapot_wire::delivery::*;

pub(crate) fn redelivery_notice(previous: u64) -> Msg {
    Msg::RedeliveryNotice { previous }
}

/// An earlier item no candidate names now, by its earlier label (`None`: the
/// earlier export named no label for it, "an item" in the reader's words).
pub(crate) fn not_available_line(t: Text, title: Option<&str>) -> Msg {
    Msg::NotAvailableLine {
        title: title.map_or_else(|| t.get(Msg::HandoffAnItem).into_owned(), str::to_owned),
    }
}

pub(crate) fn compared_heading(previous: u64) -> Msg {
    Msg::ComparedHeading { previous }
}

pub(crate) fn identical_line(previous: u64) -> Msg {
    Msg::IdenticalLine { previous }
}

/// The form is a re-delivery of `previous`; `earlier` are the items it
/// carried, by number and by label (`None` when the export named none). The
/// items that are no longer candidates are worked out from the candidates of
/// the moment, never kept from the time the form was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Redelivery {
    pub(crate) previous: u64,
    pub(crate) earlier: Vec<(HandoffItemWire, Option<String>)>,
}

impl Redelivery {
    /// The labels of the earlier items no candidate names now, in the earlier
    /// order.
    pub(crate) fn missing(&self, candidates: &[HandoffCandidateWire]) -> Vec<Option<String>> {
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

/// What preparing a re-delivery fills in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Prepared {
    pub(crate) redelivery: Redelivery,
    /// Every earlier item that is still a candidate, at its current version,
    /// chosen and not confirmed.
    pub(crate) picks: Picks,
    /// The earlier export's target (read-only in the form).
    pub(crate) target: String,
    /// The earlier purpose (editable).
    pub(crate) purpose: String,
}

/// The form for re-delivering `record`, or `None` when it cannot be (it has
/// no recorded delivery, or a later export of its chain was delivered).
pub(crate) fn prepare(
    record: &HandoffExportRecordWire,
    candidates: &[HandoffCandidateWire],
) -> Option<Prepared> {
    if !can_redeliver(record) {
        return None;
    }
    let mut picks = Picks::new();
    let mut earlier = Vec::new();
    for (index, item) in record.item_refs.iter().enumerate() {
        earlier.push((item.clone(), record.items.get(index).cloned()));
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
pub(crate) fn redelivery_message(message: &str) -> Option<String> {
    let [before, after] = HANDOFF_REDELIVERY_NOT_DELIVERED;
    let known = between(message, before, after).is_some()
        || {
            let [before, after] = HANDOFF_REDELIVERY_TARGET_DIFFERS;
            between(message, before, after).is_some()
        }
        || is_branch_refusal(message)
        || redelivered_as(message);
    known.then(|| message.to_owned())
}

/// `Export {n} was already re-delivered as Export {m}. Start from the latest
/// delivery.`
fn redelivered_as(message: &str) -> bool {
    let [before, between, after] = HANDOFF_REDELIVERY_NOT_LATEST;
    let Some(rest) = message.strip_prefix(before) else {
        return false;
    };
    let Some((first, rest)) = rest.split_once(between) else {
        return false;
    };
    let Some(second) = rest.strip_suffix(after) else {
        return false;
    };
    [first, second]
        .iter()
        .all(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether `message` is the refusal of a delivery statement for an export
/// whose earlier export another linked export already re-delivered.
pub(crate) fn is_branch_refusal(message: &str) -> bool {
    let [before, after] = HANDOFF_REDELIVERY_ALREADY;
    between(message, before, after).is_some()
}
