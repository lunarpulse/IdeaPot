// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The three forms of the understanding screen on the shared form behaviour:
//! a key question, an understanding check and a stance. Every problem the
//! input alone decides is shown at once in field order with the server's
//! sentence and the first one takes the focus. The drafts live in the topic
//! frame, so they outlive a move between screens and an explicit read again;
//! the check, the stance and the key question's request is sent by the frame.
//! A check and a stance are drafted against the topic version they were
//! first touched at: a conflicting draft stays through the read again and is
//! pinned again to the current version at the next touch.

use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::understanding::{
    KeyQuestionAnswerInputWire, KeyQuestionWire, MisunderstandingMarkWire, PersonalAnswerInputWire,
    PersonalAnswersInputWire, PersonalKeyQuestionSetWire, PersonalSetStatusWire,
    TopicUnderstandingWire, UnderstandingActionWire, UnderstandingCommandWire,
};

use crate::command::Command;
use crate::controls::{
    ActionControl, ActionKind, CheckOption, ChoiceGroup, InputControl, RadioOption, SelectControl,
};
use crate::form::{
    landing_of_understanding, use_form, use_form_store, FormDisclosure, FormRequest, FormShell,
    FormSpec, FormStatus, FormStore, Issue, Issues, Landing, LandingReads,
};
use crate::i18n::{use_text, Msg, Text};
use crate::material_forms::{audience_label, source_label};
use crate::permission_panel::{PanelRow, PermissionPanel};
use crate::refusal::Rejection;
use crate::sharing_policy::RegistrationKind;
use crate::topic_frame::TopicFrameState;
use crate::workbench::server_field_name;

// ── The request ───────────────────────────────────────────────────────────

impl Command for UnderstandingCommandWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for UnderstandingCommandWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        crate::understanding::submit_understanding(self)
            .await
            .map(|recorded| recorded.target_id)
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        Some(landing_of_understanding(&self.action, *recorded))
    }
}

/// A new S-07 command for `action`.
pub(crate) fn understanding_request(
    topic_id: Uuid,
    action: UnderstandingActionWire,
) -> UnderstandingCommandWire {
    UnderstandingCommandWire {
        command_id: Uuid::now_v7(),
        topic_id,
        action,
    }
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

// ── Add a key question ────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum KeyQuestionField {
    Question,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct KeyQuestionDraft {
    pub(crate) question: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyQuestionEdit(pub(crate) String);

pub(crate) fn key_question_validate(draft: &KeyQuestionDraft) -> Issues<KeyQuestionField> {
    Issues::new(if blank(&draft.question) {
        vec![Issue {
            field: KeyQuestionField::Question,
            message: Msg::KeyQuestionRequired,
        }]
    } else {
        Vec::new()
    })
}

/// A question is nobody's draft to follow: the member's own words, with no
/// version to pin.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KeyQuestionSpec;

impl FormSpec for KeyQuestionSpec {
    type Draft = KeyQuestionDraft;
    type Field = KeyQuestionField;
    type Edit = KeyQuestionEdit;
    type Ctx = ();
    type Request = UnderstandingCommandWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> KeyQuestionDraft {
        KeyQuestionDraft::default()
    }

    fn apply(draft: &mut KeyQuestionDraft, edit: KeyQuestionEdit) -> KeyQuestionField {
        draft.question = edit.0;
        KeyQuestionField::Question
    }

    fn validate(draft: &KeyQuestionDraft) -> Issues<KeyQuestionField> {
        key_question_validate(draft)
    }

    fn revalidates(_: KeyQuestionField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &KeyQuestionDraft) -> UnderstandingCommandWire {
        understanding_request(
            topic_id,
            UnderstandingActionWire::PoseKeyQuestion {
                question: draft.question.clone(),
            },
        )
    }

    fn field_id(_: KeyQuestionField, base: &str) -> String {
        format!("{base}-question")
    }

    fn server_field(refusal: Rejection) -> Option<KeyQuestionField> {
        server_field_name(refusal, |name| name == crate::machine_text::KEY_QUESTION)
            .map(|_| KeyQuestionField::Question)
    }
}

// ── Check understanding ───────────────────────────────────────────────────

/// What a draft of the member's private answers is shaped like: the set and,
/// for each of its questions, how many possible misunderstandings it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PersonalShape {
    pub(crate) set_id: Uuid,
    pub(crate) questions: Vec<(Uuid, usize)>,
}

impl PersonalShape {
    fn of(set: &PersonalKeyQuestionSetWire) -> Self {
        Self {
            set_id: set.set_id,
            questions: set
                .questions
                .iter()
                .map(|question| (question.question_id, question.misunderstandings.len()))
                .collect(),
        }
    }
}

/// The member's private key-question set that has to be answered now: only a
/// current one.
pub(crate) fn current_set(data: &TopicUnderstandingWire) -> Option<&PersonalKeyQuestionSetWire> {
    data.my_key_questions
        .as_ref()
        .filter(|set| set.status == PersonalSetStatusWire::Current)
}

/// Whether there is nothing to check understanding against: no key question
/// of the topic and no private set that applies now.
pub(crate) fn check_blocked(data: &TopicUnderstandingWire) -> bool {
    data.key_questions.is_empty() && current_set(data).is_none()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CheckDraft {
    /// The topic version the check is drafted at; pinned by the first touch.
    pub(crate) topic_version: Option<u64>,
    /// The key questions in the order the read gave them when the draft was
    /// pinned; a question that came later follows when the form is touched.
    pub(crate) order: Vec<Uuid>,
    pub(crate) answers: BTreeMap<Uuid, String>,
    pub(crate) unclear: BTreeMap<Uuid, bool>,
    pub(crate) personal: Option<PersonalShape>,
    pub(crate) private_text: BTreeMap<Uuid, String>,
    pub(crate) marks: BTreeMap<(Uuid, usize), MisunderstandingMarkWire>,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CheckEdit {
    Answer(Uuid, String),
    Unclear(Uuid, bool),
    PrivateAnswer(Uuid, String),
    Mark(Uuid, usize, MisunderstandingMarkWire),
    Reason(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CheckField {
    Answers,
    Private,
    Reason,
}

/// What the check reads: the topic's key questions, the member's private set
/// and the topic version, all from the understanding read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CheckCtx {
    pub(crate) data: Rc<TopicUnderstandingWire>,
}

/// Answers for the topic's key questions; a blank answer is left out unless
/// the meaning is marked unclear.
pub(crate) fn alignment_answers(
    order: &[Uuid],
    answers: &BTreeMap<Uuid, String>,
    unclear: &BTreeMap<Uuid, bool>,
) -> Vec<KeyQuestionAnswerInputWire> {
    order
        .iter()
        .filter_map(|question_id| {
            let answer = answers.get(question_id);
            let meaning_unclear = unclear.get(question_id).copied().unwrap_or(false);
            (meaning_unclear || answer.is_some_and(|text| !blank(text))).then(|| {
                KeyQuestionAnswerInputWire {
                    question_id: *question_id,
                    answer: answer.cloned().unwrap_or_default(),
                    meaning_unclear,
                }
            })
        })
        .collect()
}

/// The request for the member's private answers: every question of the set,
/// every point with its mark (unmarked until the member chooses).
pub(crate) fn personal_request(
    shape: &PersonalShape,
    text: &BTreeMap<Uuid, String>,
    marks: &BTreeMap<(Uuid, usize), MisunderstandingMarkWire>,
) -> PersonalAnswersInputWire {
    PersonalAnswersInputWire {
        set_id: shape.set_id,
        answers: shape
            .questions
            .iter()
            .map(|(question_id, points)| PersonalAnswerInputWire {
                question_id: *question_id,
                answer: text.get(question_id).cloned().unwrap_or_default(),
                marks: (0..*points)
                    .map(|index| {
                        marks
                            .get(&(*question_id, index))
                            .copied()
                            .unwrap_or(MisunderstandingMarkWire::Unmarked)
                    })
                    .collect(),
            })
            .collect(),
    }
}

pub(crate) fn check_validate(draft: &CheckDraft) -> Issues<CheckField> {
    Issues::new(if blank(&draft.reason) {
        vec![Issue {
            field: CheckField::Reason,
            message: Msg::ReasonRequired,
        }]
    } else {
        Vec::new()
    })
}

/// A check starts from the read (its version, its questions, its private set)
/// until the first touch pins what it was drafted against.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CheckSpec;

impl FormSpec for CheckSpec {
    type Draft = CheckDraft;
    type Field = CheckField;
    type Edit = CheckEdit;
    type Ctx = CheckCtx;
    type Request = UnderstandingCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &CheckCtx) -> CheckDraft {
        CheckDraft {
            topic_version: Some(ctx.data.topic_version),
            order: ctx
                .data
                .key_questions
                .iter()
                .map(|question| question.question_id)
                .collect(),
            personal: current_set(&ctx.data).map(PersonalShape::of),
            ..CheckDraft::default()
        }
    }

    fn apply(draft: &mut CheckDraft, edit: CheckEdit) -> CheckField {
        match edit {
            CheckEdit::Answer(id, text) => {
                draft.answers.insert(id, text);
                CheckField::Answers
            }
            CheckEdit::Unclear(id, checked) => {
                draft.unclear.insert(id, checked);
                CheckField::Answers
            }
            CheckEdit::PrivateAnswer(id, text) => {
                draft.private_text.insert(id, text);
                CheckField::Private
            }
            CheckEdit::Mark(id, index, mark) => {
                draft.marks.insert((id, index), mark);
                CheckField::Private
            }
            CheckEdit::Reason(text) => {
                draft.reason = text;
                CheckField::Reason
            }
        }
    }

    fn validate(draft: &CheckDraft) -> Issues<CheckField> {
        check_validate(draft)
    }

    fn revalidates(_: CheckField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &CheckDraft) -> UnderstandingCommandWire {
        understanding_request(
            topic_id,
            UnderstandingActionWire::RecordAlignment {
                topic_version: draft.topic_version.unwrap_or_default(),
                answers: alignment_answers(&draft.order, &draft.answers, &draft.unclear),
                reason: draft.reason.clone(),
                personal: draft
                    .personal
                    .as_ref()
                    .map(|shape| personal_request(shape, &draft.private_text, &draft.marks)),
            },
        )
    }

    fn field_id(field: CheckField, base: &str) -> String {
        match field {
            CheckField::Answers => format!("{base}-answers"),
            CheckField::Private => format!("{base}-private"),
            CheckField::Reason => format!("{base}-reason"),
        }
    }

    fn server_field(refusal: Rejection) -> Option<CheckField> {
        server_field_name(refusal, |name| {
            name == crate::machine_text::ALIGNMENT_REASON
        })
        .map(|_| CheckField::Reason)
    }

    /// The member's answers are their work: they stay through a conflict, and
    /// only the version they were pinned at (and what was read with it) goes.
    fn keeps_on_read_again(draft: &mut CheckDraft) -> bool {
        draft.topic_version = None;
        true
    }

    /// Pins what a draft that no longer follows the read lacks: after a
    /// conflict the current version, the current questions and the current
    /// private set; otherwise only a question that came later.
    fn refresh_pin(draft: &mut CheckDraft, ctx: &CheckCtx) {
        if draft.topic_version.is_none() {
            draft.topic_version = Some(ctx.data.topic_version);
            draft.order = ctx
                .data
                .key_questions
                .iter()
                .map(|question| question.question_id)
                .collect();
            draft.personal = current_set(&ctx.data).map(PersonalShape::of);
            return;
        }
        for question in &ctx.data.key_questions {
            if !draft.order.contains(&question.question_id) {
                draft.order.push(question.question_id);
            }
        }
    }
}

// ── Record a stance ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StanceDraft {
    pub(crate) topic_version: Option<u64>,
    pub(crate) position: String,
    pub(crate) reason: String,
    pub(crate) visibility: String,
    /// Whether the member chose the visibility (leaving it on "Choose
    /// explicitly" is a choice): until then it follows the sharing default.
    pub(crate) visibility_chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StanceEdit {
    Position(String),
    Reason(String),
    Visibility(String),
}

/// The fields of the form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StanceField {
    Position,
    Reason,
    Visibility,
}

impl StanceField {
    fn slug(self) -> &'static str {
        match self {
            StanceField::Position => "position",
            StanceField::Reason => "reason",
            StanceField::Visibility => "visibility",
        }
    }

    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::STANCE_POSITION => Some(StanceField::Position),
            crate::machine_text::ALIGNMENT_REASON => Some(StanceField::Reason),
            crate::machine_text::VISIBILITY => Some(StanceField::Visibility),
            _ => None,
        }
    }
}

/// What the stance reads: the topic version and the visibility the sharing
/// policy defaults to (its read may come late or fail).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StanceCtx {
    pub(crate) topic_version: u64,
    pub(crate) default_visibility: Option<String>,
}

pub(crate) fn stance_validate(draft: &StanceDraft) -> Issues<StanceField> {
    let mut issues = Vec::new();
    if draft.position.is_empty() {
        issues.push(Issue {
            field: StanceField::Position,
            message: Msg::ChoosePosition,
        });
    }
    if blank(&draft.reason) {
        issues.push(Issue {
            field: StanceField::Reason,
            message: Msg::ReasonRequired,
        });
    }
    if draft.visibility.is_empty() {
        issues.push(Issue {
            field: StanceField::Visibility,
            message: Msg::ChooseStanceAudience,
        });
    }
    Issues::new(issues)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StanceSpec;

impl FormSpec for StanceSpec {
    type Draft = StanceDraft;
    type Field = StanceField;
    type Edit = StanceEdit;
    type Ctx = StanceCtx;
    type Request = UnderstandingCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &StanceCtx) -> StanceDraft {
        StanceDraft {
            topic_version: Some(ctx.topic_version),
            visibility: ctx.default_visibility.clone().unwrap_or_default(),
            ..StanceDraft::default()
        }
    }

    fn apply(draft: &mut StanceDraft, edit: StanceEdit) -> StanceField {
        match edit {
            StanceEdit::Position(position) => {
                draft.position = position;
                StanceField::Position
            }
            StanceEdit::Reason(text) => {
                draft.reason = text;
                StanceField::Reason
            }
            StanceEdit::Visibility(visibility) => {
                draft.visibility = visibility;
                draft.visibility_chosen = true;
                StanceField::Visibility
            }
        }
    }

    fn validate(draft: &StanceDraft) -> Issues<StanceField> {
        stance_validate(draft)
    }

    fn revalidates(_: StanceField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &StanceDraft) -> UnderstandingCommandWire {
        understanding_request(
            topic_id,
            UnderstandingActionWire::RecordStance {
                topic_version: draft.topic_version.unwrap_or_default(),
                position: draft.position.clone(),
                reason: draft.reason.clone(),
                audience: draft.visibility.clone(),
            },
        )
    }

    fn field_id(field: StanceField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<StanceField> {
        server_field_name(refusal, |name| {
            StanceField::from_server_name(name).is_some()
        })
        .and_then(StanceField::from_server_name)
    }

    fn keeps_on_read_again(draft: &mut StanceDraft) -> bool {
        draft.topic_version = None;
        true
    }

    /// Pins the current version after a conflict, and takes the sharing
    /// default that came late while the member has not chosen a visibility.
    fn refresh_pin(draft: &mut StanceDraft, ctx: &StanceCtx) {
        draft.topic_version.get_or_insert(ctx.topic_version);
        if !draft.visibility_chosen {
            draft.visibility = ctx.default_visibility.clone().unwrap_or_default();
        }
    }
}

// ── The frame's store ─────────────────────────────────────────────────────

/// The frame's states of the S-07 forms, one store per kind of form (see
/// [`crate::form::FormStore`]): drafts, problems, status lines, retained
/// requests and the open or closed state outlive a move between the topic's
/// screens, and a coded refusal of the topic clears them all.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct UnderstandingForms {
    pub(crate) key_question: FormStore<KeyQuestionSpec>,
    pub(crate) check: FormStore<CheckSpec>,
    pub(crate) stance: FormStore<StanceSpec>,
}

/// The stores of the S-07 forms, created once per topic by the topic frame; a
/// confirmed submission starts the understanding read again (`revision`).
pub(crate) fn use_understanding_forms(revision: Signal<u64>) -> UnderstandingForms {
    UnderstandingForms {
        key_question: use_form_store(revision),
        check: use_form_store(revision),
        stance: use_form_store(revision),
    }
}

impl UnderstandingForms {
    /// An explicit read again, seen by the frame whether or not a screen
    /// shows the forms.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.key_question.observe_reload(generation);
        self.check.observe_reload(generation);
        self.stance.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.key_question.reset();
        self.check.reset();
        self.stance.reset();
    }

    /// Opens the form of `step`, as its opening button does; a form already
    /// open stays as it is (its draft and what it says are not touched).
    pub(crate) fn open_step(self, step: UnderstandingStep) {
        let mut on_demand = match step {
            UnderstandingStep::Check => self.check.slot(Uuid::nil()).on_demand,
            UnderstandingStep::KeyQuestion => self.key_question.slot(Uuid::nil()).on_demand,
        };
        if !on_demand.peek().open {
            on_demand.write().opened();
        }
    }
}

// ── A step another area leads to ──────────────────────────────────────────

/// A form of the understanding screen another area leads to (12.25): the
/// decision screen's `Re-check now` and the step an `Agree` needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnderstandingStep {
    /// "Check your understanding".
    Check,
    /// "Add a key question": there is nothing to check understanding against.
    KeyQuestion,
}

impl UnderstandingStep {
    /// The id base of the step's form.
    pub(crate) fn base(self) -> &'static str {
        match self {
            Self::Check => "check-understanding",
            Self::KeyQuestion => "add-key-question",
        }
    }
}

/// Moves through the router to the understanding screen of `topic_id` with
/// the form of `step` open; its first field takes the focus once it is shown.
/// Nothing of the screen left behind is touched: its drafts and open forms
/// are the frame's.
pub(crate) fn go_to_step(forms: UnderstandingForms, topic_id: Uuid, step: UnderstandingStep) {
    forms.open_step(step);
    navigator().push(crate::topic_links::area_path(
        &topic_id.to_string(),
        crate::workspace_nav::Area::Understanding,
    ));
    crate::section_scroll::focus_first_field_when_shown(&format!("{}-form", step.base()));
}

/// A link to the understanding screen that opens the form of `step` there
/// ([`go_to_step`]); a modified click (a new tab or window) is the browser's
/// own and opens nothing.
#[component]
pub(crate) fn UnderstandingStepLink(
    id: String,
    topic_id: Uuid,
    step: UnderstandingStep,
    children: Element,
) -> Element {
    let forms = try_use_context::<TopicFrameState>().map(|frame| frame.understanding_forms);
    let href = crate::topic_links::area_path(
        &topic_id.to_string(),
        crate::workspace_nav::Area::Understanding,
    );
    let target = href.clone();
    rsx! {
        a {
            id,
            class: "link-control",
            href: "{href}",
            onclick: move |event: MouseEvent| {
                let Some(forms) = forms else {
                    return;
                };
                if !crate::topic_links::moves_through_router(event.modifiers().is_empty(), &target) {
                    return;
                }
                event.prevent_default();
                go_to_step(forms, topic_id, step);
            },
            {children}
        }
    }
}

// ── The forms as drawn ────────────────────────────────────────────────────

/// The key-question form as drawn.
#[component]
pub(crate) fn KeyQuestionFormView(
    base: String,
    draft: KeyQuestionDraft,
    issues: Issues<KeyQuestionField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<KeyQuestionEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::AddKeyQuestionFormName).into_owned(),
            submit: t.get(Msg::AddKeyQuestionSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            InputControl {
                id: KeyQuestionSpec::field_id(KeyQuestionField::Question, &base),
                label: t.get(Msg::KeyQuestionLabel).into_owned(),
                multiline: true,
                value: Some(draft.question.clone()),
                hint: t.get(Msg::KeyQuestionHelp).into_owned(),
                error: issues
                    .message_of(KeyQuestionField::Question)
                    .map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(KeyQuestionEdit(event.value())),
            }
        }
    }
}

/// The "Add a key question" form on the frame's state.
#[component]
pub(crate) fn KeyQuestionForm(
    wire: Rc<TopicUnderstandingWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = UnderstandingStep::KeyQuestion.base().to_owned();
    let form = use_form(
        frame.understanding_forms.key_question,
        Uuid::nil(),
        wire.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::AddKeyQuestionOpen,
            outcome: Msg::KeyQuestionAdded,
            offered: true,
            on_demand,
            data: reads,
            KeyQuestionFormView {
                base,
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

/// Whether a question's text says nothing: blank, or only question marks. A
/// display rule only: such a question stays in the check and its request.
pub(crate) fn question_text_empty(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_whitespace() || c == '?' || c == '？')
}

/// What names a question on the screen: its text, or the catalog's fallback
/// when the text says nothing.
fn question_label(text: &str, t: Text) -> String {
    if question_text_empty(text) {
        t.get(Msg::QuestionWithoutText).into_owned()
    } else {
        text.to_owned()
    }
}

/// The private key questions of a current set: an answer for each and, for
/// each possible misunderstanding, whether the member understands it or
/// disagrees. No point starts marked. While the check is paged, `hidden`
/// keeps the whole group off the screen and `only` names the one question
/// shown (the others stay drawn, hidden, so their drafts and ids stay).
#[component]
fn PrivateAnswers(
    base: String,
    set: PersonalKeyQuestionSetWire,
    draft: CheckDraft,
    #[props(default)] hidden: bool,
    #[props(default)] only: Option<usize>,
    #[props(default)] onedit: EventHandler<CheckEdit>,
) -> Element {
    let t = use_text();
    rsx! {
        div { hidden,
            ChoiceGroup {
                id: CheckSpec::field_id(CheckField::Private, &base),
                legend: t.get(Msg::PrivateGroupLegend).into_owned(),
                for (position , question) in set.questions.iter().enumerate() {
                    {
                        let id = question.question_id;
                        rsx! {
                            div {
                                key: "{id}",
                                class: "stack-tight",
                                hidden: only.is_some_and(|shown| shown != position),
                                InputControl {
                                    id: "{base}-private-answer-{position}",
                                    label: question_label(&question.question, t),
                                    multiline: true,
                                    value: Some(draft.private_text.get(&id).cloned().unwrap_or_default()),
                                    oninput: move |event: FormEvent| onedit.call(CheckEdit::PrivateAnswer(id, event.value())),
                                }
                                for (index , point) in question.misunderstandings.iter().enumerate() {
                                    {
                                        let mark = draft.marks.get(&(id, index)).copied();
                                        rsx! {
                                            ChoiceGroup {
                                                key: "{index}",
                                                id: "{base}-mark-{position}-{index}",
                                                legend: point.clone(),
                                                RadioOption {
                                                    id: "{base}-mark-{position}-{index}-understood",
                                                    name: "mark-{position}-{index}",
                                                    value: "understood",
                                                    label: t.get(Msg::MarkUnderstand).into_owned(),
                                                    aria_label: Some(t.get(Msg::MarkUnderstandFor { point: point.clone() }).into_owned()),
                                                    checked: mark == Some(MisunderstandingMarkWire::Understood),
                                                    onchange: move |_| onedit.call(CheckEdit::Mark(id, index, MisunderstandingMarkWire::Understood)),
                                                }
                                                RadioOption {
                                                    id: "{base}-mark-{position}-{index}-disagree",
                                                    name: "mark-{position}-{index}",
                                                    value: "disagree",
                                                    label: t.get(Msg::MarkDisagree).into_owned(),
                                                    aria_label: Some(t.get(Msg::MarkDisagreeFor { point: point.clone() }).into_owned()),
                                                    checked: mark == Some(MisunderstandingMarkWire::Disagree),
                                                    onchange: move |_| onedit.call(CheckEdit::Mark(id, index, MisunderstandingMarkWire::Disagree)),
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                p { class: "type-meta", "{t.get(Msg::PrivateDisagreeHelp)}" }
            }
        }
    }
}

/// The understanding-check form as drawn: an answer for each key question
/// with "I don't understand this question" beside it, the private questions when the
/// member has a current set, and the reason. With more than one question
/// (the topic's, then the private set's) they are shown one at a time with
/// `Previous question` / `Next question` and "Question i of n"; the reason and
/// the submit button are on the last one. Every step stays drawn, the other
/// ones `hidden`, so the drafts, the field ids and the server's field errors
/// do not depend on the step shown.
#[component]
pub(crate) fn CheckFormView(
    base: String,
    data: Rc<TopicUnderstandingWire>,
    draft: CheckDraft,
    issues: Issues<CheckField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<CheckEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let mut step = use_signal(|| 0usize);
    let set = current_set(&data).cloned();
    let questions: &[KeyQuestionWire] = &data.key_questions;
    let public = questions.len();
    let total = public + set.as_ref().map_or(0, |set| set.questions.len());
    let paged = total > 1;
    let last = total.saturating_sub(1);
    let current = step().min(last);
    // Write the clamp back so a later growth of the question set does not jump to the old step.
    use_effect(use_reactive!(|last| {
        if step() > last {
            step.set(last);
        }
    }));
    let on_last = !paged || current == last;
    let focus_id = |to: usize| {
        if to < public {
            format!("{base}-answer-{to}")
        } else {
            format!("{base}-private-answer-{}", to - public)
        }
    };
    let (previous_id, next_id) = (
        focus_id(current.saturating_sub(1)),
        focus_id((current + 1).min(last)),
    );
    let private_current = if paged {
        current.checked_sub(public)
    } else {
        None
    };
    let private_hidden = paged && private_current.is_none();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::CheckUnderstandingFormName).into_owned(),
            submit: t.get(Msg::CheckUnderstandingSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            submit_shown: on_last,
            onsubmit: move |_| {
                if on_last {
                    onsubmit.call(());
                }
            },
            if paged {
                p { id: "{base}-step", class: "type-meta", role: "status",
                    {t.get(Msg::CheckStepIndicator { current: current + 1, total }).into_owned()}
                }
            }
            for (position , question) in questions.iter().enumerate() {
                {
                    let id = question.question_id;
                    let label = question_label(&question.question, t);
                    rsx! {
                        div {
                            key: "{id}",
                            class: "stack-tight",
                            hidden: paged && current != position,
                            InputControl {
                                id: "{base}-answer-{position}",
                                label: label.clone(),
                                multiline: true,
                                value: Some(draft.answers.get(&id).cloned().unwrap_or_default()),
                                oninput: move |event: FormEvent| onedit.call(CheckEdit::Answer(id, event.value())),
                            }
                            CheckOption {
                                id: "{base}-unclear-{position}",
                                label: t.get(Msg::MeaningUnclear).into_owned(),
                                aria_label: Some(t.get(Msg::MeaningUnclearFor { question: label }).into_owned()),
                                checked: draft.unclear.get(&id).copied().unwrap_or(false),
                                onchange: move |event: FormEvent| onedit.call(CheckEdit::Unclear(id, event.checked())),
                            }
                        }
                    }
                }
            }
            if let Some(set) = set {
                PrivateAnswers {
                    base: base.clone(),
                    set,
                    draft: draft.clone(),
                    hidden: private_hidden,
                    only: private_current,
                    onedit,
                }
            }
            div { hidden: !on_last,
                InputControl {
                    id: CheckSpec::field_id(CheckField::Reason, &base),
                    label: t.get(Msg::ReasonLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.reason.clone()),
                    error: issues
                        .message_of(CheckField::Reason)
                        .map(|message| t.get(message.clone()).into_owned()),
                    oninput: move |event: FormEvent| onedit.call(CheckEdit::Reason(event.value())),
                }
            }
            if paged {
                div {
                    id: "{base}-pager",
                    class: "action-row",
                    role: "group",
                    "aria-label": t.get(Msg::CheckPagerName).into_owned(),
                    if current > 0 {
                        ActionControl {
                            id: "{base}-previous",
                            label: t.get(Msg::CheckPreviousQuestion).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| {
                                step.set(current - 1);
                                crate::section_scroll::focus_element_when_settled(&previous_id);
                            },
                        }
                    }
                    if current < last {
                        ActionControl {
                            id: "{base}-next",
                            label: t.get(Msg::CheckNextQuestion).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| {
                                step.set(current + 1);
                                crate::section_scroll::focus_element_when_settled(&next_id);
                            },
                        }
                    }
                }
            }
        }
    }
}

/// The "Check your understanding" form on the frame's state. Its opener says
/// why it cannot be used while there is nothing to check against; a check
/// whose outcome is unknown keeps the form reachable whatever the read says.
#[component]
pub(crate) fn CheckForm(
    wire: Rc<TopicUnderstandingWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = UnderstandingStep::Check.base().to_owned();
    let form = use_form(
        frame.understanding_forms.check,
        Uuid::nil(),
        wire.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = CheckCtx { data: wire.clone() };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let blocked = check_blocked(&wire) && !form.slot.model.read().unsettled();
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::CheckUnderstandingOpen,
            outcome: Msg::CheckRecorded,
            offered: true,
            blocked_reason: blocked.then_some(Msg::CheckBlocked),
            on_demand,
            data: reads,
            CheckFormView {
                base,
                data: wire.clone(),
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

/// How the sharing default reads, for the stance form's permission panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PolicyState {
    Loading,
    Failed,
    NoDefault,
    Default { audience: String, source: String },
}

/// The stance form as drawn: position, reason and who can see the stance,
/// with the sharing default and the effect of the choice in a permission-panel.
#[component]
pub(crate) fn StanceFormView(
    base: String,
    draft: StanceDraft,
    default_visibility: Option<String>,
    policy: PolicyState,
    issues: Issues<StanceField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<StanceEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: StanceField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    // Until the member chooses, what is shown is the default (which may be
    // read late): it is not the member's draft.
    let visibility = if draft.visibility_chosen {
        draft.visibility.clone()
    } else {
        default_visibility.unwrap_or_default()
    };
    let default_row = match &policy {
        PolicyState::Default { audience, source } => PanelRow::marked(
            Msg::PermissionDefault,
            Msg::DefaultSourceLine {
                audience: t.get(audience_label(audience)).into_owned(),
                source: t.get(source_label(source)).into_owned(),
            },
            "sharing-default-source",
        ),
        PolicyState::NoDefault => PanelRow::marked(
            Msg::PermissionDefault,
            Msg::DefaultNone,
            "sharing-default-source",
        ),
        PolicyState::Failed => PanelRow::new(Msg::PermissionDefault, Msg::DefaultFailed),
        PolicyState::Loading => PanelRow::new(Msg::PermissionDefault, Msg::DefaultLoading),
    };
    let choice = match visibility.as_str() {
        crate::machine_text::STANCE_ONLY_ME => Msg::StanceChoiceOnlyMe,
        crate::machine_text::STANCE_TOPIC_MEMBERS => Msg::StanceChoiceMembers,
        _ => Msg::FormChooseExplicitly,
    };
    {
        let machine_stance_only_me = crate::machine_text::STANCE_ONLY_ME;
        let machine_stance_oppose = crate::machine_text::STANCE_OPPOSE;
        let machine_stance_support = crate::machine_text::STANCE_SUPPORT;
        let machine_stance_topic_members = crate::machine_text::STANCE_TOPIC_MEMBERS;
        let machine_stance_undecided = crate::machine_text::STANCE_UNDECIDED;
        rsx! {
            FormShell {
                base: base.clone(),
                name: t.get(Msg::RecordStanceFormName).into_owned(),
                submit: t.get(Msg::RecordStanceSubmit).into_owned(),
                working: t.get(Msg::FormSubmitting).into_owned(),
                busy,
                status,
                onsubmit,
                SelectControl {
                    id: StanceSpec::field_id(StanceField::Position, &base),
                    label: t.get(Msg::StancePositionLabel).into_owned(),
                    options: vec![
                        (machine_stance_support.to_owned(), t.get(Msg::StanceSupport).into_owned()),
                        (machine_stance_oppose.to_owned(), t.get(Msg::StanceOppose).into_owned()),
                        (machine_stance_undecided.to_owned(), t.get(Msg::StanceUndecided).into_owned()),
                    ],
                    value: draft.position.clone(),
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    error: error(StanceField::Position),
                    onchange: move |event: FormEvent| onedit.call(StanceEdit::Position(event.value())),
                }
                InputControl {
                    id: StanceSpec::field_id(StanceField::Reason, &base),
                    label: t.get(Msg::ReasonLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.reason.clone()),
                    error: error(StanceField::Reason),
                    oninput: move |event: FormEvent| onedit.call(StanceEdit::Reason(event.value())),
                }
                SelectControl {
                    id: StanceSpec::field_id(StanceField::Visibility, &base),
                    label: t.get(Msg::VisibilityLabel).into_owned(),
                    options: vec![
                        (machine_stance_only_me.to_owned(), t.get(Msg::AudienceOnlyMe).into_owned()),
                        (machine_stance_topic_members.to_owned(), t.get(Msg::AudienceTopicMembers).into_owned()),
                    ],
                    value: visibility,
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    error: error(StanceField::Visibility),
                    onchange: move |event: FormEvent| onedit.call(StanceEdit::Visibility(event.value())),
                }
                PermissionPanel {
                    id: "{base}-permission",
                    heading: Msg::PermissionHeading,
                    rows: vec![default_row, PanelRow::new(Msg::PermissionChoice, choice)],
                    note: Some(Msg::PermissionStanceDefaultNote),
                }
            }
        }
    }
}

/// The "Record your stance" form on the frame's state. The sharing policy is
/// read once for its default visibility; it never pins the draft's version.
#[component]
pub(crate) fn StanceForm(
    wire: Rc<TopicUnderstandingWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "record-stance".to_owned();
    let topic_id = wire.topic_id;
    let form = use_form(
        frame.understanding_forms.stance,
        Uuid::nil(),
        topic_id,
        base.clone(),
        reload_generation,
    );
    let policy =
        use_resource(move || crate::sharing_policy::read_sharing_policy(topic_id.to_string()));
    let (default_visibility, state) = match &*policy.read() {
        Some(Ok(policy)) => (
            RegistrationKind::Stance.audience(policy).map(str::to_owned),
            match (&policy.effective_default, &policy.source) {
                (Some(audience), Some(source)) => PolicyState::Default {
                    audience: audience.clone(),
                    source: source.clone(),
                },
                _ => PolicyState::NoDefault,
            },
        ),
        Some(Err(_)) => (None, PolicyState::Failed),
        None => (None, PolicyState::Loading),
    };
    let ctx = StanceCtx {
        topic_version: wire.topic_version,
        default_visibility: default_visibility.clone(),
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RecordStanceOpen,
            outcome: Msg::StanceRecorded,
            offered: true,
            on_demand,
            data: reads,
            StanceFormView {
                base,
                draft,
                default_visibility,
                policy: state,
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
    use ideapot_wire::MessageCodeWire;

    use crate::form::{FormModel, Submission};

    const TOPIC: Uuid = Uuid::from_u128(9);

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn question(n: u128) -> KeyQuestionWire {
        KeyQuestionWire {
            question_id: id(n),
            question: format!("Question {n}"),
            posed_by: "member".into(),
            posed_at_micros: 0,
        }
    }

    fn read(topic_version: u64, questions: &[u128]) -> TopicUnderstandingWire {
        TopicUnderstandingWire {
            schema_version: 1,
            topic_id: TOPIC,
            topic_version,
            read_at_micros: 0,
            key_questions: questions.iter().map(|n| question(*n)).collect(),
            my_checks: vec![],
            my_stances: vec![],
            shared_stances: vec![],
            my_key_questions: None,
        }
    }

    fn ctx(topic_version: u64, questions: &[u128]) -> CheckCtx {
        CheckCtx {
            data: Rc::new(read(topic_version, questions)),
        }
    }

    fn lost() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    fn sent<S: FormSpec>(model: &mut FormModel<S>) -> S::Request {
        match model.submit(TOPIC) {
            Submission::Send(request) => *request,
            _ => panic!("expected a request"),
        }
    }

    // ── The rules ──

    #[test]
    fn key_question_validation_names_the_field() {
        let issues = key_question_validate(&KeyQuestionDraft {
            question: "  \n ".into(),
        });
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(KeyQuestionField::Question)
        );
        assert_eq!(
            issues.message_of(KeyQuestionField::Question),
            Some(&Msg::KeyQuestionRequired)
        );
        // Positive control: a question has no problem.
        assert!(key_question_validate(&KeyQuestionDraft {
            question: "Which scope?".into()
        })
        .is_empty());
        // The server's sentence is tied to the field.
        assert_eq!(
            KeyQuestionSpec::server_field(crate::test_support::refusal(
                ideapot_wire::MessageCodeWire::Required {
                    field: ideapot_wire::RefusalFieldWire::KeyQuestion
                }
            )),
            Some(KeyQuestionField::Question)
        );
        assert_eq!(
            KeyQuestionSpec::server_field(crate::test_support::refusal(
                ideapot_wire::MessageCodeWire::Required {
                    field: ideapot_wire::RefusalFieldWire::Reason
                }
            )),
            None
        );
    }

    fn fields(issues: &Issues<StanceField>) -> Vec<StanceField> {
        [
            StanceField::Position,
            StanceField::Reason,
            StanceField::Visibility,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    #[test]
    fn stance_validation_reports_every_issue_in_field_order() {
        let issues = stance_validate(&StanceDraft::default());
        assert_eq!(
            fields(&issues),
            [
                StanceField::Position,
                StanceField::Reason,
                StanceField::Visibility
            ]
        );
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(StanceField::Position)
        );
        assert_eq!(issues.len(), 3);
        // Positive control: a corrected field alone has no problem any more.
        let mut draft = StanceDraft {
            position: "Support".into(),
            ..StanceDraft::default()
        };
        assert_eq!(
            fields(&stance_validate(&draft)),
            [StanceField::Reason, StanceField::Visibility]
        );
        draft.reason = "Because".into();
        draft.visibility = "Holder".into();
        assert!(stance_validate(&draft).is_empty());
        // A blank reason is a missing one.
        draft.reason = "   ".into();
        assert_eq!(fields(&stance_validate(&draft)), [StanceField::Reason]);
    }

    #[test]
    fn checking_without_questions_is_blocked_with_its_reason() {
        // No key question and no private set: nothing to check against.
        assert!(check_blocked(&read(3, &[])));
        // A key question, or a current private set alone, is something.
        assert!(!check_blocked(&read(3, &[1])));
        let mut with_set = read(3, &[]);
        with_set.my_key_questions = Some(PersonalKeyQuestionSetWire {
            set_id: id(50),
            topic_version: 3,
            status: PersonalSetStatusWire::Current,
            source_check: 1,
            adopted_at_micros: 0,
            included_in_latest_check: false,
            questions: vec![],
        });
        assert!(!check_blocked(&with_set));
        // A set that no longer applies is nothing.
        for status in [
            PersonalSetStatusWire::Superseded,
            PersonalSetStatusWire::Stale,
            PersonalSetStatusWire::Revoked,
        ] {
            let mut gone = with_set.clone();
            gone.my_key_questions.as_mut().unwrap().status = status;
            assert!(check_blocked(&gone), "{status:?}");
        }
    }

    #[test]
    fn check_requests_keep_question_order_and_omit_blank_answers() {
        let order = [id(1), id(2), id(3), id(4)];
        let answers = BTreeMap::from([(id(1), " Answer ".to_owned()), (id(2), " \n ".to_owned())]);
        let unclear = BTreeMap::from([(id(3), true)]);
        assert_eq!(
            alignment_answers(&order, &answers, &unclear),
            vec![
                KeyQuestionAnswerInputWire {
                    question_id: id(1),
                    answer: " Answer ".into(),
                    meaning_unclear: false,
                },
                KeyQuestionAnswerInputWire {
                    question_id: id(3),
                    answer: String::new(),
                    meaning_unclear: true,
                },
            ]
        );
        // The order is the draft's, not the map's: a later question follows.
        let reversed = [id(3), id(1)];
        let both = BTreeMap::from([(id(1), "a".to_owned()), (id(3), "c".to_owned())]);
        let ids: Vec<Uuid> = alignment_answers(&reversed, &both, &BTreeMap::new())
            .iter()
            .map(|answer| answer.question_id)
            .collect();
        assert_eq!(ids, [id(3), id(1)]);
        // A question outside the order is not answered.
        assert!(alignment_answers(&[id(9)], &both, &BTreeMap::new()).is_empty());
    }

    fn shape() -> PersonalShape {
        PersonalShape {
            set_id: id(50),
            questions: vec![(id(61), 1), (id(62), 2)],
        }
    }

    #[test]
    fn private_answers_send_every_point_unmarked_by_default() {
        let text = BTreeMap::from([(id(62), " Second answer ".to_owned())]);
        let marks = BTreeMap::from([
            ((id(62), 1), MisunderstandingMarkWire::Disagree),
            // A mark for a point or question the set does not have is ignored.
            ((id(62), 5), MisunderstandingMarkWire::Understood),
            ((id(99), 0), MisunderstandingMarkWire::Understood),
        ]);
        assert_eq!(
            personal_request(&shape(), &text, &marks),
            PersonalAnswersInputWire {
                set_id: id(50),
                answers: vec![
                    PersonalAnswerInputWire {
                        question_id: id(61),
                        answer: String::new(),
                        marks: vec![MisunderstandingMarkWire::Unmarked],
                    },
                    PersonalAnswerInputWire {
                        question_id: id(62),
                        answer: " Second answer ".into(),
                        marks: vec![
                            MisunderstandingMarkWire::Unmarked,
                            MisunderstandingMarkWire::Disagree,
                        ],
                    },
                ],
            }
        );
        // With nothing entered every question is present and every point unmarked.
        let untouched = personal_request(&shape(), &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(untouched.answers.len(), 2);
        for (answer, (_, points)) in untouched.answers.iter().zip(&shape().questions) {
            assert_eq!(answer.answer, "");
            assert_eq!(answer.marks.len(), *points);
            assert!(answer
                .marks
                .iter()
                .all(|mark| *mark == MisunderstandingMarkWire::Unmarked));
        }
    }

    #[test]
    fn alignment_answers_never_carry_private_answers() {
        // The private text map is separate; a private question's id in the
        // shared map cannot add it to the shared answers, because the shared
        // answers follow the topic's key questions only.
        let shared = [id(70)];
        let answers = BTreeMap::from([
            (id(70), "Shared answer".to_owned()),
            (id(61), "Private answer".to_owned()),
        ]);
        let sent = alignment_answers(&shared, &answers, &BTreeMap::new());
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].question_id, id(70));
    }

    // ── The draft across a conflict and a read again ──

    #[test]
    fn a_conflicted_understanding_draft_is_kept_and_repinned_on_read_again() {
        let mut model = FormModel::<CheckSpec>::default();
        model.observe_reload(0);
        let first = ctx(3, &[1, 2]);
        model.pin(&first);
        model.edit(CheckEdit::Answer(id(1), "First answer".into()));
        model.edit(CheckEdit::Reason("My reason".into()));
        let request = sent(&mut model);
        assert!(matches!(
            request.action,
            UnderstandingActionWire::RecordAlignment {
                topic_version: 3,
                ..
            }
        ));
        // Someone moved the topic and added a question: the server conflicts.
        let generation = model.generation;
        let _ = model.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::ContextChanged,
            )),
        );
        assert!(model.retry.conflicted);
        // The header's read again keeps what the member wrote and drops what
        // the conflict pinned.
        model.observe_reload(1);
        assert_eq!(model.draft.reason, "My reason");
        assert_eq!(
            model.draft.answers.get(&id(1)).map(String::as_str),
            Some("First answer")
        );
        assert_eq!(model.draft.topic_version, None);
        assert!(
            !model.following,
            "the draft is the member's, not the read's"
        );
        assert!(model.status.is_none() && model.issues.is_empty());
        // The next touch pins the current version and the questions now there;
        // the next submission is a new command at that version.
        let current = ctx(4, &[1, 2, 5]);
        model.pin(&current);
        model.edit(CheckEdit::Answer(id(5), "Late answer".into()));
        let again = sent(&mut model);
        assert_ne!(again.command_id, request.command_id);
        match &again.action {
            UnderstandingActionWire::RecordAlignment {
                topic_version,
                answers,
                reason,
                ..
            } => {
                assert_eq!(*topic_version, 4);
                assert_eq!(reason, "My reason");
                let ids: Vec<Uuid> = answers.iter().map(|answer| answer.question_id).collect();
                assert_eq!(ids, [id(1), id(5)]);
            }
            other => panic!("{other:?}"),
        }

        // The stance is kept the same way.
        let mut stance = FormModel::<StanceSpec>::default();
        stance.observe_reload(0);
        let at_three = StanceCtx {
            topic_version: 3,
            default_visibility: Some(crate::machine_text::STANCE_ONLY_ME.into()),
        };
        stance.pin(&at_three);
        stance.edit(StanceEdit::Position(
            crate::machine_text::STANCE_SUPPORT.into(),
        ));
        stance.edit(StanceEdit::Reason("Because".into()));
        let first = sent(&mut stance);
        let generation = stance.generation;
        let _ = stance.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::ContextChanged,
            )),
        );
        stance.observe_reload(1);
        assert_eq!(stance.draft.reason, "Because");
        assert_eq!(stance.draft.position, crate::machine_text::STANCE_SUPPORT);
        let at_four = StanceCtx {
            topic_version: 4,
            default_visibility: Some(crate::machine_text::STANCE_ONLY_ME.into()),
        };
        stance.pin(&at_four);
        let second = sent(&mut stance);
        assert_ne!(second.command_id, first.command_id);
        assert!(matches!(
            second.action,
            UnderstandingActionWire::RecordStance {
                topic_version: 4,
                ..
            }
        ));
    }

    #[test]
    fn a_key_question_draft_is_discarded_by_read_again() {
        // The one form of the screen that is not drafted against a version
        // does not survive a conflict (a question is cheap to write again).
        let mut model = FormModel::<KeyQuestionSpec>::default();
        model.observe_reload(0);
        model.pin(&());
        model.edit(KeyQuestionEdit("A question".into()));
        let _ = sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::ContextChanged,
            )),
        );
        model.observe_reload(1);
        assert_eq!(model.draft, KeyQuestionDraft::default());
    }

    fn model_with_stance_touched(model: &mut FormModel<StanceSpec>, ctx: &StanceCtx) {
        model.pin(ctx);
        model.edit(StanceEdit::Position(
            crate::machine_text::STANCE_OPPOSE.into(),
        ));
    }

    #[test]
    fn the_stance_visibility_follows_the_default_until_chosen() {
        let without = StanceCtx {
            topic_version: 3,
            default_visibility: None,
        };
        let with = StanceCtx {
            topic_version: 3,
            default_visibility: Some(crate::machine_text::STANCE_TOPIC_MEMBERS.into()),
        };
        // Untouched, the draft is what the read says, and a default that
        // comes late is drawn without pinning anything.
        let mut model = FormModel::<StanceSpec>::default();
        assert_eq!(model.shown(&without).visibility, "");
        assert_eq!(
            model.shown(&with).visibility,
            crate::machine_text::STANCE_TOPIC_MEMBERS
        );
        assert!(model.following && model.draft.topic_version.is_none());

        // Touched before the default arrived: the next touch or submission
        // takes it, as long as the member has not chosen.
        model_with_stance_touched(&mut model, &without);
        assert_eq!(model.draft.visibility, "");
        assert!(!model.draft.visibility_chosen);
        model.pin(&with);
        assert_eq!(
            model.draft.visibility,
            crate::machine_text::STANCE_TOPIC_MEMBERS
        );

        // Once chosen (an explicit "Choose explicitly" is a choice) the
        // default never overwrites it, however late it comes.
        model.edit(StanceEdit::Visibility(String::new()));
        assert!(model.draft.visibility_chosen);
        let other = StanceCtx {
            topic_version: 3,
            default_visibility: Some(crate::machine_text::STANCE_ONLY_ME.into()),
        };
        model.pin(&other);
        assert_eq!(model.draft.visibility, "");
        model.edit(StanceEdit::Visibility(
            crate::machine_text::STANCE_ONLY_ME.into(),
        ));
        model.pin(&with);
        assert_eq!(model.draft.visibility, crate::machine_text::STANCE_ONLY_ME);
        // The three problems of an empty choice show with the others.
        model.edit(StanceEdit::Visibility(String::new()));
        assert!(stance_validate(&model.draft)
            .message_of(StanceField::Visibility)
            .is_some());
    }

    #[test]
    fn a_new_stance_draft_starts_from_the_default_again() {
        let with = StanceCtx {
            topic_version: 3,
            default_visibility: Some(crate::machine_text::STANCE_ONLY_ME.into()),
        };
        let mut model = FormModel::<StanceSpec>::default();
        model.pin(&with);
        model.edit(StanceEdit::Position(
            crate::machine_text::STANCE_SUPPORT.into(),
        ));
        model.edit(StanceEdit::Reason("Because".into()));
        model.edit(StanceEdit::Visibility(
            crate::machine_text::STANCE_TOPIC_MEMBERS.into(),
        ));
        let _ = sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(generation, Ok(id(4)));
        // The member's choice is gone with the draft: the form follows the
        // read, and the sharing default, again.
        assert!(model.following);
        let shown = model.shown(&with);
        assert_eq!(shown.position, "");
        assert_eq!(shown.reason, "");
        assert_eq!(shown.visibility, crate::machine_text::STANCE_ONLY_ME);
        assert!(!shown.visibility_chosen);
    }

    #[test]
    fn an_unknown_check_resubmits_the_same_request() {
        let mut model = FormModel::<CheckSpec>::default();
        let current = ctx(3, &[1]);
        model.pin(&current);
        model.edit(CheckEdit::Answer(id(1), "Answer".into()));
        model.edit(CheckEdit::Reason("Because".into()));
        let first = sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
        // A changed input is not sent, and says so.
        model.edit(CheckEdit::Reason("Because, differently".into()));
        assert!(matches!(model.submit(TOPIC), Submission::Edited));
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        // The same input confirms it with the same command.
        model.edit(CheckEdit::Reason("Because".into()));
        assert_eq!(sent(&mut model), first);
    }

    // ── The forms as drawn ──

    fn render<P: Clone + PartialEq + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[derive(Clone, PartialEq)]
    struct KeyShown {
        issues: Vec<Issue<KeyQuestionField>>,
    }

    #[component]
    fn KeyHarness(shown: KeyShown) -> Element {
        rsx! {
            KeyQuestionFormView {
                base: "add-key-question",
                draft: KeyQuestionDraft::default(),
                issues: Issues::new(shown.issues.clone()),
                status: None,
                busy: false,
            }
        }
    }

    #[derive(Clone, PartialEq)]
    struct StanceShown {
        issues: Vec<Issue<StanceField>>,
        status: Option<FormStatus>,
        draft: StanceDraft,
        default_visibility: Option<String>,
        policy: PolicyState,
        locale: ideapot_wire::UiLocale,
    }

    #[component]
    fn StanceHarness(shown: StanceShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            StanceFormView {
                base: "record-stance",
                draft: shown.draft.clone(),
                default_visibility: shown.default_visibility.clone(),
                policy: shown.policy.clone(),
                issues: Issues::new(shown.issues.clone()),
                status: shown.status.clone(),
                busy: false,
            }
        }
    }

    fn stance_html(shown: StanceShown) -> String {
        render(StanceHarness, StanceHarnessProps { shown })
    }

    fn stance_shown() -> StanceShown {
        StanceShown {
            issues: vec![],
            status: None,
            draft: StanceDraft::default(),
            default_visibility: Some(crate::machine_text::STANCE_ONLY_ME.into()),
            policy: PolicyState::Default {
                audience: "Only me".into(),
                source: "Workspace default".into(),
            },
            locale: ideapot_wire::UiLocale::En,
        }
    }

    #[test]
    fn the_stance_form_shows_the_default_and_the_effect_of_the_choice() {
        let html = stance_html(stance_shown());
        // Default and choice are rows of the form's permission-panel.
        assert!(
            html.contains("data-component=\"permission-panel\""),
            "{html}"
        );
        assert!(
            html.contains("Default: Only me · Workspace default. You can change this selection."),
            "{html}"
        );
        assert!(
            html.contains("data-component=\"sharing-default-source\""),
            "{html}"
        );
        assert!(html.contains("Only you can see this stance."), "{html}");
        // The visibility select takes the default until chosen.
        let visibility = &html[html.find("id=\"record-stance-visibility\"").unwrap()..];
        assert!(
            visibility.contains("<option value=\"Holder\" selected"),
            "{html}"
        );
        // Chosen to the members: the effect says so; chosen explicitly empty:
        // the panel says there is no choice yet.
        let mut members = stance_shown();
        members.draft = StanceDraft {
            visibility: crate::machine_text::STANCE_TOPIC_MEMBERS.into(),
            visibility_chosen: true,
            ..StanceDraft::default()
        };
        assert!(
            stance_html(members).contains("Every topic member can see this stance and its reason.")
        );
        let mut empty = stance_shown();
        empty.draft = StanceDraft {
            visibility_chosen: true,
            ..StanceDraft::default()
        };
        let html = stance_html(empty);
        assert!(!html.contains("Only you can see this stance."), "{html}");
        assert!(html.contains("Choose explicitly"), "{html}");
        // The default's other states.
        for (policy, text) in [
            (PolicyState::Loading, "Loading sharing default…"),
            (
                PolicyState::Failed,
                "Sharing defaults could not be loaded. Choose visibility explicitly.",
            ),
            (
                PolicyState::NoDefault,
                "No sharing default is set. Choose explicitly.",
            ),
        ] {
            let mut shown = stance_shown();
            shown.policy = policy;
            assert!(stance_html(shown).contains(text), "{text}");
        }
    }

    #[test]
    fn a_stance_form_with_problems_names_each_field_in_order_and_describes_each_control() {
        let mut shown = stance_shown();
        let issues = stance_validate(&StanceDraft::default());
        shown.issues = issues.clone().into_vec();
        shown.status = Some(FormStatus::Invalid(3));
        let html = stance_html(shown);
        assert!(
            html.contains("Not submitted: 3 fields need attention."),
            "{html}"
        );
        let order = [
            html.find("Choose a position").unwrap(),
            html.find("Reason is required").unwrap(),
            html.find("Choose who can see your stance").unwrap(),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        for field in ["position", "reason", "visibility"] {
            let id = format!("record-stance-{field}");
            let control = &html[html.find(&format!("id=\"{id}\"")).unwrap()..];
            let control = &control[..control.find('>').unwrap()];
            assert!(control.contains("aria-invalid=\"true\""), "{id}: {control}");
            assert!(
                control.contains(&format!("aria-describedby=\"{id}-error\"")),
                "{id}: {control}"
            );
        }
    }

    #[test]
    fn the_stance_form_with_problems_renders_korean_and_keeps_the_server_tokens() {
        let mut shown = stance_shown();
        shown.locale = ideapot_wire::UiLocale::Ko;
        shown.issues = stance_validate(&StanceDraft::default()).into_vec();
        shown.status = Some(FormStatus::Invalid(3));
        let html = stance_html(shown);
        for text in [
            "입장을 고르세요",
            "이유를 입력하세요",
            "입장을 볼 수 있는 사람을 고르세요",
            "공개 범위",
            "나만",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        // The server's request tokens are the same in both locales.
        for token in [
            "value=\"Support\"",
            "value=\"Holder\"",
            "value=\"TopicMembers\"",
        ] {
            assert!(html.contains(token), "{token}: {html}");
        }
        for english in [
            "Choose a position",
            "Reason is required",
            "Choose who can see your stance",
            "Choose explicitly",
        ] {
            assert!(!html.contains(english), "{english}: {html}");
        }
        // Positive control: the English render says them.
        let mut english = stance_shown();
        english.issues = stance_validate(&StanceDraft::default()).into_vec();
        assert!(stance_html(english).contains("Choose a position"));
    }

    /// Whether the control `id` is described by its error line, in `html`.
    fn linked(html: &str, id: &str, message: &str) -> bool {
        let Some(at) = html.find(&format!("id=\"{id}\"")) else {
            return false;
        };
        let control = &html[at..];
        let control = &control[..control.find('>').unwrap_or(control.len())];
        control.contains("aria-invalid=\"true\"")
            && control.contains(&format!("{id}-error"))
            && html.contains(&format!("id=\"{id}-error\""))
            && html.contains(message)
    }

    #[derive(Clone, PartialEq)]
    struct CheckShown {
        issues: Vec<Issue<CheckField>>,
    }

    #[component]
    fn CheckHarness(shown: CheckShown) -> Element {
        rsx! {
            CheckFormView {
                base: "check-understanding",
                data: Rc::new(read(3, &[1])),
                draft: CheckDraft::default(),
                issues: Issues::new(shown.issues.clone()),
                status: None,
                busy: false,
            }
        }
    }

    /// For each rendered form that maps `code`: whether it shows it on
    /// the field's control. `None` where the form does not map it.
    fn linked_per_form(code: MessageCodeWire) -> [Option<bool>; 3] {
        let refusal = crate::test_support::refusal(code);
        let message = crate::test_support::said(code);
        let message = message.as_str();
        let key = KeyQuestionSpec::server_field(refusal).map(|field| {
            let html = render(
                KeyHarness,
                KeyHarnessProps {
                    shown: KeyShown {
                        issues: vec![Issue {
                            field,
                            message: Msg::Refused(refusal),
                        }],
                    },
                },
            );
            linked(
                &html,
                &KeyQuestionSpec::field_id(field, "add-key-question"),
                message,
            )
        });
        let check = CheckSpec::server_field(refusal).map(|field| {
            let html = render(
                CheckHarness,
                CheckHarnessProps {
                    shown: CheckShown {
                        issues: vec![Issue {
                            field,
                            message: Msg::Refused(refusal),
                        }],
                    },
                },
            );
            linked(
                &html,
                &CheckSpec::field_id(field, "check-understanding"),
                message,
            )
        });
        let stance = StanceSpec::server_field(refusal).map(|field| {
            let mut shown = stance_shown();
            shown.issues = vec![Issue {
                field,
                message: Msg::Refused(refusal),
            }];
            let html = stance_html(shown);
            linked(
                &html,
                &StanceSpec::field_id(field, "record-stance"),
                message,
            )
        });
        [key, check, stance]
    }

    /// Whether the refusal of `code` shows on every rendered S-07 form that
    /// maps it, and on at least one.
    pub(crate) fn server_code_is_linked(code: MessageCodeWire) -> bool {
        let found = linked_per_form(code);
        found.iter().flatten().any(|linked| *linked) && found.iter().flatten().all(|linked| *linked)
    }

    /// A refusal and the field each S-07 form puts it on (`None`: that form
    /// does not map it).
    struct Mapping {
        code: MessageCodeWire,
        key: Option<KeyQuestionField>,
        check: Option<CheckField>,
        stance: Option<StanceField>,
    }

    /// Every refusal an S-07 form maps.
    fn expected_mappings() -> [Mapping; 4] {
        use ideapot_wire::RefusalFieldWire as F;
        let row = |code, key, check, stance| Mapping {
            code,
            key,
            check,
            stance,
        };
        [
            row(
                MessageCodeWire::Required {
                    field: F::KeyQuestion,
                },
                Some(KeyQuestionField::Question),
                None,
                None,
            ),
            row(
                MessageCodeWire::Required {
                    field: F::AlignmentReason,
                },
                None,
                Some(CheckField::Reason),
                Some(StanceField::Reason),
            ),
            row(
                MessageCodeWire::Choose {
                    field: F::StancePosition,
                },
                None,
                None,
                Some(StanceField::Position),
            ),
            row(
                MessageCodeWire::Choose {
                    field: F::Visibility,
                },
                None,
                None,
                Some(StanceField::Visibility),
            ),
        ]
    }

    #[test]
    fn every_mapped_understanding_refusal_is_linked_on_each_rendered_form() {
        for Mapping {
            code,
            key,
            check,
            stance,
        } in expected_mappings()
        {
            let refusal = crate::test_support::refusal(code);
            // Each form maps the code to exactly its field (or to nothing).
            assert_eq!(
                KeyQuestionSpec::server_field(refusal),
                key,
                "key question: {code:?}"
            );
            assert_eq!(CheckSpec::server_field(refusal), check, "check: {code:?}");
            assert_eq!(
                StanceSpec::server_field(refusal),
                stance,
                "stance: {code:?}"
            );
            // And the rendered control of each mapping form shows it.
            assert_eq!(
                linked_per_form(code),
                [key.map(|_| true), check.map(|_| true), stance.map(|_| true)],
                "{code:?}"
            );
        }
        // Completeness: no other closed code is mapped by an S-07 form (a
        // mapping added without its entry above fails here).
        for code in MessageCodeWire::SAMPLES {
            if code.field() == Some(ideapot_wire::RefusalFieldWire::KeyQuestion) {
                // The refusals of the key question's own limits.
                assert_eq!(linked_per_form(*code), [Some(true), None, None], "{code:?}");
                continue;
            }
            assert_eq!(linked_per_form(*code), [None, None, None], "{code:?}");
        }
        // Negative controls: the check detects a control that does not show
        // the sentence, and codes of other forms' fields are tied to nothing.
        let without = render(
            CheckHarness,
            CheckHarnessProps {
                shown: CheckShown { issues: vec![] },
            },
        );
        assert!(!linked(
            &without,
            "check-understanding-reason",
            &crate::test_support::said(MessageCodeWire::Required {
                field: ideapot_wire::RefusalFieldWire::AlignmentReason
            })
        ));
        assert!(!server_code_is_linked(MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::DecisionWording
        }));
    }

    #[test]
    fn the_key_question_form_hints_then_names_its_problem() {
        let html = render(
            KeyHarness,
            KeyHarnessProps {
                shown: KeyShown {
                    issues: key_question_validate(&KeyQuestionDraft::default()).into_vec(),
                },
            },
        );
        let id = "add-key-question-question";
        assert!(
            html.contains(&format!("aria-describedby=\"{id}-hint {id}-error\"")),
            "{html}"
        );
        assert!(
            html.contains("Every key question must be answered for alignment."),
            "{html}"
        );
        assert!(html.contains("Key question is required"), "{html}");
    }

    // ── The check one question at a time ──

    #[test]
    fn a_question_text_that_says_nothing_is_told_by_its_fallback_only() {
        for empty in ["", "   ", "?", " ? ", "??", "？", "\n?\t"] {
            assert!(question_text_empty(empty), "{empty:?}");
        }
        for said in ["Who signs?", "? first", "What", "0"] {
            assert!(!question_text_empty(said), "{said:?}");
        }
        let en = Text::new(ideapot_wire::UiLocale::En);
        let ko = Text::new(ideapot_wire::UiLocale::Ko);
        assert_eq!(question_label("?", en), "Question without text");
        assert_eq!(question_label("  ", en), "Question without text");
        assert_eq!(question_label("Who signs?", en), "Who signs?");
        assert_ne!(question_label("?", ko), "Question without text");
        assert_eq!(question_label("Who signs?", ko), "Who signs?");
    }

    /// A read at v3 with the given public questions (ids 1, 2, …) and, when
    /// `private` is not empty, a current private set (ids 61, 62, …).
    fn paged_read(public: &[&str], private: &[&str]) -> TopicUnderstandingWire {
        let mut data = read(3, &[]);
        data.key_questions = public
            .iter()
            .zip(1u128..)
            .map(|(text, n)| KeyQuestionWire {
                question: (*text).to_owned(),
                ..question(n)
            })
            .collect();
        if !private.is_empty() {
            data.my_key_questions = Some(PersonalKeyQuestionSetWire {
                set_id: id(50),
                topic_version: 3,
                status: PersonalSetStatusWire::Current,
                source_check: 1,
                adopted_at_micros: 0,
                included_in_latest_check: false,
                questions: private
                    .iter()
                    .zip(61u128..)
                    .map(
                        |(text, n)| ideapot_wire::understanding::PersonalKeyQuestionWire {
                            question_id: id(n),
                            question: (*text).to_owned(),
                            edited: false,
                            misunderstandings: vec!["A point".into()],
                        },
                    )
                    .collect(),
            });
        }
        data
    }

    #[derive(Clone, PartialEq)]
    struct PagerShown {
        data: Rc<TopicUnderstandingWire>,
        draft: CheckDraft,
        locale: ideapot_wire::UiLocale,
    }

    #[component]
    fn PagerHarness(shown: PagerShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            CheckFormView {
                base: "check-understanding",
                data: shown.data.clone(),
                draft: shown.draft.clone(),
                issues: Issues::new(Vec::new()),
                status: None,
                busy: false,
            }
        }
    }

    fn pager_shown(data: TopicUnderstandingWire) -> PagerShown {
        PagerShown {
            draft: CheckSpec::initial(&CheckCtx {
                data: Rc::new(data.clone()),
            }),
            data: Rc::new(data),
            locale: ideapot_wire::UiLocale::En,
        }
    }

    fn pager_html(shown: PagerShown) -> String {
        render(PagerHarness, PagerHarnessProps { shown })
    }

    /// The whole tag of the element `id` in `html`.
    fn tag_of<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id} is drawn: {html}"));
        let start = html[..at].rfind('<').expect("an opening tag");
        let from = &html[start..];
        &from[..from.find('>').unwrap_or(from.len())]
    }

    /// The step around the control `id` (the `div` of a question, or the one
    /// around the reason) carries `hidden`.
    fn step_hidden(html: &str, id: &str) -> bool {
        let before = &html[..html.find(&format!("id=\"{id}\"")).expect("the control")];
        let start = ["<div class=\"stack-tight\"", "<div hidden", "<div>"]
            .iter()
            .filter_map(|opener| before.rfind(opener))
            .max()
            .expect("its step");
        let wrapper = &before[start..];
        wrapper[..wrapper.find('>').expect("a tag")].contains("hidden=true")
    }

    #[test]
    fn no_question_and_one_question_draw_no_pager() {
        // No question: blocked by the form's opener as today; the form itself
        // keeps its reason and its submit button, with no pager chrome.
        let none = pager_html(pager_shown(paged_read(&[], &[])));
        // One public question, or one private question alone.
        let one = pager_html(pager_shown(paged_read(&["Who signs?"], &[])));
        let private = pager_html(pager_shown(paged_read(&[], &["Mine?"])));
        for html in [&none, &one, &private] {
            for chrome in [
                "check-understanding-step",
                "check-understanding-pager",
                "check-understanding-next",
                "check-understanding-previous",
                "Question navigation",
            ] {
                assert!(!html.contains(chrome), "{chrome}: {html}");
            }
            assert!(html.contains("id=\"check-understanding-submit\""), "{html}");
            assert!(!html.contains("hidden=true"), "{html}");
            assert!(html.contains("id=\"check-understanding-reason\""), "{html}");
        }
        assert!(one.contains("Who signs?"), "{one}");
        assert!(private.contains("Mine?"), "{private}");
    }

    #[test]
    fn many_questions_show_one_at_a_time_with_the_reason_and_submit_on_the_last() {
        let shown = pager_shown(paged_read(&["First?", "Second?"], &["Mine?"]));
        let html = pager_html(shown.clone());
        // The indicator and the controls: only Next on the first step, never
        // a submit button yet.
        assert!(html.contains("Question 1 of 3"), "{html}");
        assert!(tag_of(&html, "check-understanding-step").contains("role=\"status\""));
        assert!(
            html.contains("aria-label=\"Question navigation\""),
            "{html}"
        );
        let next = tag_of(&html, "check-understanding-next");
        assert!(next.contains("type=\"button\""), "{next}");
        assert!(html.contains(">Next question<"), "{html}");
        assert!(!html.contains("check-understanding-previous"), "{html}");
        assert!(!html.contains("check-understanding-submit"), "{html}");
        // Only the first question is on the screen; the others stay drawn,
        // hidden, with their fields.
        assert!(
            !step_hidden(&html, "check-understanding-answer-0"),
            "{html}"
        );
        assert!(step_hidden(&html, "check-understanding-answer-1"), "{html}");
        let private_group = &html[..html.find("id=\"check-understanding-private\"").unwrap()];
        assert!(
            private_group[private_group.rfind("<div").unwrap()..].contains("hidden=true"),
            "{html}"
        );
        assert!(
            step_hidden(&html, "check-understanding-reason"),
            "the reason waits for the last step: {html}"
        );
        // Every key question is posed to the server, hidden or not.
        let UnderstandingActionWire::RecordAlignment { .. } =
            CheckSpec::request(TOPIC, &shown.draft).action
        else {
            panic!("a check records an alignment");
        };
    }

    /// The form drawn in a virtual DOM that takes clicks on its controls as
    /// the browser would send them.
    struct Pager {
        dom: VirtualDom,
        ids: BTreeMap<String, dioxus::dioxus_core::ElementId>,
    }

    impl Pager {
        fn new(shown: PagerShown) -> Self {
            use dioxus::html::SerializedHtmlEventConverter;
            dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
            let mut pager = Self {
                dom: VirtualDom::new_with_props(PagerHarness, PagerHarnessProps { shown }),
                ids: BTreeMap::new(),
            };
            let mutations = pager.dom.rebuild_to_vec();
            pager.learn(mutations.edits);
            pager
        }

        fn learn(&mut self, edits: Vec<dioxus::dioxus_core::Mutation>) {
            for edit in edits {
                if let dioxus::dioxus_core::Mutation::SetAttribute {
                    name: "id",
                    value: dioxus::dioxus_core::AttributeValue::Text(value),
                    id,
                    ..
                } = edit
                {
                    self.ids.insert(value, id);
                }
            }
        }

        fn html(&self) -> String {
            dioxus_ssr::render(&self.dom)
        }

        /// Clicks the control `id`, then draws the form.
        fn click(&mut self, id: &str) -> String {
            use dioxus::html::{PlatformEventData, SerializedMouseData};
            let element = *self
                .ids
                .get(id)
                .unwrap_or_else(|| panic!("{id} is drawn: {}", self.html()));
            let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
            self.dom.runtime().handle_event(
                "click",
                Event::new(std::rc::Rc::new(data), true).into_any(),
                element,
            );
            for _ in 0..4 {
                let mutations = self.dom.render_immediate_to_vec();
                self.learn(mutations.edits);
            }
            self.html()
        }
    }

    #[test]
    fn next_and_previous_move_the_step_and_leave_every_draft_as_it_was() {
        let mut shown = pager_shown(paged_read(&["First?", "Second?"], &["Mine?"]));
        shown.draft.answers.insert(id(1), "My first".into());
        shown.draft.answers.insert(id(2), "My second".into());
        shown.draft.unclear.insert(id(2), true);
        shown.draft.private_text.insert(id(61), "My private".into());
        shown
            .draft
            .marks
            .insert((id(61), 0), MisunderstandingMarkWire::Disagree);
        shown.draft.reason = "My reason".into();
        let before = CheckSpec::request(TOPIC, &shown.draft).action;
        let mut pager = Pager::new(shown.clone());
        let start = pager.html();
        assert!(start.contains("Question 1 of 3"), "{start}");
        // Next: the second question is shown, Previous appears, still no submit.
        let second = pager.click("check-understanding-next");
        assert!(second.contains("Question 2 of 3"), "{second}");
        assert!(
            step_hidden(&second, "check-understanding-answer-0"),
            "{second}"
        );
        assert!(
            !step_hidden(&second, "check-understanding-answer-1"),
            "{second}"
        );
        assert!(
            second.contains("id=\"check-understanding-previous\""),
            "{second}"
        );
        assert!(!second.contains("check-understanding-submit"), "{second}");
        // Next again: the private question, with the reason, submit and no Next.
        let third = pager.click("check-understanding-next");
        assert!(third.contains("Question 3 of 3"), "{third}");
        assert!(
            step_hidden(&third, "check-understanding-answer-1"),
            "{third}"
        );
        assert!(
            !step_hidden(&third, "check-understanding-private-answer-0"),
            "{third}"
        );
        assert!(
            !step_hidden(&third, "check-understanding-reason"),
            "{third}"
        );
        assert!(
            third.contains("id=\"check-understanding-submit\""),
            "{third}"
        );
        assert!(!third.contains("check-understanding-next"), "{third}");
        // Previous twice: the first question again.
        pager.click("check-understanding-previous");
        let first = pager.click("check-understanding-previous");
        assert!(first.contains("Question 1 of 3"), "{first}");
        assert!(
            !step_hidden(&first, "check-understanding-answer-0"),
            "{first}"
        );
        assert!(!first.contains("check-understanding-previous"), "{first}");
        // Every draft is as it was on every step, and so is the request.
        for html in [&start, &second, &third, &first] {
            for kept in ["My first", "My second", "My private", "My reason"] {
                assert!(html.contains(kept), "{kept}: {html}");
            }
            assert!(
                tag_of(html, "check-understanding-unclear-1").contains("checked"),
                "{html}"
            );
            assert!(
                tag_of(html, "check-understanding-mark-0-0-disagree").contains("checked"),
                "{html}"
            );
        }
        assert_eq!(CheckSpec::request(TOPIC, &shown.draft).action, before);
    }

    #[test]
    fn a_question_text_of_question_marks_is_named_by_the_fallback_and_still_requested() {
        // Every step is drawn (the hidden ones too) with the drafts the form
        // was given; a question whose text is `?` is named by the fallback
        // while its id, its `?` answer and its unclear mark go in the request.
        let mut shown = pager_shown(paged_read(&["First?", "?"], &["Mine?"]));
        shown.draft.answers.insert(id(1), "My first".into());
        shown.draft.answers.insert(id(2), "?".into());
        shown.draft.unclear.insert(id(2), true);
        shown.draft.private_text.insert(id(61), "My private".into());
        shown.draft.reason = "My reason".into();
        let html = pager_html(shown.clone());
        for kept in ["My first", "My private", "My reason"] {
            assert!(html.contains(kept), "{kept}: {html}");
        }
        // The unclear mark of a hidden step is still checked.
        assert!(
            tag_of(&html, "check-understanding-unclear-1").contains("checked"),
            "{html}"
        );
        // The question whose text is `?` is named by the fallback, in its
        // field and in the name of its unclear mark.
        assert!(html.contains("Question without text"), "{html}");
        assert!(
            html.contains("I don&#39;t understand this question: Question without text")
                || html.contains("I don't understand this question: Question without text"),
            "{html}"
        );
        // The request: both public ids in order, the `?` answer (an answer),
        // the unclear mark, then the private answers: as before the pager.
        let UnderstandingActionWire::RecordAlignment {
            answers, personal, ..
        } = CheckSpec::request(TOPIC, &shown.draft).action
        else {
            panic!("a check records an alignment");
        };
        assert_eq!(
            answers
                .iter()
                .map(|answer| (
                    answer.question_id,
                    answer.answer.as_str(),
                    answer.meaning_unclear
                ))
                .collect::<Vec<_>>(),
            [(id(1), "My first", false), (id(2), "?", true)]
        );
        let personal = personal.expect("the private set is answered");
        assert_eq!(personal.answers.len(), 1);
        assert_eq!(personal.answers[0].answer, "My private");
    }

    #[test]
    fn a_question_without_text_stays_in_the_request_when_answered_or_unclear() {
        let data = paged_read(&["", "?", "Real?"], &[]);
        let order: Vec<Uuid> = data.key_questions.iter().map(|q| q.question_id).collect();
        let answers = BTreeMap::from([(id(2), "?".to_owned())]);
        let unclear = BTreeMap::from([(id(1), true)]);
        let sent = alignment_answers(&order, &answers, &unclear);
        assert_eq!(
            sent.iter().map(|a| a.question_id).collect::<Vec<_>>(),
            [id(1), id(2)]
        );
        // A `?` answer is an answer, not a blank one.
        assert_eq!(sent[1].answer, "?");
        assert!(!sent[1].meaning_unclear);
        // The unanswered, unmarked third question is left out, as today.
        assert!(sent.iter().all(|a| a.question_id != id(3)));
        // Drawn, the two texts that say nothing are named by the fallback.
        let html = pager_html(pager_shown(data));
        assert_eq!(html.matches("Question without text").count(), 4, "{html}");
    }
}
