// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Expert clarification requests against the in-memory ledger: one session
//! budget, owner-only visibility, and recipient eligibility.
use ideapot_wire::MessageCodeWire;
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    conformance::persistence::CommitStage,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::{
    approve_data_processing, ask_question, dispatch_expert_request, expert_requests,
    handle_membership, handle_open_topic, open_ai_session, raise_question_limit,
    request_expert_clarification, resume_ai_session, AiSessionCommandError as Error,
    AiSessionReadPort, ApproveDataProcessing, DomainEvent, ExpertRequestBlock as Block,
    ExpertRequestStatus as Status, ExpertRequestSummary, MembershipAction, MembershipRequest,
    ModelAnswer, ModelError, ModelPort, ModelRequest, OpenTopicRequest, PartialPerspective,
    Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};

struct Model;
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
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

const INELIGIBLE: MessageCodeWire = MessageCodeWire::RecipientIneligible;

fn human(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    owner: Uuid,
    expert: Uuid,
    topic: Uuid,
    session: Uuid,
    turn: Uuid,
    commands: std::sync::atomic::AtomicU64,
}

impl World {
    fn command(&self) -> Uuid {
        Uuid::from_u128(
            0x9000
                + u128::from(
                    self.commands
                        .fetch_add(1, std::sync::atomic::Ordering::SeqCst),
                ),
        )
    }

    async fn member(&self, topic: Uuid, member: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &human(self.owner),
            MembershipRequest {
                command_id: self.command(),
                topic_id: topic,
                member_id: member,
                action,
            },
        )
        .await
        .expect("membership");
    }

    async fn relate(&self, topic: Uuid, member: Uuid) {
        self.member(
            topic,
            member,
            MembershipAction::Relate {
                reason: "knows".into(),
            },
        )
        .await;
    }

    async fn open_topic(&self, title: &str) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &human(self.owner),
            OpenTopicRequest {
                command_id: self.command(),
                title: title.into(),
                purpose: "purpose".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id
    }

    /// Owner, one admitted-and-related expert, and a session with `limit`
    /// questions that already answered one.
    async fn new(limit: u32) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let world = World {
            store,
            ids: FakeId::new(1000, 1000),
            clock: FakeClock::new(1),
            owner: Uuid::from_u128(1),
            expert: Uuid::from_u128(2),
            topic: Uuid::nil(),
            session: Uuid::nil(),
            turn: Uuid::nil(),
            commands: 0.into(),
        };
        let topic = world.open_topic("topic").await;
        world
            .member(topic, world.expert, MembershipAction::Admit)
            .await;
        world.relate(topic, world.expert).await;
        approve_data_processing(
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(world.owner),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: world.owner,
                criteria: Default::default(),
                approved_topic_ids: vec![topic],
            },
            world.command(),
        )
        .await
        .expect("approval");
        let opened = open_ai_session(
            world.store.as_ref(),
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(world.owner),
            topic,
            Some(limit),
        )
        .await
        .expect("session");
        let mut world = World {
            topic,
            session: opened.session_id,
            ..world
        };
        world.ask("first question").await.expect("first answer");
        let view = world
            .store
            .session_content(world.session)
            .await
            .unwrap()
            .unwrap();
        world.turn = view.turns[0].event_id;
        world
    }

    async fn ask(&self, question: &str) -> Result<(), Error> {
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model: &Model,
                ids: &self.ids,
                clock: &self.clock,
            },
            &human(self.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session,
                command_id: self.command(),
                question: question.into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .map(|_| ())
    }

    async fn request_as(
        &self,
        principal: &Principal,
        command: Uuid,
        recipient: Uuid,
        question: &str,
    ) -> Result<ExpertRequestSummary, Error> {
        request_expert_clarification(
            &ideapot_application::ExpertRequestPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            principal,
            ideapot_application::ExpertClarificationRequest {
                session_id: self.session,
                command_id: command,
                recipient_id: recipient,
                source_turn_id: self.turn,
                question: question.into(),
                reason: "why".into(),
            },
        )
        .await
    }

    async fn request(&self, question: &str) -> Result<ExpertRequestSummary, Error> {
        self.request_as(&human(self.owner), self.command(), self.expert, question)
            .await
    }

    async fn dispatch(&self, request: Uuid) -> Result<ExpertRequestSummary, Error> {
        dispatch_expert_request(
            &ideapot_application::ExpertRequestPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &human(self.owner),
            ideapot_application::ExpertRequestDispatchRequest {
                session_id: self.session,
                command_id: self.command(),
                request_id: request,
            },
        )
        .await
    }

    async fn list(&self, principal: &Principal) -> Result<Vec<ExpertRequestSummary>, Error> {
        expert_requests(self.store.as_ref(), principal, self.session).await
    }

    async fn view(&self) -> ideapot_application::AiSessionView {
        self.store
            .session_content(self.session)
            .await
            .unwrap()
            .unwrap()
    }
}

#[tokio::test]
async fn a_question_that_commits_first_makes_the_paused_request_conflict_without_a_trace() {
    let w = World::new(3).await;
    assert!(w.list(&human(w.owner)).await.unwrap().is_empty());
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let command = w.command();
    let owner = human(w.owner);
    let paused = w.request_as(&owner, command, w.expert, "Q");
    let competing = async {
        hold.wait_held().await;
        let answered = w.ask("second question").await;
        hold.release();
        answered
    };
    let (request, answered) = tokio::join!(paused, competing);
    answered.expect("question commits first");
    assert_eq!(request, Err(Error::Conflict));
    assert!(w.view().await.expert_requests.is_empty());
    assert_eq!(w.view().await.state.questions_used, 2);
    // The retry is judged against the state the question left behind.
    let retried = w
        .request_as(&human(w.owner), command, w.expert, "Q")
        .await
        .unwrap();
    assert_eq!((retried.status, retried.remaining), (Status::Pending, 0));
    assert_eq!(w.ask("third question").await, Err(Error::BudgetExhausted));
    let blocked = w.request("Another").await.unwrap();
    assert_eq!(
        (blocked.status, blocked.blocked_by),
        (Status::Unresolved, Some(Block::QuestionLimit))
    );
    let view = w.view().await;
    assert_eq!(view.state.questions_used, view.state.question_limit);
}

#[tokio::test]
async fn every_ineligible_recipient_gets_the_same_message_and_leaves_nothing() {
    let w = World::new(4).await;
    let elsewhere = w.open_topic("other topic").await;
    let stranger = Uuid::from_u128(30);
    let unrelated = Uuid::from_u128(31);
    let only_elsewhere = Uuid::from_u128(32);
    w.member(w.topic, unrelated, MembershipAction::Admit).await;
    w.member(w.topic, only_elsewhere, MembershipAction::Admit)
        .await;
    w.member(elsewhere, only_elsewhere, MembershipAction::Admit)
        .await;
    w.relate(elsewhere, only_elsewhere).await;
    let events = w.store.event_count();
    for (label, recipient) in [
        ("not a member", stranger),
        ("member, not related", unrelated),
        ("related only in another topic", only_elsewhere),
        ("the requester", w.owner),
        ("unknown id", Uuid::from_u128(99)),
    ] {
        assert_eq!(
            w.request_as(&human(w.owner), w.command(), recipient, "Q")
                .await,
            Err(Error::Invalid(INELIGIBLE)),
            "{label}"
        );
    }
    assert_eq!(w.store.event_count(), events);
    assert_eq!(w.view().await.state.questions_used, 1);
    assert_eq!(
        w.request_as(&human(w.owner), w.command(), w.expert, " \n ")
            .await,
        Err(Error::Invalid(MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::Question
        }))
    );
    let agent = Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: w.owner.to_string(),
        },
    };
    assert_eq!(
        w.request_as(&agent, w.command(), w.expert, "Q").await,
        Err(Error::Denied)
    );
    assert_eq!(w.store.event_count(), events);
    // Another topic's streams are never touched by a request.
    let other_before: Vec<_> = w
        .store
        .events()
        .into_iter()
        .filter(|recorded| recorded.header.stream_id == elsewhere)
        .collect();
    w.request("Q").await.unwrap();
    let other_after: Vec<_> = w
        .store
        .events()
        .into_iter()
        .filter(|recorded| recorded.header.stream_id == elsewhere)
        .collect();
    assert_eq!(other_before, other_after);
}

#[tokio::test]
async fn only_the_session_owner_can_read_or_send_requests() {
    let w = World::new(4).await;
    let recorded = w.request("Q").await.unwrap();
    let other_member = Uuid::from_u128(40);
    w.member(w.topic, other_member, MembershipAction::Admit)
        .await;
    let events = w.store.event_count();
    for (label, viewer) in [
        ("recipient", w.expert),
        ("other member", other_member),
        ("outsider", Uuid::from_u128(41)),
    ] {
        let principal = human(viewer);
        assert_eq!(w.list(&principal).await, Err(Error::NotFound), "{label}");
        assert_eq!(
            w.request_as(&principal, w.command(), w.expert, "Q").await,
            Err(Error::NotFound),
            "{label}"
        );
        assert_eq!(
            dispatch_expert_request(
                &ideapot_application::ExpertRequestPorts {
                    commit: w.store.as_ref(),
                    reader: w.store.as_ref(),
                    workbench: w.store.as_ref(),
                    ids: &w.ids,
                    clock: &w.clock,
                },
                &principal,
                ideapot_application::ExpertRequestDispatchRequest {
                    session_id: w.session,
                    command_id: w.command(),
                    request_id: recorded.request_id,
                },
            )
            .await,
            Err(Error::NotFound),
            "{label}"
        );
    }
    assert_eq!(w.store.event_count(), events);
    let listed = w.list(&human(w.owner)).await.unwrap();
    assert_eq!(listed, vec![recorded]);
    assert_eq!(listed[0].status, Status::Pending);
}

#[tokio::test]
async fn blocked_requests_stay_unresolved_until_an_explicit_send() {
    let w = World::new(2).await;
    let first = w.request("Q1").await.unwrap();
    assert_eq!(first.status, Status::Pending);
    let unresolved = w.request("Q2").await.unwrap();
    assert_eq!(
        (
            unresolved.status,
            unresolved.blocked_by,
            unresolved.remaining
        ),
        (Status::Unresolved, Some(Block::QuestionLimit), 0)
    );
    assert_eq!(
        w.dispatch(unresolved.request_id).await,
        Err(Error::BudgetExhausted)
    );
    assert!(matches!(
        w.dispatch(first.request_id).await,
        Err(Error::Invalid(reason)) if reason == MessageCodeWire::RequestAlreadySent
    ));

    let session = w.session;
    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: w.store.as_ref(),
            reader: w.store.as_ref(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &human(w.owner),
        ideapot_application::RaiseQuestionLimitRequest {
            session_id: session,
            new_limit: 4,
            command_id: w.command(),
        },
    )
    .await
    .unwrap();
    let listed = w.list(&human(w.owner)).await.unwrap();
    assert_eq!(listed[1].status, Status::Unresolved);
    assert_eq!(listed[1].blocked_by, Some(Block::SessionPaused));
    assert_eq!(
        w.dispatch(unresolved.request_id).await,
        Err(Error::BudgetExhausted)
    );

    // Recipient eligibility outranks both budget reasons.
    w.member(w.topic, w.expert, MembershipAction::Remove).await;
    let listed = w.list(&human(w.owner)).await.unwrap();
    assert_eq!(listed[1].blocked_by, Some(Block::RecipientUnavailable));
    assert_eq!(listed[0].blocked_by, None, "sent requests are not blocked");
    w.member(w.topic, w.expert, MembershipAction::Admit).await;
    w.relate(w.topic, w.expert).await;

    resume_ai_session(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        &w.clock,
        &human(w.owner),
        session,
        w.command(),
    )
    .await
    .unwrap();
    let listed = w.list(&human(w.owner)).await.unwrap();
    assert_eq!(
        (listed[1].status, listed[1].blocked_by),
        (Status::Unresolved, None),
        "raise and resume alone never send"
    );
    let sent = w.dispatch(unresolved.request_id).await.unwrap();
    assert_eq!((sent.status, sent.remaining), (Status::Pending, 1));
    let view = w.view().await;
    assert_eq!(view.state.questions_used, 3);
    assert_eq!(
        view.expert_requests
            .iter()
            .map(|request| request.status)
            .collect::<Vec<_>>(),
        vec![Status::Pending, Status::Pending]
    );
}

#[tokio::test]
async fn a_request_lands_on_the_session_stream_with_its_command_as_causation() {
    let w = World::new(3).await;
    let command = w.command();
    let summary = w
        .request_as(&human(w.owner), command, w.expert, "What changed?")
        .await
        .unwrap();
    let view = w.view().await;
    let record = &view.expert_requests[0];
    assert_eq!(record.command_id, command);
    assert_eq!(
        (record.question.as_str(), record.reason.as_str()),
        ("What changed?", "why")
    );
    assert_eq!(summary.context_topic_version, record.context_topic_version);
    assert_eq!(record.source_turn_id, w.turn);
    assert!(record.dispatched_event_id.is_some());
    let session_events = w
        .store
        .events()
        .into_iter()
        .filter(|recorded| recorded.header.stream_id == w.session)
        .collect::<Vec<_>>();
    assert!(session_events
        .iter()
        .all(|recorded| matches!(recorded.event, DomainEvent::AiSession(_))));
    let batch: Vec<_> = session_events
        .iter()
        .filter(|recorded| recorded.header.causation_id == command)
        .collect();
    assert_eq!(batch.len(), 3, "record, send and debit share the command");
}

impl World {
    async fn claim_action(&self, action: ideapot_wire::workbench::WorkbenchActionWire) -> Uuid {
        let blobs = ideapot_application::testkit::blob_memory::MemoryBlobStore::new();
        let extraction = ideapot_application::testkit::extraction_stub::StubExtractionPort::new();
        ideapot_application::handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &blobs,
                content_store: self.store.as_ref(),
                extraction: &extraction,
                ids: &self.ids,
                clock: &self.clock,
            },
            &human(self.owner),
            ideapot_wire::workbench::WorkbenchCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("workbench command")
        .target_id
    }
}

/// An answer that rests on a claim which later cites a connector material is
/// never handed to an expert, at the request or at the send.
#[tokio::test]
async fn a_source_answer_resting_on_a_connector_material_is_refused_at_request_and_send() {
    use ideapot_wire::workbench::{MaterialCitationWire, WorkbenchActionWire};
    const NOT_SENT: MessageCodeWire = MessageCodeWire::SourceNotSent;
    let w = World::new(2).await;
    let claim = w
        .claim_action(WorkbenchActionWire::RecordClaim {
            body: "SOURCE-CLAIM-BODY".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: Vec::new(),
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        })
        .await;
    w.ask("second question").await.expect("answer on the claim");
    let turn = w.view().await.turns[1].event_id;
    let make = |command: Uuid| ideapot_application::ExpertClarificationRequest {
        session_id: w.session,
        command_id: command,
        recipient_id: w.expert,
        source_turn_id: turn,
        question: "Q".into(),
        reason: "why".into(),
    };
    let ports = || ideapot_application::ExpertRequestPorts {
        commit: w.store.as_ref(),
        reader: w.store.as_ref(),
        workbench: w.store.as_ref(),
        ids: &w.ids,
        clock: &w.clock,
    };
    // The budget is spent, so the request is recorded unsent while its
    // source answer is still clean.
    let recorded = request_expert_clarification(&ports(), &human(w.owner), make(w.command()))
        .await
        .expect("a clean source answer");
    assert_eq!(recorded.status, Status::Unresolved);
    let page = Uuid::from_u128(0xC011_0009);
    ideapot_application::testkit::connector_stub::seed_connector_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        page,
        w.owner,
        "Fetched page",
        "PAGE-BODY",
    )
    .await;
    w.claim_action(WorkbenchActionWire::ReviewClaim {
        claim_id: claim,
        version: 1,
        condition: None,
        state: "Uncertainty".into(),
        evidence: vec![MaterialCitationWire {
            material_id: page,
            version: 1,
        }],
        result: "Looked again".into(),
        interprets: None,
    })
    .await;
    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: w.store.as_ref(),
            reader: w.store.as_ref(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &human(w.owner),
        ideapot_application::RaiseQuestionLimitRequest {
            session_id: w.session,
            new_limit: 6,
            command_id: w.command(),
        },
    )
    .await
    .unwrap();
    resume_ai_session(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        &w.clock,
        &human(w.owner),
        w.session,
        w.command(),
    )
    .await
    .unwrap();
    let events = w.store.events().len();
    assert_eq!(
        w.dispatch(recorded.request_id).await,
        Err(Error::Invalid(NOT_SENT))
    );
    assert_eq!(
        request_expert_clarification(&ports(), &human(w.owner), make(w.command())).await,
        Err(Error::Invalid(NOT_SENT))
    );
    assert_eq!(w.store.events().len(), events, "nothing recorded or sent");
}
