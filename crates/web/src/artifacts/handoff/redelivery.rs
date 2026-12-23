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
use ideapot_wire::MessageCodeWire;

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

/// Whether `code` is a refusal of a re-delivery: each names an export number
/// the catalog puts in its sentence.
pub(crate) fn is_redelivery_refusal(code: MessageCodeWire) -> bool {
    matches!(
        code,
        MessageCodeWire::RedeliveryNotDelivered { .. }
            | MessageCodeWire::RedeliveredAs { .. }
            | MessageCodeWire::RedeliveryTargetDiffers { .. }
            | MessageCodeWire::RedeliveryBranch { .. }
    )
}
