// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The export and delivery records of one topic as every current member reads
//! them: numbers, the target and purpose the exporter wrote, item labels, the
//! digest and the handles of who exported and who stated the delivery. The
//! same for every member; never a bundle text, a member, event or content id.
use super::fold_delivery;
use crate::services::artifact_generated::GeneratedInputs;
use crate::services::workbench::WorkbenchError;
use crate::{ContentRef, ContentStorePort, Uuid, WorkbenchSnapshot};
use ideapot_domain::delivery::{ExportRecord, ExportedItem};
use ideapot_wire::{HandoffDeliveryRecordWire, HandoffExportRecordWire, HANDOFF_MAX_RECORDS};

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

/// A recorded text: `None` when the store no longer holds it; a failed read
/// is the caller's error, never an empty record.
async fn recorded_text(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<Option<String>, WorkbenchError> {
    Ok(content.get(reference).await?)
}

/// One row, or `None` when a recorded text is missing.
async fn row(
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    record: &ExportRecord,
) -> Result<Option<HandoffExportRecordWire>, WorkbenchError> {
    let exported = &record.exported;
    let (Some(target), Some(purpose)) = (
        recorded_text(content, &exported.target).await?,
        recorded_text(content, &exported.purpose).await?,
    ) else {
        return Ok(None);
    };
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
/// content read fails the read.
pub(super) async fn records(
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
) -> Result<Records, WorkbenchError> {
    let state = fold_delivery(snapshot)?;
    let total = state.exports.len() as u64;
    let mut rows = Vec::with_capacity(state.exports.len().min(HANDOFF_MAX_RECORDS));
    for record in state.exports.iter().rev().take(HANDOFF_MAX_RECORDS) {
        match row(snapshot, content, record).await? {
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
    Ok(Records {
        rows,
        total,
        unavailable: false,
    })
}
