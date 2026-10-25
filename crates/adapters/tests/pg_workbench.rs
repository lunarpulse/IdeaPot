// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Workbench persistence, replay and privacy regression coverage.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use ideapot_adapters::pg::{accounts::PgAccounts, topic_store::PgTopicStore};
use ideapot_application::{
    approve_data_processing, ask_question, handle_membership, handle_open_topic, open_ai_session,
    ports::{
        ai_session::{MissingPerspective, PartialPerspective, PerspectiveKind, PerspectiveTarget},
        AccessReadPort, AiSessionReadPort, ClockPort, ModelError, ModelPort, ModelRequest,
        WorkbenchReadPort,
    },
    services::workbench::{handle_workbench, TopicWorkbenchService, WorkbenchError},
    Actor, ActorKind, ApproveDataProcessing, MembershipAction, MembershipRequest, ModelAnswer,
    OpenTopicRequest, Principal, Uuid,
};
use ideapot_wire::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire};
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
struct Model {
    partial: bool,
}
#[async_trait::async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        assert!(request.prompt.contains("Revised purpose"));
        if self.partial {
            for count in ["미해결 이견 1개", "조건 2개", "불확실성 1개"] {
                assert!(request.prompt.contains(count));
            }
            for omitted in [
                "Keep exact provenance",
                "Visible assumption",
                "Unresolved pilot uncertainty",
            ] {
                assert!(!request.prompt.contains(omitted));
            }
        } else {
            assert!(request.prompt.contains("Keep exact provenance"));
            assert!(request.prompt.contains("Visible assumption"));
            assert!(!request.prompt.contains("일부 관점이 빠짐"));
        }
        Ok(ModelAnswer {
            evidence: vec!["Evidence".into()],
            hypotheses: vec![],
            unknowns: vec![],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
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
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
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
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &principal,
        revision,
    )
    .await
    .unwrap();
    assert_eq!(retried.target_id, topic.topic_id);
    assert_eq!(
        handle_workbench(
            store.as_ref(),
            store.clone(),
            store.clone(),
            &ids,
            clock.as_ref(),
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
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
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
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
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
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &principal,
        command(WorkbenchActionWire::RegisterMaterial {
            filename: "private.md".into(),
            title: "Secret title".into(),
            body: "Secret body".into(),
            audience: "Only me".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
        }),
    )
    .await
    .unwrap();
    let assumption = handle_workbench(
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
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
        }),
    )
    .await
    .unwrap();
    let shared = handle_workbench(
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &principal,
        command(WorkbenchActionWire::RegisterMaterial {
            filename: "shared.md".into(),
            title: "Shared evidence".into(),
            body: "Public body".into(),
            audience: "Topic members".into(),
            original_location: Some("Archive".into()),
            source_revision: Some("rev-a".into()),
            authored_at_micros: Some(100),
        }),
    )
    .await
    .unwrap();
    let judgment = handle_workbench(
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &principal,
        command(WorkbenchActionWire::RecordClaim {
            body: "Judgment".into(),
            form: "Insight".into(),
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            scope: Some("Pilot".into()),
            review_result: None,
        }),
    )
    .await
    .unwrap();
    handle_workbench(
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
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
        }),
    )
    .await
    .unwrap();
    assert_eq!(
        handle_workbench(
            store.as_ref(),
            store.clone(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &principal,
            command(WorkbenchActionWire::ReviewClaim {
                claim_id: judgment.target_id,
                version: 1,
                condition: None,
                state: "Uncertainty".into(),
                evidence: vec![],
                result: "Stale review".into(),
            }),
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    for kind in ["Depends on", "Disputes"] {
        handle_workbench(
            store.as_ref(),
            store.clone(),
            store.clone(),
            &ids,
            clock.as_ref(),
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
    sqlx::query("UPDATE topic_projection_checkpoint SET ledger_position = 0")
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
        store.as_ref(),
        store.as_ref(),
        store.as_ref(),
        store.as_ref(),
        &Model { partial: false },
        &ids,
        clock.as_ref(),
        &principal,
        session.session_id,
        Uuid::new_v4(),
        "What is the purpose?".into(),
        "gpt-6-luna",
        Some(12_000),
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
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &principal,
        command(WorkbenchActionWire::RecordClaim {
            body: "Unresolved pilot uncertainty".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
        }),
    )
    .await
    .unwrap();
    let question_id = Uuid::new_v4();
    let partial = ask_question(
        store.as_ref(),
        store.as_ref(),
        store.as_ref(),
        store.as_ref(),
        &Model { partial: true },
        &ids,
        clock.as_ref(),
        &principal,
        session.session_id,
        question_id,
        "Which perspectives are missing?".into(),
        "gpt-6-luna",
        Some(1),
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
        &reconnected,
        &reconnected,
        &reconnected,
        &reconnected,
        &ReceiptOnlyModel,
        &ids,
        clock.as_ref(),
        &principal,
        session.session_id,
        question_id,
        "Which perspectives are missing?".into(),
        "gpt-6-luna",
        Some(1),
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
