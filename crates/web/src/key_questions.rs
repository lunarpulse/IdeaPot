//! Key-question proposals of one breadth and depth check: what the AI
//! proposed to the check's owner, and the owner's review that adds chosen
//! questions to their own private understanding check. Nothing here is
//! visible to anyone else, and nothing is anyone's understanding. The review
//! is a form on the shared form behaviour (every problem at once, the first
//! one taking the focus) whose state and request are the topic frame's, and a
//! confirmed review lands on the line that says the questions were added.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AdoptKeyQuestionInputWire, AdoptKeyQuestionsWire, KeyQuestionProposalsWire, ProposalStatusWire,
    ProposedKeyQuestionWire,
};

use crate::command::Command;
use crate::controls::{CheckOption, ChoiceGroup, FeedbackMessage, InputControl, Tone};
use crate::form::{
    record_anchor, use_form, FormDisclosure, FormRequest, FormShell, FormSpec, FormStatus, Issue,
    Issues, Landing, LandingReads,
};
use crate::i18n::{use_text, Msg};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;

const MAX_QUESTION_CHARS: usize = 300;

// ── The request ───────────────────────────────────────────────────────────

impl Command for AdoptKeyQuestionsWire {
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

impl FormRequest for AdoptKeyQuestionsWire {
    type Receipt = Uuid;

    /// The record of the adoption is the check it adds the questions of.
    async fn send(self) -> Result<Uuid, ServerFnError> {
        let check = Uuid::parse_str(&self.check_id).unwrap_or_else(|_| Uuid::nil());
        crate::routes::adopt_key_questions(self).await?;
        Ok(check)
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::KeyQuestionsAdopted {
            check: *recorded,
            past: None,
        })
    }
}

// ── The form ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuestionDraft {
    pub(crate) proposal: u32,
    pub(crate) included: bool,
    pub(crate) text: String,
}

fn drafts_of(questions: &[ProposedKeyQuestionWire]) -> Vec<QuestionDraft> {
    questions
        .iter()
        .map(|question| QuestionDraft {
            proposal: question.proposal,
            included: true,
            text: question.question.clone(),
        })
        .collect()
}

/// What the review reads from the frame at each touch: the session, the check
/// and the questions it proposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReviewCtx {
    pub(crate) session_id: String,
    pub(crate) check_id: String,
    pub(crate) questions: Vec<ProposedKeyQuestionWire>,
}

/// The selection being reviewed: every proposed question starts included and
/// as the AI wrote it, until the member touches the form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReviewDraft {
    pub(crate) session_id: String,
    pub(crate) check_id: String,
    pub(crate) questions: Vec<QuestionDraft>,
}

impl ReviewDraft {
    /// The chosen questions, trimmed, in proposal order.
    fn selection(&self) -> Vec<(u32, String)> {
        self.questions
            .iter()
            .filter(|draft| draft.included)
            .map(|draft| (draft.proposal, draft.text.trim().to_owned()))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReviewEdit {
    Include(u32, bool),
    Text(u32, String),
}

/// The fields of the review; the declaration order is the screen order. The
/// first group takes the problem of an empty selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ReviewField {
    Included,
    Question(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KeyQuestionReviewSpec;

impl FormSpec for KeyQuestionReviewSpec {
    type Draft = ReviewDraft;
    type Field = ReviewField;
    type Edit = ReviewEdit;
    type Ctx = ReviewCtx;
    type Request = AdoptKeyQuestionsWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ReviewCtx) -> ReviewDraft {
        ReviewDraft {
            session_id: ctx.session_id.clone(),
            check_id: ctx.check_id.clone(),
            questions: drafts_of(&ctx.questions),
        }
    }

    fn apply(draft: &mut ReviewDraft, edit: ReviewEdit) -> ReviewField {
        match edit {
            ReviewEdit::Include(proposal, included) => {
                if let Some(row) = draft
                    .questions
                    .iter_mut()
                    .find(|row| row.proposal == proposal)
                {
                    row.included = included;
                }
                ReviewField::Included
            }
            ReviewEdit::Text(proposal, text) => {
                if let Some(row) = draft
                    .questions
                    .iter_mut()
                    .find(|row| row.proposal == proposal)
                {
                    row.text = text;
                }
                ReviewField::Question(proposal)
            }
        }
    }

    /// The server's rules for a selection, every problem at once: one
    /// question at least, and each chosen question written, on one line and
    /// short. A question left out is never checked.
    fn validate(draft: &ReviewDraft) -> Issues<ReviewField> {
        let mut issues = Vec::new();
        if !draft.questions.iter().any(|row| row.included) {
            issues.push(Issue {
                field: ReviewField::Included,
                message: Msg::IncludeAtLeastOne,
            });
        }
        for row in draft.questions.iter().filter(|row| row.included) {
            let text = row.text.trim();
            let message = if text.is_empty() {
                Some(Msg::WriteQuestionOrLeave { p: row.proposal })
            } else if text.chars().any(char::is_control) {
                Some(Msg::QuestionOneLine { p: row.proposal })
            } else if text.chars().count() > MAX_QUESTION_CHARS {
                Some(Msg::QuestionTooLong)
            } else {
                None
            };
            if let Some(message) = message {
                issues.push(Issue {
                    field: ReviewField::Question(row.proposal),
                    message,
                });
            }
        }
        Issues::new(issues)
    }

    /// Leaving a question out ends its own problem.
    fn revalidates(field: ReviewField) -> bool {
        field == ReviewField::Included
    }

    fn request(_topic_id: Uuid, draft: &ReviewDraft) -> AdoptKeyQuestionsWire {
        AdoptKeyQuestionsWire {
            session_id: draft.session_id.clone(),
            command_id: String::new(),
            check_id: draft.check_id.clone(),
            questions: draft
                .selection()
                .into_iter()
                .map(|(proposal, question)| AdoptKeyQuestionInputWire { proposal, question })
                .collect(),
        }
    }

    fn field_id(field: ReviewField, base: &str) -> String {
        match field {
            ReviewField::Included => format!("{base}-proposal-1"),
            ReviewField::Question(proposal) => format!("{base}-question-{proposal}"),
        }
    }

    /// The server's refusals are general sentences; none belongs to a field.
    fn server_field(_: Rejection) -> Option<ReviewField> {
        None
    }

    fn refresh_pin(draft: &mut ReviewDraft, ctx: &ReviewCtx) {
        draft.session_id = ctx.session_id.clone();
        draft.check_id = ctx.check_id.clone();
    }
}

/// What the web says of a refused review: the refusal's code decides which of
/// four.
pub(crate) fn review_refusal(refusal: Rejection) -> Msg {
    use ideapot_wire::MessageCodeWire as C;
    match refusal.code() {
        Some(C::ProposalsOutOfDate) => Msg::ProposalsOutOfDate,
        Some(C::ProposalsGone) => Msg::ProposalsGone,
        Some(C::RequestConflict) => Msg::ReviewConflict,
        _ => Msg::ReviewNotAdded,
    }
}

/// The review form as drawn: what to choose, then one block per proposed
/// question (include, edit, the points the AI says to check). A refused review
/// says its own sentence; an unknown outcome and the rest say the shared ones.
#[component]
pub(crate) fn ReviewFormView(
    base: String,
    proposals: KeyQuestionProposalsWire,
    draft: ReviewDraft,
    issues: Issues<ReviewField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<ReviewEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let refusal = match &status {
        Some(FormStatus::Rejected(refusal)) => Some(review_refusal(*refusal)),
        _ => None,
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ReviewFormName).into_owned(),
            submit: t.get(Msg::AddToMyCheck).into_owned(),
            working: t.get(Msg::AddingQuestions).into_owned(),
            busy,
            status: if refusal.is_some() { None } else { status },
            onsubmit,
            p { "{t.get(Msg::ReviewHelpChoose)}" }
            p { "{t.get(Msg::ReviewHelpHolds)}" }
            if proposals.replaces_current {
                p { "{t.get(Msg::ReviewReplaces)}" }
            }
            for (index, question) in proposals.questions.iter().enumerate() {
                {
                    let proposal = question.proposal;
                    let row = draft.questions.iter().find(|row| row.proposal == proposal);
                    rsx! {
                        ChoiceGroup {
                            key: "{proposal}",
                            id: "{base}-proposal-{proposal}",
                            legend: t.get(Msg::ProposedQuestion { p: proposal }).into_owned(),
                            error: if index == 0 {
                                issues
                                    .message_of(ReviewField::Included)
                                    .map(|message| t.get(message.clone()).into_owned())
                            } else {
                                None
                            },
                            CheckOption {
                                id: "{base}-include-{proposal}",
                                label: t.get(Msg::IncludeQuestion { p: proposal }).into_owned(),
                                checked: row.is_none_or(|row| row.included),
                                onchange: move |event: FormEvent| onedit.call(ReviewEdit::Include(proposal, event.checked())),
                            }
                            InputControl {
                                id: KeyQuestionReviewSpec::field_id(ReviewField::Question(proposal), &base),
                                label: t.get(Msg::QuestionN { p: proposal }).into_owned(),
                                multiline: true,
                                value: Some(row.map(|row| row.text.clone()).unwrap_or_default()),
                                error: issues
                                    .message_of(ReviewField::Question(proposal))
                                    .map(|message| t.get(message.clone()).into_owned()),
                                oninput: move |event: FormEvent| onedit.call(ReviewEdit::Text(proposal, event.value())),
                            }
                            if !question.misunderstandings.is_empty() {
                                p { "{t.get(Msg::ReviewMisunderstandings)}" }
                                ul { class: "stack-tight",
                                    for (position, text) in question.misunderstandings.iter().enumerate() {
                                        li { key: "{position}", class: "pre-wrap", "{text}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(refusal) = refusal {
                FeedbackMessage {
                    id: "{base}-status",
                    tone: Tone::Error,
                    text: t.get(refusal).into_owned(),
                }
            }
        }
    }
}

/// The proposals block of one stored check. The review form is hidden, not
/// unmounted, until its button is used.
#[component]
pub(crate) fn KeyQuestionProposals(
    number: usize,
    check_id: String,
    proposals: Option<KeyQuestionProposalsWire>,
    #[props(default)] evidence_use: Option<String>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let key = Uuid::parse_str(&check_id).unwrap_or_default();
    let session = (assistant.session)();
    let base = format!("key-question-review-{number}");
    let topic = session
        .as_ref()
        .and_then(|current| Uuid::parse_str(&current.topic_id).ok())
        .unwrap_or_default();
    let ctx = ReviewCtx {
        session_id: session
            .as_ref()
            .map(|current| current.session_id.clone())
            .unwrap_or_default(),
        check_id: check_id.clone(),
        questions: proposals
            .as_ref()
            .map(|proposals| proposals.questions.clone())
            .unwrap_or_default(),
    };
    let form = use_form(assistant.checks.review, key, topic, base.clone(), 0);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    let Some(proposals) = proposals else {
        return rsx! {
            div { "data-component": "key-question-proposals", class: "key-question-proposals",
                h4 { "{t.get(Msg::ProposedKeyQuestions)}" }
                p { "{t.get(Msg::ProposalsNone)}" }
            }
        };
    };
    let shown = !proposals.questions.is_empty();
    let current = proposals.status == ProposalStatusWire::Current;
    let status_line = match proposals.status {
        ProposalStatusWire::Current => Msg::ProposalsCurrent,
        ProposalStatusWire::Stale => Msg::ProposalsStale,
        ProposalStatusWire::Revoked => Msg::ProposalsRevoked,
    };
    let status_text = t.get(status_line);
    let notes = if shown {
        let mut notes = vec![status_text.clone().into_owned()];
        notes.extend(evidence_use);
        notes
    } else {
        Vec::new()
    };
    let adopted = proposals.adopted_for_topic_version;
    let adopting = assistant.checks.adopting;
    // The sentence beside the opener after a confirmed review: how many
    // questions the review added, and for which topic version.
    let outcome = match ((adopting)().get(&key).copied(), adopted) {
        (Some(count), Some(version)) => Msg::QuestionsAdded { count, version },
        (Some(count), None) => Msg::QuestionsAddedNoVersion { count },
        (None, Some(version)) => Msg::AddedFor { version },
        (None, None) => Msg::QuestionsAddedNoVersion { count: 0 },
    };
    let adopted_anchor = record_anchor("key-question-adopted", &key);
    rsx! {
        div { "data-component": "key-question-proposals", class: "key-question-proposals",
            h4 { "{t.get(Msg::ProposedKeyQuestions)}" }
            // Origin and freshness come first, as for every private AI draft,
            // and before any text to review; a revoked set shows no text, so
            // it claims no origin either.
            if shown {
                crate::ai_output::DraftProvenance {
                    kind: "key-questions",
                    marker: Msg::AiGeneratedMarker,
                    marker_component: "ai-generated-notice",
                    notes,
                }
            } else {
                p { "{status_text}" }
            }
            if shown {
                ol { class: "stack-tight",
                    for question in proposals.questions.iter() {
                        li { key: "{question.proposal}", class: "stack-tight",
                            p { class: "pre-wrap", "{question.question}" }
                            if !question.misunderstandings.is_empty() {
                                p { "{t.get(Msg::PossibleMisunderstandings)}" }
                                ul { class: "stack-tight",
                                    for (index, text) in question.misunderstandings.iter().enumerate() {
                                        li { key: "{index}", class: "pre-wrap", "{text}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if current {
                if let Some(version) = adopted {
                    p {
                        id: "{adopted_anchor}",
                        tabindex: "-1",
                        class: "focus-target",
                        {t.get(Msg::AddedFor { version }).into_owned()}
                    }
                }
            }
            FormDisclosure {
                base: base.clone(),
                label: if adopted.is_some() { Msg::ReviewAgain } else { Msg::ReviewProposed },
                outcome,
                offered: current,
                on_demand,
                data: LandingReads {
                    workbench: None,
                    understanding: None,
                    agreement: None,
                    session: session.map(std::rc::Rc::new),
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
                ReviewFormView {
                    base,
                    proposals: proposals.clone(),
                    draft,
                    issues,
                    status,
                    busy,
                    onedit: move |edit| editing.edit(&edit_ctx, edit),
                    onsubmit: move |_| {
                        // The sentence that follows a confirmed review says how
                        // many questions this submission asked to add.
                        let mut counts = adopting;
                        let asked = submitting.slot.model.peek().shown(&submit_ctx).selection().len();
                        counts.write().insert(key, asked);
                        submitting.submit(&submit_ctx);
                    },
                }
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
    use ideapot_wire::AiSessionWire;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn draft(proposal: u32, included: bool, text: &str) -> QuestionDraft {
        QuestionDraft {
            proposal,
            included,
            text: text.into(),
        }
    }

    fn review_of(rows: Vec<QuestionDraft>) -> ReviewDraft {
        ReviewDraft {
            session_id: id(7).to_string(),
            check_id: id(20).to_string(),
            questions: rows,
        }
    }

    fn issue_messages(draft: &ReviewDraft) -> Vec<(ReviewField, Msg)> {
        KeyQuestionReviewSpec::validate(draft)
            .into_vec()
            .into_iter()
            .map(|issue| (issue.field, issue.message))
            .collect()
    }

    fn two_questions() -> Vec<ProposedKeyQuestionWire> {
        vec![
            ProposedKeyQuestionWire {
                proposal: 1,
                question: QUESTION_ONE.into(),
                misunderstandings: vec![POINT_ONE.into()],
            },
            ProposedKeyQuestionWire {
                proposal: 2,
                question: QUESTION_TWO.into(),
                misunderstandings: Vec::new(),
            },
        ]
    }

    fn ctx() -> ReviewCtx {
        ReviewCtx {
            session_id: id(7).to_string(),
            check_id: id(20).to_string(),
            questions: two_questions(),
        }
    }

    #[test]
    fn a_review_with_nothing_included_is_refused_on_the_group() {
        assert_eq!(
            issue_messages(&review_of(vec![draft(1, false, "A"), draft(2, false, "")])),
            vec![(ReviewField::Included, Msg::IncludeAtLeastOne)]
        );
        // The group is the first proposal's: its first box takes the focus.
        assert_eq!(
            KeyQuestionReviewSpec::field_id(ReviewField::Included, "key-question-review-2"),
            "key-question-review-2-proposal-1"
        );
        // Positive control: one included question is enough.
        assert!(
            issue_messages(&review_of(vec![draft(1, true, "A"), draft(2, false, "")])).is_empty()
        );
        // Through the model: nothing is sent, nothing retained.
        let mut model = FormModel::<KeyQuestionReviewSpec>::default();
        model.pin(&ctx());
        model.edit(ReviewEdit::Include(1, false));
        model.edit(ReviewEdit::Include(2, false));
        assert_eq!(
            model.submit(id(7)),
            Submission::Invalid(ReviewField::Included)
        );
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        assert!(model.retry.request.is_none());
    }

    #[test]
    fn every_included_question_problem_is_reported() {
        assert_eq!(
            issue_messages(&review_of(vec![draft(1, true, " "), draft(2, true, "  ")])),
            vec![
                (ReviewField::Question(1), Msg::WriteQuestionOrLeave { p: 1 }),
                (ReviewField::Question(2), Msg::WriteQuestionOrLeave { p: 2 }),
            ]
        );
        assert_eq!(
            issue_messages(&review_of(vec![draft(1, true, &"a".repeat(301))])),
            vec![(ReviewField::Question(1), Msg::QuestionTooLong)]
        );
        assert_eq!(
            issue_messages(&review_of(vec![draft(1, true, "two\nlines")])),
            vec![(ReviewField::Question(1), Msg::QuestionOneLine { p: 1 })]
        );
        // An excluded draft is never checked, and 300 characters are allowed.
        assert!(issue_messages(&review_of(vec![
            draft(1, true, &"a".repeat(300)),
            draft(2, false, "")
        ]))
        .is_empty());
        // Leaving a question out ends its own problem.
        let mut model = FormModel::<KeyQuestionReviewSpec>::default();
        model.pin(&ctx());
        model.edit(ReviewEdit::Text(1, String::new()));
        model.edit(ReviewEdit::Text(2, String::new()));
        model.submit(id(7));
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        model.edit(ReviewEdit::Include(2, false));
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        assert!(model.issues.message_of(ReviewField::Question(2)).is_none());
        assert!(model.issues.message_of(ReviewField::Question(1)).is_some());
    }

    #[test]
    fn the_request_carries_the_trimmed_selection() {
        let mut model = FormModel::<KeyQuestionReviewSpec>::default();
        model.pin(&ctx());
        model.edit(ReviewEdit::Text(1, " Edited ".into()));
        model.edit(ReviewEdit::Include(2, false));
        let Submission::Send(request) = model.submit(id(7)) else {
            panic!("sent");
        };
        assert_eq!(request.check_id, id(20).to_string());
        assert_eq!(request.session_id, id(7).to_string());
        assert_eq!(
            request.questions,
            vec![AdoptKeyQuestionInputWire {
                proposal: 1,
                question: "Edited".into()
            }]
        );
        // An untouched review follows what the check proposes.
        let untouched = FormModel::<KeyQuestionReviewSpec>::default();
        let shown = untouched.shown(&ctx());
        assert_eq!(shown.questions.len(), 2);
        assert!(shown.questions.iter().all(|row| row.included));
    }

    /// The sentence a confirmed review tells: the count the review asked for
    /// and the topic version, with the version-less sentence before the read
    /// holds one.
    #[component]
    fn OutcomeHarness(count: usize, version: Option<u64>) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut counts = frame.assistant.checks.adopting;
            counts.write().insert(id(20), count);
            let mut session = frame.assistant.session;
            let mut with_check = session_read();
            with_check.breadth_depth_checks = vec![ideapot_wire::BreadthDepthCheckWire {
                check_id: id(20).to_string(),
                areas: vec![],
                answer: with_check.turns[0].answer.clone(),
                missing_members: vec![],
                members_changed: false,
                records_used: ideapot_wire::RecordsUsedWire {
                    perspective_records: 0,
                    materials: 0,
                    related_reasons: 0,
                },
                proposals: Some(proposals(ProposalStatusWire::Current, version)),
            }];
            session.set(Some(with_check));
            let mut on_demand = frame.assistant.checks.review.slot(id(20)).on_demand;
            on_demand.write().recorded = true;
        });
        let session = (frame.assistant.session)().expect("a session");
        rsx! {
            KeyQuestionProposals {
                number: 2,
                check_id: id(20).to_string(),
                proposals: session.breadth_depth_checks[0].proposals.clone(),
            }
        }
    }

    fn render_outcome(count: usize, version: Option<u64>) -> String {
        let mut vdom =
            VirtualDom::new_with_props(OutcomeHarness, OutcomeHarnessProps { count, version });
        provide_roots(&mut vdom);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn provide_roots(vdom: &mut VirtualDom) {
        let live = vdom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        vdom.provide_root_context(live);
        let context = vdom.in_scope(ScopeId::ROOT, || TopicContext {
            facts: Signal::new(None),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(true),
        });
        vdom.provide_root_context(context);
    }

    #[test]
    fn the_adoption_outcome_names_the_count_and_version() {
        let html = render_outcome(2, Some(7));
        assert!(
            html.contains("Added 2 question(s) to your understanding check for Topic v7."),
            "{html}"
        );
        // Another count is another sentence.
        let html = render_outcome(1, Some(7));
        assert!(
            html.contains("Added 1 question(s) to your understanding check for Topic v7."),
            "{html}"
        );
        // Before the read holds a version the sentence has none.
        let html = render_outcome(2, None);
        assert!(
            html.contains("Added 2 question(s) to your understanding check."),
            "{html}"
        );
        assert!(!html.contains("for Topic v"), "{html}");
    }

    #[test]
    fn review_rejections_keep_their_sentences() {
        // The four refusals of the review, each by the server's own code.
        for (code, expected) in [
            (
                ideapot_wire::MessageCodeWire::ProposalsOutOfDate,
                "These proposals are out of date. Run a new check to get current questions.",
            ),
            (
                ideapot_wire::MessageCodeWire::ProposalsGone,
                "These proposals are no longer available.",
            ),
            (
                ideapot_wire::MessageCodeWire::RequestConflict,
                "The topic changed while you were reviewing. Your edits are kept; try again.",
            ),
            (
                ideapot_wire::MessageCodeWire::Denied,
                "The questions could not be added. Your edits are kept; try again.",
            ),
        ] {
            let server = ideapot_wire::refusal_token(code);
            let server = server.as_str();
            let html = render_review(Some(FormStatus::Rejected(crate::test_support::refusal(
                code,
            ))));
            assert!(html.contains(expected), "{server}: {html}");
            assert!(html.contains("role=\"alert\""), "{server}: {html}");
            assert!(!html.contains(&format!(">{server}<")), "{server}: {html}");
        }
        // The unknown outcome keeps the shared sentence; none, no line.
        let unknown = render_review(Some(FormStatus::Unknown));
        assert!(
            unknown.contains("Outcome unknown: the result could not be confirmed."),
            "{unknown}"
        );
        assert!(!unknown.contains("could not be added"), "{unknown}");
        let none = render_review(None);
        assert!(!none.contains("role=\"alert\""), "{none}");
    }

    #[derive(Clone, PartialEq, Props)]
    struct ReviewViewProps {
        status: Option<FormStatus>,
        issues: Issues<ReviewField>,
    }

    #[component]
    fn ReviewView(props: ReviewViewProps) -> Element {
        rsx! {
            ReviewFormView {
                base: "key-question-review-2".to_owned(),
                proposals: proposals(ProposalStatusWire::Current, Some(7)),
                draft: review_of(drafts_of(&two_questions())),
                issues: props.issues,
                status: props.status,
                busy: false,
            }
        }
    }

    fn render_with(status: Option<FormStatus>, issues: Issues<ReviewField>) -> String {
        let mut vdom = VirtualDom::new_with_props(ReviewView, ReviewViewProps { status, issues });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn render_review(status: Option<FormStatus>) -> String {
        render_with(status, Issues::none())
    }

    #[test]
    fn the_review_names_its_problems_on_the_group_and_the_questions() {
        let issues = Issues::new(vec![
            Issue {
                field: ReviewField::Included,
                message: Msg::IncludeAtLeastOne,
            },
            Issue {
                field: ReviewField::Question(2),
                message: Msg::WriteQuestionOrLeave { p: 2 },
            },
        ]);
        let html = render_with(Some(FormStatus::Invalid(2)), issues);
        assert!(
            html.contains("Not submitted: 2 fields need attention."),
            "{html}"
        );
        let group = &html[html
            .find("id=\"key-question-review-2-proposal-1\"")
            .unwrap()..];
        let group = &group[..group.find('>').unwrap()];
        assert!(group.contains("aria-invalid=\"true\""), "{html}");
        assert!(
            group.contains("aria-describedby=\"key-question-review-2-proposal-1-error\""),
            "{html}"
        );
        assert!(
            html.contains("Include at least one question, or cancel."),
            "{html}"
        );
        assert!(html.contains("Write question 2 or leave it out."), "{html}");
        // The second group has no problem of its own group.
        assert!(
            !html.contains("key-question-review-2-proposal-2-error"),
            "{html}"
        );
        // Positive control: no problems, no errors.
        let quiet = render_review(None);
        assert!(!quiet.contains("aria-invalid"), "{quiet}");
    }

    #[derive(Clone, PartialEq, Props)]
    struct ProposalsHarnessProps {
        proposals: Option<KeyQuestionProposalsWire>,
    }

    #[component]
    fn ProposalsHarness(props: ProposalsHarnessProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut session = frame.assistant.session;
            let mut with_check: AiSessionWire = session_read();
            with_check.breadth_depth_checks = vec![];
            session.set(Some(with_check));
        });
        rsx! {
            KeyQuestionProposals {
                number: 2,
                check_id: id(20).to_string(),
                proposals: props.proposals,
            }
        }
    }

    fn render(proposals: Option<KeyQuestionProposalsWire>) -> String {
        let mut vdom =
            VirtualDom::new_with_props(ProposalsHarness, ProposalsHarnessProps { proposals });
        provide_roots(&mut vdom);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    const QUESTION_ONE: &str = "How would you explain the pilot scope?";
    const POINT_ONE: &str = "The records describe the pilot as limited to two teams.";
    const QUESTION_TWO: &str = "Which record would most change your understanding?";
    const GENERATED_LABEL: &str = "Generated content (not verified)";

    fn proposals(
        status: ProposalStatusWire,
        adopted_for_topic_version: Option<u64>,
    ) -> KeyQuestionProposalsWire {
        KeyQuestionProposalsWire {
            status,
            questions: if status == ProposalStatusWire::Revoked {
                Vec::new()
            } else {
                two_questions()
            },
            adopted_for_topic_version,
            replaces_current: adopted_for_topic_version.is_some(),
        }
    }

    /// Nothing renders an `article` or a live region before the owner acts;
    /// the review form is there but hidden.
    fn assert_quiet(html: &str) {
        assert!(!html.contains("<article"), "{html}");
        assert!(!html.contains("role=\"status\""), "{html}");
        assert!(!html.contains("role=\"alert\""), "{html}");
        assert!(html.contains("data-component=\"key-question-proposals\""));
        assert!(
            html.contains("<h4>Proposed key questions for you</h4>"),
            "{html}"
        );
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let positions: Vec<usize> = texts
            .iter()
            .map(|text| html.find(text).unwrap_or_else(|| panic!("{text}\n{html}")))
            .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{positions:?}\n{html}"
        );
    }

    #[test]
    fn a_check_without_proposals_says_so_and_offers_nothing() {
        let html = render(None);
        assert_quiet(&html);
        assert!(html.contains("The AI proposed no key questions in this check."));
        assert!(!html.contains("<button"), "{html}");
        assert!(!html.contains("<form"), "{html}");
        assert!(!html.contains(GENERATED_LABEL));
    }

    #[test]
    fn current_proposals_are_labelled_generated_and_offer_review() {
        let html = render(Some(proposals(ProposalStatusWire::Current, None)));
        assert_quiet(&html);
        assert_in_order(
            &html,
            &[
                "Proposed key questions for you",
                GENERATED_LABEL,
                "Generated by the AI from this check, for you only. They are not part of your understanding check until you add them.",
                "<ol",
                QUESTION_ONE,
                "Possible misunderstandings to check:",
                "<ul",
                POINT_ONE,
                QUESTION_TWO,
                "id=\"key-question-review-2-toggle\"",
                "Review proposed questions",
            ],
        );
        // Only the question with points lists them (the form's own lines
        // are another sentence).
        assert_eq!(
            html.matches("Possible misunderstandings to check:").count(),
            1
        );
        let toggle = &html[html.find("id=\"key-question-review-2-toggle\"").unwrap()..];
        let toggle = &toggle[..toggle.find('>').unwrap()];
        assert!(toggle.contains("aria-expanded=\"false\""), "{html}");
        assert!(
            toggle.contains("aria-controls=\"key-question-review-2-form\""),
            "{html}"
        );
        // The form is mounted and hidden until the opener is used.
        let region = &html[html.find("id=\"key-question-review-2-form\"").unwrap()..];
        assert!(
            region[..region.find('>').unwrap()].contains("hidden=true"),
            "{html}"
        );
        assert!(!html.contains("Review again"));
        assert!(!html.contains("Added to your understanding check"));
        assert!(!html.contains("Adding these replaces"));
        assert!(!crate::test_support::has_uuid(&html), "{html}");
    }

    #[test]
    fn adopted_proposals_name_their_topic_version_and_offer_review_again() {
        let html = render(Some(proposals(ProposalStatusWire::Current, Some(7))));
        assert_quiet(&html);
        assert_in_order(
            &html,
            &[
                GENERATED_LABEL,
                QUESTION_TWO,
                "Added to your understanding check for Topic v7.",
                "id=\"key-question-review-2-toggle\"",
                "Review again",
            ],
        );
        assert!(!html.contains("Review proposed questions"));
    }

    #[test]
    fn an_adopted_check_lands_on_its_adoption_line() {
        let html = render(Some(proposals(ProposalStatusWire::Current, Some(7))));
        let anchor = record_anchor("key-question-adopted", &id(20));
        let line = &html[html.find(&format!("id=\"{anchor}\"")).expect("the line")..];
        let line = &line[..line.find('>').unwrap()];
        assert!(line.contains("tabindex=\"-1\""), "{html}");
        assert!(line.contains("focus-target"), "{html}");
        assert!(
            html[html.find(&anchor).unwrap()..]
                .contains("Added to your understanding check for Topic v7."),
            "{html}"
        );
        // No adoption, no line.
        let html = render(Some(proposals(ProposalStatusWire::Current, None)));
        assert!(!html.contains("key-question-adopted"), "{html}");
        // And the check's own identifier is nowhere in the page.
        assert!(!crate::test_support::has_uuid(&html), "{html}");
    }

    #[test]
    fn stale_proposals_keep_their_text_but_offer_no_review() {
        let html = render(Some(proposals(ProposalStatusWire::Stale, Some(7))));
        assert_quiet(&html);
        assert_in_order(
            &html,
            &[
                GENERATED_LABEL,
                "These proposals are out of date because evidence they used changed. Run a new check to get current questions.",
                QUESTION_ONE,
                POINT_ONE,
                QUESTION_TWO,
            ],
        );
        assert!(!html.contains("<button"), "{html}");
        assert!(!html.contains("key-question-review-2-toggle"));
        assert!(!html.contains("Added to your understanding check"));
        assert!(!html.contains("Generated by the AI from this check"));
    }

    #[test]
    fn revoked_proposals_show_only_the_reason() {
        let html = render(Some(proposals(ProposalStatusWire::Revoked, None)));
        assert_quiet(&html);
        assert!(html.contains(
            "These proposals are no longer available because access to a source they used changed."
        ));
        for absent in [
            "<button",
            "<ol",
            "<ul",
            GENERATED_LABEL,
            QUESTION_ONE,
            QUESTION_TWO,
            POINT_ONE,
            "Possible misunderstandings",
            "key-question-review-2-toggle",
        ] {
            assert!(!html.contains(absent), "{absent}\n{html}");
        }
    }
}
