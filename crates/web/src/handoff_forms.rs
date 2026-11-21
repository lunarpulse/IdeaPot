// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The state of the external handoff screen (S-10), the topic frame's
//! ([`HandoffState`]): the member's choice of a handoff (the external target,
//! the purpose and the items, each confirmed for external sharing), the shown
//! preview and the request it answers, the export and the delivery
//! statement with their retained requests. All of it outlives a move between
//! the topic's screens and a transient read failure (a failure drops the
//! choice and the preview, as before); the frame sends every request, so a
//! late answer settles the frame's state even after the screen is left, and
//! a coded refusal of the topic clears it, the app layout's kept requests of
//! the topic included.
//!
//! The choice is checked as the server checks it, every field at once in
//! field order, before anything is sent ([`preview_issues`]): the wire's own
//! sentences in the catalog's words. A preview is a read: it records nothing,
//! and only the answer to the newest request of an unchanged choice is
//! shown. Exporting sends exactly the shown preview's request with its
//! digest; an export or delivery statement whose answer was lost keeps its
//! exact request (also in the app layout's
//! [`crate::artifacts::handoff::attempt::HandoffCommands`], so a move to
//! another topic's frame restores it as unknown) until the same request confirms it.
//!
//! Each export's delivery statement is a form of its own on its record row
//! ([`HandoffState::delivery_slot`]): the date and the confirmation are
//! checked together before anything is sent ([`delivery_issues`]); while a
//! statement's outcome is unknown, only the same row, date and confirmation
//! send its exact request again, and its form stays (its inputs refilled
//! from the request after a remount) whatever the read says of the row.
//!
//! A selection is never re-based silently: an item whose version (or a
//! concept's meanings) moved on stays chosen as it was, with its
//! confirmation withdrawn ([`reconcile`]).

use std::collections::BTreeMap;
use std::future::Future;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;

use crate::artifacts::handoff::attempt::{HandoffCommands, ReadState, Settled};
use crate::artifacts::handoff::export::ExportState;
use crate::artifacts::handoff::records::{day_utc, DeliveryState};
use crate::artifacts::handoff::redelivery::{prepare, redelivery_message, Redelivery};
use crate::artifacts::handoff::{relevant, HANDOFF_KINDS};

use crate::form::{FormStatus, Issue, Issues, Landing, OnDemand};
use crate::i18n::Msg;
use crate::topic_frame::{HandoffSnapshot, PanelRead};
use crate::workbench::{date_micros, server_field_name};

/// The id base of the choice form.
pub(crate) const CHOOSE_BASE: &str = "handoff-choose";

// ── Item identity ──────────────────────────────────────────────────────────

/// What an item is, apart from what may move under it: the official record
/// (one per topic), a draft by kind and number, a concept or a relation by
/// its number. A selection is keyed by it, so an item is chosen once.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ItemKey {
    Official,
    Draft(&'static str),
    Concept(u64),
    Relation(u64),
}

pub(crate) fn item_key(item: &HandoffItemWire) -> ItemKey {
    match item {
        HandoffItemWire::OfficialRecord { .. } => ItemKey::Official,
        HandoffItemWire::ArtifactDraft { artifact_kind, .. } => {
            ItemKey::Draft(artifact_kind.as_str())
        }
        HandoffItemWire::Concept { concept, .. } => ItemKey::Concept(*concept),
        HandoffItemWire::Relation { relation, .. } => ItemKey::Relation(*relation),
    }
}

/// The id fragment of a candidate, from public handles only:
/// `official-{n}`, `{kind}-{n}`, `concept-{n}`, `relation-{n}`.
pub(crate) fn item_slug(item: &HandoffItemWire) -> String {
    match item {
        HandoffItemWire::OfficialRecord { official_version } => {
            format!("official-{official_version}")
        }
        HandoffItemWire::ArtifactDraft {
            artifact_kind,
            version,
        } => format!("{}-{version}", artifact_kind.as_str()),
        HandoffItemWire::Concept { concept, .. } => format!("concept-{concept}"),
        HandoffItemWire::Relation { relation, .. } => format!("relation-{relation}"),
    }
}

// ── The member's selection ─────────────────────────────────────────────────

/// One item the member touched: the item exactly as it was chosen or last
/// confirmed, whether it is selected and whether its external sharing is
/// confirmed. An entry with neither is forgotten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pick {
    pub(crate) item: HandoffItemWire,
    pub(crate) selected: bool,
    pub(crate) confirmed: bool,
}

pub(crate) type Picks = BTreeMap<ItemKey, Pick>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Toggle {
    Select,
    Confirm,
}

/// The selection after a new candidate read. An item no longer among the
/// candidates is dropped. An item whose version (or a concept's meanings)
/// moved on stays chosen exactly as it was, with its confirmation withdrawn:
/// nothing is confirmed for the member, and the server answers the next
/// preview with its definite "it changed after you chose it" row instead of
/// the choice silently disappearing.
pub(crate) fn reconcile(picks: &Picks, candidates: &[HandoffCandidateWire]) -> Picks {
    picks
        .iter()
        .filter_map(|(key, pick)| {
            let candidate = candidates
                .iter()
                .find(|candidate| item_key(&candidate.item) == *key)?;
            if candidate.item == pick.item {
                return Some((key.clone(), pick.clone()));
            }
            Some((
                key.clone(),
                Pick {
                    confirmed: false,
                    ..pick.clone()
                },
            ))
        })
        .collect()
}

/// The selection after the member checked or unchecked one box of a
/// candidate. Checking either box takes the candidate's current item; a
/// confirmation given for an earlier item never carries over to it.
pub(crate) fn toggled(
    picks: &Picks,
    candidate: &HandoffItemWire,
    toggle: Toggle,
    on: bool,
) -> Picks {
    let mut next = picks.clone();
    let key = item_key(candidate);
    let mut pick = next.remove(&key).unwrap_or(Pick {
        item: candidate.clone(),
        selected: false,
        confirmed: false,
    });
    if on && pick.item != *candidate {
        pick.item = candidate.clone();
        pick.confirmed = false;
    }
    match toggle {
        Toggle::Select => {
            pick.selected = on;
            // An item that is not chosen has nothing confirmed.
            if !on {
                pick.confirmed = false;
            }
        }
        Toggle::Confirm => pick.confirmed = on,
    }
    if pick.selected || pick.confirmed {
        next.insert(key, pick);
    }
    next
}

/// The selected items of the request, in candidate order.
pub(crate) fn selections(
    picks: &Picks,
    candidates: &[HandoffCandidateWire],
) -> Vec<HandoffSelectionWire> {
    candidates
        .iter()
        .filter_map(|candidate| picks.get(&item_key(&candidate.item)))
        .filter(|pick| pick.selected)
        .map(|pick| HandoffSelectionWire {
            item: pick.item.clone(),
            confirmed: pick.confirmed,
        })
        .collect()
}

/// What the member changed in the choice since the last export request was
/// made, as the member left each field: the overlay a retained request is
/// compared with. Only the member's own input writes it (an edit of the
/// target, the purpose or an item, a re-delivery prepared or left, a
/// preview sent); a read never does, so a candidate read that reconciles
/// the choice (an item moved on, its confirmation withdrawn) or a failed
/// read that drops it is no change of the member's, and a field the member
/// put back to the request's value no longer differs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MemberEdits {
    target: Option<String>,
    purpose: Option<String>,
    redelivers: Option<Option<u64>>,
    /// Each item the member set: chosen (with its confirmation) or not.
    items: BTreeMap<ItemKey, Option<HandoffSelectionWire>>,
    /// The member set the whole selection at once (a preview, a re-delivery
    /// prepared or left): an item it leaves out is not chosen.
    whole: bool,
}

impl MemberEdits {
    /// Whether the member has set nothing.
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The member set the item of `key` as `pick` now is.
    fn item(&mut self, key: ItemKey, pick: Option<&Pick>) {
        let chosen = pick
            .filter(|pick| pick.selected)
            .map(|pick| HandoffSelectionWire {
                item: pick.item.clone(),
                confirmed: pick.confirmed,
            });
        self.items.insert(key, chosen);
    }

    /// The member set the whole choice at once.
    fn choice(
        &mut self,
        target: &str,
        purpose: &str,
        redelivers: Option<u64>,
        items: &[HandoffSelectionWire],
    ) {
        self.target = Some(target.to_owned());
        self.purpose = Some(purpose.to_owned());
        self.redelivers = Some(redelivers);
        self.items = items
            .iter()
            .map(|selection| (item_key(&selection.item), Some(selection.clone())))
            .collect();
        self.whole = true;
    }

    /// Whether what the member set differs from `request`: each field the
    /// member set, compared with the request's (the items by what they are,
    /// whatever their order).
    pub(crate) fn differs(&self, request: &HandoffExportRequestWire) -> bool {
        let requested: BTreeMap<ItemKey, HandoffSelectionWire> = request
            .items
            .iter()
            .map(|selection| (item_key(&selection.item), selection.clone()))
            .collect();
        let items = if self.whole {
            let chosen: BTreeMap<ItemKey, HandoffSelectionWire> = self
                .items
                .iter()
                .filter_map(|(key, chosen)| chosen.clone().map(|chosen| (key.clone(), chosen)))
                .collect();
            chosen != requested
        } else {
            self.items
                .iter()
                .any(|(key, chosen)| chosen.as_ref() != requested.get(key))
        };
        self.target
            .as_ref()
            .is_some_and(|target| *target != request.target)
            || self
                .purpose
                .as_ref()
                .is_some_and(|purpose| *purpose != request.purpose)
            || self
                .redelivers
                .is_some_and(|redelivers| redelivers != request.redelivers)
            || items
    }
}

// ── The rules: the server's limits and wording ─────────────────────────────

/// Control characters in what was typed (before trimming), then the trimmed
/// text's emptiness and its length in characters.
fn check_text(
    raw: &str,
    multiline: bool,
    max_chars: usize,
    wording: [&'static str; 3],
) -> Result<(), &'static str> {
    if ideapot_wire::client_text_has_controls(raw, multiline) {
        return Err(wording[1]);
    }
    let text = raw.trim();
    if text.is_empty() {
        return Err(wording[0]);
    }
    if text.chars().count() > max_chars {
        return Err(wording[2]);
    }
    Ok(())
}

pub(crate) fn check_target(raw: &str) -> Result<(), &'static str> {
    check_text(
        raw,
        false,
        HANDOFF_MAX_TARGET_CHARS,
        HANDOFF_TARGET_MESSAGES,
    )
}

pub(crate) fn check_purpose(raw: &str) -> Result<(), &'static str> {
    check_text(
        raw,
        true,
        HANDOFF_MAX_PURPOSE_CHARS,
        HANDOFF_PURPOSE_MESSAGES,
    )
}

pub(crate) fn check_items(items: &[HandoffSelectionWire]) -> Result<(), &'static str> {
    if items.is_empty() {
        return Err(HANDOFF_NO_ITEMS);
    }
    if items.len() > HANDOFF_MAX_ITEMS {
        return Err(HANDOFF_TOO_MANY_ITEMS);
    }
    let mut keys: Vec<ItemKey> = items.iter().map(|chosen| item_key(&chosen.item)).collect();
    keys.sort();
    if keys.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(HANDOFF_DUPLICATE_ITEM);
    }
    Ok(())
}

/// The catalog's words of a rule the browser checks as the server does (the
/// wire's sentence is its English); any other sentence stays the server's.
pub(crate) fn rule_message(text: &'static str) -> Msg {
    let rules = [
        (HANDOFF_TARGET_MESSAGES[0], Msg::HandoffTargetRequired),
        (HANDOFF_TARGET_MESSAGES[1], Msg::HandoffTargetOneLine),
        (HANDOFF_TARGET_MESSAGES[2], Msg::HandoffTargetTooLong),
        (HANDOFF_PURPOSE_MESSAGES[0], Msg::HandoffPurposeRequired),
        (HANDOFF_PURPOSE_MESSAGES[1], Msg::HandoffPurposeControl),
        (HANDOFF_PURPOSE_MESSAGES[2], Msg::HandoffPurposeTooLong),
        (HANDOFF_NO_ITEMS, Msg::HandoffNoItems),
        (HANDOFF_TOO_MANY_ITEMS, Msg::HandoffTooManyItems),
        (HANDOFF_DUPLICATE_ITEM, Msg::HandoffDuplicateItem),
        (HANDOFF_ENTER_DELIVERY_DATE, Msg::DeliveryDateRequired),
        (HANDOFF_DELIVERED_IN_FUTURE, Msg::DeliveredInFuture),
        (HANDOFF_DELIVERED_BEFORE_EXPORT, Msg::DeliveredBeforeExport),
        (HANDOFF_CONFIRM_FILE, Msg::DeliveryConfirmFile),
    ];
    rules
        .into_iter()
        .find(|(rule, _)| *rule == text)
        .map_or_else(
            || Msg::ServerSentence(text.to_owned()),
            |(_, message)| message,
        )
}

/// A field of the choice form, in screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum HandoffField {
    Target,
    Purpose,
    Items,
}

impl HandoffField {
    /// The id of the field's control (the items' group).
    pub(crate) fn id(self) -> &'static str {
        match self {
            HandoffField::Target => "handoff-choose-target",
            HandoffField::Purpose => "handoff-choose-purpose",
            HandoffField::Items => "handoff-choose-items",
        }
    }

    /// The field a `SERVER_FIELD_ERRORS` key names, if it is one of these.
    fn of_server(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::ARTIFACTS_HANDOFF_TARGET_FIELD => Some(HandoffField::Target),
            crate::machine_text::ARTIFACTS_HANDOFF_PURPOSE_FIELD => Some(HandoffField::Purpose),
            crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD => Some(HandoffField::Items),
            _ => None,
        }
    }
}

/// Every problem of the choice at once, in field order: the target, the
/// purpose, then the items, each with the server's sentence. A choice with
/// any is never sent.
pub(crate) fn preview_issues(
    target: &str,
    purpose: &str,
    items: &[HandoffSelectionWire],
) -> Issues<HandoffField> {
    let mut found = Vec::new();
    if let Err(text) = check_target(target) {
        found.push(Issue {
            field: HandoffField::Target,
            message: rule_message(text),
        });
    }
    if let Err(text) = check_purpose(purpose) {
        found.push(Issue {
            field: HandoffField::Purpose,
            message: rule_message(text),
        });
    }
    if let Err(text) = check_items(items) {
        found.push(Issue {
            field: HandoffField::Items,
            message: rule_message(text),
        });
    }
    Issues::new(found)
}

// ── The delivery statement ─────────────────────────────────────────────────

const MICROS_PER_DAY: i64 = 86_400_000_000;

/// The id base of the delivery statement form of export `export`.
pub(crate) fn delivery_base(export: u64) -> String {
    format!("handoff-delivery-{export}")
}

/// A field of a delivery statement form, in screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DeliveryField {
    Date,
    Confirm,
}

impl DeliveryField {
    /// The id of the field's control in the form of export `export`.
    pub(crate) fn id(self, export: u64) -> String {
        match self {
            DeliveryField::Date => format!("handoff-delivery-{export}-date"),
            DeliveryField::Confirm => format!("handoff-delivery-{export}-ack"),
        }
    }

    /// The field a `SERVER_FIELD_ERRORS` key names, if it is one of these.
    fn of_server(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD => Some(DeliveryField::Date),
            crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_CONFIRM_FIELD => {
                Some(DeliveryField::Confirm)
            }
            _ => None,
        }
    }
}

/// The field a server's refusal of a delivery statement is shown on, if its
/// sentence names one.
pub(crate) fn delivery_refusal_field(text: &str) -> Option<DeliveryField> {
    server_field_name(text, |name| DeliveryField::of_server(name).is_some())
        .and_then(DeliveryField::of_server)
}

/// The delivery day the date input gave: the UTC midnight of its calendar
/// date.
pub(crate) fn delivery_day(date: &str) -> Option<i64> {
    date_micros(date)
}

/// Every problem of a delivery statement at once, in field order, as the
/// server judges them in UTC days: the date (none, later than `today` — the
/// UTC date of the browser's clock — or before the export's UTC day), then
/// the confirmation. A statement with any is never sent; the server stays
/// authoritative.
pub(crate) fn delivery_issues(
    date: &str,
    today: &str,
    exported_at_micros: i64,
    acknowledged: bool,
) -> Issues<DeliveryField> {
    let mut found = Vec::new();
    let date_rule = match delivery_day(date) {
        None => Some(HANDOFF_ENTER_DELIVERY_DATE),
        Some(day) if date_micros(today).is_some_and(|today| day > today) => {
            Some(HANDOFF_DELIVERED_IN_FUTURE)
        }
        Some(day) if day < exported_at_micros.div_euclid(MICROS_PER_DAY) * MICROS_PER_DAY => {
            Some(HANDOFF_DELIVERED_BEFORE_EXPORT)
        }
        Some(_) => None,
    };
    if let Some(text) = date_rule {
        found.push(Issue {
            field: DeliveryField::Date,
            message: rule_message(text),
        });
    }
    if !acknowledged {
        found.push(Issue {
            field: DeliveryField::Confirm,
            message: rule_message(HANDOFF_CONFIRM_FILE),
        });
    }
    Issues::new(found)
}

/// What the member gave in the delivery statement form of one export, its
/// problems and the status line of its last submission that the frame's
/// command does not hold (a count of problems, an edit while unknown).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeliveryDraft {
    pub(crate) date: String,
    pub(crate) acknowledged: bool,
    pub(crate) issues: Issues<DeliveryField>,
    pub(crate) status: Option<FormStatus>,
}

/// The frame's state of one export's delivery statement form.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct DeliverySlot {
    pub(crate) draft: Signal<DeliveryDraft>,
    pub(crate) on_demand: Signal<OnDemand>,
}

/// What the status line of the form of `export` says: the draft's own line
/// first, then an unknown outcome of its statement, then the last definite
/// refusal of it.
pub(crate) fn delivery_status(
    draft: &DeliveryDraft,
    delivery: &DeliveryState,
    export: u64,
) -> Option<ChoiceStatus> {
    if let Some(status) = &draft.status {
        return Some(ChoiceStatus::Form(status.clone()));
    }
    if delivery.unknown_for(export) {
        return Some(ChoiceStatus::Form(FormStatus::Unknown));
    }
    delivery.refusal_for(export).map(ChoiceStatus::Said)
}

/// What the simple view would hide of the handoff state: an export or a
/// delivery statement on its way or without a known result is one unconfirmed
/// request each; otherwise input the member wrote (a change of the choice, a
/// delivery statement's date or confirmation) is one unsent form.
pub(crate) fn held_by_handoff(unconfirmed: u32, unsent: bool) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: u32::from(unconfirmed == 0 && unsent),
        unconfirmed,
    }
}

/// The request exactly as typed: the server trims and checks it again.
/// `redelivers` is the earlier export a re-delivery names.
pub(crate) fn preview_request(
    topic_id: Uuid,
    target: String,
    purpose: String,
    items: Vec<HandoffSelectionWire>,
    redelivers: Option<u64>,
) -> HandoffPreviewRequestWire {
    HandoffPreviewRequestWire {
        topic_id,
        target,
        purpose,
        items,
        redelivers,
    }
}

/// How a preview failed: lost access, a conflict, a failure the server does
/// not word for the member (previewing again is always safe), one of the
/// server's refusals tied to a field, or a re-delivery refusal (it names an
/// export number, so it is the server's exact sentence, accepted only when it
/// is one of the four wordings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreviewFailure {
    Lost,
    Conflict,
    Failed,
    Refused { field: HandoffField, text: String },
    Redelivery(String),
}

pub(crate) fn preview_failure(error: &ServerFnError) -> PreviewFailure {
    let ServerFnError::ServerError { message, .. } = error else {
        return PreviewFailure::Failed;
    };
    if message == crate::machine_text::NOT_FOUND {
        return PreviewFailure::Lost;
    }
    if message == crate::machine_text::CONFLICT {
        return PreviewFailure::Conflict;
    }
    if let Some(text) = redelivery_message(message) {
        return PreviewFailure::Redelivery(text);
    }
    server_field_name(message, |name| HandoffField::of_server(name).is_some())
        .and_then(HandoffField::of_server)
        .map_or(PreviewFailure::Failed, |field| PreviewFailure::Refused {
            field,
            text: message.clone(),
        })
}

// ── The frame's state ──────────────────────────────────────────────────────

/// A result, the exact request it answers (an export sends exactly that
/// request with the result's digest) and the cursor of the last relevant
/// change of this topic seen when its preview was started: a later relevant
/// change (never a global resync, an access recheck or a delivery, which
/// change nothing it was judged on) marks it stale.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shown {
    pub(crate) preview: HandoffPreviewWire,
    pub(crate) request: HandoffPreviewRequestWire,
    pub(crate) under: Option<String>,
}

/// What the status line of the choice form or of a delivery statement form
/// says: a form status, or a sentence of the preview's or of the server's
/// (shown as the form's refusal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChoiceStatus {
    Form(FormStatus),
    Said(Msg),
}

/// Where the focus goes once an answer is drawn while the screen is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandoffFocus {
    /// The preview's result (`section#handoff-result`).
    Preview,
    /// The export's result (`section#handoff-export-result`).
    Export,
}

impl HandoffFocus {
    pub(crate) fn element_id(self) -> &'static str {
        match self {
            HandoffFocus::Preview => "handoff-result",
            HandoffFocus::Export => "handoff-export-result",
        }
    }
}

/// A preview the frame sends: the state it settles, the request, the
/// choice's sequence number when it was sent and the relevant change it was
/// judged under.
type PreviewSend = (HandoffState, HandoffPreviewRequestWire, u64, Option<String>);
type ExportSend = (HandoffState, HandoffExportRequestWire, u64);
type DeliverySend = (HandoffState, HandoffDeliveryRequestWire, u64);

/// The topic frame's state of the external handoff (see the module doc).
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct HandoffState {
    topic: Option<Uuid>,
    pub(crate) picks: Signal<Picks>,
    pub(crate) target: Signal<String>,
    pub(crate) purpose: Signal<String>,
    /// Set while the choice is a re-delivery of an earlier export.
    pub(crate) redelivery: Signal<Option<Redelivery>>,
    pub(crate) shown: Signal<Option<Shown>>,
    pub(crate) issues: Signal<Issues<HandoffField>>,
    pub(crate) status: Signal<Option<ChoiceStatus>>,
    /// Raised by every edit and every preview: only the answer to the newest
    /// request of an unchanged choice is shown.
    sequence: Signal<u64>,
    pub(crate) pending: Signal<bool>,
    /// Preview reads the frame has sent whose answers it has not consumed,
    /// including reads whose display was cancelled by an edit.
    pub(crate) preview_in_flight: Signal<u64>,
    /// The member's own changes of the choice since the last export request
    /// was made ([`MemberEdits`]); sending a request clears them, and so
    /// does a coded refusal of the topic. A failed read or a candidate read
    /// never touches them.
    member_edits: Signal<MemberEdits>,
    /// Whether the choice form is open.
    pub(crate) choose: Signal<OnDemand>,
    /// The cursor of the newest notification of this topic whose kind can
    /// change what a preview is judged on.
    pub(crate) last_relevant: Signal<Option<String>>,
    pub(crate) export: Signal<ExportState>,
    pub(crate) delivery: Signal<DeliveryState>,
    /// Each export's delivery statement form, by export number, made when
    /// first drawn or restored.
    delivery_forms: Signal<BTreeMap<u64, DeliverySlot>>,
    /// Where a recorded delivery statement's focus waits for the read that
    /// shows it: the handoff screen's, since a statement's form may go once
    /// it is settled while the screen stays.
    pub(crate) delivery_landing: Signal<OnDemand>,
    /// The frame's scope, which owns every delivery form's state.
    owner: ScopeId,
    /// The result the focus goes to once it is drawn (only while the screen
    /// is shown).
    pub(crate) focus: Signal<Option<HandoffFocus>>,
    /// Whether the handoff screen is mounted.
    pub(crate) screen: Signal<bool>,
    /// The read-again generation last seen.
    applied_reload: Signal<Option<u64>>,
    commands: HandoffCommands,
    /// The frame's handoff revision: a settled command reads the handoff
    /// again.
    revision: Signal<u64>,
    send_preview: Callback<PreviewSend>,
    send_export: Callback<ExportSend>,
    send_delivery: Callback<DeliverySend>,
}

/// The handoff state, created once per topic by the topic frame; its
/// requests go to the server functions.
pub(crate) fn use_handoff_state(topic_id: String, revision: Signal<u64>) -> HandoffState {
    use crate::artifacts::handoff::{confirm_handoff_delivery, export_handoff, preview_handoff};
    use_handoff_state_from(
        topic_id,
        revision,
        preview_handoff,
        export_handoff,
        confirm_handoff_delivery,
    )
}

/// [`use_handoff_state`] with the requests it makes (the tests stand in for
/// the server). The unresolved requests the app layout kept for the topic
/// are restored (one on its way when the previous frame went is unknown now).
pub(crate) fn use_handoff_state_from<P, PF, E, EF, D, DF>(
    topic_id: String,
    revision: Signal<u64>,
    preview: P,
    export: E,
    deliver: D,
) -> HandoffState
where
    P: Fn(HandoffPreviewRequestWire) -> PF + Copy + 'static,
    PF: Future<Output = Result<HandoffPreviewWire, ServerFnError>> + 'static,
    E: Fn(HandoffExportRequestWire) -> EF + Copy + 'static,
    EF: Future<Output = Result<HandoffExportReceiptWire, ServerFnError>> + 'static,
    D: Fn(HandoffDeliveryRequestWire) -> DF + Copy + 'static,
    DF: Future<Output = Result<HandoffDeliveryReceiptWire, ServerFnError>> + 'static,
{
    let topic = Uuid::parse_str(&topic_id).ok();
    let commands = use_context::<HandoffCommands>();
    let restored = use_hook(|| commands.restore(topic));
    let export_state = {
        let restored = restored.export.clone();
        use_signal(move || ExportState {
            attempt: restored,
            outcome: None,
            edited: false,
        })
    };
    let delivery_state = use_signal(move || DeliveryState {
        attempt: restored.delivery,
        refusal: None,
        told: None,
    });
    let send_preview = use_callback(move |(state, request, mine, under): PreviewSend| {
        spawn(async move {
            let result = preview(request.clone()).await;
            state.previewed(mine, request, under, result);
        });
    });
    let send_export = use_callback(move |(state, request, generation): ExportSend| {
        spawn(async move {
            let result = export(request).await;
            let mut exported = state.export;
            let settled = exported.write().settle(generation, result);
            state.settled(settled);
            // Every recorded export lands on its result, the bytes or the
            // record's number alone (a retry that found it recorded earlier).
            if settled == (Settled::Definite { refresh: true }) {
                state.land(HandoffFocus::Export);
            }
        });
    });
    let send_delivery = use_callback(move |(state, request, generation): DeliverySend| {
        spawn(async move {
            let export = request.export;
            let result = deliver(request).await;
            let delivered = result.is_ok();
            let mut delivery = state.delivery;
            let settled = delivery.write().settle(generation, result);
            state.delivery_settled(export, settled, delivered);
            state.settled(settled);
        });
    });
    let state = HandoffState {
        topic,
        picks: use_signal(Picks::new),
        target: use_signal(String::new),
        purpose: use_signal(String::new),
        redelivery: use_signal(|| None),
        shown: use_signal(|| None),
        issues: use_signal(Issues::default),
        status: use_signal(|| None),
        sequence: use_signal(|| 0),
        pending: use_signal(|| false),
        preview_in_flight: use_signal(|| 0),
        member_edits: use_signal(MemberEdits::default),
        choose: use_signal(OnDemand::default),
        last_relevant: use_signal(|| None),
        export: export_state,
        delivery: delivery_state,
        delivery_forms: use_signal(BTreeMap::new),
        delivery_landing: use_signal(OnDemand::default),
        owner: dioxus::core::current_scope_id(),
        focus: use_signal(|| None),
        screen: use_signal(|| false),
        applied_reload: use_signal(|| None),
        commands,
        revision,
        send_preview,
        send_export,
        send_delivery,
    };
    crate::work_mode::use_held_input(move || state.held());
    // A statement restored unresolved reopens its row's form with the date
    // and the confirmation of its exact request.
    use_hook(|| {
        let kept = state.delivery.peek().attempt.retained.clone();
        if let Some(request) = kept {
            state.restore_delivery_form(&request);
        }
    });
    // A relevant change of this topic marks a shown preview stale, and the
    // exported bytes are shown only until something they were judged on may
    // have changed: whichever screen is shown.
    let live = try_use_context::<crate::live_updates::LiveState>();
    use_effect(move || {
        let Some(live) = live else {
            return;
        };
        let notification = live.notification.read().clone();
        let Some(notification) = notification else {
            return;
        };
        if relevant(&notification, &topic_id, HANDOFF_KINDS) {
            let mut last = state.last_relevant;
            if *last.peek() != Some(notification.cursor.clone()) {
                last.set(Some(notification.cursor));
            }
            if state.export_shows_bytes() {
                let mut export = state.export;
                export.write().topic_changed();
            }
        }
    });
    state
}

/// The frame's watch on its handoff read, whichever screen is shown: a new
/// candidate read reconciles the choice, a failed read drops the choice, the
/// preview and the exported bytes (never a retained request), and an
/// explicit read again replaces the exported bytes with the record's number.
pub(crate) fn use_handoff_reload(state: HandoffState, read: PanelRead<HandoffSnapshot>) {
    use_effect(move || {
        let failed = read.failed();
        let snapshot = read.snapshot();
        if failed {
            state.after_failed_read();
            return;
        }
        if let Some(snapshot) = snapshot {
            state.after_read(&snapshot.data.items);
            state.observe_reload(snapshot.reload);
        }
    });
}

/// A handoff state for a test frame of `topic_id`: the app layout's store is
/// provided by the calling component, and no request ever answers.
#[cfg(test)]
pub(crate) fn use_idle_handoff(topic_id: String) -> HandoffState {
    crate::artifacts::handoff::use_handoff_commands_provider();
    use_handoff_state_from(
        topic_id,
        use_signal(|| 0_u64),
        |_: HandoffPreviewRequestWire| {
            std::future::pending::<Result<HandoffPreviewWire, ServerFnError>>()
        },
        |_: HandoffExportRequestWire| {
            std::future::pending::<Result<HandoffExportReceiptWire, ServerFnError>>()
        },
        |_: HandoffDeliveryRequestWire| {
            std::future::pending::<Result<HandoffDeliveryReceiptWire, ServerFnError>>()
        },
    )
}

impl HandoffState {
    fn keep(self) {
        self.commands.keep(
            self.topic,
            &self.export.peek().attempt,
            &self.delivery.peek().attempt,
        );
    }

    fn export_shows_bytes(self) -> bool {
        self.export.peek().shows_bytes()
    }

    /// Asks for the focus to go to `focus` once it is drawn, if the screen
    /// is there to land on.
    fn land(self, focus: HandoffFocus) {
        if *self.screen.peek() {
            let mut wanted = self.focus;
            wanted.set(Some(focus));
        }
    }

    /// Any edit makes the request differ from the one a result belongs to:
    /// the result goes and a preview still on its way is discarded; a count
    /// of problems follows the problems left, any other line goes.
    fn edited(self, field: HandoffField) {
        let mut sequence = self.sequence;
        sequence += 1;
        if *self.pending.peek() {
            let mut pending = self.pending;
            pending.set(false);
        }
        if self.shown.peek().is_some() {
            let mut shown = self.shown;
            shown.set(None);
        }
        let mut issues = self.issues;
        if issues.peek().message_of(field).is_some() {
            issues.write().clear(field);
        }
        let left = issues.peek().len();
        let next = match &*self.status.peek() {
            Some(ChoiceStatus::Form(FormStatus::Invalid(_))) if left > 0 => {
                Some(ChoiceStatus::Form(FormStatus::Invalid(left)))
            }
            _ => None,
        };
        if *self.status.peek() != next {
            let mut status = self.status;
            status.set(next);
        }
    }

    pub(crate) fn set_target(self, text: String) {
        let mut edits = self.member_edits;
        edits.write().target = Some(text.clone());
        let mut target = self.target;
        target.set(text);
        self.edited(HandoffField::Target);
    }

    pub(crate) fn set_purpose(self, text: String) {
        let mut edits = self.member_edits;
        edits.write().purpose = Some(text.clone());
        let mut purpose = self.purpose;
        purpose.set(text);
        self.edited(HandoffField::Purpose);
    }

    pub(crate) fn toggle(self, item: &HandoffItemWire, toggle: Toggle, on: bool) {
        let next = toggled(&self.picks.peek(), item, toggle, on);
        let key = item_key(item);
        let mut edits = self.member_edits;
        edits.write().item(key.clone(), next.get(&key));
        let mut picks = self.picks;
        picks.set(next);
        self.edited(HandoffField::Items);
    }

    /// Lost access or a failed read: no protected item, choice or result
    /// stays on screen.
    pub(crate) fn forget_shown(self) {
        if *self.pending.peek() {
            let mut pending = self.pending;
            pending.set(false);
            let mut sequence = self.sequence;
            sequence += 1;
        }
        if !self.picks.peek().is_empty() {
            let mut picks = self.picks;
            picks.set(Picks::new());
        }
        // A re-delivery's target and purpose go with it: a later preview must
        // never turn into an unlinked handoff to the same target unnoticed.
        if self.redelivery.peek().is_some() {
            let (mut redelivery, mut target, mut purpose) =
                (self.redelivery, self.target, self.purpose);
            redelivery.set(None);
            target.set(String::new());
            purpose.set(String::new());
        }
        if self.shown.peek().is_some() {
            let mut shown = self.shown;
            shown.set(None);
        }
    }

    /// The choice after a candidate read the frame applied.
    fn after_read(self, candidates: &[HandoffCandidateWire]) {
        let next = reconcile(&self.picks.peek(), candidates);
        if *self.picks.peek() != next {
            let mut picks = self.picks;
            picks.set(next);
        }
    }

    /// A read that failed without saying the topic is gone.
    fn after_failed_read(self) {
        self.forget_shown();
        if self.export.peek().affected_by(ReadState::Failed) {
            let mut export = self.export;
            export.write().after_read(ReadState::Failed);
            self.keep();
        }
    }

    /// An explicit read again (its generation): the exported bytes become the
    /// record's number, and a refusal or conflict of the last preview is no
    /// longer said; every retained request stays.
    pub(crate) fn observe_reload(self, generation: u64) {
        let seen = *self.applied_reload.peek();
        if seen == Some(generation) {
            return;
        }
        let mut applied = self.applied_reload;
        applied.set(Some(generation));
        if seen.is_none() {
            return;
        }
        if self.export_shows_bytes() {
            let mut export = self.export;
            export.write().topic_changed();
        }
        let refused = matches!(
            &*self.status.peek(),
            Some(ChoiceStatus::Said(_) | ChoiceStatus::Form(FormStatus::Rejected(_)))
        );
        if refused {
            let mut status = self.status;
            status.set(None);
            let mut issues = self.issues;
            issues
                .write()
                .retain(|issue| !matches!(issue.message, Msg::ServerSentence(_)));
        }
    }

    /// Previews the choice against the candidates of `data`: every problem
    /// at once (the first field's id is returned for the focus and nothing is
    /// sent), else the request goes.
    pub(crate) fn preview(self, data: &HandoffCandidatesWire) -> Option<HandoffField> {
        let topic = self.topic?;
        let items = selections(&self.picks.peek(), &data.items);
        let target = self.target.peek().clone();
        let purpose = self.purpose.peek().clone();
        let mut sequence = self.sequence;
        sequence += 1;
        let mine = *sequence.peek();
        let (mut shown, mut pending, mut issues, mut status) =
            (self.shown, self.pending, self.issues, self.status);
        shown.set(None);
        let found = preview_issues(&target, &purpose, &items);
        if let Some(first) = found.first() {
            let field = first.field;
            pending.set(false);
            status.set(Some(ChoiceStatus::Form(FormStatus::Invalid(found.len()))));
            issues.set(found);
            return Some(field);
        }
        issues.set(Issues::none());
        status.set(None);
        pending.set(true);
        let under = self.last_relevant.peek().clone();
        let redelivers = self.redelivery.peek().as_ref().map(|mode| mode.previous);
        let request = preview_request(topic, target, purpose, items, redelivers);
        // Previewing is the member's choice of this bundle as a whole.
        let mut edits = self.member_edits;
        edits.write().choice(
            &request.target,
            &request.purpose,
            request.redelivers,
            &request.items,
        );
        let mut in_flight = self.preview_in_flight;
        in_flight += 1;
        self.send_preview.call((self, request, mine, under));
        None
    }

    /// The answer to the preview sent as `mine`: shown only when it answers
    /// the newest request of an unchanged choice.
    fn previewed(
        self,
        mine: u64,
        request: HandoffPreviewRequestWire,
        under: Option<String>,
        result: Result<HandoffPreviewWire, ServerFnError>,
    ) {
        let mut in_flight = self.preview_in_flight;
        in_flight -= 1;
        if *self.sequence.peek() != mine {
            return;
        }
        let (mut pending, mut shown, mut status, mut issues) =
            (self.pending, self.shown, self.status, self.issues);
        pending.set(false);
        match result {
            Ok(preview) => {
                shown.set(Some(Shown {
                    preview,
                    request,
                    under,
                }));
                self.land(HandoffFocus::Preview);
            }
            Err(error) => match preview_failure(&error) {
                // The topic may be gone: the handoff read says so.
                PreviewFailure::Lost => {
                    let mut revision = self.revision;
                    revision += 1;
                }
                PreviewFailure::Conflict => {
                    status.set(Some(ChoiceStatus::Said(Msg::PreviewConflict)));
                }
                PreviewFailure::Failed => {
                    status.set(Some(ChoiceStatus::Said(Msg::PreviewFailed)));
                }
                PreviewFailure::Refused { field, text } => {
                    issues.set(Issues::new(vec![Issue {
                        field,
                        message: Msg::ServerSentence(text.clone()),
                    }]));
                    status.set(Some(ChoiceStatus::Form(FormStatus::Rejected(text))));
                }
                PreviewFailure::Redelivery(text) => {
                    status.set(Some(ChoiceStatus::Form(FormStatus::Rejected(text))));
                }
            },
        }
    }

    /// `Export bundle`: the retained request again while its outcome is
    /// unknown (whether or not a preview is shown), unless the member has
    /// since changed the choice and it now differs from that request (then
    /// nothing is sent and the status line says why); else a new export of
    /// the shown preview.
    ///
    /// A change the member did not make is no reason to refuse the resend:
    /// a candidate read that moved an item on (its confirmation withdrawn by
    /// [`reconcile`]) or a failed read that dropped the choice leaves the
    /// retained request as the member's last choice, and the server judges
    /// it again when it is sent.
    pub(crate) fn export(self) {
        let mut export = self.export;
        let sent = if export.peek().attempt.unknown {
            if self.differs_from_retained() {
                if !export.peek().edited {
                    export.write().edited = true;
                }
                return;
            }
            export.write().recover()
        } else {
            let shown = self.shown.peek().clone();
            export.write().start(shown.as_ref())
        };
        self.keep();
        if let Some((request, generation)) = sent {
            // The choice on screen is the request now (or back to it).
            let mut edits = self.member_edits;
            if *edits.peek() != MemberEdits::default() {
                edits.set(MemberEdits::default());
            }
            self.send_export.call((self, request, generation));
        }
    }

    /// Whether what the member changed since the retained export request was
    /// made differs from that request now. A change the member did not make
    /// (a frame remounted with nothing chosen, a choice a read reconciled or
    /// dropped) never counts, nor does a field the member put back.
    fn differs_from_retained(self) -> bool {
        let export = self.export.peek();
        export
            .attempt
            .retained
            .as_ref()
            .is_some_and(|request| self.member_edits.peek().differs(request))
    }

    /// The state of the delivery statement form of export `export`, made
    /// when first asked for (it lives with the frame).
    pub(crate) fn delivery_slot(self, export: u64) -> DeliverySlot {
        if let Some(slot) = self.kept_delivery_slot(export) {
            return slot;
        }
        let slot = DeliverySlot {
            draft: Signal::new_in_scope(DeliveryDraft::default(), self.owner),
            on_demand: Signal::new_in_scope(OnDemand::default(), self.owner),
        };
        let mut forms = self.delivery_forms;
        forms.write().insert(export, slot);
        slot
    }

    /// The state of the form of export `export`, if one was ever made (a
    /// form no longer offered still says its success sentence).
    pub(crate) fn kept_delivery_slot(self, export: u64) -> Option<DeliverySlot> {
        self.delivery_forms.peek().get(&export).copied()
    }

    /// A statement restored unresolved: its row's form opens with the date
    /// and the confirmation of its exact request.
    fn restore_delivery_form(self, request: &HandoffDeliveryRequestWire) {
        let slot = self.delivery_slot(request.export);
        let (mut draft, mut on_demand) = (slot.draft, slot.on_demand);
        draft.set(DeliveryDraft {
            date: day_utc(request.delivered_on_micros),
            acknowledged: request.acknowledged,
            ..DeliveryDraft::default()
        });
        on_demand.write().opened();
    }

    /// An edit of the form of `export`: what `edit` changed has no problem
    /// any more, and a count of problems follows the problems left.
    fn delivery_edited(self, export: u64, edit: impl FnOnce(&mut DeliveryDraft)) {
        let mut draft = self.delivery_slot(export).draft;
        let mut draft = draft.write();
        edit(&mut draft);
        if matches!(draft.status, Some(FormStatus::Invalid(_))) {
            draft.status =
                (!draft.issues.is_empty()).then(|| FormStatus::Invalid(draft.issues.len()));
        }
    }

    pub(crate) fn set_delivery_date(self, export: u64, text: String) {
        self.delivery_edited(export, |draft| {
            draft.date = text;
            draft.issues.clear(DeliveryField::Date);
        });
    }

    pub(crate) fn set_delivery_acknowledged(self, export: u64, on: bool) {
        self.delivery_edited(export, |draft| {
            draft.acknowledged = on;
            draft.issues.clear(DeliveryField::Confirm);
        });
    }

    /// Submits the delivery statement form of export `export`
    /// (`exported_at_micros` is the export's time, `today` the browser's UTC
    /// date). While a statement's outcome is unknown, its exact request is
    /// sent again only for the same row, date and confirmation, and a changed
    /// input sends nothing; otherwise every problem is found before anything
    /// is sent. Returns the field the focus goes to.
    pub(crate) fn submit_delivery(
        self,
        export: u64,
        exported_at_micros: i64,
        today: &str,
    ) -> Option<DeliveryField> {
        let topic = self.topic?;
        let mut draft = self.delivery_slot(export).draft;
        let given = draft.peek().clone();
        let attempt = self.delivery.peek().attempt.clone();
        // One statement at a time: another export's statement on its way or
        // unconfirmed is answered or confirmed first (the form says so).
        if attempt.pending || self.delivery.peek().blocked_for(export).is_some() {
            return None;
        }
        let mut delivery = self.delivery;
        let sent = if attempt.unknown {
            let same = attempt.retained.as_ref().is_some_and(|request| {
                request.export == export
                    && given.acknowledged
                    && delivery_day(&given.date) == Some(request.delivered_on_micros)
            });
            if !same {
                draft.write().status = Some(FormStatus::UnconfirmedEdited);
                return None;
            }
            delivery.write().recover()
        } else {
            let found = delivery_issues(&given.date, today, exported_at_micros, given.acknowledged);
            if let Some(first) = found.first() {
                let field = first.field;
                let mut draft = draft.write();
                draft.status = Some(FormStatus::Invalid(found.len()));
                draft.issues = found;
                return Some(field);
            }
            let day = delivery_day(&given.date)?;
            delivery.write().start(topic, export, day)
        };
        {
            let mut draft = draft.write();
            draft.issues = Issues::none();
            draft.status = None;
        }
        self.keep();
        if let Some((request, generation)) = sent {
            self.send_delivery.call((self, request, generation));
        }
        None
    }

    /// A definite answer to the statement of `export`: a recorded one closes
    /// its form, clears it and asks for the focus to land on the row once the
    /// read shows the delivery; a refusal is said on the form's status line
    /// and on the field its sentence names. Any other answer leaves the form.
    fn delivery_settled(self, export: u64, settled: Settled, delivered: bool) {
        if settled != (Settled::Definite { refresh: true }) {
            return;
        }
        let slot = self.delivery_slot(export);
        let (mut draft, mut on_demand) = (slot.draft, slot.on_demand);
        if delivered {
            let landing = Landing::HandoffDelivered { export };
            draft.set(DeliveryDraft::default());
            {
                // The form closes and says so; the focus waits on the
                // screen, which stays while this form may go.
                let mut on_demand = on_demand.write();
                on_demand.committed(landing.clone());
                on_demand.focus_applied();
            }
            let mut screen_landing = self.delivery_landing;
            screen_landing.write().committed(landing);
            return;
        }
        let field = match self.delivery.peek().refusal_for(export) {
            Some(Msg::ServerSentence(text)) => delivery_refusal_field(&text).map(|field| {
                (
                    field,
                    Issue {
                        field,
                        message: Msg::ServerSentence(text),
                    },
                )
            }),
            _ => None,
        };
        let mut draft = draft.write();
        draft.status = None;
        match field {
            Some((field, issue)) => {
                draft.issues = Issues::new(vec![issue]);
                if *self.screen.peek() {
                    crate::section_scroll::focus_field_when_drawn(&field.id(export));
                }
            }
            None => draft.issues = Issues::none(),
        }
    }

    /// What a settled command asks of the frame: lost access reads the
    /// handoff again (it refuses the frame), a definite answer that changed
    /// the records reads them again.
    fn settled(self, settled: Settled) {
        self.keep();
        match settled {
            Settled::Lost | Settled::Definite { refresh: true } => {
                let mut revision = self.revision;
                revision += 1;
            }
            Settled::Ignored | Settled::Unknown | Settled::Definite { refresh: false } => {}
        }
    }

    /// Opens the choice as a re-delivery of an earlier, delivered export: the
    /// earlier items that are still candidates are chosen again (at their
    /// current versions, none of them confirmed), the target is the earlier
    /// one and the purpose its earlier text.
    pub(crate) fn prepare(self, previous: u64, data: &HandoffCandidatesWire) {
        let prepared = data
            .records
            .iter()
            .find(|record| record.export == previous)
            .and_then(|record| prepare(record, &data.items));
        let mut choose = self.choose;
        if !choose.peek().open {
            choose.write().opened();
        }
        let Some(prepared) = prepared else {
            let mut status = self.status;
            status.set(Some(ChoiceStatus::Said(Msg::PrepareStale)));
            return;
        };
        let (mut picks, mut target, mut purpose, mut redelivery) =
            (self.picks, self.target, self.purpose, self.redelivery);
        let selected: Vec<HandoffSelectionWire> = prepared
            .picks
            .values()
            .filter(|pick| pick.selected)
            .map(|pick| HandoffSelectionWire {
                item: pick.item.clone(),
                confirmed: pick.confirmed,
            })
            .collect();
        let mut edits = self.member_edits;
        edits.write().choice(
            &prepared.target,
            &prepared.purpose,
            Some(prepared.redelivery.previous),
            &selected,
        );
        picks.set(prepared.picks);
        target.set(prepared.target);
        purpose.set(prepared.purpose);
        redelivery.set(Some(prepared.redelivery));
        let mut issues = self.issues;
        issues.set(Issues::none());
        let mut status = self.status;
        status.set(None);
        self.edited(HandoffField::Target);
    }

    /// Leaves re-delivery mode and clears what it filled in.
    pub(crate) fn cancel_redelivery(self) {
        let (mut picks, mut target, mut purpose, mut redelivery) =
            (self.picks, self.target, self.purpose, self.redelivery);
        let mut edits = self.member_edits;
        edits.write().choice("", "", None, &[]);
        redelivery.set(None);
        picks.set(Picks::new());
        target.set(String::new());
        purpose.set(String::new());
        self.edited(HandoffField::Target);
    }

    /// What a coded refusal of the topic does: nothing protected stays, the
    /// app layout's kept requests of the topic go too, and an answer still on
    /// its way belongs to the generation before.
    pub(crate) fn reset(self) {
        let mut sequence = self.sequence;
        sequence += 1;
        let (mut picks, mut target, mut purpose, mut redelivery) =
            (self.picks, self.target, self.purpose, self.redelivery);
        picks.set(Picks::new());
        target.set(String::new());
        purpose.set(String::new());
        redelivery.set(None);
        let (mut shown, mut issues, mut status, mut pending) =
            (self.shown, self.issues, self.status, self.pending);
        shown.set(None);
        issues.set(Issues::none());
        status.set(None);
        pending.set(false);
        let mut choose = self.choose;
        choose.set(OnDemand::default());
        let mut focus = self.focus;
        focus.set(None);
        let mut edits = self.member_edits;
        edits.set(MemberEdits::default());
        let mut delivery_landing = self.delivery_landing;
        let away = delivery_landing.peek().away;
        delivery_landing.set(OnDemand {
            away,
            ..OnDemand::default()
        });
        if self.export.peek().affected_by(ReadState::Denied) {
            let mut export = self.export;
            export.write().after_read(ReadState::Denied);
        }
        if self.delivery.peek().affected_by(ReadState::Denied) {
            let mut delivery = self.delivery;
            delivery.write().after_read(ReadState::Denied);
        }
        let forms: Vec<DeliverySlot> = self.delivery_forms.peek().values().copied().collect();
        for slot in forms {
            let (mut draft, mut on_demand) = (slot.draft, slot.on_demand);
            draft.set(DeliveryDraft::default());
            on_demand.set(OnDemand::default());
        }
        self.commands.clear(self.topic);
    }
}

impl HandoffState {
    /// What the simple view would hide of this state (see [`held_by_handoff`]).
    fn held(self) -> crate::work_mode::Held {
        let unconfirmed = u32::from(self.export.read().attempt.busy())
            + u32::from(self.delivery.read().attempt.busy());
        let written = !self.member_edits.read().is_empty()
            || self.delivery_forms.read().values().any(|slot| {
                let draft = slot.draft.read();
                !draft.date.is_empty() || draft.acknowledged
            });
        held_by_handoff(unconfirmed, written)
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
