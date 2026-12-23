//! The objection forms of a claim record (S-02) on the shared form behaviour:
//! "Raise objection", "Maintain objection" and "Resolve objection". Every
//! problem the input alone decides is shown at once in field order with the
//! server's sentence, the first one takes the focus, and the acceptance fields
//! of a resolution are drawn, checked and sent only for `Accepted`. What the
//! stored records decide (the evidence's audience, a position already
//! maintained, a resolution already final) is the server's, tied to a field
//! through the one `workbench::field_key` table.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{
    ClaimWire, MaterialCitationWire, MaterialWire, ObjectionWire, TopicWorkbenchWire,
    WorkbenchActionWire, WorkbenchCommandWire,
};

use crate::claim_form::{optional, toggle_evidence, EvidenceGroup, StateSelect};
use crate::controls::{InputControl, SelectControl};
use crate::form::{
    record_anchor, use_form, workbench_request, FormDisclosure, FormShell, FormSpec, FormStatus,
    Issue, Issues,
};
use crate::i18n::{use_text, Msg};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;
use crate::workbench::server_field_name;

/// The claim an objection is on and the objection itself, in a read.
fn find_objection(
    data: &TopicWorkbenchWire,
    objection_id: Uuid,
) -> Option<(&ClaimWire, &ObjectionWire)> {
    data.claims.iter().find_map(|claim| {
        claim
            .objections
            .iter()
            .find(|objection| objection.objection_id == objection_id)
            .map(|objection| (claim, objection))
    })
}

/// What an objection form reads: the topic's read and the target (the claim
/// for a new objection, the objection for a position or a resolution).
#[derive(Clone)]
pub(crate) struct ObjectionCtx {
    pub(crate) data: Rc<TopicWorkbenchWire>,
    pub(crate) target: Uuid,
}

// ── Raise objection ───────────────────────────────────────────────────────

/// The fields of the form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RaiseField {
    Target,
    Reason,
}

impl RaiseField {
    fn slug(self) -> &'static str {
        match self {
            RaiseField::Target => "target",
            RaiseField::Reason => "reason",
        }
    }

    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::TARGET_CITED_EVIDENCE => Some(RaiseField::Target),
            crate::machine_text::REASON => Some(RaiseField::Reason),
            _ => None,
        }
    }
}

/// What has been entered, against the claim at the version the first edit saw.
/// `target` is the choice's token: empty or `claim-only` for the claim alone,
/// `{material}:{version}` for one of its citations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RaiseDraft {
    pub(crate) claim_id: Uuid,
    pub(crate) version: u64,
    pub(crate) target: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RaiseEdit {
    Target(String),
    Reason(String),
}

/// The token of a cited evidence choice.
fn citation_token(citation: &MaterialCitationWire) -> String {
    format!("{}:{}", citation.material_id, citation.version)
}

/// What the choice's option shows of a target token: a citation by its
/// material's pseudonym and version, never by the identifiers; the claim
/// alone (`claim-only`) and anything else as it is.
fn shown_token(token: &str) -> String {
    match cited_evidence(token) {
        Some(citation) => format!(
            "{}-v{}",
            record_anchor("material", &citation.material_id),
            citation.version
        ),
        None => token.to_owned(),
    }
}

/// The values the options of the tokens the form offers carry, in the order
/// offered: [`shown_token`], told apart when two offered citations share one
/// (two materials whose ids end in the same 12 hex digits, cited at the same
/// version; see [`crate::form::distinct_values`]).
fn token_values(offered: &[String]) -> Vec<String> {
    crate::form::distinct_values(offered.iter().map(|token| shown_token(token)).collect())
}

/// What the option of the target the draft names carries. A token the form
/// does not offer has no option: its shown form, unless another offered
/// option carries that value, then nothing.
fn shown_target(offered: &[String], token: &str) -> String {
    let values = token_values(offered);
    if let Some(at) = offered.iter().position(|offered| offered == token) {
        return values[at].clone();
    }
    let gone = shown_token(token);
    if values.contains(&gone) {
        String::new()
    } else {
        gone
    }
}

/// The token the option carrying `shown` stands for, among the tokens the
/// form offers; a value it does not offer is no choice (the claim alone).
fn chosen_token(offered: &[String], shown: &str) -> String {
    token_values(offered)
        .iter()
        .position(|value| value == shown)
        .map(|at| offered[at].clone())
        .unwrap_or_default()
}

/// The cited evidence a target token names; the claim alone for none.
fn cited_evidence(token: &str) -> Option<MaterialCitationWire> {
    let (material, version) = token.split_once(':')?;
    Some(MaterialCitationWire {
        material_id: Uuid::parse_str(material).ok()?,
        version: version.parse().ok()?,
    })
}

pub(crate) fn raise_validate(draft: &RaiseDraft) -> Issues<RaiseField> {
    let mut issues = Vec::new();
    if draft.reason.trim().is_empty() {
        issues.push(Issue {
            field: RaiseField::Reason,
            message: Msg::ObjectionReasonRequired,
        });
    }
    Issues::new(issues)
}

pub(crate) fn raise_action(draft: &RaiseDraft) -> WorkbenchActionWire {
    WorkbenchActionWire::RaiseObjection {
        claim_id: draft.claim_id,
        version: draft.version,
        cited_evidence: cited_evidence(&draft.target),
        reason: draft.reason.clone(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RaiseSpec;

impl FormSpec for RaiseSpec {
    type Draft = RaiseDraft;
    type Field = RaiseField;
    type Edit = RaiseEdit;
    type Ctx = ObjectionCtx;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ObjectionCtx) -> RaiseDraft {
        RaiseDraft {
            claim_id: ctx.target,
            version: ctx
                .data
                .claims
                .iter()
                .find(|claim| claim.claim_id == ctx.target)
                .map_or(0, |claim| claim.version),
            ..RaiseDraft::default()
        }
    }

    fn apply(draft: &mut RaiseDraft, edit: RaiseEdit) -> RaiseField {
        match edit {
            RaiseEdit::Target(token) => {
                draft.target = token;
                RaiseField::Target
            }
            RaiseEdit::Reason(text) => {
                draft.reason = text;
                RaiseField::Reason
            }
        }
    }

    fn validate(draft: &RaiseDraft) -> Issues<RaiseField> {
        raise_validate(draft)
    }

    fn revalidates(_: RaiseField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &RaiseDraft) -> WorkbenchCommandWire {
        workbench_request(topic_id, raise_action(draft))
    }

    fn field_id(field: RaiseField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<RaiseField> {
        server_field_name(refusal, |name| RaiseField::from_server_name(name).is_some())
            .and_then(RaiseField::from_server_name)
    }
}

/// The form as drawn: the target claim, the choice of one of its citations as
/// the evidence the objection is about (nothing chosen means the claim alone)
/// and the reason.
#[component]
pub(crate) fn RaiseObjectionFormView(
    base: String,
    draft: RaiseDraft,
    issues: Issues<RaiseField>,
    status: Option<FormStatus>,
    busy: bool,
    claim_body: String,
    /// The target claim's citations the viewer can read, as `(token, label)`.
    citations: Vec<(String, String)>,
    #[props(default)] onedit: EventHandler<RaiseEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: RaiseField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: RaiseField| RaiseSpec::field_id(field, &base);
    let offered: Vec<(String, String)> = std::iter::once((
        crate::machine_text::CLAIM_ONLY.to_owned(),
        t.get(Msg::ObjectionTargetClaimOnly).into_owned(),
    ))
    .chain(citations)
    .collect();
    // The page names a citation by its pseudonym; the draft keeps the token.
    let tokens: Vec<String> = offered.iter().map(|(token, _)| token.clone()).collect();
    let options: Vec<(String, String)> = token_values(&tokens)
        .into_iter()
        .zip(&offered)
        .map(|(value, (_, label))| (value, label.clone()))
        .collect();
    let shown = shown_target(&tokens, &draft.target);
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::RaiseObjectionFormName).into_owned(),
            submit: t.get(Msg::RaiseObjectionSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::ObjectionAudienceNote)}" }
            p { class: "type-meta",
                {t.get(Msg::ObjectionTargetClaim { body: claim_body, version: draft.version }).into_owned()}
            }
            SelectControl {
                id: id(RaiseField::Target),
                label: t.get(Msg::ObjectionTargetLabel).into_owned(),
                options,
                value: shown,
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error(RaiseField::Target),
                onchange: move |event: FormEvent| {
                    onedit.call(RaiseEdit::Target(chosen_token(&tokens, &event.value())));
                },
            }
            InputControl {
                id: id(RaiseField::Reason),
                label: t.get(Msg::ObjectionReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: error(RaiseField::Reason),
                oninput: move |event: FormEvent| onedit.call(RaiseEdit::Reason(event.value())),
            }
        }
    }
}

/// The "Raise an objection" form of one claim on the frame's state.
#[component]
pub(crate) fn RaiseObjectionForm(
    data: Rc<TopicWorkbenchWire>,
    claim_id: Uuid,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let base = record_anchor("raise-objection", &claim_id);
    let form = use_form(
        frame.workbench_forms.raise,
        claim_id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ObjectionCtx {
        data: data.clone(),
        target: claim_id,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let claim = data.claims.iter().find(|claim| claim.claim_id == claim_id);
    let claim_body = claim.map(|claim| claim.body.clone()).unwrap_or_default();
    let citations: Vec<(String, String)> = claim
        .into_iter()
        .flat_map(|claim| claim.evidence.iter())
        .filter_map(|citation| {
            data.materials
                .iter()
                .find(|material| material.material_id == citation.material_id)
                .map(|material| {
                    (
                        citation_token(citation),
                        t.get(Msg::CitationVersion {
                            title: material.title.clone(),
                            version: citation.version,
                        })
                        .into_owned(),
                    )
                })
        })
        .collect();
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RaiseObjectionOpen,
            outcome: Msg::OutcomeObjectionRaised,
            offered: true,
            on_demand,
            data: data.clone(),
            RaiseObjectionFormView {
                base,
                draft,
                issues,
                status,
                busy,
                claim_body,
                citations,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

// ── Maintain objection ────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MaintainField {
    KnownReason,
}

/// A known reason is optional: unknown motives are never inferred.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MaintainDraft {
    pub(crate) objection_id: Uuid,
    pub(crate) version: u64,
    pub(crate) known_reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MaintainEdit {
    KnownReason(String),
}

pub(crate) fn maintain_action(draft: &MaintainDraft) -> WorkbenchActionWire {
    WorkbenchActionWire::MaintainObjection {
        objection_id: draft.objection_id,
        version: draft.version,
        known_reason: optional(&draft.known_reason),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MaintainSpec;

impl FormSpec for MaintainSpec {
    type Draft = MaintainDraft;
    type Field = MaintainField;
    type Edit = MaintainEdit;
    type Ctx = ObjectionCtx;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ObjectionCtx) -> MaintainDraft {
        MaintainDraft {
            objection_id: ctx.target,
            version: find_objection(&ctx.data, ctx.target)
                .map_or(0, |(_, objection)| objection.version),
            ..MaintainDraft::default()
        }
    }

    fn apply(draft: &mut MaintainDraft, edit: MaintainEdit) -> MaintainField {
        match edit {
            MaintainEdit::KnownReason(text) => {
                draft.known_reason = text;
                MaintainField::KnownReason
            }
        }
    }

    /// Nothing the input alone decides: the one rule (a member maintains a
    /// position once) is the server's, and it names no field.
    fn validate(_: &MaintainDraft) -> Issues<MaintainField> {
        Issues::none()
    }

    fn revalidates(_: MaintainField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &MaintainDraft) -> WorkbenchCommandWire {
        workbench_request(topic_id, maintain_action(draft))
    }

    fn field_id(_: MaintainField, base: &str) -> String {
        format!("{base}-known-reason")
    }

    fn server_field(_: Rejection) -> Option<MaintainField> {
        None
    }
}

#[component]
pub(crate) fn MaintainObjectionFormView(
    base: String,
    draft: MaintainDraft,
    issues: Issues<MaintainField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<MaintainEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::MaintainObjectionFormName).into_owned(),
            submit: t.get(Msg::MaintainObjectionSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::PositionAudienceNote)}" }
            p { class: "type-meta", "{t.get(Msg::KnownReasonHelp)}" }
            InputControl {
                id: MaintainSpec::field_id(MaintainField::KnownReason, &base),
                label: t.get(Msg::KnownReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.known_reason.clone()),
                error: issues
                    .message_of(MaintainField::KnownReason)
                    .map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(MaintainEdit::KnownReason(event.value())),
            }
        }
    }
}

/// The "Maintain this objection" form of one objection on the frame's state.
#[component]
pub(crate) fn MaintainObjectionForm(
    data: Rc<TopicWorkbenchWire>,
    objection_id: Uuid,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = record_anchor("maintain-objection", &objection_id);
    let form = use_form(
        frame.workbench_forms.maintain,
        objection_id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ObjectionCtx {
        data: data.clone(),
        target: objection_id,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::MaintainObjectionOpen,
            outcome: Msg::OutcomePositionMaintained,
            offered: true,
            on_demand,
            data: data.clone(),
            MaintainObjectionFormView {
                base,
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

// ── Resolve objection ─────────────────────────────────────────────────────

/// The fields of the form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ResolveField {
    Resolution,
    KnownReason,
    State,
    Condition,
    Result,
    Evidence,
}

impl ResolveField {
    fn slug(self) -> &'static str {
        match self {
            ResolveField::Resolution => "resolution",
            ResolveField::KnownReason => "known-reason",
            ResolveField::State => "state",
            ResolveField::Condition => "condition",
            ResolveField::Result => "result",
            ResolveField::Evidence => "evidence",
        }
    }

    /// Whether the field is drawn, checked and sent for this draft: the
    /// acceptance fields only for `Accepted`, the condition besides only for a
    /// conditional assumption. The one answer the form, the check and the
    /// request all use.
    pub(crate) fn shown(self, draft: &ResolveDraft) -> bool {
        match self {
            ResolveField::State | ResolveField::Result | ResolveField::Evidence => draft.accepted(),
            ResolveField::Condition => {
                draft.accepted() && draft.state == crate::machine_text::CONDITIONAL_ASSUMPTION
            }
            ResolveField::Resolution | ResolveField::KnownReason => true,
        }
    }

    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::RESOLUTION => Some(ResolveField::Resolution),
            crate::machine_text::KNOWN_REASON => Some(ResolveField::KnownReason),
            crate::machine_text::VERIFICATION_STATE => Some(ResolveField::State),
            crate::machine_text::CONFIRMATION_CONDITION => Some(ResolveField::Condition),
            crate::machine_text::REVIEW_RESULT => Some(ResolveField::Result),
            crate::machine_text::READABLE_EVIDENCE => Some(ResolveField::Evidence),
            _ => None,
        }
    }
}

/// What has been entered, against the objection and the claim at the versions
/// the first edit saw. A hidden field keeps its value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ResolveDraft {
    pub(crate) objection_id: Uuid,
    pub(crate) version: u64,
    pub(crate) claim_version: u64,
    pub(crate) resolution: String,
    pub(crate) known_reason: String,
    pub(crate) state: String,
    pub(crate) condition: String,
    pub(crate) result: String,
    pub(crate) evidence: Vec<MaterialCitationWire>,
}

impl ResolveDraft {
    fn accepted(&self) -> bool {
        self.resolution == crate::machine_text::RESOLUTION_ACCEPTED
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResolveEdit {
    Resolution(String),
    KnownReason(String),
    State(String),
    Condition(String),
    Result(String),
    Evidence {
        material_id: Uuid,
        version: u64,
        on: bool,
    },
}

pub(crate) fn resolve_validate(draft: &ResolveDraft) -> Issues<ResolveField> {
    let mut issues = Vec::new();
    let mut add = |field, message| issues.push(Issue { field, message });
    if draft.resolution.is_empty() {
        add(ResolveField::Resolution, Msg::ResolutionRequired);
    }
    if ResolveField::State.shown(draft) && draft.state.is_empty() {
        add(ResolveField::State, Msg::ClaimStateRequired);
    }
    if ResolveField::Result.shown(draft) && draft.result.trim().is_empty() {
        add(ResolveField::Result, Msg::ReviewResultRequired);
    }
    if ResolveField::Evidence.shown(draft) && draft.evidence.is_empty() {
        add(ResolveField::Evidence, Msg::AcceptanceEvidenceRequired);
    }
    Issues::new(issues)
}

/// The request of a draft that passed [`resolve_validate`]: a resolution other
/// than `Accepted` sends none of the acceptance fields (the server reads them
/// only for `Accepted`).
pub(crate) fn resolve_action(draft: &ResolveDraft) -> WorkbenchActionWire {
    let accepted = draft.accepted();
    WorkbenchActionWire::ResolveObjection {
        objection_id: draft.objection_id,
        version: draft.version,
        claim_version: draft.claim_version,
        status: draft.resolution.clone(),
        known_reason: optional(&draft.known_reason),
        state: if accepted {
            draft.state.clone()
        } else {
            String::new()
        },
        evidence: if accepted {
            draft.evidence.clone()
        } else {
            Vec::new()
        },
        condition: if ResolveField::Condition.shown(draft) {
            optional(&draft.condition)
        } else {
            None
        },
        result: if accepted {
            draft.result.clone()
        } else {
            String::new()
        },
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolveSpec;

impl FormSpec for ResolveSpec {
    type Draft = ResolveDraft;
    type Field = ResolveField;
    type Edit = ResolveEdit;
    type Ctx = ObjectionCtx;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ObjectionCtx) -> ResolveDraft {
        let found = find_objection(&ctx.data, ctx.target);
        ResolveDraft {
            objection_id: ctx.target,
            version: found.map_or(0, |(_, objection)| objection.version),
            claim_version: found.map_or(0, |(claim, _)| claim.version),
            ..ResolveDraft::default()
        }
    }

    fn apply(draft: &mut ResolveDraft, edit: ResolveEdit) -> ResolveField {
        match edit {
            ResolveEdit::Resolution(text) => {
                draft.resolution = text;
                ResolveField::Resolution
            }
            ResolveEdit::KnownReason(text) => {
                draft.known_reason = text;
                ResolveField::KnownReason
            }
            ResolveEdit::State(text) => {
                draft.state = text;
                ResolveField::State
            }
            ResolveEdit::Condition(text) => {
                draft.condition = text;
                ResolveField::Condition
            }
            ResolveEdit::Result(text) => {
                draft.result = text;
                ResolveField::Result
            }
            ResolveEdit::Evidence {
                material_id,
                version,
                on,
            } => {
                toggle_evidence(&mut draft.evidence, material_id, version, on);
                ResolveField::Evidence
            }
        }
    }

    fn validate(draft: &ResolveDraft) -> Issues<ResolveField> {
        resolve_validate(draft)
    }

    /// Choosing the resolution decides which acceptance fields apply.
    fn revalidates(field: ResolveField) -> bool {
        field == ResolveField::Resolution
    }

    fn request(topic_id: Uuid, draft: &ResolveDraft) -> WorkbenchCommandWire {
        workbench_request(topic_id, resolve_action(draft))
    }

    fn field_id(field: ResolveField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<ResolveField> {
        server_field_name(refusal, |name| {
            ResolveField::from_server_name(name).is_some()
        })
        .and_then(ResolveField::from_server_name)
    }
}

/// The form as drawn: the resolution and the known reason, and for
/// `Accepted` the review that corrects the claim's state.
#[component]
pub(crate) fn ResolveObjectionFormView(
    base: String,
    draft: ResolveDraft,
    issues: Issues<ResolveField>,
    status: Option<FormStatus>,
    busy: bool,
    materials: Vec<MaterialWire>,
    #[props(default)] onedit: EventHandler<ResolveEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: ResolveField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: ResolveField| ResolveSpec::field_id(field, &base);
    let resolutions = [
        (
            crate::machine_text::RESOLUTION_ACCEPTED,
            Msg::ResolutionAccepted,
        ),
        (
            crate::machine_text::RESOLUTION_UNRESOLVED,
            Msg::ResolutionUnresolved,
        ),
        (
            crate::machine_text::RESOLUTION_REJECTED,
            Msg::ResolutionRejected,
        ),
    ]
    .map(|(token, label)| (token.to_owned(), t.get(label).into_owned()))
    .to_vec();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ResolveObjectionFormName).into_owned(),
            submit: t.get(Msg::ResolveObjectionSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::PositionAudienceNote)}" }
            p { class: "type-meta", "{t.get(Msg::KnownReasonHelp)}" }
            SelectControl {
                id: id(ResolveField::Resolution),
                label: t.get(Msg::ResolutionLabel).into_owned(),
                options: resolutions,
                value: draft.resolution.clone(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error(ResolveField::Resolution),
                onchange: move |event: FormEvent| onedit.call(ResolveEdit::Resolution(event.value())),
            }
            InputControl {
                id: id(ResolveField::KnownReason),
                label: t.get(Msg::KnownReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.known_reason.clone()),
                error: error(ResolveField::KnownReason),
                oninput: move |event: FormEvent| onedit.call(ResolveEdit::KnownReason(event.value())),
            }
            if draft.accepted() {
                p { class: "type-meta", "{t.get(Msg::AcceptanceHelp)}" }
                StateSelect {
                    id: id(ResolveField::State),
                    value: draft.state.clone(),
                    error: error(ResolveField::State),
                    onchange: move |value| onedit.call(ResolveEdit::State(value)),
                }
                if ResolveField::Condition.shown(&draft) {
                    InputControl {
                        id: id(ResolveField::Condition),
                        label: t.get(Msg::ClaimConditionLabel).into_owned(),
                        multiline: true,
                        value: Some(draft.condition.clone()),
                        error: error(ResolveField::Condition),
                        oninput: move |event: FormEvent| onedit.call(ResolveEdit::Condition(event.value())),
                    }
                }
                InputControl {
                    id: id(ResolveField::Result),
                    label: t.get(Msg::ClaimReviewResultLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.result.clone()),
                    error: error(ResolveField::Result),
                    oninput: move |event: FormEvent| onedit.call(ResolveEdit::Result(event.value())),
                }
                EvidenceGroup {
                    id: id(ResolveField::Evidence),
                    selected: draft.evidence.clone(),
                    materials: materials.clone(),
                    error: error(ResolveField::Evidence),
                    onedit: move |(material_id, version, on)| {
                        onedit.call(ResolveEdit::Evidence { material_id, version, on })
                    },
                }
            }
        }
    }
}

/// The "Resolve this objection" form of one objection on the frame's state.
/// It stays mounted for a finished objection (so a resolution that just
/// confirmed still says so and lands) but is offered only while the objection
/// can still be resolved.
#[component]
pub(crate) fn ResolveObjectionForm(
    data: Rc<TopicWorkbenchWire>,
    objection_id: Uuid,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = record_anchor("resolve-objection", &objection_id);
    let form = use_form(
        frame.workbench_forms.resolve,
        objection_id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ObjectionCtx {
        data: data.clone(),
        target: objection_id,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    // A finished objection is not resolved again, but a resolution whose
    // answer is still unknown stays where the member can confirm it: a read
    // that already shows it must not take the form (and its message) away.
    let offered = form.slot.model.read().unsettled()
        || find_objection(&data, objection_id).is_some_and(|(_, objection)| {
            objection.status == crate::machine_text::OBJECTION_REVIEWING
                || objection.status == crate::machine_text::OBJECTION_UNRESOLVED
        });
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ResolveObjectionOpen,
            outcome: Msg::OutcomeResolutionRecorded,
            offered,
            on_demand,
            data: data.clone(),
            ResolveObjectionFormView {
                base,
                draft,
                issues,
                status,
                busy,
                materials: data.materials.clone(),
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

    use ideapot_wire::workbench::WorkbenchCommandWire;

    const OBJECTION: u128 = 2;

    /// A claim with one objection at `version`, the claim itself at `claim_version`.
    fn read(status: &str, version: u64, claim_version: u64) -> ObjectionCtx {
        let mut claim = fixtures::claim(1, claim_version);
        claim.evidence = vec![
            MaterialCitationWire {
                material_id: Uuid::from_u128(5),
                version: 2,
            },
            MaterialCitationWire {
                material_id: Uuid::from_u128(6),
                version: 1,
            },
        ];
        claim.objections = vec![ObjectionWire {
            status: status.into(),
            ..fixtures::objection(OBJECTION, version)
        }];
        let mut data = fixtures::topic_data(vec![claim]);
        data.materials = vec![fixtures::material(5, "Memo", 2)];
        ObjectionCtx {
            data: Rc::new(data),
            target: Uuid::from_u128(OBJECTION),
        }
    }

    fn memo(version: u64) -> MaterialCitationWire {
        MaterialCitationWire {
            material_id: Uuid::from_u128(5),
            version,
        }
    }

    fn resolve_fields(issues: &Issues<ResolveField>) -> Vec<ResolveField> {
        [
            ResolveField::Resolution,
            ResolveField::KnownReason,
            ResolveField::State,
            ResolveField::Condition,
            ResolveField::Result,
            ResolveField::Evidence,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    fn resolution(token: &str) -> ResolveDraft {
        ResolveDraft {
            objection_id: Uuid::from_u128(OBJECTION),
            version: 3,
            claim_version: 2,
            resolution: token.into(),
            ..ResolveDraft::default()
        }
    }

    // ── The rules ──

    #[test]
    fn raise_requires_an_objection_reason_and_maintaining_never_invents_one() {
        let blank = RaiseDraft {
            claim_id: Uuid::from_u128(1),
            version: 2,
            reason: "  ".into(),
            ..RaiseDraft::default()
        };
        let issues = raise_validate(&blank);
        assert_eq!(
            issues
                .first()
                .map(|issue| (issue.field, issue.message.clone())),
            Some((RaiseField::Reason, Msg::ObjectionReasonRequired))
        );
        assert_eq!(issues.len(), 1);
        assert!(raise_validate(&RaiseDraft {
            reason: "It contradicts the memo".into(),
            ..blank.clone()
        })
        .is_empty());

        // The claim alone, or one of its citations as the evidence in question.
        let cites = |target: &str| {
            let WorkbenchActionWire::RaiseObjection { cited_evidence, .. } =
                raise_action(&RaiseDraft {
                    target: target.into(),
                    ..blank.clone()
                })
            else {
                panic!("a raise request");
            };
            cited_evidence
        };
        assert_eq!(cites(""), None);
        assert_eq!(cites(crate::machine_text::CLAIM_ONLY), None);
        let token = citation_token(&memo(2));
        assert_eq!(cites(&token), Some(memo(2)));

        // Maintaining has no rule of its own and never invents a reason.
        let mut maintaining = MaintainDraft {
            objection_id: Uuid::from_u128(OBJECTION),
            version: 3,
            known_reason: "  ".into(),
        };
        assert!(MaintainSpec::validate(&maintaining).is_empty());
        let WorkbenchActionWire::MaintainObjection { known_reason, .. } =
            maintain_action(&maintaining)
        else {
            panic!("a maintain request");
        };
        assert_eq!(known_reason, None);
        maintaining.known_reason = "The memo is dated".into();
        let WorkbenchActionWire::MaintainObjection { known_reason, .. } =
            maintain_action(&maintaining)
        else {
            panic!("a maintain request");
        };
        assert_eq!(known_reason.as_deref(), Some("The memo is dated"));
    }

    #[test]
    fn resolve_validation_lists_acceptance_issues_only_when_accepted() {
        // No resolution chosen: that one.
        assert_eq!(
            resolve_fields(&resolve_validate(&resolution(""))),
            [ResolveField::Resolution]
        );
        // Accepted with nothing: the three acceptance fields, in screen order.
        let issues = resolve_validate(&resolution(crate::machine_text::RESOLUTION_ACCEPTED));
        assert_eq!(
            resolve_fields(&issues),
            [
                ResolveField::State,
                ResolveField::Result,
                ResolveField::Evidence
            ]
        );
        assert_eq!(
            issues.message_of(ResolveField::Evidence),
            Some(&Msg::AcceptanceEvidenceRequired)
        );
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(ResolveField::State)
        );
        // The same empty acceptance fields are nobody's problem otherwise.
        for other in [
            crate::machine_text::RESOLUTION_REJECTED,
            crate::machine_text::RESOLUTION_UNRESOLVED,
        ] {
            assert!(resolve_validate(&resolution(other)).is_empty(), "{other}");
        }
        // A complete acceptance has none.
        let mut complete = resolution(crate::machine_text::RESOLUTION_ACCEPTED);
        complete.state = crate::machine_text::UNCERTAINTY.into();
        complete.result = "Kept".into();
        complete.evidence = vec![memo(2)];
        assert!(resolve_validate(&complete).is_empty());
    }

    #[test]
    fn a_resolution_sends_the_pinned_objection_and_claim_versions() {
        // Untouched, the draft is the read; the first edit pins both versions.
        let mut model = FormModel::<ResolveSpec>::default();
        let first = read("Reviewing", 3, 2);
        assert_eq!(model.shown(&first).version, 3);
        model.pin(&first);
        model.edit(ResolveEdit::Resolution(
            crate::machine_text::RESOLUTION_REJECTED.into(),
        ));
        // A newer read does not move the pinned versions.
        let newer = read("Reviewing", 4, 3);
        let shown = model.shown(&newer);
        assert_eq!((shown.version, shown.claim_version), (3, 2));
        let Submission::Send(request) = model.submit(Uuid::from_u128(9)) else {
            panic!("a resolve request");
        };
        let WorkbenchCommandWire {
            action:
                WorkbenchActionWire::ResolveObjection {
                    version,
                    claim_version,
                    status,
                    ..
                },
            ..
        } = *request
        else {
            panic!("a resolve request");
        };
        assert_eq!(
            (version, claim_version, status.as_str()),
            (3, 2, "Rejected")
        );
    }

    #[test]
    fn a_rejected_resolution_sends_none_of_the_hidden_acceptance_fields() {
        let mut hidden = resolution(crate::machine_text::RESOLUTION_REJECTED);
        hidden.state = crate::machine_text::UNCERTAINTY.into();
        hidden.condition = "when it ends".into();
        hidden.result = "Kept".into();
        hidden.evidence = vec![memo(2)];
        let WorkbenchActionWire::ResolveObjection {
            state,
            evidence,
            condition,
            result,
            ..
        } = resolve_action(&hidden)
        else {
            panic!("a resolve request");
        };
        assert!(state.is_empty() && result.is_empty() && evidence.is_empty());
        assert_eq!(condition, None);

        // Positive control: accepted, the same values go.
        hidden.resolution = crate::machine_text::RESOLUTION_ACCEPTED.into();
        let WorkbenchActionWire::ResolveObjection {
            state,
            evidence,
            result,
            condition,
            ..
        } = resolve_action(&hidden)
        else {
            panic!("a resolve request");
        };
        assert_eq!(state, crate::machine_text::UNCERTAINTY);
        assert_eq!(result, "Kept");
        assert_eq!(evidence, vec![memo(2)]);
        assert_eq!(
            condition, None,
            "the condition is a conditional assumption's"
        );
        hidden.state = crate::machine_text::CONDITIONAL_ASSUMPTION.into();
        let WorkbenchActionWire::ResolveObjection { condition, .. } = resolve_action(&hidden)
        else {
            panic!("a resolve request");
        };
        assert_eq!(condition.as_deref(), Some("when it ends"));
    }

    #[test]
    fn leaving_accepted_clears_the_acceptance_problems_and_the_count_follows() {
        let mut model = FormModel::<ResolveSpec> {
            draft: resolution(crate::machine_text::RESOLUTION_ACCEPTED),
            ..FormModel::default()
        };
        assert_eq!(
            model.submit(Uuid::from_u128(9)),
            Submission::Invalid(ResolveField::State)
        );
        assert_eq!(model.status, Some(FormStatus::Invalid(3)));
        // A problem of a field that is still drawn stays; the count follows.
        model.edit(ResolveEdit::State(crate::machine_text::UNCERTAINTY.into()));
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        model.edit(ResolveEdit::Resolution(
            crate::machine_text::RESOLUTION_ACCEPTED.into(),
        ));
        assert_eq!(
            resolve_fields(&model.issues),
            [ResolveField::Result, ResolveField::Evidence]
        );
        // Rejected: nothing of acceptance applies any more, so no summary stays.
        model.edit(ResolveEdit::Resolution(
            crate::machine_text::RESOLUTION_REJECTED.into(),
        ));
        assert!(model.issues.is_empty());
        assert_eq!(model.status, None, "no summary once nothing is left");
    }

    // ── The forms as drawn ──

    #[derive(Clone, PartialEq)]
    struct Shown {
        draft: ResolveDraft,
        issues: Vec<Issue<ResolveField>>,
        status: Option<FormStatus>,
        materials: Vec<MaterialWire>,
    }

    #[component]
    fn ResolveHarness(shown: Shown) -> Element {
        rsx! {
            ResolveObjectionFormView {
                base: "resolve-objection-2".to_owned(),
                draft: shown.draft,
                issues: Issues::new(shown.issues),
                status: shown.status,
                busy: false,
                materials: shown.materials,
            }
        }
    }

    fn render_resolve(shown: Shown) -> String {
        let mut vdom = VirtualDom::new_with_props(ResolveHarness, ResolveHarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn shown(draft: ResolveDraft) -> Shown {
        Shown {
            draft,
            issues: vec![],
            status: None,
            materials: vec![fixtures::material(5, "Memo", 2)],
        }
    }

    #[test]
    fn acceptance_fields_render_only_for_accepted() {
        for token in [
            "",
            crate::machine_text::RESOLUTION_UNRESOLVED,
            crate::machine_text::RESOLUTION_REJECTED,
        ] {
            let html = render_resolve(shown(resolution(token)));
            for absent in [
                "Verification state",
                "Review result",
                "Readable evidence",
                "Confirmation condition",
                "every topic member can see",
            ] {
                assert!(!html.contains(absent), "{token:?}: {absent}: {html}");
            }
            // What every resolution shows.
            for present in ["Resolution", "Known reason", "not team consensus"] {
                assert!(html.contains(present), "{token:?}: {present}: {html}");
            }
        }
        // Positive control: accepted, the review that corrects the claim's state.
        let html = render_resolve(shown(resolution(crate::machine_text::RESOLUTION_ACCEPTED)));
        for label in [
            "Verification state",
            "Review result",
            "Readable evidence",
            "every topic member can see",
            "Memo v2",
        ] {
            assert!(html.contains(label), "{label}: {html}");
        }
        // The condition only for a conditional assumption.
        assert!(!html.contains("Confirmation condition"), "{html}");
        let mut conditional = resolution(crate::machine_text::RESOLUTION_ACCEPTED);
        conditional.state = crate::machine_text::CONDITIONAL_ASSUMPTION.into();
        let html = render_resolve(shown(conditional));
        assert!(html.contains("Confirmation condition"), "{html}");
        // And a resolution never offers citations of client statements.
        assert!(!html.contains("Client statements"), "{html}");
        assert!(!html.contains("Claim body"), "{html}");
        // In screen order: resolution, known reason, then the acceptance fields.
        let at = |id: &str| html.find(id).unwrap_or_else(|| panic!("{id}: {html}"));
        assert!(
            at("id=\"resolve-objection-2-resolution\"")
                < at("id=\"resolve-objection-2-known-reason\"")
                && at("id=\"resolve-objection-2-known-reason\"")
                    < at("id=\"resolve-objection-2-state\"")
                && at("id=\"resolve-objection-2-state\"") < at("id=\"resolve-objection-2-result\"")
                && at("id=\"resolve-objection-2-result\"")
                    < at("id=\"resolve-objection-2-evidence\""),
            "{html}"
        );
    }

    #[test]
    fn the_resolve_form_renders_errors_linked_to_their_controls() {
        let mut with_errors = shown(resolution(crate::machine_text::RESOLUTION_ACCEPTED));
        with_errors.issues = vec![
            Issue {
                field: ResolveField::State,
                message: Msg::ClaimStateRequired,
            },
            Issue {
                field: ResolveField::Evidence,
                message: Msg::AcceptanceEvidenceRequired,
            },
        ];
        with_errors.status = Some(FormStatus::Invalid(2));
        let html = render_resolve(with_errors);
        let form = &html[html.find("<form").expect("form")..];
        let form = &form[..form.find('>').expect("form end")];
        assert!(form.contains("novalidate"), "{html}");
        assert!(form.contains("aria-label=\"Resolve objection\""), "{html}");
        assert!(
            form.contains("aria-describedby=\"resolve-objection-2-status\""),
            "{html}"
        );
        let group = &html[html
            .find("<fieldset id=\"resolve-objection-2-evidence\"")
            .expect("group")..];
        let group = &group[..group.find('>').expect("group end")];
        assert!(group.contains("aria-invalid=\"true\""), "{group}");
        assert!(group.contains("tabindex=\"-1\""), "{group}");
        assert!(
            html.contains("<p id=\"resolve-objection-2-evidence-error\" class=\"input-control__error\">Accepting an objection requires readable evidence</p>"),
            "{html}"
        );
        assert!(
            html.contains("<span>Not submitted: 2 fields need attention.</span>"),
            "{html}"
        );
        assert_eq!(html.matches("role=\"alert\"").count(), 1, "{html}");
    }

    #[derive(Clone, PartialEq)]
    struct RaiseShown {
        draft: RaiseDraft,
        issues: Vec<Issue<RaiseField>>,
        status: Option<FormStatus>,
    }

    #[component]
    fn RaiseHarness(shown: RaiseShown) -> Element {
        rsx! {
            RaiseObjectionFormView {
                base: "raise-objection-1".to_owned(),
                draft: shown.draft,
                issues: Issues::new(shown.issues),
                status: shown.status,
                busy: false,
                claim_body: "A disputed claim".to_owned(),
                citations: vec![(citation_token(&memo(2)), "Memo v2".to_owned())],
            }
        }
    }

    fn render_raise(shown: RaiseShown) -> String {
        let mut vdom = VirtualDom::new_with_props(RaiseHarness, RaiseHarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_raise_form_offers_the_claim_alone_and_each_citation_and_links_its_reason() {
        let draft = RaiseDraft {
            claim_id: Uuid::from_u128(1),
            version: 2,
            ..RaiseDraft::default()
        };
        let html = render_raise(RaiseShown {
            draft: draft.clone(),
            issues: vec![],
            status: None,
        });
        assert!(
            html.contains("Target claim: A disputed claim · version 2"),
            "{html}"
        );
        assert!(
            html.contains("Audience: Topic members. Your objection and reason"),
            "{html}"
        );
        // Nothing is chosen implicitly: the placeholder is selected, then the
        // claim alone, then the claim's citation by its token.
        assert!(
            html.contains("<option value=\"\" selected=true>Choose explicitly"),
            "{html}"
        );
        assert!(
            html.contains("<option value=\"claim-only\">Claim only (no citation target)</option>"),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                "<option value=\"{}\">Memo v2</option>",
                shown_token(&citation_token(&memo(2)))
            )),
            "{html}"
        );
        assert!(!html.contains("aria-invalid"), "{html}");
        assert!(!html.contains("role=\"alert\""), "{html}");

        let html = render_raise(RaiseShown {
            draft,
            issues: vec![Issue {
                field: RaiseField::Reason,
                message: Msg::ObjectionReasonRequired,
            }],
            status: Some(FormStatus::Invalid(1)),
        });
        let reason = &html[html
            .find("<textarea id=\"raise-objection-1-reason\"")
            .expect("reason")..];
        let reason = &reason[..reason.find('>').expect("reason end")];
        assert!(reason.contains("aria-invalid=\"true\""), "{reason}");
        assert!(
            reason.contains("aria-describedby=\"raise-objection-1-reason-error\""),
            "{reason}"
        );
        assert!(
            html.contains("<p id=\"raise-objection-1-reason-error\" class=\"input-control__error\">An objection reason is required</p>"),
            "{html}"
        );
        assert!(
            html.contains("<span>Not submitted: 1 field needs attention.</span>"),
            "{html}"
        );
    }

    #[test]
    fn the_maintain_form_has_one_optional_field_and_no_summary_without_problems() {
        #[component]
        fn MaintainHarness() -> Element {
            rsx! {
                MaintainObjectionFormView {
                    base: "maintain-objection-2".to_owned(),
                    draft: MaintainDraft::default(),
                    issues: Issues::none(),
                    status: None,
                    busy: false,
                }
            }
        }
        let mut vdom = VirtualDom::new(MaintainHarness);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(html.contains("aria-label=\"Maintain objection\""), "{html}");
        assert!(html.contains(">Maintain objection</button>"), "{html}");
        assert!(
            html.contains("id=\"maintain-objection-2-known-reason\""),
            "{html}"
        );
        assert!(
            html.contains("Known reason is optional; unknown motives are never inferred."),
            "{html}"
        );
        assert!(
            html.contains("Records an explicit action, not team consensus."),
            "{html}"
        );
        assert!(
            !html.contains("aria-invalid") && !html.contains("role=\"alert\""),
            "{html}"
        );
    }

    // ── The server's refusals, tied to a field ──

    #[test]
    fn what_only_the_server_can_judge_is_tied_to_its_field_by_its_code() {
        use crate::test_support::refusal;
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        assert_eq!(
            ResolveSpec::server_field(refusal(C::ObjectionEvidenceNotVisible)),
            Some(ResolveField::Evidence)
        );
        assert_eq!(
            ResolveSpec::server_field(refusal(C::Choose {
                field: F::Resolution
            })),
            Some(ResolveField::Resolution)
        );
        assert_eq!(
            RaiseSpec::server_field(refusal(C::ObjectionEvidenceNotCited)),
            Some(RaiseField::Target)
        );
        assert_eq!(
            RaiseSpec::server_field(refusal(C::Required {
                field: F::ObjectionReason
            })),
            Some(RaiseField::Reason)
        );
        // The citations of client statements are the review's, not a resolution's.
        assert_eq!(
            ResolveSpec::server_field(refusal(C::TooManyClientStatements)),
            None
        );
        // A position already maintained names no field: the status line says it.
        assert_eq!(
            MaintainSpec::server_field(refusal(C::ObjectionPositionMaintained)),
            None
        );
    }

    fn linked(html: &str, id: &str, message: &str) -> bool {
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

    /// Whether the refusal of `code` shows on the rendered raise or resolve
    /// form, on its field's control (or group), as the catalog words it.
    pub(crate) fn server_code_is_linked(code: ideapot_wire::MessageCodeWire) -> bool {
        let refusal = crate::test_support::refusal(code);
        let message = crate::test_support::said(code);
        let mut linked_anywhere = false;
        if let Some(field) = RaiseSpec::server_field(refusal) {
            let html = render_raise(RaiseShown {
                draft: RaiseDraft::default(),
                issues: vec![Issue {
                    field,
                    message: Msg::Refused(refusal),
                }],
                status: Some(FormStatus::Rejected(refusal)),
            });
            linked_anywhere |= linked(
                &html,
                &RaiseSpec::field_id(field, "raise-objection-1"),
                &message,
            );
        }
        if let Some(field) = ResolveSpec::server_field(refusal) {
            let mut with_error = shown(ResolveDraft {
                state: crate::machine_text::CONDITIONAL_ASSUMPTION.into(),
                ..resolution(crate::machine_text::RESOLUTION_ACCEPTED)
            });
            with_error.issues = vec![Issue {
                field,
                message: Msg::Refused(refusal),
            }];
            with_error.status = Some(FormStatus::Rejected(refusal));
            let html = render_resolve(with_error);
            linked_anywhere |= linked(
                &html,
                &ResolveSpec::field_id(field, "resolve-objection-2"),
                &message,
            );
        }
        linked_anywhere
    }

    #[test]
    fn every_mapped_objection_refusal_is_linked_on_the_rendered_form() {
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        let mut checked = 0;
        for code in C::SAMPLES.iter().copied().chain([
            C::Required {
                field: F::ObjectionReason,
            },
            C::Choose {
                field: F::Resolution,
            },
            C::Required {
                field: F::ReviewResult,
            },
            C::Required {
                field: F::ConfirmationCondition,
            },
        ]) {
            let refusal = crate::test_support::refusal(code);
            if RaiseSpec::server_field(refusal).is_some()
                || ResolveSpec::server_field(refusal).is_some()
            {
                assert!(server_code_is_linked(code), "{code:?}");
                checked += 1;
            }
        }
        assert!(checked >= 9, "{checked}");
        // Positive control of the check itself: a code no field takes is not.
        assert!(!server_code_is_linked(C::Required { field: F::Purpose }));
    }

    // ── The disclosure on the frame ──

    #[component]
    fn FormsHarness(status: String, unknown: bool) -> Element {
        let ctx = read(&status, 3, 2);
        let frame = crate::test_support::provide_frame(&ctx.data);
        use_hook(|| {
            if unknown {
                // The resolution's answer was lost: its request is retained
                // and the status line says so.
                let slot = frame
                    .workbench_forms
                    .resolve
                    .slot(Uuid::from_u128(OBJECTION));
                let mut model = slot.model;
                model.write().retry.unknown = true;
                model.write().status = Some(FormStatus::Unknown);
            }
        });
        rsx! {
            ResolveObjectionForm {
                data: ctx.data.clone(),
                objection_id: Uuid::from_u128(OBJECTION),
                reload_generation: 0,
            }
        }
    }

    #[test]
    fn an_objection_that_can_still_be_resolved_has_the_button_and_a_finished_one_has_neither() {
        let draw = |status: &str, unknown: bool| {
            let mut vdom = VirtualDom::new_with_props(
                FormsHarness,
                FormsHarnessProps {
                    status: status.to_owned(),
                    unknown,
                },
            );
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        for status in ["Reviewing", "Unresolved"] {
            let html = draw(status, false);
            assert!(
                html.contains(">Resolve this objection</button>"),
                "{status}: {html}"
            );
            assert!(
                html.contains("aria-controls=\"resolve-objection-000000000002-form\""),
                "{status}: {html}"
            );
            assert!(html.contains("aria-label=\"Resolve objection\""), "{html}");
        }
        for status in ["Accepted", "Rejected"] {
            let html = draw(status, false);
            assert!(!html.contains("Resolve this objection"), "{status}: {html}");
            assert!(
                !html.contains("aria-label=\"Resolve objection\""),
                "{status}: {html}"
            );
            // The same finished objection whose resolution has an unknown
            // outcome keeps the recovery form: the member can still submit it
            // unchanged to confirm it, and the message stays.
            let html = draw(status, true);
            assert!(
                html.contains(">Resolve this objection</button>"),
                "{status}: {html}"
            );
            assert!(
                html.contains("aria-label=\"Resolve objection\""),
                "{status}: {html}"
            );
            assert!(html.contains("Outcome unknown"), "{status}: {html}");
        }
    }

    #[test]
    fn a_citation_choice_shows_a_pseudonym_and_round_trips_through_the_offered_tokens() {
        let citation = memo(7);
        let token = citation_token(&citation);
        // The page shows the material's pseudonym and the version, never an
        // identifier; the draft keeps the token and the command carries it.
        let shown = shown_token(&token);
        assert_eq!(shown, "material-000000000005-v7");
        assert!(
            !shown.contains(&citation.material_id.to_string()),
            "{shown}"
        );
        let offered = vec![
            crate::machine_text::CLAIM_ONLY.to_owned(),
            token.clone(),
            citation_token(&memo(8)),
        ];
        assert_eq!(chosen_token(&offered, &shown), token);
        assert_eq!(
            chosen_token(&offered, &shown_token(&offered[2])),
            offered[2]
        );
        let chosen = RaiseDraft {
            claim_id: Uuid::from_u128(1),
            version: 3,
            target: chosen_token(&offered, &shown),
            reason: "Why".into(),
        };
        let WorkbenchActionWire::RaiseObjection { cited_evidence, .. } = raise_action(&chosen)
        else {
            panic!("an objection is raised");
        };
        assert_eq!(cited_evidence, Some(citation.clone()));
        // The claim alone shows as it is and is offered as it is.
        assert_eq!(shown_token(crate::machine_text::CLAIM_ONLY), "claim-only");
        assert_eq!(chosen_token(&offered, "claim-only"), "claim-only");
        // A value the form did not offer (the placeholder, a token, another
        // material) is no choice.
        for unoffered in ["", token.as_str(), "material-000000000009-v1"] {
            assert_eq!(chosen_token(&offered, unoffered), "", "{unoffered}");
        }
    }

    /// The token of a citation of material `n` at version `version`.
    fn token_of(n: u128, version: u64) -> String {
        citation_token(&MaterialCitationWire {
            material_id: Uuid::from_u128(n),
            version,
        })
    }

    #[test]
    fn two_citations_sharing_a_value_are_offered_under_distinct_values_that_name_their_own() {
        // Two materials whose ids end in the same 12 hex digits, cited at the
        // same version.
        let (first, second) = (token_of((1 << 100) | 9, 1), token_of((2 << 100) | 9, 1));
        let offered = vec![
            crate::machine_text::CLAIM_ONLY.to_owned(),
            first.clone(),
            second.clone(),
        ];
        let values = token_values(&offered);
        assert_eq!(
            values,
            [
                "claim-only",
                "material-000000000009-v1",
                "material-000000000009-v1-2"
            ]
        );
        // Choosing an option names the citation it was offered for, never the
        // other: the command carries that material.
        for (value, token) in values.iter().zip(&offered) {
            assert_eq!(&chosen_token(&offered, value), token);
            assert_eq!(&shown_target(&offered, token), value);
            assert!(!value.contains(&Uuid::from_u128((2 << 100) | 9).to_string()));
        }
        let draft = |target: String| RaiseDraft {
            claim_id: Uuid::from_u128(1),
            version: 1,
            target,
            reason: "Why".into(),
        };
        let WorkbenchActionWire::RaiseObjection {
            cited_evidence: cited,
            ..
        } = raise_action(&draft(chosen_token(&offered, &values[2])))
        else {
            panic!("an objection is raised");
        };
        assert_eq!(cited, cited_evidence(&second));
    }

    #[test]
    fn a_selection_follows_its_citation_when_the_offered_ones_are_reordered_or_one_is_gone() {
        let (first, second) = (token_of((1 << 100) | 9, 1), token_of((2 << 100) | 9, 1));
        let both = vec![first.clone(), second.clone()];
        let reordered = vec![second.clone(), first.clone()];
        assert_eq!(
            chosen_token(&reordered, &shown_target(&reordered, &second)),
            second
        );
        assert_ne!(
            shown_target(&both, &second),
            shown_target(&reordered, &second)
        );
        // The citation is gone: no option stands for the draft, and the other
        // citation's value is never shown for it.
        let gone = vec![first.clone()];
        assert_eq!(shown_target(&gone, &second), "");
        assert_eq!(chosen_token(&gone, &shown_target(&both, &second)), "");
        // Nothing chosen shows the placeholder.
        assert_eq!(shown_target(&both, ""), "");
    }

    #[test]
    fn a_cited_evidence_token_round_trips_and_a_malformed_one_names_the_claim_alone() {
        let citation = memo(7);
        assert_eq!(cited_evidence(&citation_token(&citation)), Some(citation));
        for malformed in [
            "",
            "claim-only",
            "x:1",
            &format!("{}:x", Uuid::from_u128(5)),
        ] {
            assert_eq!(cited_evidence(malformed), None, "{malformed}");
        }
    }
}
