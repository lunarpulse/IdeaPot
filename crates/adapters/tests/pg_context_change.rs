// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Context revision codecs, atomic persistence and derived projection replay.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use ideapot_adapters::pg::{
    accounts::PgAccounts, ledger::PgLedgerReader, topic_store::PgTopicStore,
};
use ideapot_application::{
    handle_open_topic,
    ports::{AccessReadPort, ClockPort, LedgerReaderPort, WorkbenchReadPort},
    services::{
        understanding::{handle_understanding, TopicUnderstandingService, UnderstandingReads},
        workbench::{handle_workbench, TopicWorkbenchService, WorkbenchError},
    },
    Actor, ActorKind, DomainEvent, OpenTopicRequest, Principal, Uuid,
};
use ideapot_wire::{
    KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    WorkbenchActionWire, WorkbenchCommandWire,
};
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

#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_context_change_roundtrip_idempotency_and_rebuild() {
    let options =
        PgConnectOptions::from_str(&std::env::var("DATABASE_URL").expect("DATABASE_URL required"))
            .unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let database = format!("ideapot_context_{}", Uuid::new_v4().simple());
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
    let owner = PgAccounts::new(pool.clone())
        .create("owner", "owner-test-password")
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
            title: "Context".into(),
            purpose: "Review evidence".into(),
        },
    )
    .await
    .unwrap();
    let command = |action| WorkbenchCommandWire {
        command_id: Uuid::new_v4(),
        topic_id: topic.topic_id,
        action,
    };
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
            filename: "memo.md".into(),
            title: "Pilot memo".into(),
            body: "Original evidence".into(),
            audience: "Topic members".into(),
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
    let question = handle_understanding(
        store.as_ref(),
        UnderstandingReads {
            reads: store.clone(),
            access: store.clone(),
            sessions: None,
        },
        &ids,
        clock.as_ref(),
        &principal,
        UnderstandingCommandWire {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            action: UnderstandingActionWire::PoseKeyQuestion {
                question: "Which scope?".into(),
            },
        },
    )
    .await
    .unwrap();
    let topic_version = store
        .topic_access_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap()
        .facts
        .version;
    let alignment = handle_understanding(
        store.as_ref(),
        UnderstandingReads {
            reads: store.clone(),
            access: store.clone(),
            sessions: None,
        },
        &ids,
        clock.as_ref(),
        &principal,
        UnderstandingCommandWire {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            action: UnderstandingActionWire::RecordAlignment {
                topic_version,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: question.target_id,
                    answer: "Pilot scope".into(),
                    meaning_unclear: false,
                }],
                reason: "Scope understood".into(),
                personal: None,
            },
        },
    )
    .await
    .unwrap();
    let revision = command(WorkbenchActionWire::ReviseMaterial {
        material_id: material.target_id,
        version: 1,
        filename: "memo.md".into(),
        body: "Revised evidence".into(),
        reason: "Pilot constraints clarified".into(),
        attachment: None,
        interpretation: None,
        position: None,
    });
    let revised = handle_workbench(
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
    assert_eq!(revised.target_id, material.target_id);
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
            revision
        )
        .await
        .unwrap(),
        revised
    );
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
            command(WorkbenchActionWire::ReviseMaterial {
                material_id: material.target_id,
                version: 1,
                filename: "memo.md".into(),
                body: "Stale evidence".into(),
                reason: "Stale request".into(),
                attachment: None,
                interpretation: None,
                position: None,
            })
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    let snapshot = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, topic_version + 1);
    let changed = snapshot
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.event,
                DomainEvent::MaterialRevised(_)
                    | DomainEvent::TopicContextAdvanced(_)
                    | DomainEvent::AlignmentInvalidated(_)
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(changed.len(), 3);
    let ledger = PgLedgerReader::new(pool.clone());
    for event in changed {
        assert!(ledger
            .load_events(event.header.stream_id)
            .await
            .unwrap()
            .contains(event));
        assert_eq!(
            event.header.payload,
            ideapot_application::canonicalize(&event.event)
        );
        let wire = ideapot_adapters::event_wire::recorded_event_to_wire(event).unwrap();
        let reconstructed = match wire.kind.as_str() {
            "MaterialRevised" => DomainEvent::MaterialRevised(
                serde_json::from_value::<ideapot_application::MaterialRevised>(wire.payload)
                    .unwrap(),
            ),
            "TopicContextAdvanced" => DomainEvent::TopicContextAdvanced(
                serde_json::from_value::<ideapot_application::TopicContextAdvanced>(wire.payload)
                    .unwrap(),
            ),
            "AlignmentInvalidated" => DomainEvent::AlignmentInvalidated(
                serde_json::from_value::<ideapot_application::AlignmentInvalidated>(wire.payload)
                    .unwrap(),
            ),
            kind => panic!("unexpected context wire kind: {kind}"),
        };
        assert_eq!(reconstructed, event.event);
    }
    assert_eq!(
        ledger.load_events(material.target_id).await.unwrap().len(),
        2
    );
    assert_eq!(
        ledger.load_events(alignment.target_id).await.unwrap().len(),
        2
    );
    let workbench =
        TopicWorkbenchService::new(store.clone(), store.clone(), store.clone(), clock.clone());
    let understanding = TopicUnderstandingService::new(
        store.clone(),
        store.clone(),
        store.clone(),
        clock.clone(),
        None,
    );
    for lost in [true, false] {
        let request = command(if lost {
            WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: material.target_id,
                reason: "Original location no longer exists".into(),
            }
        } else {
            WorkbenchActionWire::WithdrawMaterial {
                material_id: material.target_id,
                reason: "Registrant withdrew the evidence".into(),
            }
        });
        let first = handle_workbench(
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
            request.clone(),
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
                    extraction:
                        &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: &ids,
                    clock: clock.as_ref(),
                },
                &principal,
                request
            )
            .await
            .unwrap(),
            first
        );
    }
    let source_events = ledger.load_events(material.target_id).await.unwrap();
    assert_eq!(source_events.len(), 4);
    for event in &source_events[2..] {
        let wire = ideapot_adapters::event_wire::recorded_event_to_wire(event).unwrap();
        let reconstructed = match wire.kind.as_str() {
            "MaterialWithdrawn" => DomainEvent::MaterialWithdrawn(
                serde_json::from_value::<ideapot_application::MaterialWithdrawn>(wire.payload)
                    .unwrap(),
            ),
            "MaterialAccessLost" => DomainEvent::MaterialAccessLost(
                serde_json::from_value::<ideapot_application::MaterialAccessLost>(wire.payload)
                    .unwrap(),
            ),
            kind => panic!("unexpected source wire kind: {kind}"),
        };
        assert_eq!(reconstructed, event.event);
        assert_eq!(
            event.header.payload,
            ideapot_application::canonicalize(&event.event)
        );
    }
    // Compare rebuild output with the snapshot after every source change,
    // not the earlier revision-only snapshot used by the codec assertions.
    let snapshot = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, topic_version + 3);
    let before = workbench.read(owner, topic.topic_id).await.unwrap();
    let checks = understanding.read(owner, topic.topic_id).await.unwrap();
    assert_eq!(before.materials[0].version, 2);
    assert_eq!(before.materials[0].versions.len(), 2);
    assert!(checks.my_checks[0].invalidation.is_some());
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
    assert_eq!(workbench.read(owner, topic.topic_id).await.unwrap(), before);
    assert_eq!(
        understanding.read(owner, topic.topic_id).await.unwrap(),
        checks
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
    let projected: i64 = sqlx::query_scalar(
        "SELECT stream_version FROM topic_access_version_projection WHERE topic_id = $1",
    )
    .bind(topic.topic_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        u64::try_from(projected).unwrap(),
        snapshot.access.facts.version
    );
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
