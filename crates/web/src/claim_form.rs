//! The "Record claim" form of a topic (S-02) on the shared form behaviour:
//! every problem at once in field order (the same rules and sentences as the
//! server), the focus on the first problem, the confirmation condition shown
//! only for a conditional assumption, and an unknown outcome confirmed only by
//! sending the same request again. The server stays the authority: the client
//! check mirrors its rules and a server refusal is tied to its field through
//! the one `SERVER_FIELD_ERRORS` table.

use std::collections::BTreeMap;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{
    ClientStatementCandidateWire, ClientStatementCitationWire, MaterialCitationWire, MaterialWire,
    WorkbenchActionWire, WorkbenchCommandWire,
};

use crate::claim_record::statement_kind;
use crate::command::{failure, Edited, Retry};
use crate::controls::{
    ActionControl, ActionKind, CheckOption, ChoiceGroup, InputControl, SelectControl,
};
use crate::form::{classify, FormStatus, FormStatusLine, Issue, Issues, OnDemand};
use crate::i18n::{use_text, Msg, Text};
use crate::workbench::{
    citable, claim_server_field, submit_workbench, utc, CLAIM_BODY, CLIENT_STATEMENTS,
    CONDITIONAL_ASSUMPTION, CONFIRMATION_CONDITION, CONTRIBUTION_FORM, FORM_CLAIM, FORM_INSIGHT,
    FORM_OPINION, IF_PREMISE, MAX_CITED_STATEMENTS, READABLE_EVIDENCE, REVIEW_RESULT, UNCERTAINTY,
    VERIFICATION_STATE, VERIFIED_FACT,
};

/// The id of the element that holds the form: the first-problem focus and the
/// first-field focus look inside it.
pub(crate) const FORM_CONTAINER: &str = "record-claim-form";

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
            ClaimField::Condition => draft.state == CONDITIONAL_ASSUMPTION,
            _ => true,
        }
    }

    /// The field a server refusal's field name (the `SERVER_FIELD_ERRORS`
    /// table's) stands for.
    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            CLAIM_BODY => Some(ClaimField::Body),
            CONTRIBUTION_FORM => Some(ClaimField::Form),
            VERIFICATION_STATE => Some(ClaimField::State),
            CONFIRMATION_CONDITION => Some(ClaimField::Condition),
            REVIEW_RESULT => Some(ClaimField::ReviewResult),
            READABLE_EVIDENCE => Some(ClaimField::Evidence),
            CLIENT_STATEMENTS => Some(ClaimField::Citations),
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
}

/// Applies the edit and says which field it changed.
pub(crate) fn apply_edit(draft: &mut ClaimDraft, edit: ClaimEdit) -> ClaimField {
    match edit {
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
            draft
                .evidence
                .retain(|citation| citation.material_id != material_id);
            if on {
                draft.evidence.push(MaterialCitationWire {
                    material_id,
                    version,
                });
            }
            ClaimField::Evidence
        }
        ClaimEdit::Citation {
            statement,
            version,
            on,
        } => {
            if on {
                draft.citations.insert(statement, version);
            } else {
                draft.citations.remove(&statement);
            }
            ClaimField::Citations
        }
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
    if draft.state == VERIFIED_FACT && draft.review_result.trim().is_empty() {
        add(ClaimField::ReviewResult, Msg::ClaimReviewResultRequired);
    }
    if draft.state == VERIFIED_FACT && draft.evidence.is_empty() {
        add(ClaimField::Evidence, Msg::ClaimEvidenceRequired);
    }
    if draft.citations.len() > MAX_CITED_STATEMENTS {
        add(ClaimField::Citations, Msg::ClaimTooManyCitations);
    }
    Issues::new(issues)
}

fn optional(text: &str) -> Option<String> {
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

/// The problems a settled-as-rejected submission ties to a field: the server's
/// sentence, as it came, on the field the one table names.
fn rejected_issues(status: &FormStatus) -> Issues<ClaimField> {
    let FormStatus::Rejected(text) = status else {
        return Issues::none();
    };
    match claim_server_field(text).and_then(ClaimField::from_server_name) {
        Some(field) => Issues::new(vec![Issue {
            field,
            message: Msg::ServerSentence(text.clone()),
        }]),
        None => Issues::none(),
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
fn statement_label(t: Text, statement: &ClientStatementCandidateWire) -> String {
    let stamp = utc(statement.source_time_micros);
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
) -> Element {
    let t = use_text();
    let error = |field: ClaimField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let state_options = vec![
        (
            VERIFIED_FACT.to_owned(),
            t.get(Msg::ClaimStateVerified).into_owned(),
        ),
        (
            CONDITIONAL_ASSUMPTION.to_owned(),
            t.get(Msg::ClaimStateConditional).into_owned(),
        ),
        (
            IF_PREMISE.to_owned(),
            t.get(Msg::ClaimStateIfPremise).into_owned(),
        ),
        (
            UNCERTAINTY.to_owned(),
            t.get(Msg::ClaimStateUncertainty).into_owned(),
        ),
    ];
    let form_options = vec![
        (
            FORM_CLAIM.to_owned(),
            t.get(Msg::ClaimFormClaim).into_owned(),
        ),
        (
            FORM_OPINION.to_owned(),
            t.get(Msg::ClaimFormOpinion).into_owned(),
        ),
        (
            FORM_INSIGHT.to_owned(),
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
            fieldset { class: "form-fields", disabled: busy,
                p { class: "type-meta", "{t.get(Msg::ClaimAudienceNote)}" }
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
                SelectControl {
                    id: ClaimField::State.id(),
                    label: t.get(Msg::ClaimStateLabel).into_owned(),
                    options: state_options,
                    value: draft.state.clone(),
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    hint: t.get(Msg::ClaimStateHint).into_owned(),
                    error: error(ClaimField::State),
                    onchange: move |event: FormEvent| onedit.call(ClaimEdit::State(event.value())),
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
                ChoiceGroup {
                    id: ClaimField::Evidence.id(),
                    legend: t.get(Msg::ClaimEvidenceLegend).into_owned(),
                    error: error(ClaimField::Evidence),
                    if !materials.iter().any(citable) {
                        p { "{t.get(Msg::EmptyNone)}" }
                    }
                    for material in materials.iter().filter(|material| citable(material)) {
                        {
                            let chosen = draft
                                .evidence
                                .iter()
                                .find(|citation| citation.material_id == material.material_id)
                                .map(|citation| citation.version);
                            let (material_id, version) = (material.material_id, material.version);
                            rsx! {
                                CheckOption {
                                    key: "{material_id}",
                                    id: format!("record-claim-evidence-{material_id}"),
                                    label: evidence_label(t, chosen, material),
                                    checked: chosen.is_some(),
                                    onchange: move |event: FormEvent| {
                                        onedit
                                            .call(ClaimEdit::Evidence {
                                                material_id,
                                                version,
                                                on: event.checked(),
                                            })
                                    },
                                }
                            }
                        }
                    }
                }
                if !statements.is_empty() {
                    ChoiceGroup {
                        id: ClaimField::Citations.id(),
                        legend: t.get(Msg::ClaimCitationsLegend).into_owned(),
                        hint: t.get(Msg::ClaimCitationsHelp).into_owned(),
                        error: error(ClaimField::Citations),
                        for statement in statements.iter() {
                            {
                                let (number, version) = (statement.statement, statement.version);
                                rsx! {
                                    CheckOption {
                                        key: "{number}",
                                        id: format!("record-claim-citations-{number}"),
                                        label: statement_label(t, statement),
                                        checked: draft.citations.contains_key(&number),
                                        onchange: move |event: FormEvent| {
                                            onedit
                                                .call(ClaimEdit::Citation {
                                                    statement: number,
                                                    version,
                                                    on: event.checked(),
                                                })
                                        },
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "action-row",
                ActionControl {
                    id: "record-claim-submit",
                    label: t.get(Msg::RecordClaimSubmit).into_owned(),
                    kind: ActionKind::Primary,
                    submit: true,
                    busy,
                    busy_label: t.get(Msg::RecordClaimWorking).into_owned(),
                }
            }
            FormStatusLine { id: "record-claim-status".to_string(), status: status.clone() }
        }
    }
}

/// What a submit asks the form to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Submission {
    /// Problems were found: nothing is sent; the control to put the focus on.
    Invalid(&'static str),
    /// The input changed while an earlier submission is unconfirmed.
    Edited,
    /// A request is in flight.
    Busy,
    /// Send this request (a retained one, for an unchanged retry).
    Send(Box<WorkbenchCommandWire>),
}

/// The form's state, kept by the topic frame so it outlives a move between
/// the topic's screens: the draft, its problems, the status line and the
/// retained request. Every rule of what a submit, an edit, a result or a
/// reload does is a method here, with no signal in it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClaimFormModel {
    pub(crate) draft: ClaimDraft,
    pub(crate) issues: Issues<ClaimField>,
    pub(crate) status: Option<FormStatus>,
    /// The retained request; its `conflicted` flag, not the status line, says
    /// the draft is a rejected one that an explicit reload discards.
    pub(crate) retry: Retry<WorkbenchCommandWire>,
    applied_reload: Option<u64>,
    /// Bumped by every reset: a request sent before it is a stale one, and
    /// its late answer settles nothing.
    pub(crate) generation: u64,
}

impl Default for ClaimFormModel {
    fn default() -> Self {
        Self {
            draft: ClaimDraft::default(),
            issues: Issues::none(),
            status: None,
            retry: Retry::new(),
            applied_reload: None,
            generation: 0,
        }
    }
}

impl ClaimFormModel {
    /// Back to nothing (a refusal of the topic); a request still in flight
    /// belongs to the generation before and is dropped when it answers.
    pub(crate) fn reset(&mut self) {
        let next = self.generation + 1;
        *self = Self::default();
        self.generation = next;
    }

    pub(crate) fn busy(&self) -> bool {
        self.retry.pending
    }

    /// Whether `generation` is a reload this model has not seen.
    pub(crate) fn reload_is_new(&self, generation: u64) -> bool {
        self.applied_reload != Some(generation)
    }

    /// An explicit read again discards only a conflicted draft (never a live
    /// refresh) and forgets only a conflicted request; an in-flight or unknown
    /// one keeps its exact request.
    pub(crate) fn observe_reload(&mut self, generation: u64) {
        let seen = self.applied_reload.replace(generation);
        if seen.is_none() || seen == Some(generation) {
            return;
        }
        if self.retry.conflicted {
            self.draft = ClaimDraft::default();
            self.issues = Issues::none();
            self.status = None;
        }
        self.retry.reloaded();
    }

    /// Applies an edit: the edited field's problem goes, and with a state
    /// change so does every problem that no longer applies to the new state
    /// (a server refusal keeps its sentence until its own field is edited);
    /// a count that was shown follows.
    pub(crate) fn edit(&mut self, edit: ClaimEdit) {
        let field = apply_edit(&mut self.draft, edit);
        self.issues.clear(field);
        if field == ClaimField::State {
            let current = validate(&self.draft);
            self.issues.retain(|issue| {
                matches!(issue.message, Msg::ServerSentence(_))
                    || current.message_of(issue.field).is_some()
            });
        }
        if matches!(self.status, Some(FormStatus::Invalid(_))) {
            self.status = (!self.issues.is_empty()).then(|| FormStatus::Invalid(self.issues.len()));
        }
    }

    /// One submit. An unconfirmed earlier submission is checked first: only
    /// the same input confirms it, a changed one (valid or not) is not sent and
    /// moves no focus. Otherwise every problem is found before anything is sent.
    pub(crate) fn submit(&mut self, topic_id: Uuid) -> Submission {
        if self.retry.pending {
            return Submission::Busy;
        }
        let candidate = WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id,
            action: record_claim_action(&self.draft),
        };
        if !self.retry.unknown {
            let found = validate(&self.draft);
            if let Some(first) = found.first() {
                let target = first.field.id();
                self.status = Some(FormStatus::Invalid(found.len()));
                self.issues = found;
                return Submission::Invalid(target);
            }
        }
        match self.retry.resubmit(0, candidate) {
            Ok(Some(request)) => {
                self.issues = Issues::none();
                self.status = None;
                Submission::Send(Box::new(request))
            }
            Ok(None) => Submission::Busy,
            Err(Edited) => {
                self.status = Some(FormStatus::UnconfirmedEdited);
                Submission::Edited
            }
        }
    }

    /// The server's answer. Only a confirmed record clears the draft; every
    /// failure keeps it. Returns how it ended and the control to focus.
    /// `None` when the request was sent before a reset: its answer is dropped.
    pub(crate) fn settle(
        &mut self,
        generation: u64,
        result: Result<Uuid, ServerFnError>,
    ) -> Option<(Result<Uuid, FormStatus>, Option<&'static str>)> {
        if generation != self.generation {
            return None;
        }
        Some(match result {
            Ok(recorded) => {
                self.retry.succeeded();
                self.draft = ClaimDraft::default();
                self.issues = Issues::none();
                self.status = None;
                (Ok(recorded), None)
            }
            Err(error) => {
                self.retry.failed(&failure(&error));
                let failed = classify(&error);
                let tied = rejected_issues(&failed);
                let target = tied.first().map(|issue| issue.field.id());
                self.issues = tied;
                self.status = Some(failed.clone());
                (Err(failed), target)
            }
        })
    }
}

/// The frame's claim-form state: the model, the on-demand state of the
/// section that holds the form, and the way a request is sent. Created once
/// per topic by the topic frame, so leaving the evidence screen keeps the
/// draft, the retained request (and its command id) and what a confirmed
/// record asks for; the frame sends the request, so an answer that arrives
/// while the screen is away still settles it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ClaimFormState {
    pub(crate) model: Signal<ClaimFormModel>,
    pub(crate) on_demand: Signal<OnDemand>,
    send: Callback<(u64, WorkbenchCommandWire)>,
}

pub(crate) fn use_claim_form_state(workbench_revision: Signal<u64>) -> ClaimFormState {
    let mut model = use_signal(ClaimFormModel::default);
    let mut on_demand = use_signal(OnDemand::default);
    let mut workbench_revision = workbench_revision;
    let send = use_callback(move |(generation, request): (u64, WorkbenchCommandWire)| {
        spawn(async move {
            let result = submit_workbench(request)
                .await
                .map(|recorded| recorded.target_id);
            let Some((settled, focus)) = model.write().settle(generation, result) else {
                return;
            };
            on_demand.write().settled(settled.as_ref().map(|id| *id));
            match settled {
                Ok(_) => {
                    workbench_revision += 1;
                    crate::section_scroll::focus_element_when_settled("record-claim-toggle");
                }
                Err(_) => {
                    if let Some(target) = focus {
                        crate::section_scroll::focus_field_when_drawn(target);
                    }
                }
            }
        });
    });
    ClaimFormState {
        model,
        on_demand,
        send,
    }
}

impl ClaimFormState {
    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(mut self) {
        self.model.write().reset();
        self.on_demand.set(OnDemand::default());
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
    let mut model = state.model;
    let send = state.send;
    use_effect(use_reactive!(|reload_generation| {
        if model.peek().reload_is_new(reload_generation) {
            model.write().observe_reload(reload_generation);
        }
    }));
    let current = model.read().clone();
    let busy = current.busy();
    rsx! {
        RecordClaimFormView {
            draft: current.draft,
            issues: current.issues,
            status: current.status,
            busy,
            materials,
            statements,
            onedit: move |edit| model.write().edit(edit),
            onsubmit: move |_| {
                let submission = model.write().submit(topic_id);
                let generation = model.peek().generation;
                match submission {
                    Submission::Invalid(target) => {
                        crate::section_scroll::focus_field_when_drawn(target);
                    }
                    Submission::Send(request) => send.call((generation, *request)),
                    Submission::Edited | Submission::Busy => {}
                }
            },
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn draft(state: &str) -> ClaimDraft {
        ClaimDraft {
            body: "The pilot is open".into(),
            form: FORM_CLAIM.into(),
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
        let mut empty_body = draft(CONDITIONAL_ASSUMPTION);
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
        let issues = validate(&draft(VERIFIED_FACT));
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
        assert!(validate(&draft(UNCERTAINTY)).is_empty());
    }

    #[test]
    fn a_hidden_condition_is_neither_checked_nor_sent() {
        let mut uncertain = draft(UNCERTAINTY);
        uncertain.condition = "when the pilot ends".into();
        assert!(!ClaimField::Condition.shown(&uncertain));
        assert!(validate(&uncertain).is_empty());
        let WorkbenchActionWire::RecordClaim { condition, .. } = record_claim_action(&uncertain)
        else {
            panic!("a record-claim request");
        };
        assert_eq!(condition, None);

        // A hidden empty condition is not a problem either.
        let mut hidden_empty = draft(VERIFIED_FACT);
        hidden_empty.review_result = "Kept".into();
        hidden_empty.evidence.push(MaterialCitationWire {
            material_id: Uuid::from_u128(1),
            version: 1,
        });
        assert!(validate(&hidden_empty).is_empty());

        // Positive control: the same text on a conditional assumption is
        // checked and sent.
        let mut conditional = draft(CONDITIONAL_ASSUMPTION);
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
        uncertain.state = CONDITIONAL_ASSUMPTION.into();
        assert_eq!(uncertain.condition, "when the pilot ends");
        assert!(validate(&uncertain).is_empty());
    }

    #[test]
    fn the_request_carries_the_draft_in_the_servers_shape() {
        let mut full = draft(VERIFIED_FACT);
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
        let mut many = draft(UNCERTAINTY);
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
            apply_edit(&mut state, ClaimEdit::State(CONDITIONAL_ASSUMPTION.into())),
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

    #[cfg(feature = "server")]
    #[test]
    fn server_messages_map_to_claim_fields_through_the_one_table() {
        use crate::workbench::SERVER_FIELD_ERRORS;
        let mut mapped = 0;
        for (message, field) in SERVER_FIELD_ERRORS {
            let tied = claim_server_field(message);
            if let Some(name) = tied {
                mapped += 1;
                assert_eq!(name, *field, "{message}");
                assert!(ClaimField::from_server_name(name).is_some(), "{message}");
            }
        }
        for (message, field) in [
            ("Claim body is required", ClaimField::Body),
            ("Choose a contribution form", ClaimField::Form),
            ("Choose a verification state", ClaimField::State),
            (
                "A confirmation condition is required for a conditional assumption",
                ClaimField::Condition,
            ),
            (
                "conditional assumptions require a confirmation condition",
                ClaimField::Condition,
            ),
            (
                "A review result is required for a verified fact",
                ClaimField::ReviewResult,
            ),
            ("A review result is required", ClaimField::ReviewResult),
            (
                "A verified fact requires readable evidence",
                ClaimField::Evidence,
            ),
            (
                "verified facts require at least one readable evidence item",
                ClaimField::Evidence,
            ),
            (
                "Withdrawn or unavailable material cannot be cited as evidence",
                ClaimField::Evidence,
            ),
            (
                "Material with unconfirmed extraction cannot be cited as evidence",
                ClaimField::Evidence,
            ),
            ("Cite at most 8 client statements.", ClaimField::Citations),
            (
                "Cite each client statement only once.",
                ClaimField::Citations,
            ),
        ] {
            let name = claim_server_field(message).unwrap_or_else(|| panic!("{message}"));
            assert_eq!(ClaimField::from_server_name(name), Some(field), "{message}");
            let issues = rejected_issues(&FormStatus::Rejected(message.into()));
            assert_eq!(
                issues.message_of(field),
                Some(&Msg::ServerSentence(message.into())),
                "{message}"
            );
        }
        assert!(mapped >= 13, "{mapped}");
        // A message the table does not name, another form's field, and every
        // status that is not a rejection, name no field.
        for message in [
            "Unmapped validation",
            "Purpose is required",
            "An objection reason is required",
            "Claim body is required.",
        ] {
            assert_eq!(claim_server_field(message), None, "{message}");
            assert!(
                rejected_issues(&FormStatus::Rejected(message.into())).is_empty(),
                "{message}"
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
            draft(CONDITIONAL_ASSUMPTION),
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
            draft(UNCERTAINTY),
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
            draft(VERIFIED_FACT),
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
            draft(VERIFIED_FACT),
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
            draft(VERIFIED_FACT),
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
        for state in ["", VERIFIED_FACT, IF_PREMISE, UNCERTAINTY] {
            let html = draw(state);
            assert!(!html.contains("record-claim-condition"), "{state}: {html}");
            assert!(!html.contains("Confirmation condition"), "{state}: {html}");
        }
        // Positive control.
        let html = draw(CONDITIONAL_ASSUMPTION);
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
        let mut pinned = draft(UNCERTAINTY);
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
            "<input id=\"record-claim-evidence-00000000-0000-0000-0000-000000000001\"",
            ">",
        );
        assert!(option.contains("checked=true"), "{option}");

        let html = render(
            draft(UNCERTAINTY),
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
        let mut chosen = draft(UNCERTAINTY);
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
        let html = render(draft(UNCERTAINTY), vec![], None, false, vec![], vec![]);
        assert!(!html.contains("record-claim-citations"), "{html}");
        assert!(!html.contains("Client statements this claim"), "{html}");
    }

    /// Whether the server's `message` shows on the rendered form: its field's
    /// control (or group) is `aria-invalid`, described by the error paragraph
    /// that carries the sentence as it came.
    pub(crate) fn server_message_is_linked(message: &str) -> bool {
        let Some(field) = claim_server_field(message).and_then(ClaimField::from_server_name) else {
            return false;
        };
        let html = render(
            draft(CONDITIONAL_ASSUMPTION),
            vec![Issue {
                field,
                message: Msg::ServerSentence(message.into()),
            }],
            Some(FormStatus::Rejected(message.into())),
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
        let sentence = message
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
    fn every_mapped_server_message_is_linked_on_the_rendered_form() {
        use crate::workbench::SERVER_FIELD_ERRORS;
        let mut linked = 0;
        for (message, _) in SERVER_FIELD_ERRORS {
            if claim_server_field(message).is_some() {
                assert!(server_message_is_linked(message), "{message}");
                linked += 1;
            }
        }
        assert!(linked >= 13, "{linked}");
        // Positive control of the check itself: a message no field takes is not.
        assert!(!server_message_is_linked("Purpose is required"));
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
    ) -> (Result<Uuid, FormStatus>, Option<&'static str>) {
        let generation = model.generation;
        model.settle(generation, result).expect("a current request")
    }

    fn valid_model() -> ClaimFormModel {
        ClaimFormModel {
            draft: draft(UNCERTAINTY),
            ..ClaimFormModel::default()
        }
    }

    fn lost() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    fn conflict() -> ServerFnError {
        ServerFnError::ServerError {
            message: crate::command::CONFLICT.into(),
            code: 500,
            details: None,
        }
    }

    #[test]
    fn an_unknown_outcome_keeps_the_draft_and_the_request_and_only_a_confirmation_clears_them() {
        let mut model = valid_model();
        let first = sent(&mut model);
        let (settled, focus) = settle_now(&mut model, Err(lost()));
        assert_eq!(settled, Err(FormStatus::Unknown));
        assert_eq!(focus, None);
        assert_eq!(model.draft, draft(UNCERTAINTY), "the draft is kept");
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
        assert!(matches!(model.status, Some(FormStatus::Conflict(_))));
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
            draft(UNCERTAINTY),
            "the first sight only notes it"
        );
        sent(&mut model);
        let _ = settle_now(&mut model, Err(lost()));
        let kept = model.retry.request.clone();
        model.observe_reload(6);
        assert_eq!(model.draft, draft(UNCERTAINTY));
        assert_eq!(model.retry.request, kept, "an unknown request survives");
        // A live refresh of the same generation changes nothing.
        model.observe_reload(6);
        assert_eq!(model.retry.request, kept);
    }

    #[test]
    fn leaving_a_state_clears_the_problems_that_no_longer_apply_and_the_count_follows() {
        let mut model = ClaimFormModel {
            draft: draft(VERIFIED_FACT),
            ..ClaimFormModel::default()
        };
        assert!(matches!(
            model.submit(Uuid::from_u128(9)),
            Submission::Invalid("record-claim-review-result")
        ));
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        model.edit(ClaimEdit::State(UNCERTAINTY.into()));
        assert!(model.issues.is_empty());
        assert_eq!(model.status, None, "no summary once nothing is left");

        // A state that still needs one of them keeps that one, and the count.
        let mut model = ClaimFormModel {
            draft: draft(VERIFIED_FACT),
            ..ClaimFormModel::default()
        };
        model.submit(Uuid::from_u128(9));
        model.edit(ClaimEdit::State(CONDITIONAL_ASSUMPTION.into()));
        assert!(model.issues.message_of(ClaimField::ReviewResult).is_none());
        assert!(model.issues.message_of(ClaimField::Evidence).is_none());
        assert_eq!(model.status, None);

        // A server sentence on a field stays until that field is edited.
        let mut model = valid_model();
        sent(&mut model);
        let _ = settle_now(
            &mut model,
            Err(ServerFnError::ServerError {
                message: "Withdrawn or unavailable material cannot be cited as evidence".into(),
                code: 500,
                details: None,
            }),
        );
        assert!(model.issues.message_of(ClaimField::Evidence).is_some());
        model.edit(ClaimEdit::State(CONDITIONAL_ASSUMPTION.into()));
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
            Err(ServerFnError::ServerError {
                message: "Withdrawn or unavailable material cannot be cited as evidence".into(),
                code: 500,
                details: None,
            }),
        );
        assert!(matches!(settled, Err(FormStatus::Rejected(_))));
        assert_eq!(focus, Some("record-claim-evidence"));
        assert_eq!(model.draft, draft(UNCERTAINTY));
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
            model.edit(ClaimEdit::Form(FORM_CLAIM.into()));
            model.edit(ClaimEdit::State(UNCERTAINTY.into()));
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
