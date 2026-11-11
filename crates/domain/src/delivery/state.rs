// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::decide::{
    check_confirmed, check_exported, check_linked, day_start, DeliveryError, RedeliveryError,
};
use super::events::*;
use crate::client_relay::SOURCE_TIME_LEEWAY_MICROS;
use ideapot_kernel::Uuid;

/// The one recorded delivery statement of an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryRecord {
    pub event_id: Uuid,
    pub recorded_at_micros: i64,
    pub confirmed: HandoffDeliveryConfirmed,
}

/// One export with its header event id and recording time, the delivery
/// statement about it when a member made one, and the re-delivery links that
/// name it or that it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRecord {
    pub event_id: Uuid,
    pub recorded_at_micros: i64,
    pub exported: HandoffExported,
    pub delivery: Option<DeliveryRecord>,
    /// The earlier export this one re-delivers, when a link says so.
    pub previous_export: Option<u64>,
    /// The later exports whose link names this one, in export order.
    pub successors: Vec<u64>,
}

/// The topic's delivery stream folded: exports in export order (numbers from
/// 1 with no gap), each with at most one delivery statement. `version` is the
/// stream's event count, the expected version a command declares.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliveryState {
    topic_id: Option<Uuid>,
    pub version: u64,
    pub exports: Vec<ExportRecord>,
    /// The export the last event recorded, when the last event was an export:
    /// the only export a link may follow.
    last_export: Option<u64>,
}

impl DeliveryState {
    pub fn topic(&self) -> Option<Uuid> {
        self.topic_id
    }

    /// The number the next export gets; `None` when the counter would
    /// overflow.
    pub fn next_export(&self) -> Option<u64> {
        u64::try_from(self.exports.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    /// How many exports have a recorded delivery.
    pub fn delivered_count(&self) -> u64 {
        self.exports
            .iter()
            .filter(|record| record.delivery.is_some())
            .count() as u64
    }

    /// The number the next delivery gets; `None` when the counter would
    /// overflow.
    pub fn next_delivery(&self) -> Option<u64> {
        self.delivered_count().checked_add(1)
    }

    /// The export numbered `export`.
    pub fn export(&self, export: u64) -> Option<&ExportRecord> {
        let index = usize::try_from(export.checked_sub(1)?).ok()?;
        self.exports.get(index)
    }

    /// The export, among those linked to `previous` other than `except`,
    /// whose delivery is recorded; at most one can be.
    pub fn delivered_successor(&self, previous: u64, except: Option<u64>) -> Option<u64> {
        self.export(previous)?
            .successors
            .iter()
            .copied()
            .filter(|successor| Some(*successor) != except)
            .find(|successor| {
                self.export(*successor)
                    .is_some_and(|record| record.delivery.is_some())
            })
    }
}

/// Applies one delivery event. An event of another topic, a number out of
/// order, an export that fails the export checks, a delivery of an export
/// that does not exist, that already has one or whose digest or event id it
/// does not repeat, a delivery day that is not a day, a link that does not
/// directly follow the export it names, that names an export that is not
/// delivered or already re-delivered by a delivered export, or the delivery
/// of a linked export whose earlier export another linked export already
/// re-delivered, is rejected without changing the state.
pub fn evolve(
    state: &mut DeliveryState,
    event_id: Uuid,
    recorded_at_micros: i64,
    event: &DeliveryEvent,
) -> Result<(), DeliveryError> {
    let version = state
        .version
        .checked_add(1)
        .ok_or(DeliveryError::OutOfOrder)?;
    if state.topic().is_some_and(|topic| topic != event.topic_id()) {
        return Err(DeliveryError::OutOfOrder);
    }
    match event {
        DeliveryEvent::HandoffExported(exported) => {
            if state.next_export() != Some(exported.export) {
                return Err(DeliveryError::OutOfOrder);
            }
            check_exported(exported)?;
            state.exports.push(ExportRecord {
                event_id,
                recorded_at_micros,
                exported: exported.clone(),
                delivery: None,
                previous_export: None,
                successors: Vec::new(),
            });
            state.last_export = Some(exported.export);
        }
        DeliveryEvent::HandoffDeliveryConfirmed(confirmed) => {
            if state.next_delivery() != Some(confirmed.delivery) {
                return Err(DeliveryError::OutOfOrder);
            }
            let index = usize::try_from(confirmed.export.saturating_sub(1))
                .map_err(|_| DeliveryError::UnknownExport)?;
            let record = state
                .exports
                .get(index)
                .filter(|_| confirmed.export >= 1)
                .ok_or(DeliveryError::UnknownExport)?;
            if record.delivery.is_some() {
                return Err(DeliveryError::AlreadyDelivered);
            }
            if record.event_id != confirmed.export_event_id
                || record.exported.bundle_sha256 != confirmed.bundle_sha256
            {
                return Err(DeliveryError::OutOfOrder);
            }
            if let Some(previous) = record.previous_export {
                if state
                    .delivered_successor(previous, Some(confirmed.export))
                    .is_some()
                {
                    return Err(DeliveryError::Redelivery(
                        RedeliveryError::AlreadyRedelivered,
                    ));
                }
            }
            check_confirmed(confirmed)?;
            if confirmed.delivered_on_micros
                > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)
            {
                return Err(DeliveryError::DeliveredInFuture);
            }
            if confirmed.delivered_on_micros < day_start(record.recorded_at_micros) {
                return Err(DeliveryError::DeliveredBeforeExport);
            }
            state.exports[index].delivery = Some(DeliveryRecord {
                event_id,
                recorded_at_micros,
                confirmed: confirmed.clone(),
            });
            state.last_export = None;
        }
        DeliveryEvent::HandoffRedeliveryLinked(linked) => {
            check_linked(linked)?;
            if state.last_export != Some(linked.export) {
                return Err(DeliveryError::InvalidLink);
            }
            let latest = state
                .export(linked.export)
                .ok_or(DeliveryError::InvalidLink)?;
            if latest.exported.exported_by != linked.linked_by
                || latest.exported.topic_version != linked.topic_version
            {
                return Err(DeliveryError::InvalidLink);
            }
            let previous = state
                .export(linked.previous_export)
                .ok_or(DeliveryError::Redelivery(RedeliveryError::Missing))?;
            if previous.delivery.is_none() {
                return Err(DeliveryError::Redelivery(RedeliveryError::NotDelivered));
            }
            if previous.exported.bundle_sha256 != linked.previous_bundle_sha256 {
                return Err(DeliveryError::InvalidLink);
            }
            if let Some(by) = state.delivered_successor(linked.previous_export, None) {
                return Err(DeliveryError::Redelivery(RedeliveryError::NotLatest { by }));
            }
            let (Ok(later), Ok(earlier)) = (
                usize::try_from(linked.export - 1),
                usize::try_from(linked.previous_export - 1),
            ) else {
                return Err(DeliveryError::InvalidLink);
            };
            state.exports[later].previous_export = Some(linked.previous_export);
            state.exports[earlier].successors.push(linked.export);
            state.last_export = None;
        }
    }
    state.topic_id = Some(event.topic_id());
    state.version = version;
    Ok(())
}
