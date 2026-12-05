// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AI claim drafts of the private panel: the owner's own, private drafts of
//! one claim from sources they chose. A draft is never a claim: reviewing it
//! only fills the existing record-claim form (S-05), where a person chooses
//! the contribution form and the verification state, edits the text and
//! records it as their own. The server stays the authority on every step.
//!
//! Asking has one input, the chosen sources, each at the exact version it was
//! chosen at. That request and what it left behind (the retained request, the
//! sentence, the open replacement confirmation) are the topic frame's
//! ([`ClaimDraftState`], kept by the private panel's [`AssistantState`]):
//! they outlive a move between screens, the frame sends the request, and a
//! late answer after a refusal of the topic settles nothing.
//!
//! [`AssistantState`]: crate::private_facilitator::AssistantState

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{MaterialCitationWire, MaterialWire};
use ideapot_wire::{
    AiSessionWire, ClaimDraftProposalWire, ClaimDraftRequestWire, PerspectiveOmissionsWire,
    ProposalStatusWire,
};

use crate::claim_form::{ClaimAdoption, ReviewStep};
use crate::controls::{ActionControl, ActionKind, CheckOption, ChoiceGroup, FeedbackMessage, Tone};
use crate::form::{record_anchor, record_tail, ProgressShown};
use crate::i18n::{use_text, Msg, Text};
use crate::job_progress::ProgressLine;
use crate::topic_frame::TopicFrameState;
use crate::workspace_nav::Area;

const HELP_ID: &str = "claim-draft-help";
const RECOVER_REASON_ID: &str = "claim-draft-recover-reason";
const REQUEST_ID: &str = "claim-draft-request";

/// What the web says of a refused or lost request. Anything that is not a
/// definitive server answer leaves the outcome unknown.
pub(crate) fn draft_failure(error: &ServerFnError) -> Msg {
    let ServerFnError::ServerError { message, .. } = error else {
        return Msg::ClaimDraftUnknown;
    };
    if let Some(charged) = crate::machine_text::model_call_failure(message) {
        return charged;
    }
    match message.as_str() {
        crate::machine_text::REQUEST_CONFLICT => Msg::ClaimDraftFailConflict,
        crate::machine_text::BUDGET_EXHAUSTED => Msg::ClaimDraftFailBudget,
        crate::machine_text::REQUEST_DENIED => Msg::ClaimDraftFailDenied,
        crate::machine_text::AI_UNAVAILABLE => Msg::ClaimDraftFailUnavailable,
        crate::machine_text::EVIDENCE_CHANGED => Msg::ClaimDraftSourcesChanged,
        crate::machine_text::INVALID_REQUEST | crate::machine_text::NOT_FOUND => {
            Msg::ClaimDraftFailRequest
        }
        _ => Msg::ClaimDraftUnknown,
    }
}

/// A definitive conflict, or a charged call that settled without a result
/// (conflict, denied, unavailable), ends the retained command identity; the
/// next explicit attempt is new work. Any other failure, `CallInterrupted`
/// included, keeps it so a retry can never spend a second question.
fn failure_resets_request(error: &ServerFnError) -> bool {
    matches!(error, ServerFnError::ServerError { message, .. }
        if message == crate::machine_text::REQUEST_CONFLICT
            || crate::machine_text::settled_model_failure(message))
}

/// The chosen sources that are still exactly what was chosen: still
/// selectable for the AI and at the same version, in the order of their ids so
/// the same choice is always the same request.
pub(crate) fn valid_pins(
    chosen: &[MaterialCitationWire],
    materials: &[MaterialWire],
) -> Vec<MaterialCitationWire> {
    let mut valid: Vec<MaterialCitationWire> = chosen
        .iter()
        .filter(|pin| {
            materials.iter().any(|material| {
                material.material_id == pin.material_id
                    && material.version == pin.version
                    && crate::workbench::ai_selectable(material)
            })
        })
        .cloned()
        .collect();
    valid.sort_by_key(|pin| pin.material_id);
    valid
}

/// The request for `(session, materials)`: the retained one when it is for
/// the same inputs, else a new command id.
pub(crate) fn next_request(
    retained: Option<&ClaimDraftRequestWire>,
    session_id: Uuid,
    materials: Vec<MaterialCitationWire>,
) -> ClaimDraftRequestWire {
    retained
        .filter(|request| request.session_id == session_id && request.materials == materials)
        .cloned()
        .unwrap_or_else(|| ClaimDraftRequestWire {
            session_id,
            command_id: Uuid::now_v7(),
            materials,
        })
}

/// The request controller's state, kept by the private panel's frame state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DraftRequestState {
    pub(crate) retry: Option<ClaimDraftRequestWire>,
    pub(crate) pending: bool,
    pub(crate) unknown: bool,
    pub(crate) error: Option<Msg>,
    /// Whether the last request produced a draft.
    pub(crate) ready: bool,
    /// The last stage the request under way reported; none once it settled.
    pub(crate) progress: Option<ProgressShown>,
    /// Whole seconds since that stage arrived, counted by the frame.
    pub(crate) waited: u32,
}

/// What the simple view would hide of the request: one without a confirmed
/// result, on its way or unknown, is one unconfirmed step.
fn held_by_request(request: &DraftRequestState) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: 0,
        unconfirmed: u32::from(request.pending || request.unknown),
    }
}

/// The frame's state of the claim draft request, and the frame's sending of
/// it. `session` is the member's private session the answer is read into.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ClaimDraftState {
    pub(crate) request: Signal<DraftRequestState>,
    /// The sources chosen, each at the version it was chosen at.
    pub(crate) selection: Signal<Vec<MaterialCitationWire>>,
    /// The draft whose review asks to replace the member's own claim text.
    pub(crate) confirm: Signal<Option<Uuid>>,
    generation: Signal<u64>,
    send: Callback<ClaimDraftRequestWire>,
}

fn settle(
    request: Signal<DraftRequestState>,
    session: Signal<Option<AiSessionWire>>,
    generation: Signal<u64>,
    started: u64,
    result: Result<AiSessionWire, ServerFnError>,
) {
    // A refusal of the topic cleared everything: this answer is for a request
    // that no longer exists.
    if *generation.peek() != started {
        return;
    }
    let mut request = request;
    request.with_mut(|state| {
        state.progress = None;
        state.waited = 0;
    });
    match result {
        Ok(updated) => {
            request.with_mut(|state| {
                state.retry = None;
                state.unknown = false;
                state.pending = false;
            });
            let mut session = session;
            // A late answer for another session is dropped.
            let same = session
                .peek()
                .as_ref()
                .map(|current| current.session_id.as_str())
                == Some(updated.session_id.as_str());
            if same {
                let made = !updated.claim_drafts.is_empty();
                session.set(Some(updated));
                request.with_mut(|state| state.ready = made);
            }
        }
        Err(error) => {
            let message = draft_failure(&error);
            let reset = failure_resets_request(&error);
            request.with_mut(|state| {
                state.pending = false;
                state.unknown = message == Msg::ClaimDraftUnknown;
                if reset {
                    state.retry = None;
                }
                state.error = Some(message);
            });
        }
    }
}

fn reported(
    request: Signal<DraftRequestState>,
    generation: Signal<u64>,
    started: u64,
    shown: ProgressShown,
) {
    if *generation.peek() != started {
        return;
    }
    let mut request = request;
    request.with_mut(|state| {
        if state.pending {
            state.progress = Some(shown);
            state.waited = 0;
        }
    });
}

/// The state of the claim draft request, created once per topic by the
/// private panel's frame state.
pub(crate) fn use_claim_draft_state(session: Signal<Option<AiSessionWire>>) -> ClaimDraftState {
    let request = use_signal(DraftRequestState::default);
    let selection = use_signal(Vec::<MaterialCitationWire>::new);
    let confirm = use_signal(|| None::<Uuid>);
    let generation = use_signal(|| 0_u64);
    let send = use_callback(move |sent: ClaimDraftRequestWire| {
        let mut request = request;
        if request.peek().pending {
            return;
        }
        let started = *generation.peek();
        request.with_mut(|state| {
            state.retry = Some(sent.clone());
            state.pending = true;
            state.error = None;
            state.ready = false;
        });
        spawn(async move {
            // The answer is the draft's progress stream: each stage is shown
            // as it arrives, then the outcome settles the request.
            let result = match crate::routes::propose_claim_draft_job(sent).await {
                Ok(stream) => {
                    crate::job_progress::read_job_reporting(stream, |shown| {
                        reported(request, generation, started, shown)
                    })
                    .await
                }
                Err(error) => Err(error),
            };
            settle(request, session, generation, started, result);
        });
    });
    // The seconds of the stage on screen tick here, in the frame: a
    // one-second tick in the browser that every new stage starts again.
    #[cfg(feature = "web")]
    {
        let shown = use_memo(move || request.read().progress);
        let _ticking = use_resource(move || async move {
            let progress = shown();
            if progress.is_some() {
                loop {
                    gloo_timers::future::TimeoutFuture::new(1000).await;
                    let mut request = request;
                    request.with_mut(|state| {
                        if state.progress == progress {
                            state.waited += 1;
                        }
                    });
                }
            }
        });
    }
    crate::work_mode::use_held_input(move || held_by_request(&request()));
    ClaimDraftState {
        request,
        selection,
        confirm,
        generation,
        send,
    }
}

impl ClaimDraftState {
    /// Whether the request is under way, for the panel's one pending flag.
    pub(crate) fn busy(self) -> bool {
        self.request.read().pending
    }

    /// What a coded refusal of the topic does: nothing protected stays, and a
    /// request still in flight belongs to the generation before.
    pub(crate) fn reset(self) {
        let mut generation = self.generation;
        generation += 1;
        let mut request = self.request;
        request.set(DraftRequestState::default());
        let mut selection = self.selection;
        selection.set(Vec::new());
        let mut confirm = self.confirm;
        confirm.set(None);
    }
}

/// How a draft that was loaded into the claim editor stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// The session is not read yet: the server decides.
    Unknown,
    Current,
    Stale,
    Revoked,
    /// Some source is not readable by the whole topic.
    Private,
}

/// Whether a draft is current by what the workbench read says of the sources it
/// cites, on top of what the session says: a source that was revised or can no
/// longer be used makes it history at once.
pub(crate) fn effective_status(
    proposal: &ClaimDraftProposalWire,
    materials: &[MaterialWire],
) -> ProposalStatusWire {
    if proposal.status != ProposalStatusWire::Current || materials.is_empty() {
        return proposal.status;
    }
    let held = proposal.citations.iter().all(|citation| {
        materials.iter().any(|material| {
            material.material_id == citation.material.material_id
                && material.version == citation.material.version
                && !material.excluded
        })
    });
    if held {
        ProposalStatusWire::Current
    } else {
        ProposalStatusWire::Stale
    }
}

/// The standing of the draft the claim editor holds, by the session as last
/// read: gone from it, history, revoked, private, or current.
pub(crate) fn adoption_standing(
    session: Option<&AiSessionWire>,
    materials: &[MaterialWire],
    adoption: &ClaimAdoption,
) -> Standing {
    let Some(session) = session.filter(|session| {
        Uuid::parse_str(&session.session_id).is_ok_and(|id| id == adoption.session_id)
    }) else {
        return Standing::Unknown;
    };
    let Some(proposal) = session
        .claim_drafts
        .iter()
        .find(|proposal| proposal.proposal_id == adoption.proposal_id)
    else {
        return Standing::Stale;
    };
    match effective_status(proposal, materials) {
        ProposalStatusWire::Revoked => Standing::Revoked,
        ProposalStatusWire::Stale => Standing::Stale,
        ProposalStatusWire::Current if !proposal.topic_recordable => Standing::Private,
        ProposalStatusWire::Current => Standing::Current,
    }
}

/// The sentence that says why a loaded draft cannot be recorded, if it cannot.
pub(crate) fn standing_refusal(standing: Standing) -> Option<Msg> {
    match standing {
        Standing::Unknown | Standing::Current => None,
        Standing::Stale => Some(Msg::ClaimDraftAdoptStale),
        Standing::Revoked => Some(Msg::ClaimDraftAdoptRevoked),
        Standing::Private => Some(Msg::ClaimDraftAdoptPrivate),
    }
}

/// What the perspective records left out of the AI's input come to, in the
/// words the answers use: `None` while nothing was left out.
fn omission_summary(omissions: &PerspectiveOmissionsWire, t: Text) -> Option<String> {
    let parts: Vec<String> = [
        (omissions.unresolved_dissent, 0),
        (omissions.condition, 1),
        (omissions.uncertainty, 2),
        (omissions.objection, 3),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, kind)| {
        let count = count as usize;
        t.get(match kind {
            0 => Msg::PartialCountDissent { count },
            1 => Msg::PartialCountCondition { count },
            2 => Msg::PartialCountUncertainty { count },
            _ => Msg::PartialCountObjection { count },
        })
        .into_owned()
    })
    .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// What the draft was and was not given, one sentence each: the inputs and the
/// visible perspective records left out (or that it cannot say).
fn provenance_notes(proposal: &ClaimDraftProposalWire, t: Text) -> Vec<String> {
    let mut notes = vec![t
        .get(Msg::ClaimDraftInputs {
            n: proposal.inputs_used as usize,
        })
        .into_owned()];
    let (missing, omissions_note) = match &proposal.perspective_omissions {
        None => (
            false,
            t.get(Msg::ClaimDraftPerspectivesUnrecorded).into_owned(),
        ),
        Some(omissions) => match omission_summary(omissions, t) {
            Some(summary) => (
                true,
                t.get(Msg::ClaimDraftPerspectivesOmitted { summary })
                    .into_owned(),
            ),
            None => (
                false,
                t.get(Msg::ClaimDraftPerspectivesComplete).into_owned(),
            ),
        },
    };
    if missing {
        notes.push(t.get(Msg::PartialMissing).into_owned());
    }
    notes.push(omissions_note);
    notes
}

fn heading_id(proposal_id: &Uuid) -> String {
    format!("{}-heading", record_anchor("claim-draft", proposal_id))
}

/// The private panel's claim draft region: the choice of sources, the request
/// and the owner's drafts.
#[component]
pub(crate) fn ClaimDrafts(topic_id: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let state = assistant.claim_drafts;
    let confirm = state.confirm;
    let current = (assistant.session)();
    let materials: Vec<MaterialWire> = frame
        .workbench
        .snapshot()
        .map(|snapshot| snapshot.data.materials.clone())
        .unwrap_or_default();
    let request = (state.request)();
    let chosen = (state.selection)();
    let recovering = request.unknown && request.retry.is_some();
    let locked = request.pending || request.unknown;
    // The recover control is gone once the unknown outcome is settled: the
    // focus comes back to the request control, only then.
    let mut was_recovering = use_signal(|| false);
    use_effect(use_reactive!(|recovering| {
        if *was_recovering.peek() && !recovering {
            crate::section_scroll::focus_element_when_settled(REQUEST_ID);
        }
        was_recovering.set(recovering);
    }));
    let section_heading = rsx! {
        h3 { id: "claim-drafts-heading", "{t.get(Msg::ClaimDraftsHeading)}" }
    };
    let Some(session) = current else {
        return rsx! {
            section {
                id: "claim-drafts",
                "data-component": "claim-drafts",
                "aria-labelledby": "claim-drafts-heading",
                class: "stack-tight",
                {section_heading}
                p { "{t.get(Msg::ClaimDraftNeedsSession)}" }
            }
        };
    };
    let stopped =
        crate::private_facilitator::private_question_input_disabled(Some(&session), false);
    let session_id = Uuid::parse_str(&session.session_id).ok();
    let candidates: Vec<MaterialWire> = materials
        .iter()
        .filter(|material| crate::workbench::ai_selectable(material))
        .cloned()
        .collect();
    let (progress, waited) = (request.progress, request.waited);
    let line_at_request = !recovering && !stopped;
    let drafts = session.claim_drafts.clone();
    let editor_href = format!(
        "{}#record-claim-body",
        crate::topic_links::area_path(&topic_id, Area::Evidence)
    );
    let on_request = {
        let materials = materials.clone();
        move |_| {
            let Some(session_id) = session_id else { return };
            if stopped {
                return;
            }
            let mut request = state.request;
            let chosen = state.selection.peek().clone();
            if chosen.is_empty() {
                request.with_mut(|state| state.error = Some(Msg::ClaimDraftPickSources));
                crate::section_scroll::focus_element_when_settled("claim-draft-materials");
                return;
            }
            // A source that was revised or can no longer be used is told, not
            // sent: nothing reaches the model with a changed choice.
            let valid = valid_pins(&chosen, &materials);
            if valid.len() != chosen.len() {
                let mut selection = state.selection;
                selection.set(valid);
                request.with_mut(|state| state.error = Some(Msg::ClaimDraftSourcesChanged));
                crate::section_scroll::focus_element_when_settled("claim-draft-materials");
                return;
            }
            let retained = request.peek().retry.clone();
            let next = next_request(retained.as_ref(), session_id, valid);
            state.send.call(next);
        }
    };
    let on_recover = move |_| {
        let retained = state.request.peek().retry.clone();
        if let Some(retained) = retained {
            state.send.call(retained);
        }
    };
    rsx! {
        section {
            id: "claim-drafts",
            "data-component": "claim-drafts",
            "aria-labelledby": "claim-drafts-heading",
            class: "stack-tight",
            {section_heading}
            p { id: HELP_ID, class: "type-meta", "{t.get(Msg::ClaimDraftsHelp)}" }
            p { {t.get(Msg::QuestionsLeft { n: session.remaining }).into_owned()} }
            crate::work_mode::WriteRegion {
                ChoiceGroup {
                    id: "claim-draft-materials",
                    legend: t.get(Msg::ClaimDraftSourcesLegend).into_owned(),
                    hint: t.get(Msg::ClaimDraftSourcesHint).into_owned(),
                    if candidates.is_empty() {
                        p { "{t.get(Msg::ClaimDraftNoSources)}" }
                    }
                    for material in candidates.iter() {
                        {
                            let (material_id, version) = (material.material_id, material.version);
                            let checked = chosen
                                .iter()
                                .any(|pin| pin.material_id == material_id && pin.version == version);
                            rsx! {
                                CheckOption {
                                    key: "{material_id}",
                                    id: format!("claim-draft-material-{}", record_tail(&material_id)),
                                    label: t
                                        .get(Msg::CitationVersion {
                                            title: material.title.clone(),
                                            version,
                                        })
                                        .into_owned(),
                                    checked,
                                    disabled: locked,
                                    onchange: move |event: FormEvent| {
                                        let mut selection = state.selection;
                                        selection
                                            .with_mut(|pins| {
                                                crate::claim_form::toggle_evidence(
                                                    pins,
                                                    material_id,
                                                    version,
                                                    event.checked(),
                                                );
                                            });
                                        let mut request = state.request;
                                        request.with_mut(|state| state.error = None);
                                    },
                                }
                            }
                        }
                    }
                }
            }
            div {
                div { class: "action-row",
                    ActionControl {
                        id: REQUEST_ID,
                        label: t.get(Msg::ClaimDraftRequest).into_owned(),
                        kind: ActionKind::Secondary,
                        busy: request.pending,
                        busy_label: t.get(Msg::AskWorking).into_owned(),
                        blocked: request.unknown,
                        blocked_reason: stopped.then(|| t.get(Msg::ClaimDraftNoQuestions).into_owned()),
                        described_by: Some(if request.unknown { RECOVER_REASON_ID.to_owned() } else { HELP_ID.to_owned() }),
                        steady: true,
                        onclick: on_request,
                    }
                }
                if line_at_request {
                    ProgressLine { base: "claim-draft", progress, waited }
                }
            }
            if let Some(error) = request.error.clone() {
                FeedbackMessage {
                    id: "claim-draft-error",
                    tone: Tone::Error,
                    text: t.get(error).into_owned(),
                }
            }
            // Outside every volatile form: sends the exact retained request again.
            if recovering {
                p { id: RECOVER_REASON_ID, class: "type-meta", "{t.get(Msg::ClaimDraftRecoverReason)}" }
                div {
                    div { class: "action-row",
                        ActionControl {
                            id: "claim-draft-recover",
                            label: t.get(Msg::ClaimDraftRecover).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: request.pending,
                            busy_label: t.get(Msg::AskWorking).into_owned(),
                            described_by: Some(RECOVER_REASON_ID.to_owned()),
                            steady: true,
                            onclick: on_recover,
                        }
                    }
                    ProgressLine { base: "claim-draft", progress, waited }
                }
            }
            if request.ready {
                FeedbackMessage {
                    id: "claim-draft-ready",
                    tone: Tone::Success,
                    text: t.get(Msg::ClaimDraftReady).into_owned(),
                }
            }
            if drafts.is_empty() {
                p { class: "type-meta", "{t.get(Msg::ClaimDraftsNone)}" }
            } else {
                ol { id: "claim-drafts-list", class: "item-list",
                    for (index, proposal) in drafts.iter().enumerate() {
                        ClaimDraftItem {
                            key: "{proposal.proposal_id}",
                            n: index + 1,
                            proposal: proposal.clone(),
                            session_id,
                            materials: materials.clone(),
                            editor_href: editor_href.clone(),
                            confirming: confirm() == Some(proposal.proposal_id),
                        }
                    }
                }
            }
        }
    }
}

/// One draft of the owner's session. The provenance (that an AI wrote it, what
/// it was given, what it was not) comes before the text; reviewing it only
/// fills the claim editor.
#[component]
fn ClaimDraftItem(
    n: usize,
    proposal: ClaimDraftProposalWire,
    session_id: Option<Uuid>,
    materials: Vec<MaterialWire>,
    editor_href: String,
    confirming: bool,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let claim_form = frame.claim_form;
    let mut confirm = frame.assistant.claim_drafts.confirm;
    let status = effective_status(&proposal, &materials);
    let proposal_id = proposal.proposal_id;
    let tail = record_tail(&proposal_id);
    let anchor = record_anchor("claim-draft", &proposal_id);
    let revoked = status == ProposalStatusWire::Revoked || proposal.text.is_none();
    let current = status == ProposalStatusWire::Current;
    let recordable = proposal.topic_recordable;
    let status_attr = match (revoked, status) {
        (true, _) => "revoked",
        (_, ProposalStatusWire::Current) => "current",
        _ => "stale",
    };
    let loaded = claim_form
        .model
        .read()
        .draft
        .adoption
        .as_ref()
        .is_some_and(|adoption| adoption.proposal_id == proposal_id);
    let unsettled = claim_form.model.read().unsettled();
    let notes = if revoked {
        Vec::new()
    } else {
        provenance_notes(&proposal, t)
    };
    let review_id = format!("claim-draft-review-{tail}");
    let text = proposal.text.clone().unwrap_or_default();
    let evidence: Vec<MaterialCitationWire> = {
        let mut cited: Vec<MaterialCitationWire> = Vec::new();
        for citation in &proposal.citations {
            if !cited
                .iter()
                .any(|pin| pin.material_id == citation.material.material_id)
            {
                cited.push(citation.material.clone());
            }
        }
        cited
    };
    // Loading the draft into the editor; the confirmation applies to it alone.
    let load = {
        let text = text.clone();
        let evidence = evidence.clone();
        move || {
            let Some(session_id) = session_id else { return };
            claim_form.load_review(
                ClaimAdoption {
                    session_id,
                    proposal_id,
                    proposed: text.clone(),
                },
                evidence.clone(),
            );
            confirm.set(None);
        }
    };
    let on_review = {
        let mut load = load.clone();
        move |_| match claim_form.review_step(proposal_id, false) {
            ReviewStep::Load => load(),
            ReviewStep::Reopen => claim_form.reopen(),
            ReviewStep::Confirm => confirm.set(Some(proposal_id)),
            ReviewStep::Blocked => {}
        }
    };
    let focus_review = review_id.clone();
    let on_replace = {
        let focus_review = focus_review.clone();
        let mut load = load;
        move |_| {
            if matches!(
                claim_form.review_step(proposal_id, true),
                ReviewStep::Load | ReviewStep::Confirm
            ) {
                load();
            }
            confirm.set(None);
            crate::section_scroll::focus_element_when_settled(&focus_review);
        }
    };
    let on_keep = move |_| {
        confirm.set(None);
        crate::section_scroll::focus_element_when_settled(&focus_review);
    };
    rsx! {
        li {
            id: "{anchor}",
            class: "stack-tight",
            "data-component": "claim-draft",
            "data-claim-draft-status": status_attr,
            "data-topic-recordable": if recordable { "true" } else { "false" },
            h4 { id: heading_id(&proposal_id), tabindex: "-1", class: "focus-target",
                {t.get(Msg::ClaimDraftItemHeading { n }).into_owned()}
            }
            if revoked {
                p { "data-component": "claim-draft-revoked", "{t.get(Msg::ClaimDraftSourceRevoked)}" }
            } else {
                // Origin, inputs and what was left out come before any text to review.
                crate::ai_output::DraftProvenance {
                    kind: "claim",
                    marker: Msg::AiGeneratedNotAgreement,
                    marker_component: "ai-generated-not-agreement",
                    notes,
                }
                if !current {
                    p { "data-component": "claim-draft-stale", "{t.get(Msg::ClaimDraftStale)}" }
                }
                p { class: "pre-wrap", "data-component": "claim-draft-text", "{text}" }
                h5 { "{t.get(Msg::ClaimDraftCitationsHeading)}" }
                ul { class: "stack-tight", "data-component": "claim-draft-citations",
                    for (index, citation) in proposal.citations.iter().enumerate() {
                        li { key: "{index}",
                            {
                                let title = materials
                                    .iter()
                                    .find(|material| material.material_id == citation.material.material_id)
                                    .map_or_else(
                                        || t.get(Msg::ValueUnknown).into_owned(),
                                        |material| material.title.clone(),
                                    );
                                t.get(Msg::ClaimDraftCitation {
                                        title,
                                        version: citation.material.version,
                                        start: citation.start_byte,
                                        end: citation.end_byte,
                                        excerpt: citation.excerpt.clone(),
                                    })
                                    .into_owned()
                            }
                        }
                    }
                }
                if !recordable {
                    p { id: "claim-draft-private-{tail}", "{t.get(Msg::ClaimDraftPrivateOnly)}" }
                } else if current {
                    p { id: "claim-draft-review-help-{tail}", "{t.get(Msg::ClaimDraftReviewHelp)}" }
                    div { class: "action-row",
                        ActionControl {
                            id: review_id.clone(),
                            label: t.get(Msg::ClaimDraftReview).into_owned(),
                            kind: ActionKind::Secondary,
                            blocked_reason: (unsettled && !loaded).then(|| t.get(Msg::ClaimDraftReviewBlocked).into_owned()),
                            described_by: Some(format!("claim-draft-review-help-{tail}")),
                            onclick: on_review,
                        }
                    }
                    if confirming && !unsettled {
                        p {
                            role: "alert",
                            tabindex: "-1",
                            onmounted: move |event| {
                                spawn(async move {
                                    let _ = event.set_focus(true).await;
                                });
                            },
                            "{t.get(Msg::ClaimDraftReplaceNotice)}"
                        }
                        div { class: "action-row",
                            ActionControl {
                                id: "claim-draft-replace-{tail}",
                                label: t.get(Msg::ClaimDraftReplace).into_owned(),
                                kind: ActionKind::Primary,
                                onclick: on_replace,
                            }
                            ActionControl {
                                id: "claim-draft-keep-{tail}",
                                label: t.get(Msg::ClaimDraftKeep).into_owned(),
                                kind: ActionKind::Secondary,
                                onclick: on_keep,
                            }
                        }
                    }
                    if loaded {
                        a {
                            id: "claim-draft-editor-{tail}",
                            class: "link-control",
                            href: "{editor_href}",
                            onclick: {
                                let target = editor_href.clone();
                                move |event: MouseEvent| crate::topic_links::follow_in_app(&event, &target)
                            },
                            "{t.get(Msg::ClaimDraftEditorLink)}"
                        }
                    }
                } else {
                    p { "{t.get(Msg::ClaimDraftRequestNew)}" }
                }
            }
        }
    }
}
