// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The topic's exports and delivery statements, the same for every current
//! member and read with the candidates on one snapshot, and the form that
//! records a member's own statement that they gave an exported file to its
//! recipient. The product never sends the file and never learns whether it
//! arrived; it records only what the member states.
//!
//! The rows live only as long as the read that returned them: a failed read
//! shows its error, never "nothing exported", and lost access removes them.
use super::attempt::{command_failure, known_text, Attempt, CommandFailure, ReadState, Settled};
use super::compare::{
    blocked_line, can_redeliver, chain_lines, delivered_sibling, Comparison, PREPARE_REDELIVERY,
};
use super::redelivery::is_branch_refusal;
use crate::workbench::{date_micros, utc};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;

pub(super) const RECORDS_HEADING: &str = "Exports and deliveries";
pub(super) const NO_EXPORTS: &str = "No bundle has been exported yet.";
pub(super) const RECORDS_UNAVAILABLE: &str = "Records are unavailable. Reload the handoff.";
pub(super) const RECORDS_BOUNDARY: &str = "A delivered bundle grants no permission to write to or execute anything in this product, and delivered copies cannot be recalled.";
pub(super) const NOT_RECORDED_DELIVERED: &str = "Not recorded as delivered.";
pub(super) const DELIVERED_ON: &str = "Delivered on";
pub(super) const DELIVERY_HELP: &str =
    "IdeaPot records only what you state. It does not send, track or confirm delivery itself.";
pub(super) const RECORD_DELIVERY: &str = "Record delivery";
pub(super) const ENTER_DELIVERY_DATE: &str = "Enter the delivery date.";
pub(super) const DELIVERED_IN_FUTURE: &str = "The delivery date cannot be later than today.";
pub(super) const DELIVERED_BEFORE_EXPORT: &str =
    "The delivery date cannot be earlier than the day of the export.";
pub(super) const CONFIRM_FILE: &str = "Confirm that you gave exactly this file to the recipient.";
pub(super) const ALREADY_DELIVERED: &str = "This export is already recorded as delivered.";
pub(super) const EXPORT_CHANGED: &str = "The export changed. Reload the handoff.";
pub(super) const DELIVERY_UNKNOWN: &str = "The delivery may or may not have been recorded.";
pub(super) const RETRY_DELIVERY: &str = "Retry recording the delivery";

/// The delivery statement's refusals, in the member's words.
pub(super) const DELIVERY_TEXTS: [&str; 6] = [
    ENTER_DELIVERY_DATE,
    DELIVERED_IN_FUTURE,
    DELIVERED_BEFORE_EXPORT,
    CONFIRM_FILE,
    ALREADY_DELIVERED,
    EXPORT_CHANGED,
];

const MICROS_PER_DAY: i64 = 86_400_000_000;

/// `YYYY-MM-DD HH:MM UTC`.
pub(super) fn minute_utc(micros: i64) -> String {
    let stamp = utc(micros);
    match stamp.rsplit_once(':') {
        Some((minute, _)) => format!("{minute} UTC"),
        None => stamp,
    }
}

/// `YYYY-MM-DD` of the UTC day.
pub(super) fn day_utc(micros: i64) -> String {
    let stamp = utc(micros);
    match stamp.split_once(' ') {
        Some((day, _)) => day.to_owned(),
        None => stamp,
    }
}

pub(super) fn record_title(record: &HandoffExportRecordWire) -> String {
    format!(
        "Export {} — Topic v{} — {} items — exported by {} at {}",
        record.export,
        record.context_version,
        record.item_count,
        record.exported_by,
        minute_utc(record.exported_at_micros)
    )
}

pub(super) fn record_items(record: &HandoffExportRecordWire) -> String {
    format!("Items: {}", record.items.join(", "))
}

pub(super) fn record_status(record: &HandoffExportRecordWire) -> String {
    match &record.delivery {
        Some(delivery) => format!(
            "Delivered on {} (recorded by {} as delivery {}).",
            day_utc(delivery.delivered_on_micros),
            delivery.confirmed_by,
            delivery.delivery
        ),
        None => NOT_RECORDED_DELIVERED.to_owned(),
    }
}

/// The note under a list that shows fewer rows than the topic holds.
pub(super) fn more_note(shown: usize, total: u64) -> Option<String> {
    (total > shown as u64).then(|| format!("Showing the latest {shown} of {total} exports."))
}

pub(super) fn delivery_summary(export: u64) -> String {
    format!("Record the delivery of export {export}")
}

/// The acknowledgement names the file by the first 12 hex digits of its digest.
pub(super) fn acknowledgement(bundle_sha256: &str) -> String {
    let prefix = bundle_sha256.get(..12).unwrap_or(bundle_sha256);
    format!(
        "I gave exactly this exported file (SHA-256 {prefix}…) to the recipient named in its target."
    )
}

/// The delivery day as the UTC midnight of the calendar date the date input
/// gave, or the first problem: no date, a date later than `today` (the UTC
/// date of the browser's clock), a date before the export's UTC day, the
/// acknowledgement missing. Every comparison is in UTC days, as the server
/// judges them; the server stays authoritative. A request that fails it is
/// never sent.
pub(super) fn delivery_precheck(
    date: &str,
    today: &str,
    exported_at_micros: i64,
    acknowledged: bool,
) -> Result<i64, &'static str> {
    let day = date_micros(date).ok_or(ENTER_DELIVERY_DATE)?;
    if date_micros(today).is_some_and(|today| day > today) {
        return Err(DELIVERED_IN_FUTURE);
    }
    if day < exported_at_micros.div_euclid(MICROS_PER_DAY) * MICROS_PER_DAY {
        return Err(DELIVERED_BEFORE_EXPORT);
    }
    if !acknowledged {
        return Err(CONFIRM_FILE);
    }
    Ok(day)
}

/// The UTC date of the browser's clock, `YYYY-MM-DD`.
#[cfg(feature = "web")]
fn utc_today() -> String {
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
fn utc_today() -> String {
    "9999-12-31".to_owned()
}

pub(super) fn delivery_request(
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
pub(super) fn delivery_failure(error: &ServerFnError) -> CommandFailure {
    if let ServerFnError::ServerError { message, .. } = error {
        if is_branch_refusal(message) {
            return CommandFailure::Told(message.clone());
        }
    }
    command_failure(error, EXPORT_CHANGED, |message| {
        known_text(&DELIVERY_TEXTS, message)
    })
}

/// The delivery command of the screen, owned by the route component: one
/// statement at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DeliveryState {
    pub(super) attempt: Attempt<HandoffDeliveryRequestWire>,
    /// The last definite refusal and the export it was about.
    pub(super) refusal: Option<(u64, &'static str)>,
    /// The last definite refusal worded by the server (a branch of a chain of
    /// re-deliveries) and the export it was about.
    pub(super) told: Option<(u64, String)>,
}

impl DeliveryState {
    pub(super) fn start(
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
    pub(super) fn recover(&mut self) -> Option<(HandoffDeliveryRequestWire, u64)> {
        self.attempt.recover()
    }

    /// Every definite answer reads the records again, so a refusal like
    /// "already recorded" shows the statement that is recorded.
    pub(super) fn settle(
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

    pub(super) fn affected_by(&self, read: ReadState) -> bool {
        read == ReadState::Denied
            && (!self.attempt.is_clear() || self.refusal.is_some() || self.told.is_some())
    }

    /// Only lost access drops the retained statement.
    pub(super) fn after_read(&mut self, read: ReadState) {
        if read == ReadState::Denied {
            self.attempt.forget();
            self.refusal = None;
            self.told = None;
        }
    }
}

/// Always rendered under the form once the read is in. `unavailable` is the
/// read's statement that it could not read the records: the section says so
/// and never claims that nothing was exported.
#[component]
pub(super) fn RecordsSection(
    records: Vec<HandoffExportRecordWire>,
    total: u64,
    unavailable: bool,
    busy: bool,
    refusal: Option<(u64, &'static str)>,
    told: Option<(u64, String)>,
    ondeliver: EventHandler<(u64, i64)>,
    onprepare: EventHandler<u64>,
) -> Element {
    let more = more_note(records.len(), total);
    let listed = records.clone();
    rsx! {
        section { id: "handoff-records", "data-component": "handoff-records", "aria-labelledby": "handoff-records-heading", class: "mt-8",
            h2 { id: "handoff-records-heading", class: "text-heading", "{RECORDS_HEADING}" }
            p { id: "handoff-records-boundary", "{RECORDS_BOUNDARY}" }
            if unavailable {
                p { id: "handoff-records-unavailable", role: "alert", "{RECORDS_UNAVAILABLE}" }
            } else if records.is_empty() {
                p { id: "handoff-records-empty", "{NO_EXPORTS}" }
            }
            if !records.is_empty() {
                ol { id: "handoff-records-list",
                    for record in records {
                        {
                            let n = record.export;
                            let mine = refusal.filter(|(export, _)| *export == n).map(|(_, text)| text);
                            let told = told.clone().filter(|(export, _)| *export == n).map(|(_, text)| text);
                            let blocked = delivered_sibling(&record, &listed);
                            rsx! { RecordRow { key: "{n}", record, busy, refusal: mine, told, blocked, onprepare, ondeliver } }
                        }
                    }
                }
            }
            if let Some(note) = more {
                p { id: "handoff-records-more", class: "mt-3", "{note}" }
            }
        }
    }
}

#[component]
fn RecordRow(
    record: HandoffExportRecordWire,
    busy: bool,
    refusal: Option<&'static str>,
    told: Option<String>,
    blocked: Option<u64>,
    onprepare: EventHandler<u64>,
    ondeliver: EventHandler<(u64, i64)>,
) -> Element {
    let n = record.export;
    // One alert per record: the server's refusal of the statement.
    let alert = refusal.map(str::to_owned).or(told);
    let chain = chain_lines(&record);
    let offer = can_redeliver(&record);
    // A delivered export always carries its comparison; one that is missing
    // is not assessed, never "no change".
    let comparison = record.delivery.is_some().then(|| {
        record
            .comparison
            .clone()
            .unwrap_or_else(|| HandoffComparisonWire {
                changes: Vec::new(),
                withdrawn_sources: false,
                unavailable: true,
            })
    });
    rsx! {
        li { id: "handoff-record-{n}", class: "mt-4 rounded border border-rule p-3",
            p { id: "handoff-record-{n}-title", class: "font-semibold", "{record_title(&record)}" }
            p { id: "handoff-record-{n}-target", "Target: {record.target}" }
            p { id: "handoff-record-{n}-purpose", class: "whitespace-pre-wrap", "Purpose: {record.purpose}" }
            p { id: "handoff-record-{n}-items", "{record_items(&record)}" }
            p { id: "handoff-record-{n}-sha256", "SHA-256: {record.bundle_sha256}" }
            p { id: "handoff-record-{n}-status", "{record_status(&record)}" }
            for (index, line) in chain.iter().enumerate() {
                p { key: "{index}", id: "handoff-record-{n}-chain-{index}", class: "handoff-chain", "{line}" }
            }
            if let Some(text) = alert {
                p { id: "handoff-record-{n}-delivery-error", role: "alert", "{text}" }
            }
            if let (None, Some(other)) = (&record.delivery, blocked) {
                p { id: "handoff-record-{n}-blocked", class: "handoff-chain", "{blocked_line(other)}" }
            }
            if record.delivery.is_none() && blocked.is_none() {
                DeliveryForm { export: n, exported_at_micros: record.exported_at_micros, bundle_sha256: record.bundle_sha256.clone(), busy, ondeliver }
            }
            if let Some(comparison) = comparison {
                Comparison { export: n, comparison }
            }
            if offer {
                button { id: "handoff-record-{n}-redeliver", r#type: "button", class: "mt-3 rounded border border-rule px-4 py-3",
                    onclick: move |_| onprepare.call(n),
                    "{PREPARE_REDELIVERY}"
                }
            }
        }
    }
}

/// The closed form of one undelivered export. Its fields belong to the row;
/// the request it sends is retained by the route component.
#[component]
fn DeliveryForm(
    export: u64,
    exported_at_micros: i64,
    bundle_sha256: String,
    busy: bool,
    ondeliver: EventHandler<(u64, i64)>,
) -> Element {
    let mut date = use_signal(String::new);
    let mut acknowledged = use_signal(|| false);
    let mut error = use_signal(|| None::<&'static str>);
    let disclosure = delivery_summary(export);
    let ack_text = acknowledgement(&bundle_sha256);
    rsx! {
        details { class: "mt-3 rounded border border-rule p-3",
            summary { "{disclosure}" }
            form { "aria-label": "{disclosure}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let checked = delivery_precheck(date.peek().as_str(), &utc_today(), exported_at_micros, *acknowledged.peek());
                    match checked {
                        Ok(day) => {
                            error.set(None);
                            ondeliver.call((export, day));
                        }
                        Err(text) => error.set(Some(text)),
                    }
                },
                label { r#for: "handoff-delivery-{export}-date", class: "mt-3 block", "{DELIVERED_ON}" }
                input { id: "handoff-delivery-{export}-date", r#type: "date", class: "rounded border border-border-default bg-surface-base p-2",
                    value: "{date}",
                    oninput: move |event| date.set(event.value())
                }
                label { class: "mt-3 block",
                    input { id: "handoff-delivery-{export}-ack", r#type: "checkbox", checked: acknowledged(), "aria-required": "true", "aria-describedby": "handoff-delivery-{export}-help",
                        onchange: move |event: Event<FormData>| acknowledged.set(event.checked())
                    }
                    " {ack_text}"
                }
                p { id: "handoff-delivery-{export}-help", class: "text-ink-soft", "{DELIVERY_HELP}" }
                button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", disabled: busy, "{RECORD_DELIVERY}" }
                if let Some(text) = error() {
                    p { id: "handoff-delivery-{export}-error", role: "alert", class: "mt-2", "{text}" }
                }
            }
        }
    }
}
