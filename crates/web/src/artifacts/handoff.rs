// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 external handoff: a current topic member chooses an external target,
//! a purpose and the items an external agent would receive, confirms external
//! sharing item by item, and previews the deterministic JSON bundle with what
//! is included and why the rest is not. A preview is a read: nothing is
//! recorded, and a lost response is answered by previewing again. Exporting
//! the shown preview and stating a delivery are the two recording commands
//! (`export`, `records`); each keeps its exact retained request in this
//! route component until the server settles it (`attempt`).
//!
//! Items are named by their public handles and versions only. A concept
//! carries the `(meaning, version)` list of the read it was chosen or
//! confirmed under; a later read never re-bases it silently: when the
//! meanings moved on, the confirmation is withdrawn and the member confirms
//! again (which takes the current list) or the server reports it stale.
//!
//! Retained state never outlives access: a "not found" from any read or
//! command drops the candidates, the selection, the result, the export
//! records, the exported bytes and every retained request at once, and a
//! read that fails to refresh shows no candidate or record as if current
//! and drops the selection, the result and the exported bytes too. A preview
//! result belongs to exactly the request that produced it: a response that
//! arrives after an edit or after a newer preview started is discarded, and
//! any edit removes the result. A live change after the result only marks it
//! with a banner.
mod attempt;
mod compare;
mod export;
mod records;
mod redelivery;

use crate::command::CONFLICT;
use crate::workbench::utc;
pub(crate) use attempt::use_handoff_commands_provider;
use attempt::{read_state, visible, HandoffCommands, ReadState, Recovery, Settled};
use dioxus::prelude::*;
use export::{
    export_gate, ExportArea, ExportOutcome, ExportOutcomeView, ExportState, EXPORT_UNKNOWN,
    RETRY_EXPORT,
};
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;
use ideapot_wire::{ChangeKind, ChangeNotificationWire};
use records::{DeliveryState, RecordsSection, DELIVERY_UNKNOWN, RETRY_DELIVERY};
use redelivery::{
    prepare, redelivery_message, Compared, Redelivery, RedeliveryNotice, PREPARE_STALE,
};
use std::collections::BTreeMap;

/// `Topic` moves the topic version and removes members; `Agreement` changes
/// the official record and its reconsiderations; `Claim`, `Material`,
/// `Share` and `ClientRelay` change the inputs and what every member can
/// see; `Artifact` changes the drafts; `Concept` changes concepts, meanings
/// and relations.
const HANDOFF_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Agreement,
    ChangeKind::Claim,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
    ChangeKind::Concept,
];

/// What the candidate and record read is read again for: everything that
/// can change a candidate (`HANDOFF_KINDS`) and `Delivery`, which changes
/// only the records. A delivery never marks a preview stale.
const REFRESH_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Agreement,
    ChangeKind::Claim,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
    ChangeKind::Concept,
    ChangeKind::Delivery,
];

/// The handoff records of a topic; an attention link opens one record
/// (`handoff-record-{n}`) of it.
pub(crate) fn handoff_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/handoff")
}

/// A notification of this topic of one of `kinds`.
fn relevant(notification: &ChangeNotificationWire, topic_id: &str, kinds: &[ChangeKind]) -> bool {
    notification
        .topic_id
        .is_some_and(|id| id.to_string() == topic_id)
        && kinds.contains(&notification.kind)
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::HandoffService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::HandoffService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.clock_port.clone(),
    ))
}

/// Unreflected candidate read for server tests.
#[cfg(feature = "server")]
pub async fn read_handoff_candidates(
    topic_id: String,
) -> Result<HandoffCandidatesWire, ServerFnError> {
    let viewer = crate::artifacts::viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .candidates_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_handoff_candidates_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<HandoffCandidatesWire>, ServerFnError> {
    let viewer = crate::artifacts::viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .candidates_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording. Records nothing.
#[server]
pub async fn preview_handoff(
    request: HandoffPreviewRequestWire,
) -> Result<HandoffPreviewWire, ServerFnError> {
    let viewer = crate::artifacts::viewer().await?;
    service()?
        .preview(viewer, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}

#[cfg(feature = "server")]
fn handoff_ports() -> Result<ideapot_application::HandoffPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::HandoffPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        access: state
            .topic_access
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        content: state
            .topic_content
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// Records an export of the previewed bundle and returns its bytes. A
/// missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn export_handoff(
    request: HandoffExportRequestWire,
) -> Result<HandoffExportReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let receipt = ideapot_application::export_handoff(
        &handoff_ports()?,
        &principal,
        ideapot_application::ExportHandoffRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            target: request.target,
            purpose: request.purpose,
            items: request.items,
            bundle_sha256: request.bundle_sha256,
            redelivers: request.redelivers,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(HandoffExportReceiptWire {
        export: receipt.export,
        bundle_sha256: receipt.bundle_sha256,
        bundle_json: receipt.bundle_json,
        cursor: receipt.cursor,
    })
}

/// Records a member's statement that an exported file was delivered. A
/// missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn confirm_handoff_delivery(
    request: HandoffDeliveryRequestWire,
) -> Result<HandoffDeliveryReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let receipt = ideapot_application::confirm_handoff_delivery(
        &handoff_ports()?,
        &principal,
        ideapot_application::ConfirmHandoffDeliveryRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            export: request.export,
            delivered_on_micros: request.delivered_on_micros,
            acknowledged: request.acknowledged,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(HandoffDeliveryReceiptWire {
        delivery: receipt.delivery,
        cursor: receipt.cursor,
    })
}

// ── Wording ────────────────────────────────────────────────────────────────

/// The link from the Artifacts page.
pub(crate) const HANDOFF_LINK: &str = "Prepare an external handoff (S-10)";
const BACK: &str = "← Artifacts";
const HEADING: &str = "External handoff (S-10)";
const SCOPE: &str = "Choose what an external agent receives for its planning, implementation or review. Only items you select and confirm are included. Being visible to topic members never makes anything shareable outside.";
const BOUNDARY: &str = "A handoff grants no permission to write to or execute anything in this product. Copies given outside cannot be recalled.";
const PREVIEW_ONLY: &str = "Preview only. Nothing is exported, sent or recorded.";
const FORM: &str = "Choose the handoff";
const TARGET: &str = "External target";
const TARGET_HELP: &str = "Who will receive the bundle, for example an implementation agent.";
const PURPOSE: &str = "Purpose";
const ITEMS: &str = "Items";
const CONFIRM: &str = "Allow external sharing of this item and the lineage listed with it";
const EMPTY: &str = "No items can be handed off yet.";
const PREVIEW: &str = "Preview bundle";
const RELOAD: &str = "Reload handoff";
const RETRY: &str = "Retry handoff";
const INCLUDED: &str = "Included";
const EXCLUDED: &str = "Excluded and why";
const BUNDLE_JSON: &str = "Bundle JSON (schema version 1)";
const NOTHING_INCLUDED: &str = "Nothing would be included. See the reasons below.";
const STALE: &str = "The topic changed after this preview. Preview again before relying on it.";
const LOADING: &str = "Loading handoff…";
const PREVIEWING: &str = "Previewing the bundle…";
const LOAD_FAILED: &str = "The handoff could not be loaded.";
const UNAVAILABLE: &str = "Topic unavailable";

const TARGET_EMPTY: &str = "Enter the external target.";
const TARGET_CONTROL: &str = "The external target must be one line without control characters.";
const TARGET_LONG: &str = "The external target is too long (200 characters at most).";
const PURPOSE_EMPTY: &str = "Enter the purpose.";
const PURPOSE_CONTROL: &str = "The purpose can't contain control characters.";
const PURPOSE_LONG: &str = "The purpose is too long (2000 characters at most).";
const NO_ITEMS: &str = "Choose at least one item.";
const TOO_MANY_ITEMS: &str = "Choose at most 32 items.";
const DUPLICATE_ITEM: &str = "Each item can be chosen once.";
const SELECTION_CHANGED: &str = "The selection changed. Reload the handoff and choose again.";
const TOO_LARGE: &str = "The bundle is too large. Choose fewer items.";
const CONFLICT_TEXT: &str =
    "Not previewed: the topic changed while preparing the preview. Preview again.";
/// A lost response or a failure the server does not word for the member:
/// previewing again is always safe.
const PREVIEW_FAILED: &str = "Not previewed: the preview could not be completed. Preview again.";

/// The server's own refusals, shown in its wording.
const SERVER_TEXTS: [&str; 11] = [
    TARGET_EMPTY,
    TARGET_CONTROL,
    TARGET_LONG,
    PURPOSE_EMPTY,
    PURPOSE_CONTROL,
    PURPOSE_LONG,
    NO_ITEMS,
    TOO_MANY_ITEMS,
    DUPLICATE_ITEM,
    SELECTION_CHANGED,
    TOO_LARGE,
];

// ── Item identity ──────────────────────────────────────────────────────────

/// What an item is, apart from what may move under it: the official record
/// (one per topic), a draft by kind and number, a concept or a relation by
/// its number. A selection is keyed by it, so an item is chosen once.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum ItemKey {
    Official,
    Draft(&'static str),
    Concept(u64),
    Relation(u64),
}

fn item_key(item: &HandoffItemWire) -> ItemKey {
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
fn item_slug(item: &HandoffItemWire) -> String {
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
struct Pick {
    item: HandoffItemWire,
    selected: bool,
    confirmed: bool,
}

type Picks = BTreeMap<ItemKey, Pick>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Toggle {
    Select,
    Confirm,
}

/// The selection after a new candidate read. An item no longer among the
/// candidates is dropped. An item whose version (or a concept's meanings)
/// moved on stays chosen exactly as it was, with its confirmation withdrawn:
/// nothing is confirmed for the member, and the server answers the next
/// preview with its definite "it changed after you chose it" row instead of
/// the choice silently disappearing.
fn reconcile(picks: &Picks, candidates: &[HandoffCandidateWire]) -> Picks {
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
fn toggled(picks: &Picks, candidate: &HandoffItemWire, toggle: Toggle, on: bool) -> Picks {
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
fn selections(picks: &Picks, candidates: &[HandoffCandidateWire]) -> Vec<HandoffSelectionWire> {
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

// ── Pre-check: the server's order, limits and wording ──────────────────────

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

fn check_target(raw: &str) -> Result<(), &'static str> {
    check_text(
        raw,
        false,
        HANDOFF_MAX_TARGET_CHARS,
        [TARGET_EMPTY, TARGET_CONTROL, TARGET_LONG],
    )
}

fn check_purpose(raw: &str) -> Result<(), &'static str> {
    check_text(
        raw,
        true,
        HANDOFF_MAX_PURPOSE_CHARS,
        [PURPOSE_EMPTY, PURPOSE_CONTROL, PURPOSE_LONG],
    )
}

fn check_items(items: &[HandoffSelectionWire]) -> Result<(), &'static str> {
    if items.is_empty() {
        return Err(NO_ITEMS);
    }
    if items.len() > HANDOFF_MAX_ITEMS {
        return Err(TOO_MANY_ITEMS);
    }
    let mut keys: Vec<ItemKey> = items.iter().map(|chosen| item_key(&chosen.item)).collect();
    keys.sort();
    if keys.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(DUPLICATE_ITEM);
    }
    Ok(())
}

/// The first problem in the server's order: target, purpose, items. A
/// request that fails it is never sent.
fn precheck(
    target: &str,
    purpose: &str,
    items: &[HandoffSelectionWire],
) -> Result<(), &'static str> {
    check_target(target)?;
    check_purpose(purpose)?;
    check_items(items)
}

/// The request exactly as typed: the server trims and checks it again.
/// `redelivers` is the earlier export a re-delivery names.
fn preview_request(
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

/// How a preview failed: lost access, or the line the member sees. A
/// re-delivery refusal names an export number, so it is the server's exact
/// sentence (accepted only when it is one of the four wordings).
#[derive(Debug, Clone, PartialEq, Eq)]
enum PreviewFailure {
    Lost,
    Text(&'static str),
    Redelivery(String),
}

fn preview_failure(error: &ServerFnError) -> PreviewFailure {
    let ServerFnError::ServerError { message, .. } = error else {
        return PreviewFailure::Text(PREVIEW_FAILED);
    };
    if message == "not found" {
        return PreviewFailure::Lost;
    }
    if message == CONFLICT {
        return PreviewFailure::Text(CONFLICT_TEXT);
    }
    if let Some(text) = redelivery_message(message) {
        return PreviewFailure::Redelivery(text);
    }
    PreviewFailure::Text(
        SERVER_TEXTS
            .iter()
            .find(|text| **text == message.as_str())
            .copied()
            .unwrap_or(PREVIEW_FAILED),
    )
}

fn read_denied(error: &ServerFnError) -> bool {
    matches!(error, ServerFnError::ServerError { message, .. } if message == "not found")
}

// ── Components ─────────────────────────────────────────────────────────────

/// A result, the exact request it answers (an export sends exactly that
/// request with the result's digest) and the cursor of the last relevant
/// change of this topic seen when its preview was started: a later relevant
/// change (never a global resync, an access recheck or a delivery, which
/// change nothing it was judged on) marks it stale.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    preview: HandoffPreviewWire,
    request: HandoffPreviewRequestWire,
    under: Option<String>,
}

/// The screen's own state, all in signals of the route component.
#[derive(Clone, Copy, PartialEq)]
struct Draft {
    picks: Signal<Picks>,
    target: Signal<String>,
    purpose: Signal<String>,
    shown: Signal<Option<Shown>>,
    error: Signal<Option<String>>,
    sequence: Signal<u64>,
    pending: Signal<bool>,
    /// Set while the form is a re-delivery of an earlier export.
    redelivery: Signal<Option<Redelivery>>,
}

impl Draft {
    /// Any edit makes the request differ from the one a result belongs to:
    /// the result goes and a preview still on its way is discarded.
    fn edited(mut self) {
        self.sequence += 1;
        if *self.pending.peek() {
            self.pending.set(false);
        }
        if self.shown.peek().is_some() {
            self.shown.set(None);
        }
        if self.error.peek().is_some() {
            self.error.set(None);
        }
    }

    /// Lost access or a failed read: no protected item, choice or result
    /// stays on screen.
    fn forget(mut self) {
        if *self.pending.peek() {
            self.pending.set(false);
            self.sequence += 1;
        }
        if !self.picks.peek().is_empty() {
            self.picks.set(Picks::new());
        }
        // A re-delivery's target and purpose go with it: a later preview must
        // never turn into an unlinked handoff to the same target unnoticed.
        if self.redelivery.peek().is_some() {
            self.redelivery.set(None);
            self.target.set(String::new());
            self.purpose.set(String::new());
        }
        if self.shown.peek().is_some() {
            self.shown.set(None);
        }
    }
}

/// The handoff route, under S-10. Mounted only while the route is open; it
/// owns both commands' retained requests, so no reload, refetch or live
/// update below it can drop or change them.
#[component]
pub fn Handoff(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), REFRESH_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut snapshot = use_signal(|| None::<(HandoffCandidatesWire, String)>);
    let draft = Draft {
        picks: use_signal(Picks::new),
        target: use_signal(String::new),
        purpose: use_signal(String::new),
        shown: use_signal(|| None::<Shown>),
        error: use_signal(|| None::<String>),
        sequence: use_signal(|| 0_u64),
        pending: use_signal(|| false),
        redelivery: use_signal(|| None::<Redelivery>),
    };
    let topic = Uuid::parse_str(&topic_id).ok();
    // The unresolved requests live above the remounting route subtree too:
    // a remount restores them (a request on its way when the previous screen
    // went is unknown now), and every change is kept there at once.
    let commands = use_context::<HandoffCommands>();
    let mut restored_delivery = None;
    let mut export = use_signal(|| {
        let restored = commands.restore(topic);
        restored_delivery = Some(restored.delivery);
        ExportState {
            attempt: restored.export,
            outcome: None,
        }
    });
    let mut delivery = use_signal(|| DeliveryState {
        attempt: restored_delivery.take().unwrap_or_default(),
        refusal: None,
        told: None,
    });
    let keep = move || {
        commands.keep(topic, &export.peek().attempt, &delivery.peek().attempt);
    };
    // Set by a preview or a command that found the topic gone; it holds
    // until the route is opened again.
    let mut lost = use_signal(|| false);
    // The cursor of the newest notification of this topic whose kind can
    // change what a preview is judged on.
    let mut last_relevant = use_signal(|| None::<String>);
    {
        let topic_id = topic_id.clone();
        use_effect(move || {
            let notification = live.notification.read().clone();
            if let Some(notification) = notification {
                if relevant(&notification, &topic_id, HANDOFF_KINDS) {
                    last_relevant.set(Some(notification.cursor));
                    // The exported bytes are shown only until something they
                    // were judged on may have changed.
                    if export.peek().shows_bytes() {
                        export.write().topic_changed();
                    }
                }
            }
        });
    }
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        let from_live = minimum.is_some();
        async move {
            // A burst of changes restarts this read; waiting briefly first lets
            // only the last one of the burst reach the server.
            #[cfg(feature = "web")]
            if from_live {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_handoff_candidates_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if from_live {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let response = resource.read();
    let read = read_state(lost(), (*response).as_ref());
    let denied = read == ReadState::Denied;
    let failed = read == ReadState::Failed;
    if denied || failed {
        if snapshot.peek().is_some() {
            snapshot.set(None);
        }
        draft.forget();
    } else if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            let next = reconcile(&draft.picks.peek(), &value.0.items);
            if *draft.picks.peek() != next {
                let mut picks = draft.picks;
                picks.set(next);
            }
            snapshot.set(Some(value.clone()));
        }
    }
    drop(response);
    // The first successful render consumes a record fragment once (the
    // attention link); live re-reads never scroll.
    #[cfg(feature = "web")]
    {
        let mut scroll_pending = use_signal(|| true);
        use_effect(move || {
            if snapshot.read().is_none() || !*scroll_pending.peek() {
                return;
            }
            scroll_pending.set(false);
            let Some(document) = web_sys::window().and_then(|window| window.document()) else {
                return;
            };
            let Some(target) = document
                .url()
                .ok()
                .and_then(|url| url.split_once('#').map(|(_, fragment)| fragment.to_owned()))
            else {
                return;
            };
            if !target.starts_with("handoff-record-") {
                return;
            }
            if let Some(element) = document.get_element_by_id(&target) {
                element.scroll_into_view();
            }
        });
    }
    // A read never changes a retained request; lost access drops it, and a
    // failed read removes the exported bytes from the screen.
    if export.peek().affected_by(read) {
        export.write().after_read(read);
        keep();
    }
    if delivery.peek().affected_by(read) {
        delivery.write().after_read(read);
        keep();
    }
    let loaded = visible(read, snapshot());
    // "Exported is not delivered" goes once the records hold a statement.
    let delivered = {
        let state = export.peek();
        match (&state.outcome, &loaded) {
            (Some(ExportOutcome::Exported { export: number, .. }), Some((data, _))) => data
                .records
                .iter()
                .any(|record| record.export == *number && record.delivery.is_some()),
            _ => false,
        }
    };
    let shown = (draft.shown)();
    let stale = shown
        .as_ref()
        .is_some_and(|shown| shown.under != last_relevant());
    let guidance = shown
        .as_ref()
        .and_then(|shown| export_gate(Some(&shown.preview)).err());
    let (export_pending, export_unknown, export_outcome) = {
        let state = export.read();
        (
            state.attempt.pending,
            state.attempt.unknown,
            state.outcome.clone(),
        )
    };
    let (delivery_busy, delivery_pending, delivery_unknown, delivery_refusal, delivery_told) = {
        let state = delivery.read();
        (
            state.attempt.busy(),
            state.attempt.pending,
            state.attempt.unknown,
            state.refusal,
            state.told.clone(),
        )
    };
    let onpreview = move |()| {
        let Some(topic) = topic else {
            return;
        };
        let mut draft = draft;
        let items = {
            let read = snapshot.peek();
            let Some((data, _)) = read.as_ref() else {
                return;
            };
            selections(&draft.picks.peek(), &data.items)
        };
        let target = draft.target.peek().clone();
        let purpose = draft.purpose.peek().clone();
        draft.sequence += 1;
        let mine = *draft.sequence.peek();
        draft.shown.set(None);
        if let Err(message) = precheck(&target, &purpose, &items) {
            draft.pending.set(false);
            draft.error.set(Some(message.to_owned()));
            return;
        }
        draft.error.set(None);
        draft.pending.set(true);
        let under = last_relevant.peek().clone();
        let redelivers = draft.redelivery.peek().as_ref().map(|mode| mode.previous);
        let request = preview_request(topic, target, purpose, items, redelivers);
        let sent = request.clone();
        spawn(async move {
            let result = preview_handoff(sent).await;
            // Only the newest request of an unchanged form shows its answer.
            if *draft.sequence.peek() != mine {
                return;
            }
            draft.pending.set(false);
            match result {
                Ok(preview) => draft.shown.set(Some(Shown {
                    preview,
                    request,
                    under,
                })),
                Err(error) => match preview_failure(&error) {
                    PreviewFailure::Lost => lost.set(true),
                    PreviewFailure::Text(text) => draft.error.set(Some(text.to_owned())),
                    PreviewFailure::Redelivery(text) => draft.error.set(Some(text)),
                },
            }
        });
    };
    // A new export and its outcome-unknown recovery share this path, spawned
    // from this stable scope; recovery supplies the exact retained request.
    let send_export = move |(request, generation): (HandoffExportRequestWire, u64)| {
        spawn(async move {
            let result = export_handoff(request).await;
            let settled = export.write().settle(generation, result);
            keep();
            match settled {
                Settled::Lost => lost.set(true),
                Settled::Definite { refresh: true } => resource.restart(),
                Settled::Ignored | Settled::Unknown | Settled::Definite { refresh: false } => {}
            }
        });
    };
    let onexport = move |()| {
        let started = export.write().start(draft.shown.peek().as_ref());
        keep();
        if let Some(sent) = started {
            send_export(sent);
        }
    };
    let onretry_export = move |()| {
        let recovered = export.write().recover();
        keep();
        if let Some(sent) = recovered {
            send_export(sent);
        }
    };
    let send_delivery = move |(request, generation): (HandoffDeliveryRequestWire, u64)| {
        spawn(async move {
            let result = confirm_handoff_delivery(request).await;
            let settled = delivery.write().settle(generation, result);
            keep();
            match settled {
                Settled::Lost => lost.set(true),
                Settled::Definite { refresh: true } => resource.restart(),
                Settled::Ignored | Settled::Unknown | Settled::Definite { refresh: false } => {}
            }
        });
    };
    let ondeliver = move |(number, day): (u64, i64)| {
        let Some(topic) = topic else {
            return;
        };
        let started = delivery.write().start(topic, number, day);
        keep();
        if let Some(sent) = started {
            send_delivery(sent);
        }
    };
    let onretry_delivery = move |()| {
        let recovered = delivery.write().recover();
        keep();
        if let Some(sent) = recovered {
            send_delivery(sent);
        }
    };
    // Opens the form as a re-delivery of an earlier, delivered export: the
    // earlier items that are still candidates are chosen again (at their
    // current versions, none of them confirmed), the target is the earlier
    // one and the purpose its earlier text.
    let onprepare = move |previous: u64| {
        let mut draft = draft;
        let prepared = {
            let read = snapshot.peek();
            let Some((data, _)) = read.as_ref() else {
                return;
            };
            let Some(record) = data.records.iter().find(|record| record.export == previous) else {
                draft.error.set(Some(PREPARE_STALE.to_owned()));
                return;
            };
            prepare(record, &data.items)
        };
        let Some(prepared) = prepared else {
            draft.error.set(Some(PREPARE_STALE.to_owned()));
            return;
        };
        draft.picks.set(prepared.picks);
        draft.target.set(prepared.target);
        draft.purpose.set(prepared.purpose);
        draft.redelivery.set(Some(prepared.redelivery));
        draft.edited();
    };
    // Leaves re-delivery mode and clears what it filled in.
    let oncancel = move |()| {
        let mut draft = draft;
        draft.redelivery.set(None);
        draft.picks.set(Picks::new());
        draft.target.set(String::new());
        draft.purpose.set(String::new());
        draft.edited();
    };
    rsx! {
        main { class: "flex-1 overflow-auto bg-surface-page font-ui text-ink",
            div { class: "mx-auto w-full max-w-4xl px-4 py-8",
                Link { to: crate::Route::Artifacts { topic_id: topic_id.clone() }, class: "text-ui text-ink-soft underline", "{BACK}" }
                section { id: "handoff", "data-component": "handoff", "data-hydrated": "{hydrated}", "aria-labelledby": "handoff-heading", class: "mt-4",
                    h1 { id: "handoff-heading", class: "text-display", "{HEADING}" }
                    p { id: "handoff-scope", "{SCOPE}" }
                    p { id: "handoff-boundary", "{BOUNDARY}" }
                    p { id: "handoff-preview-only", "{PREVIEW_ONLY}" }
                    if denied {
                        p { id: "handoff-error", role: "alert", "{UNAVAILABLE}" }
                    } else if let Some((data, cursor)) = loaded {
                        div { "data-reflected-cursor": "{cursor}",
                            p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
                            button { r#type: "button", class: "mt-2 rounded border border-rule px-3 py-2",
                                onclick: move |_| {
                                    reload += 1;
                                    if export.peek().shows_bytes() {
                                        export.write().topic_changed();
                                    }
                                },
                                "{RELOAD}"
                            }
                        }
                        if data.items.is_empty() {
                            p { id: "handoff-empty", class: "mt-3", "{EMPTY}" }
                        }
                        HandoffForm { draft, candidates: data.items.clone(), redelivery: (draft.redelivery)(), onpreview, oncancel }
                        if let Some(text) = (draft.error)() {
                            p { id: "handoff-error", role: "alert", class: "mt-3", "{text}" }
                        }
                        if let Some(shown) = shown {
                            ResultView { preview: shown.preview, stale }
                            ExportArea { guidance, pending: export_pending, blocked: export_unknown, onexport }
                        }
                        if let Some(outcome) = export_outcome {
                            ExportOutcomeView { outcome, delivered }
                        }
                        Recoveries { export_unknown, export_pending, delivery_unknown, delivery_pending, onretry_export, onretry_delivery }
                        RecordsSection { records: data.records.clone(), total: data.records_total, unavailable: data.records_unavailable, busy: delivery_busy, refusal: delivery_refusal, told: delivery_told, ondeliver, onprepare }
                    } else if failed {
                        p { id: "handoff-load-error", role: "alert", "{LOAD_FAILED}" }
                        button { r#type: "button", onclick: move |_| resource.restart(), "{RETRY}" }
                        Recoveries { export_unknown, export_pending, delivery_unknown, delivery_pending, onretry_export, onretry_delivery }
                    } else {
                        p { role: "status", "{LOADING}" }
                        Recoveries { export_unknown, export_pending, delivery_unknown, delivery_pending, onretry_export, onretry_delivery }
                    }
                }
            }
        }
    }
}

/// The outcome-unknown recoveries of both commands, outside every form and
/// disclosure; whichever branch of the screen shows, they stay.
#[component]
fn Recoveries(
    export_unknown: bool,
    export_pending: bool,
    delivery_unknown: bool,
    delivery_pending: bool,
    onretry_export: EventHandler<()>,
    onretry_delivery: EventHandler<()>,
) -> Element {
    rsx! {
        if export_unknown {
            Recovery { id: "handoff-export-recovery", text: EXPORT_UNKNOWN, label: RETRY_EXPORT, pending: export_pending, onretry: onretry_export }
        }
        if delivery_unknown {
            Recovery { id: "handoff-delivery-recovery", text: DELIVERY_UNKNOWN, label: RETRY_DELIVERY, pending: delivery_pending, onretry: onretry_delivery }
        }
    }
}

/// The closed form: the external target, the purpose and one pair of boxes
/// per candidate (select, then confirm external sharing). As a re-delivery
/// it is open, its target is the earlier export's and cannot be edited, and
/// nothing is confirmed until the member confirms it again.
#[component]
fn HandoffForm(
    draft: Draft,
    candidates: Vec<HandoffCandidateWire>,
    redelivery: Option<Redelivery>,
    onpreview: EventHandler<()>,
    oncancel: EventHandler<()>,
) -> Element {
    let target = (draft.target)();
    let purpose = (draft.purpose)();
    let picks = (draft.picks)();
    let pending = (draft.pending)();
    let locked = redelivery.is_some();
    let missing = redelivery
        .as_ref()
        .map(|mode| mode.missing(&candidates))
        .unwrap_or_default();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4", open: locked,
            summary { "{FORM}" }
            if let Some(redelivery) = redelivery {
                RedeliveryNotice { redelivery, missing, oncancel }
            }
            form { "aria-label": "{FORM}",
                onsubmit: move |event| { event.prevent_default(); onpreview.call(()); },
                label { r#for: "handoff-target", class: "mt-3 block", "{TARGET}" }
                input { id: "handoff-target", r#type: "text", class: "w-full rounded border border-border-default bg-surface-base p-3",
                    value: "{target}", readonly: locked, "aria-describedby": "handoff-target-help",
                    oninput: move |event| { let mut text = draft.target; text.set(event.value()); draft.edited(); }
                }
                p { id: "handoff-target-help", class: "text-ink-soft", "{TARGET_HELP}" }
                label { r#for: "handoff-purpose", class: "mt-3 block", "{PURPOSE}" }
                textarea { id: "handoff-purpose", class: "w-full rounded border border-border-default bg-surface-base p-3",
                    value: "{purpose}",
                    oninput: move |event| { let mut text = draft.purpose; text.set(event.value()); draft.edited(); }
                }
                fieldset { class: "mt-3",
                    legend { "{ITEMS}" }
                    ItemChoices { candidates, picks,
                        ontoggle: move |(item, toggle, on): (HandoffItemWire, Toggle, bool)| {
                            let mut picks = draft.picks;
                            let next = toggled(&picks.peek(), &item, toggle, on);
                            picks.set(next);
                            draft.edited();
                        }
                    }
                }
                button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", disabled: pending, "{PREVIEW}" }
                if pending {
                    p { id: "handoff-pending", role: "status", class: "mt-2", "{PREVIEWING}" }
                }
            }
        }
    }
}

/// The candidates of the read with the member's boxes. Titles, lineage lines
/// and notes are the server's strings; ids carry public handles only.
#[component]
fn ItemChoices(
    candidates: Vec<HandoffCandidateWire>,
    picks: Picks,
    ontoggle: EventHandler<(HandoffItemWire, Toggle, bool)>,
) -> Element {
    rsx! {
        if !candidates.is_empty() {
            ul { id: "handoff-items",
                for candidate in candidates {
                    {
                        let slug = item_slug(&candidate.item);
                        let pick = picks.get(&item_key(&candidate.item));
                        let selected = pick.is_some_and(|pick| pick.selected);
                        let confirmed = pick.is_some_and(|pick| pick.confirmed);
                        let title_id = format!("handoff-item-{slug}-title");
                        let lineage_id = format!("handoff-item-{slug}-lineage");
                        let note_id = format!("handoff-item-{slug}-note");
                        let described = if candidate.note.is_some() {
                            format!("{title_id} {lineage_id} {note_id}")
                        } else {
                            format!("{title_id} {lineage_id}")
                        };
                        let select_item = candidate.item.clone();
                        let confirm_item = candidate.item.clone();
                        rsx! {
                            li { key: "{slug}", id: "handoff-item-{slug}", class: "mt-3",
                                input { id: "handoff-select-{slug}", r#type: "checkbox", checked: selected, "aria-labelledby": "{title_id}",
                                    onchange: move |event: Event<FormData>| ontoggle.call((select_item.clone(), Toggle::Select, event.checked()))
                                }
                                " "
                                span { id: "{title_id}", class: "font-semibold", "{candidate.title}" }
                                p { id: "{lineage_id}", "{candidate.lineage}" }
                                if let Some(note) = &candidate.note {
                                    p { id: "{note_id}", "{note}" }
                                }
                                label {
                                    input { id: "handoff-confirm-{slug}", r#type: "checkbox", checked: confirmed, disabled: !selected, "aria-describedby": "{described}",
                                        onchange: move |event: Event<FormData>| ontoggle.call((confirm_item.clone(), Toggle::Confirm, event.checked()))
                                    }
                                    " {CONFIRM}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One preview: what is included, what is not and why (in words, never by
/// color alone), and the bundle JSON with its SHA-256 when anything is
/// included. A later relevant change only adds the banner.
#[component]
fn ResultView(preview: HandoffPreviewWire, stale: bool) -> Element {
    rsx! {
        section { id: "handoff-result", class: "mt-6", "aria-labelledby": "handoff-included-heading",
            if stale {
                p { id: "handoff-stale", role: "status", "{STALE}" }
            }
            p { id: "handoff-context-version", "Context version: Topic v{preview.topic_version}" }
            h2 { id: "handoff-included-heading", class: "mt-4 text-heading", "{INCLUDED}" }
            if preview.included.is_empty() {
                p { id: "handoff-nothing-included", "{NOTHING_INCLUDED}" }
            } else {
                ul { id: "handoff-included",
                    for (index, row) in preview.included.iter().enumerate() {
                        li { key: "{index}", "{row.title}" }
                    }
                }
            }
            h2 { id: "handoff-excluded-heading", class: "mt-4 text-heading", "{EXCLUDED}" }
            if !preview.excluded.is_empty() {
                ul { id: "handoff-excluded",
                    for (index, row) in preview.excluded.iter().enumerate() {
                        li { key: "{index}",
                            span { class: "font-semibold", "{row.title}" }
                            " — "
                            span { "{row.reason}" }
                        }
                    }
                }
            }
            if let Some(redelivery) = &preview.redelivery {
                Compared { redelivery: redelivery.clone() }
            }
            if let (Some(json), Some(sha)) = (&preview.bundle_json, &preview.bundle_sha256) {
                p { id: "handoff-bundle-sha256", class: "mt-4", "Bundle SHA-256: {sha}" }
                h2 { id: "handoff-bundle-heading", class: "mt-4 text-heading", "{BUNDLE_JSON}" }
                pre { id: "handoff-bundle-json", class: "mt-2 overflow-auto whitespace-pre rounded border border-rule p-3", "aria-labelledby": "handoff-bundle-heading", "{json}" }
            }
        }
    }
}

#[cfg(test)]
mod delivery_tests;
#[cfg(test)]
mod redelivery_tests;
#[cfg(test)]
mod tests;
