// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Expert responses and withdrawals against the in-memory ledger: one exchange
//! stream per request, party-only commands that leave nothing behind when
//! refused, races on the exchange and topic streams, and no effect on the
//! question limit, personal understanding records or AI context.
use ideapot_wire::MessageCodeWire;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    conformance::persistence::CommitStage,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::{
    answer_expert_request, approve_data_processing, ask_question, decline_expert_request,
    handle_membership, handle_open_topic, open_ai_session, request_expert_clarification,
    services::{
        agreement::{handle_agreement, TopicAgreementService},
        context_assembler::PRIVATE_QUESTION_ASSEMBLY_VERSION,
        understanding::{handle_understanding, TopicUnderstandingService, UnderstandingReads},
    },
    withdraw_expert_answer, withdraw_expert_request, AiSessionCommandError as Error,
    AiSessionEvent, AiSessionReadPort, ApproveDataProcessing, CommitPort, ContentRef, DomainEvent,
    ExpertExchangeEvent, ExpertExchangeStatus as Exchange, ExpertRequestStatus,
    ExpertRequestSummary, IdPort, IdempotencyKey, IncomingExpertRequest, MembershipAction,
    MembershipRequest, ModelAnswer, ModelError, ModelPort, ModelRequest, OpenTopicRequest,
    PartialPerspective, Principal, RecordedDomainEvent, SentExpertRequest, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
};
use parking_lot::Mutex;

const NOT_OPEN: MessageCodeWire = MessageCodeWire::ExchangeNotOpen;
const NOT_ANSWERED: MessageCodeWire = MessageCodeWire::NoAnswerToWithdraw;

/// Answers every question and keeps each prompt it was given.
#[derive(Default)]
struct Model(Mutex<Vec<String>>);
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.0.lock().push(request.data);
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

/// Deterministic ids that remember every minted content id, so a refused
/// command can be shown to have stored no body under any id it drew.
struct Ids {
    inner: FakeId,
    issued: Mutex<Vec<Uuid>>,
}

impl IdPort for Ids {
    fn next_event_id(&self) -> Uuid {
        self.inner.next_event_id()
    }
    fn next_uuid(&self) -> Uuid {
        let id = self.inner.next_uuid();
        self.issued.lock().push(id);
        id
    }
}

fn human(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

const OWNER: u128 = 1;
const EXPERT: u128 = 2;
const COLLEAGUE: u128 = 3;
const BYSTANDER: u128 = 4;
const OUTSIDER: u128 = 99;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn key(who: u128, command_type: &str, request: Uuid, command: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: id(who),
        command_type: command_type.into(),
        scope_marker: request.to_string(),
        key: command,
    }
}

/// The ledger, minted ids and receipts as they were before a command.
struct Mark {
    events: usize,
    issued: usize,
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: Ids,
    clock: FakeClock,
    topic: Uuid,
    session: Uuid,
    turn: Uuid,
    commands: AtomicU64,
}

impl World {
    fn command(&self) -> Uuid {
        Uuid::from_u128(0x9000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn member(&self, topic: Uuid, member: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &human(id(OWNER)),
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
                reason: "Knows the pilot".into(),
            },
        )
        .await;
    }

    async fn open_topic(&self, title: &str) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &human(id(OWNER)),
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

    /// Owner `owner`, related expert `zed` and colleague `alpha`, an unrelated
    /// member, and a private session with `limit` questions that answered one.
    async fn new(limit: u32) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for (member, handle) in [
            (OWNER, "owner"),
            (EXPERT, "zed"),
            (COLLEAGUE, "alpha"),
            (BYSTANDER, "bystander"),
        ] {
            store.set_handle(id(member), handle);
        }
        let world = World {
            store,
            ids: Ids {
                inner: FakeId::new(1000, 1000),
                issued: Mutex::new(Vec::new()),
            },
            clock: FakeClock::new(1_000),
            topic: Uuid::nil(),
            session: Uuid::nil(),
            turn: Uuid::nil(),
            commands: 0.into(),
        };
        let topic = world.open_topic("Pilot topic").await;
        for member in [EXPERT, COLLEAGUE, BYSTANDER] {
            world
                .member(topic, id(member), MembershipAction::Admit)
                .await;
        }
        world.relate(topic, id(EXPERT)).await;
        world.relate(topic, id(COLLEAGUE)).await;
        approve_data_processing(
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(id(OWNER)),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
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
        let opened = open_ai_session(
            world.store.as_ref(),
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(id(OWNER)),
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
        world
            .ask_with(&Model::default(), OWNER, world.session, "first question")
            .await
            .expect("first answer");
        world.turn = world.session_view().await.turns[0].event_id;
        world
    }

    async fn ask_with(
        &self,
        model: &Model,
        who: u128,
        session: Uuid,
        question: &str,
    ) -> Result<(), Error> {
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model,
                ids: &self.ids,
                clock: &self.clock,
            },
            &human(id(who)),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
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

    async fn session_view(&self) -> ideapot_application::AiSessionView {
        self.store
            .session_content(self.session)
            .await
            .unwrap()
            .unwrap()
    }

    async fn questions_used(&self) -> u32 {
        self.session_view().await.state.questions_used
    }

    async fn topic_version(&self) -> u64 {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
            .access
            .facts
            .version
    }

    async fn request(&self, question: &str) -> ExpertRequestSummary {
        request_expert_clarification(
            &ideapot_application::ExpertRequestPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &human(id(OWNER)),
            ideapot_application::ExpertClarificationRequest {
                session_id: self.session,
                command_id: self.command(),
                recipient_id: id(EXPERT),
                source_turn_id: self.turn,
                question: question.into(),
                reason: format!("why {question}"),
            },
        )
        .await
        .expect("request recorded")
    }

    /// A request that was dispatched to the expert.
    async fn sent(&self, question: &str) -> Uuid {
        let summary = self.request(question).await;
        assert_eq!(summary.status, ExpertRequestStatus::Pending);
        summary.request_id
    }

    async fn answer_as(
        &self,
        who: &Principal,
        topic: Uuid,
        request: Uuid,
        command: Uuid,
        answer: &str,
    ) -> Result<IncomingExpertRequest, Error> {
        answer_expert_request(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            who,
            ideapot_application::ExpertAnswerRequest {
                topic_id: topic,
                request_id: request,
                command_id: command,
                answer: answer.into(),
            },
        )
        .await
    }

    async fn answer(&self, request: Uuid, answer: &str) -> Result<IncomingExpertRequest, Error> {
        self.answer_as(
            &human(id(EXPERT)),
            self.topic,
            request,
            self.command(),
            answer,
        )
        .await
    }

    async fn decline_as(
        &self,
        who: &Principal,
        topic: Uuid,
        request: Uuid,
        command: Uuid,
        note: Option<&str>,
    ) -> Result<IncomingExpertRequest, Error> {
        decline_expert_request(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            who,
            ideapot_application::ExpertDeclineRequest {
                topic_id: topic,
                request_id: request,
                command_id: command,
                note: note.map(str::to_owned),
            },
        )
        .await
    }

    async fn decline(
        &self,
        request: Uuid,
        note: Option<&str>,
    ) -> Result<IncomingExpertRequest, Error> {
        self.decline_as(
            &human(id(EXPERT)),
            self.topic,
            request,
            self.command(),
            note,
        )
        .await
    }

    async fn withdraw_answer_as(
        &self,
        who: &Principal,
        topic: Uuid,
        request: Uuid,
        command: Uuid,
    ) -> Result<IncomingExpertRequest, Error> {
        withdraw_expert_answer(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            who,
            ideapot_application::ExpertAnswerWithdrawalRequest {
                topic_id: topic,
                request_id: request,
                command_id: command,
            },
        )
        .await
    }

    async fn withdraw_answer(&self, request: Uuid) -> Result<IncomingExpertRequest, Error> {
        self.withdraw_answer_as(&human(id(EXPERT)), self.topic, request, self.command())
            .await
    }

    async fn withdraw_request_as(
        &self,
        who: &Principal,
        session: Uuid,
        request: Uuid,
        command: Uuid,
    ) -> Result<SentExpertRequest, Error> {
        withdraw_expert_request(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            who,
            ideapot_application::ExpertRequestWithdrawalRequest {
                session_id: session,
                request_id: request,
                command_id: command,
            },
        )
        .await
    }

    async fn withdraw_request(&self, request: Uuid) -> Result<SentExpertRequest, Error> {
        self.withdraw_request_as(&human(id(OWNER)), self.session, request, self.command())
            .await
    }

    fn mark(&self) -> Mark {
        Mark {
            events: self.store.event_count(),
            issued: self.ids.issued.lock().len(),
        }
    }

    /// No event, no body under any id minted since `mark`, and no receipt.
    async fn assert_untouched(&self, mark: &Mark, receipt: &IdempotencyKey, label: &str) {
        assert_eq!(self.store.event_count(), mark.events, "{label}: no event");
        let minted: Vec<Uuid> = self.ids.issued.lock()[mark.issued..].to_vec();
        for content_id in minted {
            assert!(
                self.store
                    .content(&ContentRef {
                        content_id,
                        version: 1,
                    })
                    .is_none(),
                "{label}: no body"
            );
        }
        assert!(
            matches!(
                self.store.lookup_idempotent(receipt, [0; 32]).await,
                Ok(None)
            ),
            "{label}: no receipt"
        );
    }

    /// Events appended since `mark`.
    fn events_since(&self, mark: &Mark) -> Vec<RecordedDomainEvent> {
        self.store.events()[mark.events..].to_vec()
    }
}

fn exchange(record: &RecordedDomainEvent) -> &ExpertExchangeEvent {
    match &record.event {
        DomainEvent::ExpertExchange(event) => event,
        other => panic!("expected an exchange event, got {other:?}"),
    }
}

#[tokio::test]
async fn an_answer_is_one_exchange_event_with_its_body_and_a_retry_replays_it() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    let used = w.questions_used().await;
    let version = w.topic_version().await;
    let command = w.command();
    let text = "  Use the 2024 cohort, not the pilot one.\n";
    let mark = w.mark();
    w.clock.set_time(7_000);
    let answered = w
        .answer_as(&human(id(EXPERT)), w.topic, request, command, text)
        .await
        .expect("answer");

    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 1, "exactly one event");
    let record = &appended[0];
    assert_eq!(
        record.header.stream_id, request,
        "the exchange stream is the request id"
    );
    let ExpertExchangeEvent::ExpertAnswerRecorded {
        request_id,
        topic_id,
        requester_id,
        responder_id,
        answer,
        context_topic_version,
    } = exchange(record)
    else {
        panic!("expected an answer");
    };
    assert_eq!(
        (*request_id, *topic_id, *requester_id, *responder_id),
        (request, w.topic, id(OWNER), id(EXPERT))
    );
    assert_eq!(*context_topic_version, version);
    assert_eq!(
        w.store.content(answer).as_deref(),
        Some(text),
        "the body is stored as received"
    );

    assert_eq!(answered.request_id, request);
    assert_eq!(answered.question, "Which sample?");
    let response = answered.response.clone().expect("a response");
    assert_eq!(response.status, Exchange::Answered);
    assert_eq!(response.answer.as_deref(), Some(text));
    assert_eq!(response.note, None);
    assert_eq!(response.context_topic_version, Some(version));
    assert_eq!(
        response.responded_at_micros,
        Some(record.header.recorded_at)
    );
    assert!(response.available);

    // The same command and body replays the current state without a write.
    let after = w.mark();
    assert_eq!(
        w.answer_as(&human(id(EXPERT)), w.topic, request, command, text)
            .await,
        Ok(answered.clone())
    );
    assert_eq!(w.store.event_count(), after.events);
    // The same command with another body is a conflict, not a second answer.
    assert_eq!(
        w.answer_as(&human(id(EXPERT)), w.topic, request, command, "Other")
            .await,
        Err(Error::Conflict)
    );
    assert_eq!(w.store.event_count(), after.events);
    // A new answer or decline is refused because the exchange is closed.
    let second = w.command();
    assert_eq!(
        w.answer_as(&human(id(EXPERT)), w.topic, request, second, "Again")
            .await,
        Err(Error::Invalid(NOT_OPEN))
    );
    w.assert_untouched(
        &after,
        &key(EXPERT, "AnswerExpertRequest", request, second),
        "second answer",
    )
    .await;
    let decline = w.command();
    assert_eq!(
        w.decline_as(&human(id(EXPERT)), w.topic, request, decline, None)
            .await,
        Err(Error::Invalid(NOT_OPEN))
    );
    w.assert_untouched(
        &after,
        &key(EXPERT, "DeclineExpertRequest", request, decline),
        "decline after answer",
    )
    .await;
    assert_eq!(w.questions_used().await, used, "answering spends nothing");
}

#[tokio::test]
async fn declining_records_an_optional_note_and_closes_the_request() {
    let w = World::new(6).await;
    let with_note = w.sent("Which sample?").await;
    let without_note = w.sent("Which cohort?").await;
    let used = w.questions_used().await;

    let mark = w.mark();
    let declined = w
        .decline(with_note, Some("Ask the survey team"))
        .await
        .unwrap();
    let response = declined.response.unwrap();
    assert_eq!(response.status, Exchange::Declined);
    assert_eq!(response.note.as_deref(), Some("Ask the survey team"));
    assert_eq!(response.answer, None);
    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 1);
    let ExpertExchangeEvent::ExpertRequestDeclined { note, .. } = exchange(&appended[0]) else {
        panic!("expected a decline");
    };
    assert_eq!(
        w.store.content(note.as_ref().unwrap()).as_deref(),
        Some("Ask the survey team")
    );

    // A blank note is no note: no body is written.
    let mark = w.mark();
    let declined = w.decline(without_note, Some(" \n ")).await.unwrap();
    let response = declined.response.unwrap();
    assert_eq!((response.status, response.note), (Exchange::Declined, None));
    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 1);
    assert!(matches!(
        exchange(&appended[0]),
        ExpertExchangeEvent::ExpertRequestDeclined { note: None, .. }
    ));
    let minted: Vec<Uuid> = w.ids.issued.lock()[mark.issued..].to_vec();
    assert!(minted.iter().all(|content_id| w
        .store
        .content(&ContentRef {
            content_id: *content_id,
            version: 1
        })
        .is_none()));

    // Declined is final: no answer, no second decline, nothing to withdraw.
    let mark = w.mark();
    assert_eq!(
        w.answer(with_note, "Late answer").await,
        Err(Error::Invalid(NOT_OPEN))
    );
    assert_eq!(
        w.decline(with_note, None).await,
        Err(Error::Invalid(NOT_OPEN))
    );
    assert_eq!(
        w.withdraw_answer(with_note).await,
        Err(Error::Invalid(NOT_ANSWERED))
    );
    assert_eq!(
        w.withdraw_request(with_note).await,
        Err(Error::Invalid(NOT_OPEN))
    );
    assert_eq!(w.store.event_count(), mark.events);
    assert_eq!(w.questions_used().await, used);
}

#[tokio::test]
async fn only_an_answer_can_be_withdrawn_and_only_once() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    let used = w.questions_used().await;
    let open = w.command();
    let mark = w.mark();
    assert_eq!(
        w.withdraw_answer_as(&human(id(EXPERT)), w.topic, request, open)
            .await,
        Err(Error::Invalid(NOT_ANSWERED))
    );
    w.assert_untouched(
        &mark,
        &key(EXPERT, "WithdrawExpertAnswer", request, open),
        "nothing to withdraw yet",
    )
    .await;

    w.answer(request, "Use the 2024 cohort").await.unwrap();
    let mark = w.mark();
    let command = w.command();
    let withdrawn = w
        .withdraw_answer_as(&human(id(EXPERT)), w.topic, request, command)
        .await
        .unwrap();
    let response = withdrawn.response.clone().unwrap();
    assert_eq!(response.status, Exchange::AnswerWithdrawn);
    assert_eq!(
        (response.answer, response.note),
        (None, None),
        "a withdrawn answer is never served again"
    );
    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 1);
    assert_eq!(
        exchange(&appended[0]),
        &ExpertExchangeEvent::ExpertAnswerWithdrawn {
            request_id: request,
            topic_id: w.topic,
            requester_id: id(OWNER),
            responder_id: id(EXPERT),
        }
    );
    // The retry replays; another command finds nothing left to withdraw.
    let mark = w.mark();
    assert_eq!(
        w.withdraw_answer_as(&human(id(EXPERT)), w.topic, request, command)
            .await,
        Ok(withdrawn)
    );
    assert_eq!(
        w.withdraw_answer(request).await,
        Err(Error::Invalid(NOT_ANSWERED))
    );
    assert_eq!(
        w.answer(request, "A new answer").await,
        Err(Error::Invalid(NOT_OPEN))
    );
    assert_eq!(w.store.event_count(), mark.events);
    assert_eq!(w.questions_used().await, used);
}

#[tokio::test]
async fn a_responder_who_is_no_longer_related_can_still_withdraw_their_answer() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    w.answer(request, "Use the 2024 cohort").await.unwrap();
    w.member(w.topic, id(EXPERT), MembershipAction::Remove)
        .await;
    w.member(w.topic, id(EXPERT), MembershipAction::Admit).await;
    let mark = w.mark();
    // The withdrawal is recorded; the request itself is no longer listed for an
    // unrelated member, so the command reports the same `NotFound` the list does.
    assert_eq!(w.withdraw_answer(request).await, Err(Error::NotFound));
    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 1);
    assert!(matches!(
        exchange(&appended[0]),
        ExpertExchangeEvent::ExpertAnswerWithdrawn { .. }
    ));

    // A removed responder cannot.
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    w.answer(request, "Use the 2024 cohort").await.unwrap();
    w.member(w.topic, id(EXPERT), MembershipAction::Remove)
        .await;
    let command = w.command();
    let mark = w.mark();
    assert_eq!(
        w.withdraw_answer_as(&human(id(EXPERT)), w.topic, request, command)
            .await,
        Err(Error::NotFound)
    );
    w.assert_untouched(
        &mark,
        &key(EXPERT, "WithdrawExpertAnswer", request, command),
        "removed responder",
    )
    .await;
}

#[tokio::test]
async fn the_requester_withdraws_an_open_request_without_getting_the_question_back() {
    let w = World::new(6).await;
    let request = w.sent("Which sample?").await;
    let answered = w.sent("Which cohort?").await;
    w.answer(answered, "The 2024 one").await.unwrap();
    let used = w.questions_used().await;

    let command = w.command();
    let mark = w.mark();
    let sent = w
        .withdraw_request_as(&human(id(OWNER)), w.session, request, command)
        .await
        .unwrap();
    assert_eq!(sent.summary.request_id, request);
    let response = sent.response.clone().unwrap();
    assert_eq!(response.status, Exchange::RequestWithdrawn);
    assert_eq!((response.answer, response.note), (None, None));
    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 1);
    assert_eq!(appended[0].header.stream_id, request);
    assert_eq!(
        exchange(&appended[0]),
        &ExpertExchangeEvent::ExpertRequestWithdrawn {
            request_id: request,
            topic_id: w.topic,
            requester_id: id(OWNER),
            recipient_id: id(EXPERT),
        }
    );
    assert_eq!(
        w.questions_used().await,
        used,
        "the question is not returned"
    );

    let mark = w.mark();
    assert_eq!(
        w.withdraw_request_as(&human(id(OWNER)), w.session, request, command)
            .await,
        Ok(sent),
        "a retry replays"
    );
    assert_eq!(
        w.withdraw_request(request).await,
        Err(Error::Invalid(NOT_OPEN))
    );
    // The recipient can no longer respond.
    assert_eq!(
        w.answer(request, "Too late").await,
        Err(Error::Invalid(NOT_OPEN))
    );
    assert_eq!(
        w.decline(request, None).await,
        Err(Error::Invalid(NOT_OPEN))
    );
    // An answered request cannot be withdrawn by the requester.
    assert_eq!(
        w.withdraw_request(answered).await,
        Err(Error::Invalid(NOT_OPEN))
    );
    assert_eq!(w.store.event_count(), mark.events);
    assert_eq!(w.questions_used().await, used);
}

#[tokio::test]
async fn every_non_party_gets_the_same_not_found_and_leaves_nothing() {
    let w = World::new(6).await;
    let open = w.sent("Which sample?").await;
    let answered = w.sent("Which cohort?").await;
    w.answer(answered, "The 2024 one").await.unwrap();
    let elsewhere = w.open_topic("Other topic").await;
    w.member(elsewhere, id(EXPERT), MembershipAction::Admit)
        .await;
    w.relate(elsewhere, id(EXPERT)).await;
    let unknown = id(0xBAD);

    let cases = [
        ("requester", OWNER, w.topic, open, answered),
        ("related colleague", COLLEAGUE, w.topic, open, answered),
        ("unrelated member", BYSTANDER, w.topic, open, answered),
        ("outsider", OUTSIDER, w.topic, open, answered),
        ("unknown request", EXPERT, w.topic, unknown, unknown),
        ("another topic", EXPERT, elsewhere, open, answered),
    ];
    for (label, who, topic, open, answered) in cases {
        let principal = human(id(who));
        let command = w.command();
        let mark = w.mark();
        assert_eq!(
            w.answer_as(&principal, topic, open, command, "An answer")
                .await,
            Err(Error::NotFound),
            "{label}: answer"
        );
        w.assert_untouched(
            &mark,
            &key(who, "AnswerExpertRequest", open, command),
            label,
        )
        .await;
        assert_eq!(
            w.decline_as(&principal, topic, open, command, Some("A note"))
                .await,
            Err(Error::NotFound),
            "{label}: decline"
        );
        w.assert_untouched(
            &mark,
            &key(who, "DeclineExpertRequest", open, command),
            label,
        )
        .await;
        assert_eq!(
            w.withdraw_answer_as(&principal, topic, answered, command)
                .await,
            Err(Error::NotFound),
            "{label}: withdraw answer"
        );
        w.assert_untouched(
            &mark,
            &key(who, "WithdrawExpertAnswer", answered, command),
            label,
        )
        .await;
    }

    for (label, who, session, request) in [
        ("recipient", EXPERT, w.session, open),
        ("related colleague", COLLEAGUE, w.session, open),
        ("unrelated member", BYSTANDER, w.session, open),
        ("outsider", OUTSIDER, w.session, open),
        ("unknown request", OWNER, w.session, unknown),
        ("unknown session", OWNER, id(0xBAD5), open),
    ] {
        let command = w.command();
        let mark = w.mark();
        assert_eq!(
            w.withdraw_request_as(&human(id(who)), session, request, command)
                .await,
            Err(Error::NotFound),
            "{label}: withdraw request"
        );
        w.assert_untouched(
            &mark,
            &key(who, "WithdrawExpertRequest", request, command),
            label,
        )
        .await;
    }
}

#[tokio::test]
async fn an_unresolved_request_has_no_exchange() {
    let w = World::new(2).await;
    w.sent("Which sample?").await;
    let blocked = w.request("Which cohort?").await;
    assert_eq!(blocked.status, ExpertRequestStatus::Unresolved);
    let request = blocked.request_id;
    let command = w.command();
    let mark = w.mark();
    assert_eq!(
        w.answer_as(&human(id(EXPERT)), w.topic, request, command, "An answer")
            .await,
        Err(Error::NotFound)
    );
    assert_eq!(
        w.decline_as(&human(id(EXPERT)), w.topic, request, command, None)
            .await,
        Err(Error::NotFound)
    );
    assert_eq!(
        w.withdraw_request_as(&human(id(OWNER)), w.session, request, command)
            .await,
        Err(Error::NotFound)
    );
    for (who, command_type) in [
        (EXPERT, "AnswerExpertRequest"),
        (EXPERT, "DeclineExpertRequest"),
        (OWNER, "WithdrawExpertRequest"),
    ] {
        w.assert_untouched(
            &mark,
            &key(who, command_type, request, command),
            command_type,
        )
        .await;
    }
}

#[tokio::test]
async fn losing_eligibility_before_answering_is_not_found() {
    for (label, change) in [
        (
            "recipient removed",
            vec![(EXPERT, MembershipAction::Remove)],
        ),
        (
            "recipient no longer related",
            vec![
                (EXPERT, MembershipAction::Remove),
                (EXPERT, MembershipAction::Admit),
            ],
        ),
        ("requester removed", vec![(OWNER, MembershipAction::Remove)]),
    ] {
        let w = World::new(4).await;
        let request = w.sent("Which sample?").await;
        for (member, action) in change {
            w.member(w.topic, id(member), action).await;
        }
        let command = w.command();
        let mark = w.mark();
        assert_eq!(
            w.answer_as(&human(id(EXPERT)), w.topic, request, command, "An answer")
                .await,
            Err(Error::NotFound),
            "{label}"
        );
        assert_eq!(
            w.decline_as(&human(id(EXPERT)), w.topic, request, command, None)
                .await,
            Err(Error::NotFound),
            "{label}"
        );
        w.assert_untouched(
            &mark,
            &key(EXPERT, "AnswerExpertRequest", request, command),
            label,
        )
        .await;
        w.assert_untouched(
            &mark,
            &key(EXPERT, "DeclineExpertRequest", request, command),
            label,
        )
        .await;
    }

    // A removed requester cannot withdraw either.
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    w.member(w.topic, id(OWNER), MembershipAction::Remove).await;
    let mark = w.mark();
    assert_eq!(w.withdraw_request(request).await, Err(Error::NotFound));
    assert_eq!(w.store.event_count(), mark.events);
}

#[tokio::test]
async fn non_human_actors_are_denied_before_anything_else() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    let agent = |who: u128| Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: id(who).to_string(),
        },
    };
    let mark = w.mark();
    assert_eq!(
        w.answer_as(&agent(EXPERT), w.topic, request, w.command(), " ")
            .await,
        Err(Error::Denied),
        "denied even before the blank answer is judged"
    );
    assert_eq!(
        w.answer_as(&agent(EXPERT), w.topic, request, w.command(), "Answer")
            .await,
        Err(Error::Denied)
    );
    assert_eq!(
        w.decline_as(&agent(EXPERT), w.topic, request, w.command(), None)
            .await,
        Err(Error::Denied)
    );
    assert_eq!(
        w.withdraw_answer_as(&agent(EXPERT), w.topic, request, w.command())
            .await,
        Err(Error::Denied)
    );
    assert_eq!(
        w.withdraw_request_as(&agent(OWNER), w.session, request, w.command())
            .await,
        Err(Error::Denied)
    );
    assert_eq!(w.store.event_count(), mark.events);
}

#[tokio::test]
async fn a_blank_answer_is_invalid_and_writes_nothing() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    let command = w.command();
    let mark = w.mark();
    assert_eq!(
        w.answer_as(&human(id(EXPERT)), w.topic, request, command, " \n\t ")
            .await,
        Err(Error::Invalid(MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::Answer
        }))
    );
    w.assert_untouched(
        &mark,
        &key(EXPERT, "AnswerExpertRequest", request, command),
        "blank",
    )
    .await;
    // The request is still open.
    w.answer(request, "Now an answer").await.unwrap();
}

#[tokio::test]
async fn a_topic_change_after_the_decision_read_makes_the_answer_conflict() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    let command = w.command();
    let mark = w.mark();
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let expert = human(id(EXPERT));
    let paused = w.answer_as(&expert, w.topic, request, command, "Use the 2024 cohort");
    let competing = async {
        hold.wait_held().await;
        w.member(w.topic, id(OUTSIDER), MembershipAction::Admit)
            .await;
        hold.release();
    };
    let (answered, ()) = tokio::join!(paused, competing);
    assert_eq!(answered, Err(Error::Conflict));
    let appended = w.events_since(&mark);
    assert!(
        appended
            .iter()
            .all(|record| !matches!(record.event, DomainEvent::ExpertExchange(_))),
        "only the membership change landed"
    );
    let minted: Vec<Uuid> = w.ids.issued.lock()[mark.issued..].to_vec();
    assert!(minted.iter().all(|content_id| w
        .store
        .content(&ContentRef {
            content_id: *content_id,
            version: 1
        })
        .is_none()));
    // The same command is judged again against the new topic version.
    let retried = w
        .answer_as(&expert, w.topic, request, command, "Use the 2024 cohort")
        .await
        .unwrap();
    assert_eq!(
        retried.response.unwrap().context_topic_version,
        Some(w.topic_version().await)
    );
}

#[tokio::test]
async fn a_request_withdrawal_that_commits_first_makes_the_paused_answer_conflict() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    let used = w.questions_used().await;
    let command = w.command();
    let mark = w.mark();
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let expert = human(id(EXPERT));
    let paused = w.answer_as(&expert, w.topic, request, command, "Use the 2024 cohort");
    let competing = async {
        hold.wait_held().await;
        let withdrawn = w.withdraw_request(request).await;
        hold.release();
        withdrawn
    };
    let (answered, withdrawn) = tokio::join!(paused, competing);
    assert_eq!(
        withdrawn.unwrap().response.unwrap().status,
        Exchange::RequestWithdrawn
    );
    assert_eq!(answered, Err(Error::Conflict));
    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 1, "only the withdrawal");
    assert!(matches!(
        exchange(&appended[0]),
        ExpertExchangeEvent::ExpertRequestWithdrawn { .. }
    ));
    let minted: Vec<Uuid> = w.ids.issued.lock()[mark.issued..].to_vec();
    assert!(
        minted.iter().all(|content_id| w
            .store
            .content(&ContentRef {
                content_id: *content_id,
                version: 1
            })
            .is_none()),
        "the losing answer left no body"
    );
    // The retry is judged against the state the withdrawal left behind.
    assert_eq!(
        w.answer_as(&expert, w.topic, request, command, "Use the 2024 cohort")
            .await,
        Err(Error::Invalid(NOT_OPEN))
    );
    assert_eq!(w.store.event_count(), mark.events + 1);
    assert_eq!(w.questions_used().await, used);
}

#[tokio::test]
async fn withdrawing_an_answer_is_not_guarded_by_the_topic_version() {
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    w.answer(request, "Use the 2024 cohort").await.unwrap();
    let command = w.command();
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let expert = human(id(EXPERT));
    let paused = w.withdraw_answer_as(&expert, w.topic, request, command);
    let competing = async {
        hold.wait_held().await;
        w.member(w.topic, id(OUTSIDER), MembershipAction::Admit)
            .await;
        hold.release();
    };
    let (withdrawn, ()) = tokio::join!(paused, competing);
    assert_eq!(
        withdrawn.unwrap().response.unwrap().status,
        Exchange::AnswerWithdrawn
    );
}

impl World {
    async fn understand(&self, who: u128, action: UnderstandingActionWire) -> Uuid {
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            &self.clock,
            &human(id(who)),
            UnderstandingCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("understanding record")
        .target_id
    }

    async fn agree(&self, who: u128, action: AgreementActionWire) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &human(id(who)),
            AgreementCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("agreement record");
    }
}

#[tokio::test]
async fn responses_create_no_understanding_stance_or_agreement_records() {
    let w = World::new(6).await;
    // Only related members propose or state on a decision.
    w.relate(w.topic, id(OWNER)).await;
    let key_question = w
        .understand(
            OWNER,
            UnderstandingActionWire::PoseKeyQuestion {
                question: "Who decides?".into(),
            },
        )
        .await;
    let topic_version = w.topic_version().await;
    for who in [OWNER, EXPERT] {
        w.understand(
            who,
            UnderstandingActionWire::RecordAlignment {
                topic_version,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: key_question,
                    answer: "A person".into(),
                    meaning_unclear: false,
                }],
                reason: "My own reading".into(),
                personal: None,
            },
        )
        .await;
        w.understand(
            who,
            UnderstandingActionWire::RecordStance {
                topic_version,
                position: "Support".into(),
                reason: "My own position".into(),
                audience: "TopicMembers".into(),
            },
        )
        .await;
    }
    w.agree(
        OWNER,
        AgreementActionWire::ProposeDecision {
            topic_version,
            wording: "Keep the pilot cohort".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises: Vec::new(),
        },
    )
    .await;
    w.agree(
        EXPERT,
        AgreementActionWire::RecordDecisionStatement {
            topic_version,
            wording_version: 1,
            position: "Agree".into(),
            reason: "My own decision".into(),
            audience: "RelatedMembers".into(),
        },
    )
    .await;

    let read_clock = Arc::new(FakeClock::new(1_000));
    let understanding_reads = TopicUnderstandingService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        read_clock.clone(),
        None,
    );
    let agreement_reads = TopicAgreementService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        read_clock,
    );
    let mut before = Vec::new();
    for who in [OWNER, EXPERT] {
        before.push((
            understanding_reads.read(id(who), w.topic).await.unwrap(),
            agreement_reads.read(id(who), w.topic).await.unwrap(),
        ));
    }

    let answered = w.sent("Which sample?").await;
    let declined = w.sent("Which cohort?").await;
    let withdrawn = w.sent("Which site?").await;
    let used = w.questions_used().await;
    let mark = w.mark();
    w.answer(answered, "Use the 2024 cohort").await.unwrap();
    w.decline(declined, Some("Ask the survey team"))
        .await
        .unwrap();
    w.withdraw_answer(answered).await.unwrap();
    w.withdraw_request(withdrawn).await.unwrap();

    let appended = w.events_since(&mark);
    assert_eq!(appended.len(), 4);
    assert!(
        appended
            .iter()
            .all(|record| matches!(record.event, DomainEvent::ExpertExchange(_))),
        "the only new events are exchange events"
    );
    let mut after = Vec::new();
    for who in [OWNER, EXPERT] {
        after.push((
            understanding_reads.read(id(who), w.topic).await.unwrap(),
            agreement_reads.read(id(who), w.topic).await.unwrap(),
        ));
    }
    assert_eq!(after, before);
    assert_eq!(w.questions_used().await, used);
}

#[tokio::test]
async fn an_answer_never_enters_the_requesters_ai_context() {
    const MARKER: &str = "EXPERT-ANSWER-MARKER-7f3c";
    let w = World::new(4).await;
    let request = w.sent("Which sample?").await;
    let mark = w.mark();
    w.answer(request, &format!("Use the 2024 cohort. {MARKER}"))
        .await
        .unwrap();
    let appended = w.events_since(&mark);
    let answer_event = appended[0].header.event_id;
    let ExpertExchangeEvent::ExpertAnswerRecorded { answer, .. } = exchange(&appended[0]) else {
        panic!("expected an answer");
    };
    let answer = answer.clone();

    let model = Model::default();
    w.ask_with(
        &model,
        OWNER,
        w.session,
        "What changed since QUESTION-PROBE?",
    )
    .await
    .unwrap();
    let prompts = model.0.lock().clone();
    assert_eq!(prompts.len(), 1);
    assert!(
        prompts[0].contains("QUESTION-PROBE"),
        "the captured prompt is the requester's real prompt"
    );
    assert!(!prompts[0].contains(MARKER));
    let evidence = w
        .store
        .events()
        .into_iter()
        .rev()
        .find_map(|record| match record.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                assembly_version,
                used_content,
                used_event_ids,
                ..
            }) => Some((assembly_version, used_content, used_event_ids)),
            _ => None,
        })
        .unwrap();
    assert_eq!(evidence.0, PRIVATE_QUESTION_ASSEMBLY_VERSION);
    assert!(!evidence.1.contains(&answer));
    assert!(!evidence.2.contains(&answer_event));
}
