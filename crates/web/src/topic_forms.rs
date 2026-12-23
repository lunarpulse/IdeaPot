//! The forms that change what the topic itself says (S-02): "Revise purpose",
//! "Propose invariant" and "Revise invariant", on the shared form behaviour.
//! Every problem the input alone decides is shown at once in field order with
//! the server's sentence and the first one takes the focus. A revision starts
//! from the current values until the first edit pins the version it was
//! drafted against, so a stale revision is the server's conflict, not a silent
//! overwrite.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire};

use crate::controls::InputControl;
use crate::form::{
    record_anchor, use_form, workbench_request, FormDisclosure, FormShell, FormSpec, FormStatus,
    Issue, Issues,
};
use crate::i18n::{use_text, Msg};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;
use crate::workbench::server_field_name;

// ── Revise purpose ────────────────────────────────────────────────────────

/// The fields of the form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PurposeField {
    Purpose,
    Reason,
}

impl PurposeField {
    fn slug(self) -> &'static str {
        match self {
            PurposeField::Purpose => "purpose",
            PurposeField::Reason => "reason",
        }
    }

    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::PURPOSE => Some(PurposeField::Purpose),
            crate::machine_text::CHANGE_REASON => Some(PurposeField::Reason),
            _ => None,
        }
    }
}

/// The purpose being written, and the purpose version it replaces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PurposeDraft {
    pub(crate) version: u64,
    pub(crate) purpose: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PurposeEdit {
    Purpose(String),
    Reason(String),
}

pub(crate) fn purpose_validate(draft: &PurposeDraft) -> Issues<PurposeField> {
    let mut issues = Vec::new();
    if draft.purpose.trim().is_empty() {
        issues.push(Issue {
            field: PurposeField::Purpose,
            message: Msg::PurposeRequired,
        });
    }
    if draft.reason.trim().is_empty() {
        issues.push(Issue {
            field: PurposeField::Reason,
            message: Msg::ChangeReasonRequired,
        });
    }
    Issues::new(issues)
}

pub(crate) fn purpose_action(draft: &PurposeDraft) -> WorkbenchActionWire {
    WorkbenchActionWire::RevisePurpose {
        purpose_version: draft.version,
        purpose: draft.purpose.clone(),
        reason: draft.reason.clone(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PurposeSpec;

impl FormSpec for PurposeSpec {
    type Draft = PurposeDraft;
    type Field = PurposeField;
    type Edit = PurposeEdit;
    type Ctx = Rc<TopicWorkbenchWire>;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(data: &Rc<TopicWorkbenchWire>) -> PurposeDraft {
        PurposeDraft {
            version: data.purpose_version,
            purpose: data.purpose.clone(),
            reason: String::new(),
        }
    }

    fn apply(draft: &mut PurposeDraft, edit: PurposeEdit) -> PurposeField {
        match edit {
            PurposeEdit::Purpose(text) => {
                draft.purpose = text;
                PurposeField::Purpose
            }
            PurposeEdit::Reason(text) => {
                draft.reason = text;
                PurposeField::Reason
            }
        }
    }

    fn validate(draft: &PurposeDraft) -> Issues<PurposeField> {
        purpose_validate(draft)
    }

    fn revalidates(_: PurposeField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &PurposeDraft) -> WorkbenchCommandWire {
        workbench_request(topic_id, purpose_action(draft))
    }

    fn field_id(field: PurposeField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<PurposeField> {
        server_field_name(refusal, |name| {
            PurposeField::from_server_name(name).is_some()
        })
        .and_then(PurposeField::from_server_name)
    }
}

/// The form as drawn: the purpose, starting from the current one, and why it
/// changes.
#[component]
pub(crate) fn PurposeFormView(
    base: String,
    draft: PurposeDraft,
    issues: Issues<PurposeField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<PurposeEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: PurposeField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::RevisePurposeFormName).into_owned(),
            submit: t.get(Msg::RevisePurposeSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::ContributionAudienceNote)}" }
            InputControl {
                id: PurposeSpec::field_id(PurposeField::Purpose, &base),
                label: t.get(Msg::PurposeLabel).into_owned(),
                multiline: true,
                value: Some(draft.purpose.clone()),
                error: error(PurposeField::Purpose),
                oninput: move |event: FormEvent| onedit.call(PurposeEdit::Purpose(event.value())),
            }
            InputControl {
                id: PurposeSpec::field_id(PurposeField::Reason, &base),
                label: t.get(Msg::ChangeReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: error(PurposeField::Reason),
                oninput: move |event: FormEvent| onedit.call(PurposeEdit::Reason(event.value())),
            }
        }
    }
}

/// The "Revise the purpose" form on the frame's state.
#[component]
pub(crate) fn PurposeForm(data: Rc<TopicWorkbenchWire>, reload_generation: u64) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "revise-purpose".to_owned();
    let form = use_form(
        frame.workbench_forms.purpose,
        Uuid::nil(),
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&data);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_data, submit_data) = (data.clone(), data.clone());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RevisePurposeOpen,
            outcome: Msg::OutcomePurposeRevised,
            offered: true,
            on_demand,
            data: data.clone(),
            PurposeFormView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_data, edit),
                onsubmit: move |_| submitting.submit(&submit_data),
            }
        }
    }
}

// ── Revise profile ────────────────────────────────────────────────────────

/// The fields of the profile form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ProfileField {
    Requirements,
    Constraints,
    DesiredOutputs,
    ProductOwner,
    Reason,
}

impl ProfileField {
    fn slug(self) -> &'static str {
        match self {
            ProfileField::Requirements => "requirements",
            ProfileField::Constraints => "constraints",
            ProfileField::DesiredOutputs => "desired-outputs",
            ProfileField::ProductOwner => "product-owner",
            ProfileField::Reason => "reason",
        }
    }
}

/// What is being written and the profile version it replaces (0 before the
/// first revision). The owner is named as the screen shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProfileDraft {
    pub(crate) version: u64,
    pub(crate) requirements: String,
    pub(crate) constraints: String,
    pub(crate) desired_outputs: String,
    pub(crate) product_owner: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProfileEdit {
    Requirements(String),
    Constraints(String),
    DesiredOutputs(String),
    ProductOwner(String),
    Reason(String),
}

pub(crate) fn profile_validate(draft: &ProfileDraft) -> Issues<ProfileField> {
    let mut issues = Vec::new();
    if draft.product_owner.trim().is_empty() {
        issues.push(Issue {
            field: ProfileField::ProductOwner,
            message: Msg::ProfileOwnerRequired,
        });
    }
    if draft.reason.trim().is_empty() {
        issues.push(Issue {
            field: ProfileField::Reason,
            message: Msg::ChangeReasonRequired,
        });
    }
    Issues::new(issues)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProfileSpec;

impl FormSpec for ProfileSpec {
    type Draft = ProfileDraft;
    type Field = ProfileField;
    type Edit = ProfileEdit;
    type Ctx = Rc<TopicWorkbenchWire>;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(data: &Rc<TopicWorkbenchWire>) -> ProfileDraft {
        ProfileDraft {
            version: data.profile.version,
            requirements: data.profile.requirements.clone(),
            constraints: data.profile.constraints.clone(),
            desired_outputs: data.profile.desired_outputs.clone(),
            product_owner: data.profile.product_owner.clone(),
            reason: String::new(),
        }
    }

    fn apply(draft: &mut ProfileDraft, edit: ProfileEdit) -> ProfileField {
        match edit {
            ProfileEdit::Requirements(text) => {
                draft.requirements = text;
                ProfileField::Requirements
            }
            ProfileEdit::Constraints(text) => {
                draft.constraints = text;
                ProfileField::Constraints
            }
            ProfileEdit::DesiredOutputs(text) => {
                draft.desired_outputs = text;
                ProfileField::DesiredOutputs
            }
            ProfileEdit::ProductOwner(text) => {
                draft.product_owner = text;
                ProfileField::ProductOwner
            }
            ProfileEdit::Reason(text) => {
                draft.reason = text;
                ProfileField::Reason
            }
        }
    }

    fn validate(draft: &ProfileDraft) -> Issues<ProfileField> {
        profile_validate(draft)
    }

    fn revalidates(_: ProfileField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &ProfileDraft) -> WorkbenchCommandWire {
        workbench_request(
            topic_id,
            WorkbenchActionWire::ReviseProfile {
                profile_version: draft.version,
                requirements: draft.requirements.clone(),
                constraints: draft.constraints.clone(),
                desired_outputs: draft.desired_outputs.clone(),
                product_owner: draft.product_owner.trim().to_owned(),
                reason: draft.reason.clone(),
            },
        )
    }

    fn field_id(field: ProfileField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<ProfileField> {
        use ideapot_wire::MessageCodeWire as C;
        match refusal.code() {
            Some(C::OwnerNotMember | C::OwnerChangeNotAllowed) => Some(ProfileField::ProductOwner),
            _ => server_field_name(refusal, |name| name == crate::machine_text::CHANGE_REASON)
                .map(|_| ProfileField::Reason),
        }
    }
}

/// The form as drawn: the four profile values starting from the current
/// ones, and why they change.
#[component]
pub(crate) fn ProfileFormView(
    base: String,
    draft: ProfileDraft,
    issues: Issues<ProfileField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<ProfileEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: ProfileField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ProfileFormName).into_owned(),
            submit: t.get(Msg::ProfileSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::ContributionAudienceNote)}" }
            InputControl {
                id: ProfileSpec::field_id(ProfileField::Requirements, &base),
                label: t.get(Msg::ProfileRequirementsLabel).into_owned(),
                multiline: true,
                value: Some(draft.requirements.clone()),
                error: error(ProfileField::Requirements),
                oninput: move |event: FormEvent| onedit.call(ProfileEdit::Requirements(event.value())),
            }
            InputControl {
                id: ProfileSpec::field_id(ProfileField::Constraints, &base),
                label: t.get(Msg::ProfileConstraintsLabel).into_owned(),
                multiline: true,
                value: Some(draft.constraints.clone()),
                error: error(ProfileField::Constraints),
                oninput: move |event: FormEvent| onedit.call(ProfileEdit::Constraints(event.value())),
            }
            InputControl {
                id: ProfileSpec::field_id(ProfileField::DesiredOutputs, &base),
                label: t.get(Msg::ProfileDesiredOutputsLabel).into_owned(),
                multiline: true,
                value: Some(draft.desired_outputs.clone()),
                error: error(ProfileField::DesiredOutputs),
                oninput: move |event: FormEvent| onedit.call(ProfileEdit::DesiredOutputs(event.value())),
            }
            p { class: "type-meta", "{t.get(Msg::ProfileOwnerNote)}" }
            InputControl {
                id: ProfileSpec::field_id(ProfileField::ProductOwner, &base),
                label: t.get(Msg::ProfileProductOwnerLabel).into_owned(),
                value: Some(draft.product_owner.clone()),
                error: error(ProfileField::ProductOwner),
                oninput: move |event: FormEvent| onedit.call(ProfileEdit::ProductOwner(event.value())),
            }
            InputControl {
                id: ProfileSpec::field_id(ProfileField::Reason, &base),
                label: t.get(Msg::ChangeReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: error(ProfileField::Reason),
                oninput: move |event: FormEvent| onedit.call(ProfileEdit::Reason(event.value())),
            }
        }
    }
}

/// The "Revise the profile" form on the frame's state.
#[component]
pub(crate) fn ProfileForm(data: Rc<TopicWorkbenchWire>, reload_generation: u64) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "revise-profile".to_owned();
    let form = use_form(
        frame.workbench_forms.profile,
        Uuid::nil(),
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&data);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_data, submit_data) = (data.clone(), data.clone());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ProfileOpen,
            outcome: Msg::OutcomeProfileRevised,
            offered: true,
            on_demand,
            data: data.clone(),
            ProfileFormView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_data, edit),
                onsubmit: move |_| submitting.submit(&submit_data),
            }
        }
    }
}

// ── Propose and revise an invariant ───────────────────────────────────────

/// The fields of both invariant forms; the declaration order is the screen
/// order. A proposal has no reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum InvariantField {
    Statement,
    Source,
    Applicability,
    Reason,
}

impl InvariantField {
    fn slug(self) -> &'static str {
        match self {
            InvariantField::Statement => "statement",
            InvariantField::Source => "source",
            InvariantField::Applicability => "applicability",
            InvariantField::Reason => "reason",
        }
    }

    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::STATEMENT => Some(InvariantField::Statement),
            crate::machine_text::SOURCE => Some(InvariantField::Source),
            crate::machine_text::APPLICABILITY => Some(InvariantField::Applicability),
            crate::machine_text::CHANGE_REASON => Some(InvariantField::Reason),
            _ => None,
        }
    }
}

/// What has been entered; a revision also holds the invariant and the version
/// it replaces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InvariantDraft {
    pub(crate) invariant_id: Uuid,
    pub(crate) version: u64,
    pub(crate) statement: String,
    pub(crate) source: String,
    pub(crate) applicability: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InvariantEdit {
    Statement(String),
    Source(String),
    Applicability(String),
    Reason(String),
}

fn apply_invariant_edit(draft: &mut InvariantDraft, edit: InvariantEdit) -> InvariantField {
    match edit {
        InvariantEdit::Statement(text) => {
            draft.statement = text;
            InvariantField::Statement
        }
        InvariantEdit::Source(text) => {
            draft.source = text;
            InvariantField::Source
        }
        InvariantEdit::Applicability(text) => {
            draft.applicability = text;
            InvariantField::Applicability
        }
        InvariantEdit::Reason(text) => {
            draft.reason = text;
            InvariantField::Reason
        }
    }
}

/// Every problem the input alone decides; only a revision needs a reason.
pub(crate) fn invariant_validate(draft: &InvariantDraft, revision: bool) -> Issues<InvariantField> {
    let mut issues = Vec::new();
    let mut add = |field, message| issues.push(Issue { field, message });
    if draft.statement.trim().is_empty() {
        add(InvariantField::Statement, Msg::InvariantStatementRequired);
    }
    if draft.source.trim().is_empty() {
        add(InvariantField::Source, Msg::InvariantSourceRequired);
    }
    if draft.applicability.trim().is_empty() {
        add(
            InvariantField::Applicability,
            Msg::InvariantApplicabilityRequired,
        );
    }
    if revision && draft.reason.trim().is_empty() {
        add(InvariantField::Reason, Msg::ChangeReasonRequired);
    }
    Issues::new(issues)
}

fn invariant_server_field(refusal: Rejection, revision: bool) -> Option<InvariantField> {
    server_field_name(refusal, |name| {
        InvariantField::from_server_name(name)
            .is_some_and(|field| revision || field != InvariantField::Reason)
    })
    .and_then(InvariantField::from_server_name)
}

/// The proposal of an invariant: nothing to start from, so the draft is
/// always the member's own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProposeSpec;

impl FormSpec for ProposeSpec {
    type Draft = InvariantDraft;
    type Field = InvariantField;
    type Edit = InvariantEdit;
    type Ctx = ();
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> InvariantDraft {
        InvariantDraft::default()
    }

    fn apply(draft: &mut InvariantDraft, edit: InvariantEdit) -> InvariantField {
        apply_invariant_edit(draft, edit)
    }

    fn validate(draft: &InvariantDraft) -> Issues<InvariantField> {
        invariant_validate(draft, false)
    }

    fn revalidates(_: InvariantField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &InvariantDraft) -> WorkbenchCommandWire {
        workbench_request(
            topic_id,
            WorkbenchActionWire::ProposeInvariant {
                statement: draft.statement.clone(),
                source: draft.source.clone(),
                applicability: draft.applicability.clone(),
            },
        )
    }

    fn field_id(field: InvariantField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<InvariantField> {
        invariant_server_field(refusal, false)
    }
}

/// What a revision reads: the topic's read and the invariant it revises.
#[derive(Clone)]
pub(crate) struct InvariantCtx {
    pub(crate) data: Rc<TopicWorkbenchWire>,
    pub(crate) invariant_id: Uuid,
}

/// The revision of one invariant: it starts from the current values and the
/// first edit pins the version it was drafted against.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviseInvariantSpec;

impl FormSpec for ReviseInvariantSpec {
    type Draft = InvariantDraft;
    type Field = InvariantField;
    type Edit = InvariantEdit;
    type Ctx = InvariantCtx;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &InvariantCtx) -> InvariantDraft {
        let Some(invariant) = ctx
            .data
            .invariants
            .iter()
            .find(|invariant| invariant.invariant_id == ctx.invariant_id)
        else {
            return InvariantDraft {
                invariant_id: ctx.invariant_id,
                ..InvariantDraft::default()
            };
        };
        InvariantDraft {
            invariant_id: invariant.invariant_id,
            version: invariant.version,
            statement: invariant.statement.clone(),
            source: invariant.source.clone(),
            applicability: invariant.applicability.clone(),
            reason: String::new(),
        }
    }

    fn apply(draft: &mut InvariantDraft, edit: InvariantEdit) -> InvariantField {
        apply_invariant_edit(draft, edit)
    }

    fn validate(draft: &InvariantDraft) -> Issues<InvariantField> {
        invariant_validate(draft, true)
    }

    fn revalidates(_: InvariantField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &InvariantDraft) -> WorkbenchCommandWire {
        workbench_request(
            topic_id,
            WorkbenchActionWire::ReviseInvariant {
                invariant_id: draft.invariant_id,
                version: draft.version,
                statement: draft.statement.clone(),
                source: draft.source.clone(),
                applicability: draft.applicability.clone(),
                reason: draft.reason.clone(),
            },
        )
    }

    fn field_id(field: InvariantField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<InvariantField> {
        invariant_server_field(refusal, true)
    }
}

/// The form as drawn, for a proposal (`revision = false`) or a revision.
#[component]
pub(crate) fn InvariantFormView(
    base: String,
    revision: bool,
    draft: InvariantDraft,
    issues: Issues<InvariantField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<InvariantEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: InvariantField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: InvariantField| ReviseInvariantSpec::field_id(field, &base);
    let (name, submit) = if revision {
        (Msg::ReviseInvariantFormName, Msg::ReviseInvariantSubmit)
    } else {
        (Msg::ProposeInvariantFormName, Msg::ProposeInvariantSubmit)
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(name).into_owned(),
            submit: t.get(submit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::ContributionAudienceNote)}" }
            InputControl {
                id: id(InvariantField::Statement),
                label: t.get(Msg::InvariantStatementLabel).into_owned(),
                multiline: true,
                value: Some(draft.statement.clone()),
                error: error(InvariantField::Statement),
                oninput: move |event: FormEvent| onedit.call(InvariantEdit::Statement(event.value())),
            }
            InputControl {
                id: id(InvariantField::Source),
                label: t.get(Msg::InvariantSourceLabel).into_owned(),
                value: Some(draft.source.clone()),
                error: error(InvariantField::Source),
                oninput: move |event: FormEvent| onedit.call(InvariantEdit::Source(event.value())),
            }
            InputControl {
                id: id(InvariantField::Applicability),
                label: t.get(Msg::InvariantApplicabilityLabel).into_owned(),
                value: Some(draft.applicability.clone()),
                error: error(InvariantField::Applicability),
                oninput: move |event: FormEvent| onedit.call(InvariantEdit::Applicability(event.value())),
            }
            if revision {
                InputControl {
                    id: id(InvariantField::Reason),
                    label: t.get(Msg::ChangeReasonLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.reason.clone()),
                    error: error(InvariantField::Reason),
                    oninput: move |event: FormEvent| onedit.call(InvariantEdit::Reason(event.value())),
                }
            }
        }
    }
}

/// The "Propose an invariant" form on the frame's state.
#[component]
pub(crate) fn ProposeInvariantForm(
    data: Rc<TopicWorkbenchWire>,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "propose-invariant".to_owned();
    let form = use_form(
        frame.workbench_forms.propose,
        Uuid::nil(),
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ProposeInvariantOpen,
            outcome: Msg::OutcomeInvariantProposed,
            offered: true,
            on_demand,
            data: data.clone(),
            InvariantFormView {
                base,
                revision: false,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&(), edit),
                onsubmit: move |_| submitting.submit(&()),
            }
        }
    }
}

/// The "Revise this invariant" form of one invariant on the frame's state.
#[component]
pub(crate) fn ReviseInvariantForm(
    data: Rc<TopicWorkbenchWire>,
    invariant_id: Uuid,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = record_anchor("revise-invariant", &invariant_id);
    let form = use_form(
        frame.workbench_forms.revise_invariant,
        invariant_id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = InvariantCtx {
        data: data.clone(),
        invariant_id,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ReviseInvariantOpen,
            outcome: Msg::OutcomeInvariantRevised,
            offered: true,
            on_demand,
            data: data.clone(),
            InvariantFormView {
                base,
                revision: true,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use crate::form::{FormModel, Submission};
    use ideapot_wire::workbench::InvariantWire;

    const INVARIANT: u128 = 3;

    fn purpose_read(purpose: &str, version: u64) -> Rc<TopicWorkbenchWire> {
        let mut data = fixtures::topic_data(vec![]);
        data.purpose = purpose.into();
        data.purpose_version = version;
        Rc::new(data)
    }

    fn invariant_read(statement: &str, version: u64) -> InvariantCtx {
        let mut data = fixtures::topic_data(vec![]);
        data.invariants = vec![InvariantWire {
            statement: statement.into(),
            ..fixtures::invariant(INVARIANT, version)
        }];
        InvariantCtx {
            data: Rc::new(data),
            invariant_id: Uuid::from_u128(INVARIANT),
        }
    }

    fn purpose_fields(issues: &Issues<PurposeField>) -> Vec<PurposeField> {
        [PurposeField::Purpose, PurposeField::Reason]
            .into_iter()
            .filter(|field| issues.message_of(*field).is_some())
            .collect()
    }

    fn invariant_fields(issues: &Issues<InvariantField>) -> Vec<InvariantField> {
        [
            InvariantField::Statement,
            InvariantField::Source,
            InvariantField::Applicability,
            InvariantField::Reason,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    // ── The rules ──

    #[test]
    fn purpose_and_invariant_validation_report_every_blank_field() {
        // The purpose cleared and no reason: both, in screen order.
        let issues = purpose_validate(&PurposeDraft {
            version: 1,
            purpose: "  ".into(),
            reason: String::new(),
        });
        assert_eq!(
            purpose_fields(&issues),
            [PurposeField::Purpose, PurposeField::Reason]
        );
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(PurposeField::Purpose)
        );
        assert_eq!(
            issues.message_of(PurposeField::Reason),
            Some(&Msg::ChangeReasonRequired)
        );
        // Positive control: each alone is one problem.
        let alone = purpose_validate(&PurposeDraft {
            version: 1,
            purpose: "Ship it".into(),
            reason: String::new(),
        });
        assert_eq!(purpose_fields(&alone), [PurposeField::Reason]);

        // A proposal has three, a revision four (it needs a reason too).
        let blank = InvariantDraft::default();
        let proposal = invariant_validate(&blank, false);
        assert_eq!(
            invariant_fields(&proposal),
            [
                InvariantField::Statement,
                InvariantField::Source,
                InvariantField::Applicability
            ]
        );
        assert_eq!(
            proposal.message_of(InvariantField::Applicability),
            Some(&Msg::InvariantApplicabilityRequired)
        );
        let revision = invariant_validate(&blank, true);
        assert_eq!(
            invariant_fields(&revision),
            [
                InvariantField::Statement,
                InvariantField::Source,
                InvariantField::Applicability,
                InvariantField::Reason
            ]
        );
        assert_eq!(
            revision.first().map(|issue| issue.field),
            Some(InvariantField::Statement)
        );
        // A complete one has none; only the revision asks for a reason.
        let complete = InvariantDraft {
            statement: "Always review".into(),
            source: "Policy".into(),
            applicability: "All releases".into(),
            ..InvariantDraft::default()
        };
        assert!(invariant_validate(&complete, false).is_empty());
        assert_eq!(
            invariant_fields(&invariant_validate(&complete, true)),
            [InvariantField::Reason]
        );
    }

    // ── What a revision starts from, and what it is pinned to ──

    #[test]
    fn an_untouched_revision_follows_the_read_and_a_touched_one_keeps_its_pin() {
        // The purpose.
        let mut purpose = FormModel::<PurposeSpec>::default();
        let first = purpose_read("Ship the pilot", 1);
        let shown = purpose.shown(&first);
        assert_eq!(
            (shown.purpose.as_str(), shown.version),
            ("Ship the pilot", 1)
        );
        let moved = purpose_read("Ship the pilot widely", 2);
        assert_eq!(purpose.shown(&moved).purpose, "Ship the pilot widely");
        purpose.pin(&moved);
        purpose.edit(PurposeEdit::Reason("The scope grew".into()));
        let newest = purpose_read("Ship it all", 3);
        let pinned = purpose.shown(&newest);
        assert_eq!(
            (pinned.purpose.as_str(), pinned.version),
            ("Ship the pilot widely", 2),
            "a touched revision is not moved by a later read"
        );
        let Submission::Send(request) = purpose.submit(Uuid::from_u128(9)) else {
            panic!("a purpose request");
        };
        let WorkbenchActionWire::RevisePurpose {
            purpose_version, ..
        } = request.action
        else {
            panic!("a purpose request");
        };
        assert_eq!(purpose_version, 2);
        // A confirmed revision starts the next from the new read.
        let generation = purpose.generation;
        let _ = purpose.settle(generation, Ok(Uuid::from_u128(1)));
        assert_eq!(purpose.shown(&newest).purpose, "Ship it all");

        // The invariant.
        let mut revision = FormModel::<ReviseInvariantSpec>::default();
        let shown = revision.shown(&invariant_read("Always review", 1));
        assert_eq!(
            (
                shown.statement.as_str(),
                shown.source.as_str(),
                shown.version
            ),
            ("Always review", "Law", 1)
        );
        let later = invariant_read("Always review twice", 2);
        assert_eq!(revision.shown(&later).statement, "Always review twice");
        revision.pin(&later);
        revision.edit(InvariantEdit::Reason("Too weak".into()));
        let newest = invariant_read("Always review thrice", 3);
        assert_eq!(revision.shown(&newest).version, 2);
        assert_eq!(revision.shown(&newest).statement, "Always review twice");
        let Submission::Send(request) = revision.submit(Uuid::from_u128(9)) else {
            panic!("an invariant request");
        };
        let WorkbenchActionWire::ReviseInvariant {
            invariant_id,
            version,
            statement,
            ..
        } = request.action
        else {
            panic!("an invariant request");
        };
        assert_eq!(invariant_id, Uuid::from_u128(INVARIANT));
        assert_eq!((version, statement.as_str()), (2, "Always review twice"));
    }

    #[test]
    fn a_proposal_starts_empty_and_is_always_the_members_own() {
        let mut proposal = FormModel::<ProposeSpec>::default();
        assert_eq!(proposal.shown(&()), InvariantDraft::default());
        proposal.edit(InvariantEdit::Statement("Always review".into()));
        assert_eq!(proposal.shown(&()).statement, "Always review");
        let WorkbenchActionWire::ProposeInvariant { statement, .. } =
            ProposeSpec::request(Uuid::nil(), &proposal.draft).action
        else {
            panic!("a proposal");
        };
        assert_eq!(statement, "Always review");
    }

    // ── The forms as drawn ──

    #[derive(Clone, PartialEq)]
    struct PurposeShown {
        draft: PurposeDraft,
        issues: Vec<Issue<PurposeField>>,
        status: Option<FormStatus>,
    }

    #[component]
    fn PurposeHarness(shown: PurposeShown) -> Element {
        rsx! {
            PurposeFormView {
                base: "revise-purpose".to_owned(),
                draft: shown.draft,
                issues: Issues::new(shown.issues),
                status: shown.status,
                busy: false,
            }
        }
    }

    fn render_purpose(shown: PurposeShown) -> String {
        let mut vdom = VirtualDom::new_with_props(PurposeHarness, PurposeHarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[derive(Clone, PartialEq)]
    struct InvariantShown {
        base: String,
        revision: bool,
        draft: InvariantDraft,
        issues: Vec<Issue<InvariantField>>,
        status: Option<FormStatus>,
    }

    #[component]
    fn InvariantHarness(shown: InvariantShown) -> Element {
        rsx! {
            InvariantFormView {
                base: shown.base,
                revision: shown.revision,
                draft: shown.draft,
                issues: Issues::new(shown.issues),
                status: shown.status,
                busy: false,
            }
        }
    }

    fn render_invariant(shown: InvariantShown) -> String {
        let mut vdom =
            VirtualDom::new_with_props(InvariantHarness, InvariantHarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn tag<'a>(html: &'a str, open: &str) -> &'a str {
        let start = html
            .find(open)
            .unwrap_or_else(|| panic!("no {open}: {html}"));
        let rest = &html[start..];
        &rest[..rest.find('>').expect("a tag end")]
    }

    #[test]
    fn the_purpose_form_starts_from_the_current_purpose_and_links_its_errors() {
        let draft = PurposeDraft {
            version: 2,
            purpose: "Ship the pilot".into(),
            reason: String::new(),
        };
        let html = render_purpose(PurposeShown {
            draft: draft.clone(),
            issues: vec![],
            status: None,
        });
        assert!(
            html.contains("id=\"revise-purpose-purpose\" class=\"input-control__field\" value=\"Ship the pilot\""),
            "{html}"
        );
        assert!(
            html.contains("Contributions are visible to all topic members."),
            "{html}"
        );
        assert!(!html.contains("Material visibility"), "{html}");
        assert!(html.contains(">Revise purpose</button>"), "{html}");
        assert!(
            !html.contains("aria-invalid") && !html.contains("role=\"alert\""),
            "{html}"
        );

        let html = render_purpose(PurposeShown {
            draft: PurposeDraft {
                purpose: String::new(),
                ..draft
            },
            issues: vec![
                Issue {
                    field: PurposeField::Purpose,
                    message: Msg::PurposeRequired,
                },
                Issue {
                    field: PurposeField::Reason,
                    message: Msg::ChangeReasonRequired,
                },
            ],
            status: Some(FormStatus::Invalid(2)),
        });
        let form = tag(&html, "<form");
        assert!(form.contains("novalidate"), "{html}");
        assert!(form.contains("aria-label=\"Revise purpose\""), "{html}");
        assert!(
            form.contains("aria-describedby=\"revise-purpose-status\""),
            "{html}"
        );
        for (id, sentence) in [
            ("revise-purpose-purpose", "Purpose is required"),
            ("revise-purpose-reason", "A change reason is required"),
        ] {
            let control = tag(&html, &format!("<textarea id=\"{id}\""));
            assert!(control.contains("aria-invalid=\"true\""), "{control}");
            assert!(
                control.contains(&format!("aria-describedby=\"{id}-error\"")),
                "{control}"
            );
            assert!(
                html.contains(&format!(
                    "<p id=\"{id}-error\" class=\"input-control__error\">{sentence}</p>"
                )),
                "{html}"
            );
        }
        assert!(
            html.contains("<span>Not submitted: 2 fields need attention.</span>"),
            "{html}"
        );
        assert_eq!(html.matches("role=\"alert\"").count(), 1, "{html}");
    }

    #[test]
    fn only_a_revision_draws_the_change_reason() {
        let draw = |revision: bool, base: &str| {
            render_invariant(InvariantShown {
                base: base.into(),
                revision,
                draft: InvariantDraft {
                    statement: "Always review".into(),
                    source: "Law".into(),
                    applicability: "All".into(),
                    ..InvariantDraft::default()
                },
                issues: vec![],
                status: None,
            })
        };
        let proposal = draw(false, "propose-invariant");
        assert!(
            proposal.contains("aria-label=\"Propose invariant\""),
            "{proposal}"
        );
        assert!(
            proposal.contains(">Propose invariant</button>"),
            "{proposal}"
        );
        for id in ["statement", "source", "applicability"] {
            assert!(
                proposal.contains(&format!("id=\"propose-invariant-{id}\"")),
                "{id}: {proposal}"
            );
        }
        assert!(!proposal.contains("Change reason"), "{proposal}");
        let revision = draw(true, "revise-invariant-3");
        assert!(
            revision.contains("aria-label=\"Revise invariant\""),
            "{revision}"
        );
        assert!(revision.contains(">Change reason</label>"), "{revision}");
        assert!(
            revision.contains("id=\"revise-invariant-3-reason\""),
            "{revision}"
        );
        // The current values are the starting text of the revision.
        assert!(
            revision.contains("id=\"revise-invariant-3-statement\" class=\"input-control__field\" value=\"Always review\""),
            "{revision}"
        );
        assert!(revision.contains("value=\"Law\""), "{revision}");
    }

    // ── The server's refusals, tied to a field ──

    /// The refusal of a required input.
    fn required(field: ideapot_wire::RefusalFieldWire) -> Rejection {
        crate::test_support::refusal(ideapot_wire::MessageCodeWire::Required { field })
    }

    #[test]
    fn the_purpose_and_invariant_refusals_are_tied_to_their_fields() {
        use ideapot_wire::RefusalFieldWire as F;
        assert_eq!(
            PurposeSpec::server_field(required(F::Purpose)),
            Some(PurposeField::Purpose)
        );
        assert_eq!(
            PurposeSpec::server_field(required(F::ChangeReason)),
            Some(PurposeField::Reason)
        );
        assert_eq!(
            ProposeSpec::server_field(required(F::InvariantSource)),
            Some(InvariantField::Source)
        );
        // A proposal draws no reason; a revision does.
        assert_eq!(ProposeSpec::server_field(required(F::ChangeReason)), None);
        assert_eq!(
            ReviseInvariantSpec::server_field(required(F::ChangeReason)),
            Some(InvariantField::Reason)
        );
        assert_eq!(
            PurposeSpec::server_field(required(F::InvariantSource)),
            None
        );
        assert_eq!(PurposeSpec::server_field(Rejection::unknown()), None);
    }

    /// Whether the refusal of `code` shows on the rendered form of each of
    /// the three forms that draw it, on its field's control, as the catalog
    /// words it: `None` for a form that does not map the code (purpose,
    /// proposal, revision, in that order).
    fn linked_per_form(code: ideapot_wire::MessageCodeWire) -> [Option<bool>; 3] {
        let refusal = crate::test_support::refusal(code);
        let message = crate::test_support::said(code);
        let linked = |html: &str, id: &str| {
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
        };
        let status = Some(FormStatus::Rejected(refusal));
        let purpose = PurposeSpec::server_field(refusal).map(|field| {
            let html = render_purpose(PurposeShown {
                draft: PurposeDraft::default(),
                issues: vec![Issue {
                    field,
                    message: Msg::Refused(refusal),
                }],
                status: status.clone(),
            });
            linked(&html, &PurposeSpec::field_id(field, "revise-purpose"))
        });
        let invariant = |revision: bool, base: &str, field: InvariantField| {
            let html = render_invariant(InvariantShown {
                base: base.into(),
                revision,
                draft: InvariantDraft::default(),
                issues: vec![Issue {
                    field,
                    message: Msg::Refused(refusal),
                }],
                status: status.clone(),
            });
            linked(&html, &ProposeSpec::field_id(field, base))
        };
        let propose = ProposeSpec::server_field(refusal)
            .map(|field| invariant(false, "propose-invariant", field));
        let revise = ReviseInvariantSpec::server_field(refusal)
            .map(|field| invariant(true, "revise-invariant-3", field));
        [purpose, propose, revise]
    }

    /// Whether the refusal of `code` shows on every rendered form that maps
    /// it, and on at least one.
    pub(crate) fn server_code_is_linked(code: ideapot_wire::MessageCodeWire) -> bool {
        let found = linked_per_form(code);
        found.iter().flatten().any(|linked| *linked) && found.iter().flatten().all(|linked| *linked)
    }

    #[test]
    fn every_mapped_purpose_and_invariant_refusal_is_linked_on_each_rendered_form() {
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        let mut checked = 0;
        for field in [
            F::Purpose,
            F::ChangeReason,
            F::InvariantStatement,
            F::InvariantSource,
            F::InvariantApplicability,
        ] {
            let code = C::Required { field };
            let found = linked_per_form(code);
            assert!(!found.iter().all(Option::is_none), "{code:?}");
            // Each form that maps the code shows it, independently.
            for (form, linked) in ["purpose", "proposal", "revision"].iter().zip(found) {
                if let Some(linked) = linked {
                    assert!(linked, "{form}: {code:?}");
                }
            }
            checked += 1;
        }
        assert_eq!(
            checked, 5,
            "purpose, reason, statement, source, applicability"
        );
        // The proposal is drawn and checked itself: three of the five.
        let proposal_rows = [
            F::InvariantStatement,
            F::InvariantSource,
            F::InvariantApplicability,
        ]
        .into_iter()
        .filter(|field| linked_per_form(C::Required { field: *field })[1] == Some(true))
        .count();
        assert_eq!(proposal_rows, 3, "statement, source, applicability");
        assert!(!server_code_is_linked(C::Required {
            field: F::ClaimBody
        }));
    }

    #[test]
    fn profile_form_starts_from_the_read_and_ties_refusals_to_their_fields() {
        let mut data = fixtures::topic_data(vec![]);
        data.profile.version = 2;
        data.profile.requirements = "Ship".into();
        data.profile.constraints = "Budget".into();
        data.profile.desired_outputs = "PRD".into();
        data.profile.product_owner = "owner".into();
        let draft = ProfileSpec::initial(&Rc::new(data.clone()));
        assert_eq!(
            (
                draft.version,
                draft.requirements.as_str(),
                draft.product_owner.as_str()
            ),
            (2, "Ship", "owner")
        );
        // A reason and an owner are required; the three texts may be cleared.
        let blank = ProfileDraft {
            product_owner: " ".into(),
            ..draft.clone()
        };
        let issues = profile_validate(&blank);
        assert_eq!(
            issues.message_of(ProfileField::ProductOwner),
            Some(&Msg::ProfileOwnerRequired)
        );
        assert_eq!(
            issues.message_of(ProfileField::Reason),
            Some(&Msg::ChangeReasonRequired)
        );
        assert!(profile_validate(&ProfileDraft {
            requirements: String::new(),
            constraints: String::new(),
            desired_outputs: String::new(),
            reason: "Dropped".into(),
            ..draft.clone()
        })
        .is_empty());
        // The request carries the pinned version and the trimmed owner name.
        let request = ProfileSpec::request(
            Uuid::from_u128(1),
            &ProfileDraft {
                product_owner: " jimin ".into(),
                reason: "Hand over".into(),
                ..draft
            },
        );
        let WorkbenchActionWire::ReviseProfile {
            profile_version,
            product_owner,
            ..
        } = request.action
        else {
            panic!("a profile revision");
        };
        assert_eq!((profile_version, product_owner.as_str()), (2, "jimin"));
        for code in [
            ideapot_wire::MessageCodeWire::OwnerNotMember,
            ideapot_wire::MessageCodeWire::OwnerChangeNotAllowed,
        ] {
            assert_eq!(
                ProfileSpec::server_field(crate::test_support::refusal(code)),
                Some(ProfileField::ProductOwner)
            );
        }
        assert_eq!(
            ProfileSpec::server_field(required(ideapot_wire::RefusalFieldWire::ChangeReason)),
            Some(ProfileField::Reason)
        );
        assert_eq!(
            ProfileSpec::server_field(required(ideapot_wire::RefusalFieldWire::Purpose)),
            None
        );
    }
}
