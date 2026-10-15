// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::{
    ask_question, open_ai_session, raise_question_limit, resume_ai_session, AiSessionCommandError,
    AiSessionEvent, AiSessionReadPort, AiSessionState, AiSessionView, ContentRef, ContentStorePort,
    DataProcessingApproved, DomainEvent, ModelAnswer, ModelError, ModelPort, ModelRequest,
    Principal, SessionTurn, TopicAiContext, TopicCommitError,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};

struct ReadFixture {
    owner: Uuid,
    topic: Uuid,
    session: Option<AiSessionView>,
    approval: Option<(DataProcessingApproved, i64)>,
}
#[async_trait]
impl AiSessionReadPort for ReadFixture {
    async fn owned_session(
        &self,
        session_id: Uuid,
        owner_id: Uuid,
    ) -> Result<Option<AiSessionView>, TopicCommitError> {
        Ok((owner_id == self.owner)
            .then(|| self.session.clone())
            .flatten()
            .filter(|view| view.state.session_id == session_id))
    }
    async fn session_for_topic(
        &self,
        topic_id: Uuid,
        owner_id: Uuid,
    ) -> Result<Option<AiSessionView>, TopicCommitError> {
        Ok((owner_id == self.owner && topic_id == self.topic)
            .then(|| self.session.clone())
            .flatten())
    }
    async fn administrative_session_state(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, TopicCommitError> {
        Ok(self
            .session
            .as_ref()
            .filter(|view| view.state.session_id == session_id)
            .map(|view| (view.state.clone(), view.version)))
    }
    async fn owned_topic(
        &self,
        topic_id: Uuid,
        owner_id: Uuid,
    ) -> Result<Option<TopicAiContext>, TopicCommitError> {
        Ok(
            (owner_id == self.owner && topic_id == self.topic).then(|| TopicAiContext {
                topic_id,
                title: content_ref(4),
                purpose: content_ref(5),
                title_text: "private title".into(),
                purpose_text: "private purpose".into(),
            }),
        )
    }
    async fn current_data_processing(
        &self,
    ) -> Result<Option<(DataProcessingApproved, i64)>, TopicCommitError> {
        Ok(self.approval.clone())
    }
}

struct Content;
#[async_trait]
impl ContentStorePort for Content {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, TopicCommitError> {
        Ok(Some(
            if reference.content_id == Uuid::from_u128(4) {
                "private title"
            } else {
                "private purpose"
            }
            .to_owned(),
        ))
    }
}

struct Model {
    calls: AtomicUsize,
    fail: bool,
}
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            return Err(ModelError::Unavailable);
        }
        Ok(ModelAnswer {
            evidence: vec!["evidence".into()],
            hypotheses: vec!["hypothesis".into()],
            unknowns: vec!["unknown".into()],
            follow_up: None,
        })
    }
}
struct BlockingFirstModel {
    calls: AtomicUsize,
    entered: tokio::sync::mpsc::UnboundedSender<()>,
    release_first: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}
#[async_trait]
impl ModelPort for BlockingFirstModel {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            self.entered.send(()).expect("test waits for model entry");
            let release = { self.release_first.lock().await.take() };
            if let Some(release) = release {
                let _ = release.await;
            }
        }
        Ok(ModelAnswer {
            evidence: vec!["evidence".into()],
            hypotheses: vec!["hypothesis".into()],
            unknowns: vec!["unknown".into()],
            follow_up: None,
        })
    }
}
fn content_ref(id: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    }
}
fn state(owner: Uuid, topic: Uuid, used: u32, limit: u32, exhausted: bool) -> AiSessionView {
    AiSessionView {
        state: AiSessionState {
            session_id: Uuid::from_u128(10),
            topic_id: topic,
            owner_id: owner,
            title: content_ref(4),
            purpose: content_ref(5),
            question_limit: limit,
            questions_used: used,
            exhausted,
            resumed: false,
        },
        version: 0,
        authorization_position: 25,
        turns: Vec::<SessionTurn>::new(),
    }
}
fn approval(topic: Uuid) -> DataProcessingApproved {
    DataProcessingApproved {
        provider: "openai".into(),
        model_id: "gpt-6-luna".into(),
        purpose: "demo".into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: Uuid::from_u128(90),
        approved_topic_ids: vec![topic],
    }
}
fn principal(owner: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    }
}

#[tokio::test]
async fn command_retry_is_idempotent_and_digest_mismatch_conflicts_without_recalling_model() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), 50)),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let result = ask_question(
        &commit,
        &reader,
        &Content,
        &model,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        Uuid::from_u128(77),
        "same question".into(),
        "gpt-6-luna",
    )
    .await
    .expect("first ask");
    let retry = ask_question(
        &commit,
        &reader,
        &Content,
        &model,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        Uuid::from_u128(77),
        "same question".into(),
        "gpt-6-luna",
    )
    .await
    .expect("retry");
    assert_eq!(result.session_id, retry.session_id);
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 3);
    let events = commit.events();
    let evidence = events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                output_id,
                used_content,
                authorization_position,
                ..
            }) => Some((output_id, used_content, authorization_position)),
            _ => None,
        })
        .expect("evidence-use event");
    assert_eq!(*evidence.2, 50);
    assert!(evidence
        .1
        .iter()
        .any(|reference| reference.content_id == Uuid::from_u128(4)));
    assert!(evidence
        .1
        .iter()
        .any(|reference| reference.content_id == Uuid::from_u128(5)));
    assert!(evidence.1.len() >= 3);
    let stored_output = commit.content(evidence.0).expect("stored derived answer");
    assert!(stored_output.contains("\"evidence\""));
    assert!(!format!("{:?}", evidence).contains("private title"));
    assert_eq!(
        ask_question(
            &commit,
            &reader,
            &Content,
            &model,
            &ids,
            &clock,
            &principal(owner),
            Uuid::from_u128(10),
            Uuid::from_u128(77),
            "different question".into(),
            "gpt-6-luna"
        )
        .await,
        Err(AiSessionCommandError::Conflict)
    );
}

#[tokio::test]
async fn missing_limit_and_foreign_session_fail_without_model_invocation() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let read = ReadFixture {
        owner,
        topic,
        session: None,
        approval: Some((approval(topic), 50)),
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    assert_eq!(
        open_ai_session(&commit, &read, &ids, &clock, &principal(owner), topic, None).await,
        Err(AiSessionCommandError::Denied)
    );
    assert_eq!(commit.event_count(), 0);
    let read = ReadFixture {
        session: Some(state(owner, topic, 0, 2, false)),
        ..read
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    assert_eq!(
        ask_question(
            &commit,
            &read,
            &Content,
            &model,
            &ids,
            &clock,
            &principal(Uuid::from_u128(31)),
            Uuid::from_u128(10),
            Uuid::from_u128(78),
            "secret".into(),
            "gpt-6-luna"
        )
        .await,
        Err(AiSessionCommandError::NotFound)
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn out_of_scope_and_model_failure_leave_the_batch_uncommitted() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let commit = MemoryCommitPort::default();
    let out_of_scope = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(Uuid::from_u128(21)), 50)),
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    assert_eq!(
        ask_question(
            &commit,
            &out_of_scope,
            &Content,
            &model,
            &ids,
            &clock,
            &principal(owner),
            Uuid::from_u128(10),
            Uuid::from_u128(79),
            "question".into(),
            "gpt-6-luna"
        )
        .await,
        Err(AiSessionCommandError::Denied)
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    let allowed = ReadFixture {
        approval: Some((approval(topic), 50)),
        ..out_of_scope
    };
    let failing = Model {
        calls: AtomicUsize::new(0),
        fail: true,
    };
    assert_eq!(
        ask_question(
            &commit,
            &allowed,
            &Content,
            &failing,
            &ids,
            &clock,
            &principal(owner),
            Uuid::from_u128(10),
            Uuid::from_u128(80),
            "question".into(),
            "gpt-6-luna"
        )
        .await,
        Err(AiSessionCommandError::ModelUnavailable)
    );
    assert_eq!(failing.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn every_processing_policy_mismatch_and_missing_approval_denies_before_provider_or_commit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let baseline = approval(topic);
    let mut wrong_provider = baseline.clone();
    wrong_provider.provider = "other".into();
    let mut wrong_model = baseline.clone();
    wrong_model.model_id = "other-model".into();
    let mut wrong_purpose = baseline.clone();
    wrong_purpose.purpose = "other-purpose".into();
    let mut stores_responses = baseline.clone();
    stores_responses.store_responses = true;
    let mut has_hosted_tools = baseline;
    has_hosted_tools.hosted_tools = vec!["web_search".into()];
    let cases = [
        ("provider", Some((wrong_provider, 50))),
        ("model", Some((wrong_model, 50))),
        ("purpose", Some((wrong_purpose, 50))),
        ("response storage", Some((stores_responses, 50))),
        ("hosted tools", Some((has_hosted_tools, 50))),
        ("missing approval", None),
    ];

    for (index, (dimension, policy)) in cases.into_iter().enumerate() {
        let reader = ReadFixture {
            owner,
            topic,
            session: Some(state(owner, topic, 0, 2, false)),
            approval: policy,
        };
        let commit = MemoryCommitPort::default();
        let model = Model {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let result = ask_question(
            &commit,
            &reader,
            &Content,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
            &principal(owner),
            Uuid::from_u128(10),
            Uuid::from_u128(100 + index as u128),
            "question".into(),
            "gpt-6-luna",
        )
        .await;
        assert_eq!(result, Err(AiSessionCommandError::Denied), "{dimension}");
        assert_eq!(
            model.calls.load(Ordering::SeqCst),
            0,
            "{dimension} rejection must precede provider invocation"
        );
        assert_eq!(
            commit.event_count(),
            0,
            "{dimension} rejection must not commit"
        );
    }
}

#[tokio::test]
async fn failed_provider_attempt_releases_command_guard_for_same_command_retry() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), 50)),
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let owner_principal = principal(owner);
    let failing = Model {
        calls: AtomicUsize::new(0),
        fail: true,
    };
    assert_eq!(
        ask_question(
            &commit,
            &reader,
            &Content,
            &failing,
            &ids,
            &clock,
            &owner_principal,
            Uuid::from_u128(10),
            Uuid::from_u128(88),
            "retryable question".into(),
            "gpt-6-luna"
        )
        .await,
        Err(AiSessionCommandError::ModelUnavailable)
    );
    assert_eq!(failing.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 0);

    let succeeding = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    assert!(ask_question(
        &commit,
        &reader,
        &Content,
        &succeeding,
        &ids,
        &clock,
        &owner_principal,
        Uuid::from_u128(10),
        Uuid::from_u128(88),
        "retryable question".into(),
        "gpt-6-luna"
    )
    .await
    .is_ok());
    assert_eq!(succeeding.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 3);
}

#[tokio::test]
async fn reopening_session_with_changed_deployment_limit_keeps_creation_limit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: None,
        approval: Some((approval(topic), 50)),
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let owner_principal = principal(owner);
    let created = open_ai_session(
        &commit,
        &reader,
        &ids,
        &clock,
        &owner_principal,
        topic,
        Some(10),
    )
    .await
    .expect("create session");
    let mut persisted = state(owner, topic, 0, 10, false);
    persisted.state.session_id = created.session_id;
    let existing_reader = ReadFixture {
        session: Some(persisted),
        ..reader
    };
    let reopened = open_ai_session(
        &commit,
        &existing_reader,
        &ids,
        &clock,
        &owner_principal,
        topic,
        Some(20),
    )
    .await
    .expect("deployment limit does not change session identity");

    assert_eq!(reopened.session_id, created.session_id);
    assert_eq!(reopened.remaining, 10);
    assert!(reopened.answer.is_none());
    assert_eq!(commit.event_count(), 1);
    assert!(matches!(
        &commit.events()[0].event,
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            question_limit: 10,
            ..
        })
    ));
}

#[tokio::test]
async fn spent_budget_prevents_provider_call() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let read = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 2, 2, true)),
        approval: Some((approval(topic), 50)),
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ask_question(
        &MemoryCommitPort::default(),
        &read,
        &Content,
        &model,
        &FakeId::new(100, 200),
        &FakeClock::new(1),
        &principal(owner),
        Uuid::from_u128(10),
        Uuid::from_u128(81),
        "question".into(),
        "gpt-6-luna",
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::BudgetExhausted));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn overlapping_identical_commands_invoke_provider_once_and_commit_once() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = Arc::new(ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), 50)),
    });
    let commit = Arc::new(MemoryCommitPort::default());
    let ids = Arc::new(FakeId::new(100, 200));
    let clock = Arc::new(FakeClock::new(1));
    let owner_principal = Arc::new(principal(owner));
    let (entered, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release, release_rx) = tokio::sync::oneshot::channel();
    let model = Arc::new(BlockingFirstModel {
        calls: AtomicUsize::new(0),
        entered,
        release_first: tokio::sync::Mutex::new(Some(release_rx)),
    });

    let task_commit = Arc::clone(&commit);
    let task_model = Arc::clone(&model);
    let task = tokio::spawn(async move {
        let content = Content;
        tokio::join!(
            ask_question(
                task_commit.as_ref(),
                reader.as_ref(),
                &content,
                task_model.as_ref(),
                ids.as_ref(),
                clock.as_ref(),
                owner_principal.as_ref(),
                Uuid::from_u128(10),
                Uuid::from_u128(89),
                "same question".into(),
                "gpt-6-luna"
            ),
            ask_question(
                task_commit.as_ref(),
                reader.as_ref(),
                &content,
                task_model.as_ref(),
                ids.as_ref(),
                clock.as_ref(),
                owner_principal.as_ref(),
                Uuid::from_u128(10),
                Uuid::from_u128(89),
                "same question".into(),
                "gpt-6-luna"
            )
        )
    });

    entered_rx.recv().await.expect("first provider entry");
    release.send(()).expect("release provider");
    let (first, second) = task.await.expect("concurrent questions");
    assert_eq!(first, second);
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 3);
}

#[tokio::test]
async fn simultaneous_last_slot_requests_commit_exactly_one_debit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 1, false)),
        approval: Some((approval(topic), 50)),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let owner_principal = principal(owner);
    let (first, second) = tokio::join!(
        ask_question(
            &commit,
            &reader,
            &Content,
            &model,
            &ids,
            &clock,
            &owner_principal,
            Uuid::from_u128(10),
            Uuid::from_u128(82),
            "first".into(),
            "gpt-6-luna"
        ),
        ask_question(
            &commit,
            &reader,
            &Content,
            &model,
            &ids,
            &clock,
            &owner_principal,
            Uuid::from_u128(10),
            Uuid::from_u128(83),
            "second".into(),
            "gpt-6-luna"
        ),
    );
    assert_eq!(
        (if first.is_ok() { 1 } else { 0 }) + (if second.is_ok() { 1 } else { 0 }),
        1
    );
    assert_eq!(
        (if first == Err(AiSessionCommandError::Conflict) {
            1
        } else {
            0
        }) + (if second == Err(AiSessionCommandError::Conflict) {
            1
        } else {
            0
        }),
        1
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 2);
    assert_eq!(commit.event_count(), 4);
}
#[tokio::test]
async fn successful_question_limit_raise_retry_returns_original_success() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let initial = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 1, 1, true)),
        approval: Some((approval(topic), 50)),
    };
    let command_id = Uuid::from_u128(86);
    raise_question_limit(
        &commit,
        &initial,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        2,
        command_id,
    )
    .await
    .expect("first raise");
    let after_raise = ReadFixture {
        session: Some(state(owner, topic, 1, 2, true)),
        ..initial
    };
    raise_question_limit(
        &commit,
        &after_raise,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        2,
        command_id,
    )
    .await
    .expect("retry returns original success before validating the new state");
    assert_eq!(commit.event_count(), 1);
}

#[tokio::test]
async fn successful_resume_retry_returns_original_success() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let initial = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 1, 2, true)),
        approval: Some((approval(topic), 50)),
    };
    let command_id = Uuid::from_u128(87);
    resume_ai_session(
        &commit,
        &initial,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        command_id,
    )
    .await
    .expect("first resume");
    let unavailable_after_commit = ReadFixture {
        session: None,
        ..initial
    };
    resume_ai_session(
        &commit,
        &unavailable_after_commit,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        command_id,
    )
    .await
    .expect("retry returns original success without re-reading session state");
    assert_eq!(commit.event_count(), 1);
}
