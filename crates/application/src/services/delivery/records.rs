// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The export and delivery records of one topic as every current member reads
//! them: numbers, the target and purpose the exporter wrote, item labels, the
//! digest and the handles of who exported and who stated the delivery, the
//! re-delivery links between exports, and for an export with a recorded
//! delivery the comparison with the current topic (derived on this read, never
//! stored). The same for every member; never a bundle text, a member, event or
//! content id.
use super::compare::comparisons;
use super::fold_delivery;
use super::items::Context;
use crate::services::artifact_generated::GeneratedInputs;
use crate::services::impact::CachedContent;
use crate::services::workbench::WorkbenchError;
use crate::{ContentRef, ContentStorePort, Uuid, WorkbenchSnapshot};
use ideapot_domain::delivery::{DeliveryState, ExportRecord, ExportedItem};
use ideapot_wire::{
    HandoffDeliveryRecordWire, HandoffExportRecordWire, HandoffItemWire, HandoffMeaningWire,
    HandoffSuccessorWire, HANDOFF_MAX_RECORDS,
};

/// Shown for an exporter or a confirmer who is no longer a topic member.
const FORMER_MEMBER: &str = "a former member";
/// Shown for a current member the snapshot holds no handle for (never an
/// account id).
const MEMBER: &str = "a member";

/// Who a row names: a current member by handle, a person who left the topic
/// as a former member whatever handle they still have.
fn who(snapshot: &WorkbenchSnapshot, person: Uuid) -> String {
    if !snapshot.access.facts.members.contains(&person) {
        return FORMER_MEMBER.to_owned();
    }
    snapshot
        .handles
        .get(&person)
        .cloned()
        .unwrap_or_else(|| MEMBER.to_owned())
}

/// A carried item as the records list names it: number and version only.
pub(super) fn item_label(item: &ExportedItem) -> String {
    match item {
        ExportedItem::OfficialRecord {
            official_version, ..
        } => format!("Official record v{official_version}"),
        ExportedItem::ArtifactDraft { kind, version, .. } => {
            format!("{} draft v{version}", GeneratedInputs::kind_label(*kind))
        }
        ExportedItem::Concept { concept, meanings } => {
            format!("Concept {concept} ({} meanings)", meanings.len())
        }
        ExportedItem::Relation { relation, version } => {
            format!("Relation {relation} v{version}")
        }
    }
}

/// A carried item by its stable numbers, as a request names it.
pub(super) fn item_wire(item: &ExportedItem) -> HandoffItemWire {
    match item {
        ExportedItem::OfficialRecord {
            official_version, ..
        } => HandoffItemWire::OfficialRecord {
            official_version: *official_version,
        },
        ExportedItem::ArtifactDraft { kind, version, .. } => HandoffItemWire::ArtifactDraft {
            artifact_kind: GeneratedInputs::kind_wire(*kind),
            version: *version,
        },
        ExportedItem::Concept { concept, meanings } => HandoffItemWire::Concept {
            concept: *concept,
            meanings: meanings
                .iter()
                .map(|meaning| HandoffMeaningWire {
                    meaning: meaning.meaning,
                    version: meaning.version,
                })
                .collect(),
        },
        ExportedItem::Relation { relation, version } => HandoffItemWire::Relation {
            relation: *relation,
            version: *version,
        },
    }
}

/// A recorded text: `None` when the store no longer holds it; a failed read
/// is the caller's error, never an empty record.
async fn recorded_text(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<Option<String>, WorkbenchError> {
    Ok(content.get(reference).await?)
}

/// Whether an export is the head of its chain: delivered, and no export that
/// re-delivers it has a recorded delivery. A re-delivery can start from it.
fn is_head(state: &DeliveryState, record: &ExportRecord) -> bool {
    record.delivery.is_some()
        && state
            .delivered_successor(record.exported.export, None)
            .is_none()
}

/// Whether an export's delivery can still be recorded: it has none, and no
/// other export that re-delivers the same earlier export has one (the
/// domain's `AlreadyRedelivered` refusal).
fn is_pending(state: &DeliveryState, record: &ExportRecord) -> bool {
    record.delivery.is_none()
        && record.previous_export.is_none_or(|previous| {
            state
                .delivered_successor(previous, Some(record.exported.export))
                .is_none()
        })
}

/// The exports the records list renders: the newest [`HANDOFF_MAX_RECORDS`],
/// newest first. Attention names a record only inside this window, since a
/// link to an older one would open no record.
fn shown_exports(state: &DeliveryState) -> impl Iterator<Item = &ExportRecord> {
    state.exports.iter().rev().take(HANDOFF_MAX_RECORDS)
}

/// The shown exports whose delivery is not recorded and can still be, and the
/// shown delivered chain heads, each in export order. Pure over the folded
/// state: the same rules the records list and the confirm command use.
pub(crate) fn pending_and_heads(state: &DeliveryState) -> (Vec<u64>, Vec<u64>) {
    let number = |record: &ExportRecord| record.exported.export;
    let mut shown: Vec<&ExportRecord> = shown_exports(state).collect();
    shown.reverse();
    let pending = shown
        .iter()
        .copied()
        .filter(|record| is_pending(state, record))
        .map(number)
        .collect();
    let heads = shown
        .iter()
        .copied()
        .filter(|record| is_head(state, record))
        .map(number)
        .collect();
    (pending, heads)
}

/// One row, or `None` when a recorded text is missing. The comparison is
/// added by the caller.
async fn row(
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    state: &DeliveryState,
    record: &ExportRecord,
) -> Result<Option<HandoffExportRecordWire>, WorkbenchError> {
    let exported = &record.exported;
    let (Some(target), Some(purpose)) = (
        recorded_text(content, &exported.target).await?,
        recorded_text(content, &exported.purpose).await?,
    ) else {
        return Ok(None);
    };
    // The export a re-delivery can start from.
    let head = is_head(state, record);
    Ok(Some(HandoffExportRecordWire {
        export: exported.export,
        context_version: exported.topic_version,
        item_count: exported.items.len() as u64,
        exported_by: who(snapshot, exported.exported_by),
        exported_at_micros: record.recorded_at_micros,
        target,
        purpose,
        items: exported.items.iter().map(item_label).collect(),
        bundle_sha256: exported.bundle_sha256.clone(),
        delivery: record
            .delivery
            .as_ref()
            .map(|delivery| HandoffDeliveryRecordWire {
                delivery: delivery.confirmed.delivery,
                confirmed_by: who(snapshot, delivery.confirmed.confirmed_by),
                delivered_on_micros: delivery.confirmed.delivered_on_micros,
            }),
        item_refs: if head {
            exported.items.iter().map(item_wire).collect()
        } else {
            Vec::new()
        },
        redelivers: record.previous_export,
        redelivered_as: record
            .successors
            .iter()
            .map(|successor| HandoffSuccessorWire {
                export: *successor,
                delivered: state
                    .export(*successor)
                    .is_some_and(|later| later.delivery.is_some()),
            })
            .collect(),
        comparison: None,
    }))
}

/// The records section of one read.
pub(super) struct Records {
    /// The newest [`HANDOFF_MAX_RECORDS`] exports, newest first; empty when
    /// `unavailable`.
    pub rows: Vec<HandoffExportRecordWire>,
    /// How many exports the topic holds in all.
    pub total: u64,
    /// A recorded target or purpose text is missing from the store: the
    /// section cannot be shown, and the rest of the read still can.
    pub unavailable: bool,
}

/// The records from the snapshot the caller already holds. A delivery stream
/// that does not fold is a storage fault of the whole read (`Unavailable`);
/// a missing recorded text leaves only this section unavailable; a failed
/// content read fails the read. The comparison of each displayed delivered
/// export is derived from the same snapshot and folds; one that cannot be
/// assessed says so (`unavailable`), never "no change".
pub(super) async fn records(
    context: &Context<'_>,
    cache: &CachedContent<'_>,
) -> Result<Records, WorkbenchError> {
    let state = fold_delivery(context.snapshot)?;
    let total = state.exports.len() as u64;
    let mut rows = Vec::with_capacity(state.exports.len().min(HANDOFF_MAX_RECORDS));
    for record in shown_exports(&state) {
        match row(context.snapshot, cache, &state, record).await? {
            Some(row) => rows.push(row),
            None => {
                return Ok(Records {
                    rows: Vec::new(),
                    total,
                    unavailable: true,
                })
            }
        }
    }
    let shown: Vec<u64> = rows.iter().map(|row| row.export).collect();
    let mut compared = comparisons(context, cache, &state, &shown).await;
    for row in &mut rows {
        row.comparison = compared.remove(&row.export);
    }
    Ok(Records {
        rows,
        total,
        unavailable: false,
    })
}
