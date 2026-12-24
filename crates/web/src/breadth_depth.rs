//! The AI breadth and depth check of the private panel: the opener, the
//! optional-areas form on the shared form behaviour (every problem of every
//! area row at once, the first one taking the focus), and the owner's stored
//! results. A result is a `section`, never an `article`, so it is not counted
//! as a Q&A turn. The form's state and its request are the topic frame's
//! ([`CheckForms`]): a draft, a retained request or a request in flight
//! outlives a move between the screens and the panel's closing.

use std::collections::{BTreeMap, BTreeSet};

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AiSessionWire, AreaImportanceWire, BreadthDepthCheckRequestWire, BreadthDepthCheckWire,
    CheckAreaRequestWire, CheckAreaWire, CoverageLevelWire,
};

use crate::assistant_forms::SessionCtx;
use crate::command::Command;
use crate::controls::{
    ActionControl, ActionKind, ChoiceGroup, FeedbackMessage, InputControl, RadioOption, Tone,
};
use crate::form::{
    record_anchor, use_form, use_form_store, FormDisclosure, FormRequest, FormShell, FormSpec,
    FormStatus, FormStore, Issue, Issues, Landing, LandingReads, ProgressShown,
};
use crate::i18n::{use_text, Msg};
use crate::key_questions::{KeyQuestionProposals, KeyQuestionReviewSpec};
use crate::private_facilitator::budget_stop;
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;

const MAX_AREAS: usize = 5;
const MAX_AREA_CHARS: usize = 80;
/// The id base of the check's form (its opener is `{base}-toggle`).
const BASE: &str = "breadth-depth";

// ── The request ───────────────────────────────────────────────────────────

impl Command for BreadthDepthCheckRequestWire {
    fn command_id(&self) -> Uuid {
        Uuid::parse_str(&self.command_id).unwrap_or_else(|_| Uuid::nil())
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self {
            command_id: command_id.to_string(),
            ..self
        }
    }
}

/// The check a confirmed request made: the last check of the response (a
/// retained command is only ever sent again with the same areas, and the
/// form refuses another input while its outcome is unknown, so it is the same
/// command's check). The nil id when the response holds none.
pub(crate) fn recorded_check(session: &AiSessionWire) -> Uuid {
    session
        .breadth_depth_checks
        .last()
        .and_then(|check| Uuid::parse_str(&check.check_id).ok())
        .unwrap_or_else(Uuid::nil)
}

impl FormRequest for BreadthDepthCheckRequestWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        self.send_reporting(|_| {}).await
    }

    /// The answer is the check's progress stream: each stage the check
    /// enters is reported as it arrives.
    async fn send_reporting(
        self,
        report: impl FnMut(ProgressShown) + 'static,
    ) -> Result<Uuid, ServerFnError> {
        let stream = crate::routes::check_topic_breadth_depth(self).await?;
        check_made(stream, report).await
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::BreadthCheck { id: *recorded })
    }
}

/// The check the stream of a check request recorded, each stage it entered
/// told to `report` on the way. A stream that ends without its outcome is an
/// unknown one: the form keeps the same request to confirm it.
pub(crate) async fn check_made(
    stream: dioxus::fullstack::ByteStream,
    report: impl FnMut(ProgressShown),
) -> Result<Uuid, ServerFnError> {
    let session = crate::job_progress::read_job_reporting(stream, report).await?;
    Ok(recorded_check(&session))
}

// ── The form ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AreaDraft {
    pub(crate) uid: u32,
    pub(crate) label: String,
    pub(crate) high: bool,
}

/// The areas the member is naming. The session is pinned at every touch, so
/// the same areas are the same command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BreadthDraft {
    pub(crate) session_id: String,
    pub(crate) areas: Vec<AreaDraft>,
    pub(crate) next_uid: u32,
}

/// The fields of the form: the area rows, in the order the screen draws them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BreadthField {
    Area(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BreadthEdit {
    Add,
    Remove(u32),
    Label(u32, String),
    High(u32, bool),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BreadthCheckSpec;

impl FormSpec for BreadthCheckSpec {
    type Draft = BreadthDraft;
    type Field = BreadthField;
    type Edit = BreadthEdit;
    type Ctx = SessionCtx;
    type Request = BreadthDepthCheckRequestWire;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &SessionCtx) -> BreadthDraft {
        BreadthDraft {
            session_id: ctx.session_id.clone(),
            ..BreadthDraft::default()
        }
    }

    fn apply(draft: &mut BreadthDraft, edit: BreadthEdit) -> BreadthField {
        let position = |draft: &BreadthDraft, uid: u32| {
            draft
                .areas
                .iter()
                .position(|row| row.uid == uid)
                .unwrap_or(draft.areas.len())
        };
        match edit {
            BreadthEdit::Add => {
                let uid = draft.next_uid;
                draft.next_uid += 1;
                draft.areas.push(AreaDraft {
                    uid,
                    label: String::new(),
                    high: false,
                });
                BreadthField::Area(draft.areas.len() - 1)
            }
            BreadthEdit::Remove(uid) => {
                let index = position(draft, uid);
                draft.areas.retain(|row| row.uid != uid);
                BreadthField::Area(index)
            }
            BreadthEdit::Label(uid, label) => {
                let index = position(draft, uid);
                if let Some(row) = draft.areas.get_mut(index) {
                    row.label = label;
                }
                BreadthField::Area(index)
            }
            BreadthEdit::High(uid, high) => {
                let index = position(draft, uid);
                if let Some(row) = draft.areas.get_mut(index) {
                    row.high = high;
                }
                BreadthField::Area(index)
            }
        }
    }

    /// The server's rules for an area, every row's problem at once so a
    /// mistake never costs a question: a name, a short one, a different one.
    fn validate(draft: &BreadthDraft) -> Issues<BreadthField> {
        let mut seen = BTreeSet::new();
        let mut issues = Vec::new();
        for (index, area) in draft.areas.iter().enumerate() {
            let label = area.label.trim();
            let message = if label.is_empty() {
                Some(Msg::AreaNameRequired { i: index + 1 })
            } else if label.chars().count() > MAX_AREA_CHARS {
                Some(Msg::AreaTooLong)
            } else if !seen.insert(ideapot_wire::normalize_reuse_question(label)) {
                Some(Msg::AreasDistinct)
            } else {
                None
            };
            if let Some(message) = message {
                issues.push(Issue {
                    field: BreadthField::Area(index),
                    message,
                });
            }
        }
        Issues::new(issues)
    }

    /// A removed row renumbers the ones after it, so what was a problem of
    /// a row may no longer be one.
    fn revalidates(_: BreadthField) -> bool {
        true
    }

    fn request(_topic_id: Uuid, draft: &BreadthDraft) -> BreadthDepthCheckRequestWire {
        BreadthDepthCheckRequestWire {
            session_id: draft.session_id.clone(),
            command_id: String::new(),
            areas: draft_request(&draft.areas),
        }
    }

    fn field_id(field: BreadthField, base: &str) -> String {
        let BreadthField::Area(index) = field;
        format!("{base}-area-{}", index + 1)
    }

    /// The server's refusals are general sentences; none belongs to a field.
    fn server_field(_: Rejection) -> Option<BreadthField> {
        None
    }

    fn refresh_pin(draft: &mut BreadthDraft, ctx: &SessionCtx) {
        draft.session_id = ctx.session_id.clone();
    }
}

fn draft_request(areas: &[AreaDraft]) -> Vec<CheckAreaRequestWire> {
    areas
        .iter()
        .map(|area| CheckAreaRequestWire {
            label: area.label.trim().to_owned(),
            importance: if area.high {
                AreaImportanceWire::High
            } else {
                AreaImportanceWire::Normal
            },
        })
        .collect()
}

// ── The frame's stores ────────────────────────────────────────────────────

/// The frame's states of the breadth and depth check form and of every key
/// question review: drafts, problems, status lines, retained requests and the
/// open or closed state outlive a move between screens and the panel's
/// closing, and a coded refusal of the topic clears them all.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct CheckForms {
    pub(crate) breadth: FormStore<BreadthCheckSpec>,
    /// One form per check, by the check's id.
    pub(crate) review: FormStore<KeyQuestionReviewSpec>,
    /// How many questions each review submitted, for its success sentence.
    pub(crate) adopting: Signal<BTreeMap<Uuid, usize>>,
}

/// The stores of the checks' forms, created once per topic by the topic
/// frame; a confirmed submission reads the session again (`revision`).
pub(crate) fn use_check_forms(revision: Signal<u64>) -> CheckForms {
    CheckForms {
        breadth: use_form_store(revision),
        review: use_form_store(revision),
        adopting: use_signal(BTreeMap::new),
    }
}

impl CheckForms {
    /// Whether any of the forms has a request under way.
    pub(crate) fn busy(self) -> bool {
        self.breadth.any_busy() || self.review.any_busy()
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.breadth.reset();
        self.review.reset();
        let mut adopting = self.adopting;
        adopting.set(BTreeMap::new());
    }
}

// ── What the screen draws ─────────────────────────────────────────────────

fn coverage_key(level: Option<CoverageLevelWire>) -> &'static str {
    match level {
        Some(CoverageLevelWire::Covered) => "covered",
        Some(CoverageLevelWire::Shallow) => "shallow",
        Some(CoverageLevelWire::Missing) => "missing",
        None => "unassessed",
    }
}

fn coverage_text(level: Option<CoverageLevelWire>) -> Msg {
    match level {
        Some(CoverageLevelWire::Covered) => Msg::CoverageCovered,
        Some(CoverageLevelWire::Shallow) => Msg::CoverageShallow,
        Some(CoverageLevelWire::Missing) => Msg::CoverageMissing,
        None => Msg::CoverageUnassessed,
    }
}

fn importance_text(area: &CheckAreaWire) -> Msg {
    match (area.requested, area.importance) {
        (false, _) => Msg::ImportanceDefault,
        (true, AreaImportanceWire::High) => Msg::ImportanceHigh,
        (true, AreaImportanceWire::Normal) => Msg::ImportanceNormal,
    }
}

/// The form as drawn: the explanation, the area rows with their own problems
/// and the way to add one; right below the row of `Run check`, the progress
/// line of a check under way (see [`crate::job_progress::ProgressLine`];
/// `waited` is the seconds since the stage arrived), none while the session
/// stops checking, `Run check` keeping one box for both its labels. A
/// refused check says its own sentence; an unknown outcome and the rest say
/// the shared ones.
#[component]
pub(crate) fn BreadthFormView(
    base: String,
    draft: BreadthDraft,
    issues: Issues<BreadthField>,
    status: Option<FormStatus>,
    busy: bool,
    blocked_reason: Option<Msg>,
    #[props(default)] progress: Option<ProgressShown>,
    #[props(default)] waited: u32,
    #[props(default)] onedit: EventHandler<BreadthEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let refused = match &status {
        Some(FormStatus::Rejected(refusal)) => {
            Some(refusal.model_call_failure().unwrap_or(Msg::CheckNotRun))
        }
        _ => None,
    };
    let below_submit = blocked_reason.is_none().then(|| {
        rsx! {
            crate::job_progress::ProgressLine { base: base.clone(), progress, waited }
        }
    });
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::BreadthFormName).into_owned(),
            submit: t.get(Msg::RunCheck).into_owned(),
            working: t.get(Msg::AskWorking).into_owned(),
            busy,
            status: if refused.is_some() { None } else { status },
            blocked_reason: blocked_reason.map(|reason| t.get(reason).into_owned()),
            onsubmit,
            below_submit,
            steady_submit: true,
            p { class: "type-meta", "{t.get(Msg::BreadthHelp)}" }
            ChoiceGroup { id: "{base}-areas", legend: t.get(Msg::AreasLegend).into_owned(),
                for (index, area) in draft.areas.iter().enumerate() {
                    {
                        let n = index + 1;
                        let uid = area.uid;
                        rsx! {
                            div { key: "{uid}", class: "area-row",
                                InputControl {
                                    id: BreadthCheckSpec::field_id(BreadthField::Area(index), &base),
                                    label: t.get(Msg::AreaLabel { i: n }).into_owned(),
                                    value: Some(area.label.clone()),
                                    error: issues
                                        .message_of(BreadthField::Area(index))
                                        .map(|message| t.get(message.clone()).into_owned()),
                                    oninput: move |event: FormEvent| onedit.call(BreadthEdit::Label(uid, event.value())),
                                }
                                ChoiceGroup {
                                    id: "{base}-importance-{n}",
                                    legend: t.get(Msg::ImportanceOf { i: n }).into_owned(),
                                    RadioOption {
                                        id: "{base}-importance-normal-{n}",
                                        name: "{base}-importance-{uid}",
                                        value: "normal",
                                        label: t.get(Msg::AreaNormal).into_owned(),
                                        checked: !area.high,
                                        onchange: move |_| onedit.call(BreadthEdit::High(uid, false)),
                                    }
                                    RadioOption {
                                        id: "{base}-importance-high-{n}",
                                        name: "{base}-importance-{uid}",
                                        value: "high",
                                        label: t.get(Msg::AreaHigh).into_owned(),
                                        checked: area.high,
                                        onchange: move |_| onedit.call(BreadthEdit::High(uid, true)),
                                    }
                                }
                                ActionControl {
                                    id: "{base}-remove-{n}",
                                    label: t.get(Msg::RemoveArea { i: n }).into_owned(),
                                    kind: ActionKind::Secondary,
                                    onclick: move |_| onedit.call(BreadthEdit::Remove(uid)),
                                }
                            }
                        }
                    }
                }
                if draft.areas.len() < MAX_AREAS {
                    div { class: "action-row",
                        ActionControl {
                            id: "{base}-add",
                            label: t.get(Msg::AddArea).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| onedit.call(BreadthEdit::Add),
                        }
                    }
                }
            }
            p { class: "type-meta", "{t.get(Msg::AreasNote)}" }
            if let Some(refused) = refused {
                FeedbackMessage {
                    id: "{base}-status",
                    tone: Tone::Error,
                    text: t.get(refused).into_owned(),
                }
            }
        }
    }
}

/// The owner's stored breadth and depth checks, in ledger order: records of
/// the panel, drawn with its other records and never behind its tools.
#[component]
pub(crate) fn BreadthDepthResults(
    session: AiSessionWire,
    onfollow: EventHandler<String>,
) -> Element {
    rsx! {
        for (index, check) in session.breadth_depth_checks.iter().enumerate() {
            BreadthDepthResult {
                key: "{check.check_id}",
                number: index + 1,
                check: check.clone(),
                onfollow,
            }
        }
    }
}

/// The owner's way to make a breadth and depth check: the opener and form on
/// the frame's state (the results are [`BreadthDepthResults`]). The form is
/// hidden, not unmounted, while closed, so what was typed stays.
#[component]
pub(crate) fn BreadthDepthChecks(topic_id: String) -> Element {
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    let session = (assistant.session)();
    let ctx = SessionCtx {
        session_id: session
            .as_ref()
            .map(|current| current.session_id.clone())
            .unwrap_or_default(),
    };
    let form = use_form(
        assistant.checks.breadth,
        Uuid::nil(),
        topic,
        BASE.to_owned(),
        0,
    );
    let (draft, issues, status, busy) = form.shown(&ctx);
    let progress = form.progress();
    let waited = crate::job_progress::use_waited(progress);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    let Some(current) = session else {
        return rsx! {};
    };
    let stop = budget_stop(&current);
    let sendable = stop.is_none() && !(assistant.pending)();
    let count = current.breadth_depth_checks.len();
    rsx! {
        FormDisclosure {
            base: BASE.to_owned(),
            label: Msg::CheckBreadthDepth,
            outcome: Msg::BreadthReady { n: count },
            offered: true,
            on_demand,
            panel: true,
            blocked_reason: stop.clone(),
            data: LandingReads {
                workbench: None,
                understanding: None,
                agreement: None,
                session: Some(std::rc::Rc::new(current)),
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
            },
            BreadthFormView {
                base: BASE.to_owned(),
                draft,
                issues,
                status,
                busy,
                blocked_reason: stop,
                progress,
                waited,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| {
                    if sendable {
                        submitting.submit(&submit_ctx);
                    }
                },
            }
        }
    }
}

/// One stored check. Nothing here is shared, and nothing is anyone's
/// understanding check. The heading is where the focus lands after the check
/// is made; its id is the check's anchor, never the check's own identifier.
#[component]
pub(crate) fn BreadthDepthResult(
    number: usize,
    check: BreadthDepthCheckWire,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    let anchor = Uuid::parse_str(&check.check_id).map_or_else(
        |_| format!("breadth-depth-check-position-{number}"),
        |id| record_anchor("breadth-depth-check", &id),
    );
    let missing_areas = check
        .areas
        .iter()
        .filter(|area| area.level == Some(CoverageLevelWire::Missing))
        .count();
    let high_missing = check
        .areas
        .iter()
        .filter(|area| {
            area.level == Some(CoverageLevelWire::Missing)
                && area.requested
                && area.importance == AreaImportanceWire::High
        })
        .count();
    let missing_members = check.missing_members.len();
    let scope = try_use_context::<crate::topic_links::AnchorScope>();
    // The related member's reason is on the overview.
    let related_member_href = move |anchor: &str| match &scope {
        Some(scope) => scope.href(anchor),
        None => format!("#{anchor}"),
    };
    let evidence_use = t
        .get(Msg::RecordsUsed {
            perspective: check.records_used.perspective_records,
            materials: check.records_used.materials,
            reasons: check.records_used.related_reasons,
        })
        .into_owned();
    let has_visible_proposals = check
        .proposals
        .as_ref()
        .is_some_and(|p| !p.questions.is_empty());
    rsx! {
        section {
            "aria-labelledby": "{anchor}",
            "data-component": "breadth-depth-check",
            class: "breadth-depth-check",
            h3 { id: "{anchor}", tabindex: "-1", class: "focus-target",
                {t.get(Msg::BreadthCheckHeading { n: number }).into_owned()}
            }
            p { class: "type-meta", "{t.get(Msg::BreadthPrivate)}" }
            crate::ai_output::SharingAnswer { answer: check.answer.clone(), onfollow }
            h4 { "{t.get(Msg::AreasHeading)}" }
            ul { class: "coverage-list",
                for (index, area) in check.areas.iter().enumerate() {
                    li { key: "{index}", "data-coverage": coverage_key(area.level), class: "stack-tight",
                        p { class: "pre-wrap", "{area.label}" }
                        p { "{t.get(coverage_text(area.level))}" }
                        p { "{t.get(importance_text(area))}" }
                        p {
                            if area.requested {
                                "{t.get(Msg::AreaSourceYours)}"
                            } else {
                                "{t.get(Msg::AreaSourceAi)}"
                            }
                        }
                        if let Some(note) = &area.note {
                            p { class: "pre-wrap", {t.get(Msg::AiNote { note: note.clone() }).into_owned()} }
                        }
                    }
                }
            }
            p { {t.get(Msg::MissingAreas { missing: missing_areas, high: high_missing }).into_owned()} }
            div { "data-component": "missing-member-perspectives", class: "missing-perspectives",
                if missing_members > 0 {
                    p { class: "missing-perspectives__symbol", "{t.get(Msg::MissingPerspectives)}" }
                    p { {t.get(Msg::MissingMembersCount { n: missing_members }).into_owned()} }
                    for member in check.missing_members.iter() {
                        a {
                            key: "{member.handle}",
                            class: "link-control",
                            href: "{related_member_href(&ideapot_wire::workbench::related_member_anchor(&member.handle, &[]))}",
                            onclick: {
                                let target = ideapot_wire::workbench::related_member_anchor(&member.handle, &[]);
                                let moves_screen = !related_member_href(&target).starts_with('#');
                                move |event: MouseEvent| {
                                    if !event.modifiers().is_empty() {
                                        return;
                                    }
                                    // A link to another screen moves through the frame, not the document.
                                    if moves_screen {
                                        event.prevent_default();
                                    }
                                    onfollow.call(target.clone())
                                }
                            },
                            {t.get(Msg::ViewParticipation { handle: member.handle.clone() }).into_owned()}
                        }
                    }
                } else if check.records_used.related_reasons > 0 {
                    p { "{t.get(Msg::AllPerspectives)}" }
                } else {
                    p { "{t.get(Msg::NoRelatedMembers)}" }
                }
                p { "{t.get(Msg::BreadthLimits)}" }
                if check.members_changed {
                    p { "{t.get(Msg::MembersChanged)}" }
                }
            }
            if !has_visible_proposals {
                p { class: "type-meta", "{evidence_use}" }
            }
            KeyQuestionProposals {
                number,
                check_id: check.check_id.clone(),
                proposals: check.proposals.clone(),
                evidence_use: has_visible_proposals.then_some(evidence_use),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::context_header::{ContentView, TopicContext};
    use crate::form::tests::{fixtures, session_read};
    use crate::form::{FormModel, Submission};
    use ideapot_wire::{
        AiAnswerWire, JobKindWire, MissingMemberPerspectiveWire, PartialPerspectiveWire,
        ProgressStageWire, RecordsUsedWire,
    };

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn area(
        label: &str,
        requested: bool,
        high: bool,
        level: Option<CoverageLevelWire>,
    ) -> CheckAreaWire {
        CheckAreaWire {
            label: label.into(),
            importance: if high {
                AreaImportanceWire::High
            } else {
                AreaImportanceWire::Normal
            },
            requested,
            level,
            note: level.map(|_| "A note".to_owned()),
        }
    }

    fn check(
        missing: Vec<MissingMemberPerspectiveWire>,
        changed: bool,
        reasons: u32,
    ) -> BreadthDepthCheckWire {
        BreadthDepthCheckWire {
            check_id: id(20).to_string(),
            areas: vec![
                area(
                    "Pilot evidence",
                    true,
                    true,
                    Some(CoverageLevelWire::Missing),
                ),
                area("Rollout", true, false, None),
                area(
                    "Operating cost",
                    false,
                    false,
                    Some(CoverageLevelWire::Shallow),
                ),
                area(
                    "Accessibility",
                    false,
                    false,
                    Some(CoverageLevelWire::Covered),
                ),
            ],
            answer: AiAnswerWire {
                evidence: vec!["e".into()],
                hypotheses: vec![],
                unknowns: vec![],
                inaccessible_evidence_count: 0,
                stale: vec![],
                partial_perspective: PartialPerspectiveWire {
                    input_budget: Some(100),
                    missing: vec![],
                },
                follow_up: None,
            },
            missing_members: missing,
            members_changed: changed,
            records_used: RecordsUsedWire {
                perspective_records: 2,
                materials: 1,
                related_reasons: reasons,
            },
            proposals: None,
        }
    }

    /// The frame's context the checks draw in: the frame state, the live
    /// updates and the topic's header.
    fn provide_context(session: Option<AiSessionWire>) -> crate::topic_frame::TopicFrameState {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        use_context_provider(|| TopicContext {
            facts: Signal::new(None),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(true),
        });
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut slot = frame.assistant.session;
            slot.set(session.clone());
        });
        frame
    }

    #[derive(Clone, PartialEq, Props)]
    struct ResultHarnessProps {
        check: BreadthDepthCheckWire,
    }

    #[component]
    fn ResultHarness(props: ResultHarnessProps) -> Element {
        let _frame = provide_context(None);
        rsx! { BreadthDepthResult { number: 1, check: props.check, onfollow: move |_| {} } }
    }

    fn render_result(check: BreadthDepthCheckWire) -> String {
        render(ResultHarness, ResultHarnessProps { check })
    }

    #[test]
    fn result_orders_its_parts_and_uses_a_section_not_an_article() {
        let html = render_result(check(
            vec![MissingMemberPerspectiveWire {
                handle: "consultant".into(),
            }],
            false,
            2,
        ));
        let anchor = record_anchor("breadth-depth-check", &id(20));
        assert!(!html.contains("<article"), "{html}");
        assert!(html.contains("data-component=\"breadth-depth-check\""));
        assert!(html.contains(&format!("aria-labelledby=\"{anchor}\"")));
        assert!(
            html.contains(&format!("id=\"{anchor}\" tabindex=\"-1\"")),
            "{html}"
        );
        let positions: Vec<usize> = [
            "Breadth and depth check 1",
            "Private to you. Not shared, and not anyone&#39;s understanding check.",
            "Generated content (not verified)",
            "<h4",
            "Missing areas: 1 (1 marked High by you).",
            "Some related members&#39; perspectives are missing.",
            "Related members whose perspective is not in the records you can access: 1.",
            "href=\"#related-member-consultant\"",
            "View consultant&#39;s participation reason",
            "This check uses only records you can access. It is not a complete analysis.",
            "Records used — perspective records: 2, materials: 1, related-member reasons: 2.",
        ]
        .iter()
        .map(|text| html.find(text).unwrap_or_else(|| panic!("{text}\n{html}")))
        .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{positions:?}"
        );
        assert!(
            !html.contains("role="),
            "no live region without a user action"
        );
        assert!(!html.contains("Related members changed"));
        // The symbol of the missing perspectives is drawn by the stylesheet.
        assert!(!html.contains("◐"), "{html}");
        assert!(html.contains("missing-perspectives__symbol"), "{html}");
    }

    #[test]
    fn areas_show_coverage_importance_source_and_unassessed() {
        let html = render_result(check(Vec::new(), false, 2));
        for text in [
            "data-coverage=\"missing\"",
            "data-coverage=\"unassessed\"",
            "data-coverage=\"shallow\"",
            "data-coverage=\"covered\"",
            "Coverage: Missing from the records you can access",
            "Coverage: Not assessed by the AI",
            "Coverage: Covered only briefly",
            "Coverage: Covered in depth",
            "Importance: High",
            "Importance: Normal",
            "Importance: Normal (default — the AI does not rate importance)",
            "Source: Your area",
            "Source: Designated by the AI",
            "AI note: A note",
        ] {
            assert!(html.contains(text), "{text}\n{html}");
        }
        // The unassessed requested area carries no note.
        assert_eq!(html.matches("AI note:").count(), 3);
    }

    #[test]
    fn no_missing_members_distinguishes_everyone_represented_from_no_related_members() {
        let everyone = render_result(check(Vec::new(), false, 2));
        assert!(everyone.contains(
            "Every related member&#39;s perspective appears in the records you can access."
        ));
        assert!(!everyone.contains("href=\"#related-member-"));
        assert!(!everyone.contains("Some related members"));
        let nobody = render_result(check(Vec::new(), false, 0));
        assert!(nobody.contains("No related members are recorded for this topic."));
        assert!(nobody.contains("This check uses only records you can access."));
    }

    #[test]
    fn changed_members_line_appears_only_when_members_changed() {
        let changed = render_result(check(Vec::new(), true, 2));
        assert!(changed.contains(
            "Related members changed since this check. Run a new check for a current view."
        ));
        assert!(!render_result(check(Vec::new(), false, 2)).contains("Related members changed"));
    }

    #[derive(Clone, PartialEq, Props)]
    struct ViewProps {
        draft: BreadthDraft,
        issues: Issues<BreadthField>,
        status: Option<FormStatus>,
        blocked: Option<Msg>,
    }

    #[component]
    fn ViewHarness(props: ViewProps) -> Element {
        rsx! {
            BreadthFormView {
                base: BASE.to_owned(),
                draft: props.draft,
                issues: props.issues,
                status: props.status,
                busy: false,
                blocked_reason: props.blocked,
            }
        }
    }

    fn drafts(labels: &[&str]) -> BreadthDraft {
        BreadthDraft {
            session_id: id(7).to_string(),
            areas: labels
                .iter()
                .enumerate()
                .map(|(uid, label)| AreaDraft {
                    uid: uid as u32,
                    label: (*label).into(),
                    high: false,
                })
                .collect(),
            next_uid: labels.len() as u32,
        }
    }

    fn render_view(
        draft: BreadthDraft,
        issues: Issues<BreadthField>,
        status: Option<FormStatus>,
        blocked: Option<Msg>,
    ) -> String {
        render(
            ViewHarness,
            ViewProps {
                draft,
                issues,
                status,
                blocked,
            },
        )
    }

    #[test]
    fn area_rows_default_to_normal_and_are_numbered() {
        let mut draft = drafts(&["Cost", "Risk"]);
        draft.areas[0].uid = 4;
        draft.areas[1].uid = 9;
        draft.areas[1].high = true;
        let html = render_view(draft, Issues::none(), None, None);
        for text in [
            "Area 1",
            "Area 2",
            "Importance of area 1",
            "Importance of area 2",
            "Remove area 1",
            "Remove area 2",
        ] {
            assert!(html.contains(text), "{text}\n{html}");
        }
        assert_eq!(html.matches("type=\"radio\"").count(), 4);
        // Exactly one radio per row is checked: Normal for row 1, High for row 2.
        assert_eq!(html.matches("checked").count(), 2, "{html}");
        assert!(
            html.contains("name=\"breadth-depth-importance-4\""),
            "{html}"
        );
        let first = html.split("Importance of area 2").next().unwrap();
        assert!(first.contains("id=\"breadth-depth-importance-normal-1\""));
        // The only live region is the progress line's, empty: nothing is under way.
        assert_eq!(html.matches("role=").count(), 1, "{html}");
        assert!(html.contains(IDLE_LINE), "{html}");
    }

    fn typed(labels: &[&str]) -> FormModel<BreadthCheckSpec> {
        let mut model = FormModel::<BreadthCheckSpec>::default();
        model.pin(&SessionCtx {
            session_id: id(7).to_string(),
        });
        for _ in labels {
            model.edit(BreadthEdit::Add);
        }
        for (uid, label) in labels.iter().enumerate() {
            model.edit(BreadthEdit::Label(uid as u32, (*label).into()));
        }
        model
    }

    fn messages(model: &FormModel<BreadthCheckSpec>) -> Vec<(BreadthField, Msg)> {
        model
            .issues
            .clone()
            .into_vec()
            .into_iter()
            .map(|issue| (issue.field, issue.message))
            .collect()
    }

    #[test]
    fn every_area_problem_is_reported_on_its_own_row() {
        let mut model = typed(&["", "  "]);
        assert_eq!(
            model.submit(id(7)),
            Submission::Invalid(BreadthField::Area(0))
        );
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        assert_eq!(
            messages(&model),
            vec![
                (BreadthField::Area(0), Msg::AreaNameRequired { i: 1 }),
                (BreadthField::Area(1), Msg::AreaNameRequired { i: 2 }),
            ]
        );
        // Nothing was retained or sent.
        assert!(model.retry.request.is_none());
        // Positive control: named areas are sent, and none is also valid.
        let mut model = typed(&["Cost", "Risk"]);
        assert!(matches!(model.submit(id(7)), Submission::Send(_)));
        let mut model = typed(&[]);
        assert!(matches!(model.submit(id(7)), Submission::Send(_)));
    }

    #[test]
    fn a_duplicate_name_is_reported_on_the_later_area() {
        let mut model = typed(&["Cost", " cost. "]);
        assert_eq!(
            model.submit(id(7)),
            Submission::Invalid(BreadthField::Area(1))
        );
        assert_eq!(
            messages(&model),
            vec![(BreadthField::Area(1), Msg::AreasDistinct)]
        );
        // The length rule is its own row's, and exactly 80 is allowed.
        let long = "x".repeat(81);
        let mut model = typed(&["Cost", &long]);
        model.submit(id(7));
        assert_eq!(
            messages(&model),
            vec![(BreadthField::Area(1), Msg::AreaTooLong)]
        );
        let mut model = typed(&[&"x".repeat(80)]);
        assert!(matches!(model.submit(id(7)), Submission::Send(_)));
    }

    #[test]
    fn removing_an_area_drops_its_problem_and_renumbers() {
        let mut model = typed(&["", "Cost", ""]);
        model.submit(id(7));
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        // The row with a problem goes: its problem goes with it, and a
        // problem that is not any row's now (the third row is the second)
        // goes too; the count that was shown follows.
        model.edit(BreadthEdit::Remove(0));
        assert_eq!(model.draft.areas.len(), 2);
        assert!(model.issues.is_empty());
        assert!(model.status.is_none());
        // The next submit numbers the rows by where they are now.
        model.submit(id(7));
        assert_eq!(
            messages(&model),
            vec![(BreadthField::Area(1), Msg::AreaNameRequired { i: 2 })]
        );
        // And a corrected row loses only its own problem.
        model.edit(BreadthEdit::Label(2, "Risk".into()));
        assert!(model.issues.is_empty());
    }

    #[test]
    fn the_last_check_of_the_answer_is_the_recorded_one() {
        let mut session = session_read();
        assert_eq!(recorded_check(&session), Uuid::nil());
        let mut first = check(vec![], false, 1);
        first.check_id = id(21).to_string();
        let mut second = check(vec![], false, 1);
        second.check_id = id(22).to_string();
        session.breadth_depth_checks = vec![first, second];
        assert_eq!(recorded_check(&session), id(22));
        // A request that recorded nothing there is nothing to land on.
        let request = BreadthDepthCheckRequestWire {
            session_id: "s".into(),
            command_id: String::new(),
            areas: vec![],
        };
        assert_eq!(request.landing(&Uuid::nil()), None);
        assert_eq!(
            request.landing(&id(22)),
            Some(Landing::BreadthCheck { id: id(22) })
        );
    }

    #[test]
    fn request_trims_names_and_maps_importance() {
        let mut draft = drafts(&[" Cost ", "Risk"]);
        draft.areas[1].high = true;
        assert_eq!(
            draft_request(&draft.areas),
            vec![
                CheckAreaRequestWire {
                    label: "Cost".into(),
                    importance: AreaImportanceWire::Normal
                },
                CheckAreaRequestWire {
                    label: "Risk".into(),
                    importance: AreaImportanceWire::High
                },
            ]
        );
    }

    #[test]
    fn an_unknown_check_is_confirmed_only_by_the_same_areas() {
        let lost = crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable);
        let mut model = typed(&["Cost"]);
        let Submission::Send(first) = model.submit(id(7)) else {
            panic!("sent");
        };
        let generation = model.generation;
        assert!(model.settle(generation, Err(lost)).unwrap().0.is_err());
        assert!(model.retry.unknown);
        // A changed name is not sent; the earlier request comes first.
        model.edit(BreadthEdit::Label(0, "Risk".into()));
        assert_eq!(model.submit(id(7)), Submission::Edited);
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        // Put back, the same command confirms it.
        model.edit(BreadthEdit::Label(0, "Cost".into()));
        let Submission::Send(again) = model.submit(id(7)) else {
            panic!("sent");
        };
        assert_eq!(again.command_id, first.command_id);
    }

    #[test]
    fn a_breadth_rejection_says_its_sentence() {
        let refused = render_view(
            drafts(&["Cost"]),
            Issues::none(),
            Some(FormStatus::Rejected(crate::test_support::refusal(
                ideapot_wire::MessageCodeWire::Denied,
            ))),
            None,
        );
        assert!(
            refused.contains("The check could not be run. Your areas are kept; try again."),
            "{refused}"
        );
        assert!(!refused.contains("request denied"), "{refused}");
        let charged = render_view(
            drafts(&["Cost"]),
            Issues::none(),
            Some(FormStatus::Rejected(crate::test_support::refusal(
                ideapot_wire::MessageCodeWire::CallInterrupted,
            ))),
            None,
        );
        assert!(
            charged.contains(&*crate::i18n::Text::english().get(Msg::ModelCallInterrupted)),
            "{charged}"
        );
        assert!(!charged.contains("could not be run"), "{charged}");
        assert!(refused.contains("role=\"alert\""), "{refused}");
        // The unknown outcome and the rest keep the shared sentences.
        let unknown = render_view(
            drafts(&["Cost"]),
            Issues::none(),
            Some(FormStatus::Unknown),
            None,
        );
        assert!(
            unknown.contains("Outcome unknown: the result could not be confirmed."),
            "{unknown}"
        );
        assert!(!unknown.contains("could not be run"), "{unknown}");
        // Positive control: no status, no line.
        let none = render_view(drafts(&["Cost"]), Issues::none(), None, None);
        assert!(!none.contains("role=\"alert\""), "{none}");
    }

    /// The empty progress line of a check that is not under way.
    const IDLE_LINE: &str = "<p id=\"breadth-depth-progress-line\" class=\"form-progress\"><span id=\"breadth-depth-progress\" role=\"status\"></span></p>";

    #[derive(Clone, PartialEq, Props)]
    struct ProgressProps {
        progress: Option<ProgressShown>,
        waited: u32,
        korean: bool,
        blocked: bool,
    }

    /// The form while its check is under way, in English or Korean.
    #[component]
    fn ProgressHarness(props: ProgressProps) -> Element {
        let korean = props.korean;
        use_context_provider(move || {
            if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            }
        });
        rsx! {
            BreadthFormView {
                base: BASE.to_owned(),
                draft: drafts(&["Cost"]),
                issues: Issues::none(),
                status: None,
                busy: props.progress.is_some(),
                blocked_reason: props.blocked.then_some(Msg::BudgetExhausted),
                progress: props.progress,
                waited: props.waited,
            }
        }
    }

    fn render_progress(
        progress: Option<ProgressShown>,
        waited: u32,
        korean: bool,
        blocked: bool,
    ) -> String {
        render(
            ProgressHarness,
            ProgressProps {
                progress,
                waited,
                korean,
                blocked,
            },
        )
    }

    fn stage(stage: ProgressStageWire, elapsed_s: u32) -> Option<ProgressShown> {
        Some(ProgressShown {
            job: JobKindWire::BreadthDepthCheck,
            stage,
            elapsed_s,
        })
    }

    /// S5 (below), G6: the check's progress line stands on its own row right
    /// below the row of `Run check`, in the form, after the areas: the row
    /// holds the button only and is the plain one; the stage alone is
    /// announced, the seconds outside it. Idle the line is the empty status
    /// element in the same place; while the session stops checking there is
    /// no line.
    #[test]
    fn breadth_progress_line_sits_below_run_check() {
        let html = render_progress(
            stage(ProgressStageWire::ContextAssembly, 0),
            3,
            false,
            false,
        );
        assert!(!html.contains("action-row--beside"), "{html}");
        let submit = html.find("id=\"breadth-depth-submit\"").expect("Run check");
        let row = html[..submit]
            .rfind("<div class=\"action-row\">")
            .expect("the row of Run check");
        let row_end = submit + html[submit..].find("</div>").expect("the row ends") + 6;
        let inside = &html[row..row_end];
        assert_eq!(inside.matches("<div").count(), 1, "{inside}");
        assert_eq!(inside.matches("<button").count(), 1, "{inside}");
        assert!(!inside.contains("form-progress"), "{inside}");
        assert!(
            html[row_end..].starts_with(
                "<p id=\"breadth-depth-progress-line\" class=\"form-progress\"><span id=\"breadth-depth-progress\" role=\"status\">Gathering the topic context</span><span class=\"form-progress__elapsed\">3 seconds</span></p>"
            ),
            "{html}"
        );
        let areas = html.find("id=\"breadth-depth-areas\"").expect("the areas");
        let form_end = html.find("</form>").expect("the form ends");
        assert!(areas < row && row_end < form_end, "{html}");
        assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
        // Idle: the empty status element in the same place.
        let idle = render_progress(None, 0, false, false);
        let submit = idle.find("id=\"breadth-depth-submit\"").expect("Run check");
        let row_end = submit + idle[submit..].find("</div>").expect("row ends") + 6;
        assert!(idle[row_end..].starts_with(IDLE_LINE), "{idle}");
        // Positive control: the session stops checking, nothing is below it.
        let blocked = render_progress(None, 0, false, true);
        assert!(!blocked.contains("breadth-depth-progress"), "{blocked}");
        assert!(!blocked.contains("action-row--beside"), "{blocked}");
    }

    /// The labels of the steady control `id` in `html`: the idle and the busy
    /// label it keeps its box for, and the one label it shows (its only text).
    fn steady_labels(html: &str, id: &str) -> (String, String, String) {
        let open = tag(html, id);
        let attr = |name: &str| {
            let key = format!("{name}=\"");
            let at = open.find(&key).unwrap_or_else(|| panic!("{name}: {open}")) + key.len();
            open[at..at + open[at..].find('"').expect("closing quote")].to_owned()
        };
        let rest = &html[html.find(open).expect("the control") + open.len()..];
        let shown = rest
            .strip_prefix("><span class=\"action-control__text\">")
            .unwrap_or_else(|| panic!("one shown label: {rest}"));
        let shown = &shown[..shown.find("</span></button>").expect("one label")];
        (
            attr("data-idle-label"),
            attr("data-busy-label"),
            shown.to_owned(),
        )
    }

    /// S5: `Run check` says `Working…` while its check runs, and is busy; it
    /// keeps one box for both labels: idle and busy it carries the same two
    /// labels and shows the one of its state.
    #[test]
    fn the_busy_label_is_working() {
        for (korean, run, working, stage_text) in [
            (
                false,
                "Run check",
                "Working…",
                "Checking and saving the check",
            ),
            (
                true,
                "점검 실행",
                "처리 중…",
                "점검 결과를 확인하고 저장하는 중",
            ),
        ] {
            let html = render_progress(stage(ProgressStageWire::Recording, 4), 1, korean, false);
            let submit = tag(&html, "breadth-depth-submit");
            assert!(submit.contains("aria-busy=\"true\""), "{html}");
            assert_eq!(
                steady_labels(&html, "breadth-depth-submit"),
                (run.to_owned(), working.to_owned(), working.to_owned())
            );
            assert!(
                html.contains(&format!("role=\"status\">{stage_text}</span>")),
                "{html}"
            );
            // Idle: the same two labels, its own one shown.
            let idle = render_progress(None, 0, korean, false);
            assert_eq!(
                steady_labels(&idle, "breadth-depth-submit"),
                (run.to_owned(), working.to_owned(), run.to_owned())
            );
            assert!(!tag(&idle, "breadth-depth-submit").contains("aria-busy"));
        }
    }

    /// G10: a check whose stream ends without its outcome (whatever stages
    /// it reported) is an unknown outcome: the areas stay, the progress is
    /// gone and the same command confirms it; with its outcome the check is
    /// the receipt.
    #[tokio::test]
    async fn a_stream_without_completed_is_an_unknown_outcome() {
        use ideapot_wire::{JobOutcomeWire, ProgressFrameWire};
        let progress = |stage, elapsed_s| ProgressFrameWire::Progress {
            schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
            job: JobKindWire::BreadthDepthCheck,
            stage,
            elapsed_s,
        };
        let body = |frames: &[ProgressFrameWire]| {
            let mut body = ideapot_wire::PROGRESS_MAGIC.to_vec();
            for frame in frames {
                body.extend(ideapot_wire::encode_frame(frame).expect("a frame"));
            }
            let (sender, receiver) = futures_channel::mpsc::unbounded();
            for chunk in body.chunks(3) {
                sender
                    .unbounded_send(dioxus::fullstack::body::Bytes::copy_from_slice(chunk))
                    .expect("an open channel");
            }
            dioxus::fullstack::ByteStream::new(receiver)
        };
        let mut model = typed(&["Cost"]);
        let Submission::Send(first) = model.submit(id(7)) else {
            panic!("sent");
        };
        let generation = model.generation;
        let result = check_made(
            body(&[
                progress(ProgressStageWire::ContextAssembly, 0),
                progress(ProgressStageWire::ModelWait, 2),
            ]),
            |shown| model.progressed(generation, shown),
        )
        .await;
        assert_eq!(model.progress, stage(ProgressStageWire::ModelWait, 2));
        let settled = model
            .settle(generation, result)
            .expect("the current request");
        assert_eq!(settled.0, Err(FormStatus::Unknown));
        assert!(model.retry.unknown);
        assert_eq!(model.progress, None);
        assert_eq!(model.draft.areas[0].label, "Cost");
        let Submission::Send(again) = model.submit(id(7)) else {
            panic!("sent again");
        };
        assert_eq!(again.command_id, first.command_id);
        // Positive control: with its outcome, the check it recorded.
        let mut session = session_read();
        session.breadth_depth_checks = vec![check(vec![], false, 1)];
        let made = check_made(
            body(&[
                progress(ProgressStageWire::Recording, 3),
                ProgressFrameWire::Completed {
                    schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
                    outcome: JobOutcomeWire::Answered { session },
                },
            ]),
            |_| {},
        )
        .await;
        assert_eq!(made.expect("answered"), id(20));
    }

    #[derive(Clone, PartialEq, Props)]
    struct PanelProps {
        session: AiSessionWire,
    }

    #[component]
    fn PanelHarness(props: PanelProps) -> Element {
        let _frame = provide_context(Some(props.session.clone()));
        // As the panel draws them: the results with its records, the opener
        // and form among its tools.
        rsx! {
            BreadthDepthResults { session: props.session.clone(), onfollow: move |_| {} }
            BreadthDepthChecks { topic_id: id(8).to_string() }
        }
    }

    fn session(checks: Vec<BreadthDepthCheckWire>, remaining: u32) -> AiSessionWire {
        AiSessionWire {
            automatic_runs: Vec::new(),
            claim_drafts: Vec::new(),
            session_id: id(7).to_string(),
            topic_id: id(8).to_string(),
            question_limit: 3,
            questions_used: 3 - remaining,
            remaining,
            exhausted: remaining == 0,
            resumed: false,
            turns: vec![],
            insights: vec![],
            summaries: vec![],
            breadth_depth_checks: checks,
            wording_clarifications: vec![],
        }
    }

    /// The opening tag of the element with `id`.
    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind('<').unwrap();
        let end = at + html[at..].find('>').unwrap();
        &html[start..end]
    }

    #[test]
    fn panel_has_only_the_opener_until_it_is_used() {
        let html = render(
            PanelHarness,
            PanelProps {
                session: session(vec![], 2),
            },
        );
        let opener = tag(&html, "breadth-depth-toggle");
        assert!(opener.contains("aria-expanded=\"false\""), "{html}");
        assert!(
            opener.contains("aria-controls=\"breadth-depth-form\""),
            "{html}"
        );
        assert!(html.contains("Check breadth and depth"));
        // The form is mounted but hidden until the opener is used.
        assert!(
            tag(&html, "breadth-depth-form").contains("hidden=true"),
            "{html}"
        );
        // The only live region is the hidden form's empty progress line.
        assert_eq!(html.matches("role=").count(), 1, "{html}");
        assert!(html.contains(IDLE_LINE), "{html}");
        assert!(!html.contains("<article"));
        assert!(!opener.contains("aria-disabled"), "{html}");
    }

    #[test]
    fn panel_lists_results_in_ledger_order() {
        let mut second = check(vec![], false, 1);
        second.check_id = id(21).to_string();
        let html = render(
            PanelHarness,
            PanelProps {
                session: session(vec![check(vec![], false, 1), second], 2),
            },
        );
        let first = html.find("Breadth and depth check 1").unwrap();
        let later = html.find("Breadth and depth check 2").unwrap();
        assert!(first < later);
        assert!(!html.contains("<article"));
        // No identifier of a check is in the page.
        assert!(!crate::test_support::has_uuid(&html), "{html}");
    }

    #[test]
    fn the_opener_and_run_are_blocked_with_the_budget_reason_when_spent() {
        let html = render(
            PanelHarness,
            PanelProps {
                session: session(vec![check(vec![], false, 1)], 0),
            },
        );
        let reason = "Question budget exhausted. Unresolved questions remain.";
        for control in ["breadth-depth-toggle", "breadth-depth-submit"] {
            let open = tag(&html, control);
            assert!(open.contains("aria-disabled=\"true\""), "{control}: {html}");
            assert!(
                open.contains(&format!("aria-describedby=\"{control}-reason\"")),
                "{control}: {html}"
            );
            assert!(
                html.contains(&format!(
                    "<p id=\"{control}-reason\" class=\"action-reason\">{reason}</p>"
                )),
                "{control}: {html}"
            );
        }
        // Positive control: with questions left neither is blocked.
        let html = render(
            PanelHarness,
            PanelProps {
                session: session(vec![], 2),
            },
        );
        assert!(!html.contains("aria-disabled"), "{html}");
        assert!(!html.contains("action-reason"), "{html}");
    }
}
