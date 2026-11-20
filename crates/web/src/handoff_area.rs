// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The external handoff screen (S-10), the topic frame's eighth address and
//! the second screen of its artifacts area: the summary of the exports and
//! deliveries first (the artifact panel's lines), then the choice of a
//! handoff on demand (the external target, the purpose and the items, each
//! confirmed for external sharing), its preview (what is included, what is
//! not and why, and in a permission-panel who receives it and what it
//! allows), the explicit `Export bundle` after the preview, the exported
//! bytes, and the records with each export's delivery statement.
//!
//! The state is the frame's ([`crate::handoff_forms::HandoffState`]) and so
//! is the handoff read (`TopicFrameState.handoff_read`, started the first
//! time a screen of the area opens): a move to another screen keeps the
//! choice, the preview and every retained request, and the frame sends each
//! request. A refusal is the frame's one refusal screen. A read that failed
//! shows no candidate, record or exported byte as if current; an export whose
//! outcome is unknown stays in the execution area with its same `Export
//! bundle` whether or not a preview is shown.
//!
//! A handoff grants no permission to write to or execute anything and copies
//! given outside cannot be recalled. Items are named by their public handles
//! and versions, exports by their numbers: the only identifier on the page is
//! the topic's in its link addresses.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;

use crate::artifact_panel::{handoff_lines, HandoffLines};
use crate::artifacts::handoff::attempt::{read_state, visible};
use crate::artifacts::handoff::compare::{
    blocked_line, can_redeliver, chain_lines, delivered_sibling, part_line,
};
use crate::artifacts::handoff::export::{
    copy_json, copy_status, download_json, download_name, export_gate, select_export_json,
    ExportOutcome, ExportState,
};
use crate::artifacts::handoff::records::{
    acknowledgement, delivery_summary, more_note, record_items, record_status, record_title,
    utc_today,
};
use crate::artifacts::handoff::redelivery::{
    compared_heading, identical_line, not_available_line, redelivery_notice, Redelivery,
};
use crate::context_header::TopicContext;
use crate::controls::{
    ActionControl, ActionKind, CheckOption, ChoiceGroup, EmptyState, FeedbackMessage, InputControl,
    Tone,
};
use crate::form::{
    use_landing, FormDisclosure, FormDisclosureView, FormShell, FormStatus, FormStatusLine, Issues,
    LandingReads,
};
use crate::handoff_forms::{
    delivery_base, delivery_status, item_key, item_slug, ChoiceStatus, DeliveryField, HandoffField,
    HandoffFocus, HandoffState, Picks, Shown, Toggle, CHOOSE_BASE,
};
use crate::i18n::{use_text, Msg};
use crate::permission_panel::{PanelRow, PermissionPanel};
use crate::section_scroll::use_focus_scope;
use crate::topic_frame::{use_hydrated, HandoffSnapshot, TopicFrameState};
use crate::topic_links::InAppLink;

/// The landing reads of a handoff form: the handoff read it lands in (none
/// for the choice: a preview is a read).
pub(crate) fn handoff_reads(data: Option<Rc<HandoffCandidatesWire>>) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: None,
        executions: None,
        artifacts: None,
        handoff: data,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    }
}

/// Whether the execution area is drawn: under a shown preview, while an
/// export is in flight or its outcome unknown (with or without a preview),
/// and while it says why the last export was refused.
pub(crate) fn export_area_shown(previewed: bool, export: &ExportState) -> bool {
    previewed
        || export.attempt.busy()
        || matches!(
            export.outcome,
            Some(ExportOutcome::Refused(_) | ExportOutcome::Declined(_))
        )
}

/// What the execution area's status line says: an unknown outcome (or that
/// a changed choice was not sent while it is unknown), or why the last
/// export was refused.
fn export_status(export: &ExportState) -> Option<ExportLine> {
    if export.attempt.unknown {
        return Some(if export.edited {
            ExportLine::Edited
        } else {
            ExportLine::Unknown
        });
    }
    match &export.outcome {
        Some(ExportOutcome::Refused(text)) => Some(ExportLine::Refused(text.clone())),
        Some(ExportOutcome::Declined(text)) => {
            Some(ExportLine::Refused(Msg::ServerSentence(text.clone())))
        }
        _ => None,
    }
}

/// The execution area's status line before it is worded.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ExportLine {
    Unknown,
    Edited,
    Refused(Msg),
}

// ── The screen ─────────────────────────────────────────────────────────────

/// `/topics/:topic_id/handoff`, inside the topic frame. Its first mount
/// starts the frame's artifacts and handoff reads (the same flag as the
/// artifacts screen); until the handoff read answers the screen says it is
/// loading, and a failed read says so with the way to read again.
#[component]
pub(crate) fn HandoffArea(topic_id: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let mut active = frame.artifacts_active;
    use_effect(move || {
        if !*active.peek() {
            active.set(true);
        }
    });
    // An attention link's `#handoff-record-{n}`.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let state = frame.handoff;
    let read = frame.handoff_read;
    let failed = read.failed();
    let snapshot = read.snapshot();
    let loaded = visible(
        read_state(read.refusal().is_some(), failed, snapshot.is_some()),
        snapshot,
    );
    use_handoff_screen(state, loaded.is_some());
    // A recorded delivery statement lands on its row once a read shows it.
    // The wait is the screen's, not the form's: the form of a statement
    // drawn without a read goes when the statement is settled, and the
    // screen stays.
    let _delivery_landing = use_landing(
        state.delivery_landing,
        handoff_reads(loaded.as_ref().map(|snapshot| snapshot.data.clone())),
    );
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    rsx! {
        section {
            id: "handoff",
            class: "handoff section",
            "data-area": "artifacts",
            "data-component": "handoff",
            "aria-labelledby": "handoff-heading",
            "data-hydrated": "{hydrated}",
            "data-preview-reads-pending": "{(state.preview_in_flight)()}",
            h2 { id: "handoff-heading", class: "type-heading", "{t.get(Msg::HandoffHeading)}" }
            p { id: "handoff-scope", class: "type-body", "{t.get(Msg::HandoffScope)}" }
            p { id: "handoff-boundary", class: "type-body", "{t.get(Msg::HandoffBoundary)}" }
            p { id: "handoff-preview-only", class: "type-body", "{t.get(Msg::HandoffPreviewOnly)}" }
            p {
                InAppLink { id: "handoff-back".to_owned(), class: "link-control".to_owned(), href: crate::artifacts::artifacts_href(topic),
                    "{t.get(Msg::BackToDrafts)}"
                }
            }
            if let Some(snapshot) = loaded {
                HandoffBody { topic_id: topic, snapshot, state }
            } else if failed {
                div { class: "stack-tight",
                    FeedbackMessage {
                        id: "handoff-load-error",
                        tone: Tone::Error,
                        text: t.get(Msg::HandoffLoadFailed).into_owned(),
                    }
                    ActionControl {
                        id: "handoff-read-again",
                        stays_in_simple: true,
                        label: t.get(Msg::ReadAgain).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| {
                            let mut read_again = context.read_again;
                            read_again += 1;
                        },
                    }
                }
                ExecutionArea { state }
                UnsettledDelivery { state }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::HandoffLoading)}" }
                ExecutionArea { state }
                UnsettledDelivery { state }
            }
        }
    }
}

/// Whether the result `target` is on the screen to take the focus: the
/// screen shows a read (`loaded`) and, under it, the preview or the
/// export's answer.
pub(crate) fn focus_drawable(
    target: HandoffFocus,
    loaded: bool,
    previewed: bool,
    outcome: Option<&ExportOutcome>,
) -> bool {
    loaded
        && match target {
            HandoffFocus::Preview => previewed,
            HandoffFocus::Export => matches!(
                outcome,
                Some(ExportOutcome::Exported { .. } | ExportOutcome::Recorded { .. })
            ),
        }
}

/// Whether an attempt to focus `target` ends the request: only once the
/// focus landed, and only while `target` is still the request.
pub(crate) fn focus_ends(
    current: Option<HandoffFocus>,
    target: HandoffFocus,
    landed: bool,
) -> bool {
    landed && current == Some(target)
}

/// The screen's part of the frame's state: while it is mounted an answer
/// may take the focus to its result (never from a field being edited), and
/// once it goes no answer lands. A request waits until its result is drawn
/// (`loaded`: the screen shows a read) and ends only when the focus landed.
fn use_handoff_screen(state: HandoffState, loaded: bool) {
    let mut screen = state.screen;
    use_effect(move || {
        if !*screen.peek() {
            screen.set(true);
        }
    });
    use_drop(move || {
        let _ = screen.try_write().map(|mut shown| *shown = false);
        let mut focus = state.focus;
        let _ = focus.try_write().map(|mut wanted| *wanted = None);
    });
    let scope = use_focus_scope();
    let wanted = (state.focus)();
    let drawable = wanted.is_some_and(|target| {
        focus_drawable(
            target,
            loaded,
            (state.shown)().is_some(),
            (state.export)().outcome.as_ref(),
        )
    });
    use_effect(use_reactive!(|wanted, drawable| {
        let Some(target) = wanted else {
            return;
        };
        if !drawable {
            return;
        }
        let scope = scope.clone();
        let mut focus = state.focus;
        spawn(async move {
            let landed = scope.focus_when_shown(target.element_id()).await;
            let current = focus.try_peek().ok().and_then(|current| *current);
            if focus_ends(current, target, landed) {
                focus.set(None);
            }
        });
    }));
}

/// One applied handoff read: the summary, the choice, the preview, the
/// execution area, the exported bytes and the records. Its root carries the
/// read's reflected cursor, applied notification minimum and topic version.
#[component]
fn HandoffBody(topic_id: Uuid, snapshot: Rc<HandoffSnapshot>, state: HandoffState) -> Element {
    let t = use_text();
    let data = snapshot.data.clone();
    let shown = (state.shown)();
    let last = (state.last_relevant)();
    let stale = shown.as_ref().is_some_and(|shown| shown.under != last);
    let export = (state.export)();
    // "Exported is not delivered" goes once the records hold a statement.
    let delivered = match &export.outcome {
        Some(ExportOutcome::Exported { export: number, .. }) => data
            .records
            .iter()
            .any(|record| record.export == *number && record.delivery.is_some()),
        _ => false,
    };
    let prepare_data = data.clone();
    rsx! {
        div {
            class: "stack",
            "data-reflected-cursor": "{snapshot.cursor}",
            "data-notification-minimum": snapshot.minimum.as_deref(),
            "data-topic-version": "{data.topic_version}",
            section { id: "handoff-summary", class: "artifact-panel__summary", "aria-labelledby": "handoff-summary-heading",
                h3 { id: "handoff-summary-heading", class: "type-label", "{t.get(Msg::HandoffSummaryHeading)}" }
                HandoffLines { id: "handoff-summary-lines".to_owned(), topic_id, lines: handoff_lines(Some(&data)), failed: false, prepare: false }
            }
            ChoiceForm { state, data: data.clone() }
            // The preview step and the export are writes: hidden, mounted, in
            // the simple view; the exported bytes and the records are reading.
            crate::work_mode::WriteRegion {
                if let Some(shown) = shown {
                    PreviewResult { preview: shown.preview.clone(), request: shown.request.clone(), stale }
                }
                ExecutionArea { state }
            }
            if let Some(outcome) = export.outcome.clone() {
                ExportResult { outcome, delivered }
            }
            RecordsSection {
                data: data.clone(),
                state,
                onprepare: move |previous: u64| state.prepare(previous, &prepare_data),
            }
        }
    }
}

// ── The choice ─────────────────────────────────────────────────────────────

/// "Choose what to hand off": the choice form on the frame's state. As a
/// re-delivery it is open, says which export it re-delivers, its target is
/// the earlier export's and cannot be edited, and nothing is confirmed until
/// the member confirms it again.
#[component]
pub(crate) fn ChoiceForm(state: HandoffState, data: Rc<HandoffCandidatesWire>) -> Element {
    let t = use_text();
    let target = (state.target)();
    let purpose = (state.purpose)();
    let picks = (state.picks)();
    let pending = (state.pending)();
    let issues = (state.issues)();
    let redelivery = (state.redelivery)();
    let locked = redelivery.is_some();
    let missing = redelivery
        .as_ref()
        .map(|mode| mode.missing(&data.items))
        .unwrap_or_default();
    let status = (state.status)().map(|status| match status {
        ChoiceStatus::Form(status) => status,
        ChoiceStatus::Said(message) => FormStatus::Rejected(t.get(message).into_owned()),
    });
    let error = |field: HandoffField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let candidates = data.items.clone();
    let submitted = data.clone();
    rsx! {
        FormDisclosure {
            base: CHOOSE_BASE.to_owned(),
            label: Msg::ChooseOpen,
            outcome: Msg::ChooseOpen,
            offered: true,
            on_demand: state.choose,
            data: handoff_reads(None),
            if let Some(redelivery) = redelivery {
                RedeliveryNotice { redelivery, missing, oncancel: move |()| state.cancel_redelivery() }
            }
            FormShell {
                base: CHOOSE_BASE.to_owned(),
                name: t.get(Msg::ChooseFormName).into_owned(),
                submit: t.get(Msg::PreviewSubmit).into_owned(),
                working: t.get(Msg::PreviewWorking).into_owned(),
                // The fields stay editable while a preview is on its way: an
                // edit discards its answer.
                busy: false,
                status,
                onsubmit: move |()| {
                    if let Some(field) = state.preview(&submitted) {
                        crate::section_scroll::focus_field_when_drawn(field.id());
                    }
                },
                InputControl {
                    id: HandoffField::Target.id().to_owned(),
                    label: t.get(Msg::TargetLabel).into_owned(),
                    value: target,
                    readonly: locked,
                    hint: t.get(Msg::TargetHelp).into_owned(),
                    error: error(HandoffField::Target),
                    oninput: move |event: FormEvent| state.set_target(event.value()),
                }
                InputControl {
                    id: HandoffField::Purpose.id().to_owned(),
                    label: t.get(Msg::HandoffPurposeLabel).into_owned(),
                    multiline: true,
                    value: purpose,
                    error: error(HandoffField::Purpose),
                    oninput: move |event: FormEvent| state.set_purpose(event.value()),
                }
                ChoiceGroup {
                    id: HandoffField::Items.id().to_owned(),
                    legend: t.get(Msg::ItemsLabel).into_owned(),
                    error: error(HandoffField::Items),
                    if candidates.is_empty() {
                        div { id: "handoff-empty",
                            EmptyState { text: t.get(Msg::NoCandidates).into_owned() }
                        }
                    } else {
                        ItemChoices {
                            candidates,
                            picks,
                            ontoggle: move |(item, toggle, on): (HandoffItemWire, Toggle, bool)| {
                                state.toggle(&item, toggle, on);
                            },
                        }
                    }
                }
                if pending {
                    p { id: "handoff-pending", role: "status", class: "type-meta", "{t.get(Msg::PreviewWorking)}" }
                }
            }
        }
    }
}

/// The candidates of the read with the member's boxes. Titles, lineage lines
/// and notes are the server's strings; ids carry public handles only.
#[component]
pub(crate) fn ItemChoices(
    candidates: Vec<HandoffCandidateWire>,
    picks: Picks,
    ontoggle: EventHandler<(HandoffItemWire, Toggle, bool)>,
) -> Element {
    let t = use_text();
    rsx! {
        if !candidates.is_empty() {
            ul { id: "handoff-items", class: "item-list",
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
                            li { key: "{slug}", id: "handoff-item-{slug}", class: "stack-tight",
                                label { class: "choice-group__option", r#for: "handoff-select-{slug}",
                                    input { id: "handoff-select-{slug}", class: "choice-group__check", r#type: "checkbox", checked: selected, "aria-labelledby": "{title_id}",
                                        onchange: move |event: Event<FormData>| ontoggle.call((select_item.clone(), Toggle::Select, event.checked()))
                                    }
                                    span { id: "{title_id}", class: "type-label", "{candidate.title}" }
                                }
                                p { id: "{lineage_id}", class: "type-meta", "{candidate.lineage}" }
                                if let Some(note) = &candidate.note {
                                    p { id: "{note_id}", class: "type-meta", "{note}" }
                                }
                                label { class: "choice-group__option", r#for: "handoff-confirm-{slug}",
                                    input { id: "handoff-confirm-{slug}", class: "choice-group__check", r#type: "checkbox", checked: confirmed, disabled: !selected, "aria-describedby": "{described}",
                                        onchange: move |event: Event<FormData>| ontoggle.call((confirm_item.clone(), Toggle::Confirm, event.checked()))
                                    }
                                    "{t.get(Msg::ItemConfirm)}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The choice's re-delivery notice: which export, the target kept as it
/// was, the items the earlier export carried that are gone, and the way out.
#[component]
pub(crate) fn RedeliveryNotice(
    redelivery: Redelivery,
    missing: Vec<Option<String>>,
    oncancel: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        div { class: "stack-tight",
            p { id: "handoff-redelivery", "{t.get(redelivery_notice(redelivery.previous))}" }
            if !missing.is_empty() {
                ul { id: "handoff-redelivery-missing", class: "stack-tight",
                    for (index, title) in missing.iter().enumerate() {
                        li { key: "{index}", "{t.get(not_available_line(t, title.as_deref()))}" }
                    }
                }
            }
            div { class: "action-row",
                ActionControl {
                    id: "handoff-redelivery-cancel",
                    label: t.get(Msg::CancelRedelivery).into_owned(),
                    kind: ActionKind::Secondary,
                    onclick: move |_| oncancel.call(()),
                }
            }
        }
    }
}

// ── The preview ────────────────────────────────────────────────────────────

/// One preview (`request` is what it answers): what is included, what is not
/// and why (in words, never by color alone), who receives it and what it
/// allows, the comparison with an earlier export of a re-delivery, and the
/// bundle JSON with its SHA-256 when anything is included. A later relevant
/// change only adds the banner.
#[component]
pub(crate) fn PreviewResult(
    preview: HandoffPreviewWire,
    request: HandoffPreviewRequestWire,
    stale: bool,
) -> Element {
    let t = use_text();
    let rows = vec![
        PanelRow::new(
            Msg::PermRecipient,
            Msg::ServerSentence(request.target.clone()),
        ),
        PanelRow::new(
            Msg::PermPurpose,
            Msg::ServerSentence(request.purpose.clone()),
        ),
        PanelRow::new(Msg::PermIncluded, Msg::PermIncludedValue),
        PanelRow::new(Msg::PermAllows, Msg::PermAllowsValue),
        PanelRow::new(Msg::PermCopies, Msg::PermCopiesValue),
    ];
    rsx! {
        section { id: "handoff-result", class: "handoff__result", tabindex: "-1", "aria-labelledby": "handoff-included-heading",
            if stale {
                p { id: "handoff-stale", role: "status", "{t.get(Msg::PreviewStale)}" }
            }
            p { id: "handoff-context-version", {t.get(Msg::ContextVersion { topic_version: preview.topic_version }).into_owned()} }
            h3 { id: "handoff-included-heading", class: "type-label", "{t.get(Msg::IncludedHeading)}" }
            if preview.included.is_empty() {
                p { id: "handoff-nothing-included", "{t.get(Msg::NothingIncluded)}" }
            } else {
                ul { id: "handoff-included", class: "stack-tight",
                    for (index, row) in preview.included.iter().enumerate() {
                        li { key: "{index}", "{row.title}" }
                    }
                }
            }
            h3 { id: "handoff-excluded-heading", class: "type-label", "{t.get(Msg::ExcludedHeading)}" }
            if !preview.excluded.is_empty() {
                ul { id: "handoff-excluded", class: "stack-tight",
                    for (index, row) in preview.excluded.iter().enumerate() {
                        li { key: "{index}",
                            span { class: "type-label", "{row.title}" }
                            " — "
                            span { "{row.reason}" }
                        }
                    }
                }
            }
            PermissionPanel { id: "handoff-permission".to_owned(), heading: Msg::HandoffPermissionHeading, rows }
            if let Some(redelivery) = &preview.redelivery {
                Compared { redelivery: redelivery.clone() }
            }
            if let (Some(json), Some(sha)) = (&preview.bundle_json, &preview.bundle_sha256) {
                p { id: "handoff-bundle-sha256", {t.get(Msg::BundleSha { sha: sha.clone() }).into_owned()} }
                h3 { id: "handoff-bundle-heading", class: "type-label", "{t.get(Msg::BundleJsonHeading)}" }
                pre { id: "handoff-bundle-json", class: "handoff__json", "aria-labelledby": "handoff-bundle-heading", "{json}" }
            }
        }
    }
}

/// What a re-delivery preview compares with the earlier export, after the
/// included and excluded lists.
#[component]
pub(crate) fn Compared(redelivery: HandoffRedeliveryPreviewWire) -> Element {
    let t = use_text();
    rsx! {
        h3 { id: "handoff-compared-heading", class: "type-label", "{t.get(compared_heading(redelivery.previous_export))}" }
        if !redelivery.rows.is_empty() {
            ul { id: "handoff-compared", class: "stack-tight",
                for (index, row) in redelivery.rows.iter().enumerate() {
                    li { key: "{index}", "{row}" }
                }
            }
        }
        if redelivery.identical {
            p { id: "handoff-compared-identical", "{t.get(identical_line(redelivery.previous_export))}" }
        }
    }
}

// ── The export ─────────────────────────────────────────────────────────────

/// The execution area on the frame's state, drawn only when
/// [`export_area_shown`] says so: `Export bundle` sends the shown preview's
/// request, or, while an export's outcome is unknown, that exact request
/// again (a preview or not).
#[component]
pub(crate) fn ExecutionArea(state: HandoffState) -> Element {
    let t = use_text();
    let export = (state.export)();
    let shown = (state.shown)();
    if !export_area_shown(shown.is_some(), &export) {
        return rsx! {};
    }
    // While nothing is on its way or unconfirmed the button is gated by the
    // shown preview, whatever the last refusal said: a choice edited after a
    // refusal blocks it with the way forward, the refusal kept beside it.
    let guidance = if export.attempt.busy() {
        None
    } else {
        export_gate(shown.as_ref().map(|shown: &Shown| &shown.preview)).err()
    };
    let status = export_status(&export).map(|line| match line {
        ExportLine::Unknown => FormStatus::Unknown,
        ExportLine::Edited => FormStatus::UnconfirmedEdited,
        ExportLine::Refused(text) => FormStatus::Rejected(t.get(text).into_owned()),
    });
    rsx! {
        ExportArea { guidance, pending: export.attempt.pending, status, onexport: move |()| state.export() }
    }
}

/// The notice, `Export bundle` (blocked with its reason beside it when the
/// shown preview cannot be exported) and the export's status line.
#[component]
pub(crate) fn ExportArea(
    guidance: Option<Msg>,
    pending: bool,
    status: Option<FormStatus>,
    onexport: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        section { id: "handoff-export", class: "section stack", "aria-labelledby": "handoff-export-notice",
            p { id: "handoff-export-notice", "{t.get(Msg::ExportNotice)}" }
            div { class: "action-row",
                ActionControl {
                    id: "handoff-export-button",
                    label: t.get(Msg::ExportSubmit).into_owned(),
                    kind: ActionKind::Primary,
                    busy: pending,
                    busy_label: t.get(Msg::ExportWorking).into_owned(),
                    blocked_reason: guidance.map(|reason| t.get(reason).into_owned()),
                    described_by: "handoff-export-notice".to_owned(),
                    onclick: move |_| onexport.call(()),
                }
            }
            FormStatusLine { id: "handoff-export-status".to_owned(), status }
        }
    }
}

/// The last export's answer: the exported bytes with their number and
/// digest, or, once they can no longer be shown, the record's number alone.
/// A refusal is the execution area's status line.
#[component]
pub(crate) fn ExportResult(outcome: ExportOutcome, delivered: bool) -> Element {
    let t = use_text();
    match outcome {
        ExportOutcome::Exported {
            export,
            bundle_sha256,
            bundle_json,
        } => rsx! {
            for export in [export] {
                ExportBytes { key: "{export}", export, bundle_sha256: bundle_sha256.clone(), bundle_json: bundle_json.clone(), delivered }
            }
        },
        ExportOutcome::Recorded { export } => rsx! {
            section { id: "handoff-export-result", class: "handoff__result", tabindex: "-1", "aria-labelledby": "handoff-export-heading",
                h3 { id: "handoff-export-heading", class: "type-label", "{t.get(Msg::ExportedHeading)}" }
                p { id: "handoff-export-summary", role: "status", {t.get(Msg::RecordedEarlierLine { export }).into_owned()} }
            }
        },
        ExportOutcome::Refused(_) | ExportOutcome::Declined(_) => rsx! {},
    }
}

/// The exported bytes with their number and digest; downloading or copying
/// them happens in the browser and is recorded nowhere. "Exported is not
/// delivered" goes once a delivery statement for it is recorded.
#[component]
fn ExportBytes(
    export: u64,
    bundle_sha256: String,
    bundle_json: String,
    delivered: bool,
) -> Element {
    let t = use_text();
    let mut status = use_signal(|| None::<(Tone, Msg)>);
    let download = bundle_json.clone();
    let copy = bundle_json.clone();
    rsx! {
        section { id: "handoff-export-result", class: "handoff__result", tabindex: "-1", "aria-labelledby": "handoff-export-heading",
            h3 { id: "handoff-export-heading", class: "type-label", "{t.get(Msg::ExportedHeading)}" }
            p { id: "handoff-export-summary", role: "status", {t.get(Msg::ExportedLine { export, sha: bundle_sha256.clone() }).into_owned()} }
            div { class: "action-row",
                ActionControl {
                    id: "handoff-export-download",
                    stays_in_simple: true,
                    label: t.get(Msg::DownloadJson).into_owned(),
                    kind: ActionKind::Secondary,
                    onclick: move |_| download_json(&download, &download_name(export)),
                }
                ActionControl {
                    id: "handoff-export-copy",
                    stays_in_simple: true,
                    label: t.get(Msg::CopyJson).into_owned(),
                    kind: ActionKind::Secondary,
                    onclick: move |_| {
                        let copied = copy_json(&copy);
                        spawn(async move {
                            let copied = copied.await;
                            let selected = !copied && select_export_json();
                            let tone = if copied { Tone::Success } else { Tone::Info };
                            status.set(Some((tone, copy_status(copied, selected))));
                        });
                    },
                }
            }
            if let Some((tone, text)) = status() {
                FeedbackMessage { id: "handoff-copy-status", tone, text: t.get(text).into_owned() }
            }
            if !delivered {
                p { id: "handoff-not-delivered", "{t.get(Msg::ExportedNotDelivered)}" }
            }
            pre { id: "handoff-export-json", class: "handoff__json", "aria-labelledby": "handoff-export-heading", "{bundle_json}" }
        }
    }
}

// ── The records ────────────────────────────────────────────────────────────

/// Always drawn once the read is in. A read that could not read the records
/// says so and never claims that nothing was exported. A delivery statement
/// whose outcome is not settled keeps its form even when its row is outside
/// the window of the read: at the end of the section.
#[component]
pub(crate) fn RecordsSection(
    data: Rc<HandoffCandidatesWire>,
    state: HandoffState,
    onprepare: EventHandler<u64>,
) -> Element {
    let t = use_text();
    let records = data.records.clone();
    let more = more_note(records.len(), data.records_total).map(|note| t.get(note).into_owned());
    let listed = records.clone();
    let delivery = (state.delivery)();
    let outside = delivery
        .unsettled_export()
        .filter(|export| !records.iter().any(|record| record.export == *export));
    rsx! {
        section { id: "handoff-records", class: "section stack", "data-component": "handoff-records", "aria-labelledby": "handoff-records-heading",
            h3 { id: "handoff-records-heading", class: "type-label", "{t.get(Msg::RecordsHeading)}" }
            p { id: "handoff-records-boundary", "{t.get(Msg::RecordsBoundary)}" }
            if data.records_unavailable {
                p { id: "handoff-records-unavailable", role: "alert", "{t.get(Msg::HandoffRecordsUnreadable)}" }
            } else if records.is_empty() {
                p { id: "handoff-records-empty", "{t.get(Msg::NoExports)}" }
            }
            if !records.is_empty() {
                ol { id: "handoff-records-list", class: "item-list",
                    for record in records {
                        {
                            let n = record.export;
                            let blocked = delivered_sibling(&record, &listed);
                            rsx! { RecordRow { key: "{n}", record, blocked, state, onprepare } }
                        }
                    }
                }
            }
            if let Some(note) = more {
                p { id: "handoff-records-more", "{note}" }
            }
            if let Some(export) = outside {
                // The read does not hold the export's row: the form names the
                // export by its number, and only its kept request is sent.
                DeliveryDisclosure {
                    key: "{export}",
                    export,
                    exported_at_micros: 0,
                    acknowledgement: Msg::DeliveryAcknowledgementOfExport { export },
                    offered: true,
                    state,
                }
            }
        }
    }
}

#[component]
fn RecordRow(
    record: HandoffExportRecordWire,
    blocked: Option<u64>,
    state: HandoffState,
    onprepare: EventHandler<u64>,
) -> Element {
    let t = use_text();
    let n = record.export;
    let delivery = (state.delivery)();
    // Offered while the read allows it, and while a statement of it is in
    // flight or its outcome unknown, whatever the row shows.
    let offered = (record.delivery.is_none() && blocked.is_none()) || delivery.unsettled_for(n);
    // A refusal that raced a delivery recorded meanwhile has no form left to
    // say it: the row says it.
    let alert = (!offered)
        .then(|| delivery.refusal_for(n))
        .flatten()
        .map(|text| t.get(text).into_owned());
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
        li { id: "handoff-record-{n}", class: "handoff__record", tabindex: "-1",
            p { id: "handoff-record-{n}-title", class: "type-label", {t.get(record_title(&record, &t)).into_owned()} }
            p { id: "handoff-record-{n}-target", {t.get(Msg::RecordTarget { target: record.target.clone() }).into_owned()} }
            p { id: "handoff-record-{n}-purpose", class: "pre-wrap", {t.get(Msg::RecordPurpose { purpose: record.purpose.clone() }).into_owned()} }
            p { id: "handoff-record-{n}-items", {t.get(record_items(&record)).into_owned()} }
            p { id: "handoff-record-{n}-sha256", {t.get(Msg::RecordSha { sha: record.bundle_sha256.clone() }).into_owned()} }
            p { id: "handoff-record-{n}-status", {t.get(record_status(&record)).into_owned()} }
            for (index, line) in chain.iter().enumerate() {
                p { key: "{index}", id: "handoff-record-{n}-chain-{index}", class: "handoff-chain", {t.get(line.clone()).into_owned()} }
            }
            if let Some(text) = alert {
                p { id: "handoff-record-{n}-delivery-error", role: "alert", "{text}" }
            }
            if let (None, Some(other)) = (&record.delivery, blocked) {
                p { id: "handoff-record-{n}-blocked", class: "handoff-chain", {t.get(blocked_line(other)).into_owned()} }
            }
            DeliveryDisclosure {
                export: n,
                exported_at_micros: record.exported_at_micros,
                acknowledgement: acknowledgement(&record.bundle_sha256),
                offered,
                state,
            }
            if let Some(comparison) = comparison {
                Comparison { export: n, comparison }
            }
            if offer {
                div { class: "action-row",
                    ActionControl {
                        id: "handoff-record-{n}-redeliver",
                        label: t.get(Msg::PrepareRedelivery).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| onprepare.call(n),
                    }
                }
            }
        }
    }
}

/// "Record the delivery" of export `export` on the frame's state: the
/// opening button, its success sentence and the form. A row that no longer
/// offers it and never had one draws nothing.
#[component]
fn DeliveryDisclosure(
    export: u64,
    exported_at_micros: i64,
    acknowledgement: Msg,
    offered: bool,
    state: HandoffState,
) -> Element {
    let t = use_text();
    let slot = if offered {
        Some(state.delivery_slot(export))
    } else {
        state.kept_delivery_slot(export)
    };
    let Some(slot) = slot else {
        return rsx! {};
    };
    let draft = (slot.draft)();
    let delivery = (state.delivery)();
    let busy = delivery.attempt.pending && delivery.unsettled_for(export);
    // One statement at a time: every other form waits for its answer or its
    // confirmation, and says so beside its submit.
    let blocked = delivery.blocked_for(export);
    let status = delivery_status(&draft, &delivery, export).map(|status| match status {
        ChoiceStatus::Form(status) => status,
        ChoiceStatus::Said(message) => FormStatus::Rejected(t.get(message).into_owned()),
    });
    // The landing of a recorded statement is the screen's
    // (`HandoffArea`): this form goes once its statement is settled.
    rsx! {
        FormDisclosureView {
            base: delivery_base(export),
            label: Msg::DeliveryOpen,
            outcome: Msg::DeliveryRecorded { export },
            offered,
            on_demand: slot.on_demand,
            DeliveryView {
                export,
                date: draft.date,
                acknowledged: draft.acknowledged,
                acknowledgement,
                issues: draft.issues,
                status,
                busy,
                blocked,
                ondate: move |text: String| state.set_delivery_date(export, text),
                onacknowledged: move |on: bool| state.set_delivery_acknowledged(export, on),
                onsubmit: move |()| {
                    if let Some(field) = state.submit_delivery(export, exported_at_micros, &utc_today()) {
                        crate::section_scroll::focus_field_when_drawn(&field.id(export));
                    }
                },
            }
        }
    }
}

/// While no read is shown (it failed, or none answered yet after a remount):
/// the form of a statement in flight or whose outcome is unknown, named by
/// its export's number, so its exact request can still be sent again. No
/// record of an earlier read is drawn with it.
#[component]
fn UnsettledDelivery(state: HandoffState) -> Element {
    let Some(export) = (state.delivery)().unsettled_export() else {
        return rsx! {};
    };
    rsx! {
        div { id: "handoff-unsettled-delivery", class: "section stack",
            DeliveryDisclosure {
                key: "{export}",
                export,
                exported_at_micros: 0,
                acknowledgement: Msg::DeliveryAcknowledgementOfExport { export },
                offered: true,
                state,
            }
        }
    }
}

/// A delivery statement as drawn: the day it was given, the confirmation
/// that names the file, then what recording does before the submit.
#[component]
pub(crate) fn DeliveryView(
    export: u64,
    date: String,
    acknowledged: bool,
    acknowledgement: Msg,
    issues: Issues<DeliveryField>,
    status: Option<FormStatus>,
    busy: bool,
    /// Why the submit cannot be used now (another statement is on its way).
    #[props(default)]
    blocked: Option<Msg>,
    #[props(default)] ondate: EventHandler<String>,
    #[props(default)] onacknowledged: EventHandler<bool>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: DeliveryField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    rsx! {
        FormShell {
            base: delivery_base(export),
            name: t.get(delivery_summary(export)).into_owned(),
            submit: t.get(Msg::DeliverySubmit).into_owned(),
            working: t.get(Msg::DeliveryWorking).into_owned(),
            busy,
            blocked_reason: blocked.map(|reason| t.get(reason).into_owned()),
            status,
            onsubmit,
            submit_note: t.get(Msg::DeliveryHelp).into_owned(),
            InputControl {
                id: DeliveryField::Date.id(export),
                label: t.get(Msg::DeliveredOnLabel).into_owned(),
                input_type: "date",
                value: date,
                error: error(DeliveryField::Date),
                oninput: move |event: FormEvent| ondate.call(event.value()),
            }
            CheckOption {
                id: DeliveryField::Confirm.id(export),
                label: t.get(acknowledgement).into_owned(),
                checked: acknowledged,
                error: error(DeliveryField::Confirm),
                onchange: move |event: FormEvent| onacknowledged.call(event.checked()),
            }
        }
    }
}

/// The comparison, the fixed statements about copies, and (only when a
/// recorded input was withdrawn or can no longer be read) the retention
/// statement. Shown for an export with a recorded delivery only. A
/// comparison that could not be assessed says so; it is never "no change".
#[component]
pub(crate) fn Comparison(export: u64, comparison: HandoffComparisonWire) -> Element {
    let t = use_text();
    rsx! {
        div { id: "handoff-record-{export}-compare", class: "stack-tight",
            h4 { class: "type-label", "{t.get(Msg::CompareHeading)}" }
            p { id: "handoff-record-{export}-compare-scope", class: "handoff-compare-scope", "{t.get(Msg::CompareScope)}" }
            if comparison.unavailable {
                p { id: "handoff-record-{export}-compare-unavailable", role: "alert", "{t.get(Msg::CompareUnavailable)}" }
            } else if comparison.changes.is_empty() {
                p { id: "handoff-record-{export}-compare-none", "{t.get(Msg::CompareNoChange)}" }
            } else {
                p { id: "handoff-record-{export}-compare-changed", "{t.get(Msg::CompareChanged)}" }
                ul { id: "handoff-record-{export}-changes", class: "stack-tight",
                    for (index, change) in comparison.changes.iter().enumerate() {
                        li { key: "{index}",
                            span { "{change.text}" }
                            if let Some(part) = &change.part {
                                " "
                                span { {t.get(part_line(part)).into_owned()} }
                            }
                        }
                    }
                }
            }
            if comparison.withdrawn_sources {
                p { id: "handoff-record-{export}-copies-kept", class: "handoff-copies-kept", "{t.get(Msg::CopiesKept)}" }
            }
            p { id: "handoff-record-{export}-no-recall", class: "handoff-no-recall", "{t.get(Msg::NoRecall)}" }
        }
    }
}
