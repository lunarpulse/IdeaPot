// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-08 records explicit decision statements independently of understanding.
use crate::agreement_forms::{AgreeNeeds, ProposeWordingForm, ReviseWordingForm, StatementForm};
use crate::controls::{
    ActionControl, ActionKind, DetailDisclosure, EmptyState, FeedbackMessage, Tone,
};
use crate::form::LandingReads;
use crate::i18n::{use_text, Msg, Text};
use crate::impact_forms::NoChangeDisclosure;
use crate::member_states::{
    is_consensus, member_rows, tally_text, MemberStateTable, StatementPosition,
};
use crate::reconsideration::{closed_line, is_open, not_current_line};
use crate::reconsideration_records::ReconsiderationPanel;
use crate::topic_frame::{AgreementSnapshot, TopicFrameState, UnderstandingSnapshot};
use crate::understanding_forms::{UnderstandingStep, UnderstandingStepLink};
use crate::wording_refinement::{
    Refinement, RefinementBase, RefinementEditor, RefinementNote, WordingChangeSection,
};
use crate::wording_suggestions::{
    adoptable, adopted_refinement, adopted_source_status, adopted_source_unusable, adoption_step,
    next_request, AdoptionStep, WordingClarifications,
};
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::*;
use std::rc::Rc;

/// The preview is unsent input, unless the officialization step it belongs to
/// already counts itself: its retained request, or a refinement the member
/// opened from it — on its way, without a known result, or holding input the
/// refinement source already reports. Do not count the same step twice.
fn held_by_preview(
    open: bool,
    step_unconfirmed: bool,
    step_holds_input: bool,
) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: u32::from(open && !step_unconfirmed && !step_holds_input),
        unconfirmed: 0,
    }
}

#[cfg(feature = "server")]
fn service(
) -> Result<ideapot_application::services::agreement::TopicAgreementService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(
        ideapot_application::services::agreement::TopicAgreementService::new(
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
        ),
    )
}
#[cfg(feature = "server")]
pub async fn read_topic_agreement(topic_id: String) -> Result<TopicAgreementWire, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    let topic_id = Uuid::parse_str(&topic_id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    service()?
        .read_reflected_with_premise_candidates(actor_id, topic_id)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[server]
pub async fn read_topic_agreement_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<TopicAgreementWire>, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    let topic_id = Uuid::parse_str(&topic_id)
        .map_err(|_| ServerFnError::new(crate::machine_text::NOT_FOUND))?;
    let (value, position) = service()?
        .read_reflected_with_premise_candidates(actor_id, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}
#[server]
pub async fn submit_agreement(
    request: AgreementCommandWire,
) -> Result<ideapot_wire::WorkbenchResultWire, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::agreement::handle_agreement(
        state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &actor,
        request,
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// The kinds of change that make the agreement read start again.
const AGREEMENT_KINDS: &[ideapot_wire::ChangeKind] = &[
    ideapot_wire::ChangeKind::Topic,
    ideapot_wire::ChangeKind::Understanding,
    ideapot_wire::ChangeKind::Agreement,
];

/// The frame's agreement read (the decision, its members, the consensus). It
/// runs in the frame, not in the panel: the four screens share it, moving
/// between them never reads again, and a failed refresh leaves the last
/// applied read in place. A confirmed S-08 submission (`revision`) and an
/// explicit read again (`reload`) start it again.
pub(crate) fn use_agreement_read(
    topic_id: String,
    revision: Signal<u64>,
    reload: Signal<u64>,
    latch: Signal<crate::topic_frame::FrameLatch>,
) -> crate::topic_frame::PanelRead<crate::topic_frame::AgreementSnapshot> {
    crate::topic_frame::use_panel_read(
        crate::topic_frame::FrameRead::Agreement,
        AGREEMENT_KINDS,
        topic_id,
        revision,
        reload,
        latch,
        read_topic_agreement_reflected,
    )
}

/// The sentence a consensus that is not reached blocks the preview with.
fn block_text(reason: Option<&str>, topic_version: u64) -> Msg {
    match reason {
        Some(crate::machine_text::BLOCK_NO_DECISION) => Msg::BlockNoDecision,
        Some(crate::machine_text::BLOCK_TOO_FEW) => Msg::BlockTooFewMembers,
        Some(crate::machine_text::BLOCK_NOT_CURRENT) => Msg::BlockStatementsNotCurrent {
            version: topic_version,
        },
        Some(crate::machine_text::BLOCK_AGREEMENT_MISSING) => Msg::BlockAgreementMissing,
        _ => Msg::BlockAllAgreed,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PreviewInvalidation {
    ContextChanged,
    WordingChanged,
    ConsensusLost,
}

#[derive(Clone, Copy, PartialEq)]
enum Preview {
    Open {
        topic_version: u64,
        wording_version: u64,
    },
    Invalidated {
        topic_version: u64,
        wording_version: u64,
        cause: PreviewInvalidation,
    },
}

/// Why an open preview no longer holds at the read `data`, if it does not.
fn preview_cause(
    data: &TopicAgreementWire,
    topic_version: u64,
    wording_version: u64,
) -> Option<PreviewInvalidation> {
    if data.topic_version != topic_version {
        Some(PreviewInvalidation::ContextChanged)
    } else if data
        .decision
        .as_ref()
        .map(|decision| decision.wording_version)
        != Some(wording_version)
    {
        Some(PreviewInvalidation::WordingChanged)
    } else if !is_consensus(data) {
        Some(PreviewInvalidation::ConsensusLost)
    } else {
        None
    }
}

/// The decision screen's panel (consensus-panel), in the order a member acts
/// on it (12.25): what changed since the last statements (with the one way to
/// re-check), an open reconsideration, the decision wording with its version,
/// conditions, uncertainty and premises, the member's own statement, the
/// table of related members and the consensus line, the officialization,
/// then what can change the wording (its changes, earlier versions, AI
/// suggestions and the revision) and the statement history. It reads nothing
/// itself: the frame's agreement and understanding reads are drawn, and the
/// forms, the officialization and the wording editor keep their states in the
/// frame.
#[component]
pub fn TopicAgreement(
    /// The page's private session; the AI wording suggestions are read from
    /// it and a request's answer updates it. No read of its own.
    #[props(default)]
    private_session: Option<Signal<Option<ideapot_wire::AiSessionWire>>>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let hydrated = crate::topic_frame::use_hydrated();
    let snapshot = frame.agreement.snapshot();
    let understanding = frame.understanding.snapshot();
    let failed = frame.agreement.failed();
    let version = snapshot
        .as_ref()
        .map(|read| read.data.topic_version.to_string());
    rsx! {
        section {
            id: "decision",
            class: "consensus-panel",
            "data-component": "consensus-panel",
            "data-hydrated": "{hydrated}",
            "data-topic-version": version,
            if let Some(read) = snapshot {
                AgreementBody { read, understanding, private_session }
            } else if failed {
                FeedbackMessage {
                    id: "agreement-load-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::DecisionLoadFailed).into_owned(),
                }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::DecisionLoading)}" }
            }
        }
    }
}

#[component]
fn AgreementBody(
    read: Rc<AgreementSnapshot>,
    understanding: Option<Rc<UnderstandingSnapshot>>,
    private_session: Option<Signal<Option<ideapot_wire::AiSessionWire>>>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let forms = frame.agreement_forms;
    let data = read.data.clone();
    let reload = read.reload;
    let reads = LandingReads {
        workbench: None,
        understanding: understanding.as_ref().map(|read| read.data.clone()),
        agreement: Some(data.clone()),
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: None,
        executions: None,
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    };
    let mut preview = use_signal(|| None::<Preview>);
    // An open official preview is a step the simple view hides and keeps,
    // counted once with the refinement the member may have opened from it.
    crate::work_mode::use_held_input(move || {
        let official = forms.officialization.read();
        let refinement = forms.refinement.read();
        let refinement = refinement.as_ref();
        held_by_preview(
            preview().is_some(),
            official.pending
                || official.unknown
                || refinement.is_some_and(|editor| editor.pending || editor.unknown),
            refinement.is_some_and(Refinement::holds_input),
        )
    });
    let mut refinement_restore_focus = use_signal(|| false);
    let suggestions = frame.suggestions;
    let mut clarify_confirm = suggestions.confirm;
    let mut official = forms.officialization;
    let refinement = forms.refinement;
    let mut editor_generation = forms.refinement_generation;
    // A confirmed refinement lands on the new wording once the read holds it;
    // its sentence goes once the topic moves past that read.
    let _landing = crate::form::use_landing(forms.refinement_landing, reads.clone());
    let refinement_shown = crate::form::use_outcome_shown(forms.refinement_landing);
    let shown_version = crate::form::use_shown_topic_version();
    // The screen is here: a request the frame still sends confirms into its
    // state, and the status sentence takes the focus only while it is.
    use_effect(move || {
        if let Ok(mut state) = official.try_write() {
            state.returned();
        }
    });
    use_drop(move || {
        if let Ok(mut state) = official.try_write() {
            state.left();
        }
    });
    // An open preview that the read no longer supports says so.
    use_effect(use_reactive!(|data| {
        let opened = *preview.peek();
        if let Some(Preview::Open {
            topic_version,
            wording_version,
        }) = opened
        {
            if let Some(cause) = preview_cause(&data, topic_version, wording_version) {
                preview.set(Some(Preview::Invalidated {
                    topic_version: data.topic_version,
                    wording_version,
                    cause,
                }));
            }
        }
    }));
    // A confirmed officialization or refinement closes the preview.
    let confirmed = (official().success, official().refinement_success);
    use_effect(use_reactive!(|confirmed| {
        if confirmed.0.is_some() || confirmed.1.is_some() {
            preview.set(None);
        }
    }));
    // The official record this confirmation made carries the topic version
    // its sentence belongs to: it is said until the topic moves past it.
    let landed = (
        official().success,
        data.official
            .as_ref()
            .map(|status| (status.official_version, status.topic_version)),
    );
    use_effect(use_reactive!(|landed| {
        if let (Some(_), Some((official_version, topic_version))) = landed {
            if let Ok(mut state) = official.try_write() {
                state.landed(official_version, topic_version);
            }
        }
    }));
    // Using a suggestion only fills the editor; nothing is sent.
    let mut use_suggestion = move |number: u32,
                                   confirmed: bool,
                                   topic_version: u64,
                                   decision: &DecisionWordingWire,
                                   viewer_related: bool| {
        let clarification = private_session.as_ref().and_then(|session| {
            session.peek().as_ref().and_then(|current| {
                current
                    .wording_clarifications
                    .iter()
                    .find(|item| item.number == number)
                    .cloned()
            })
        });
        let Some(clarification) = clarification.filter(|item| {
            adoptable(
                item,
                topic_version,
                decision.wording_version,
                viewer_related,
            )
        }) else {
            clarify_confirm.set(None);
            return;
        };
        let step = adoption_step(refinement.peek().as_ref(), confirmed);
        match step {
            AdoptionStep::Blocked => {}
            AdoptionStep::Confirm => clarify_confirm.set(Some(number)),
            AdoptionStep::Open => {
                clarify_confirm.set(None);
                official.write().refinement_success = None;
                let mut editor = refinement;
                editor.set(Some(adopted_refinement(
                    topic_version,
                    decision,
                    &clarification,
                )));
                editor_generation += 1;
            }
        }
    };
    let preview_invalidated = matches!(preview(), Some(Preview::Invalidated { .. }));
    let consensus = is_consensus(&data);
    let rows = member_rows(&data, understanding.as_ref().map(|read| &*read.data));
    let tally = tally_text(&data, t);
    let tally_state = if consensus {
        "consensus"
    } else {
        "not-consensus"
    };
    let block_reason = if !consensus || preview_invalidated {
        let mut text = String::new();
        if preview_invalidated {
            text.push_str(&t.get(Msg::BlockClosePreview));
        }
        text.push_str(&t.get(block_text(
            data.consensus.block_reason.as_deref(),
            data.topic_version,
        )));
        Some(text)
    } else {
        None
    };
    let opener_versions = Preview::Open {
        topic_version: data.topic_version,
        wording_version: data
            .decision
            .as_ref()
            .map_or(0, |decision| decision.wording_version),
    };
    let official_state = official();
    let officialization_failed = official_state.error.clone();
    let preview_now = preview();
    let recheck = recheck_step(
        AgreeNeeds::of(&data, understanding.as_ref().map(|read| &*read.data)),
        data.viewer_related && data.decision.is_some(),
    );
    rsx! {
        div { class: "stack", "data-reflected-cursor": "{read.cursor}",
            if let Some(change) = &data.context_change {
                DecisionChangeBanner {
                    change: change.clone(),
                    topic_id: data.topic_id,
                    topic_version: data.topic_version,
                    recheck,
                }
            }
            if let Some(item) = data.reconsideration.clone().filter(is_open) {
                ReconsiderationPanel { topic_version: data.topic_version, item }
            }
            // Right after the panel's place, open or closed: an unconfirmed
            // confirmation and the sentence of the one that closed it stay.
            NoChangeDisclosure {
                topic_id: data.topic_id,
                topic_version: data.topic_version,
                reconsideration: data.reconsideration.clone(),
                reads: reads.clone(),
                reload_generation: reload,
            }
            section { class: "stack", "aria-labelledby": "decision-wording",
                if let Some(decision) = &data.decision {
                    // <12.29> One gloss for every `Decision wording vN` on this screen.
                    p { class: "type-meta", "data-gloss": "wording", "{t.get(Msg::WordingVersionGloss)}" }
                    h2 {
                        id: "decision-wording",
                        class: "type-heading consensus-panel__wording",
                        tabindex: "-1",
                        {t.get(Msg::DecisionHeading { wording_version: decision.wording_version, topic_version: decision.topic_version }).into_owned()}
                    }
                    p { class: "alignment-record__text", "{decision.wording}" }
                    WordingContext { level: WordingContextLevel::Screen, conditions: decision.conditions.clone(), uncertainty: decision.uncertainty.clone() }
                    DecisionPremises {
                        topic_id: data.topic_id,
                        wording_version: decision.wording_version,
                        premises: decision.premises.clone(),
                        review: decision.premise_review.clone(),
                        truncated: decision.premise_chain_truncated,
                    }
                    p { "{decision.recorded_by} · {utc(decision.recorded_at_micros, &t)}" }
                    if let Some(reason) = &decision.revision_reason {
                        p { {t.get(Msg::RevisionReasonLine { reason: reason.clone() }).into_owned()} }
                    }
                } else {
                    h2 {
                        id: "decision-wording",
                        class: "type-heading consensus-panel__wording",
                        tabindex: "-1",
                        "{t.get(Msg::StatementNoDecision)}"
                    }
                }
                if !data.viewer_related {
                    p { class: "type-meta", "{t.get(Msg::OnlyRelatedMembers)}" }
                }
                ProposeWordingForm { wire: data.clone(), reads: reads.clone(), reload_generation: reload }
            }
            if let Some(decision) = &data.decision {
                section { class: "stack",
                    StatementForm {
                        wire: data.clone(),
                        decision: decision.clone(),
                        reads: reads.clone(),
                        reload_generation: reload,
                    }
                }
            }
            section { class: "stack",
                MemberStateTable { rows, decision_area: true }
                p {
                    class: "consensus-panel__tally",
                    role: "status",
                    "data-state": "{tally_state}",
                    "{tally}"
                }
            }
            section { class: "stack", "aria-labelledby": "next-steps-heading",
                h3 { id: "next-steps-heading", class: "type-label", "{t.get(Msg::NextStepsHeading)}" }
                h4 { class: "type-label", "{t.get(Msg::OfficializationHeading)}" }
                if let Some(status) = data.official.clone() {
                    OfficialStatus { official: status, reconsideration: data.reconsideration.clone() }
                }
                ActionControl {
                    id: "agreement-preview-opener",
                    label: t.get(Msg::PreviewOfficialContent).into_owned(),
                    kind: ActionKind::Primary,
                    blocked_reason: block_reason,
                    onclick: move |_| preview.set(Some(opener_versions)),
                }
                if let Some(version) = official_state.success_shown(shown_version) {
                    p {
                        id: "officialization-status",
                        role: "status",
                        tabindex: "-1",
                        onmounted: move |event| {
                            if official.peek().focus_pending {
                                official.write().focus_applied();
                                spawn(async move {
                                    let _ = event.set_focus(true).await;
                                });
                            }
                        },
                        {t.get(Msg::OfficializedStatus { version }).into_owned()}
                    }
                }
                if let Some(version) = official_state.refinement_success.filter(|_| refinement_shown) {
                    p { id: "wording-refinement-status", role: "status", tabindex: "-1",
                        {t.get(Msg::RefinementSubmittedStatus { version }).into_owned()}
                    }
                }
                if let Some(message) = officialization_failed {
                    FeedbackMessage {
                        id: "officialization-error",
                        tone: Tone::Error,
                        text: t.get(message).into_owned(),
                    }
                }
                if official_state.unknown {
                    if let Some(request) = official_state.retry.clone() {
                        OfficializationRecovery {
                            pending: official_state.pending,
                            onretry: move |_| forms.officialize(request.clone()),
                        }
                    }
                }
                crate::work_mode::WriteRegion {
                    if let Some(Preview::Invalidated { topic_version, wording_version, cause }) = preview_now {
                        section {
                            role: "alert",
                            tabindex: "-1",
                            class: "consensus-panel__change",
                            onmounted: move |event| {
                                if crate::workbench::focus_was_lost() {
                                    spawn(async move {
                                        let _ = event.set_focus(true).await;
                                    });
                                }
                            },
                            onkeydown: move |event| {
                                if event.key() == Key::Escape {
                                    preview.set(None);
                                    crate::workbench::restore_focus("agreement-preview-opener");
                                }
                            },
                            match cause {
                                PreviewInvalidation::ContextChanged => rsx! {
                                    p { {t.get(Msg::PreviewInvalidContext { version: topic_version, wording_version }).into_owned()} }
                                },
                                PreviewInvalidation::WordingChanged => rsx! {
                                    p { {t.get(Msg::PreviewInvalidWording { wording_version }).into_owned()} }
                                },
                                PreviewInvalidation::ConsensusLost => rsx! {
                                    p { {t.get(Msg::PreviewInvalidConsensus { version: topic_version, wording_version }).into_owned()} }
                                },
                            }
                            ActionControl {
                                id: "agreement-preview-invalid-close",
                                label: t.get(Msg::FormClose).into_owned(),
                                kind: ActionKind::Secondary,
                                onclick: move |_| {
                                    preview.set(None);
                                    crate::workbench::restore_focus("agreement-preview-opener");
                                },
                            }
                        }
                    }
                    if consensus {
                        if let Some(decision) = &data.decision {
                            if preview_now == Some(opener_versions) {
                                section {
                                    id: "agreement-preview",
                                    "aria-label": "{t.get(Msg::PreviewRegionName)}",
                                    tabindex: "-1",
                                    class: "stack",
                                    onmounted: move |event| {
                                        spawn(async move {
                                            let _ = event.set_focus(true).await;
                                        });
                                    },
                                    onkeydown: move |event| {
                                        if event.key() == Key::Escape {
                                            preview.set(None);
                                            crate::workbench::restore_focus("agreement-preview-opener");
                                        }
                                    },
                                    h3 { class: "type-label", "{t.get(Msg::OfficialPreviewHeading)}" }
                                    p { {t.get(Msg::DecisionHeading { wording_version: decision.wording_version, topic_version: data.topic_version }).into_owned()} }
                                    p { class: "alignment-record__text", "{decision.wording}" }
                                    WordingContext { level: WordingContextLevel::Preview, conditions: decision.conditions.clone(), uncertainty: decision.uncertainty.clone() }
                                    h4 { class: "type-label", "{t.get(Msg::AgreedBy)}" }
                                    ul {
                                        for member in data.related_members.iter() {
                                            li { key: "{member.handle}", "{member.handle}" }
                                        }
                                    }
                                    p { "{t.get(Msg::PreviewNotFormal)}" }
                                    OfficializeControls {
                                        official: data.official.clone(),
                                        viewer_related: data.viewer_related,
                                        topic_version: data.topic_version,
                                        wording_version: decision.wording_version,
                                        pending: official_state.pending,
                                        recovering: official_state.unknown,
                                        refinement_changed: refinement().as_ref().is_some_and(Refinement::changed),
                                        closes_reconsideration: data.reconsideration.as_ref().filter(|item| is_open(item)).map(|item| (item.reconsideration, item.official_version)),
                                        onofficialize: {
                                            let topic_id = data.topic_id;
                                            let topic_version = data.topic_version;
                                            let wording_version = decision.wording_version;
                                            move |_| {
                                                if official.peek().pending {
                                                    return;
                                                }
                                                let request = official
                                                    .peek()
                                                    .retry
                                                    .clone()
                                                    .filter(|request| request.topic_version == topic_version && request.wording_version == wording_version)
                                                    .unwrap_or_else(|| OfficializeDecisionWire {
                                                        command_id: Uuid::now_v7(),
                                                        topic_id,
                                                        topic_version,
                                                        wording_version,
                                                    });
                                                forms.officialize(request);
                                            }
                                        },
                                    }
                                    if data.viewer_related && refinement().is_none() && !official_state.pending && !official_state.unknown {
                                        ActionControl {
                                            id: "refine-wording",
                                            label: t.get(Msg::RefineWordingAction).into_owned(),
                                            kind: ActionKind::Secondary,
                                            described_by: Some("refine-wording-help".to_owned()),
                                            controls: Some("wording-refinement".to_owned()),
                                            onmounted: move |event: MountedEvent| {
                                                if *refinement_restore_focus.peek() {
                                                    refinement_restore_focus.set(false);
                                                    spawn(async move {
                                                        let _ = event.set_focus(true).await;
                                                    });
                                                }
                                            },
                                            onclick: {
                                                let base = RefinementBase::from_decision(data.topic_version, decision);
                                                move |_| {
                                                    official.write().refinement_success = None;
                                                    let mut editor = refinement;
                                                    editor.set(Some(Refinement::start(base.clone())));
                                                }
                                            },
                                        }
                                        p { id: "refine-wording-help", "{t.get(Msg::RefineWordingHelp)}" }
                                    }
                                    ActionControl {
                                        id: "agreement-preview-close",
                                        label: t.get(Msg::ClosePreview).into_owned(),
                                        kind: ActionKind::Secondary,
                                        onclick: move |_| {
                                            preview.set(None);
                                            crate::workbench::restore_focus("agreement-preview-opener");
                                        },
                                    }
                                }
                            }
                        }
                    }
                }
                crate::work_mode::WriteRegion {
                    if refinement().is_some() {
                        // Keyed by generation: a suggestion used while the editor is
                        // open remounts it with the suggestion's fields.
                        for generation in [editor_generation()] {
                            RefinementEditor {
                                source_status: refinement.read().as_ref().and_then(|state| {
                                    let number = state.adopted_from?;
                                    let current = private_session.as_ref()?.read();
                                    let session = current.as_ref()?;
                                    let wording_version = data.decision.as_ref()?.wording_version;
                                    adopted_source_status(session, number, data.topic_version, wording_version)
                                }),
                                key: "{generation}",
                                refinement,
                                onsubmit: {
                                    let topic_id = data.topic_id;
                                    let topic_version = data.topic_version;
                                    let wording_version = data.decision.as_ref().map_or(0, |decision| decision.wording_version);
                                    move |_| {
                                        if let Some(state) = refinement() {
                                            // A new submit of a filled editor waits for a source that is
                                            // known to be usable; only the retained exact command of an
                                            // unknown outcome is always resent.
                                            let source_unusable = !state.unknown
                                                && state.adopted_from.is_some_and(|number| {
                                                    private_session.as_ref().is_some_and(|session| {
                                                        session.peek().as_ref().is_some_and(|current| {
                                                            adopted_source_unusable(current, number, topic_version, wording_version)
                                                        })
                                                    })
                                                });
                                            if source_unusable {
                                                let mut editor = refinement;
                                                if let Some(open) = editor.write().as_mut() {
                                                    open.error = Some(RefinementNote {
                                                        message: Msg::WordingGuardStale,
                                                        warning: true,
                                                    });
                                                }
                                                return;
                                            }
                                            let request = if state.unknown {
                                                state.retry.clone()
                                            } else {
                                                Some(state.request(topic_id))
                                            };
                                            if let Some(request) = request {
                                                forms.submit_refinement(request);
                                            }
                                        }
                                    }
                                },
                                ondiscard: {
                                    let valid_preview = opener_versions;
                                    let viewer_can_refine = data.viewer_related && consensus;
                                    let topic_version = data.topic_version;
                                    let wording_version = data.decision.as_ref().map_or(0, |decision| decision.wording_version);
                                    move |_| {
                                        let adopted_from = refinement.peek().as_ref().and_then(|state| state.adopted_from);
                                        let mut editor = refinement;
                                        editor.set(None);
                                        if let Some(number) = adopted_from {
                                            refinement_restore_focus.set(false);
                                            let source_unusable = private_session.as_ref().is_some_and(|session| {
                                                session.peek().as_ref().is_some_and(|current| {
                                                    adopted_source_unusable(current, number, topic_version, wording_version)
                                                })
                                            });
                                            let target = if source_unusable {
                                                crate::wording_suggestions::heading_id(number)
                                            } else {
                                                format!("wording-clarification-use-{number}")
                                            };
                                            crate::workbench::restore_focus(&target);
                                            return;
                                        }
                                        let current = official.peek();
                                        let restore_to_refine = viewer_can_refine && preview() == Some(valid_preview) && !current.pending && !current.unknown;
                                        refinement_restore_focus.set(restore_to_refine);
                                        if !restore_to_refine {
                                            crate::workbench::restore_focus("agreement-preview-opener");
                                        }
                                    }
                                },
                            }
                        }
                    }
                }
            }
            // What can change the wording, below what is stated on it.
            section { class: "stack",
                if let Some(decision) = &data.decision {
                    WordingChangeSection { data: (*data).clone() }
                    if !decision.earlier_versions.is_empty() {
                        DetailDisclosure {
                            id: "earlier-wording-versions",
                            summary: t.get(Msg::EarlierWordingVersions).into_owned(),
                            for earlier in decision.earlier_versions.iter() {
                                article { key: "{earlier.wording_version}", class: "alignment-record__entry",
                                    h4 { {t.get(Msg::DecisionHeading { wording_version: earlier.wording_version, topic_version: earlier.topic_version }).into_owned()} }
                                    p { class: "alignment-record__text", "{earlier.wording}" }
                                    WordingContext { level: WordingContextLevel::EarlierVersion, conditions: earlier.conditions.clone(), uncertainty: earlier.uncertainty.clone() }
                                    if !earlier.premises.is_empty() {
                                        p { "{premises_line(&earlier.premises, t)}" }
                                    }
                                    p { "{earlier.recorded_by} · {utc(earlier.recorded_at_micros, &t)}" }
                                    if let Some(reason) = &earlier.revision_reason {
                                        p { {t.get(Msg::RevisionReasonLine { reason: reason.clone() }).into_owned()} }
                                    }
                                }
                            }
                        }
                    }
                    WordingClarifications {
                        topic_version: data.topic_version,
                        wording_version: decision.wording_version,
                        viewer_related: data.viewer_related,
                        session: private_session,
                        request: suggestions.request,
                        confirm: suggestions.confirm,
                        focus: suggestions.focus,
                        away: suggestions.away,
                        adopt_blocked: refinement().as_ref().is_some_and(|state| state.pending || state.unknown),
                        editor_changed: refinement().as_ref().is_some_and(Refinement::changed),
                        onrequest: {
                            let topic_version = data.topic_version;
                            let wording_version = decision.wording_version;
                            move |_| {
                                let Some(session_id) = private_session.as_ref().and_then(|session| {
                                    session.peek().as_ref().map(|current| current.session_id.clone())
                                }) else {
                                    return;
                                };
                                let request = next_request(
                                    suggestions.request.peek().retry.as_ref(),
                                    &session_id,
                                    topic_version,
                                    wording_version,
                                );
                                suggestions.request(request);
                            }
                        },
                        onrecover: move |_| suggestions.recover(),
                        onuse: {
                            let topic_version = data.topic_version;
                            let viewer_related = data.viewer_related;
                            let decision = decision.clone();
                            move |number: u32| use_suggestion(number, false, topic_version, &decision, viewer_related)
                        },
                        onreplace: {
                            let topic_version = data.topic_version;
                            let viewer_related = data.viewer_related;
                            let decision = decision.clone();
                            move |number: u32| use_suggestion(number, true, topic_version, &decision, viewer_related)
                        },
                    }
                }
                ReviseWordingForm { wire: data.clone(), reads: reads.clone(), reload_generation: reload }
            }
            DetailDisclosure {
                id: "statement-history",
                summary: t.get(Msg::StatementHistory).into_owned(),
                if data.history.is_empty() {
                    EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                }
                for (index, record) in data.history.iter().enumerate() {
                    article { key: "{index}", class: "alignment-record__entry",
                        p { "{record.handle}: {history_position(record, t)}" }
                        p { "{history_stamp(record, t)}" }
                        p { "{record.reason.clone().unwrap_or_else(|| t.get(Msg::ReasonNotShared).into_owned())}" }
                    }
                }
            }
        }
    }
}

/// What `Re-check now` opens (12.25): the understanding step while the
/// viewer's own understanding is not aligned at the current version (an
/// `Agree` needs it first), otherwise the viewer's statement on the decision;
/// nothing when neither is the viewer's to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recheck {
    Understanding(UnderstandingStep),
    Statement,
}

fn recheck_step(needs: Option<AgreeNeeds>, statement_offered: bool) -> Option<Recheck> {
    match needs {
        Some(needs) => Some(Recheck::Understanding(needs.step())),
        None => statement_offered.then_some(Recheck::Statement),
    }
}

/// The decision panel's first element while the topic context changed since
/// it was last stated on: what changed, that earlier statements do not count,
/// the one way to re-check (`#decision-recheck`) and the way to the impact.
/// `Re-check now` opens the step that is due in place: the statement form
/// here (an open one stays open), or the understanding form on its screen.
#[component]
fn DecisionChangeBanner(
    change: DecisionContextChangeWire,
    topic_id: Uuid,
    topic_version: u64,
    recheck: Option<Recheck>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    rsx! {
        section { class: "consensus-panel__change", "data-component": "feedback-message",
            // The panel's first heading: an `h2` like the wording's after it.
            h2 { class: "type-label", {t.get(Msg::ContextChangeHeading { version: topic_version }).into_owned()} }
            {context_change_reasons(&change, t)}
            p { {t.get(Msg::ContextChangeStatements { version: topic_version }).into_owned()} }
            p { {t.get(Msg::ContextChangeRecheck { version: topic_version }).into_owned()} }
            div { class: "action-row",
                if let Some(Recheck::Understanding(step)) = recheck {
                    UnderstandingStepLink {
                        id: "decision-recheck".to_owned(),
                        topic_id,
                        step,
                        "{t.get(Msg::RecheckAction)}"
                    }
                }
                if recheck == Some(Recheck::Statement) {
                    ActionControl {
                        id: "decision-recheck",
                        label: t.get(Msg::RecheckAction).into_owned(),
                        kind: ActionKind::Primary,
                        onclick: move |_| {
                            let mut statement = frame.agreement_forms.statement.slot(Uuid::nil()).on_demand;
                            if !statement.peek().open {
                                statement.write().opened();
                            }
                            crate::section_scroll::focus_first_field_when_shown("record-statement-form");
                        },
                    }
                }
                crate::topic_links::InAppLink {
                    id: "decision-impact-link".to_owned(),
                    class: "link-control".to_owned(),
                    href: crate::impact::impact_href(topic_id),
                    "{t.get(Msg::ReviewImpact)}"
                }
            }
        }
    }
}

/// The version and time a history record was made at.
fn history_stamp(record: &DecisionStatementHistoryWire, t: Text) -> String {
    t.get(Msg::TopicVersionAt {
        version: record.topic_version,
        at: utc(record.recorded_at_micros, &t),
    })
    .into_owned()
}

/// The position of a history record as the table names it: its word and the
/// wording version it was stated on.
fn history_position(record: &DecisionStatementHistoryWire, t: Text) -> String {
    t.get(Msg::StatementPosition {
        position: t
            .get(StatementPosition::of_wire(&record.position).msg())
            .into_owned(),
        wording_version: record.wording_version,
    })
    .into_owned()
}

/// The current official record in the decision panel: where it is, whether it
/// is still the current agreement, and how the last reconsideration closed. An
/// open reconsideration is stated by its own section instead.
#[component]
fn OfficialStatus(
    official: OfficialStatusWire,
    reconsideration: Option<ReconsiderationWire>,
) -> Element {
    let t = use_text();
    rsx! {
        p { id: "decision-official-status",
            {t.get(Msg::OfficialRecordLine { official_version: official.official_version, wording_version: official.wording_version, topic_version: official.topic_version }).into_owned()}
        }
        if let Some(OfficialAgreementStateWire::NotCurrent { agreed_topic_version }) = official.agreement {
            p { id: "decision-official-not-current", "{not_current_line(t, official.official_version, agreed_topic_version)}" }
        }
        if let Some(line) = reconsideration.as_ref().and_then(|item| closed_line(t, item)) {
            p { id: "decision-reconsideration-closed", class: "focus-target", tabindex: "-1", "{line}" }
        }
    }
}

/// Recovery remains outside the preview so live context/wording changes cannot
/// discard an unconfirmed command or make the user submit a different one.
#[component]
fn OfficializationRecovery(pending: bool, onretry: EventHandler<MouseEvent>) -> Element {
    let t = use_text();
    rsx! {
        p { id: "officialization-recovery-reason", "{t.get(Msg::OfficializationRecoveryReason)}" }
        ActionControl {
            id: "officialize-recovery",
            label: t.get(Msg::OfficializeAgain).into_owned(),
            kind: ActionKind::Primary,
            busy: pending,
            busy_label: t.get(Msg::ConfirmingOfficialization).into_owned(),
            described_by: Some("officialization-recovery-reason".to_owned()),
            onclick: move |event| onretry.call(event),
        }
    }
}

#[component]
fn OfficializeControls(
    official: Option<OfficialStatusWire>,
    viewer_related: bool,
    topic_version: u64,
    wording_version: u64,
    pending: bool,
    #[props(default)] recovering: bool,
    #[props(default)] refinement_changed: bool,
    /// The open reconsideration (number, official version) a new official
    /// version would close.
    #[props(default)]
    closes_reconsideration: Option<(u64, u64)>,
    onofficialize: EventHandler<MouseEvent>,
) -> Element {
    let t = use_text();
    if refinement_changed {
        if !viewer_related {
            return rsx! { p { "{t.get(Msg::OfficializationOnlyRelated)}" } };
        }
        return rsx! { p { id: "officialize-blocked", "{t.get(Msg::OfficializeBlockedByRefinement)}" } };
    }
    if let Some(official) = official.filter(|official| {
        official.wording_version == wording_version && official.topic_version == topic_version
    }) {
        return rsx! {
            p { {t.get(Msg::AlreadyOfficialAs { official_version: official.official_version, topic_version: official.topic_version }).into_owned()} }
        };
    }
    if !viewer_related {
        return rsx! { p { "{t.get(Msg::OfficializationOnlyRelated)}" } };
    }
    if recovering {
        return rsx! {};
    }
    rsx! {
        p { {t.get(Msg::OfficializeRecords { topic_version }).into_owned()} }
        p { id: "officialize-not-verification", "{t.get(Msg::OfficializeNotVerification)}" }
        if let Some((reconsideration, official_version)) = closes_reconsideration {
            p { id: "officialize-closes-reconsideration",
                {t.get(Msg::OfficializeClosesReconsideration { reconsideration, official_version }).into_owned()}
            }
        }
        ActionControl {
            id: "officialize-decision",
            label: t.get(Msg::OfficializeDecision).into_owned(),
            kind: ActionKind::Primary,
            busy: pending,
            busy_label: t.get(Msg::Officializing).into_owned(),
            described_by: Some("officialize-not-verification".to_owned()),
            onclick: move |event| onofficialize.call(event),
        }
    }
}

/// Context belongs below the wording heading at each placement.
#[derive(Clone, Copy, PartialEq)]
enum WordingContextLevel {
    Screen,
    Preview,
    EarlierVersion,
}

#[component]
fn WordingContext(
    level: WordingContextLevel,
    conditions: Option<String>,
    uncertainty: Option<String>,
) -> Element {
    let t = use_text();
    let none = || t.get(Msg::NoneStated).into_owned();
    let conditions = conditions.unwrap_or_else(none);
    let uncertainty = uncertainty.unwrap_or_else(none);
    rsx! {
        match level {
            WordingContextLevel::Screen => rsx! { h3 { "{t.get(Msg::ConditionsHeading)}" } },
            WordingContextLevel::Preview => rsx! { h4 { "{t.get(Msg::ConditionsHeading)}" } },
            WordingContextLevel::EarlierVersion => rsx! { h5 { "{t.get(Msg::ConditionsHeading)}" } },
        }
        p { "{conditions}" }
        match level {
            WordingContextLevel::Screen => rsx! { h3 { "{t.get(Msg::UncertaintyHeading)}" } },
            WordingContextLevel::Preview => rsx! { h4 { "{t.get(Msg::UncertaintyHeading)}" } },
            WordingContextLevel::EarlierVersion => rsx! { h5 { "{t.get(Msg::UncertaintyHeading)}" } },
        }
        p { "{uncertainty}" }
    }
}

#[cfg(all(test, feature = "server"))]
mod wording_context_tests {
    use super::*;

    #[component]
    fn Hierarchy(level: WordingContextLevel) -> Element {
        let t = use_text();
        rsx! {
            match level {
                WordingContextLevel::Screen => rsx! { h2 { "Wording" } },
                WordingContextLevel::Preview => rsx! { h3 { class: "type-label", "{t.get(Msg::OfficialPreviewHeading)}" } },
                WordingContextLevel::EarlierVersion => rsx! { h4 { "Earlier wording" } },
            }
            WordingContext {
                level,
                conditions: Some("Condition text".to_owned()),
                uncertainty: Some("Uncertainty text".to_owned()),
            }
            if level == WordingContextLevel::Preview {
                h4 { class: "type-label", "{t.get(Msg::AgreedBy)}" }
            }
        }
    }

    #[test]
    fn wording_context_has_exact_headings_for_screen_preview_and_earlier_versions() {
        for (level, child) in [
            (WordingContextLevel::Screen, 3),
            (WordingContextLevel::Preview, 4),
            (WordingContextLevel::EarlierVersion, 5),
        ] {
            let mut dom = VirtualDom::new_with_props(Hierarchy, HierarchyProps { level });
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            let headings = html
                .match_indices("<h")
                .map(|(index, _)| &html[index..index + 3])
                .collect::<Vec<_>>();
            let tag = format!("<h{child}");
            let parent = format!("<h{}", child - 1);
            let mut expected = vec![parent.as_str(), tag.as_str(), tag.as_str()];
            if level == WordingContextLevel::Preview {
                expected.push("<h4");
            }
            assert_eq!(headings, expected, "{html}");
            let conditions = format!("<h{child}>Conditions</h{child}>");
            let uncertainty = format!("<h{child}>Uncertainty</h{child}>");
            let conditions_at = html.find(&conditions).expect("exact conditions heading");
            let uncertainty_at = html.find(&uncertainty).expect("exact uncertainty heading");
            assert!(conditions_at < html.find("Condition text").unwrap());
            assert!(html.find("Condition text").unwrap() < uncertainty_at);
            assert!(uncertainty_at < html.find("Uncertainty text").unwrap());
            if level == WordingContextLevel::Preview {
                let agreed = html
                    .find("<h4 class=\"type-label\">Agreed by</h4>")
                    .expect("agreed by is a sibling of both context headings");
                assert!(html.find("Uncertainty text").unwrap() < agreed);
            }
        }
    }
}

fn premises_line(premises: &[DecisionPremiseWire], t: Text) -> String {
    let claims = premises
        .iter()
        .map(|premise| format!("“{}”", premise.claim))
        .collect::<Vec<_>>()
        .join("; ");
    t.get(Msg::PremisesLine { claims }).into_owned()
}

fn premise_status_text(
    wording_version: u64,
    review: &PremiseReviewWire,
    t: Text,
) -> Option<String> {
    let last = review.changes.last()?.topic_version;
    Some(
        t.get(if review.review_needed {
            Msg::PremiseReviewNeeded {
                wording_version,
                version: last,
            }
        } else {
            Msg::PremiseReviewDone {
                wording_version,
                version: last,
            }
        })
        .into_owned(),
    )
}

#[component]
fn DecisionPremises(
    topic_id: Uuid,
    wording_version: u64,
    premises: Vec<DecisionPremiseWire>,
    review: Option<PremiseReviewWire>,
    truncated: bool,
) -> Element {
    let t = use_text();
    rsx! {
        h4 { "{t.get(Msg::PremisesHeading)}" }
        if premises.is_empty() {
            p { "{t.get(Msg::NoPremisesLinked)}" }
        } else {
            ul { id: "decision-premises",
                for premise in &premises {
                    li { key: "{premise.claim_id}", "data-premise-state": "{premise.state}",
                        "{premise.state}: “{premise.claim}”"
                        if let Some(condition) = &premise.condition {
                            {t.get(Msg::PremiseConditionLine { condition: condition.clone() }).into_owned()}
                        }
                        " "
                        a { class: "link-control", href: format!("#{}", crate::form::record_anchor("claim", &premise.claim_id)), "{t.get(Msg::OpenPremise)}" }
                    }
                }
            }
        }
        if truncated {
            p { id: "decision-premise-truncated", "{t.get(Msg::PremiseChainTruncated)}" }
        }
        if let Some(review) = &review {
            if let Some(status) = premise_status_text(wording_version, review, t) {
                p { id: "decision-premise-status", "{status}" }
                ol { id: "decision-premise-changes",
                    for (index, change) in review.changes.iter().enumerate() {
                        li { key: "{index}",
                            "{change.text}"
                            if change.path.len() >= 2 {
                                p { {t.get(Msg::PremiseChain { path: change.path.iter().map(|claim| format!("“{claim}”")).collect::<Vec<_>>().join(" → ") }).into_owned()} }
                            }
                        }
                    }
                }
                crate::topic_links::InAppLink {
                    id: "decision-premise-impact-link".to_owned(),
                    class: "link-control".to_owned(),
                    href: crate::impact::impact_href(topic_id),
                    "{t.get(Msg::ReviewImpact)}"
                }
            }
        }
    }
}

fn context_change_text(change: &ideapot_wire::agreement::ContextChangeWire, t: Text) -> String {
    let title = change.material_title.clone();
    let reason = change.reason.clone();
    let msg = match change.cause.as_ref().map(|cause| cause.kind.as_str()) {
        Some(crate::machine_text::CAUSE_MATERIAL_WITHDRAWN) => Msg::ContextChangeWithdrawn {
            title,
            version: change.topic_version,
            reason,
        },
        Some(crate::machine_text::CAUSE_MATERIAL_ACCESS_LOST) => Msg::ContextChangeAccessLost {
            title,
            version: change.topic_version,
            reason,
        },
        _ => Msg::ContextChangeVersions {
            title,
            from: change.previous_version,
            to: change.version,
            version: change.topic_version,
            reason,
        },
    };
    t.get(msg).into_owned()
}

fn context_change_reasons(change: &DecisionContextChangeWire, t: Text) -> Element {
    // A populated vector is the application's complete topic-ordered merge of
    // resolved causes and cause-less legacy material explanations.
    rsx! {
        if !change.reasons.is_empty() {
            ul {
                for reason in &change.reasons {
                    li { "{reason}" }
                }
            }
        } else {
            ul {
                for item in &change.changes {
                    li { "{context_change_text(item, t)}" }
                }
            }
            if change.other_topic_changes {
                p { "{t.get(Msg::ContextChangeOther)}" }
            }
        }
    }
}
#[cfg(all(test, feature = "server"))]
mod withdrawal_tests {
    use super::*;
    use ideapot_wire::UiLocale;
    #[test]
    fn withdrawn_and_unavailable_context_causes_are_not_revision_arrows() {
        use ideapot_wire::{
            agreement::ContextChangeWire,
            workbench::{ChangeCauseWire, ChangeTargetWire},
        };
        let mut change = ContextChangeWire {
            topic_version: 4,
            material_id: Uuid::from_u128(1),
            material_title: "Memo".into(),
            previous_version: 0,
            version: 1,
            reason: "Gone".into(),
            cause: None,
        };
        for (kind, text) in [
            ("MaterialWithdrawn", "withdrawn"),
            ("MaterialAccessLost", "original location unavailable"),
        ] {
            change.cause = Some(ChangeCauseWire {
                kind: kind.into(),
                target: ChangeTargetWire::Material {
                    id: change.material_id,
                },
                event_id: Uuid::from_u128(2),
            });
            let rendered = context_change_text(&change, Text::new(UiLocale::En));
            assert!(rendered.contains(text));
            assert!(rendered.contains("Reason: Gone"));
            assert!(!rendered.contains('→'));
        }
    }

    #[component]
    fn ContextChangeHarness(change: DecisionContextChangeWire) -> Element {
        let t = use_text();
        context_change_reasons(&change, t)
    }

    fn render_context_change(reasons: Vec<String>, other_topic_changes: bool) -> String {
        let change = DecisionContextChangeWire {
            since_topic_version: 3,
            changes: vec![ContextChangeWire {
                material_id: Uuid::from_u128(1),
                material_title: "Legacy memo".into(),
                previous_version: 1,
                version: 2,
                topic_version: 4,
                reason: "Corrected evidence".into(),
                cause: None,
            }],
            other_topic_changes,
            reasons,
        };
        let mut vdom =
            VirtualDom::new_with_props(ContextChangeHarness, ContextChangeHarnessProps { change });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn claim_and_invariant_reasons_replace_legacy_context_descriptions() {
        for reason in [
            "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty",
            "Invariant “Keep the audit trail” was revised to v2",
        ] {
            let html = render_context_change(vec![reason.into()], true);
            assert!(html.contains(reason));
            assert!(!html.contains("Legacy memo"));
            assert!(!html.contains("Topic context changed (purpose"));
        }
    }

    #[test]
    fn multiple_context_change_reasons_render_once_in_order() {
        let claim = "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty";
        let invariant = "Invariant “Keep the audit trail” was revised to v2";
        let html = render_context_change(vec![claim.into(), invariant.into()], true);
        assert!(html.find(claim).unwrap() < html.find(invariant).unwrap());
        assert_eq!(html.matches(claim).count(), 1);
        assert_eq!(html.matches(invariant).count(), 1);
        assert!(!html.contains("Legacy memo"));
        assert!(!html.contains("Topic context changed (purpose"));
    }

    #[test]
    fn empty_reasons_preserve_material_and_other_topic_change_descriptions() {
        for other_topic_changes in [false, true] {
            let html = render_context_change(vec![], other_topic_changes);
            assert!(html.contains("Legacy memo v1 → v2 · Topic v4. Reason: Corrected evidence"));
            assert_eq!(
                html.contains("Topic context changed (purpose, invariants, key questions, members or a corrected claim)."),
                other_topic_changes
            );
        }
    }

    #[test]
    fn merged_legacy_and_specific_reasons_render_once_in_topic_order() {
        let earlier = "Invariant “Keep provenance” was revised to v2";
        let legacy = "Legacy memo v1 → v2 · Topic v4. Reason: Corrected evidence";
        let later =
            "A claim was corrected after an objection: “Pilot is safe” Uncertainty → Verified fact";
        let html = render_context_change(vec![earlier.into(), legacy.into(), later.into()], true);
        assert!(html.find(earlier).unwrap() < html.find(legacy).unwrap());
        assert!(html.find(legacy).unwrap() < html.find(later).unwrap());
        assert_eq!(html.matches(legacy).count(), 1);
        assert!(html.contains("Corrected evidence"));
    }
}

#[cfg(all(test, feature = "server"))]
mod officialization_tests {
    use super::*;
    use crate::agreement_forms::officialization_failure;
    use ideapot_wire::UiLocale;

    #[component]
    fn ControlsHarness(
        viewer_related: bool,
        official: Option<OfficialStatusWire>,
        pending: bool,
        #[props(default)] refinement_changed: bool,
    ) -> Element {
        rsx! { OfficializeControls { official, viewer_related, topic_version: 7, wording_version: 2, pending, refinement_changed, onofficialize: move |_| {} } }
    }

    fn render(viewer_related: bool, official: Option<OfficialStatusWire>, pending: bool) -> String {
        let mut dom = VirtualDom::new_with_props(
            ControlsHarness,
            ControlsHarnessProps {
                official,
                viewer_related,
                pending,
                refinement_changed: false,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn changed_refinement_blocks_even_already_official_and_keeps_unrelated_notice() {
        for viewer_related in [false, true] {
            let mut dom = VirtualDom::new_with_props(
                ControlsHarness,
                ControlsHarnessProps {
                    official: Some(OfficialStatusWire {
                        official_version: 1,
                        topic_version: 7,
                        wording_version: 2,
                        agreement: None,
                    }),
                    viewer_related,
                    pending: false,
                    refinement_changed: true,
                },
            );
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert_eq!(html.contains("officialize-blocked"), viewer_related);
            assert_eq!(
                html.contains("Only related members can officialize"),
                !viewer_related
            );
            assert!(!html.contains("<button"));
            assert!(!html.contains("already official"));
        }
    }

    #[test]
    fn only_related_members_see_the_officialization_action() {
        let denied = render(false, None, false);
        assert!(denied.contains("Only related members can officialize this decision."));
        assert!(!denied.contains("<button"));
        let allowed = render(true, None, false);
        assert!(allowed.contains("Officialize decision"));
        assert!(allowed.contains("Officializing is not verification."));
        assert!(allowed.contains("aria-describedby=\"officialize-not-verification\""));
        assert!(!allowed.contains("role=\"status\""));
        assert!(!allowed.contains("role=\"alert\""));
        assert!(!allowed.contains("<article"));
        let pending = render(true, None, true);
        assert!(pending.contains("Officializing…"));
        assert!(pending.contains("disabled"));
    }

    #[test]
    fn already_official_wording_has_no_action_but_new_context_does() {
        let status = OfficialStatusWire {
            official_version: 3,
            wording_version: 2,
            topic_version: 7,
            agreement: None,
        };
        let html = render(true, Some(status.clone()), false);
        assert!(
            html.contains("This wording is already official as official version 3 at Topic v7.")
        );
        assert!(!html.contains("<button"));
        let html = render(
            true,
            Some(OfficialStatusWire {
                topic_version: 6,
                ..status
            }),
            false,
        );
        assert!(html.contains("Officialize decision"));
    }

    #[component]
    fn RecoveryHarness(official: Option<OfficialStatusWire>, pending: bool) -> Element {
        rsx! {
            OfficializeControls { official, viewer_related: true, topic_version: 7, wording_version: 2, pending, recovering: true, onofficialize: move |_| {} }
            OfficializationRecovery { pending, onretry: move |_| {} }
        }
    }

    #[test]
    fn outcome_unknown_keeps_recovery_after_live_official_status_without_a_new_action() {
        for official in [
            None,
            Some(OfficialStatusWire {
                official_version: 3,
                wording_version: 2,
                topic_version: 7,
                agreement: None,
            }),
        ] {
            for pending in [false, true] {
                let mut dom = VirtualDom::new_with_props(
                    RecoveryHarness,
                    RecoveryHarnessProps {
                        official: official.clone(),
                        pending,
                    },
                );
                dom.rebuild_in_place();
                let html = dioxus_ssr::render(&dom);
                assert!(html.contains("id=\"officialize-recovery\""));
                assert!(html.contains("aria-describedby=\"officialization-recovery-reason\""));
                assert!(!html.contains("id=\"officialize-decision\""));
                assert_eq!(html.matches("<button").count(), 1);
                assert_eq!(html.contains("disabled"), pending);
                assert!(html.contains(if pending {
                    "Confirming officialization…"
                } else {
                    "Officialize again to confirm"
                }));
                if official.is_some() {
                    assert!(html.contains(
                        "This wording is already official as official version 3 at Topic v7."
                    ));
                }
            }
        }
    }

    #[test]
    fn officialization_errors_preserve_known_outcomes_and_uncertain_retries() {
        for (error, expected) in [
            ("Context changed since you loaded it; reload to compare", "the topic, the wording or the statements changed"),
            ("Officializing requires explicit agreement from every related member on the current wording at the current topic version.", "every related member must explicitly agree"),
            ("This wording is already official at the current topic version.", "This wording is already official"),
            ("Only related members can officialize this decision.", "Only related members"),
            ("not found", "Topic unavailable"),
            ("unavailable", "Outcome unknown: officialization may or may not have been recorded."),
        ] {
            assert!(Text::new(UiLocale::En)
                .get(officialization_failure(&ServerFnError::new(error)))
                .contains(expected));
        }
    }

    #[component]
    fn ClosesHarness(closes_reconsideration: Option<(u64, u64)>) -> Element {
        rsx! { OfficializeControls { official: None, viewer_related: true, topic_version: 9, wording_version: 2, pending: false, closes_reconsideration, onofficialize: move |_| {} } }
    }

    #[test]
    fn officializing_during_reconsideration_says_it_closes_it_after_the_not_verification_line() {
        let render = |closes_reconsideration| {
            let mut dom = VirtualDom::new_with_props(
                ClosesHarness,
                ClosesHarnessProps {
                    closes_reconsideration,
                },
            );
            dom.rebuild_in_place();
            dioxus_ssr::render(&dom)
        };
        let html = render(Some((1, 1)));
        let line = "<p id=\"officialize-closes-reconsideration\">Officializing closes reconsideration 1. Official version 1 then stays as a past official version.</p>";
        assert!(
            html.contains(&format!(
                "stay open.</p>{line}<button id=\"officialize-decision\""
            )),
            "{html}"
        );
        assert!(
            html.contains("aria-describedby=\"officialize-not-verification\""),
            "the action keeps its description: {html}"
        );
        assert!(!render(None).contains("officialize-closes-reconsideration"));
    }

    fn reconsideration(status: ReconsiderationStatusWire) -> ReconsiderationWire {
        ReconsiderationWire {
            reconsideration: 1,
            official_version: 1,
            agreed_topic_version: 6,
            opened_topic_version: 7,
            opened_at_micros: 0,
            status,
            closed_topic_version: (status != ReconsiderationStatusWire::Open).then_some(8),
            closed_at_micros: (status != ReconsiderationStatusWire::Open).then_some(0),
            reofficialized_as: (status == ReconsiderationStatusWire::Reofficialized).then_some(2),
            causes: vec![],
            confirmations: vec![],
            confirmed: 0,
            required: 2,
            too_few: false,
            viewer_may_confirm: false,
            viewer_confirmed: false,
        }
    }

    #[component]
    fn StatusHarness(
        official: OfficialStatusWire,
        reconsideration: Option<ReconsiderationWire>,
    ) -> Element {
        rsx! { OfficialStatus { official, reconsideration } }
    }

    fn render_status(
        agreement: Option<OfficialAgreementStateWire>,
        reconsideration: Option<ReconsiderationWire>,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(
            StatusHarness,
            StatusHarnessProps {
                official: OfficialStatusWire {
                    official_version: 1,
                    wording_version: 2,
                    topic_version: 6,
                    agreement,
                },
                reconsideration,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn the_official_status_states_not_current_and_closed_reconsiderations_only() {
        let status = "<p id=\"decision-official-status\">Official version 1 records decision wording v2 at Topic v6. Read it in the Official view of the topic workbench.</p>";
        let current = render_status(None, None);
        assert_eq!(current, status);
        let html = render_status(
            Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version: 6,
            }),
            None,
        );
        assert_eq!(html, format!("{status}<p id=\"decision-official-not-current\">Official version 1 is no longer the current agreement: the topic changed after Topic v6 without a change that opens reconsideration. It stays the official content.</p>"));
        let open = render_status(
            Some(OfficialAgreementStateWire::UnderReconsideration {
                reconsideration: 1,
                since_topic_version: 7,
            }),
            Some(reconsideration(ReconsiderationStatusWire::Open)),
        );
        assert_eq!(open, status, "the open reconsideration has its own section");
        let html = render_status(
            None,
            Some(reconsideration(ReconsiderationStatusWire::NoChangeNeeded)),
        );
        assert!(html.ends_with("<p id=\"decision-reconsideration-closed\" class=\"focus-target\" tabindex=\"-1\">Reconsideration 1 closed at Topic v8: every related member confirmed that no change is needed.</p>"), "{html}");
        let html = render_status(
            None,
            Some(reconsideration(ReconsiderationStatusWire::Reofficialized)),
        );
        assert!(html.ends_with("<p id=\"decision-reconsideration-closed\" class=\"focus-target\" tabindex=\"-1\">Reconsideration 1 closed when the decision was officialized again as official version 2.</p>"), "{html}");
        for html in [current, open] {
            assert!(!html.contains("role="), "{html}");
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod premise_tests {
    use super::*;
    use ideapot_wire::UiLocale;

    const P: &str = "Most decisions are written down";
    const Q: &str = "Teams keep meeting notes";

    fn premise(id: u128, claim: &str, condition: Option<&str>) -> DecisionPremiseWire {
        DecisionPremiseWire {
            claim_id: Uuid::from_u128(id),
            claim: claim.into(),
            state: "Conditional assumption".into(),
            condition: condition.map(Into::into),
        }
    }

    fn change(topic_version: u64, path: &[&str]) -> PremiseChangeWire {
        PremiseChangeWire {
            topic_version,
            premise_claim_id: Uuid::from_u128(10),
            text: format!("Premise changed — review needed: “{Q}”, on which decision premise “{P}” depends, changed from Conditional assumption to Uncertainty at Topic v{topic_version}."),
            path: path.iter().map(|claim| (*claim).into()).collect(),
        }
    }

    #[component]
    fn PremisesHarness(
        premises: Vec<DecisionPremiseWire>,
        review: Option<PremiseReviewWire>,
        truncated: bool,
    ) -> Element {
        rsx! { DecisionPremises { topic_id: Uuid::from_u128(7), wording_version: 2, premises, review, truncated } }
    }

    fn render(
        premises: Vec<DecisionPremiseWire>,
        review: Option<PremiseReviewWire>,
        truncated: bool,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(
            PremisesHarness,
            PremisesHarnessProps {
                premises,
                review,
                truncated,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn wording_without_premises_says_none_linked_only() {
        let html = render(Vec::new(), None, false);
        assert!(html.contains("<h4>Premises</h4>"));
        assert!(html.contains("<p>No premises linked.</p>"));
        for absent in [
            "decision-premises",
            "decision-premise-truncated",
            "decision-premise-status",
            "decision-premise-changes",
            "role=\"status\"",
            "role=\"alert\"",
            "<article",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn linked_premises_show_state_condition_and_claim_anchor() {
        let html = render(
            vec![premise(10, P, Some("Audit first")), premise(11, Q, None)],
            None,
            true,
        );
        assert!(html.contains("<ul id=\"decision-premises\">"));
        assert!(html.contains("data-premise-state=\"Conditional assumption\""));
        assert!(html.contains(&format!(
            "Conditional assumption: “{P}” Condition: Audit first"
        )));
        assert!(html.contains(&format!("Conditional assumption: “{Q}”")));
        assert!(!html.contains(&format!("“{Q}” Condition:")));
        assert!(html.contains(&format!(
            "href=\"#{}\"",
            crate::form::record_anchor("claim", &Uuid::from_u128(10))
        )));
        assert!(!html.contains(&Uuid::from_u128(10).to_string()));
        assert_eq!(html.matches("Open premise").count(), 2);
        assert!(html.contains("<p id=\"decision-premise-truncated\">Dependencies more than 8 steps away or beyond 64 claims are not followed for this wording.</p>"));
        assert!(!html.contains("No premises linked."));
        assert!(!html.contains("decision-premise-status"));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains("<article"));
    }

    #[test]
    fn premise_review_states_need_and_resolution_with_chain_lines() {
        let changes = vec![change(5, &[P]), change(7, &[P, Q])];
        let html = render(
            vec![premise(10, P, None)],
            Some(PremiseReviewWire {
                review_needed: true,
                changes: changes.clone(),
            }),
            false,
        );
        assert!(html.contains("<p id=\"decision-premise-status\">Premise changed — review needed. A premise of decision wording v2 changed at Topic v7.</p>"));
        assert!(html.contains("<ol id=\"decision-premise-changes\">"));
        assert!(html.contains(&changes[0].text));
        assert!(html.contains(&changes[1].text));
        assert_eq!(html.matches("Chain: ").count(), 1);
        assert!(html.contains(&format!("<p>Chain: “{P}” → “{Q}”</p>")));
        let resolved = render(
            vec![premise(10, P, None)],
            Some(PremiseReviewWire {
                review_needed: false,
                changes,
            }),
            false,
        );
        assert!(resolved.contains("Premise changed at Topic v7. Every related member stated on decision wording v2 again since."));
        assert!(!resolved.contains("review needed. A premise"));
        assert!(!resolved.contains("role=\"status\""));
        assert!(!resolved.contains("role=\"alert\""));
    }

    #[test]
    fn premise_changes_are_followed_by_the_impact_review_link_only() {
        let link = "<a id=\"decision-premise-impact-link\" class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact\">Review the impact</a>";
        let changes = vec![change(7, &[P, Q])];
        let html = render(
            vec![premise(10, P, None)],
            Some(PremiseReviewWire {
                review_needed: true,
                changes: changes.clone(),
            }),
            false,
        );
        assert!(html.contains(&format!("</ol>{link}")), "{html}");
        assert!(html.find(&changes[0].text).unwrap() < html.find(link).unwrap());
        assert_eq!(html.matches("Review the impact").count(), 1);
        for review in [
            None,
            Some(PremiseReviewWire {
                review_needed: false,
                changes: Vec::new(),
            }),
        ] {
            let html = render(vec![premise(10, P, None)], review, false);
            assert!(!html.contains("Review the impact"), "{html}");
        }
    }

    #[test]
    fn premise_lines_quote_claims() {
        assert_eq!(
            premises_line(
                &[premise(10, P, None), premise(11, Q, Some("c"))],
                Text::new(UiLocale::En)
            ),
            format!("Premises: “{P}”; “{Q}”")
        );
    }
}

#[cfg(all(test, feature = "server"))]
mod screen_tests {
    use super::*;
    use crate::form::tests::fixtures;
    use crate::member_states::tests::{agreement, check, decision, member, understanding};
    use ideapot_wire::agreement::{
        DecisionStatementWire, DecisionUnderstandingWire, TopicAgreementWire,
    };
    use ideapot_wire::understanding::TopicUnderstandingWire;
    use ideapot_wire::UiLocale;

    #[derive(Clone, PartialEq)]
    struct Shown {
        agreement: TopicAgreementWire,
        understanding: Option<TopicUnderstandingWire>,
        locale: UiLocale,
    }

    #[component]
    fn Harness(shown: Shown) -> Element {
        use_context_provider(|| shown.locale);
        let workbench = fixtures::topic_data(vec![]);
        crate::test_support::provide_frame_reads(
            &workbench,
            shown.understanding.clone(),
            Some(shown.agreement.clone()),
        );
        rsx! { TopicAgreement {} }
    }

    fn render(shown: Shown) -> String {
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn statement(position: &str, topic_version: u64) -> DecisionStatementWire {
        DecisionStatementWire {
            position: position.into(),
            wording_version: 1,
            topic_version,
            reason: Some(format!("{position} because")),
            recorded_at_micros: 0,
        }
    }

    /// The viewer is `owner`; `observer` is the other related member. There is
    /// a decision at wording v1; the owner agreed, the observer has not stated.
    fn shown(locale: UiLocale) -> Shown {
        let mut members = vec![member("owner", true), member("observer", false)];
        members[0].statement = Some(statement("Agree", 3));
        let mut together = agreement(members);
        together.decision = Some(decision());
        together.consensus.agree = 1;
        together.consensus.not_stated = 1;
        together.consensus.block_reason = Some("AgreementMissing".into());
        let mut mine = understanding();
        mine.topic_version = 3;
        mine.my_checks = vec![check("Aligned", 3)];
        Shown {
            agreement: together,
            understanding: Some(mine),
            locale,
        }
    }

    fn at(html: &str, needle: &str) -> usize {
        html.find(needle)
            .unwrap_or_else(|| panic!("{needle:?} missing in {html}"))
    }

    #[test]
    fn the_decision_area_leads_with_the_change_the_wording_and_the_statement() {
        let mut changed = shown(UiLocale::En);
        changed.agreement.context_change = Some(DecisionContextChangeWire {
            since_topic_version: 2,
            changes: vec![],
            other_topic_changes: false,
            reasons: vec!["Invariant “Keep evidence” was revised to v2".into()],
        });
        if let Some(decision) = changed.agreement.decision.as_mut() {
            decision.conditions = Some("Audit first".into());
        }
        let html = render(changed);
        assert!(
            html.contains("data-component=\"consensus-panel\""),
            "{html}"
        );
        assert!(html.contains("data-topic-version=\"3\""), "{html}");
        // The change is the panel's first element.
        let body = &html[at(&html, "<div class=\"stack\" data-reflected-cursor=")..];
        let body = &body[at(body, ">") + 1..];
        assert!(
            body.starts_with("<section class=\"consensus-panel__change\""),
            "{body}"
        );
        // Then the wording with its conditions, the member's own statement,
        // the members and the consensus, the officialization, what can change
        // the wording and the history.
        let order = [
            at(&html, "class=\"consensus-panel__change\""),
            at(&html, "id=\"decision-recheck\""),
            at(&html, "id=\"decision-wording\""),
            at(&html, ">Pilot<"),
            at(&html, "Audit first"),
            at(&html, "id=\"record-statement-toggle\""),
            at(&html, "class=\"member-states\""),
            at(&html, "class=\"consensus-panel__tally\""),
            at(&html, "id=\"next-steps-heading\""),
            at(&html, "id=\"agreement-preview-opener\""),
            at(&html, "id=\"revise-wording-toggle\""),
            at(&html, "id=\"statement-history\""),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        // Without a change the panel leads with the wording.
        let unchanged = render(shown(UiLocale::En));
        assert!(
            !unchanged.contains("consensus-panel__change"),
            "{unchanged}"
        );
        let body = &unchanged[at(&unchanged, "<div class=\"stack\" data-reflected-cursor=")..];
        let body = &body[at(body, ">") + 1..];
        assert!(
            body.starts_with("<section class=\"stack\" aria-labelledby=\"decision-wording\""),
            "{body}"
        );
        assert!(
            at(&unchanged, "id=\"record-statement-toggle\"")
                < at(&unchanged, "class=\"member-states\""),
            "{unchanged}"
        );
        assert!(html.contains("Decision wording v1 · Topic v3"), "{html}");
        // One wording gloss for the screen, above the first wording heading.
        assert_eq!(html.matches("data-gloss=\"wording\"").count(), 1, "{html}");
        assert!(
            at(&html, "data-gloss=\"wording\"") < at(&html, "Decision wording v1 · Topic v3"),
            "{html}"
        );
        // The members: the viewer agreed at the current version; the other
        // member's alignment is a limit; the consensus line is the server's.
        assert!(html.contains("data-state=\"agree\">Agree (v1)<"), "{html}");
        assert!(
            html.contains("data-state=\"not-stated\">Not stated<"),
            "{html}"
        );
        assert!(
            html.contains("data-state=\"limit\">Not shared with you<"),
            "{html}"
        );
        assert!(
            html.contains("data-state=\"not-consensus\"")
                && html.contains("Not consensus — of 2 related members: 1 agree, 1 not stated"),
            "{html}"
        );
        // The repeated notices are gone.
        for gone in [
            "An understanding check records understanding; it does not mean agreement with this decision.",
            "Official content can be previewed only after every related member has explicitly agreed.",
            "Reload decision",
            "Read at ",
        ] {
            assert!(!html.contains(gone), "{gone}: {html}");
        }
        assert_eq!(
            crate::member_states::tests::present(
                &crate::member_states::tests::legacy_markup(),
                &["Reload decision", "Read at "],
            ),
            ["Reload decision", "Read at "]
        );
        // The proposal is not offered once a decision exists; the revision,
        // the statement and the preview opener are.
        assert!(!html.contains("id=\"propose-wording-toggle\""), "{html}");
        // Positive control: with no decision it is, and the revision is not.
        let mut empty = shown(UiLocale::En);
        empty.agreement.decision = None;
        let html = render(empty);
        assert!(html.contains("id=\"propose-wording-toggle\""), "{html}");
        assert!(!html.contains("id=\"revise-wording-toggle\""), "{html}");
        assert!(!html.contains("id=\"record-statement-toggle\""), "{html}");
        assert!(
            html.contains("data-state=\"no-decision\">No decision wording yet<"),
            "{html}"
        );
    }

    #[test]
    fn the_preview_opener_states_its_block_reason() {
        for (reason, sentence) in [
            ("NoDecision", "Propose decision wording before collecting agreement."),
            (
                "TooFewRelatedMembers",
                "Consensus needs at least two related members; one person&#39;s declaration is not consensus.",
            ),
            (
                "StatementsNotCurrent",
                "The topic context changed after statements were recorded; statements at earlier topic versions do not count. Every related member must state again at Topic v3.",
            ),
            (
                "AgreementMissing",
                "Explicit agreement from all related members has not been collected. Silence or a product owner&#39;s sole declaration is not consensus.",
            ),
        ] {
            let mut blocked = shown(UiLocale::En);
            blocked.agreement.consensus.block_reason = Some(reason.into());
            let html = render(blocked);
            let opener = &html[at(&html, "id=\"agreement-preview-opener\"")..];
            let opener = &opener[..opener.find("</button>").unwrap()];
            assert!(opener.contains("aria-disabled=\"true\""), "{reason}: {html}");
            assert!(
                opener.contains("aria-describedby=\"agreement-preview-opener-reason\""),
                "{reason}: {opener}"
            );
            assert!(html.contains(sentence), "{reason}: {html}");
        }
        // Consensus: the opener is not blocked and says nothing.
        let mut agreed = shown(UiLocale::En);
        agreed.agreement.consensus.outcome = "Consensus".into();
        agreed.agreement.consensus.block_reason = None;
        let html = render(agreed);
        let opener = &html[at(&html, "id=\"agreement-preview-opener\"")..];
        let opener = &opener[..opener.find("</button>").unwrap()];
        assert!(!opener.contains("aria-disabled"), "{opener}");
        assert!(!html.contains("agreement-preview-opener-reason"), "{html}");
        assert!(
            html.contains("Consensus — all 2 related members agree to wording v1."),
            "{html}"
        );
        assert!(html.contains("data-state=\"consensus\""), "{html}");
    }

    #[test]
    fn a_context_change_leads_the_panel_with_its_reasons() {
        let mut changed = shown(UiLocale::En);
        changed.agreement.context_change = Some(DecisionContextChangeWire {
            since_topic_version: 2,
            changes: vec![],
            other_topic_changes: false,
            reasons: vec!["Invariant “Keep evidence” was revised to v2".into()],
        });
        let html = render(changed);
        let order = [
            // An `h2`, as the panel's first heading (the wording's follows).
            at(
                &html,
                "<h2 class=\"type-label\">Changed at Topic v3: re-check before you state</h2>",
            ),
            at(&html, "Invariant “Keep evidence” was revised to v2"),
            at(&html, ">Re-check now</"),
            at(&html, "id=\"decision-impact-link\""),
            at(&html, "id=\"decision-wording\""),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        assert!(html.contains("Review the impact"), "{html}");
        // "Not current" is the header's sentence for a read that failed, never
        // the change's.
        assert!(!html.contains("Not current"), "{html}");
        assert_eq!(html.matches("id=\"decision-recheck\"").count(), 1, "{html}");
    }

    #[test]
    fn the_recheck_action_opens_the_step_that_is_due() {
        use crate::agreement_forms::AgreeNeeds;
        use crate::understanding_forms::UnderstandingStep;
        // While the viewer's understanding is not aligned at the current
        // version, the understanding comes first (a key question when there is
        // nothing to check against); otherwise the statement; nothing when
        // neither is the viewer's.
        for (needs, statement_offered, expected) in [
            (
                Some(AgreeNeeds::CheckFirst { version: 3 }),
                true,
                Some(Recheck::Understanding(UnderstandingStep::Check)),
            ),
            (
                Some(AgreeNeeds::CheckFirst { version: 3 }),
                false,
                Some(Recheck::Understanding(UnderstandingStep::Check)),
            ),
            (
                Some(AgreeNeeds::KeyQuestionFirst { version: 3 }),
                true,
                Some(Recheck::Understanding(UnderstandingStep::KeyQuestion)),
            ),
            (None, true, Some(Recheck::Statement)),
            (None, false, None),
        ] {
            assert_eq!(
                recheck_step(needs, statement_offered),
                expected,
                "{needs:?} {statement_offered}"
            );
        }
        // In the panel: the viewer aligned at v3 re-checks the statement, here,
        // and an open statement form stays open with its draft.
        let aligned_html = render(changed_shown(vec![check("Aligned", 3)], vec![question()]));
        // The statement is opened in place: a button, never a link.
        assert!(
            aligned_html.contains("<button id=\"decision-recheck\""),
            "{aligned_html}"
        );
        assert!(
            !aligned_html.contains("<a id=\"decision-recheck\""),
            "{aligned_html}"
        );
        // The understanding step is another screen: a real link to it.
        for (checks, questions) in [
            (vec![check("Held", 3)], vec![question()]),
            (vec![], vec![question()]),
            (vec![], vec![]),
        ] {
            let due = render(changed_shown(checks, questions));
            assert!(due.contains("<a id=\"decision-recheck\""), "{due}");
            assert!(!due.contains("<button id=\"decision-recheck\""), "{due}");
            assert!(due.contains("/understanding\""), "{due}");
        }
        let aligned = changed_shown(vec![check("Aligned", 3)], vec![question()]);
        let (dom, frame, html) = click_recheck(aligned, true);
        assert!(!html.contains("arrived=understanding"), "{html}");
        let statement = dom.in_runtime(|| frame.agreement_forms.statement.slot(Uuid::nil()));
        assert!(dom.in_runtime(|| statement.on_demand.peek().open));
        assert_eq!(
            dom.in_runtime(|| statement.model.peek().draft.reason.clone()),
            "Typed reason"
        );
        assert!(focus_asked("record-statement-form"));
        let check_form = dom.in_runtime(|| frame.understanding_forms.check.slot(Uuid::nil()));
        assert!(!dom.in_runtime(|| check_form.on_demand.peek().open));
        // Not aligned at v3 (held, or aligned at v2 only): the understanding
        // screen, with the check open and focused; the statement form and its
        // draft stay as they were.
        for checks in [vec![check("Held", 3)], vec![check("Aligned", 2)], vec![]] {
            let held = changed_shown(checks.clone(), vec![question()]);
            let (dom, frame, html) = click_recheck(held, true);
            assert!(html.contains("arrived=understanding"), "{checks:?}: {html}");
            let check_form = dom.in_runtime(|| frame.understanding_forms.check.slot(Uuid::nil()));
            assert!(
                dom.in_runtime(|| check_form.on_demand.peek().open),
                "{checks:?}"
            );
            assert!(focus_asked("check-understanding-form"), "{checks:?}");
            let statement = dom.in_runtime(|| frame.agreement_forms.statement.slot(Uuid::nil()));
            assert!(dom.in_runtime(|| statement.on_demand.peek().open));
            assert_eq!(
                dom.in_runtime(|| statement.model.peek().draft.reason.clone()),
                "Typed reason"
            );
        }
        // Nothing to check against: the key question form instead.
        let empty = changed_shown(vec![], vec![]);
        let (dom, frame, html) = click_recheck(empty, false);
        assert!(html.contains("arrived=understanding"), "{html}");
        let key = dom.in_runtime(|| frame.understanding_forms.key_question.slot(Uuid::nil()));
        assert!(dom.in_runtime(|| key.on_demand.peek().open));
        assert!(focus_asked("add-key-question-form"));
        // A viewer outside the decision who is aligned has nothing to re-check.
        let mut outside = changed_shown(vec![check("Aligned", 3)], vec![question()]);
        outside.agreement.viewer_related = false;
        outside.agreement.related_members[0].is_viewer = false;
        assert!(!render(outside).contains("decision-recheck"));
    }

    fn question() -> ideapot_wire::understanding::KeyQuestionWire {
        ideapot_wire::understanding::KeyQuestionWire {
            question_id: Uuid::from_u128(40),
            question: "Who signs?".into(),
            posed_by: "owner".into(),
            posed_at_micros: 0,
        }
    }

    /// [`shown`] after a change, with the viewer's `checks` (newest first)
    /// and the topic's key `questions`.
    fn changed_shown(
        checks: Vec<ideapot_wire::understanding::AlignmentCheckWire>,
        questions: Vec<ideapot_wire::understanding::KeyQuestionWire>,
    ) -> Shown {
        let mut shown = shown(UiLocale::En);
        shown.agreement.context_change = Some(DecisionContextChangeWire {
            since_topic_version: 2,
            changes: vec![],
            other_topic_changes: false,
            reasons: vec!["Invariant “Keep evidence” was revised to v2".into()],
        });
        if let Some(mine) = shown.understanding.as_mut() {
            mine.my_checks = checks;
            mine.key_questions = questions;
        }
        shown
    }

    #[derive(Routable, Clone, PartialEq)]
    enum StepRoute {
        #[route("/")]
        StepPanel {},
        #[route("/topics/:topic_id/understanding")]
        StepArrival { topic_id: String },
    }

    #[component]
    fn StepPanel() -> Element {
        rsx! { TopicAgreement {} }
    }

    #[component]
    fn StepArrival(topic_id: String) -> Element {
        rsx! { p { "arrived=understanding of {topic_id}" } }
    }

    /// The frame (its reads `shown`) above a router whose first screen is the
    /// decision panel.
    #[component]
    fn StepRoot(shown: Shown) -> Element {
        use_context_provider(|| shown.locale);
        let frame = crate::test_support::provide_frame_reads(
            &fixtures::topic_data(vec![]),
            shown.understanding.clone(),
            Some(shown.agreement.clone()),
        );
        let mut probe = use_context::<Signal<Option<TopicFrameState>>>();
        use_hook(move || {
            probe.set(Some(frame));
            dioxus::history::provide_history_context(std::rc::Rc::new(
                dioxus::history::MemoryHistory::with_initial_path("/"),
            ))
        });
        rsx! { Router::<StepRoute> {} }
    }

    /// Clicks `Re-check now` (its registered listener, as the browser would)
    /// with the statement form open and a reason typed; the frame and what is
    /// drawn after. `statement_offered` is whether the panel draws the
    /// statement form.
    fn click_recheck(
        shown: Shown,
        statement_offered: bool,
    ) -> (VirtualDom, TopicFrameState, String) {
        use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
        dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
        crate::section_scroll::FOCUS_REQUESTS.with(|asked| asked.borrow_mut().clear());
        let mut dom = VirtualDom::new_with_props(StepRoot, StepRootProps { shown });
        crate::test_support::provide_frame_roots(&mut dom);
        let probe = dom.in_scope(ScopeId::ROOT, || Signal::new(None::<TopicFrameState>));
        dom.provide_root_context(probe);
        let mutations = dom.rebuild_to_vec();
        let element = mutations
            .edits
            .iter()
            .find_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::SetAttribute {
                    name: "id",
                    value: dioxus::dioxus_core::AttributeValue::Text(value),
                    id: element,
                    ..
                } if value == "decision-recheck" => Some(*element),
                _ => None,
            })
            .expect("Re-check now is drawn");
        let frame = dom.in_runtime(|| probe.peek().clone()).expect("the frame");
        if statement_offered {
            dom.in_runtime(|| {
                let statement = frame.agreement_forms.statement.slot(Uuid::nil());
                let (mut on_demand, mut model) = (statement.on_demand, statement.model);
                on_demand.write().opened();
                model.write().draft.reason = "Typed reason".into();
            });
        }
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
        dom.runtime().handle_event(
            "click",
            Event::new(std::rc::Rc::new(data), true).into_any(),
            element,
        );
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        let html = dioxus_ssr::render(&dom);
        (dom, frame, html)
    }

    /// Whether the first field of the element `container` was asked to take
    /// the focus.
    fn focus_asked(container: &str) -> bool {
        crate::section_scroll::FOCUS_REQUESTS.with(|asked| {
            asked
                .borrow()
                .contains(&crate::section_scroll::FocusRequest::FirstField(
                    container.to_owned(),
                ))
        })
    }

    #[test]
    fn a_viewer_outside_the_decision_sees_why_there_are_no_openers() {
        let mut outside = shown(UiLocale::En);
        outside.agreement.viewer_related = false;
        outside.agreement.related_members[0].is_viewer = false;
        let html = render(outside);
        assert!(
            html.contains("Only related members can propose wording or state on this decision."),
            "{html}"
        );
        for opener in [
            "propose-wording-toggle",
            "revise-wording-toggle",
            "record-statement-toggle",
        ] {
            assert!(!html.contains(opener), "{opener}: {html}");
        }
        assert!(html.contains("data-state=\"not-related\""), "{html}");
        // Positive control: a related viewer has no such sentence.
        assert!(!render(shown(UiLocale::En)).contains("Only related members can propose"));
    }

    #[test]
    fn the_statement_history_names_positions_and_reasons() {
        let mut data = shown(UiLocale::En);
        data.agreement.history = vec![
            DecisionStatementHistoryWire {
                handle: "owner".into(),
                position: "Agree".into(),
                wording_version: 1,
                topic_version: 3,
                reason: Some("Agree because".into()),
                recorded_at_micros: 0,
            },
            DecisionStatementHistoryWire {
                handle: "observer".into(),
                position: "Hold".into(),
                wording_version: 1,
                topic_version: 3,
                reason: None,
                recorded_at_micros: 0,
            },
        ];
        let html = render(data);
        assert!(html.contains("owner: Agree (v1)"), "{html}");
        assert!(html.contains("observer: Hold (v1)"), "{html}");
        assert!(html.contains("Reason not shared."), "{html}");
        // The history is closed by default; with none it says so.
        let history = &html[at(&html, "id=\"statement-history\"")..];
        assert!(
            history.starts_with("id=\"statement-history\" class=\"detail-disclosure\""),
            "{history}"
        );
        let empty = render(shown(UiLocale::En));
        let empty = &empty[at(&empty, "id=\"statement-history\"")..];
        assert!(empty.contains("None yet"), "{empty}");
    }

    #[test]
    fn the_decision_panel_in_korean_is_catalog_text() {
        let html = render(shown(UiLocale::Ko));
        for text in [
            "결정 문구 v1 · 맥락 v3",
            "관련 구성원과 표명",
            "나에게 공유되지 않음",
            "상태: 합의 아님",
            "다음 행동",
            "공식화",
            "공식 내용 미리보기",
            "문구 고치기",
            "내 표명 작성",
            "표명 이력",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for english in [
            "Decision wording v1",
            "Related members and their statements",
            "Next steps",
            "Officialization",
            "Preview official content",
            "Revise the wording",
            "Record your statement",
            "Statement history",
            "Not consensus",
            "Not shared with you",
        ] {
            assert!(!html.contains(english), "{english}: {html}");
        }
        let en = render(shown(UiLocale::En));
        assert!(en.contains("Next steps") && en.contains("Preview official content"));
    }

    #[test]
    fn a_decision_without_a_read_says_so_once() {
        let _ = DecisionUnderstandingWire::NoneYet;
        let t = Text::new(UiLocale::En);
        assert_eq!(
            t.get(Msg::DecisionLoadFailed),
            "The decision could not be loaded."
        );
        assert_eq!(t.get(Msg::DecisionLoading), "Loading decision…");
    }
}

#[cfg(test)]
mod work_mode_tests {
    use super::*;

    #[test]
    fn held_preview_counts_one_step_with_the_refinement_opened_from_it() {
        use crate::work_mode::Held;
        let open_step = Held {
            unsent: 1,
            unconfirmed: 0,
        };
        assert_eq!(held_by_preview(false, false, false), Held::default());
        assert_eq!(held_by_preview(true, false, false), open_step);
        // The step's own request, on its way or unknown, is counted by the
        // agreement source; the preview adds nothing.
        for open in [false, true] {
            assert_eq!(held_by_preview(open, true, false), Held::default());
        }
        // A refinement the member opened from the preview is that one step
        // as well, whether it holds input or waits: never two.
        for open in [false, true] {
            assert_eq!(held_by_preview(open, false, true), Held::default());
            assert_eq!(held_by_preview(open, true, true), Held::default());
        }
        assert_eq!(held_by_preview(true, false, false), open_step);
    }
}
