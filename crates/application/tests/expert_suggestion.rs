// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The AI expert recipient suggestion against the in-memory ledger: the model
//! orders only eligible candidates, nothing is selected, and every refusal or
//! failure leaves the deterministic list with no (or exactly one) debit.
use std::sync::{
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::{
    approve_data_processing, ask_question, handle_membership, handle_open_topic, open_ai_session,
    suggest_expert_recipients, AiSessionCommandError as Error, AiSessionModelPorts,
    AiSessionReadPort, ApproveDataProcessing, ExpertRequestDelivery, ExpertSuggestionItem,
    ExpertSuggestionProposal, MembershipAction, MembershipRequest, ModelAnswer, ModelError,
    ModelPort, ModelRequest, OpenTopicRequest, PartialPerspective, Principal,
    SuggestExpertRecipientsRequest, EXPERT_SUGGESTION_CANDIDATE_PREFIX, EXPERT_SUGGESTION_PURPOSE,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const EXPERT: u128 = 2;
const COLLEAGUE: u128 = 3;
const BYSTANDER: u128 = 4;
const MODEL_ID: &str = "gpt-6-luna";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn human(n: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(n).to_string(),
        },
    }
}

/// The store, topic, member and new reason of one relate command.
type Relate = (Arc<MemoryCommitPort>, Uuid, u128, String);

/// Answers a suggestion call with the configured order; counts the provider
/// calls of that purpose and keeps what each one was sent.
struct Model {
    ranked: Mutex<Vec<(String, String)>>,
    fail: AtomicBool,
    suggestion_calls: AtomicUsize,
    sent: Mutex<Vec<ModelRequest>>,
    /// Runs once while a suggestion call is in flight: relates `member` again
    /// with a new reason on `topic`.
    during: Mutex<Option<Relate>>,
}

impl Model {
    fn new(ranked: Vec<(String, String)>) -> Self {
        Self {
            ranked: Mutex::new(ranked),
            fail: AtomicBool::new(false),
            suggestion_calls: AtomicUsize::new(0),
            sent: Mutex::new(Vec::new()),
            during: Mutex::new(None),
        }
    }

    fn calls(&self) -> usize {
        self.suggestion_calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let suggestion = request.purpose == EXPERT_SUGGESTION_PURPOSE;
        if suggestion {
            self.suggestion_calls.fetch_add(1, Ordering::SeqCst);
            self.sent.lock().push(request);
            let during = self.during.lock().take();
            if let Some((store, topic, member, reason)) = during {
                // A member already related is removed, admitted and related
                // again for the new reason.
                let ids = FakeId::new(7000, 7000);
                let clock = FakeClock::new(5_000);
                for (command, action) in [
                    (0xAA00, MembershipAction::Remove),
                    (0xAA01, MembershipAction::Admit),
                    (0xAA02, MembershipAction::Relate { reason }),
                ] {
                    handle_membership(
                        store.as_ref(),
                        store.clone(),
                        &ids,
                        &clock,
                        &human(OWNER),
                        MembershipRequest {
                            command_id: id(command),
                            topic_id: topic,
                            member_id: id(member),
                            action,
                        },
                    )
                    .await
                    .expect("relate again during the call");
                }
            }
            if self.fail.load(Ordering::SeqCst) {
                return Err(ModelError::Unavailable);
            }
        }
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: suggestion.then(|| ExpertSuggestionProposal {
                ranked: self
                    .ranked
                    .lock()
                    .iter()
                    .map(|(member_id, reason)| ExpertSuggestionItem {
                        member_id: member_id.clone(),
                        reason: reason.clone(),
                    })
                    .collect(),
            }),
            evidence: vec!["evidence".into()],
            hypotheses: vec![],
            unknowns: vec![],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    session: Uuid,
    topic: Uuid,
    commands: AtomicU64,
}

impl World {
    fn command(&self) -> Uuid {
        Uuid::from_u128(0x9000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn member(&self, topic: Uuid, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &human(OWNER),
            MembershipRequest {
                command_id: self.command(),
                topic_id: topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    /// Owner, related `zed` and `alpha`, a related owner, an unrelated
    /// bystander, and a private session of `limit` questions.
    async fn new(limit: u32, approved: bool) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for (member, handle) in [
            (OWNER, "owner"),
            (EXPERT, "zed"),
            (COLLEAGUE, "alpha"),
            (BYSTANDER, "bystander"),
        ] {
            store.set_handle(id(member), handle);
        }
        let mut world = World {
            store,
            ids: FakeId::new(1000, 1000),
            clock: FakeClock::new(1_000),
            session: Uuid::nil(),
            topic: Uuid::nil(),
            commands: 0.into(),
        };
        let topic = handle_open_topic(
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(OWNER),
            OpenTopicRequest {
                command_id: world.command(),
                title: "Pilot topic".into(),
                purpose: "purpose".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        world.topic = topic;
        for member in [EXPERT, COLLEAGUE, BYSTANDER] {
            world.member(topic, member, MembershipAction::Admit).await;
        }
        for (member, reason) in [
            (EXPERT, "Reviews the pilot"),
            (COLLEAGUE, "Ran the survey"),
            (OWNER, "Asked the question"),
        ] {
            world
                .member(
                    topic,
                    member,
                    MembershipAction::Relate {
                        reason: reason.into(),
                    },
                )
                .await;
        }
        if approved {
            approve_data_processing(
                world.store.as_ref(),
                &world.ids,
                &world.clock,
                &human(OWNER),
                ApproveDataProcessing {
                    provider: "openai".into(),
                    model_id: MODEL_ID.into(),
                    purpose: "demo".into(),
                    store_responses: false,
                    hosted_tools: vec![],
                    approver_id: id(OWNER),
                    criteria: Default::default(),
                    approved_topic_ids: vec![topic],
                },
                world.command(),
            )
            .await
            .expect("approval");
        }
        world.session = open_ai_session(
            world.store.as_ref(),
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(OWNER),
            topic,
            Some(limit),
        )
        .await
        .expect("session")
        .session_id;
        world
    }

    fn ports<'a>(&'a self, model: &'a Model) -> AiSessionModelPorts<'a> {
        AiSessionModelPorts {
            commit: self.store.as_ref(),
            reader: self.store.as_ref(),
            workbench: self.store.as_ref(),
            content: self.store.as_ref(),
            model,
            ids: &self.ids,
            clock: &self.clock,
        }
    }

    async fn ask(&self, model: &Model, question: &str) -> Result<(), Error> {
        ask_question(
            &self.ports(model),
            &human(OWNER),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session,
                command_id: self.command(),
                question: question.into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: MODEL_ID,
                input_budget: Some(12000),
            },
        )
        .await
        .map(|_| ())
    }

    async fn suggest_as(
        &self,
        model: &Model,
        principal: u128,
        command: Uuid,
        question: &str,
    ) -> Result<ideapot_application::ExpertRecipientSuggestion, Error> {
        self.suggest_in(
            ideapot_application::AnswerLanguage::English,
            model,
            principal,
            command,
            question,
        )
        .await
    }

    async fn suggest_in(
        &self,
        answer_language: ideapot_application::AnswerLanguage,
        model: &Model,
        principal: u128,
        command: Uuid,
        question: &str,
    ) -> Result<ideapot_application::ExpertRecipientSuggestion, Error> {
        suggest_expert_recipients(
            &self.ports(model),
            &human(principal),
            SuggestExpertRecipientsRequest {
                answer_language,
                session_id: self.session,
                command_id: command,
                question: question.into(),
                model_id: MODEL_ID,
                input_budget: Some(12000),
            },
        )
        .await
    }

    async fn suggest(
        &self,
        model: &Model,
        question: &str,
    ) -> Result<ideapot_application::ExpertRecipientSuggestion, Error> {
        self.suggest_as(model, OWNER, self.command(), question)
            .await
    }

    async fn used(&self) -> u32 {
        let (state, _) = self
            .store
            .session_facts(self.session)
            .await
            .unwrap()
            .unwrap();
        state.questions_used
    }
}

fn ranked(items: &[(u128, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(member, reason)| (id(*member).to_string(), (*reason).to_owned()))
        .collect()
}

#[tokio::test]
async fn the_order_and_reasons_come_back_and_ids_outside_the_candidates_are_dropped() {
    let w = World::new(4, true).await;
    let model = Model::new(ranked(&[
        // Not related, the author, an unknown id and a repeat are all outside
        // the eligible set or already listed.
        (BYSTANDER, "Knows nothing about it"),
        (COLLEAGUE, "Ran the survey the question is about"),
        (OWNER, "Asked it themself"),
        (999, "Not a member at all"),
        (EXPERT, "Reviews the pilot evidence"),
        (COLLEAGUE, "Listed twice"),
    ]));
    w.ask(&model, "EARLIER-PRIVATE-SENTINEL question")
        .await
        .expect("ordinary question");
    let before = w.used().await;
    let suggestion = w
        .suggest(&model, "Who can confirm the survey size?")
        .await
        .unwrap();
    assert_eq!(
        suggestion
            .suggestions
            .iter()
            .map(|s| (s.member_id, s.handle.as_str(), s.reason.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (
                id(COLLEAGUE),
                "alpha",
                "Ran the survey the question is about"
            ),
            (id(EXPERT), "zed", "Reviews the pilot evidence"),
        ]
    );
    assert_eq!(model.calls(), 1);
    assert_eq!(w.used().await, before + 1, "one question debited");
    assert_eq!(suggestion.remaining, 4 - (before + 1));
    // What the provider saw: the question and the two eligible candidates,
    // never the author, the unrelated member, or the session's own history.
    let sent = model.sent.lock();
    let data = &sent[0].data;
    assert!(data.contains("Who can confirm the survey size?"));
    for (member, reason) in [(COLLEAGUE, "Ran the survey"), (EXPERT, "Reviews the pilot")] {
        assert!(
            data.contains(&format!(
                "{EXPERT_SUGGESTION_CANDIDATE_PREFIX}{}",
                id(member)
            )) && data.contains(reason)
        );
    }
    for hidden in [
        id(OWNER).to_string(),
        id(BYSTANDER).to_string(),
        "Asked the question".to_owned(),
        "EARLIER-PRIVATE-SENTINEL".to_owned(),
        "CANDIDATE-PRIVATE-SENTINEL".to_owned(),
    ] {
        assert!(!data.contains(&hidden), "{hidden}");
        assert!(!sent[0].instructions.contains(&hidden), "{hidden}");
    }
    assert_eq!(sent[0].purpose, EXPERT_SUGGESTION_PURPOSE);
    let shown = format!("{:?}", suggestion.suggestions);
    assert!(!shown.contains("CANDIDATE-PRIVATE-SENTINEL"));
}

#[tokio::test]
async fn a_candidate_related_again_for_another_reason_during_the_call_is_dropped() {
    let w = World::new(4, true).await;
    let model = Model::new(ranked(&[
        (EXPERT, "Reviews the pilot evidence"),
        (COLLEAGUE, "Ran the survey"),
    ]));
    *model.during.lock() = Some((
        w.store.clone(),
        w.topic,
        EXPERT,
        "Now reviews something else".into(),
    ));
    let suggestion = w.suggest(&model, "Who knows?").await.unwrap();
    assert_eq!(
        suggestion
            .suggestions
            .iter()
            .map(|s| s.member_id)
            .collect::<Vec<_>>(),
        vec![id(COLLEAGUE)]
    );
    assert_eq!(model.calls(), 1);
}

#[tokio::test]
async fn without_a_processing_approval_the_provider_is_never_called() {
    let w = World::new(4, false).await;
    let model = Model::new(ranked(&[(EXPERT, "Reviews the pilot evidence")]));
    assert_eq!(w.suggest(&model, "Who knows?").await, Err(Error::Denied));
    assert_eq!(model.calls(), 0);
    assert_eq!(w.used().await, 0);
}

#[tokio::test]
async fn an_exhausted_limit_never_calls_the_provider() {
    let w = World::new(1, true).await;
    let model = Model::new(ranked(&[(EXPERT, "Reviews the pilot evidence")]));
    w.ask(&model, "Uses the only question").await.unwrap();
    assert_eq!(
        w.suggest(&model, "Who knows?").await,
        Err(Error::BudgetExhausted)
    );
    assert_eq!(model.calls(), 0);
    assert_eq!(w.used().await, 1);
}

#[tokio::test]
async fn a_retry_of_the_same_command_never_calls_or_debits_again() {
    let w = World::new(4, true).await;
    let model = Model::new(ranked(&[(EXPERT, "Reviews the pilot evidence")]));
    let command = w.command();
    w.suggest_as(&model, OWNER, command, "Who knows?")
        .await
        .unwrap();
    assert_eq!(w.used().await, 1);
    assert_eq!(
        w.suggest_as(&model, OWNER, command, "Who knows?").await,
        Err(Error::CallInterrupted)
    );
    assert_eq!(model.calls(), 1);
    assert_eq!(w.used().await, 1);
    // A new command is a new explicit request and a new debit.
    w.suggest(&model, "Who knows?").await.unwrap();
    assert_eq!(model.calls(), 2);
    assert_eq!(w.used().await, 2);
}

#[tokio::test]
async fn a_failed_or_unusable_call_keeps_its_one_debit_and_shows_nothing() {
    let w = World::new(6, true).await;
    let model = Model::new(ranked(&[
        (BYSTANDER, "Not a candidate"),
        (OWNER, "The author"),
    ]));
    // Only ids outside the candidate set: nothing usable.
    assert_eq!(
        w.suggest(&model, "Who knows?").await,
        Err(Error::CallUnavailable)
    );
    assert_eq!((model.calls(), w.used().await), (1, 1));
    // An empty reason is unusable text.
    *model.ranked.lock() = ranked(&[(EXPERT, "   ")]);
    assert_eq!(
        w.suggest(&model, "Who knows?").await,
        Err(Error::CallUnavailable)
    );
    assert_eq!((model.calls(), w.used().await), (2, 2));
    // A provider failure.
    model.fail.store(true, Ordering::SeqCst);
    assert_eq!(
        w.suggest(&model, "Who knows?").await,
        Err(Error::CallUnavailable)
    );
    assert_eq!((model.calls(), w.used().await), (3, 3));
}

#[tokio::test]
async fn only_the_session_owner_can_ask_and_the_question_must_be_written() {
    let w = World::new(4, true).await;
    let model = Model::new(ranked(&[(EXPERT, "Reviews the pilot evidence")]));
    for other in [EXPERT, BYSTANDER, 99] {
        assert_eq!(
            w.suggest_as(&model, other, w.command(), "Who knows?").await,
            Err(Error::NotFound),
            "{other}"
        );
    }
    assert!(matches!(
        w.suggest(&model, "   ").await,
        Err(Error::Invalid(_))
    ));
    assert_eq!((model.calls(), w.used().await), (0, 0));
}

#[tokio::test]
async fn the_deterministic_list_is_unchanged_by_a_suggestion() {
    let w = World::new(4, true).await;
    let model = Model::new(ranked(&[(EXPERT, "Reviews the pilot evidence")]));
    let delivery = ExpertRequestDelivery {
        sessions: w.store.as_ref(),
        workbench: w.store.as_ref(),
        content: w.store.as_ref(),
    };
    let before = delivery.candidates(&human(OWNER), w.session).await.unwrap();
    w.suggest(&model, "Who knows?").await.unwrap();
    assert_eq!(
        delivery.candidates(&human(OWNER), w.session).await.unwrap(),
        before
    );
    assert_eq!(
        before.iter().map(|c| c.handle.as_str()).collect::<Vec<_>>(),
        ["alpha", "zed"]
    );
}

#[tokio::test]
async fn a_suggestion_names_the_screen_language_once_and_keeps_the_data() {
    use ideapot_application::AnswerLanguage;
    let w = World::new(4, true).await;
    let model = Model::new(ranked(&[(EXPERT, "Reviews the pilot evidence")]));
    for answer_language in [AnswerLanguage::English, AnswerLanguage::Korean] {
        w.suggest_in(answer_language, &model, OWNER, w.command(), "Who knows?")
            .await
            .unwrap();
    }
    let requests = model.sent.lock().clone();
    assert_eq!(requests.len(), 2);
    let count = |text: &str, sentence: &str| text.matches(sentence).count();
    for (request, en, ko) in [(&requests[0], 1, 0), (&requests[1], 0, 1)] {
        assert_eq!(
            count(
                &request.instructions,
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN
            ),
            en
        );
        assert_eq!(
            count(
                &request.instructions,
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_KO
            ),
            ko
        );
    }
    assert_eq!(requests[0].data, requests[1].data);
}
