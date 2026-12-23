//! The "Review claim" form of a claim record (S-02) on the shared form
//! behaviour: every problem at once in field order (the same rules and
//! sentences as the server), the focus on the first problem, the confirmation
//! condition shown only for a conditional assumption, and the citations a
//! review starts from kept as the baseline of the draft. The server stays the
//! authority: the client check mirrors what the input alone decides, and a
//! server refusal is tied to its field through the one `workbench::field_key`
//! table.

use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{
    ClaimWire, ClientStatementCandidateWire, ClientStatementCitationWire, MaterialCitationWire,
    MaterialWire, TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire,
};

use crate::claim_form::{
    optional, toggle_citation, toggle_evidence, EvidenceGroup, StateSelect, StatementGroup,
};
use crate::controls::InputControl;
use crate::form::{
    record_anchor, use_form, workbench_request, FormDisclosure, FormShell, FormSpec, FormStatus,
    Issue, Issues,
};
use crate::i18n::{use_text, Msg};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;
use crate::workbench::{citable, server_field_name, MAX_CITED_STATEMENTS};

/// The fields of the form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ReviewField {
    State,
    Condition,
    Result,
    Evidence,
    Citations,
}

impl ReviewField {
    fn slug(self) -> &'static str {
        match self {
            ReviewField::State => "state",
            ReviewField::Condition => "condition",
            ReviewField::Result => "result",
            ReviewField::Evidence => "evidence",
            ReviewField::Citations => "citations",
        }
    }

    /// Whether the field is drawn, checked and sent for this draft: the one
    /// answer the form, the check and the request all use, so they cannot
    /// disagree about a hidden field.
    pub(crate) fn shown(self, draft: &ReviewDraft) -> bool {
        match self {
            ReviewField::Condition => draft.state == crate::machine_text::CONDITIONAL_ASSUMPTION,
            _ => true,
        }
    }

    /// The field a server refusal's field name (the `workbench::field_key`
    /// table's) stands for.
    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::VERIFICATION_STATE => Some(ReviewField::State),
            crate::machine_text::CONFIRMATION_CONDITION => Some(ReviewField::Condition),
            crate::machine_text::REVIEW_RESULT => Some(ReviewField::Result),
            crate::machine_text::READABLE_EVIDENCE => Some(ReviewField::Evidence),
            crate::machine_text::CLIENT_STATEMENTS => Some(ReviewField::Citations),
            _ => None,
        }
    }
}

/// What has been entered, and what it was drafted against: the claim at the
/// version the first edit saw, and the citations it had then. A hidden field
/// keeps its value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReviewDraft {
    pub(crate) claim_id: Uuid,
    pub(crate) version: u64,
    pub(crate) state: String,
    pub(crate) condition: String,
    pub(crate) result: String,
    /// The cited materials, each at the version it was chosen at.
    pub(crate) evidence: Vec<MaterialCitationWire>,
    /// The cited client statements by number, each at the wording chosen.
    pub(crate) citations: BTreeMap<u64, u64>,
    /// The claim's citations of client statements when the draft was made:
    /// an unchanged choice sends nothing and keeps them, even after a live
    /// read or a reload moved the claim on.
    pub(crate) baseline: Vec<ClientStatementCitationWire>,
}

/// One change of the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReviewEdit {
    State(String),
    Condition(String),
    Result(String),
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

/// A review starts from the target claim's citations moved to each visible
/// material's current version. An excluded material is not carried forward
/// (the server refuses to cite it); one the reviewer cannot see keeps its
/// version.
pub(crate) fn review_evidence(
    claim: &ClaimWire,
    materials: &[MaterialWire],
) -> Vec<MaterialCitationWire> {
    claim
        .evidence
        .iter()
        .filter_map(|citation| {
            match materials
                .iter()
                .find(|material| material.material_id == citation.material_id)
            {
                Some(material) if !citable(material) => None,
                Some(material) => Some(MaterialCitationWire {
                    material_id: citation.material_id,
                    version: material.version,
                }),
                None => Some(citation.clone()),
            }
        })
        .collect()
}

/// The client statements a review starts from: the claim's current citations,
/// each at the statement's current wording version, so keeping a citation of a
/// since-corrected statement re-cites its current wording.
pub(crate) fn review_citations(
    claim: &ClaimWire,
    statements: &[ClientStatementCandidateWire],
) -> BTreeMap<u64, u64> {
    claim
        .interprets
        .iter()
        .map(|citation| {
            let version = statements
                .iter()
                .find(|candidate| candidate.statement == citation.statement)
                .map_or(citation.version, |candidate| candidate.version);
            (citation.statement, version)
        })
        .collect()
}

/// A review replaces the claim's citations only when the choice differs from
/// them, a different wording version of the same statement included; an
/// unchanged choice sends nothing and keeps them.
fn citations_to_send(
    chosen: &BTreeMap<u64, u64>,
    baseline: &[ClientStatementCitationWire],
) -> Option<Vec<ClientStatementCitationWire>> {
    // Ascending number, so the same choice is the same action whatever order
    // it was made in.
    let chosen: Vec<ClientStatementCitationWire> = chosen
        .iter()
        .map(|(&statement, &version)| ClientStatementCitationWire { statement, version })
        .collect();
    let unchanged =
        chosen.len() == baseline.len() && baseline.iter().all(|citation| chosen.contains(citation));
    (!unchanged).then_some(chosen)
}

/// Every problem the client can know, in the server's rules and sentences
/// (`application` workbench review check, `domain` claim `decide_review`), all
/// of them, none of them stopping the others.
pub(crate) fn validate(draft: &ReviewDraft) -> Issues<ReviewField> {
    let mut issues = Vec::new();
    let mut add = |field, message| issues.push(Issue { field, message });
    if draft.state.is_empty() {
        add(ReviewField::State, Msg::ClaimStateRequired);
    }
    if draft.result.trim().is_empty() {
        add(ReviewField::Result, Msg::ReviewResultRequired);
    }
    if draft.state == crate::machine_text::VERIFIED_FACT && draft.evidence.is_empty() {
        add(ReviewField::Evidence, Msg::ClaimEvidenceRequired);
    }
    if draft.citations.len() > MAX_CITED_STATEMENTS {
        add(ReviewField::Citations, Msg::ClaimTooManyCitations);
    }
    Issues::new(issues)
}

/// The request of a draft that passed [`validate`]: a hidden confirmation
/// condition is not sent, the cited statements go in ascending number and only
/// when the choice differs from the baseline.
pub(crate) fn review_action(draft: &ReviewDraft) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviewClaim {
        claim_id: draft.claim_id,
        version: draft.version,
        state: draft.state.clone(),
        evidence: draft.evidence.clone(),
        condition: if ReviewField::Condition.shown(draft) {
            optional(&draft.condition)
        } else {
            None
        },
        result: draft.result.clone(),
        interprets: citations_to_send(&draft.citations, &draft.baseline),
    }
}

/// What the form reads: the topic's read and the claim it reviews.
#[derive(Clone)]
pub(crate) struct ReviewCtx {
    pub(crate) data: Rc<TopicWorkbenchWire>,
    pub(crate) claim_id: Uuid,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviewSpec;

impl FormSpec for ReviewSpec {
    type Draft = ReviewDraft;
    type Field = ReviewField;
    type Edit = ReviewEdit;
    type Ctx = ReviewCtx;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ReviewCtx) -> ReviewDraft {
        let Some(claim) = ctx
            .data
            .claims
            .iter()
            .find(|claim| claim.claim_id == ctx.claim_id)
        else {
            return ReviewDraft {
                claim_id: ctx.claim_id,
                ..ReviewDraft::default()
            };
        };
        ReviewDraft {
            claim_id: claim.claim_id,
            version: claim.version,
            evidence: review_evidence(claim, &ctx.data.materials),
            citations: review_citations(claim, &ctx.data.client_statements),
            baseline: claim.interprets.clone(),
            ..ReviewDraft::default()
        }
    }

    fn apply(draft: &mut ReviewDraft, edit: ReviewEdit) -> ReviewField {
        match edit {
            ReviewEdit::State(text) => {
                draft.state = text;
                ReviewField::State
            }
            ReviewEdit::Condition(text) => {
                draft.condition = text;
                ReviewField::Condition
            }
            ReviewEdit::Result(text) => {
                draft.result = text;
                ReviewField::Result
            }
            ReviewEdit::Evidence {
                material_id,
                version,
                on,
            } => {
                toggle_evidence(&mut draft.evidence, material_id, version, on);
                ReviewField::Evidence
            }
            ReviewEdit::Citation {
                statement,
                version,
                on,
            } => {
                toggle_citation(&mut draft.citations, statement, version, on);
                ReviewField::Citations
            }
        }
    }

    fn validate(draft: &ReviewDraft) -> Issues<ReviewField> {
        validate(draft)
    }

    fn revalidates(field: ReviewField) -> bool {
        field == ReviewField::State
    }

    fn request(topic_id: Uuid, draft: &ReviewDraft) -> WorkbenchCommandWire {
        workbench_request(topic_id, review_action(draft))
    }

    fn field_id(field: ReviewField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<ReviewField> {
        server_field_name(refusal, |name| {
            ReviewField::from_server_name(name).is_some()
        })
        .and_then(ReviewField::from_server_name)
    }
}

/// The form as drawn for a draft and its problems; it holds no state, so it
/// renders the same on the server and in a test.
#[component]
pub(crate) fn ReviewClaimFormView(
    base: String,
    draft: ReviewDraft,
    issues: Issues<ReviewField>,
    status: Option<FormStatus>,
    busy: bool,
    materials: Vec<MaterialWire>,
    statements: Vec<ClientStatementCandidateWire>,
    #[props(default)] onedit: EventHandler<ReviewEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: ReviewField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: ReviewField| ReviewSpec::field_id(field, &base);
    // Citations are offered when the topic has client statements, or when the
    // reviewed claim already cites some.
    let offers_citations = !statements.is_empty() || !draft.baseline.is_empty();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ReviewClaimFormName).into_owned(),
            submit: t.get(Msg::ReviewClaimSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::ContributionAudienceNote)}" }
            StateSelect {
                id: id(ReviewField::State),
                value: draft.state.clone(),
                error: error(ReviewField::State),
                onchange: move |value| onedit.call(ReviewEdit::State(value)),
            }
            if ReviewField::Condition.shown(&draft) {
                InputControl {
                    id: id(ReviewField::Condition),
                    label: t.get(Msg::ClaimConditionLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.condition.clone()),
                    error: error(ReviewField::Condition),
                    oninput: move |event: FormEvent| onedit.call(ReviewEdit::Condition(event.value())),
                }
            }
            InputControl {
                id: id(ReviewField::Result),
                label: t.get(Msg::ClaimReviewResultLabel).into_owned(),
                multiline: true,
                value: Some(draft.result.clone()),
                error: error(ReviewField::Result),
                oninput: move |event: FormEvent| onedit.call(ReviewEdit::Result(event.value())),
            }
            EvidenceGroup {
                id: id(ReviewField::Evidence),
                selected: draft.evidence.clone(),
                materials: materials.clone(),
                hint: t.get(Msg::ReviewEvidenceHelp).into_owned(),
                error: error(ReviewField::Evidence),
                onedit: move |(material_id, version, on)| {
                    onedit.call(ReviewEdit::Evidence { material_id, version, on })
                },
            }
            if offers_citations {
                StatementGroup {
                    id: id(ReviewField::Citations),
                    statements: statements.clone(),
                    selected: draft.citations.clone(),
                    note: t.get(Msg::ReviewCitationsHelp).into_owned(),
                    error: error(ReviewField::Citations),
                    onedit: move |(statement, version, on)| {
                        onedit.call(ReviewEdit::Citation { statement, version, on })
                    },
                }
            }
        }
    }
}

/// The review form of one claim on the frame's state, opened in place beside
/// the claim's record. It is hidden by its disclosure, never unmounted by it,
/// and the state outlives the screen.
#[component]
pub(crate) fn ReviewClaimForm(
    data: Rc<TopicWorkbenchWire>,
    claim_id: Uuid,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = record_anchor("review-claim", &claim_id);
    let form = use_form(
        frame.workbench_forms.review,
        claim_id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ReviewCtx {
        data: data.clone(),
        claim_id,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ReviewClaimOpen,
            outcome: Msg::OutcomeClaimReviewed,
            offered: true,
            on_demand,
            data: data.clone(),
            ReviewClaimFormView {
                base,
                draft,
                issues,
                status,
                busy,
                materials: data.materials.clone(),
                statements: data.client_statements.clone(),
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;
    use crate::command::Retry;
    use crate::form::tests::fixtures;
    use crate::form::{FormModel, Submission};

    use ideapot_wire::workbench::WorkbenchCommandWire;

    type ReviewModel = FormModel<ReviewSpec>;

    const ANSWER_CHOICE: &str = "Client statement 1 — client answer to question 1 · said on 1970-01-02 · recorded by consultant";
    const OPINION_CHOICE: &str =
        "Client statement 2 — client opinion · said on 1970-01-02 · recorded by consultant";

    fn cite(statement: u64) -> ClientStatementCitationWire {
        ClientStatementCitationWire {
            statement,
            version: 1,
        }
    }

    fn claim(interprets: Vec<ClientStatementCitationWire>) -> ClaimWire {
        ClaimWire {
            state: crate::machine_text::CONDITIONAL_ASSUMPTION.into(),
            interprets,
            ..fixtures::claim(1, 2)
        }
    }

    fn read(claim: ClaimWire, statements: Vec<ClientStatementCandidateWire>) -> ReviewCtx {
        let mut data = fixtures::topic_data(vec![claim]);
        data.client_statements = statements;
        ReviewCtx {
            data: Rc::new(data),
            claim_id: Uuid::from_u128(1),
        }
    }

    fn cite_evidence(id: u128, version: u64) -> MaterialCitationWire {
        MaterialCitationWire {
            material_id: Uuid::from_u128(id),
            version,
        }
    }

    /// A draft that passes every rule, in the given state.
    fn draft(state: &str) -> ReviewDraft {
        ReviewDraft {
            claim_id: Uuid::from_u128(1),
            version: 2,
            state: state.into(),
            result: "Kept".into(),
            ..ReviewDraft::default()
        }
    }

    fn fields(issues: &Issues<ReviewField>) -> Vec<ReviewField> {
        [
            ReviewField::State,
            ReviewField::Condition,
            ReviewField::Result,
            ReviewField::Evidence,
            ReviewField::Citations,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    // ── The rules ──

    #[test]
    fn review_validation_reports_every_issue_in_field_order() {
        // A verified fact needs a result and evidence: both, result first on
        // screen, in the server's own sentences.
        let issues = validate(&ReviewDraft {
            result: " ".into(),
            ..draft(crate::machine_text::VERIFIED_FACT)
        });
        assert_eq!(
            fields(&issues),
            [ReviewField::Result, ReviewField::Evidence]
        );
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(ReviewField::Result)
        );
        assert_eq!(
            issues.message_of(ReviewField::Result),
            Some(&Msg::ReviewResultRequired)
        );
        assert_eq!(
            issues.message_of(ReviewField::Evidence),
            Some(&Msg::ClaimEvidenceRequired)
        );

        // No state: the state comes first, with the result.
        let issues = validate(&ReviewDraft {
            result: String::new(),
            ..draft("")
        });
        assert_eq!(fields(&issues), [ReviewField::State, ReviewField::Result]);
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(ReviewField::State)
        );

        // Nine citations and a missing result: both at once.
        let mut many = ReviewDraft {
            result: String::new(),
            ..draft(crate::machine_text::UNCERTAINTY)
        };
        many.citations = (1..=9).map(|statement| (statement, 1)).collect();
        assert_eq!(
            fields(&validate(&many)),
            [ReviewField::Result, ReviewField::Citations]
        );

        // A complete draft has none; the evidence rule is the verified fact's.
        assert!(validate(&draft(crate::machine_text::UNCERTAINTY)).is_empty());
        assert!(validate(&draft(crate::machine_text::IF_PREMISE)).is_empty());
        let mut verified = draft(crate::machine_text::VERIFIED_FACT);
        verified.evidence.push(cite_evidence(5, 1));
        assert!(validate(&verified).is_empty());
    }

    #[test]
    fn a_hidden_review_condition_is_neither_checked_nor_sent() {
        let mut uncertain = draft(crate::machine_text::UNCERTAINTY);
        uncertain.condition = "when the pilot ends".into();
        assert!(!ReviewField::Condition.shown(&uncertain));
        assert!(validate(&uncertain).is_empty());
        let WorkbenchActionWire::ReviewClaim { condition, .. } = review_action(&uncertain) else {
            panic!("a review request");
        };
        assert_eq!(condition, None);

        // Positive control: the same text on a conditional assumption is sent,
        // and only a conditional assumption's condition is the server's to
        // check (it may be the earlier one), so a blank one passes here.
        let mut conditional = draft(crate::machine_text::CONDITIONAL_ASSUMPTION);
        conditional.condition = "when the pilot ends".into();
        assert!(ReviewField::Condition.shown(&conditional));
        let WorkbenchActionWire::ReviewClaim { condition, .. } = review_action(&conditional) else {
            panic!("a review request");
        };
        assert_eq!(condition.as_deref(), Some("when the pilot ends"));
        conditional.condition = "  ".into();
        assert!(validate(&conditional).is_empty());
        let WorkbenchActionWire::ReviewClaim { condition, .. } = review_action(&conditional) else {
            panic!("a review request");
        };
        assert_eq!(condition, None, "a blank condition is not sent");
        // The value stays in the draft while hidden, and comes back.
        uncertain.state = crate::machine_text::CONDITIONAL_ASSUMPTION.into();
        assert_eq!(uncertain.condition, "when the pilot ends");
    }

    // ── What a review starts from ──

    #[test]
    fn review_evidence_starts_with_the_target_claims_visible_citations() {
        let citation = cite_evidence(7, 3);
        let claim = ClaimWire {
            evidence: vec![citation.clone()],
            inaccessible_evidence_count: 1,
            ..fixtures::claim(1, 2)
        };
        // A material the reviewer cannot see keeps its version.
        assert_eq!(review_evidence(&claim, &[]), vec![citation]);
        assert!(review_evidence(&fixtures::claim(1, 2), &[]).is_empty());
    }

    #[test]
    fn review_evidence_drops_citations_whose_current_version_is_unconfirmed() {
        let material = |id: u128, version: u64, unconfirmed: bool| MaterialWire {
            excluded: unconfirmed,
            unconfirmed,
            ..fixtures::material(id, "Brief", version)
        };
        let claim = ClaimWire {
            evidence: vec![
                cite_evidence(1, 1),
                cite_evidence(2, 1),
                cite_evidence(3, 1),
            ],
            ..fixtures::claim(1, 1)
        };
        // 1: extracted, now v2 → carried to v2; 2: current version unconfirmed
        // → dropped; 3: not visible to the reviewer → kept unchanged.
        let materials = [material(1, 2, false), material(2, 2, true)];
        assert_eq!(
            review_evidence(&claim, &materials),
            vec![cite_evidence(1, 2), cite_evidence(3, 1)]
        );
    }

    /// Statement 1 corrected to wording 2 after the claim cited wording 1:
    /// the review starts from the current wording, so keeping the citation
    /// re-cites it and clears the review need; a statement the read no longer
    /// lists keeps its cited version.
    #[test]
    fn a_review_keeps_a_citation_at_the_current_wording_and_sends_it_when_the_version_moved() {
        let mut corrected = fixtures::statement(1, Some(1));
        corrected.version = 2;
        let ctx = read(claim(vec![cite(1), cite(3)]), vec![corrected]);
        let initial = ReviewSpec::initial(&ctx);
        assert_eq!(initial.citations, BTreeMap::from([(1, 2), (3, 1)]));
        let mut with_reason = initial.clone();
        with_reason.state = crate::machine_text::UNCERTAINTY.into();
        with_reason.result = "Kept".into();
        let WorkbenchActionWire::ReviewClaim { interprets, .. } = review_action(&with_reason)
        else {
            panic!("a review request");
        };
        assert_eq!(
            interprets,
            Some(vec![
                ClientStatementCitationWire {
                    statement: 1,
                    version: 2
                },
                cite(3)
            ]),
            "the same numbers at a newer wording are a change"
        );
        // Uncorrected statements start at their cited version: no change.
        let ctx = read(
            claim(vec![cite(1), cite(3)]),
            vec![
                fixtures::statement(1, Some(1)),
                fixtures::statement(3, None),
            ],
        );
        let unchanged = ReviewDraft {
            state: crate::machine_text::UNCERTAINTY.into(),
            result: "Kept".into(),
            ..ReviewSpec::initial(&ctx)
        };
        let WorkbenchActionWire::ReviewClaim { interprets, .. } = review_action(&unchanged) else {
            panic!("a review request");
        };
        assert_eq!(interprets, None);
        // A review starts from its own claim's citations; a missing claim from none.
        let missing = ReviewCtx {
            claim_id: Uuid::from_u128(9),
            ..ctx
        };
        assert!(ReviewSpec::initial(&missing).citations.is_empty());
    }

    #[test]
    fn a_review_sends_its_citations_only_when_they_change() {
        let chosen = |statements: &[u64]| -> BTreeMap<u64, u64> {
            statements.iter().map(|statement| (*statement, 1)).collect()
        };
        assert_eq!(
            citations_to_send(&chosen(&[1, 2]), &[cite(2), cite(1)]),
            None
        );
        assert_eq!(citations_to_send(&chosen(&[]), &[]), None);
        assert_eq!(
            citations_to_send(&chosen(&[1]), &[cite(1), cite(2)]),
            Some(vec![cite(1)])
        );
        assert_eq!(citations_to_send(&chosen(&[]), &[cite(1)]), Some(vec![]));
        assert_eq!(citations_to_send(&chosen(&[1]), &[]), Some(vec![cite(1)]));
    }

    #[test]
    fn the_same_choice_is_the_same_action_and_more_than_eight_send_nothing() {
        // Checked in either order, the statements go in ascending number.
        let order = |statements: &[u64]| {
            let mut model = ReviewModel::default();
            model.pin(&read(claim(vec![]), vec![]));
            for statement in statements {
                model.edit(ReviewEdit::Citation {
                    statement: *statement,
                    version: 1,
                    on: true,
                });
            }
            model.edit(ReviewEdit::State(crate::machine_text::UNCERTAINTY.into()));
            model.edit(ReviewEdit::Result("Kept".into()));
            model
        };
        let (mut one_then_two, mut two_then_one) = (order(&[1, 2]), order(&[2, 1]));
        let (Submission::Send(first), Submission::Send(second)) = (
            one_then_two.submit(Uuid::from_u128(9)),
            two_then_one.submit(Uuid::from_u128(9)),
        ) else {
            panic!("two requests");
        };
        let WorkbenchActionWire::ReviewClaim { interprets, .. } = first.action.clone() else {
            panic!("a review request");
        };
        assert_eq!(interprets, Some(vec![cite(1), cite(2)]));
        assert_eq!(first.action, second.action);

        // Nine refuse before any request; eight pass.
        let nine: Vec<u64> = (1..=9).collect();
        let mut refused = order(&nine);
        assert_eq!(
            refused.submit(Uuid::from_u128(9)),
            Submission::Invalid(ReviewField::Citations)
        );
        assert!(refused.retry.request.is_none(), "nothing was sent");
        assert_eq!(
            refused.issues.message_of(ReviewField::Citations),
            Some(&Msg::ClaimTooManyCitations)
        );
        let eight: Vec<u64> = (1..=8).collect();
        assert!(matches!(
            order(&eight).submit(Uuid::from_u128(9)),
            Submission::Send(_)
        ));
    }

    #[test]
    fn leaving_a_verified_fact_clears_the_evidence_problem_and_the_count_follows() {
        let mut model = ReviewModel {
            draft: ReviewDraft {
                result: String::new(),
                ..draft(crate::machine_text::VERIFIED_FACT)
            },
            ..ReviewModel::default()
        };
        assert_eq!(
            model.submit(Uuid::from_u128(9)),
            Submission::Invalid(ReviewField::Result)
        );
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        // Uncertainty needs no evidence: that problem goes, the result's stays,
        // and the count shown follows.
        model.edit(ReviewEdit::State(crate::machine_text::UNCERTAINTY.into()));
        assert_eq!(fields(&model.issues), [ReviewField::Result]);
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        // Fixing the last one leaves no summary.
        model.edit(ReviewEdit::Result("Kept".into()));
        assert!(model.issues.is_empty());
        assert_eq!(model.status, None);
    }

    // ── The draft's pin and baseline ──

    fn sent(model: &mut ReviewModel) -> WorkbenchCommandWire {
        match model.submit(Uuid::from_u128(9)) {
            Submission::Send(request) => *request,
            other => panic!("expected a request, got {other:?}"),
        }
    }

    #[test]
    fn a_review_pins_the_claim_version_at_the_first_edit() {
        let at = |version: u64| ReviewCtx {
            data: Rc::new(fixtures::topic_data(vec![fixtures::claim(1, version)])),
            claim_id: Uuid::from_u128(1),
        };
        let mut model = ReviewModel::default();
        // Untouched, the review follows the read.
        assert_eq!(model.shown(&at(2)).version, 2);
        assert_eq!(model.shown(&at(3)).version, 3);
        model.pin(&at(3));
        model.edit(ReviewEdit::State(crate::machine_text::UNCERTAINTY.into()));
        model.edit(ReviewEdit::Result("Kept".into()));
        // The first edit pinned version 3: a newer read does not move it.
        assert_eq!(model.shown(&at(4)).version, 3);
        let WorkbenchActionWire::ReviewClaim { version, .. } = sent(&mut model).action else {
            panic!("a review request");
        };
        assert_eq!(
            version, 3,
            "the request carries the version drafted against"
        );
    }

    #[test]
    fn a_review_uses_its_draft_citation_baseline_after_live_reflection_and_reload() {
        for (baseline, selected) in [(vec![1], vec![2]), (vec![2], vec![])] {
            let cites = |statements: &[u64]| statements.iter().map(|n| cite(*n)).collect();
            let statements = vec![
                fixtures::statement(1, Some(1)),
                fixtures::statement(2, None),
            ];
            let original = read(claim(cites(&baseline)), statements.clone());
            let mut model = ReviewModel::default();
            model.observe_reload(1);
            model.pin(&original);
            model.edit(ReviewEdit::State(crate::machine_text::UNCERTAINTY.into()));
            model.edit(ReviewEdit::Result("Kept".into()));
            // Choose `selected` from the baseline.
            for statement in 1..=2 {
                model.edit(ReviewEdit::Citation {
                    statement,
                    version: 1,
                    on: selected.contains(&statement),
                });
            }
            let first = sent(&mut model);
            let WorkbenchActionWire::ReviewClaim { interprets, .. } = first.action.clone() else {
                panic!("a review request");
            };
            assert_eq!(interprets, Some(cites(&selected)));

            // The committed review is now reflected in the read, even though its
            // response was lost. The draft keeps its own baseline through both a
            // live refresh and a reload.
            let generation = model.generation;
            let lost =
                ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()));
            let _ = model.settle(generation, Err(lost));
            let reflected = read(claim(cites(&selected)), statements);
            assert_eq!(model.shown(&reflected).baseline, cites(&baseline));
            model.observe_reload(2);
            assert_eq!(model.shown(&reflected).baseline, cites(&baseline));
            // Sent again unchanged, it is the very same request: the baseline of
            // the latest read would have made it a different (empty) one.
            assert_eq!(sent(&mut model), first);
            let mut latest = model.shown(&reflected);
            latest.baseline = reflected_baseline(&reflected);
            assert_eq!(
                citations_to_send(&latest.citations, &latest.baseline),
                None,
                "latest props would incorrectly change the retained action"
            );

            // Once the draft settles, the clean form adopts the reflected baseline.
            let generation = model.generation;
            let _ = model.settle(generation, Ok(Uuid::from_u128(1)));
            assert_eq!(model.shown(&reflected).baseline, cites(&selected));
            assert_eq!(model.retry, Retry::new());
        }
    }

    fn reflected_baseline(ctx: &ReviewCtx) -> Vec<ClientStatementCitationWire> {
        ctx.data.claims[0].interprets.clone()
    }

    // ── The form as drawn ──

    #[derive(Clone, PartialEq)]
    struct Shown {
        draft: ReviewDraft,
        issues: Vec<Issue<ReviewField>>,
        status: Option<FormStatus>,
        busy: bool,
        materials: Vec<MaterialWire>,
        statements: Vec<ClientStatementCandidateWire>,
    }

    #[component]
    fn Harness(shown: Shown) -> Element {
        rsx! {
            ReviewClaimFormView {
                base: "review-claim-1".to_owned(),
                draft: shown.draft,
                issues: Issues::new(shown.issues),
                status: shown.status,
                busy: shown.busy,
                materials: shown.materials,
                statements: shown.statements,
            }
        }
    }

    fn render(shown: Shown) -> String {
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn plain(draft: ReviewDraft) -> Shown {
        Shown {
            draft,
            issues: vec![],
            status: None,
            busy: false,
            materials: vec![],
            statements: vec![],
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

    fn assert_in_order(html: &str, texts: &[&str]) {
        let mut from = 0;
        for text in texts {
            let at = html[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
            from += at + text.len();
        }
    }

    #[test]
    fn the_review_condition_renders_only_for_a_conditional_assumption() {
        for state in [
            "",
            crate::machine_text::VERIFIED_FACT,
            crate::machine_text::IF_PREMISE,
            crate::machine_text::UNCERTAINTY,
        ] {
            let html = render(plain(draft(state)));
            assert!(
                !html.contains("review-claim-1-condition"),
                "{state}: {html}"
            );
            assert!(!html.contains("Confirmation condition"), "{state}: {html}");
        }
        // Positive control, in screen order: state, its condition, the result.
        let html = render(plain(draft(crate::machine_text::CONDITIONAL_ASSUMPTION)));
        assert!(html.contains("id=\"review-claim-1-condition\""), "{html}");
        assert!(html.contains(">Confirmation condition</label>"), "{html}");
        let at = |id: &str| html.find(id).unwrap_or_else(|| panic!("{id}: {html}"));
        assert!(
            at("id=\"review-claim-1-state\"") < at("id=\"review-claim-1-condition\"")
                && at("id=\"review-claim-1-condition\"") < at("id=\"review-claim-1-result\""),
            "{html}"
        );
    }

    #[test]
    fn the_review_form_renders_errors_linked_to_their_controls() {
        let mut shown = plain(ReviewDraft {
            result: String::new(),
            ..draft(crate::machine_text::VERIFIED_FACT)
        });
        shown.issues = vec![
            Issue {
                field: ReviewField::Evidence,
                message: Msg::ClaimEvidenceRequired,
            },
            Issue {
                field: ReviewField::Result,
                message: Msg::ReviewResultRequired,
            },
        ];
        shown.status = Some(FormStatus::Invalid(2));
        shown.materials = vec![fixtures::material(1, "Memo", 3)];
        let html = render(shown);
        let form = between(&html, "<form", ">");
        assert!(form.contains("novalidate"), "{html}");
        assert!(form.contains("aria-label=\"Review claim\""), "{html}");
        assert!(
            form.contains("aria-describedby=\"review-claim-1-status\""),
            "{html}"
        );
        let result = between(&html, "<textarea id=\"review-claim-1-result\"", ">");
        assert!(result.contains("aria-invalid=\"true\""), "{result}");
        assert!(
            result.contains("aria-describedby=\"review-claim-1-result-error\""),
            "{result}"
        );
        assert!(
            html.contains(
                "<p id=\"review-claim-1-result-error\" class=\"input-control__error\">A review result is required</p>"
            ),
            "{html}"
        );
        let group = between(&html, "<fieldset id=\"review-claim-1-evidence\"", ">");
        assert!(group.contains("aria-invalid=\"true\""), "{group}");
        assert!(group.contains("tabindex=\"-1\""), "{group}");
        assert!(
            group.contains(
                "aria-describedby=\"review-claim-1-evidence-hint review-claim-1-evidence-error\""
            ),
            "{group}"
        );
        // Exactly one summary, an alert, with the count; a control without a
        // problem carries none.
        assert_eq!(html.matches("role=\"alert\"").count(), 1, "{html}");
        assert!(
            html.contains("<span>Not submitted: 2 fields need attention.</span>"),
            "{html}"
        );
        let state = between(&html, "<select id=\"review-claim-1-state\"", ">");
        assert!(!state.contains("aria-invalid"), "{state}");

        // Without problems nothing is marked and no summary is drawn.
        let html = render(plain(draft(crate::machine_text::UNCERTAINTY)));
        assert!(!html.contains("aria-invalid"), "{html}");
        assert!(!html.contains("role=\"alert\""), "{html}");
        assert!(!between(&html, "<form", ">").contains("aria-describedby"));
    }

    #[test]
    fn two_review_forms_have_distinct_control_ids() {
        let render_for = |base: &str| {
            let mut vdom = VirtualDom::new_with_props(
                BaseHarness,
                BaseHarnessProps {
                    base: base.to_owned(),
                },
            );
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        let html = format!(
            "{}{}",
            render_for("review-claim-1"),
            render_for("review-claim-2")
        );
        for base in ["review-claim-1", "review-claim-2"] {
            for slug in ["state", "result", "evidence", "result-error"] {
                assert_eq!(
                    html.matches(&format!("id=\"{base}-{slug}\"")).count(),
                    1,
                    "{base}-{slug}"
                );
            }
        }
    }

    #[component]
    fn BaseHarness(base: String) -> Element {
        {
            let machine_uncertainty = crate::machine_text::UNCERTAINTY;
            rsx! {
                ReviewClaimFormView {
                    base,
                    draft: draft(machine_uncertainty),
                    issues: Issues::new(vec![Issue {
                        field: ReviewField::Result,
                        message: Msg::ReviewResultRequired,
                    }]),
                    status: Some(FormStatus::Invalid(1)),
                    busy: false,
                    materials: vec![],
                    statements: vec![],
                }
            }
        }
    }

    #[test]
    fn no_client_statement_means_no_citation_fieldset() {
        let html = render(plain(draft(crate::machine_text::UNCERTAINTY)));
        assert!(
            html.contains("<legend class=\"input-control__label\">Readable evidence</legend>"),
            "{html}"
        );
        for absent in [
            "Client statements this claim interprets",
            "Client statement",
            "review-claim-1-citations",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn review_claim_offers_every_client_statement_by_number_after_readable_evidence() {
        let mut shown = plain(draft(crate::machine_text::UNCERTAINTY));
        shown.statements = vec![
            fixtures::statement(1, Some(1)),
            fixtures::statement(2, None),
        ];
        let html = render(shown);
        assert_in_order(
            &html,
            &[
                "Readable evidence</legend>",
                "</fieldset>",
                "Client statements this claim interprets (optional)</legend>",
                "A citation is not evidence: a verified fact still needs readable evidence.",
                "Current citations start selected. Unchecking removes a citation; the client statement itself does not change.",
                ANSWER_CHOICE,
                OPINION_CHOICE,
                "Review claim</button>",
            ],
        );
        // Nothing is checked, and nothing names the surface.
        for id in ["review-claim-1-citations-1", "review-claim-1-citations-2"] {
            assert!(
                !between(&html, &format!("<input id=\"{id}\""), ">").contains("checked"),
                "{id}: {html}"
            );
        }
        assert!(!html.contains("(S-11)"), "{html}");
    }

    #[test]
    fn review_claim_starts_from_the_current_citations() {
        // The draft a review starts from, drawn: statement 2 is cited.
        let ctx = read(
            claim(vec![cite(2)]),
            vec![
                fixtures::statement(1, Some(1)),
                fixtures::statement(2, None),
            ],
        );
        let mut shown = plain(ReviewSpec::initial(&ctx));
        shown.statements = ctx.data.client_statements.clone();
        let html = render(shown);
        assert_in_order(
            &html,
            &[
                "Client statements this claim interprets (optional)</legend>",
                "Current citations start selected.",
                ANSWER_CHOICE,
                OPINION_CHOICE,
            ],
        );
        assert!(
            !between(&html, "<input id=\"review-claim-1-citations-1\"", ">").contains("checked"),
            "{html}"
        );
        assert!(
            between(&html, "<input id=\"review-claim-1-citations-2\"", ">")
                .contains("checked=true"),
            "{html}"
        );

        // A claim that already cites statements is offered its citations even
        // when no statement is listed.
        let ctx = read(claim(vec![cite(2)]), vec![]);
        let html = render(plain(ReviewSpec::initial(&ctx)));
        assert!(
            html.contains("Client statements this claim interprets (optional)"),
            "{html}"
        );
        assert!(html.contains("Current citations start selected."), "{html}");
    }

    #[test]
    fn a_checkbox_name_says_a_corrected_wording_and_a_supersession() {
        let label = |statement: &ClientStatementCandidateWire| {
            crate::claim_form::statement_label(
                crate::i18n::Text::new(ideapot_wire::UiLocale::En),
                statement,
            )
        };
        let mut said = fixtures::statement(1, Some(1));
        assert_eq!(label(&said), ANSWER_CHOICE);
        said.version = 2;
        assert_eq!(label(&said), format!("{ANSWER_CHOICE} · wording v2"));
        said.superseded_by = Some(3);
        assert_eq!(
            label(&said),
            format!("{ANSWER_CHOICE} · wording v2 · superseded by statement 3")
        );
        said.version = 1;
        assert_eq!(
            label(&said),
            format!("{ANSWER_CHOICE} · superseded by statement 3")
        );
    }

    // ── The server's refusals, tied to a field ──

    #[test]
    fn citation_refusals_name_the_client_statements() {
        use crate::test_support::refusal;
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        for code in [
            C::TooManyClientStatements,
            C::DuplicateClientStatement,
            C::UnknownClientStatement,
        ] {
            assert_eq!(
                ReviewSpec::server_field(refusal(code)),
                Some(ReviewField::Citations),
                "{code:?}"
            );
        }
        // The other forms of the claim do not draw the citations.
        assert_eq!(
            ReviewSpec::server_field(refusal(C::Required { field: F::Purpose })),
            None
        );
        assert_eq!(
            ReviewSpec::server_field(refusal(C::IfPremiseNotVerifiable)),
            Some(ReviewField::State)
        );
        assert_eq!(
            ReviewSpec::server_field(refusal(C::Required {
                field: F::ConfirmationCondition
            })),
            Some(ReviewField::Condition)
        );
        assert_eq!(
            ReviewSpec::server_field(Rejection::unknown()),
            None,
            "only a known code links"
        );
    }

    /// Whether the refusal of `code` shows on the rendered form: its field's
    /// control (or group) is `aria-invalid`, described by the error paragraph
    /// that carries the sentence as the catalog words it.
    pub(crate) fn server_code_is_linked(code: ideapot_wire::MessageCodeWire) -> bool {
        let refusal = crate::test_support::refusal(code);
        let Some(field) = ReviewSpec::server_field(refusal) else {
            return false;
        };
        let mut shown = plain(draft(crate::machine_text::CONDITIONAL_ASSUMPTION));
        shown.issues = vec![Issue {
            field,
            message: Msg::Refused(refusal),
        }];
        shown.status = Some(FormStatus::Rejected(refusal));
        shown.materials = vec![fixtures::material(1, "Memo", 3)];
        shown.statements = vec![fixtures::statement(1, None)];
        let html = render(shown);
        let id = ReviewSpec::field_id(field, "review-claim-1");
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
    fn every_mapped_review_refusal_is_linked_on_the_rendered_form() {
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        let mut linked = 0;
        for code in C::SAMPLES.iter().copied().chain([
            C::Required {
                field: F::ClaimBody,
            },
            C::Choose {
                field: F::ContributionForm,
            },
            C::Choose {
                field: F::VerificationState,
            },
            C::Required {
                field: F::ConfirmationCondition,
            },
            C::Required {
                field: F::ReviewResult,
            },
        ]) {
            if ReviewSpec::server_field(crate::test_support::refusal(code)).is_some() {
                assert!(server_code_is_linked(code), "{code:?}");
                linked += 1;
            }
        }
        assert!(linked >= 10, "{linked}");
        // Positive control of the check itself: a code no field takes is not.
        assert!(!server_code_is_linked(C::Required { field: F::Purpose }));
    }
}
