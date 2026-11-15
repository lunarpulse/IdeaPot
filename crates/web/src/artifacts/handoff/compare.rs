// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a delivered export looks like next to the topic now, and how the
//! exports of one chain point at each other. Everything here is derived by the
//! server on each read from the recorded facts (nothing is stored or sent
//! outside); the frame only words it (the comparison block is
//! `handoff_area`'s). The statements about copies are fixed: IdeaPot told no
//! one outside, cannot recall, change or delete a copy that was given
//! outside, and what happens to records here does not reach copies (how long
//! they are kept is not decided yet).
use crate::i18n::Msg;
use ideapot_wire::delivery::*;

pub(crate) fn redelivers_line(previous: u64) -> Msg {
    Msg::RedeliversLine { previous }
}

/// `others_delivered` is the number of another export linked to the same
/// earlier export whose delivery is recorded: this successor can then never be
/// recorded as delivered, and says so instead of reading as pending.
pub(crate) fn redelivered_as_line(
    successor: &HandoffSuccessorWire,
    others_delivered: Option<u64>,
) -> Msg {
    let export = successor.export;
    match (successor.delivered, others_delivered) {
        (true, _) => Msg::RedeliveredAsLine { export },
        (false, None) => Msg::RedeliveryPendingLine { export },
        (false, Some(other)) => Msg::RedeliveryBlockedLine { export, other },
    }
}

/// The delivered export, other than `export`, that is linked to the same
/// earlier export as it; `None` when there is none or the earlier export is
/// not among the listed records.
pub(crate) fn delivered_sibling(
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
pub(crate) fn blocked_line(other: u64) -> Msg {
    Msg::DeliveryBlockedLine { other }
}

/// The affected part line of a draft that needs review.
pub(crate) fn part_line(part: &str) -> Msg {
    Msg::AffectedPart {
        part: Some(part.to_owned()),
    }
}

/// The chain lines of one record, in the order the plan words them: what it
/// re-delivers, then each later export that re-delivers it.
pub(crate) fn chain_lines(record: &HandoffExportRecordWire) -> Vec<Msg> {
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
pub(crate) fn can_redeliver(record: &HandoffExportRecordWire) -> bool {
    record.delivery.is_some() && !record.item_refs.is_empty()
}
