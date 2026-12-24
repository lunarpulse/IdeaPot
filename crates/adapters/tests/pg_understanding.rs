// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Understanding event persistence, private reads and projection replay regression.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use ideapot_adapters::pg::{
    accounts::PgAccounts, ledger::PgLedgerReader, topic_store::PgTopicStore,
};
use ideapot_application::{
    approve_data_processing, ask_question, handle_membership, handle_open_topic, open_ai_session,
    ports::{
        ai_session::PartialPerspective, AccessReadPort, ClockPort, LedgerReaderPort, ModelError,
        ModelPort, ModelRequest, WorkbenchReadPort,
    },
    services::understanding::{
        handle_understanding, TopicUnderstandingService, UnderstandingReads,
    },
    Actor, ActorKind, ApproveDataProcessing, DomainEvent, MembershipAction, MembershipRequest,
    ModelAnswer, OpenTopicRequest, Principal, Uuid,
};
use ideapot_wire::{KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{str::FromStr, sync::Arc};

struct Ids(std::sync::atomic::AtomicU64);
impl ideapot_application::IdPort for Ids {
    fn next_event_id(&self) -> ideapot_application::EventId {
        Uuid::from_u128(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as u128)
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) + 1000)
    }
}
struct Clock;
impl ClockPort for Clock {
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
struct Model;
#[async_trait::async_trait]
impl ModelPort for Model {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["Persisted answer".into()],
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
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_understanding_roundtrip_rebuild_and_question_head_support_ai_and_membership() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
    let options = PgConnectOptions::from_str(&url).unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let database = format!("ideapot_understanding_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{database}\""
    )))
    .execute(&admin)
    .await
    .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options.database(&database))
        .await
        .unwrap();
    sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
    let accounts = PgAccounts::new(pool.clone());
    let owner = accounts
        .create("owner", "owner-test-password")
        .await
        .unwrap()
        .account_id;
    let member = accounts
        .create("member", "member-test-password")
        .await
        .unwrap()
        .account_id;
    let newcomer = accounts
        .create("newcomer", "newcomer-test-password")
        .await
        .unwrap()
        .account_id;
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
    let ids = Ids(std::sync::atomic::AtomicU64::new(1));
    let clock = Arc::new(Clock);
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &principal,
        OpenTopicRequest {
            command_id: Uuid::new_v4(),
            title: "Understanding".into(),
            purpose: "Compare the pilot scope".into(),
        },
    )
    .await
    .unwrap();
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &principal,
        MembershipRequest {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            member_id: member,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let command = |action| UnderstandingCommandWire {
        command_id: Uuid::new_v4(),
        topic_id: topic.topic_id,
        action,
    };
    let mut question_ids = Vec::new();
    for question in ["Which scope?", "Which constraints?"] {
        let before = store
            .topic_access_snapshot(topic.topic_id)
            .await
            .unwrap()
            .unwrap();
        let posed = handle_understanding(
            store.as_ref(),
            UnderstandingReads {
                reads: store.clone(),
                access: store.clone(),
                sessions: None,
            },
            &ids,
            clock.as_ref(),
            &principal,
            command(UnderstandingActionWire::PoseKeyQuestion {
                question: question.into(),
            }),
        )
        .await
        .unwrap();
        question_ids.push(posed.target_id);
        assert_eq!(
            store
                .topic_access_snapshot(topic.topic_id)
                .await
                .unwrap()
                .unwrap()
                .facts
                .version,
            before.facts.version + 1,
        );
    }
    let topic_version = store
        .topic_access_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap()
        .facts
        .version;
    let held = handle_understanding(
        store.as_ref(),
        UnderstandingReads {
            reads: store.clone(),
            access: store.clone(),
            sessions: None,
        },
        &ids,
        clock.as_ref(),
        &principal,
        command(UnderstandingActionWire::RecordAlignment {
            topic_version,
            answers: vec![KeyQuestionAnswerInputWire {
                question_id: question_ids[0],
                answer: "Private scope answer".into(),
                meaning_unclear: false,
            }],
            reason: "Private held reason".into(),
            personal: None,
        }),
    )
    .await
    .unwrap();
    let aligned_command = command(UnderstandingActionWire::RecordAlignment {
        topic_version,
        answers: question_ids
            .iter()
            .rev()
            .map(|question_id| KeyQuestionAnswerInputWire {
                question_id: *question_id,
                answer: "Private complete answer".into(),
                meaning_unclear: false,
            })
            .collect(),
        reason: "Private aligned reason".into(),
        personal: None,
    });
    let aligned = handle_understanding(
        store.as_ref(),
        UnderstandingReads {
            reads: store.clone(),
            access: store.clone(),
            sessions: None,
        },
        &ids,
        clock.as_ref(),
        &principal,
        aligned_command.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        handle_understanding(
            store.as_ref(),
            UnderstandingReads {
                reads: store.clone(),
                access: store.clone(),
                sessions: None
            },
            &ids,
            clock.as_ref(),
            &principal,
            aligned_command
        )
        .await
        .unwrap(),
        aligned
    );
    let mut stance_ids = Vec::new();
    for (position, audience, reason) in [
        ("Oppose", "TopicMembers", "Shared pilot objection"),
        ("Undecided", "Holder", "Private undecided reason"),
    ] {
        let result = handle_understanding(
            store.as_ref(),
            UnderstandingReads {
                reads: store.clone(),
                access: store.clone(),
                sessions: None,
            },
            &ids,
            clock.as_ref(),
            &principal,
            command(UnderstandingActionWire::RecordStance {
                topic_version,
                position: position.into(),
                reason: reason.into(),
                audience: audience.into(),
            }),
        )
        .await
        .unwrap();
        stance_ids.push(result.target_id);
    }
    let service = TopicUnderstandingService::new(
        store.clone(),
        store.clone(),
        store.clone(),
        clock.clone(),
        None,
    );
    let owner_before = service.read(owner, topic.topic_id).await.unwrap();
    let member_before = service.read(member, topic.topic_id).await.unwrap();
    assert_eq!(owner_before.key_questions.len(), 2);
    assert_eq!(owner_before.my_checks.len(), 2);
    assert_eq!(owner_before.my_checks[0].outcome, "Aligned");
    assert_eq!(owner_before.my_checks[1].outcome, "Held");
    assert_eq!(
        owner_before.my_checks[0]
            .answers
            .iter()
            .map(|answer| answer.question_id)
            .collect::<Vec<_>>(),
        question_ids
    );
    assert_eq!(owner_before.my_stances.len(), 2);
    assert_eq!(owner_before.my_stances[0].position, "Undecided");
    assert!(member_before.my_checks.is_empty());
    assert!(member_before.my_stances.is_empty());
    assert_eq!(member_before.shared_stances.len(), 1);
    assert_eq!(member_before.shared_stances[0].stance_id, stance_ids[0]);
    let member_json = serde_json::to_string(&member_before).unwrap();
    for secret in [
        held.target_id.to_string(),
        aligned.target_id.to_string(),
        stance_ids[1].to_string(),
        "Private scope answer".into(),
        "Private held reason".into(),
        "Private complete answer".into(),
        "Private aligned reason".into(),
        "Private undecided reason".into(),
        "Undecided".into(),
    ] {
        assert!(!member_json.contains(&secret));
    }
    let snapshot = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    let ledger = PgLedgerReader::new(pool.clone());
    for stream_id in [
        topic.topic_id,
        held.target_id,
        aligned.target_id,
        stance_ids[0],
        stance_ids[1],
    ] {
        let events = ledger.load_events(stream_id).await.unwrap();
        let expected = snapshot
            .events
            .iter()
            .filter(|event| event.header.stream_id == stream_id)
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(events, expected);
        for event in events {
            assert_eq!(
                event.header.payload,
                ideapot_application::canonicalize(&event.event)
            );
            let wire = ideapot_adapters::event_wire::recorded_event_to_wire(&event).unwrap();
            let reconstructed = match wire.kind.as_str() {
                "TopicKeyQuestionPosed" => DomainEvent::TopicKeyQuestionPosed(
                    serde_json::from_value::<ideapot_application::TopicKeyQuestionPosed>(
                        wire.payload,
                    )
                    .unwrap(),
                ),
                "AlignmentRecorded" => DomainEvent::AlignmentRecorded(
                    serde_json::from_value::<ideapot_application::AlignmentRecorded>(wire.payload)
                        .unwrap(),
                ),
                "StanceRecorded" => DomainEvent::StanceRecorded(
                    serde_json::from_value::<ideapot_application::StanceRecorded>(wire.payload)
                        .unwrap(),
                ),
                _ => continue,
            };
            assert_eq!(reconstructed, event.event);
        }
    }
    assert_eq!(
        snapshot
            .events
            .iter()
            .filter(|event| matches!(event.event, DomainEvent::TopicKeyQuestionPosed(_)))
            .count(),
        2
    );
    assert_eq!(
        snapshot
            .events
            .iter()
            .filter(|event| matches!(event.event, DomainEvent::AlignmentRecorded(_)))
            .count(),
        2
    );
    assert_eq!(
        snapshot
            .events
            .iter()
            .filter(|event| matches!(event.event, DomainEvent::StanceRecorded(_)))
            .count(),
        2
    );
    // Rebuild only derived state; all answers, reasons and events remain authoritative.
    for table in [
        "topic_workbench_stream_projection",
        "topic_related_projection",
        "topic_member_projection",
        "topic_access_version_projection",
        "topic_list_projection",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}")))
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO projection_state_versions (projection_name, generation, checkpoint) \
         VALUES ('topic_projection', 0, 0) \
         ON CONFLICT (projection_name) DO UPDATE SET checkpoint = 0",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        service.read(owner, topic.topic_id).await.unwrap(),
        owner_before
    );
    assert_eq!(
        service.read(member, topic.topic_id).await.unwrap(),
        member_before
    );
    assert_eq!(
        store
            .workbench_snapshot(topic.topic_id)
            .await
            .unwrap()
            .unwrap()
            .events,
        snapshot.events
    );
    let projected_version: i64 = sqlx::query_scalar(
        "SELECT stream_version FROM topic_access_version_projection WHERE topic_id = $1",
    )
    .bind(topic.topic_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(u64::try_from(projected_version).unwrap(), topic_version);
    approve_data_processing(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &principal,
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
        Uuid::new_v4(),
    )
    .await
    .unwrap();
    let session = open_ai_session(
        store.as_ref(),
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &principal,
        topic.topic_id,
        Some(2),
    )
    .await
    .unwrap();
    let answer = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: store.as_ref(),
            workbench: store.as_ref(),
            content: store.as_ref(),
            model: &Model,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session.session_id,
            command_id: Uuid::new_v4(),
            question: "What is the scope?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12_000),
        },
    )
    .await
    .unwrap();
    assert!(answer.answer.is_some());
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &principal,
        MembershipRequest {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            member_id: newcomer,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        store
            .topic_access_snapshot(topic.topic_id)
            .await
            .unwrap()
            .unwrap()
            .facts
            .version,
        topic_version + 1
    );
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
