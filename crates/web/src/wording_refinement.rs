// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stored-byte comparisons and the shared human/AI wording adoption editor.
//! The editor's state is the topic frame's (an unsent refinement outlives the
//! decision screen); its fields and rules are the shared form behaviour's:
//! every problem at once in field order, the first one taking the focus.
use crate::command::{failure, Failure};
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, InputControl, Tone};
use crate::form::{Issue, Issues};
use crate::i18n::{use_text, Msg, Text};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::*;

pub(crate) fn effective_optional(value: &str) -> Option<&str> {
    (!value.trim().is_empty()).then_some(value)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RefinementFields {
    pub wording: String,
    pub conditions: String,
    pub uncertainty: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WordingSnapshot {
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChangedField {
    Wording,
    Conditions,
    Uncertainty,
}
impl ChangedField {
    /// The machine name (`data-field`).
    fn name(self) -> &'static str {
        match self {
            Self::Wording => "wording",
            Self::Conditions => "conditions",
            Self::Uncertainty => "uncertainty",
        }
    }
    /// The field's word in a sentence ("Changed from …: wording, conditions").
    fn word(self) -> Msg {
        match self {
            Self::Wording => Msg::FieldWordWording,
            Self::Conditions => Msg::FieldWordConditions,
            Self::Uncertainty => Msg::FieldWordUncertainty,
        }
    }
    fn changed(self) -> Msg {
        match self {
            Self::Wording => Msg::WordingChanged,
            Self::Conditions => Msg::ConditionsChanged,
            Self::Uncertainty => Msg::UncertaintyChanged,
        }
    }
    fn value(self, snapshot: &WordingSnapshot, t: Text) -> String {
        let none = || t.get(Msg::NoneStated).into_owned();
        match self {
            Self::Wording => snapshot.wording.clone(),
            Self::Conditions => snapshot.conditions.clone().unwrap_or_else(none),
            Self::Uncertainty => snapshot.uncertainty.clone().unwrap_or_else(none),
        }
    }
}
impl RefinementFields {
    fn snapshot(&self) -> WordingSnapshot {
        WordingSnapshot {
            wording: self.wording.clone(),
            conditions: effective_optional(&self.conditions).map(str::to_owned),
            uncertainty: effective_optional(&self.uncertainty).map(str::to_owned),
        }
    }
}
pub(crate) fn field_changes(base: &WordingSnapshot, draft: &RefinementFields) -> Vec<ChangedField> {
    let mut changes = Vec::new();
    if base.wording != draft.wording {
        changes.push(ChangedField::Wording);
    }
    if base.conditions.as_deref() != effective_optional(&draft.conditions) {
        changes.push(ChangedField::Conditions);
    }
    if base.uncertainty.as_deref() != effective_optional(&draft.uncertainty) {
        changes.push(ChangedField::Uncertainty);
    }
    changes
}
pub(crate) fn premises_changed(
    before: &[DecisionPremiseWire],
    after: &[DecisionPremiseWire],
) -> bool {
    !before
        .iter()
        .map(|p| p.claim_id)
        .eq(after.iter().map(|p| p.claim_id))
}
/// The related members who have not stated on the current decision wording at
/// the current topic version, in the read's order: the same criterion as the
/// tally's "not stated" and the member table (a statement at an earlier topic
/// version is not one now).
pub(crate) fn pending_statements(data: &TopicAgreementWire) -> Vec<&str> {
    data.related_members
        .iter()
        .filter(|m| {
            m.statement
                .as_ref()
                .is_none_or(|statement| statement.topic_version != data.topic_version)
        })
        .map(|m| m.handle.as_str())
        .collect()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RefinementBase {
    pub topic_version: u64,
    pub wording_version: u64,
    pub snapshot: WordingSnapshot,
    pub premises: Vec<Uuid>,
}
impl RefinementBase {
    pub(crate) fn from_decision(topic_version: u64, decision: &DecisionWordingWire) -> Self {
        Self {
            topic_version,
            wording_version: decision.wording_version,
            snapshot: WordingSnapshot {
                wording: decision.wording.clone(),
                conditions: decision.conditions.clone(),
                uncertainty: decision.uncertainty.clone(),
            },
            premises: decision.premises.iter().map(|p| p.claim_id).collect(),
        }
    }
}

/// The fields of the editor; the declaration order is the screen order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RefineField {
    Wording,
    Conditions,
    Uncertainty,
    Reason,
}

impl RefineField {
    fn slug(self) -> &'static str {
        match self {
            Self::Wording => "wording",
            Self::Conditions => "conditions",
            Self::Uncertainty => "uncertainty",
            Self::Reason => "reason",
        }
    }

    /// The id of the field's control.
    pub(crate) fn control_id(self) -> String {
        format!("wording-refinement-{}", self.slug())
    }
}

/// An edit of one field of the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RefineEdit {
    Wording(String),
    Conditions(String),
    Uncertainty(String),
    Reason(String),
}

/// What the line above the editor's form says: a sentence and how loud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RefinementNote {
    pub message: Msg,
    pub warning: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refinement {
    pub base: RefinementBase,
    pub fields: RefinementFields,
    pub reason: String,
    pub retry: Option<AgreementCommandWire>,
    pub pending: bool,
    pub error: Option<RefinementNote>,
    /// The problems of the last submission, in field order.
    pub issues: Issues<RefineField>,
    pub conflicted: bool,
    pub unknown: bool,
    /// The number of the requester's own AI wording suggestion that filled the
    /// editor; `None` for a refinement started from the wording itself.
    pub adopted_from: Option<u32>,
}
impl Refinement {
    pub(crate) fn start(base: RefinementBase) -> Self {
        let fields = RefinementFields {
            wording: base.snapshot.wording.clone(),
            conditions: base.snapshot.conditions.clone().unwrap_or_default(),
            uncertainty: base.snapshot.uncertainty.clone().unwrap_or_default(),
        };
        Self::adopt(base, fields)
    }
    pub(crate) fn adopt(base: RefinementBase, fields: RefinementFields) -> Self {
        Self {
            base,
            fields,
            reason: String::new(),
            retry: None,
            pending: false,
            error: None,
            issues: Issues::none(),
            conflicted: false,
            unknown: false,
            adopted_from: None,
        }
    }
    /// Whether the member has written anything here: a field changed from the
    /// decision's wording, or a reason.
    pub(crate) fn holds_input(&self) -> bool {
        self.changed() || !self.reason.is_empty()
    }
    pub(crate) fn changed(&self) -> bool {
        !field_changes(&self.base.snapshot, &self.fields).is_empty()
    }
    pub(crate) fn request(&self, topic_id: Uuid) -> AgreementCommandWire {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.base.topic_version,
            wording_version: self.base.wording_version,
            wording: self.fields.wording.clone(),
            conditions: self.fields.conditions.clone(),
            uncertainty: self.fields.uncertainty.clone(),
            reason: self.reason.clone(),
            premises: self.base.premises.clone(),
        };
        self.retry
            .as_ref()
            .filter(|r| r.action == action)
            .cloned()
            .unwrap_or_else(|| AgreementCommandWire {
                command_id: Uuid::now_v7(),
                topic_id,
                action,
            })
    }

    /// Every problem the input alone decides, in field order.
    pub(crate) fn validate(&self) -> Issues<RefineField> {
        refinement_issues(self)
    }

    /// Applies an edit: the edited field's problem goes, and a count that was
    /// shown follows (as every form's edit does).
    pub(crate) fn edit(&mut self, edit: RefineEdit) {
        let field = match edit {
            RefineEdit::Wording(text) => {
                self.fields.wording = text;
                RefineField::Wording
            }
            RefineEdit::Conditions(text) => {
                self.fields.conditions = text;
                RefineField::Conditions
            }
            RefineEdit::Uncertainty(text) => {
                self.fields.uncertainty = text;
                RefineField::Uncertainty
            }
            RefineEdit::Reason(text) => {
                self.reason = text;
                RefineField::Reason
            }
        };
        self.issues.clear(field);
        if matches!(&self.error, Some(note) if matches!(note.message, Msg::FormInvalid(_))) {
            self.error = (!self.issues.is_empty()).then(|| RefinementNote {
                message: Msg::FormInvalid(self.issues.len()),
                warning: false,
            });
        }
    }

    /// What a submit asks the editor to do: nothing yet (a request is in
    /// flight or its outcome unknown: only the recovery button sends), the
    /// field to focus (nothing changed, or problems found, which are kept),
    /// or to send.
    pub(crate) fn submit(&mut self) -> RefinementSubmit {
        if self.pending || self.unknown {
            return RefinementSubmit::Busy;
        }
        if !self.changed() {
            self.issues = Issues::none();
            self.error = Some(RefinementNote {
                message: Msg::RefinementNothing {
                    version: self.base.wording_version,
                },
                warning: true,
            });
            return RefinementSubmit::Invalid(RefineField::Wording);
        }
        let found = self.validate();
        if let Some(first) = found.first() {
            let field = first.field;
            self.error = Some(RefinementNote {
                message: Msg::FormInvalid(found.len()),
                warning: false,
            });
            self.issues = found;
            return RefinementSubmit::Invalid(field);
        }
        self.issues = Issues::none();
        self.error = None;
        RefinementSubmit::Send
    }
}

/// What a submit of the editor comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefinementSubmit {
    Busy,
    Invalid(RefineField),
    Send,
}

/// The wording and the reason are required, as the service says it.
pub(crate) fn refinement_issues(state: &Refinement) -> Issues<RefineField> {
    let mut issues = Vec::new();
    if state.fields.wording.trim().is_empty() {
        issues.push(Issue {
            field: RefineField::Wording,
            message: Msg::WordingRequired,
        });
    }
    if state.reason.trim().is_empty() {
        issues.push(Issue {
            field: RefineField::Reason,
            message: Msg::RevisionReasonRequired,
        });
    }
    Issues::new(issues)
}

/// How a failed submission of the editor is told, and whether it was a
/// conflict (the next explicit read again compares it with the new wording).
pub(crate) fn refinement_failure(error: &ServerFnError) -> (Msg, bool) {
    match failure(error) {
        Failure::Unknown => (Msg::RefinementUnknown, false),
        Failure::Conflict => (Msg::RefinementConflict, true),
        Failure::Rejected(refusal) if refusal.is(ideapot_wire::MessageCodeWire::NotFound) => {
            (Msg::TopicUnavailableLine, false)
        }
        Failure::Rejected(refusal) => (Msg::RefinementRejected(refusal), false),
    }
}

#[component]
fn FieldChanges(
    base: WordingSnapshot,
    snapshot: WordingSnapshot,
    changes: Vec<ChangedField>,
    before: Msg,
    after: Msg,
) -> Element {
    let t = use_text();
    let before = t.get(before).into_owned();
    let after = t.get(after).into_owned();
    rsx! {
        for field in changes {
            li { "data-field": field.name(),
                p { "{t.get(field.changed())}" }
                p { "data-side": "before", class: "alignment-record__text",
                    {t.get(Msg::BeforeLine { label: before.clone(), value: field.value(&base, t) }).into_owned()}
                }
                p { "data-side": "after", class: "alignment-record__text",
                    {t.get(Msg::AfterLine { label: after.clone(), value: field.value(&snapshot, t) }).into_owned()}
                }
            }
        }
    }
}
fn premise_text(premises: &[DecisionPremiseWire], t: Text) -> String {
    if premises.is_empty() {
        t.get(Msg::NoneLinked).into_owned()
    } else {
        premises
            .iter()
            .map(|p| format!("“{}”", p.claim))
            .collect::<Vec<_>>()
            .join("; ")
    }
}
#[component]
pub(crate) fn WordingChangeSection(data: TopicAgreementWire) -> Element {
    let t = use_text();
    let Some(current) = &data.decision else {
        return rsx! {};
    };
    let Some(previous) = current.earlier_versions.first() else {
        return rsx! {};
    };
    let p = previous.wording_version;
    let n = current.wording_version;
    let base = WordingSnapshot {
        wording: previous.wording.clone(),
        conditions: previous.conditions.clone(),
        uncertainty: previous.uncertainty.clone(),
    };
    let snapshot = WordingSnapshot {
        wording: current.wording.clone(),
        conditions: current.conditions.clone(),
        uncertainty: current.uncertainty.clone(),
    };
    let changes: Vec<_> = [
        ChangedField::Wording,
        ChangedField::Conditions,
        ChangedField::Uncertainty,
    ]
    .into_iter()
    .filter(|field| match field {
        ChangedField::Wording => base.wording != snapshot.wording,
        ChangedField::Conditions => base.conditions != snapshot.conditions,
        ChangedField::Uncertainty => base.uncertainty != snapshot.uncertainty,
    })
    .collect();
    let pending = pending_statements(&data);
    let premise_change = premises_changed(&previous.premises, &current.premises);
    let no_changes = changes.is_empty() && !premise_change;
    let status = if pending.is_empty() {
        t.get(Msg::ReviewDone { version: n }).into_owned()
    } else {
        t.get(Msg::ReviewNeeded {
            version: n,
            previous: p,
        })
        .into_owned()
    };
    let not_yet = t.get(Msg::NotYetStated { version: n }).into_owned();
    let none_same = t.get(Msg::ChangeNone { previous: p }).into_owned();
    let before_premises = t
        .get(Msg::BeforeLine {
            label: t.get(Msg::VersionShort { version: p }).into_owned(),
            value: premise_text(&previous.premises, t),
        })
        .into_owned();
    let after_premises = t
        .get(Msg::AfterLine {
            label: t.get(Msg::VersionShort { version: n }).into_owned(),
            value: premise_text(&current.premises, t),
        })
        .into_owned();
    rsx! {
        section { id: "wording-change", "aria-labelledby": "wording-change-heading",
            h4 { id: "wording-change-heading", {t.get(Msg::ChangesFrom { previous: p }).into_owned()} }
            p { id: "wording-review-status", "{status}" }
            if !pending.is_empty() {
                p { "{not_yet}" }
                ul { id: "wording-review-pending",
                    for handle in pending {
                        li { "{handle}" }
                    }
                }
            }
            if no_changes {
                p { id: "wording-change-none", "{none_same}" }
            } else {
                ul { id: "wording-changes",
                    FieldChanges {
                        base,
                        snapshot,
                        changes,
                        before: Msg::VersionShort { version: p },
                        after: Msg::VersionShort { version: n },
                    }
                    if premise_change {
                        li { "data-field": "premises",
                            p { "{t.get(Msg::PremisesChanged)}" }
                            p { "data-side": "before", "{before_premises}" }
                            p { "data-side": "after", "{after_premises}" }
                        }
                    }
                }
            }
        }
    }
}

/// The editor of a wording refinement. It draws the frame's state and changes
/// it; what it sends is the panel's (`onsubmit` and the recovery button),
/// and the problems of a submission are shown at once with the first one
/// taking the focus.
#[component]
pub(crate) fn RefinementEditor(
    mut refinement: Signal<Option<Refinement>>,
    #[props(default)] source_status: Option<ideapot_wire::ProposalStatusWire>,
    onsubmit: EventHandler<()>,
    ondiscard: EventHandler<()>,
) -> Element {
    let t = use_text();
    let Some(state) = refinement() else {
        return rsx! {};
    };
    if source_status == Some(ideapot_wire::ProposalStatusWire::Revoked) {
        return rsx! {
            section {
                id: "wording-refinement",
                "data-component": "wording-refinement",
                "aria-labelledby": "wording-refinement-heading",
                tabindex: "-1",
                class: "stack",
                onmounted: move |event| {
                    if crate::workbench::focus_was_lost() {
                        spawn(async move { let _ = event.set_focus(true).await; });
                    }
                },
                h3 { id: "wording-refinement-heading", class: "type-label", "{t.get(Msg::RefineHeading)}" }
                FeedbackMessage {
                    id: "wording-refinement-error",
                    tone: Tone::Warning,
                    text: t.get(if state.pending { Msg::FormSubmitting } else if state.unknown { Msg::RefinementUnknown } else { Msg::WordingGuardStale }).into_owned(),
                }
                if state.unknown && !state.pending {
                    ActionControl {
                        id: "wording-refinement-recovery",
                        label: t.get(Msg::RefineRecover).into_owned(),
                        kind: ActionKind::Secondary,
                        busy: false,
                        onclick: move |_| onsubmit.call(()),
                    }
                } else if !state.pending {
                    ActionControl {
                        id: "wording-refinement-discard",
                        label: t.get(Msg::RefineDiscard).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| ondiscard.call(()),
                    }
                }
            }
        };
    }
    let stale_source = source_status == Some(ideapot_wire::ProposalStatusWire::Stale);
    let w = state.base.wording_version;
    let topic = state.base.topic_version;
    let changes = field_changes(&state.base.snapshot, &state.fields);
    let changed_names = changes
        .iter()
        .map(|field| t.get(field.word()).into_owned())
        .collect::<Vec<_>>()
        .join(", ");
    let error = |field: RefineField| {
        state
            .issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let locked = state.pending || state.unknown;
    let note = state.error.clone();
    let source = state.adopted_from;
    let refined = Msg::RefinedLabel;
    rsx! {
        section {
            id: "wording-refinement",
            "data-component": "wording-refinement",
            "aria-labelledby": "wording-refinement-heading",
            tabindex: "-1",
            class: "stack",
            onmounted: move |event| {
                spawn(async move {
                    let _ = event.set_focus(true).await;
                });
            },
            h3 { id: "wording-refinement-heading", class: "type-label", "{t.get(Msg::RefineHeading)}" }
            if let Some(number) = source {
                p { id: "wording-refinement-ai-source", {t.get(Msg::RefineAiSource { number }).into_owned()} }
            }
            p { id: "wording-refinement-base", {t.get(Msg::RefineBase { wording_version: w, topic_version: topic }).into_owned()} }
            p { id: "wording-refinement-state",
                if changes.is_empty() {
                    {t.get(Msg::RefineNoChanges { version: w }).into_owned()}
                } else {
                    {t.get(Msg::RefineChanged { version: w, names: changed_names.clone() }).into_owned()}
                }
            }
            if !changes.is_empty() {
                ul { id: "wording-refinement-changes",
                    FieldChanges {
                        base: state.base.snapshot.clone(),
                        snapshot: state.fields.snapshot(),
                        changes,
                        before: Msg::VersionShort { version: w },
                        after: refined,
                    }
                }
            }
            if stale_source && !locked {
                FeedbackMessage {
                    id: "wording-refinement-error",
                    tone: Tone::Warning,
                    text: t.get(Msg::WordingGuardStale).into_owned(),
                }
            } else if let Some(note) = note {
                FeedbackMessage {
                    id: "wording-refinement-error",
                    tone: if note.warning { Tone::Warning } else { Tone::Error },
                    text: t.get(note.message.clone()).into_owned(),
                }
            }
            form {
                "aria-label": "{t.get(Msg::RefineFormName)}",
                novalidate: true,
                onsubmit: move |event| {
                    event.prevent_default();
                    let mut sent = false;
                    let mut focus = None;
                    if let Some(current) = refinement.write().as_mut() {
                        match current.submit() {
                            RefinementSubmit::Busy => {}
                            RefinementSubmit::Invalid(field) => focus = Some(field),
                            RefinementSubmit::Send => sent = true,
                        }
                    }
                    if let Some(field) = focus {
                        crate::section_scroll::focus_field_when_drawn(&field.control_id());
                    }
                    if sent {
                        onsubmit.call(());
                    }
                },
                fieldset { class: "form-fields", disabled: locked,
                    InputControl {
                        id: RefineField::Wording.control_id(),
                        label: t.get(Msg::RefineWordingLabel).into_owned(),
                        multiline: true,
                        value: Some(state.fields.wording.clone()),
                        error: error(RefineField::Wording),
                        oninput: move |event: FormEvent| {
                            if let Some(current) = refinement.write().as_mut() {
                                current.edit(RefineEdit::Wording(event.value()));
                            }
                        },
                    }
                    InputControl {
                        id: RefineField::Conditions.control_id(),
                        label: t.get(Msg::RefineConditionsLabel).into_owned(),
                        multiline: true,
                        value: Some(state.fields.conditions.clone()),
                        error: error(RefineField::Conditions),
                        oninput: move |event: FormEvent| {
                            if let Some(current) = refinement.write().as_mut() {
                                current.edit(RefineEdit::Conditions(event.value()));
                            }
                        },
                    }
                    InputControl {
                        id: RefineField::Uncertainty.control_id(),
                        label: t.get(Msg::RefineUncertaintyLabel).into_owned(),
                        multiline: true,
                        value: Some(state.fields.uncertainty.clone()),
                        error: error(RefineField::Uncertainty),
                        oninput: move |event: FormEvent| {
                            if let Some(current) = refinement.write().as_mut() {
                                current.edit(RefineEdit::Uncertainty(event.value()));
                            }
                        },
                    }
                    InputControl {
                        id: RefineField::Reason.control_id(),
                        label: t.get(Msg::RefineReasonLabel).into_owned(),
                        multiline: true,
                        value: Some(state.reason.clone()),
                        error: error(RefineField::Reason),
                        oninput: move |event: FormEvent| {
                            if let Some(current) = refinement.write().as_mut() {
                                current.edit(RefineEdit::Reason(event.value()));
                            }
                        },
                    }
                    div { class: "action-row",
                        ActionControl {
                            id: "wording-refinement-submit",
                            label: t.get(Msg::RefineSubmit).into_owned(),
                            kind: ActionKind::Primary,
                            submit: true,
                            blocked: stale_source,
                            described_by: stale_source.then(|| "wording-refinement-error".to_owned()),
                            busy: state.pending,
                            busy_label: t.get(Msg::FormSubmitting).into_owned(),
                        }
                        ActionControl {
                            id: "wording-refinement-discard",
                            label: t.get(Msg::RefineDiscard).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| ondiscard.call(()),
                        }
                    }
                }
            }
            if state.unknown {
                ActionControl {
                    id: "wording-refinement-recovery",
                    label: t.get(Msg::RefineRecover).into_owned(),
                    kind: ActionKind::Secondary,
                    busy: state.pending,
                    onclick: move |_| onsubmit.call(()),
                }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use ideapot_wire::UiLocale;

    fn base() -> WordingSnapshot {
        WordingSnapshot {
            wording: "Pilot".into(),
            conditions: None,
            uncertainty: None,
        }
    }
    fn fields(wording: &str) -> RefinementFields {
        RefinementFields {
            wording: wording.into(),
            conditions: String::new(),
            uncertainty: String::new(),
        }
    }
    fn premise(id: u128, claim: &str) -> DecisionPremiseWire {
        DecisionPremiseWire {
            claim_id: Uuid::from_u128(id),
            claim: claim.into(),
            state: "Fact".into(),
            condition: None,
        }
    }
    fn data() -> TopicAgreementWire {
        TopicAgreementWire {
            schema_version: 1,
            topic_id: Uuid::from_u128(101),
            topic_version: 7,
            read_at_micros: 0,
            viewer_related: true,
            decision: Some(DecisionWordingWire {
                wording_version: 2,
                topic_version: 7,
                wording: "Pilot!".into(),
                conditions: None,
                uncertainty: None,
                recorded_by: "owner".into(),
                recorded_at_micros: 0,
                revision_reason: Some("Fix".into()),
                earlier_versions: vec![EarlierDecisionWordingWire {
                    wording_version: 1,
                    topic_version: 7,
                    wording: "Pilot".into(),
                    conditions: None,
                    uncertainty: None,
                    recorded_by: "owner".into(),
                    recorded_at_micros: 0,
                    revision_reason: None,
                    premises: vec![],
                }],
                premises: vec![],
                premise_review: None,
                premise_chain_truncated: false,
            }),
            related_members: ["owner", "observer", "third"]
                .into_iter()
                .map(|handle| RelatedDecisionMemberWire {
                    handle: handle.into(),
                    is_viewer: handle == "owner",
                    participation_reason: "Related".into(),
                    understanding: DecisionUnderstandingWire::NoneYet,
                    statement: None,
                })
                .collect(),
            consensus: ConsensusWire {
                outcome: "NotConsensus".into(),
                block_reason: Some("AgreementMissing".into()),
                related: 3,
                agree: 0,
                dissent: 0,
                hold: 0,
                not_stated: 3,
            },
            history: vec![],
            context_change: None,
            official: None,
            premise_candidates: vec![],
            reconsideration: None,
        }
    }
    fn render(data: TopicAgreementWire) -> String {
        let mut dom =
            VirtualDom::new_with_props(WordingChangeSection, WordingChangeSectionProps { data });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }
    #[test]
    fn comparisons_use_exact_stored_bytes_and_optional_empty_semantics() {
        assert!(field_changes(&base(), &fields("Pilot")).is_empty());
        for changed in ["Pilots", "Pilot ", " Pilot", "pilot", "Pilot."] {
            assert_eq!(
                field_changes(&base(), &fields(changed)),
                [ChangedField::Wording]
            );
        }
        for (before, after) in [("é", "e\u{301}"), ("a\r\nb", "a\nb")] {
            assert_eq!(
                field_changes(
                    &WordingSnapshot {
                        wording: before.into(),
                        ..base()
                    },
                    &fields(after)
                ),
                [ChangedField::Wording]
            );
        }
        for empty in ["", "  ", "\n\t"] {
            let mut draft = fields("Pilot");
            draft.conditions = empty.into();
            draft.uncertainty = empty.into();
            assert!(field_changes(&base(), &draft).is_empty());
        }
        let base = WordingSnapshot {
            conditions: Some("x".into()),
            uncertainty: Some("y".into()),
            ..base()
        };
        let mut draft = fields("Pilot!");
        draft.conditions = "  x".into();
        assert_eq!(
            field_changes(&base, &draft),
            [
                ChangedField::Wording,
                ChangedField::Conditions,
                ChangedField::Uncertainty
            ]
        );
        assert_eq!(
            field_changes(&base, &fields("Pilot")),
            [ChangedField::Conditions, ChangedField::Uncertainty]
        );
    }
    #[test]
    fn premises_compare_identifiers_in_order_not_claim_display() {
        let a = premise(1, "A");
        let b = premise(2, "B");
        assert!(!premises_changed(
            &[a.clone(), b.clone()],
            &[a.clone(), b.clone()]
        ));
        assert!(premises_changed(&[a.clone(), b.clone()], &[b, a.clone()]));
        assert!(premises_changed(&[], &[a]));
    }
    #[test]
    fn pending_counts_only_statements_at_the_current_topic_version() {
        let mut data = data();
        let statement = |topic_version| DecisionStatementWire {
            position: "Dissent".into(),
            wording_version: 2,
            topic_version,
            reason: None,
            recorded_at_micros: 0,
        };
        // A statement at an earlier topic version (v6 < v7) is still pending.
        data.related_members[1].statement = Some(statement(6));
        assert_eq!(pending_statements(&data), ["owner", "observer", "third"]);
        // Counter-case: the same member at the current topic version has stated.
        data.related_members[1].statement = Some(statement(7));
        assert_eq!(pending_statements(&data), ["owner", "third"]);
        data.related_members.remove(0);
        assert_eq!(pending_statements(&data), ["third"]);
    }
    fn english(msg: Msg) -> String {
        Text::new(UiLocale::En).get(msg).into_owned()
    }

    #[test]
    fn failure_classification_preserves_unknown_and_conflict() {
        use ideapot_wire::MessageCodeWire as C;
        let (text, conflict) = refinement_failure(&crate::test_support::coded(C::ContextChanged));
        assert!(conflict);
        assert!(english(text).contains("Your refinement is kept. Reload"));
        let (text, conflict) = refinement_failure(&crate::test_support::coded(C::NotFound));
        assert_eq!(
            (english(text), conflict),
            ("Topic unavailable".into(), false)
        );
        let (text, conflict) =
            refinement_failure(&crate::test_support::coded(C::RelatedMembersOnly));
        assert_eq!(
            (english(text), conflict),
            (
                "Not submitted: Only related members can propose wording or state on this decision. Your refinement is kept.".into(),
                false
            )
        );
        let (text, conflict) = refinement_failure(&crate::test_support::coded(C::Unavailable));
        assert_eq!((text, conflict), (Msg::RefinementUnknown, false));
        let (text, conflict) =
            refinement_failure(&ServerFnError::StreamError("lost response".into()));
        assert_eq!((text, conflict), (Msg::RefinementUnknown, false));
    }

    fn started() -> Refinement {
        let value = data();
        Refinement::start(RefinementBase::from_decision(
            value.topic_version,
            value.decision.as_ref().unwrap(),
        ))
    }

    #[test]
    fn refinement_validation_reports_wording_and_reason_together() {
        let mut state = started();
        state.fields.wording = "  ".into();
        // No reason either: both, in screen order, whatever order they ran in.
        let issues = state.validate();
        assert_eq!(issues.len(), 2);
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(RefineField::Wording)
        );
        assert_eq!(
            issues.message_of(RefineField::Wording),
            Some(&Msg::WordingRequired)
        );
        assert_eq!(
            issues.message_of(RefineField::Reason),
            Some(&Msg::RevisionReasonRequired)
        );
        // The submit shows both at once, counts them and names the first.
        assert_eq!(
            state.submit(),
            RefinementSubmit::Invalid(RefineField::Wording)
        );
        assert_eq!(state.issues.len(), 2);
        assert_eq!(
            state.error,
            Some(RefinementNote {
                message: Msg::FormInvalid(2),
                warning: false
            })
        );
        // Positive control: a corrected wording leaves only the reason.
        state.edit(RefineEdit::Wording("Pilot, revised".into()));
        assert_eq!(state.issues.len(), 1);
        assert_eq!(
            state.issues.first().map(|issue| issue.field),
            Some(RefineField::Reason)
        );
        assert_eq!(
            state.error.as_ref().map(|note| &note.message),
            Some(&Msg::FormInvalid(1)),
            "the count that was shown follows"
        );
        state.edit(RefineEdit::Reason("Because".into()));
        assert!(state.issues.is_empty());
        assert_eq!(state.error, None);
        assert_eq!(state.submit(), RefinementSubmit::Send);
    }

    #[test]
    fn nothing_to_submit_is_a_warning_on_the_wording_and_a_busy_editor_sends_nothing() {
        let mut state = started();
        state.edit(RefineEdit::Reason("Because".into()));
        assert_eq!(
            state.submit(),
            RefinementSubmit::Invalid(RefineField::Wording)
        );
        let note = state.error.clone().unwrap();
        assert!(note.warning);
        assert_eq!(
            english(note.message),
            "Nothing to submit: the refinement matches decision wording v2. Officialize the preview as it is, or change the wording, conditions or uncertainty."
        );
        assert!(state.issues.is_empty());
        // In flight or unknown: only the recovery sends.
        for (pending, unknown) in [(true, false), (false, true)] {
            let mut busy = started();
            busy.fields.wording = "Changed".into();
            busy.reason = "Because".into();
            busy.pending = pending;
            busy.unknown = unknown;
            assert_eq!(busy.submit(), RefinementSubmit::Busy);
        }
    }

    #[test]
    fn change_section_is_absent_until_a_revision_and_then_shows_exact_blocks() {
        let mut value = data();
        value.decision.as_mut().unwrap().earlier_versions.clear();
        assert!(!render(value).contains("wording-change"));
        let mut revised = data();
        revised.related_members.truncate(2);
        let html = render(revised);
        assert_eq!(html.matches("data-field=\"wording\"").count(), 1);
        assert!(html.contains("Before (v1): Pilot"));
        assert!(html.contains("After (v2): Pilot!"));
        assert!(html.contains("Review needed: decision wording v2 replaces v1."));
        assert!(html.find(">owner<").unwrap() < html.find(">observer<").unwrap());
        assert_eq!(html.matches("<li").count(), 3); // Two pending members and one changed field.
        assert!(!html.contains("<article"));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains(&Uuid::from_u128(101).to_string()));
    }
    #[test]
    fn condition_removal_premise_only_identical_and_review_completion_render() {
        let mut value = data();
        let decision = value.decision.as_mut().unwrap();
        decision.wording = "Pilot".into();
        decision.earlier_versions[0].conditions = Some("Limit".into());
        let html = render(value.clone());
        assert!(html.contains("Conditions changed"));
        assert!(html.contains("After (v2): None stated"));
        let decision = value.decision.as_mut().unwrap();
        decision.earlier_versions[0].conditions = None;
        decision.premises = vec![premise(44, "Evidence")];
        let html = render(value.clone());
        assert!(html.contains("Premises changed"));
        assert!(html.contains("Before (v1): None linked"));
        assert!(html.contains("“Evidence”"));
        assert!(!html.contains(&Uuid::from_u128(44).to_string()));
        value.decision.as_mut().unwrap().premises.clear();
        for member in &mut value.related_members {
            member.statement = Some(DecisionStatementWire {
                position: "Hold".into(),
                wording_version: 2,
                topic_version: 6,
                reason: None,
                recorded_at_micros: 0,
            });
        }
        // Every member stated, but at an earlier topic version (v6 < v7):
        // the review is not done and all of them are pending, as the tally says.
        let html = render(value.clone());
        assert!(html.contains("wording-change-none"));
        assert!(html.contains("Review needed: decision wording v2 replaces v1."));
        assert!(!html.contains("Every related member has stated"));
        let pending = &html[html.find("id=\"wording-review-pending\"").unwrap()..];
        let pending = &pending[..pending.find("</ul>").unwrap()];
        assert_eq!(pending.matches("<li").count(), 3, "{pending}");
        for handle in ["owner", "observer", "third"] {
            assert!(pending.contains(&format!(">{handle}</li>")), "{pending}");
        }
        // The same statements at the current topic version complete the review.
        for member in &mut value.related_members {
            member.statement.as_mut().unwrap().topic_version = 7;
        }
        let html = render(value);
        assert!(html.contains("wording-change-none"));
        assert!(html.contains("Every related member has stated on decision wording v2."));
        assert!(!html.contains("wording-review-pending"));
    }
    #[component]
    fn EditorHarness(state: Refinement) -> Element {
        let refinement = use_signal(|| Some(state));
        rsx! { RefinementEditor { refinement, onsubmit: move |_| {}, ondiscard: move |_| {} } }
    }
    #[component]
    fn RevokedHarness(state: Refinement) -> Element {
        let refinement = use_signal(|| Some(state));
        rsx! {
            RefinementEditor {
                refinement,
                source_status: Some(ideapot_wire::ProposalStatusWire::Revoked),
                onsubmit: move |_| {},
                ondiscard: move |_| {},
            }
        }
    }
    fn render_editor(state: Refinement) -> String {
        let mut dom = VirtualDom::new_with_props(EditorHarness, EditorHarnessProps { state });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }
    #[test]
    fn adoption_opens_shared_editor_with_blank_reason_and_preserves_premises_and_retry() {
        let mut value = data();
        value.decision.as_mut().unwrap().premises = vec![premise(44, "Evidence")];
        let base = RefinementBase::from_decision(7, value.decision.as_ref().unwrap());
        let mut state = Refinement::adopt(base, fields("AI proposal"));
        assert!(state.reason.is_empty());
        state.reason = "Human reason".into();
        let first = state.request(value.topic_id);
        assert!(
            matches!(&first.action, AgreementActionWire::ReviseDecision { premises, .. } if premises == &[Uuid::from_u128(44)])
        );
        state.retry = Some(first.clone());
        assert_eq!(state.request(value.topic_id), first);
        state.fields.wording.push('!');
        assert_ne!(state.request(value.topic_id).command_id, first.command_id);
        let html = render_editor(state.clone());
        assert!(html.contains("wording-refinement-changes"));
        assert!(html.contains("AI proposal!"));
        assert!(!html.contains("<article"));
        assert!(html.contains("Changed from decision wording v2: wording."));
        assert!(html.contains("After (refined): AI proposal!"));
        assert!(html.contains("Refining decision wording v2 at Topic v7."));
        assert_eq!(html.matches("<textarea").count(), 4);
        assert_eq!(html.matches("<button").count(), 2);
        for label in [
            "Refined wording",
            "Refined conditions (optional)",
            "Refined uncertainty (optional)",
            "Reason for the new wording version",
        ] {
            assert!(html.contains(label));
        }
        state.error = Some(RefinementNote {
            message: Msg::RefinementUnknown,
            warning: false,
        });
        state.unknown = true;
        state.pending = true;
        let html = render_editor(state);
        assert!(html.contains("wording-refinement-recovery"));
        assert!(html.contains("disabled"));
        assert!(html.contains("Submitting…"));
        assert!(html.contains("role=\"alert\""));
        let unchanged = Refinement::start(RefinementBase::from_decision(
            7,
            value.decision.as_ref().unwrap(),
        ));
        let html = render_editor(unchanged);
        assert!(html.contains("No changes from decision wording v2."));
        assert!(!html.contains("wording-refinement-changes"));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains("role=\"status\""));
    }

    #[test]
    fn ai_source_line_appears_only_for_an_adopted_suggestion_and_changes_nothing_else() {
        let value = data();
        let base = RefinementBase::from_decision(7, value.decision.as_ref().unwrap());
        let manual = Refinement::adopt(base, fields("Suggested"));
        assert_eq!(manual.adopted_from, None);
        let plain = render_editor(manual.clone());
        assert!(!plain.contains("wording-refinement-ai-source"));
        assert!(!plain.contains("AI suggestion"));
        assert!(!plain.contains("AI generated"));
        let adopted = render_editor(Refinement {
            adopted_from: Some(3),
            ..manual
        });
        let line = "<p id=\"wording-refinement-ai-source\">Filled from AI suggestion 3 — AI generated (not agreement). Edit it and enter your own reason; you will be the author of the new wording version.</p>";
        assert_eq!(adopted.matches(line).count(), 1, "{adopted}");
        let at = adopted.find(line).unwrap();
        assert!(adopted.find("id=\"wording-refinement-heading\"").unwrap() < at);
        assert!(at < adopted.find("id=\"wording-refinement-base\"").unwrap());
        assert_eq!(adopted.replace(line, ""), plain);
    }

    #[test]
    fn pending_and_unknown_requests_lock_the_form_but_leave_recovery_outside() {
        for (pending, unknown) in [(false, false), (true, false), (false, true), (true, true)] {
            let value = data();
            let mut state = Refinement::start(RefinementBase::from_decision(
                value.topic_version,
                value.decision.as_ref().unwrap(),
            ));
            state.pending = pending;
            state.unknown = unknown;
            let html = render_editor(state);
            assert_eq!(html.contains("form-fields\" disabled"), pending || unknown);
            assert_eq!(html.contains("wording-refinement-recovery"), unknown);
            if unknown {
                assert!(
                    html.find("</fieldset>").unwrap()
                        < html.find("wording-refinement-recovery").unwrap()
                );
                assert!(
                    html.find("</form>").unwrap()
                        < html.find("wording-refinement-recovery").unwrap()
                );
            }
        }
    }

    #[test]
    fn revoked_source_distinguishes_in_flight_from_unknown_outcome() {
        let value = data();
        let base = RefinementBase::from_decision(7, value.decision.as_ref().unwrap());
        let render = |pending: bool, unknown: bool| {
            let mut state = Refinement::start(base.clone());
            state.pending = pending;
            state.unknown = unknown;
            let mut dom = VirtualDom::new_with_props(RevokedHarness, RevokedHarnessProps { state });
            dom.rebuild_in_place();
            dioxus_ssr::render(&dom)
        };
        let in_flight = render(true, true);
        assert!(in_flight.contains("Submitting…"));
        assert!(!in_flight.contains("wording-refinement-recovery"));
        assert!(!in_flight.contains("wording-refinement-discard"));
        let in_flight = render(true, false);
        assert!(in_flight.contains("Submitting…"));
        assert!(!in_flight.contains("wording-refinement-recovery"));
        let unknown = render(false, true);
        assert!(unknown.contains("wording-refinement-recovery"));
        assert!(!unknown.contains("Submitting…"));
    }
}
