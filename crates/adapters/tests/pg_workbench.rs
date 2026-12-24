// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Workbench persistence, replay and privacy regression coverage.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use ideapot_adapters::pg::ledger::{
    make_pg_ledger, PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS,
};
use ideapot_adapters::pg::{accounts::PgAccounts, topic_store::PgTopicStore};
use ideapot_application::ports::{LedgerReaderPort, LedgerWriterPort};
use ideapot_application::{
    approve_data_processing, ask_question, canonicalize, handle_membership, handle_open_topic,
    open_ai_session,
    ports::{
        ai_session::{MissingPerspective, PartialPerspective, PerspectiveKind, PerspectiveTarget},
        AccessReadPort, AiSessionReadPort, ClockPort, ModelError, ModelPort, ModelRequest,
        NotificationPolicyReadPort, PortError, TopicAccessSnapshot, TopicListPort,
        WorkbenchReadPort,
    },
    services::workbench::{handle_workbench, TopicWorkbenchService, WorkbenchError},
    Actor, ActorKind, ApproveDataProcessing, DomainEvent, EventHeader, MembershipAction,
    MembershipRequest, ModelAnswer, OpenTopicRequest, Principal, RecordedDomainEvent,
    TopicMemberAdmitted, Uuid,
};
use ideapot_kernel::{canonical::Hash, hashchain::event_hash};
use ideapot_wire::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Row};
use std::{str::FromStr, sync::Arc, time::Duration};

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
struct Model {
    partial: bool,
}
#[async_trait::async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        assert!(request.data.contains("Revised purpose"));
        if self.partial {
            for count in ["미해결 이견 1개", "조건 2개", "불확실성 1개"] {
                assert!(request.instructions.contains(count));
            }
            for omitted in [
                "Keep exact provenance",
                "Visible assumption",
                "Unresolved pilot uncertainty",
            ] {
                assert!(!request.data.contains(omitted));
                assert!(!request.instructions.contains(omitted));
            }
        } else {
            assert!(request.data.contains("Keep exact provenance"));
            assert!(request.data.contains("Visible assumption"));
            assert!(!request.instructions.contains("일부 관점이 빠짐"));
            assert!(!request.data.contains("일부 관점이 빠짐"));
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
struct ReceiptOnlyModel;
#[async_trait::async_trait]
impl ModelPort for ReceiptOnlyModel {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        panic!("persisted question receipt must not call the provider");
    }
}

#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_workbench_rebuild_preserves_privacy_and_revised_purpose_supports_ai_and_membership() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
    let options = PgConnectOptions::from_str(&url).unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let database = format!("ideapot_workbench_{}", Uuid::new_v4().simple());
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
            title: "Workbench".into(),
            purpose: "Initial purpose".into(),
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
    let command = |action| WorkbenchCommandWire {
        command_id: Uuid::new_v4(),
        topic_id: topic.topic_id,
        action,
    };
    let revision = command(WorkbenchActionWire::RevisePurpose {
        purpose_version: 1,
        purpose: "Revised purpose".into(),
        reason: "New scope".into(),
    });
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        revision.clone(),
    )
    .await
    .unwrap();
    let head = store
        .topic_access_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap()
        .facts
        .version;
    let retried = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        revision,
    )
    .await
    .unwrap();
    assert_eq!(retried.target_id, topic.topic_id);
    assert_eq!(
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                access: store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: &ids,
                clock: clock.as_ref(),
            },
            &principal,
            command(WorkbenchActionWire::RevisePurpose {
                purpose_version: 1,
                purpose: "Stale replacement".into(),
                reason: "Must compare first".into(),
            }),
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        store
            .topic_access_snapshot(topic.topic_id)
            .await
            .unwrap()
            .unwrap()
            .facts
            .version,
        head
    );
    assert_eq!(
        store
            .topic_content(topic.topic_id)
            .await
            .unwrap()
            .unwrap()
            .purpose_text,
        "Revised purpose"
    );
    let invariant = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::ProposeInvariant {
            statement: "Keep provenance".into(),
            source: "Team".into(),
            applicability: "Every claim".into(),
        }),
    )
    .await
    .unwrap();
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::ReviseInvariant {
            invariant_id: invariant.target_id,
            version: 1,
            statement: "Keep exact provenance".into(),
            source: "Team".into(),
            applicability: "Every claim".into(),
            reason: "Clarify".into(),
        }),
    )
    .await
    .unwrap();
    let material = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::RegisterMaterial {
            filename: "private.md".into(),
            title: "Secret title".into(),
            body: "Secret body".into(),
            audience: "Only me".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        }),
    )
    .await
    .unwrap();
    let assumption = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::RecordClaim {
            body: "Visible assumption".into(),
            form: "Claim".into(),
            state: "Conditional assumption".into(),
            evidence: vec![MaterialCitationWire {
                material_id: material.target_id,
                version: 1,
            }],
            condition: Some("Check source".into()),
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        }),
    )
    .await
    .unwrap();
    let shared = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::RegisterMaterial {
            filename: "shared.md".into(),
            title: "Shared evidence".into(),
            body: "Public body".into(),
            audience: "Topic members".into(),
            original_location: Some("Archive".into()),
            source_revision: Some("rev-a".into()),
            authored_at_micros: Some(100),
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        }),
    )
    .await
    .unwrap();
    let judgment = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::RecordClaim {
            body: "Judgment".into(),
            form: "Insight".into(),
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            scope: Some("Pilot".into()),
            review_result: None,
            interprets: Vec::new(),
        }),
    )
    .await
    .unwrap();
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::ReviewClaim {
            claim_id: judgment.target_id,
            version: 1,
            condition: Some("Check pilot scope".into()),
            state: "Verified fact".into(),
            evidence: vec![MaterialCitationWire {
                material_id: shared.target_id,
                version: 1,
            }],
            result: "Checked source".into(),
            interprets: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                access: store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: &ids,
                clock: clock.as_ref(),
            },
            &principal,
            command(WorkbenchActionWire::ReviewClaim {
                claim_id: judgment.target_id,
                version: 1,
                condition: None,
                state: "Uncertainty".into(),
                evidence: vec![],
                result: "Stale review".into(),
                interprets: None,
            }),
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    for kind in ["Depends on", "Disputes"] {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                access: store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: &ids,
                clock: clock.as_ref(),
            },
            &principal,
            command(WorkbenchActionWire::RelateClaim {
                claim_id: judgment.target_id,
                related_claim_id: assumption.target_id,
                kind: kind.into(),
            }),
        )
        .await
        .unwrap();
    }
    let service =
        TopicWorkbenchService::new(store.clone(), store.clone(), store.clone(), clock.clone());
    let before = service.read(member, topic.topic_id).await.unwrap();
    assert_eq!(before.materials.len(), 1);
    assert_eq!(before.materials[0].material_id, shared.target_id);
    assert_eq!(
        before
            .claims
            .iter()
            .find(|claim| claim.claim_id == assumption.target_id)
            .unwrap()
            .inaccessible_evidence_count,
        1
    );
    assert_eq!(before.relations.len(), 2);
    let judgment_view = before
        .claims
        .iter()
        .find(|claim| claim.claim_id == judgment.target_id)
        .unwrap();
    assert_eq!(judgment_view.version, 2);
    assert_eq!(
        judgment_view.condition.as_deref(),
        Some("Check pilot scope")
    );
    assert_eq!(
        judgment_view.review_history[1].condition.as_deref(),
        Some("Check pilot scope")
    );
    assert_eq!(before.invariants[0].version, 2);
    let json = serde_json::to_string(&before).unwrap();
    for secret in [
        "Secret title".to_owned(),
        "Secret body".to_owned(),
        material.target_id.to_string(),
    ] {
        assert!(!json.contains(&secret));
    }
    assert!(service
        .material(member, topic.topic_id, material.target_id, None)
        .await
        .is_err());
    assert!(service.read(newcomer, topic.topic_id).await.is_err());
    let snapshot = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.handles.get(&owner).unwrap(), "owner");
    // Empty every topic-derived projection, retaining the authoritative ledger/content.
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
    assert_eq!(service.read(member, topic.topic_id).await.unwrap(), before);
    assert_eq!(
        store
            .workbench_snapshot(topic.topic_id)
            .await
            .unwrap()
            .unwrap()
            .events,
        snapshot.events
    );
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
    let complete = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: store.as_ref(),
            workbench: store.as_ref(),
            content: store.as_ref(),
            model: &Model { partial: false },
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session.session_id,
            command_id: Uuid::new_v4(),
            question: "What is the purpose?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12_000),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        complete.answer.as_ref().unwrap().partial_perspective,
        PartialPerspective {
            input_budget: Some(12_000),
            missing: vec![],
        }
    );
    let uncertainty = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        command(WorkbenchActionWire::RecordClaim {
            body: "Unresolved pilot uncertainty".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        }),
    )
    .await
    .unwrap();
    let question_id = Uuid::new_v4();
    let partial = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: store.as_ref(),
            workbench: store.as_ref(),
            content: store.as_ref(),
            model: &Model { partial: true },
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session.session_id,
            command_id: question_id,
            question: "Which perspectives are missing?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(1),
        },
    )
    .await
    .unwrap();
    let expected = PartialPerspective {
        input_budget: Some(1),
        missing: vec![
            MissingPerspective {
                kind: PerspectiveKind::Condition,
                target: PerspectiveTarget::Invariant {
                    id: invariant.target_id,
                },
            },
            MissingPerspective {
                kind: PerspectiveKind::Condition,
                target: PerspectiveTarget::Claim {
                    id: assumption.target_id,
                },
            },
            MissingPerspective {
                kind: PerspectiveKind::UnresolvedDissent,
                target: PerspectiveTarget::Disputes {
                    from: judgment.target_id,
                    to: assumption.target_id,
                },
            },
            MissingPerspective {
                kind: PerspectiveKind::Uncertainty,
                target: PerspectiveTarget::Claim {
                    id: uncertainty.target_id,
                },
            },
        ],
    };
    let answer = partial.answer.as_ref().unwrap();
    assert_eq!(answer.partial_perspective, expected);
    assert_eq!(answer.inaccessible_evidence_count, 0);
    // Reconstruct the adapter to prove metadata comes from persisted answer JSON.
    let reconnected = PgTopicStore::new(pool.clone(), [7; 32]);
    let persisted = reconnected
        .session_content(session.session_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(persisted.turns.len(), 2);
    let stored: ModelAnswer = serde_json::from_str(&persisted.turns[1].answer).unwrap();
    assert_eq!(stored, *answer);
    let retried = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &reconnected,
            reader: &reconnected,
            workbench: &reconnected,
            content: &reconnected,
            model: &ReceiptOnlyModel,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session.session_id,
            command_id: question_id,
            question: "Which perspectives are missing?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(1),
        },
    )
    .await
    .unwrap();
    assert_eq!(retried, partial);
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
    let actual: i64 =
        sqlx::query_scalar("SELECT MAX(stream_version) FROM events WHERE stream_id = $1")
            .bind(topic.topic_id.to_string())
            .fetch_one(&pool)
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
        u64::try_from(actual).unwrap()
    );
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

/// Story 2.7 verify clause: a projection rebuild refuses tampered ledger rows
/// loudly. A corrupted payload byte, a swapped metadata copy, and a corrupted
/// stored `event_hash` each fail the read (no silent skip, no partial fold);
/// after restoring the row the rebuild is byte-identical to the baseline.
#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_workbench_rebuild_rejects_tampered_ledger_rows() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
    let options = PgConnectOptions::from_str(&url).unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let database = format!("ideapot_tamper_{}", Uuid::new_v4().simple());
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
            title: "Workbench".into(),
            purpose: "Initial purpose".into(),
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
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        WorkbenchCommandWire {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            action: WorkbenchActionWire::RevisePurpose {
                purpose_version: 1,
                purpose: "Revised purpose".into(),
                reason: "New scope".into(),
            },
        },
    )
    .await
    .unwrap();
    let baseline = store
        .topic_access_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(baseline.facts.version, 3);
    // Drop every topic-derived projection and rewind the unified checkpoint.
    let projection_tables = [
        "topic_workbench_stream_projection",
        "topic_related_projection",
        "topic_member_projection",
        "topic_access_version_projection",
        "topic_list_projection",
    ];
    for table in projection_tables {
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

    // The row under attack: the TopicPurposeRevised event of the topic stream.
    let revision_row = sqlx::query(
        "SELECT sequence_number, encode(payload, 'hex') AS payload_hex, \
                metadata::text AS metadata_text, encode(event_hash, 'hex') AS hash_hex \
         FROM events WHERE stream_id = $1 AND event_type = 'TopicPurposeRevised' \
         ORDER BY stream_version LIMIT 1",
    )
    .bind(topic.topic_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    let sequence: i64 = revision_row.get("sequence_number");
    let payload_hex: String = revision_row.get("payload_hex");
    let metadata_text: String = revision_row.get("metadata_text");
    let hash_hex: String = revision_row.get("hash_hex");
    let flip_last_byte = |hex: &str| -> String {
        let mut out = hex.to_string();
        let tail = &hex[hex.len() - 2..];
        let byte = u8::from_str_radix(tail, 16).expect("hex payload");
        let flipped = format!("{:02x}", byte ^ 0x01);
        out.replace_range(hex.len() - 2.., &flipped);
        out
    };
    async fn run_rebuild(
        store: &PgTopicStore,
        topic_id: Uuid,
    ) -> Result<TopicAccessSnapshot, PortError> {
        store
            .topic_access_snapshot(topic_id)
            .await
            .map(|option| option.expect("topic survives an honest rebuild"))
    }
    let expect_integrity_failure = |error: PortError, marker: &str| {
        let PortError::Unavailable(message) = &error else {
            panic!("tampered row must fail loudly, got {error:?}");
        };
        assert!(
            message.contains(marker),
            "unexpected rebuild rejection: {message}"
        );
    };
    // Failure-time atomicity (patch finding 2): at each rejection the five
    // projection tables must still be empty and the unified version must
    // still sit at the pre-rebuild (0, 0) snapshot — checked BEFORE the row
    // is repaired, so a masking idempotent refold cannot hide residue.
    async fn assert_projection_state_locked(pool: &sqlx::PgPool, tables: [&str; 5]) {
        for table in tables {
            let count: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                    .fetch_one(pool)
                    .await
                    .unwrap();
            assert_eq!(
                count, 0,
                "{table} must stay empty while a rebuild is rejected"
            );
        }
        let (generation, checkpoint): (i64, i64) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT generation::bigint, checkpoint FROM projection_state_versions \
             WHERE projection_name = 'topic_projection'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            (generation, checkpoint),
            (0, 0),
            "a rejected rebuild must not advance the projection version"
        );
    }

    // 1. Corrupt one payload byte: the metadata copy no longer matches the
    //    hash-bound canonical payload.
    sqlx::query("UPDATE events SET payload = decode($1, 'hex') WHERE sequence_number = $2")
        .bind(flip_last_byte(&payload_hex))
        .bind(sequence)
        .execute(&pool)
        .await
        .unwrap();
    let error = run_rebuild(&store, topic.topic_id)
        .await
        .expect_err("payload tamper must be rejected");
    expect_integrity_failure(error, "event payload integrity");
    assert_projection_state_locked(&pool, projection_tables).await;
    sqlx::query("UPDATE events SET payload = decode($1, 'hex') WHERE sequence_number = $2")
        .bind(&payload_hex)
        .bind(sequence)
        .execute(&pool)
        .await
        .unwrap();

    // 2. Swap the metadata copy: it must still deserialize, then diverge from
    //    the stored canonical payload.
    sqlx::query(
        "UPDATE events SET metadata = jsonb_set(metadata::jsonb, '{event,reason,version}', '999') \
         WHERE sequence_number = $1",
    )
    .bind(sequence)
    .execute(&pool)
    .await
    .unwrap();
    let error = run_rebuild(&store, topic.topic_id)
        .await
        .expect_err("metadata swap must be rejected");
    expect_integrity_failure(error, "event payload integrity");
    assert_projection_state_locked(&pool, projection_tables).await;
    sqlx::query("UPDATE events SET metadata = $1::jsonb WHERE sequence_number = $2")
        .bind(&metadata_text)
        .bind(sequence)
        .execute(&pool)
        .await
        .unwrap();

    // 3. Corrupt the stored hash chain: the row's event_hash no longer equals
    //    hash(prev_hash, header).
    sqlx::query("UPDATE events SET event_hash = decode($1, 'hex') WHERE sequence_number = $2")
        .bind(flip_last_byte(&hash_hex))
        .bind(sequence)
        .execute(&pool)
        .await
        .unwrap();
    let error = run_rebuild(&store, topic.topic_id)
        .await
        .expect_err("hash tamper must be rejected");
    expect_integrity_failure(error, "event hash chain integrity");
    assert_projection_state_locked(&pool, projection_tables).await;
    sqlx::query("UPDATE events SET event_hash = decode($1, 'hex') WHERE sequence_number = $2")
        .bind(&hash_hex)
        .bind(sequence)
        .execute(&pool)
        .await
        .unwrap();

    // 4. Self-consistent genesis rewrite (patch finding 1): the topic
    //    stream's FIRST event gets a nonzero prev_hash with a matching
    //    recomputed event_hash. Every per-row hash still verifies, so only
    //    the window anchor against genesis_prev_hash() rejects it.
    let (_, reader) = make_pg_ledger(pool.clone());
    let topic_events = reader.load_events(topic.topic_id).await.unwrap();
    let genesis_header = topic_events[0].header.clone();
    let forged_prev = Hash::from_bytes([0xAA; 32]);
    let forged_hash = event_hash(&forged_prev, &genesis_header);
    sqlx::query(
        "UPDATE events SET prev_hash = $1, event_hash = $2 \
         WHERE stream_id = $3 AND stream_version = 1",
    )
    .bind(forged_prev.as_bytes().as_slice())
    .bind(forged_hash.as_bytes().as_slice())
    .bind(topic.topic_id.to_string())
    .execute(&pool)
    .await
    .unwrap();
    let error = run_rebuild(&store, topic.topic_id)
        .await
        .expect_err("self-consistent genesis rewrite must be rejected");
    expect_integrity_failure(error, "prev_hash does not link");
    assert_projection_state_locked(&pool, projection_tables).await;
    sqlx::query(
        "UPDATE events SET prev_hash = $1, event_hash = $2 \
         WHERE stream_id = $3 AND stream_version = 1",
    )
    .bind([0u8; 32].as_slice())
    .bind(
        event_hash(&Hash::from_bytes([0; 32]), &genesis_header)
            .as_bytes()
            .as_slice(),
    )
    .bind(topic.topic_id.to_string())
    .execute(&pool)
    .await
    .unwrap();

    // Recovery: the honest ledger rebuilds the identical access facts and the
    // revised purpose survives (the failed folds left no partial state).
    assert_eq!(
        run_rebuild(&store, topic.topic_id).await.unwrap(),
        baseline,
        "rebuild after rejection must be byte-identical"
    );
    assert_eq!(
        store
            .topic_content(topic.topic_id)
            .await
            .unwrap()
            .unwrap()
            .purpose_text,
        "Revised purpose"
    );

    // 5. Mid-stream checkpoint boundary (patch finding 1): append one more
    //    revision after the checkpoint has advanced, then rewrite its
    //    terminal row self-consistently. Its predecessor lies BEFORE the
    //    replay window, so only the stored-predecessor anchor rejects it.
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &principal,
        WorkbenchCommandWire {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            action: WorkbenchActionWire::RevisePurpose {
                purpose_version: 2,
                purpose: "Second revision".into(),
                reason: "Boundary probe".into(),
            },
        },
    )
    .await
    .unwrap();
    // Make the boundary deterministic regardless of whether the handler's
    // own reads already folded: rewind the unified checkpoint to just
    // before the terminal row so the replay window is exactly that row.
    let terminal_sequence: i64 =
        sqlx::query_scalar("SELECT MAX(sequence_number) FROM events WHERE stream_id = $1")
            .bind(topic.topic_id.to_string())
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query(
        "UPDATE projection_state_versions SET checkpoint = $1 \
         WHERE projection_name = 'topic_projection'",
    )
    .bind(terminal_sequence - 1)
    .execute(&pool)
    .await
    .unwrap();
    // Snapshot the folded state and version at the failure boundary.
    let locked_counts: Vec<i64> = {
        let mut counts = Vec::new();
        for table in projection_tables {
            let count: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            counts.push(count);
        }
        counts
    };
    let locked_version: (i64, i64) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT generation::bigint, checkpoint FROM projection_state_versions \
         WHERE projection_name = 'topic_projection'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let terminal_events = reader.load_events(topic.topic_id).await.unwrap();
    let terminal = terminal_events.last().unwrap();
    assert_eq!(terminal.header.stream_id, topic.topic_id);
    let terminal_prev = Hash::from_bytes([0xBB; 32]);
    let terminal_hash = event_hash(&terminal_prev, &terminal.header);
    let terminal_version: i64 =
        sqlx::query_scalar("SELECT MAX(stream_version) FROM events WHERE stream_id = $1")
            .bind(topic.topic_id.to_string())
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query(
        "UPDATE events SET prev_hash = $1, event_hash = $2 \
         WHERE stream_id = $3 AND stream_version = $4",
    )
    .bind(terminal_prev.as_bytes().as_slice())
    .bind(terminal_hash.as_bytes().as_slice())
    .bind(topic.topic_id.to_string())
    .bind(terminal_version)
    .execute(&pool)
    .await
    .unwrap();
    let error = run_rebuild(&store, topic.topic_id)
        .await
        .expect_err("self-consistent terminal rewrite must be rejected");
    expect_integrity_failure(error, "prev_hash does not link");
    {
        let mut counts = Vec::new();
        for table in projection_tables {
            let count: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            counts.push(count);
        }
        assert_eq!(
            counts, locked_counts,
            "a rejected boundary rebuild must not partially fold"
        );
    }
    let version_after: (i64, i64) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT generation::bigint, checkpoint FROM projection_state_versions \
         WHERE projection_name = 'topic_projection'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        version_after, locked_version,
        "a rejected boundary rebuild must not advance the version"
    );
    // Restore and confirm the boundary row folds cleanly afterwards.
    let predecessor_hash: Vec<u8> = sqlx::query_scalar(
        "SELECT event_hash FROM events WHERE stream_id = $1 AND stream_version = $2",
    )
    .bind(topic.topic_id.to_string())
    .bind(terminal_version - 1)
    .fetch_one(&pool)
    .await
    .unwrap();
    let restored_prev =
        Hash::from_bytes(<[u8; 32]>::try_from(predecessor_hash.as_slice()).unwrap());
    sqlx::query(
        "UPDATE events SET prev_hash = $1, event_hash = $2 \
         WHERE stream_id = $3 AND stream_version = $4",
    )
    .bind(restored_prev.as_bytes().as_slice())
    .bind(
        event_hash(&restored_prev, &terminal.header)
            .as_bytes()
            .as_slice(),
    )
    .bind(topic.topic_id.to_string())
    .bind(terminal_version)
    .execute(&pool)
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
        u64::try_from(terminal_version).unwrap(),
        "restored terminal row folds after the boundary rejection"
    );
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

// ── Projection read barrier (13.14 K1) ───────────────────────────────────────

/// How long a read that must finish may take; generous, never a fixed wait.
const FINISHES: Duration = Duration::from_secs(5);
/// How long a read that must stay blocked is watched.
const STAYS_BLOCKED: Duration = Duration::from_millis(200);
const SHARED_BARRIER: &str = "SELECT pg_advisory_xact_lock_shared($1, $2)";
const EXCLUSIVE_BARRIER: &str = "SELECT pg_advisory_xact_lock($1, $2)";

/// A fresh database with an owner, two other accounts and one topic the owner
/// opened, whose topic projection a first read has caught up to the ledger.
struct BarrierFixture {
    admin: PgPool,
    database: String,
    options: PgConnectOptions,
    pool: PgPool,
    /// The test's own connections: barrier holders and `pg_locks` probes.
    side: PgPool,
    store: Arc<PgTopicStore>,
    owner: Uuid,
    others: [Uuid; 2],
    topic: Uuid,
}

impl BarrierFixture {
    async fn new() -> Self {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
        let options = PgConnectOptions::from_str(&url).unwrap();
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .unwrap();
        let database = format!("ideapot_barrier_{}", Uuid::new_v4().simple());
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE \"{database}\""
        )))
        .execute(&admin)
        .await
        .unwrap();
        let options = options.database(&database);
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(options.clone())
            .await
            .unwrap();
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let side = PgPoolOptions::new()
            .max_connections(3)
            .connect_with(options.clone())
            .await
            .unwrap();
        let accounts = PgAccounts::new(pool.clone());
        let mut created = Vec::new();
        for handle in ["owner", "alice", "bob"] {
            created.push(
                accounts
                    .create(handle, &format!("{handle}-test-password"))
                    .await
                    .unwrap()
                    .account_id,
            );
        }
        let store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
        let topic = handle_open_topic(
            store.as_ref(),
            &Ids(std::sync::atomic::AtomicU64::new(1)),
            &Clock,
            &Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: created[0].to_string(),
                },
            },
            OpenTopicRequest {
                command_id: Uuid::new_v4(),
                title: "Barrier".into(),
                purpose: "Read barrier".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        store.topic_access_snapshot(topic).await.unwrap().unwrap();
        let fixture = Self {
            admin,
            database,
            options,
            pool,
            side,
            store,
            owner: created[0],
            others: [created[1], created[2]],
            topic,
        };
        let (checkpoint, head) = fixture.checkpoint_and_head().await;
        assert_eq!(checkpoint, head, "the first read catches the projection up");
        fixture
    }

    async fn checkpoint_and_head(&self) -> (i64, i64) {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT (SELECT checkpoint FROM projection_state_versions \
                     WHERE projection_name = 'topic_projection'), \
                    (SELECT COALESCE(MAX(sequence_number), 0) FROM events)",
        )
        .fetch_one(&self.side)
        .await
        .unwrap()
    }

    async fn topic_version(&self) -> u64 {
        let version: i64 =
            sqlx::query_scalar("SELECT MAX(stream_version) FROM events WHERE stream_id = $1")
                .bind(self.topic.to_string())
                .fetch_one(&self.side)
                .await
                .unwrap();
        u64::try_from(version).unwrap()
    }

    /// The tuple identity of the topic projection's version row; any UPDATE
    /// gives it a new `xmin` and `ctid`.
    async fn version_row(&self) -> (String, String) {
        sqlx::query_as::<_, (String, String)>(
            "SELECT xmin::text, ctid::text FROM projection_state_versions \
             WHERE projection_name = 'topic_projection'",
        )
        .fetch_one(&self.side)
        .await
        .unwrap()
    }

    async fn drop_database(self) {
        self.side.close().await;
        self.pool.close().await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE \"{}\"",
            self.database
        )))
        .execute(&self.admin)
        .await
        .unwrap();
        self.admin.close().await;
    }
}

/// Open a transaction holding the ledger barrier with `lock`.
async fn hold_barrier(
    pool: &PgPool,
    lock: &'static str,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(lock)
        .bind(PG_ADVISORY_LEDGER_NS)
        .bind(PG_ADVISORY_LEDGER_BARRIER)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

/// Backends of this database waiting for the ledger barrier.
async fn barrier_waiters(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_locks WHERE locktype = 'advisory' \
         AND database = (SELECT oid FROM pg_database WHERE datname = current_database()) \
         AND classid::bigint = $1 AND objid::bigint = $2 AND objsubid = 2 AND NOT granted",
    )
    .bind(i64::from(PG_ADVISORY_LEDGER_NS))
    .bind(i64::from(PG_ADVISORY_LEDGER_BARRIER))
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Resolve once exactly `count` backends wait for the ledger barrier.
async fn barrier_waiters_reach(pool: &PgPool, count: i64) {
    tokio::time::timeout(FINISHES, async {
        while barrier_waiters(pool).await != count {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{count} barrier waiter(s) never appeared"));
}

/// Fail if `read` finishes before `count` backends wait for the barrier, then
/// check that it stays blocked.
async fn assert_read_waits<T: std::fmt::Debug>(
    pool: &PgPool,
    count: i64,
    read: &mut tokio::task::JoinHandle<T>,
) {
    tokio::select! {
        result = &mut *read => panic!("a read finished while a writer held the barrier: {result:?}"),
        () = barrier_waiters_reach(pool, count) => {}
    }
    assert!(
        tokio::time::timeout(STAYS_BLOCKED, &mut *read)
            .await
            .is_err(),
        "a read must wait while a writer holds the barrier"
    );
}

/// A `TopicMemberAdmitted` row for the ledger writer, which appends it without
/// touching any projection.
fn member_admitted(topic: Uuid, member: Uuid, actor: Uuid, command: Uuid) -> RecordedDomainEvent {
    let event = DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
        schema_version: 1,
        topic_id: topic,
        member_id: member,
    });
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::new_v4(),
            causation_id: command,
            correlation_id: command,
            actor: Actor {
                kind: ActorKind::Human,
                id: actor.to_string(),
            },
            recorded_at: 1_700_000_000_000,
            stream_id: topic,
            payload: canonicalize(&event),
        },
        event,
    }
}

/// A caught-up read takes the barrier in shared mode: it finishes while
/// another reader holds the barrier shared, and waits while a writer holds it
/// exclusively.
#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_caught_up_topic_reads_share_the_ledger_barrier() {
    let fixture = BarrierFixture::new().await;
    let store = &fixture.store;
    let reader = hold_barrier(&fixture.side, SHARED_BARRIER).await;
    let (workbench, list, access) = tokio::time::timeout(FINISHES, async {
        tokio::join!(
            store.workbench_snapshot(fixture.topic),
            store.list_topics(fixture.owner),
            store.topic_access_snapshots(fixture.owner),
        )
    })
    .await
    .expect("caught-up reads do not wait for a reader holding the barrier shared");
    assert!(workbench.unwrap().is_some());
    assert_eq!(list.unwrap().0.len(), 1);
    assert_eq!(access.unwrap().len(), 1);
    reader.commit().await.unwrap();

    let writer = hold_barrier(&fixture.side, EXCLUSIVE_BARRIER).await;
    let mut read = tokio::spawn({
        let store = fixture.store.clone();
        let topic = fixture.topic;
        async move { store.workbench_snapshot(topic).await }
    });
    assert_read_waits(&fixture.side, 1, &mut read).await;
    writer.commit().await.unwrap();
    let snapshot = tokio::time::timeout(FINISHES, read)
        .await
        .expect("the read finishes once the writer ends")
        .unwrap()
        .unwrap();
    assert!(snapshot.is_some());
    fixture.drop_database().await;
}

/// Every barrier read of a caught-up projection leaves its version row
/// untouched (no UPDATE), and none of them writes inside its `READ ONLY`
/// transaction.
#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_a_caught_up_topic_read_writes_nothing() {
    let fixture = BarrierFixture::new().await;
    let store = &fixture.store;
    let before = fixture.version_row().await;
    let (checkpoint_before, _) = fixture.checkpoint_and_head().await;
    assert_eq!(store.list_topics(fixture.owner).await.unwrap().0.len(), 1);
    assert!(store
        .topic_access_snapshot(fixture.topic)
        .await
        .unwrap()
        .is_some());
    assert_eq!(
        store
            .topic_access_snapshots(fixture.owner)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(store
        .workbench_snapshot(fixture.topic)
        .await
        .unwrap()
        .is_some());
    assert!(store
        .notification_policy_snapshot(fixture.topic)
        .await
        .unwrap()
        .is_some());
    assert!(store
        .session_content(Uuid::new_v4())
        .await
        .unwrap()
        .is_none());
    assert!(store.topic_content(fixture.topic).await.unwrap().is_some());
    store
        .expert_exchanges_for(fixture.topic, fixture.owner)
        .await
        .unwrap();
    assert_eq!(
        fixture.version_row().await,
        before,
        "a caught-up read must not update the projection version row"
    );
    assert_eq!(fixture.checkpoint_and_head().await.0, checkpoint_before);
    fixture.drop_database().await;
}

/// Events appended past the checkpoint without their projection (the ledger
/// writer's path) are folded by the next read before it answers, and the
/// checkpoint reaches the head.
#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_a_topic_read_behind_the_ledger_catches_up_first() {
    let fixture = BarrierFixture::new().await;
    let store = &fixture.store;
    let member = fixture.others[0];
    let version = fixture.topic_version().await;
    let (writer, _) = make_pg_ledger(fixture.pool.clone());
    let command = Uuid::new_v4();
    writer
        .append(
            fixture.topic,
            command,
            version,
            vec![member_admitted(fixture.topic, member, fixture.owner, command).into()],
        )
        .await
        .unwrap();
    let (checkpoint, head) = fixture.checkpoint_and_head().await;
    assert!(
        checkpoint < head,
        "the append leaves the projection behind the ledger"
    );
    let snapshot = store
        .topic_access_snapshot(fixture.topic)
        .await
        .unwrap()
        .unwrap();
    assert!(
        snapshot.facts.members.contains(&member),
        "the read folds the appended admission before answering"
    );
    assert_eq!(snapshot.facts.version, version + 1);
    let (checkpoint, head) = fixture.checkpoint_and_head().await;
    assert_eq!(checkpoint, head, "the catch-up advances the checkpoint");
    let (list, _) = store.list_topics(member).await.unwrap();
    assert_eq!(
        list.iter()
            .map(|(item, _)| item.topic_id)
            .collect::<Vec<_>>(),
        [fixture.topic]
    );
    fixture.drop_database().await;
}

/// A read that arrives while a writer holds the barrier waits for that
/// writer's commit and then sees all of it, never a part.
#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_a_topic_read_during_a_held_writer_sees_the_commit_whole() {
    let fixture = BarrierFixture::new().await;
    let version = fixture.topic_version().await;
    let holder = hold_barrier(&fixture.side, EXCLUSIVE_BARRIER).await;
    let command = Uuid::new_v4();
    let append = tokio::spawn({
        let (writer, _) = make_pg_ledger(fixture.pool.clone());
        let events = fixture
            .others
            .iter()
            .map(|member| member_admitted(fixture.topic, *member, fixture.owner, command).into())
            .collect();
        let topic = fixture.topic;
        async move { writer.append(topic, command, version, events).await }
    });
    // The writer queues first, then the read queues behind it.
    barrier_waiters_reach(&fixture.side, 1).await;
    let mut read = tokio::spawn({
        let store = fixture.store.clone();
        let topic = fixture.topic;
        async move { store.topic_access_snapshot(topic).await }
    });
    assert_read_waits(&fixture.side, 2, &mut read).await;
    holder.commit().await.unwrap();
    tokio::time::timeout(FINISHES, append)
        .await
        .expect("the queued writer commits once the holder ends")
        .unwrap()
        .unwrap();
    let snapshot = tokio::time::timeout(FINISHES, read)
        .await
        .expect("the read finishes after the writer")
        .unwrap()
        .unwrap()
        .unwrap();
    for member in fixture.others {
        assert!(
            snapshot.facts.members.contains(&member),
            "the read sees the whole commit"
        );
    }
    assert_eq!(snapshot.facts.version, version + 2);
    fixture.drop_database().await;
}

/// A read abandoned while it waits for the barrier (as the home read deadline
/// drops its future) releases its lock and returns its connection once the
/// writer ahead of it ends.
#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_an_abandoned_topic_read_releases_the_barrier() {
    let fixture = BarrierFixture::new().await;
    let narrow = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(fixture.options.clone())
        .await
        .unwrap();
    let narrow_store = PgTopicStore::new(narrow.clone(), [7; 32]);
    let holder = hold_barrier(&fixture.side, EXCLUSIVE_BARRIER).await;
    {
        let read = narrow_store.workbench_snapshot(fixture.topic);
        tokio::pin!(read);
        tokio::select! {
            result = &mut read => panic!("a read finished under a held writer: {result:?}"),
            () = barrier_waiters_reach(&fixture.side, 1) => {}
        }
        let abandoned = tokio::time::timeout(STAYS_BLOCKED, &mut read).await;
        assert!(abandoned.is_err(), "the read still waits for the barrier");
    }
    holder.commit().await.unwrap();
    let writer = tokio::time::timeout(FINISHES, hold_barrier(&fixture.side, EXCLUSIVE_BARRIER))
        .await
        .expect("another connection takes the barrier after the abandoned read");
    writer.commit().await.unwrap();
    let connection = tokio::time::timeout(FINISHES, narrow.acquire())
        .await
        .expect("the abandoned read's connection returns to its pool")
        .unwrap();
    drop(connection);
    assert_eq!(barrier_waiters(&fixture.side).await, 0);
    let snapshot = tokio::time::timeout(FINISHES, narrow_store.workbench_snapshot(fixture.topic))
        .await
        .expect("the pool serves the next read")
        .unwrap();
    assert!(snapshot.is_some());
    narrow.close().await;
    fixture.drop_database().await;
}
