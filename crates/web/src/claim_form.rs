//! The "Record claim" form of a topic (S-02) on the shared form behaviour:
//! every problem at once in field order (the same rules and sentences as the
//! server), the focus on the first problem, the confirmation condition shown
//! only for a conditional assumption, and an unknown outcome confirmed only by
//! sending the same request again. The server stays the authority: the client
//! check mirrors its rules and a server refusal is tied to its field through
//! the one `workbench::field_key` table.

use std::collections::BTreeMap;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{
    ClaimDraftReviewWire, ClientStatementCandidateWire, ClientStatementCitationWire,
    MaterialCitationWire, MaterialWire, WorkbenchActionWire, WorkbenchCommandWire,
};

use crate::claim_record::statement_kind;
use crate::command::Retry;
use crate::controls::{
    ActionControl, ActionKind, CheckOption, ChoiceGroup, InputControl, SelectControl,
};
use crate::form::{
    use_form, use_form_store, workbench_request, FormModel, FormSpec, FormStatus, FormStatusLine,
    FormStore, Issue, Issues, OnDemand,
};
use crate::i18n::{use_text, Msg, Text};
use crate::refusal::Rejection;
use crate::workbench::{citable, server_field_name, utc, MAX_CITED_STATEMENTS};

/// The fields of the form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ClaimField {
    Body,
    Form,
    State,
    Condition,
    ReviewResult,
    Scope,
    Evidence,
    Citations,
}

impl ClaimField {
    /// The id of the field's control (the group's, for a group).
    pub(crate) fn id(self) -> &'static str {
        match self {
            ClaimField::Body => "record-claim-body",
            ClaimField::Form => "record-claim-form-kind",
            ClaimField::State => "record-claim-state",
            ClaimField::Condition => "record-claim-condition",
            ClaimField::ReviewResult => "record-claim-review-result",
            ClaimField::Scope => "record-claim-scope",
            ClaimField::Evidence => "record-claim-evidence",
            ClaimField::Citations => "record-claim-citations",
        }
    }

    /// Whether the field is drawn, checked and sent for this draft: the one
    /// answer the form, the check and the request all use, so they cannot
    /// disagree about a hidden field.
    pub(crate) fn shown(self, draft: &ClaimDraft) -> bool {
        match self {
            ClaimField::Condition => draft.state == crate::machine_text::CONDITIONAL_ASSUMPTION,
            _ => true,
        }
    }

    /// The field a server refusal's field name (the `workbench::field_key`
    /// table's) stands for.
    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::CLAIM_BODY => Some(ClaimField::Body),
            crate::machine_text::CONTRIBUTION_FORM => Some(ClaimField::Form),
            crate::machine_text::VERIFICATION_STATE => Some(ClaimField::State),
            crate::machine_text::CONFIRMATION_CONDITION => Some(ClaimField::Condition),
            crate::machine_text::REVIEW_RESULT => Some(ClaimField::ReviewResult),
            crate::machine_text::READABLE_EVIDENCE => Some(ClaimField::Evidence),
            crate::machine_text::CLIENT_STATEMENTS => Some(ClaimField::Citations),
            _ => None,
        }
    }
}

/// What has been entered. Nothing is chosen for the member: the two choices
/// start empty. A hidden field keeps its value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ClaimDraft {
    pub(crate) body: String,
    pub(crate) form: String,
    pub(crate) state: String,
    pub(crate) condition: String,
    pub(crate) review_result: String,
    pub(crate) scope: String,
    /// The cited materials, each at the version it was chosen at.
    pub(crate) evidence: Vec<MaterialCitationWire>,
    /// The cited client statements by number, each at the wording chosen.
    pub(crate) citations: BTreeMap<u64, u64>,
    /// The AI draft this text began as, when the member reviewed one.
    pub(crate) adoption: Option<ClaimAdoption>,
}

/// The private AI draft an editor's text began as: the owner's session and
/// its proposal, and the draft's own words (kept only to tell them from the
/// member's, and cleared when the draft's source is revoked). It only says
/// where a record came from; the form and state stay the member's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClaimAdoption {
    pub(crate) session_id: Uuid,
    pub(crate) proposal_id: Uuid,
    pub(crate) proposed: String,
}

/// What reviewing an AI draft does to the claim editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewStep {
    /// Fill the editor with the draft.
    Load,
    /// The draft is already in the editor: only open it.
    Reopen,
    /// The editor holds the member's own text: ask before replacing it.
    Confirm,
    /// A submission of the editor has no confirmed result: leave it alone.
    Blocked,
}

/// One change of the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClaimEdit {
    Body(String),
    Form(String),
    State(String),
    Condition(String),
    ReviewResult(String),
    Scope(String),
    Evidence {
        material_id: Uuid,
        version: u64,
        on: bool,
    },
    Citation {
        statement: u64,
        version: u64,
        on: bool,
    },
    /// The member discards the AI draft and everything in the editor: a blank
    /// claim starts, which is never the draft's text under an ordinary record.
    DetachAdoption,
}

/// Applies the edit and says which field it changed.
pub(crate) fn apply_edit(draft: &mut ClaimDraft, edit: ClaimEdit) -> ClaimField {
    match edit {
        ClaimEdit::DetachAdoption => {
            *draft = ClaimDraft::default();
            ClaimField::Body
        }
        ClaimEdit::Body(text) => {
            draft.body = text;
            ClaimField::Body
        }
        ClaimEdit::Form(text) => {
            draft.form = text;
            ClaimField::Form
        }
        ClaimEdit::State(text) => {
            draft.state = text;
            ClaimField::State
        }
        ClaimEdit::Condition(text) => {
            draft.condition = text;
            ClaimField::Condition
        }
        ClaimEdit::ReviewResult(text) => {
            draft.review_result = text;
            ClaimField::ReviewResult
        }
        ClaimEdit::Scope(text) => {
            draft.scope = text;
            ClaimField::Scope
        }
        ClaimEdit::Evidence {
            material_id,
            version,
            on,
        } => {
            toggle_evidence(&mut draft.evidence, material_id, version, on);
            ClaimField::Evidence
        }
        ClaimEdit::Citation {
            statement,
            version,
            on,
        } => {
            toggle_citation(&mut draft.citations, statement, version, on);
            ClaimField::Citations
        }
    }
}

/// One cited material on or off: one citation per material, at the version it
/// was chosen at.
pub(crate) fn toggle_evidence(
    evidence: &mut Vec<MaterialCitationWire>,
    material_id: Uuid,
    version: u64,
    on: bool,
) {
    evidence.retain(|citation| citation.material_id != material_id);
    if on {
        evidence.push(MaterialCitationWire {
            material_id,
            version,
        });
    }
}

/// One cited client statement on or off, at the wording chosen.
pub(crate) fn toggle_citation(
    citations: &mut BTreeMap<u64, u64>,
    statement: u64,
    version: u64,
    on: bool,
) {
    if on {
        citations.insert(statement, version);
    } else {
        citations.remove(&statement);
    }
}

/// Every problem the client can know, in the server's rules and sentences
/// (`application` workbench record-claim check, `domain` claim `validate`),
/// all of them, none of them stopping the others.
pub(crate) fn validate(draft: &ClaimDraft) -> Issues<ClaimField> {
    let mut issues = Vec::new();
    let mut add = |field, message| issues.push(Issue { field, message });
    if draft.body.trim().is_empty() {
        add(ClaimField::Body, Msg::ClaimBodyRequired);
    }
    if draft.form.is_empty() {
        add(ClaimField::Form, Msg::ClaimFormRequired);
    }
    if draft.state.is_empty() {
        add(ClaimField::State, Msg::ClaimStateRequired);
    }
    if ClaimField::Condition.shown(draft) && draft.condition.trim().is_empty() {
        add(ClaimField::Condition, Msg::ClaimConditionRequired);
    }
    if draft.state == crate::machine_text::VERIFIED_FACT && draft.review_result.trim().is_empty() {
        add(ClaimField::ReviewResult, Msg::ClaimReviewResultRequired);
    }
    if draft.state == crate::machine_text::VERIFIED_FACT && draft.evidence.is_empty() {
        add(ClaimField::Evidence, Msg::ClaimEvidenceRequired);
    }
    if draft.citations.len() > MAX_CITED_STATEMENTS {
        add(ClaimField::Citations, Msg::ClaimTooManyCitations);
    }
    Issues::new(issues)
}

pub(crate) fn optional(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_owned())
}

/// The request of a draft that passed [`validate`]: a hidden confirmation
/// condition is not sent, the cited statements go in ascending number.
pub(crate) fn record_claim_action(draft: &ClaimDraft) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: draft.body.clone(),
        form: draft.form.clone(),
        state: draft.state.clone(),
        evidence: draft.evidence.clone(),
        condition: if ClaimField::Condition.shown(draft) {
            optional(&draft.condition)
        } else {
            None
        },
        scope: optional(&draft.scope),
        review_result: optional(&draft.review_result),
        interprets: draft
            .citations
            .iter()
            .map(|(&statement, &version)| ClientStatementCitationWire { statement, version })
            .collect(),
    }
}

/// The request of a draft that passed [`validate`] as the member's decision:
/// an ordinary record, or, for a draft that began as the owner's AI draft,
/// its explicit adoption with the very fields the member reviewed. Form and
/// state are always the member's own.
pub(crate) fn claim_action(draft: &ClaimDraft) -> WorkbenchActionWire {
    match (&draft.adoption, record_claim_action(draft)) {
        (
            Some(adoption),
            WorkbenchActionWire::RecordClaim {
                body,
                form,
                state,
                evidence,
                condition,
                scope,
                review_result,
                interprets,
            },
        ) => WorkbenchActionWire::AdoptClaimDraft {
            session_id: adoption.session_id,
            proposal_id: adoption.proposal_id,
            claim: ClaimDraftReviewWire {
                body,
                form,
                state,
                evidence,
                condition,
                scope,
                review_result,
                interprets,
            },
        },
        (_, action) => action,
    }
}

/// A cited material's label: its title at the version chosen, and the current
/// version when the material has moved on.
fn evidence_label(t: Text, chosen: Option<u64>, material: &MaterialWire) -> String {
    let version = chosen.unwrap_or(material.version);
    let mut label = t
        .get(Msg::CitationVersion {
            title: material.title.clone(),
            version,
        })
        .into_owned();
    if version != material.version {
        label.push_str(&t.get(Msg::CitationNow(material.version)));
    }
    label
}

/// A client statement's choice label: number, kind, when it was said, who
/// recorded it; never its words.
pub(crate) fn statement_label(t: Text, statement: &ClientStatementCandidateWire) -> String {
    let stamp = utc(statement.source_time_micros, &t);
    let date = stamp
        .split_once(' ')
        .map_or(stamp.as_str(), |(date, _)| date)
        .to_owned();
    t.get(Msg::StatementChoice {
        statement: statement.statement,
        kind: statement_kind(t, statement.kind, statement.question),
        date,
        recorder: statement.recorder.clone(),
        version: statement.version,
        superseded_by: statement.superseded_by,
    })
    .into_owned()
}

/// The verification-state choice (the server's four tokens, labelled from the
/// catalog), with its hint of what each state needs in advance.
#[component]
pub(crate) fn StateSelect(
    id: String,
    value: String,
    #[props(default)] error: Option<String>,
    onchange: EventHandler<String>,
) -> Element {
    let t = use_text();
    let options = vec![
        (
            crate::machine_text::VERIFIED_FACT.to_owned(),
            t.get(Msg::ClaimStateVerified).into_owned(),
        ),
        (
            crate::machine_text::CONDITIONAL_ASSUMPTION.to_owned(),
            t.get(Msg::ClaimStateConditional).into_owned(),
        ),
        (
            crate::machine_text::IF_PREMISE.to_owned(),
            t.get(Msg::ClaimStateIfPremise).into_owned(),
        ),
        (
            crate::machine_text::UNCERTAINTY.to_owned(),
            t.get(Msg::ClaimStateUncertainty).into_owned(),
        ),
    ];
    rsx! {
        SelectControl {
            id,
            label: t.get(Msg::ClaimStateLabel).into_owned(),
            options,
            value,
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            hint: t.get(Msg::ClaimStateHint).into_owned(),
            error,
            onchange: move |event: FormEvent| onchange.call(event.value()),
        }
    }
}

/// The readable-evidence group: every citable material of the topic, each
/// chosen one at the version it was chosen at. Each check is `{id}-{tail}`,
/// the tail of the material's identifier (never the identifier).
#[component]
pub(crate) fn EvidenceGroup(
    id: String,
    selected: Vec<MaterialCitationWire>,
    materials: Vec<MaterialWire>,
    #[props(default)] hint: Option<String>,
    #[props(default)] error: Option<String>,
    /// One check changed: the material, its current version, whether it is on.
    onedit: EventHandler<(Uuid, u64, bool)>,
) -> Element {
    let t = use_text();
    rsx! {
        ChoiceGroup {
            id: id.clone(),
            legend: t.get(Msg::ClaimEvidenceLegend).into_owned(),
            hint,
            error,
            if !materials.iter().any(citable) {
                p { "{t.get(Msg::EmptyNone)}" }
            }
            for material in materials.iter().filter(|material| citable(material)) {
                {
                    let chosen = selected
                        .iter()
                        .find(|citation| citation.material_id == material.material_id)
                        .map(|citation| citation.version);
                    let (material_id, version) = (material.material_id, material.version);
                    rsx! {
                        CheckOption {
                            key: "{material_id}",
                            id: format!("{id}-{}", crate::form::record_tail(&material_id)),
                            label: evidence_label(t, chosen, material),
                            checked: chosen.is_some(),
                            onchange: move |event: FormEvent| {
                                onedit.call((material_id, version, event.checked()))
                            },
                        }
                    }
                }
            }
        }
    }
}

/// The optional client-statement citations: each statement of the topic by
/// number, never its words. Each check is `{id}-{number}`.
#[component]
pub(crate) fn StatementGroup(
    id: String,
    statements: Vec<ClientStatementCandidateWire>,
    selected: BTreeMap<u64, u64>,
    /// A sentence after the group's own hint.
    #[props(default)]
    note: Option<String>,
    #[props(default)] error: Option<String>,
    /// One check changed: the statement, its current wording, whether it is on.
    onedit: EventHandler<(u64, u64, bool)>,
) -> Element {
    let t = use_text();
    rsx! {
        ChoiceGroup {
            id: id.clone(),
            legend: t.get(Msg::ClaimCitationsLegend).into_owned(),
            hint: t.get(Msg::ClaimCitationsHelp).into_owned(),
            error,
            if let Some(note) = note {
                p { class: "input-control__hint", "{note}" }
            }
            for statement in statements.iter() {
                {
                    let (number, version) = (statement.statement, statement.version);
                    rsx! {
                        CheckOption {
                            key: "{number}",
                            id: format!("{id}-{number}"),
                            label: statement_label(t, statement),
                            checked: selected.contains_key(&number),
                            onchange: move |event: FormEvent| {
                                onedit.call((number, version, event.checked()))
                            },
                        }
                    }
                }
            }
        }
    }
}

/// The form as drawn for a draft and its problems; it holds no state, so it
/// renders the same on the server and in a test.
#[component]
pub(crate) fn RecordClaimFormView(
    draft: ClaimDraft,
    issues: Issues<ClaimField>,
    status: Option<FormStatus>,
    busy: bool,
    materials: Vec<MaterialWire>,
    statements: Vec<ClientStatementCandidateWire>,
    #[props(default)] onedit: EventHandler<ClaimEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
    #[props(default)] adoption_blocked: Option<Msg>,
    #[props(default)] ondetach: EventHandler<()>,
    #[props(default)] shell: bool,
    #[props(default)] can_discard: bool,
    #[props(default)] confirming_discard: bool,
    #[props(default)] onconfirm: EventHandler<bool>,
) -> Element {
    let t = use_text();
    let error = |field: ClaimField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let form_options = vec![
        (
            crate::machine_text::FORM_CLAIM.to_owned(),
            t.get(Msg::ClaimFormClaim).into_owned(),
        ),
        (
            crate::machine_text::FORM_OPINION.to_owned(),
            t.get(Msg::ClaimFormOpinion).into_owned(),
        ),
        (
            crate::machine_text::FORM_INSIGHT.to_owned(),
            t.get(Msg::ClaimFormInsight).into_owned(),
        ),
    ];
    rsx! {
        form {
            id: "record-claim-form-element",
            "aria-label": t.get(Msg::RecordClaimFormName).into_owned(),
            "aria-describedby": status.as_ref().map(|_| "record-claim-status"),
            novalidate: true,
            onsubmit: move |event| {
                event.prevent_default();
                onsubmit.call(());
            },
            if shell {
                div { class: "form-fields",
                    AdoptionBlock {
                        blocked: adoption_blocked.clone(),
                        can_discard,
                        confirming: confirming_discard,
                        ondetach,
                        onconfirm,
                    }
                }
            } else {
            fieldset { class: "form-fields", disabled: busy,
                p { class: "type-meta", "{t.get(Msg::ClaimAudienceNote)}" }
                if draft.adoption.is_some() {
                    AdoptionBlock {
                        blocked: adoption_blocked.clone(),
                        can_discard,
                        confirming: confirming_discard,
                        ondetach,
                        onconfirm,
                    }
                }
                InputControl {
                    id: ClaimField::Body.id(),
                    label: t.get(Msg::ClaimBodyLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.body.clone()),
                    error: error(ClaimField::Body),
                    oninput: move |event: FormEvent| onedit.call(ClaimEdit::Body(event.value())),
                }
                SelectControl {
                    id: ClaimField::Form.id(),
                    label: t.get(Msg::ClaimFormLabel).into_owned(),
                    options: form_options,
                    value: draft.form.clone(),
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    error: error(ClaimField::Form),
                    onchange: move |event: FormEvent| onedit.call(ClaimEdit::Form(event.value())),
                }
                StateSelect {
                    id: ClaimField::State.id(),
                    value: draft.state.clone(),
                    error: error(ClaimField::State),
                    onchange: move |value| onedit.call(ClaimEdit::State(value)),
                }
                if ClaimField::Condition.shown(&draft) {
                    InputControl {
                        id: ClaimField::Condition.id(),
                        label: t.get(Msg::ClaimConditionLabel).into_owned(),
                        multiline: true,
                        value: Some(draft.condition.clone()),
                        error: error(ClaimField::Condition),
                        oninput: move |event: FormEvent| onedit.call(ClaimEdit::Condition(event.value())),
                    }
                }
                InputControl {
                    id: ClaimField::ReviewResult.id(),
                    label: t.get(Msg::ClaimReviewResultLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.review_result.clone()),
                    error: error(ClaimField::ReviewResult),
                    oninput: move |event: FormEvent| onedit.call(ClaimEdit::ReviewResult(event.value())),
                }
                InputControl {
                    id: ClaimField::Scope.id(),
                    label: t.get(Msg::ClaimScopeLabel).into_owned(),
                    value: Some(draft.scope.clone()),
                    error: error(ClaimField::Scope),
                    oninput: move |event: FormEvent| onedit.call(ClaimEdit::Scope(event.value())),
                }
                EvidenceGroup {
                    id: ClaimField::Evidence.id(),
                    selected: draft.evidence.clone(),
                    materials: materials.clone(),
                    error: error(ClaimField::Evidence),
                    onedit: move |(material_id, version, on)| {
                        onedit.call(ClaimEdit::Evidence { material_id, version, on })
                    },
                }
                if !statements.is_empty() {
                    StatementGroup {
                        id: ClaimField::Citations.id(),
                        statements: statements.clone(),
                        selected: draft.citations.clone(),
                        error: error(ClaimField::Citations),
                        onedit: move |(statement, version, on)| {
                            onedit.call(ClaimEdit::Citation { statement, version, on })
                        },
                    }
                }
            }
            }
            if !shell || !can_discard {
            div { class: "action-row",
                ActionControl {
                    id: "record-claim-submit",
                    label: t.get(Msg::RecordClaimSubmit).into_owned(),
                    kind: ActionKind::Primary,
                    submit: true,
                    busy,
                    busy_label: t.get(Msg::RecordClaimWorking).into_owned(),
                    blocked_reason: adoption_blocked
                        .clone()
                        .filter(|_| can_discard)
                        .map(|reason| t.get(reason).into_owned()),
                }
            }
            }
            FormStatusLine { id: "record-claim-status".to_string(), status: status.clone() }
        }
    }
}

/// The AI draft's notice of the claim editor: the mark that an AI wrote the
/// text, what it means, why the draft cannot be recorded (when it cannot) and
/// the one way out of that, which discards everything and starts a blank
/// claim after a confirmation. It never turns the draft into an ordinary
/// claim.
#[component]
fn AdoptionBlock(
    blocked: Option<Msg>,
    can_discard: bool,
    confirming: bool,
    ondetach: EventHandler<()>,
    onconfirm: EventHandler<bool>,
) -> Element {
    let t = use_text();
    let blocked = blocked.map(|reason| t.get(reason).into_owned());
    rsx! {
        div { "data-component": "claim-draft-adoption", class: "stack-tight",
            crate::ai_output::DraftProvenance {
                kind: "claim-adoption",
                marker: Msg::AiGeneratedNotAgreement,
                marker_component: "claim-draft-adoption-marker",
                notes: vec![t.get(Msg::ClaimDraftAdoptionNote).into_owned()],
            }
            if let Some(reason) = &blocked {
                p { id: "claim-draft-adoption-blocked", role: "alert", "{reason}" }
                if can_discard {
                    if confirming {
                        p {
                            role: "alert",
                            tabindex: "-1",
                            onmounted: move |event| {
                                spawn(async move {
                                    let _ = event.set_focus(true).await;
                                });
                            },
                            "{t.get(Msg::ClaimDraftDiscardNotice)}"
                        }
                        div { class: "action-row",
                            ActionControl {
                                id: "claim-draft-discard-confirm",
                                label: t.get(Msg::ClaimDraftDiscardConfirm).into_owned(),
                                kind: ActionKind::Primary,
                                onclick: move |_| onconfirm.call(true),
                            }
                            ActionControl {
                                id: "claim-draft-discard-keep",
                                label: t.get(Msg::ClaimDraftDiscardKeep).into_owned(),
                                kind: ActionKind::Secondary,
                                onclick: move |_| onconfirm.call(false),
                            }
                        }
                    } else {
                        div { class: "action-row",
                            ActionControl {
                                id: "claim-draft-detach",
                                label: t.get(Msg::ClaimDraftDetach).into_owned(),
                                kind: ActionKind::Secondary,
                                onclick: move |_| ondetach.call(()),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The record-claim form's rules on the shared model: nothing is read to start
/// from, so a draft is always the member's own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RecordClaimSpec;

impl FormSpec for RecordClaimSpec {
    type Draft = ClaimDraft;
    type Field = ClaimField;
    type Edit = ClaimEdit;
    type Ctx = ();
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> ClaimDraft {
        ClaimDraft::default()
    }

    fn apply(draft: &mut ClaimDraft, edit: ClaimEdit) -> ClaimField {
        apply_edit(draft, edit)
    }

    fn validate(draft: &ClaimDraft) -> Issues<ClaimField> {
        validate(draft)
    }

    fn revalidates(field: ClaimField) -> bool {
        field == ClaimField::State
    }

    fn request(topic_id: Uuid, draft: &ClaimDraft) -> WorkbenchCommandWire {
        workbench_request(topic_id, claim_action(draft))
    }

    fn field_id(field: ClaimField, _base: &str) -> String {
        field.id().to_owned()
    }

    fn server_field(refusal: Rejection) -> Option<ClaimField> {
        server_field_name(refusal, |name| ClaimField::from_server_name(name).is_some())
            .and_then(ClaimField::from_server_name)
    }
}

/// The form's state, kept by the topic frame so it outlives a move between
/// the topic's screens.
pub(crate) type ClaimFormModel = FormModel<RecordClaimSpec>;

/// The frame's claim-form state: the model, the on-demand state of the
/// section that holds the form, and the way a request is sent (the frame's
/// store). Created once per topic by the topic frame, so leaving the evidence
/// screen keeps the draft, the retained request (and its command id) and what
/// a confirmed record asks for; the frame sends the request, so an answer that
/// arrives while the screen is away still settles it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ClaimFormState {
    pub(crate) model: Signal<ClaimFormModel>,
    pub(crate) on_demand: Signal<OnDemand>,
    store: FormStore<RecordClaimSpec>,
}

pub(crate) fn use_claim_form_state(workbench_revision: Signal<u64>) -> ClaimFormState {
    let store = use_form_store::<RecordClaimSpec>(workbench_revision);
    let slot = store.slot(Uuid::nil());
    ClaimFormState {
        model: slot.model,
        on_demand: slot.on_demand,
        store,
    }
}

impl ClaimFormState {
    /// An explicit read again, seen by the frame whether or not the screen is
    /// there.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.store.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.store.reset();
    }

    /// What reviewing the draft `proposal_id` would do to the editor. The
    /// draft already loaded is only shown again; an unsettled submission is
    /// never replaced; the member's own text is replaced only once they
    /// confirm.
    pub(crate) fn review_step(self, proposal_id: Uuid, confirmed: bool) -> ReviewStep {
        let model = self.model.peek();
        if model
            .draft
            .adoption
            .as_ref()
            .is_some_and(|adoption| adoption.proposal_id == proposal_id)
        {
            ReviewStep::Reopen
        } else if model.unsettled() {
            ReviewStep::Blocked
        } else if model.holds_input() && !confirmed {
            ReviewStep::Confirm
        } else {
            ReviewStep::Load
        }
    }

    /// Fills the editor with a draft and opens it. Only the text and the
    /// materials the draft cites are filled: the contribution form and the
    /// verification state stay empty for the member to choose, and nothing is
    /// sent.
    pub(crate) fn load_review(self, adoption: ClaimAdoption, evidence: Vec<MaterialCitationWire>) {
        let mut model = self.model;
        model.with_mut(|model| {
            model.draft = ClaimDraft {
                body: adoption.proposed.clone(),
                evidence,
                adoption: Some(adoption),
                ..ClaimDraft::default()
            };
            model.following = false;
            model.issues = Issues::none();
            model.status = None;
            model.retry = Retry::new();
        });
        self.reopen();
    }

    /// Opens the editor as it is.
    pub(crate) fn reopen(self) {
        let mut on_demand = self.on_demand;
        on_demand.with_mut(OnDemand::opened);
    }

    /// A revoked source clears the protected draft: the body (the draft's
    /// words and anything mixed into them), the cited evidence and the text
    /// kept to recognise the draft are all discarded, never partly kept.
    pub(crate) fn clear_protected_draft(self) {
        let mut model = self.model;
        model.with_mut(|model| {
            let Some(adoption) = model.draft.adoption.as_mut() else {
                return;
            };
            adoption.proposed.clear();
            model.draft.body.clear();
            model.draft.evidence.clear();
        });
    }
}

/// The record-claim form on the frame's state. It is hidden by its section,
/// never unmounted by it, and the state outlives the screen.
#[component]
pub(crate) fn RecordClaimForm(
    state: ClaimFormState,
    topic_id: Uuid,
    reload_generation: u64,
    materials: Vec<MaterialWire>,
    statements: Vec<ClientStatementCandidateWire>,
) -> Element {
    let form = use_form(
        state.store,
        Uuid::nil(),
        topic_id,
        "record-claim".to_owned(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    // What the private session now says of the AI draft the editor holds:
    // the client short-circuits one that is history, revoked or private, and
    // the server stays the authority on all of them. An unsettled submission
    // is never short-circuited: only the exact retained request confirms it.
    let frame = try_use_context::<crate::topic_frame::TopicFrameState>();
    let standing = draft.adoption.as_ref().and_then(|adoption| {
        let frame = frame.as_ref()?;
        let session = frame.assistant.session.read();
        Some(crate::claim_drafts::adoption_standing(
            (*session).as_ref(),
            &materials,
            adoption,
        ))
    });
    let unsettled = state.model.read().unsettled();
    let adoption_blocked = if unsettled {
        None
    } else {
        standing.and_then(crate::claim_drafts::standing_refusal)
    };
    let revoked = standing == Some(crate::claim_drafts::Standing::Revoked);
    use_effect(use_reactive!(|revoked, unsettled| {
        if revoked && !unsettled {
            state.clear_protected_draft();
        }
    }));
    // A revoked source's draft is never drawn: the editor is a shell from
    // this very render (not from an effect), whatever the model still holds
    // for an unsettled request's exact retry.
    let shell = revoked;
    let refused = adoption_blocked.is_some();
    let notice = if shell && unsettled {
        Some(Msg::ClaimDraftAdoptRevokedPending)
    } else {
        adoption_blocked
    };
    let mut confirming = use_signal(|| false);
    let editing = form.clone();
    let discarding = form.clone();
    rsx! {
        RecordClaimFormView {
            draft,
            issues,
            status,
            busy,
            materials,
            statements,
            adoption_blocked: notice,
            shell,
            can_discard: !unsettled,
            confirming_discard: confirming() && !unsettled,
            onedit: move |edit| editing.edit(&(), edit),
            ondetach: move |_| confirming.set(true),
            onconfirm: move |discard: bool| {
                confirming.set(false);
                if discard {
                    discarding.edit(&(), ClaimEdit::DetachAdoption);
                    crate::section_scroll::focus_element_when_settled(ClaimField::Body.id());
                } else {
                    crate::section_scroll::focus_element_when_settled("claim-draft-detach");
                }
            },
            onsubmit: move |_| {
                if !refused && (!shell || unsettled) {
                    form.submit(&());
                }
            },
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Retry;
    use ideapot_wire::workbench::WorkbenchCommandWire;
    use ideapot_wire::MessageCodeWire;

    type Submission = crate::form::Submission<ClaimField, WorkbenchCommandWire>;

    fn draft(state: &str) -> ClaimDraft {
        ClaimDraft {
            body: "The pilot is open".into(),
            form: crate::machine_text::FORM_CLAIM.into(),
            state: state.into(),
            ..ClaimDraft::default()
        }
    }

    fn fields(issues: &Issues<ClaimField>) -> Vec<ClaimField> {
        [
            ClaimField::Body,
            ClaimField::Form,
            ClaimField::State,
            ClaimField::Condition,
            ClaimField::ReviewResult,
            ClaimField::Scope,
            ClaimField::Evidence,
            ClaimField::Citations,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    #[test]
    fn validation_reports_every_issue_in_field_order() {
        // An empty body and a conditional assumption without its condition.
        let mut empty_body = draft(crate::machine_text::CONDITIONAL_ASSUMPTION);
        empty_body.body = "  ".into();
        let issues = validate(&empty_body);
        assert_eq!(fields(&issues), [ClaimField::Body, ClaimField::Condition]);
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(ClaimField::Body)
        );
        assert_eq!(
            issues.message_of(ClaimField::Condition),
            Some(&Msg::ClaimConditionRequired)
        );

        // A verified fact needs both a review result and evidence.
        let issues = validate(&draft(crate::machine_text::VERIFIED_FACT));
        assert_eq!(
            fields(&issues),
            [ClaimField::ReviewResult, ClaimField::Evidence]
        );
        // The first is the first on screen: the review result, not the evidence.
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(ClaimField::ReviewResult)
        );

        // Nothing chosen: both choices are problems, with the body.
        let issues = validate(&ClaimDraft::default());
        assert_eq!(
            fields(&issues),
            [ClaimField::Body, ClaimField::Form, ClaimField::State]
        );

        // A complete draft has none.
        assert!(validate(&draft(crate::machine_text::UNCERTAINTY)).is_empty());
    }

    #[test]
    fn a_hidden_condition_is_neither_checked_nor_sent() {
        let mut uncertain = draft(crate::machine_text::UNCERTAINTY);
        uncertain.condition = "when the pilot ends".into();
        assert!(!ClaimField::Condition.shown(&uncertain));
        assert!(validate(&uncertain).is_empty());
        let WorkbenchActionWire::RecordClaim { condition, .. } = record_claim_action(&uncertain)
        else {
            panic!("a record-claim request");
        };
        assert_eq!(condition, None);

        // A hidden empty condition is not a problem either.
        let mut hidden_empty = draft(crate::machine_text::VERIFIED_FACT);
        hidden_empty.review_result = "Kept".into();
        hidden_empty.evidence.push(MaterialCitationWire {
            material_id: Uuid::from_u128(1),
            version: 1,
        });
        assert!(validate(&hidden_empty).is_empty());

        // Positive control: the same text on a conditional assumption is
        // checked and sent.
        let mut conditional = draft(crate::machine_text::CONDITIONAL_ASSUMPTION);
        conditional.condition = "when the pilot ends".into();
        assert!(ClaimField::Condition.shown(&conditional));
        assert!(validate(&conditional).is_empty());
        let WorkbenchActionWire::RecordClaim { condition, .. } = record_claim_action(&conditional)
        else {
            panic!("a record-claim request");
        };
        assert_eq!(condition.as_deref(), Some("when the pilot ends"));
        conditional.condition = " ".into();
        assert_eq!(fields(&validate(&conditional)), [ClaimField::Condition]);
        // The value stays in the draft while hidden, and comes back.
        uncertain.state = crate::machine_text::CONDITIONAL_ASSUMPTION.into();
        assert_eq!(uncertain.condition, "when the pilot ends");
        assert!(validate(&uncertain).is_empty());
    }

    #[test]
    fn the_request_carries_the_draft_in_the_servers_shape() {
        let mut full = draft(crate::machine_text::VERIFIED_FACT);
        full.scope = "  ".into();
        full.review_result = "Kept".into();
        full.evidence.push(MaterialCitationWire {
            material_id: Uuid::from_u128(7),
            version: 3,
        });
        full.citations.insert(5, 1);
        full.citations.insert(2, 2);
        let WorkbenchActionWire::RecordClaim {
            body,
            form,
            state,
            evidence,
            condition,
            scope,
            review_result,
            interprets,
        } = record_claim_action(&full)
        else {
            panic!("a record-claim request");
        };
        assert_eq!(body, "The pilot is open");
        assert_eq!(form, "Claim");
        assert_eq!(state, "Verified fact");
        assert_eq!(evidence.len(), 1);
        assert_eq!(condition, None);
        assert_eq!(scope, None, "a blank optional field is not sent");
        assert_eq!(review_result.as_deref(), Some("Kept"));
        assert_eq!(
            interprets,
            vec![
                ClientStatementCitationWire {
                    statement: 2,
                    version: 2
                },
                ClientStatementCitationWire {
                    statement: 5,
                    version: 1
                },
            ]
        );
    }

    #[test]
    fn too_many_citations_is_an_issue() {
        let mut many = draft(crate::machine_text::UNCERTAINTY);
        for statement in 1..=MAX_CITED_STATEMENTS as u64 {
            many.citations.insert(statement, 1);
        }
        assert!(validate(&many).is_empty(), "eight are allowed");
        many.citations.insert(9, 1);
        let issues = validate(&many);
        assert_eq!(fields(&issues), [ClaimField::Citations]);
        assert_eq!(
            issues.message_of(ClaimField::Citations),
            Some(&Msg::ClaimTooManyCitations)
        );
    }

    #[test]
    fn an_edit_clears_nothing_but_applies_to_its_field() {
        let mut state = ClaimDraft::default();
        assert_eq!(
            apply_edit(&mut state, ClaimEdit::Body("b".into())),
            ClaimField::Body
        );
        assert_eq!(
            apply_edit(
                &mut state,
                ClaimEdit::State(crate::machine_text::CONDITIONAL_ASSUMPTION.into())
            ),
            ClaimField::State
        );
        let material_id = Uuid::from_u128(4);
        apply_edit(
            &mut state,
            ClaimEdit::Evidence {
                material_id,
                version: 2,
                on: true,
            },
        );
        apply_edit(
            &mut state,
            ClaimEdit::Evidence {
                material_id,
                version: 3,
                on: true,
            },
        );
        assert_eq!(
            state.evidence,
            vec![MaterialCitationWire {
                material_id,
                version: 3
            }],
            "one citation per material"
        );
        apply_edit(
            &mut state,
            ClaimEdit::Evidence {
                material_id,
                version: 3,
                on: false,
            },
        );
        assert!(state.evidence.is_empty());
        apply_edit(
            &mut state,
            ClaimEdit::Citation {
                statement: 1,
                version: 1,
                on: true,
            },
        );
        assert_eq!(state.citations, BTreeMap::from([(1, 1)]));
        assert_eq!(state.body, "b");
    }

    fn claim_server_field(refusal: Rejection) -> Option<&'static str> {
        server_field_name(refusal, |name| ClaimField::from_server_name(name).is_some())
    }

    /// What a refusal leaves on the form, through the model's own `settle`
    /// (an unknown outcome stands for any other status).
    fn rejected_issues(status: &FormStatus) -> Issues<ClaimField> {
        let error = match status {
            FormStatus::Rejected(refusal) => match refusal.code() {
                Some(code) => crate::test_support::coded(code),
                None => ServerFnError::ServerError {
                    message: "unknown".into(),
                    code: 500,
                    details: None,
                },
            },
            _ => lost(),
        };
        let mut model = valid_model();
        sent(&mut model);
        let _ = settle_now(&mut model, Err(error));
        model.issues
    }

    #[cfg(feature = "server")]
    #[test]
    fn refusal_codes_map_to_claim_fields_through_the_one_field_table() {
        use ideapot_wire::RefusalFieldWire as F;
        let mut mapped = 0;
        for code in MessageCodeWire::SAMPLES {
            if let Some(name) = claim_server_field(crate::test_support::refusal(*code)) {
                mapped += 1;
                assert!(ClaimField::from_server_name(name).is_some(), "{code:?}");
            }
        }
        for (code, field) in [
            (
                MessageCodeWire::Required {
                    field: F::ClaimBody,
                },
                ClaimField::Body,
            ),
            (
                MessageCodeWire::Choose {
                    field: F::ContributionForm,
                },
                ClaimField::Form,
            ),
            (
                MessageCodeWire::Choose {
                    field: F::VerificationState,
                },
                ClaimField::State,
            ),
            (
                MessageCodeWire::Required {
                    field: F::ConfirmationCondition,
                },
                ClaimField::Condition,
            ),
            (
                MessageCodeWire::Required {
                    field: F::ReviewResult,
                },
                ClaimField::ReviewResult,
            ),
            (
                MessageCodeWire::ReadableEvidenceRequired,
                ClaimField::Evidence,
            ),
            (MessageCodeWire::EvidenceWithdrawn, ClaimField::Evidence),
            (MessageCodeWire::EvidenceUnconfirmed, ClaimField::Evidence),
            (MessageCodeWire::EvidenceNotFetched, ClaimField::Evidence),
            (
                MessageCodeWire::TooManyClientStatements,
                ClaimField::Citations,
            ),
            (
                MessageCodeWire::DuplicateClientStatement,
                ClaimField::Citations,
            ),
        ] {
            let refusal = crate::test_support::refusal(code);
            let name = claim_server_field(refusal).unwrap_or_else(|| panic!("{code:?}"));
            assert_eq!(ClaimField::from_server_name(name), Some(field), "{code:?}");
            let issues = rejected_issues(&FormStatus::Rejected(refusal));
            assert_eq!(
                issues.message_of(field),
                Some(&Msg::Refused(refusal)),
                "{code:?}"
            );
        }
        assert!(mapped >= 10, "{mapped}");
        // A code of another form's field, a refusal that names no field, a
        // code this build does not know and every status that is not a
        // rejection name no field.
        for refusal in [
            Rejection::of(MessageCodeWire::Required { field: F::Purpose }),
            Rejection::of(MessageCodeWire::Required {
                field: F::ObjectionReason,
            }),
            Rejection::of(MessageCodeWire::Denied),
            Rejection::unknown(),
        ] {
            assert_eq!(claim_server_field(refusal), None, "{refusal:?}");
            assert!(
                rejected_issues(&FormStatus::Rejected(refusal)).is_empty(),
                "{refusal:?}"
            );
        }
        assert!(rejected_issues(&FormStatus::Unknown).is_empty());
    }

    // ── The form as drawn ──

    #[derive(Clone, PartialEq)]
    struct Shown {
        draft: ClaimDraft,
        issues: Vec<Issue<ClaimField>>,
        status: Option<FormStatus>,
        busy: bool,
        materials: Vec<MaterialWire>,
        statements: Vec<ClientStatementCandidateWire>,
    }

    #[component]
    fn Harness(shown: Shown) -> Element {
        rsx! {
            RecordClaimFormView {
                draft: shown.draft,
                issues: Issues::new(shown.issues),
                status: shown.status,
                busy: shown.busy,
                materials: shown.materials,
                statements: shown.statements,
                onedit: |_| {},
                onsubmit: |_| {},
            }
        }
    }

    fn render(
        draft: ClaimDraft,
        issues: Vec<Issue<ClaimField>>,
        status: Option<FormStatus>,
        busy: bool,
        materials: Vec<MaterialWire>,
        statements: Vec<ClientStatementCandidateWire>,
    ) -> String {
        let shown = Shown {
            draft,
            issues,
            status,
            busy,
            materials,
            statements,
        };
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn material(id: u128, title: &str, version: u64) -> MaterialWire {
        MaterialWire {
            material_id: Uuid::from_u128(id),
            title: title.into(),
            contributor: "tracer_owner".into(),
            registered_at_micros: 0,
            version,
            audience: "Topic members".into(),
            can_share: false,
            can_revise: false,
            versions: Vec::new(),
            original_location: String::new(),
            source_revision: String::new(),
            authored_at_micros: None,
            channel: "Markdown".into(),
            digest: None,
            size_bytes: None,
            extraction: None,
            extraction_reason: None,
            has_original: false,
            unconfirmed: false,
            offline: None,
            excluded: false,
            can_withdraw: false,
            can_report_access_lost: false,
            can_request_deletion: false,
            withdrawal: None,
            access_losses: Vec::new(),
            online: None,
        }
    }

    fn between<'a>(html: &'a str, open: &str, close: &str) -> &'a str {
        let start = html
            .find(open)
            .unwrap_or_else(|| panic!("no {open}: {html}"));
        let rest = &html[start..];
        let end = rest
            .find(close)
            .unwrap_or_else(|| panic!("no {close}: {html}"));
        &rest[..end]
    }

    #[test]
    fn the_form_renders_errors_linked_to_their_controls() {
        let html = render(
            draft(crate::machine_text::CONDITIONAL_ASSUMPTION),
            vec![
                Issue {
                    field: ClaimField::Condition,
                    message: Msg::ClaimConditionRequired,
                },
                Issue {
                    field: ClaimField::Body,
                    message: Msg::ClaimBodyRequired,
                },
            ],
            Some(FormStatus::Invalid(2)),
            false,
            vec![material(1, "Memo", 3)],
            vec![],
        );
        let form = between(&html, "<form", ">");
        assert!(form.contains("novalidate"), "{html}");
        assert!(form.contains("aria-label=\"Record claim\""), "{html}");
        assert!(
            form.contains("aria-describedby=\"record-claim-status\""),
            "{html}"
        );
        // Both controls are invalid and described by their own error.
        let body = between(&html, "<textarea id=\"record-claim-body\"", ">");
        assert!(body.contains("aria-invalid=\"true\""), "{body}");
        assert!(
            body.contains("aria-describedby=\"record-claim-body-error\""),
            "{body}"
        );
        let condition = between(&html, "<textarea id=\"record-claim-condition\"", ">");
        assert!(condition.contains("aria-invalid=\"true\""), "{condition}");
        assert!(
            condition.contains("aria-describedby=\"record-claim-condition-error\""),
            "{condition}"
        );
        assert!(
            html.contains(
                "<p id=\"record-claim-body-error\" class=\"input-control__error\">Claim body is required</p>"
            ),
            "{html}"
        );
        assert!(
            html.contains(
                "<p id=\"record-claim-condition-error\" class=\"input-control__error\">A confirmation condition is required for a conditional assumption</p>"
            ),
            "{html}"
        );
        // Exactly one summary, an alert, with the count.
        assert_eq!(html.matches("role=\"alert\"").count(), 1, "{html}");
        assert!(
            html.contains("<span>Not submitted: 2 fields need attention.</span>"),
            "{html}"
        );
        // A control without a problem carries none.
        let select = between(&html, "<select id=\"record-claim-form-kind\"", ">");
        assert!(!select.contains("aria-invalid"), "{select}");

        // Without problems nothing is marked and no summary is drawn.
        let html = render(
            draft(crate::machine_text::UNCERTAINTY),
            vec![],
            None,
            false,
            vec![material(1, "Memo", 3)],
            vec![],
        );
        assert!(!html.contains("aria-invalid"), "{html}");
        assert!(!html.contains("role=\"alert\""), "{html}");
        assert!(!between(&html, "<form", ">").contains("aria-describedby"));
    }

    #[test]
    fn a_group_problem_marks_the_group_and_describes_it() {
        let html = render(
            draft(crate::machine_text::VERIFIED_FACT),
            vec![Issue {
                field: ClaimField::Evidence,
                message: Msg::ClaimEvidenceRequired,
            }],
            Some(FormStatus::Invalid(1)),
            false,
            vec![material(1, "Memo", 3)],
            vec![],
        );
        let group = between(&html, "<fieldset id=\"record-claim-evidence\"", ">");
        assert!(
            group.contains("aria-describedby=\"record-claim-evidence-error\""),
            "{group}"
        );
        assert!(group.contains("aria-invalid=\"true\""), "{group}");
        assert!(group.contains("tabindex=\"-1\""), "{group}");

        // Positive control: no problem, no mark and no way to take the focus.
        let html = render(
            draft(crate::machine_text::VERIFIED_FACT),
            vec![],
            None,
            false,
            vec![material(1, "Memo", 3)],
            vec![],
        );
        let group = between(&html, "<fieldset id=\"record-claim-evidence\"", ">");
        assert!(!group.contains("aria-invalid"), "{group}");
        assert!(!group.contains("tabindex"), "{group}");

        // An empty group (nothing citable) with a problem still names it and can
        // take the focus, so the first problem always has a target.
        let html = render(
            draft(crate::machine_text::VERIFIED_FACT),
            vec![Issue {
                field: ClaimField::Evidence,
                message: Msg::ClaimEvidenceRequired,
            }],
            Some(FormStatus::Invalid(1)),
            false,
            vec![],
            vec![],
        );
        let group = between(&html, "<fieldset id=\"record-claim-evidence\"", ">");
        assert!(group.contains("tabindex=\"-1\""), "{group}");
        assert!(html.contains(">None yet</p>"), "{html}");
        assert!(!html.contains("type=\"checkbox\""), "{html}");
        assert!(
            html.contains("<span>Not submitted: 1 field needs attention.</span>"),
            "{html}"
        );
    }

    #[test]
    fn the_condition_field_renders_only_for_a_conditional_assumption() {
        let draw = |state: &str| render(draft(state), vec![], None, false, vec![], vec![]);
        for state in [
            "",
            crate::machine_text::VERIFIED_FACT,
            crate::machine_text::IF_PREMISE,
            crate::machine_text::UNCERTAINTY,
        ] {
            let html = draw(state);
            assert!(!html.contains("record-claim-condition"), "{state}: {html}");
            assert!(!html.contains("Confirmation condition"), "{state}: {html}");
        }
        // Positive control.
        let html = draw(crate::machine_text::CONDITIONAL_ASSUMPTION);
        assert!(html.contains("id=\"record-claim-condition\""), "{html}");
        assert!(html.contains(">Confirmation condition</label>"), "{html}");
        // In screen order: state, its condition, then the review result.
        let state = html.find("id=\"record-claim-state\"").expect("state");
        let condition = html
            .find("id=\"record-claim-condition\"")
            .expect("condition");
        let result = html
            .find("id=\"record-claim-review-result\"")
            .expect("result");
        assert!(state < condition && condition < result, "{html}");
        // The state's hint says what each state needs in advance.
        assert!(
            html.contains("A conditional assumption needs its confirmation condition; a verified fact needs a review result and readable evidence."),
            "{html}"
        );
    }

    #[test]
    fn nothing_is_chosen_for_the_member_and_busy_disables_the_fields() {
        let html = render(ClaimDraft::default(), vec![], None, false, vec![], vec![]);
        assert_eq!(html.matches("Choose explicitly").count(), 2, "{html}");
        // Only the two placeholders are selected: nothing is chosen implicitly.
        assert_eq!(html.matches(" selected").count(), 2, "{html}");
        assert!(
            html.contains("<option value=\"\" selected=true>Choose explicitly"),
            "{html}"
        );
        assert!(
            html.contains("<option value=\"Claim\">Claim</option>"),
            "{html}"
        );
        assert!(html.contains(">None yet</p>"), "{html}");
        assert!(html.contains(">Record claim</button>"), "{html}");
        assert!(
            !between(&html, "<fieldset", ">").contains("disabled"),
            "{html}"
        );

        let html = render(ClaimDraft::default(), vec![], None, true, vec![], vec![]);
        assert!(
            between(&html, "<fieldset", ">").contains("disabled"),
            "{html}"
        );
        assert!(html.contains(">Recording…</button>"), "{html}");
        assert!(html.contains("aria-busy=\"true\""), "{html}");
    }

    #[test]
    fn evidence_choices_follow_the_citable_materials_and_name_the_pinned_version() {
        let mut withdrawn = material(2, "Withdrawn memo", 1);
        withdrawn.excluded = true;
        let mut pinned = draft(crate::machine_text::UNCERTAINTY);
        pinned.evidence.push(MaterialCitationWire {
            material_id: Uuid::from_u128(1),
            version: 3,
        });
        let html = render(
            pinned,
            vec![],
            None,
            false,
            vec![material(1, "Pilot prep meeting memo", 4), withdrawn],
            vec![],
        );
        assert!(
            html.contains("Pilot prep meeting memo v3 (now v4)"),
            "{html}"
        );
        assert!(!html.contains("Withdrawn memo"), "{html}");
        assert!(!html.contains(">None yet</p>"), "{html}");
        let option = between(
            &html,
            "<input id=\"record-claim-evidence-000000000001\"",
            ">",
        );
        assert!(option.contains("checked=true"), "{option}");

        let html = render(
            draft(crate::machine_text::UNCERTAINTY),
            vec![],
            None,
            false,
            vec![material(1, "Pilot prep meeting memo", 4)],
            vec![],
        );
        assert!(html.contains("Pilot prep meeting memo v4<"), "{html}");
        assert!(!html.contains("(now"), "{html}");
    }

    fn candidate(
        statement: u64,
        question: Option<u64>,
        kind: ideapot_wire::client_relay::ClientStatementKindWire,
    ) -> ClientStatementCandidateWire {
        ClientStatementCandidateWire {
            statement,
            version: 1,
            kind,
            question,
            recorder: "consultant".into(),
            source_time_micros: 86_400_000_000,
            superseded_by: None,
        }
    }

    #[test]
    fn citation_choices_name_statements_without_their_words() {
        use ideapot_wire::client_relay::ClientStatementKindWire::{Answer, Opinion};
        let mut corrected = candidate(2, None, Opinion);
        corrected.version = 2;
        corrected.superseded_by = Some(3);
        let mut chosen = draft(crate::machine_text::UNCERTAINTY);
        chosen.citations.insert(1, 1);
        let html = render(
            chosen,
            vec![],
            None,
            false,
            vec![],
            vec![candidate(1, Some(1), Answer), corrected],
        );
        // The group names itself, helps, and offers each statement by number.
        assert!(
            html.contains("<legend class=\"input-control__label\">Client statements this claim interprets (optional)</legend>"),
            "{html}"
        );
        assert!(
            html.contains(
                "A citation is not evidence: a verified fact still needs readable evidence."
            ),
            "{html}"
        );
        assert!(!html.contains("(S-11)"), "{html}");
        let first = "Client statement 1 — client answer to question 1 · said on 1970-01-02 · recorded by consultant";
        let second = "Client statement 2 — client opinion · said on 1970-01-02 · recorded by consultant · wording v2 · superseded by statement 3";
        let at = html.find(first).expect("first choice");
        let then = html.find(second).expect("second choice");
        assert!(at < then, "{html}");
        let input = between(&html, "<input id=\"record-claim-citations-1\"", ">");
        assert!(input.contains("checked=true"), "{input}");
        let input = between(&html, "<input id=\"record-claim-citations-2\"", ">");
        assert!(!input.contains("checked"), "{input}");

        // No statement of the topic: no group at all (positive control above).
        let html = render(
            draft(crate::machine_text::UNCERTAINTY),
            vec![],
            None,
            false,
            vec![],
            vec![],
        );
        assert!(!html.contains("record-claim-citations"), "{html}");
        assert!(!html.contains("Client statements this claim"), "{html}");
    }

    /// Whether the refusal of `code` shows on the rendered form: its field's
    /// control (or group) is `aria-invalid`, described by the error paragraph
    /// that carries the sentence as the catalog words it.
    pub(crate) fn server_code_is_linked(code: MessageCodeWire) -> bool {
        let refusal = crate::test_support::refusal(code);
        let Some(field) = claim_server_field(refusal).and_then(ClaimField::from_server_name) else {
            return false;
        };
        let html = render(
            draft(crate::machine_text::CONDITIONAL_ASSUMPTION),
            vec![Issue {
                field,
                message: Msg::Refused(refusal),
            }],
            Some(FormStatus::Rejected(refusal)),
            false,
            vec![material(1, "Memo", 3)],
            vec![candidate(
                1,
                None,
                ideapot_wire::client_relay::ClientStatementKindWire::Opinion,
            )],
        );
        let id = field.id();
        let Some(at) = html.find(&format!(" id=\"{id}\"")) else {
            return false;
        };
        let open = html[..at].rfind('<').unwrap_or(0);
        let tag = &html[open..at + html[at..].find('>').unwrap_or(0)];
        let sentence = crate::test_support::said(code)
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\'', "&#39;");
        tag.contains("aria-invalid=\"true\"")
            && tag.contains(&format!("{id}-error"))
            && html.contains(&format!(
                "<p id=\"{id}-error\" class=\"input-control__error\">{sentence}</p>"
            ))
    }

    #[test]
    fn every_mapped_refusal_is_linked_on_the_rendered_form() {
        use ideapot_wire::RefusalFieldWire as F;
        let mut linked = 0;
        for code in MessageCodeWire::SAMPLES {
            if claim_server_field(crate::test_support::refusal(*code)).is_some() {
                assert!(server_code_is_linked(*code), "{code:?}");
                linked += 1;
            }
        }
        assert!(linked >= 10, "{linked}");
        // Positive control of the check itself: a code no field takes is not.
        assert!(!server_code_is_linked(MessageCodeWire::Required {
            field: F::Purpose
        }));
    }

    fn sent(model: &mut ClaimFormModel) -> WorkbenchCommandWire {
        match model.submit(Uuid::from_u128(9)) {
            Submission::Send(request) => *request,
            other => panic!("expected a request, got {other:?}"),
        }
    }

    fn settle_now(
        model: &mut ClaimFormModel,
        result: Result<Uuid, ServerFnError>,
    ) -> (Result<Uuid, FormStatus>, Option<ClaimField>) {
        let generation = model.generation;
        model.settle(generation, result).expect("a current request")
    }

    fn valid_model() -> ClaimFormModel {
        ClaimFormModel {
            draft: draft(crate::machine_text::UNCERTAINTY),
            ..ClaimFormModel::default()
        }
    }

    fn lost() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    fn conflict() -> ServerFnError {
        crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged)
    }

    #[test]
    fn an_unknown_outcome_keeps_the_draft_and_the_request_and_only_a_confirmation_clears_them() {
        let mut model = valid_model();
        let first = sent(&mut model);
        let (settled, focus) = settle_now(&mut model, Err(lost()));
        assert_eq!(settled, Err(FormStatus::Unknown));
        assert_eq!(focus, None);
        assert_eq!(
            model.draft,
            draft(crate::machine_text::UNCERTAINTY),
            "the draft is kept"
        );
        assert_eq!(model.retry.request, Some(first.clone()));
        // The same input confirms with the very same request.
        assert_eq!(sent(&mut model), first);
        let target = Uuid::from_u128(77);
        let (settled, _) = settle_now(&mut model, Ok(target));
        assert_eq!(settled, Ok(target));
        assert_eq!(model.draft, ClaimDraft::default());
        assert_eq!(model.retry, Retry::new());
        assert_eq!(model.status, None);
    }

    #[test]
    fn a_changed_input_after_an_unknown_outcome_is_checked_against_the_request_before_the_rules() {
        let mut model = valid_model();
        let first = sent(&mut model);
        let _ = settle_now(&mut model, Err(lost()));
        // Changed and invalid (an empty body): not "invalid", not sent, no focus.
        model.edit(ClaimEdit::Body(String::new()));
        assert_eq!(model.submit(Uuid::from_u128(9)), Submission::Edited);
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        assert!(model.issues.is_empty());
        // Changed and valid: the same.
        model.edit(ClaimEdit::Body("Another body".into()));
        assert_eq!(model.submit(Uuid::from_u128(9)), Submission::Edited);
        assert_eq!(model.retry.request, Some(first.clone()));
        // Put back, the retained request goes out again unchanged.
        model.edit(ClaimEdit::Body("The pilot is open".into()));
        assert_eq!(sent(&mut model), first);
    }

    #[test]
    fn a_conflicted_draft_is_discarded_by_read_again_however_the_status_line_changed() {
        let mut model = valid_model();
        model.observe_reload(1);
        sent(&mut model);
        let _ = settle_now(&mut model, Err(conflict()));
        assert!(matches!(model.status, Some(FormStatus::Conflict)));
        // An invalid resubmit replaces the status line, not the conflict.
        model.edit(ClaimEdit::Body(String::new()));
        assert!(matches!(
            model.submit(Uuid::from_u128(9)),
            Submission::Invalid(_)
        ));
        assert!(matches!(model.status, Some(FormStatus::Invalid(_))));
        assert!(model.retry.conflicted);
        model.observe_reload(2);
        assert_eq!(model.draft, ClaimDraft::default());
        assert_eq!(model.status, None);
        assert!(model.issues.is_empty());
        assert_eq!(model.retry, Retry::new());
    }

    #[test]
    fn a_reload_keeps_a_draft_that_was_not_conflicted_and_the_first_sight_discards_nothing() {
        let mut model = valid_model();
        model.observe_reload(5);
        assert_eq!(
            model.draft,
            draft(crate::machine_text::UNCERTAINTY),
            "the first sight only notes it"
        );
        sent(&mut model);
        let _ = settle_now(&mut model, Err(lost()));
        let kept = model.retry.request.clone();
        model.observe_reload(6);
        assert_eq!(model.draft, draft(crate::machine_text::UNCERTAINTY));
        assert_eq!(model.retry.request, kept, "an unknown request survives");
        // A live refresh of the same generation changes nothing.
        model.observe_reload(6);
        assert_eq!(model.retry.request, kept);
    }

    #[test]
    fn leaving_a_state_clears_the_problems_that_no_longer_apply_and_the_count_follows() {
        let mut model = ClaimFormModel {
            draft: draft(crate::machine_text::VERIFIED_FACT),
            ..ClaimFormModel::default()
        };
        assert!(matches!(
            model.submit(Uuid::from_u128(9)),
            Submission::Invalid(ClaimField::ReviewResult)
        ));
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        model.edit(ClaimEdit::State(crate::machine_text::UNCERTAINTY.into()));
        assert!(model.issues.is_empty());
        assert_eq!(model.status, None, "no summary once nothing is left");

        // A state that still needs one of them keeps that one, and the count.
        let mut model = ClaimFormModel {
            draft: draft(crate::machine_text::VERIFIED_FACT),
            ..ClaimFormModel::default()
        };
        model.submit(Uuid::from_u128(9));
        model.edit(ClaimEdit::State(
            crate::machine_text::CONDITIONAL_ASSUMPTION.into(),
        ));
        assert!(model.issues.message_of(ClaimField::ReviewResult).is_none());
        assert!(model.issues.message_of(ClaimField::Evidence).is_none());
        assert_eq!(model.status, None);

        // A server sentence on a field stays until that field is edited.
        let mut model = valid_model();
        sent(&mut model);
        let _ = settle_now(
            &mut model,
            Err(crate::test_support::coded(
                MessageCodeWire::EvidenceWithdrawn,
            )),
        );
        assert!(model.issues.message_of(ClaimField::Evidence).is_some());
        model.edit(ClaimEdit::State(
            crate::machine_text::CONDITIONAL_ASSUMPTION.into(),
        ));
        assert!(model.issues.message_of(ClaimField::Evidence).is_some());
        model.edit(ClaimEdit::Evidence {
            material_id: Uuid::from_u128(1),
            version: 1,
            on: true,
        });
        assert!(model.issues.message_of(ClaimField::Evidence).is_none());
    }

    #[test]
    fn a_rejection_ties_the_server_sentence_to_its_field_and_names_it_as_the_focus() {
        let mut model = valid_model();
        sent(&mut model);
        let (settled, focus) = settle_now(
            &mut model,
            Err(crate::test_support::coded(
                MessageCodeWire::EvidenceWithdrawn,
            )),
        );
        assert!(matches!(settled, Err(FormStatus::Rejected(_))));
        assert_eq!(focus, Some(ClaimField::Evidence));
        assert_eq!(model.draft, draft(crate::machine_text::UNCERTAINTY));
    }

    /// The draft is state of the frame, not of the form component: a form
    /// mounted on a model that already holds a draft draws it.
    #[test]
    fn the_form_draws_the_draft_of_the_state_it_is_given() {
        #[component]
        fn Holder() -> Element {
            let mut revision = use_signal(|| 0_u64);
            let state = use_claim_form_state(revision);
            use_hook(|| {
                let mut model = state.model;
                model.write().draft.body = "Kept while away".into();
                revision += 1;
            });
            rsx! {
                RecordClaimForm {
                    state,
                    topic_id: Uuid::from_u128(1),
                    reload_generation: 0,
                    materials: vec![],
                    statements: vec![],
                }
            }
        }
        let mut vdom = VirtualDom::new(Holder);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(html.contains("Kept while away"), "{html}");
    }

    #[test]
    fn an_answer_to_a_request_sent_before_a_reset_settles_nothing() {
        for stale in [Err(lost()), Ok(Uuid::from_u128(5))] {
            let mut model = valid_model();
            let _ = sent(&mut model);
            let old = model.generation;
            model.reset();
            assert_eq!(model.draft, ClaimDraft::default());
            assert_ne!(model.generation, old);
            // A draft typed after the reset is neither erased by a late success
            // nor blocked by a late unknown outcome.
            model.edit(ClaimEdit::Body("Typed after".into()));
            model.edit(ClaimEdit::Form(crate::machine_text::FORM_CLAIM.into()));
            model.edit(ClaimEdit::State(crate::machine_text::UNCERTAINTY.into()));
            assert!(model.settle(old, stale).is_none());
            assert_eq!(model.draft.body, "Typed after");
            assert!(!model.retry.unknown);
            assert_eq!(model.retry, Retry::new());
            // The next submit is an ordinary one.
            assert!(matches!(
                model.submit(Uuid::from_u128(9)),
                Submission::Send(_)
            ));
        }
    }
}
