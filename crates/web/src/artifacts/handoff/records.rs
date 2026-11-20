// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The topic's exports and delivery statements, the same for every current
//! member and read with the candidates on one snapshot, and the request that
//! records a member's own statement that they gave an exported file to its
//! recipient. The product never sends the file and never learns whether it
//! arrived; it records only what the member states. The rows and the form
//! are drawn by `handoff_area`; the request is the frame's.
//!
//! The rows live only as long as the read that returned them: a failed read
//! shows its error, never "nothing exported", and lost access removes them.
use super::attempt::{command_failure, known_text, Attempt, CommandFailure, ReadState, Settled};
use super::redelivery::is_branch_refusal;
use crate::i18n::Msg;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;

/// The delivery statement's refusals, in the server's words.
pub(crate) const DELIVERY_TEXTS: [&str; 6] = [
    HANDOFF_ENTER_DELIVERY_DATE,
    HANDOFF_DELIVERED_IN_FUTURE,
    HANDOFF_DELIVERED_BEFORE_EXPORT,
    HANDOFF_CONFIRM_FILE,
    HANDOFF_ALREADY_DELIVERED,
    HANDOFF_EXPORT_CHANGED,
];

/// `YYYY-MM-DD HH:MM UTC`.
pub(crate) fn minute_utc(micros: i64, t: &crate::i18n::Text) -> String {
    let mut stamp = crate::workbench::utc_value(micros);
    if let Some(end) = stamp.rfind(':') {
        stamp.truncate(end);
        stamp.push_str(t.get(Msg::UtcSuffix).as_ref());
    }
    stamp
}

/// `YYYY-MM-DD` of the UTC day.
pub(crate) fn day_utc(micros: i64) -> String {
    let stamp = crate::workbench::utc_value(micros);
    match stamp.split_once(' ') {
        Some((day, _)) => day.to_owned(),
        None => stamp,
    }
}

pub(crate) fn record_title(record: &HandoffExportRecordWire, t: &crate::i18n::Text) -> Msg {
    Msg::RecordTitle {
        export: record.export,
        context_version: record.context_version,
        items: record.item_count,
        by: record.exported_by.clone(),
        at: minute_utc(record.exported_at_micros, t),
    }
}

pub(crate) fn record_items(record: &HandoffExportRecordWire) -> Msg {
    Msg::RecordItems {
        items: record.items.join(", "),
    }
}

pub(crate) fn record_status(record: &HandoffExportRecordWire) -> Msg {
    match &record.delivery {
        Some(delivery) => Msg::RecordDelivered {
            on: day_utc(delivery.delivered_on_micros),
            by: delivery.confirmed_by.clone(),
            delivery: delivery.delivery,
        },
        None => Msg::NotRecordedDelivered,
    }
}

/// The note under a list that shows fewer rows than the topic holds.
pub(crate) fn more_note(shown: usize, total: u64) -> Option<Msg> {
    (total > shown as u64).then_some(Msg::RecordsMore {
        shown: shown as u64,
        total,
    })
}

pub(crate) fn delivery_summary(export: u64) -> Msg {
    Msg::DeliveryFormName { export }
}

/// The acknowledgement names the file by the first 12 hex digits of its digest.
pub(crate) fn acknowledgement(bundle_sha256: &str) -> Msg {
    Msg::DeliveryAcknowledgement {
        prefix: bundle_sha256.get(..12).unwrap_or(bundle_sha256).to_owned(),
    }
}

/// The UTC date of the browser's clock, `YYYY-MM-DD`.
#[cfg(feature = "web")]
pub(crate) fn utc_today() -> String {
    let now = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        now.get_utc_full_year(),
        now.get_utc_month() + 1,
        now.get_utc_date()
    )
}

/// Off the browser (server rendering never runs the handler) the web code
/// reads no wall clock: nothing is later than this day, and the server
/// judges the date against its own clock.
#[cfg(not(feature = "web"))]
pub(crate) fn utc_today() -> String {
    "9999-12-31".to_owned()
}

pub(crate) fn delivery_request(
    topic_id: Uuid,
    export: u64,
    delivered_on_micros: i64,
    command_id: Uuid,
) -> HandoffDeliveryRequestWire {
    HandoffDeliveryRequestWire {
        topic_id,
        command_id,
        export,
        delivered_on_micros,
        acknowledged: true,
    }
}

/// A definite conflict means the export or the topic moved under the
/// statement; it is not recorded.
pub(crate) fn delivery_failure(error: &ServerFnError) -> CommandFailure {
    if let ServerFnError::ServerError { message, .. } = error {
        if is_branch_refusal(message) {
            return CommandFailure::Told(message.clone());
        }
    }
    command_failure(
        error,
        Msg::ServerSentence(HANDOFF_EXPORT_CHANGED.to_owned()),
        |message| known_text(&DELIVERY_TEXTS, message),
    )
}

/// The delivery command, owned by the topic frame: one statement at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeliveryState {
    pub(crate) attempt: Attempt<HandoffDeliveryRequestWire>,
    /// The last definite refusal and the export it was about.
    pub(crate) refusal: Option<(u64, Msg)>,
    /// The last definite refusal worded by the server (a branch of a chain of
    /// re-deliveries) and the export it was about.
    pub(crate) told: Option<(u64, String)>,
}

impl DeliveryState {
    pub(crate) fn start(
        &mut self,
        topic_id: Uuid,
        export: u64,
        delivered_on_micros: i64,
    ) -> Option<(HandoffDeliveryRequestWire, u64)> {
        if self.attempt.busy() {
            return None;
        }
        self.refusal = None;
        self.told = None;
        self.attempt
            .start(|command_id| delivery_request(topic_id, export, delivered_on_micros, command_id))
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(crate) fn recover(&mut self) -> Option<(HandoffDeliveryRequestWire, u64)> {
        self.attempt.recover()
    }

    /// The export whose statement is in flight or whose outcome is unknown.
    pub(crate) fn unsettled_export(&self) -> Option<u64> {
        self.attempt
            .retained
            .as_ref()
            .filter(|_| self.attempt.busy())
            .map(|request| request.export)
    }

    /// Whether the statement of `export` is in flight or its outcome unknown:
    /// its form stays, whatever the read says of the row.
    pub(crate) fn unsettled_for(&self, export: u64) -> bool {
        self.unsettled_export() == Some(export)
    }

    /// Whether the statement of `export` may or may not have been recorded.
    pub(crate) fn unknown_for(&self, export: u64) -> bool {
        self.attempt.unknown && self.unsettled_for(export)
    }

    /// Why the form of `export` cannot be submitted: one statement at a time,
    /// so while another export's statement is on its way the form waits for
    /// its answer, and while its outcome is unknown the form waits for it to
    /// be confirmed (sent again unchanged from its own form).
    pub(crate) fn blocked_for(&self, export: u64) -> Option<Msg> {
        let other = self.unsettled_export().filter(|other| *other != export)?;
        Some(if self.attempt.pending {
            Msg::DeliveryOtherPending { export: other }
        } else {
            Msg::DeliveryOtherUnknown { export: other }
        })
    }

    /// The last definite refusal of a statement of `export`, in the
    /// catalog's words or the server's own sentence.
    pub(crate) fn refusal_for(&self, export: u64) -> Option<Msg> {
        let refused = self
            .refusal
            .as_ref()
            .filter(|(about, _)| *about == export)
            .map(|(_, text)| text.clone());
        refused.or_else(|| {
            self.told
                .as_ref()
                .filter(|(about, _)| *about == export)
                .map(|(_, text)| Msg::ServerSentence(text.clone()))
        })
    }

    /// Every definite answer reads the records again, so a refusal like
    /// "already recorded" shows the statement that is recorded.
    pub(crate) fn settle(
        &mut self,
        generation: u64,
        result: Result<HandoffDeliveryReceiptWire, ServerFnError>,
    ) -> Settled {
        let failure = result.as_ref().err().map(delivery_failure);
        let export = self.attempt.retained.as_ref().map(|request| request.export);
        if !self.attempt.settle(generation, failure.as_ref()) {
            return Settled::Ignored;
        }
        match failure {
            None => Settled::Definite { refresh: true },
            Some(CommandFailure::Refused(text)) => {
                self.refusal = export.map(|export| (export, text));
                Settled::Definite { refresh: true }
            }
            Some(CommandFailure::Told(text)) => {
                self.told = export.map(|export| (export, text));
                Settled::Definite { refresh: true }
            }
            Some(CommandFailure::Lost) => {
                self.refusal = None;
                self.told = None;
                Settled::Lost
            }
            Some(CommandFailure::Unknown) => Settled::Unknown,
        }
    }

    pub(crate) fn affected_by(&self, read: ReadState) -> bool {
        read == ReadState::Denied
            && (!self.attempt.is_clear() || self.refusal.is_some() || self.told.is_some())
    }

    /// Only lost access drops the retained statement.
    pub(crate) fn after_read(&mut self, read: ReadState) {
        if read == ReadState::Denied {
            self.attempt.forget();
            self.refusal = None;
            self.told = None;
        }
    }
}
