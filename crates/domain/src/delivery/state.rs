// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::decide::{check_confirmed, check_exported, day_start, DeliveryError};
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

/// One export with its header event id and recording time, and the delivery
/// statement about it when a member made one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRecord {
    pub event_id: Uuid,
    pub recorded_at_micros: i64,
    pub exported: HandoffExported,
    pub delivery: Option<DeliveryRecord>,
}

/// The topic's delivery stream folded: exports in export order (numbers from
/// 1 with no gap), each with at most one delivery statement. `version` is the
/// stream's event count, the expected version a command declares.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliveryState {
    topic_id: Option<Uuid>,
    pub version: u64,
    pub exports: Vec<ExportRecord>,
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
}

/// Applies one delivery event. An event of another topic, a number out of
/// order, an export that fails the export checks, a delivery of an export
/// that does not exist, that already has one or whose digest or event id it
/// does not repeat, or a delivery day that is not a day, is rejected without
/// changing the state.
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
            });
        }
        DeliveryEvent::HandoffDeliveryConfirmed(confirmed) => {
            if state.next_delivery() != Some(confirmed.delivery) {
                return Err(DeliveryError::OutOfOrder);
            }
            let index = usize::try_from(confirmed.export.saturating_sub(1))
                .map_err(|_| DeliveryError::UnknownExport)?;
            let record = state
                .exports
                .get_mut(index)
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
            check_confirmed(confirmed)?;
            if confirmed.delivered_on_micros
                > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)
            {
                return Err(DeliveryError::DeliveredInFuture);
            }
            if confirmed.delivered_on_micros < day_start(record.recorded_at_micros) {
                return Err(DeliveryError::DeliveredBeforeExport);
            }
            record.delivery = Some(DeliveryRecord {
                event_id,
                recorded_at_micros,
                confirmed: confirmed.clone(),
            });
        }
    }
    state.topic_id = Some(event.topic_id());
    state.version = version;
    Ok(())
}
