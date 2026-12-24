// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! PostgreSQL persistence coverage for private AI sessions.
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use async_trait::async_trait;
use ideapot_adapters::pg::{accounts::PgAccounts, topic_store::PgTopicStore};
use ideapot_application::{
    approve_data_processing, ask_question, handle_open_topic, open_ai_session,
    ports::{
        ai_session::PartialPerspective, AiSessionReadPort, ClockPort, ModelError, ModelPort,
        ModelRequest,
    },
    raise_question_limit, resume_ai_session, ApproveDataProcessing, ModelAnswer, OpenTopicRequest,
    Principal, Uuid,
};
use ideapot_kernel::hashchain::{Actor, ActorKind};
use std::{
    str::FromStr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

struct TestIds(std::sync::atomic::AtomicU64);
impl ideapot_application::IdPort for TestIds {
    fn next_event_id(&self) -> ideapot_application::EventId {
        Uuid::from_u128(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as u128)
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as u128 + 100)
    }
}
struct TestClock;
impl ClockPort for TestClock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_000
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _: i64, _: i64) -> bool {
        false
    }
}
struct AnswerModel;
#[async_trait]
impl ModelPort for AnswerModel {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["Evidence".into()],
            hypotheses: vec![],
            unknowns: vec![],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            stale: Vec::new(),
            follow_up: None,
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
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
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            self.entered
                .send(())
                .expect("test waits for provider entry");
            let release = { self.release_first.lock().await.take() };
            if let Some(release) = release {
                let _ = release.await;
            }
        }
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["Evidence".into()],
            hypotheses: vec![],
            unknowns: vec![],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            stale: Vec::new(),
            follow_up: None,
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_ai_session_cross_instance_deduplicates_and_persists_owner_scope_budget_atomically() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL or Docker is required");
    let options = PgConnectOptions::from_str(&url).expect("valid DATABASE_URL");
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .expect("PostgreSQL admin connection");
    let database = format!("ideapot_ai_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{database}\""
    )))
    .execute(&admin)
    .await
    .expect("create throwaway database");
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options.database(&database))
        .await
        .expect("throwaway database pool");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations failed");

    let store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
    let ids = Arc::new(TestIds(std::sync::atomic::AtomicU64::new(1)));
    let clock = Arc::new(TestClock);
    let account = PgAccounts::new(pool.clone())
        .create("ai-session-owner", "ai-session-password")
        .await
        .expect("create owner account");
    let owner = account.account_id;
    let other = PgAccounts::new(pool.clone())
        .create("ai-session-observer", "ai-session-observer-password")
        .await
        .expect("create observer account")
        .account_id;
    let principal = Arc::new(Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    });
    let topic = handle_open_topic(
        store.as_ref(),
        ids.as_ref(),
        clock.as_ref(),
        principal.as_ref(),
        OpenTopicRequest {
            command_id: Uuid::from_u128(50),
            title: "private title".into(),
            purpose: "private purpose".into(),
        },
    )
    .await
    .expect("open topic");
    let access = ideapot_application::AccessService::new(store.clone());
    assert!(
        !access
            .topic_access(other, topic.topic_id)
            .await
            .unwrap()
            .expect("topic facts")
            .allowed
    );
    assert!(access
        .topic_access(owner, Uuid::from_u128(999))
        .await
        .unwrap()
        .is_none());
    approve_data_processing(
        store.as_ref(),
        ids.as_ref(),
        clock.as_ref(),
        principal.as_ref(),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: owner,
            criteria: Default::default(),
            approved_topic_ids: vec![topic.topic_id],
        },
        Uuid::from_u128(51),
    )
    .await
    .expect("approve processing");
    let opened = open_ai_session(
        store.as_ref(),
        store.as_ref(),
        ids.as_ref(),
        clock.as_ref(),
        principal.as_ref(),
        topic.topic_id,
        Some(1),
    )
    .await
    .expect("open AI session");
    assert!(
        !access
            .session_access(other, topic.topic_id, owner)
            .await
            .unwrap()
            .expect("session access facts")
            .allowed
    );
    let view = store
        .session_content(opened.session_id)
        .await
        .unwrap()
        .expect("session content");
    assert_eq!(view.state.question_limit, 1);
    let before = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM events WHERE stream_id = $1")
        .bind(opened.session_id.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
    let authorization_head: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
            .fetch_one(&pool)
            .await
            .unwrap();
    let second_store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
    let (entered, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release, release_rx) = tokio::sync::oneshot::channel();
    let model = Arc::new(BlockingFirstModel {
        calls: AtomicUsize::new(0),
        entered,
        release_first: tokio::sync::Mutex::new(Some(release_rx)),
    });
    let first_store = Arc::clone(&store);
    let concurrent_store = Arc::clone(&second_store);
    let ids_for_questions = Arc::clone(&ids);
    let clock_for_questions = Arc::clone(&clock);
    let principal_for_questions = Arc::clone(&principal);
    let model_for_questions = Arc::clone(&model);
    let session_id = opened.session_id;
    let task = tokio::spawn(async move {
        let first_ports = ideapot_application::AiSessionModelPorts {
            commit: first_store.as_ref(),
            reader: first_store.as_ref(),
            workbench: first_store.as_ref(),
            content: first_store.as_ref(),
            model: model_for_questions.as_ref(),
            ids: ids_for_questions.as_ref(),
            clock: clock_for_questions.as_ref(),
        };
        let concurrent_ports = ideapot_application::AiSessionModelPorts {
            commit: concurrent_store.as_ref(),
            reader: concurrent_store.as_ref(),
            workbench: concurrent_store.as_ref(),
            content: concurrent_store.as_ref(),
            model: model_for_questions.as_ref(),
            ids: ids_for_questions.as_ref(),
            clock: clock_for_questions.as_ref(),
        };
        tokio::join!(
            ask_question(
                &first_ports,
                principal_for_questions.as_ref(),
                ideapot_application::AskQuestionRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id,
                    command_id: Uuid::from_u128(52),
                    question: "private question".into(),
                    objection_id: None,
                    facilitation_mode: None,
                    model_id: "gpt-6-luna",
                    input_budget: Some(12_000),
                },
            ),
            ask_question(
                &concurrent_ports,
                principal_for_questions.as_ref(),
                ideapot_application::AskQuestionRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id,
                    command_id: Uuid::from_u128(52),
                    question: "private question".into(),
                    objection_id: None,
                    facilitation_mode: None,
                    model_id: "gpt-6-luna",
                    input_budget: Some(12_000),
                },
            )
        )
    });
    entered_rx.recv().await.expect("provider call entered");
    let admitted = store.session_content(session_id).await.unwrap().unwrap();
    assert_eq!(admitted.state.questions_used, 1);
    assert!(admitted.state.exhausted);
    assert!(
        admitted.turns.is_empty(),
        "no output while the model is held"
    );
    assert_eq!(admitted.version, before as u64 + 2);
    assert_eq!(
        admitted.authorization_position.0,
        authorization_head as u64 + 2
    );
    release.send(()).expect("release provider call");
    let answers = task.await;
    let (answer, retried) = answers.expect("concurrent questions");
    let answer = answer.expect("first question");
    assert_eq!(retried.expect("duplicate question"), answer);
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    drop(second_store);
    let evidence_position: i64 = sqlx::query_scalar(
        "SELECT (metadata->'event'->'EvidenceUsed'->>'authorization_position')::BIGINT \
         FROM events WHERE stream_id = $1 AND event_type = 'AiSession' \
           AND (metadata->'event' ? 'EvidenceUsed')",
    )
    .bind(opened.session_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(evidence_position, authorization_head);
    assert_eq!(answer.remaining, 0);
    assert!(
        !access
            .session_access(other, topic.topic_id, owner)
            .await
            .unwrap()
            .expect("session access facts")
            .allowed
    );
    let exhausted_view = store
        .session_content(opened.session_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(exhausted_view.state.questions_used, 1);
    assert_eq!(exhausted_view.turns.len(), 1);
    let after = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM events WHERE stream_id = $1")
        .bind(opened.session_id.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        after - before,
        5,
        "admission and exhaustion precede the answer, evidence, and call link"
    );
    let private_body: String =
        sqlx::query_scalar("SELECT body FROM topic_content WHERE content_id = $1")
            .bind(exhausted_view.turns[0].question_ref.content_id.to_string())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(private_body, "private question");
    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: store.as_ref(),
            reader: store.as_ref(),
            ids: ids.as_ref(),
            clock: clock.as_ref(),
        },
        principal.as_ref(),
        ideapot_application::RaiseQuestionLimitRequest {
            session_id: opened.session_id,
            new_limit: 2,
            command_id: Uuid::from_u128(53),
        },
    )
    .await
    .expect("raise question limit");
    resume_ai_session(
        store.as_ref(),
        store.as_ref(),
        ids.as_ref(),
        clock.as_ref(),
        principal.as_ref(),
        opened.session_id,
        Uuid::from_u128(54),
    )
    .await
    .expect("owner explicitly resumes session");
    let resumed_answer = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: store.as_ref(),
            workbench: store.as_ref(),
            content: store.as_ref(),
            model: &AnswerModel,
            ids: ids.as_ref(),
            clock: clock.as_ref(),
        },
        principal.as_ref(),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: opened.session_id,
            command_id: Uuid::from_u128(55),
            question: "second private question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12_000),
        },
    )
    .await
    .expect("ask after raised limit and resume");
    assert_eq!(resumed_answer.remaining, 0);
    assert_eq!(
        store
            .session_content(opened.session_id)
            .await
            .unwrap()
            .unwrap()
            .state
            .questions_used,
        2
    );
    let other_principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: other.to_string(),
        },
    };
    approve_data_processing(
        store.as_ref(),
        ids.as_ref(),
        clock.as_ref(),
        &other_principal,
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: other,
            criteria: Default::default(),
            approved_topic_ids: vec![topic.topic_id],
        },
        Uuid::from_u128(51),
    )
    .await
    .expect("same command UUID under another principal is a distinct approval");
    let approval_counts: (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(DISTINCT stream_id) FROM events \
         WHERE event_type = 'DataProcessingApprovalSet'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(approval_counts, (2, 2));
    // Both approvals name the same key: the second replaced the first.
    let key_version: i64 =
        sqlx::query_scalar("SELECT version FROM data_processing_key_approval WHERE topic_id = $1")
            .bind(topic.topic_id.to_string())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(key_version, 2);
    drop(store);
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await
        .expect("drop throwaway database");
    admin.close().await;
}
