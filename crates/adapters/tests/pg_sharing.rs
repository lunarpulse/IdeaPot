// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Sharing ledger round trips, revocation indexing, catch-up and private summary persistence.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use ideapot_adapters::pg::{accounts::PgAccounts, topic_store::PgTopicStore};
use ideapot_application::{
    canonicalize, handle_open_topic,
    ports::{AiSessionReadPort, ClockPort, CommitPort, ContentStorePort, WorkbenchReadPort},
    Actor, ActorKind, AiSessionEvent, CommitBatch, ContentRef, ContentWrite, DerivativeInput,
    DomainEvent, EventHeader, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, ItemShared,
    OpenTopicRequest, Principal, RecordedDomainEvent, ShareStopped, SharedItem, Uuid,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;

fn visible(
    principal: Uuid,
    snapshot: &ideapot_application::WorkbenchSnapshot,
    share_id: Uuid,
) -> bool {
    ideapot_application::AccessService::<PgTopicStore>::sharing_states(snapshot)
        .iter()
        .find(|state| {
            state
                .share
                .as_ref()
                .is_some_and(|share| share.share_id == share_id)
        })
        .is_some_and(|state| {
            ideapot_application::AccessService::<PgTopicStore>::shared_item_visible(
                principal, snapshot, state,
            )
        })
}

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
fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    }
}
async fn append(
    store: &PgTopicStore,
    owner: Uuid,
    stream_id: Uuid,
    version: u64,
    event: DomainEvent,
    writes: Vec<ContentWrite>,
) {
    let batch = CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion { stream_id, version }],
        events: vec![RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(stream_id.as_u128() + u128::from(version)),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: owner.to_string(),
                },
                recorded_at: 1_700_000_000_000_000,
                stream_id,
                payload: canonicalize(&event),
            },
            event,
        }],
        content_writes: writes,
        attachment_writes: Vec::new(),
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: owner,
                command_type: "SharingPersistenceRegression".into(),
                scope_marker: stream_id.to_string(),
                key: Uuid::new_v4(),
            },
            request_digest: [1; 32],
            result_bytes: vec![1],
        },
    };
    store.commit(batch).await.unwrap();
}
fn active_shared(events: &[RecordedDomainEvent], share_id: Uuid) -> bool {
    let mut active = false;
    for event in events {
        match &event.event {
            DomainEvent::ItemShared(share) if share.share_id == share_id => active = true,
            DomainEvent::ShareStopped(share) if share.share_id == share_id => active = false,
            _ => {}
        }
    }
    active
}

#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_sharing_rebuild_preserves_grants_stops_and_summary_lineage() {
    let options =
        PgConnectOptions::from_str(&std::env::var("DATABASE_URL").expect("DATABASE_URL required"))
            .unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let database = format!("ideapot_sharing_{}", Uuid::new_v4().simple());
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
        .create("sharing-owner", "sharing-owner-password")
        .await
        .unwrap()
        .account_id;
    let recipient = PgAccounts::new(pool.clone())
        .create("sharing-recipient", "sharing-recipient-password")
        .await
        .unwrap()
        .account_id;
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let store = PgTopicStore::new(pool.clone(), [7; 32]);
    let ids = Ids(std::sync::atomic::AtomicU64::new(1));
    let topic = handle_open_topic(
        &store,
        &ids,
        &Clock,
        &principal,
        OpenTopicRequest {
            command_id: Uuid::new_v4(),
            title: "Sharing persistence".into(),
            purpose: "Preserve exact selections".into(),
        },
    )
    .await
    .unwrap();
    append(
        &store,
        owner,
        topic.topic_id,
        1,
        DomainEvent::TopicMemberAdmitted(ideapot_application::TopicMemberAdmitted {
            schema_version: 1,
            topic_id: topic.topic_id,
            member_id: recipient,
        }),
        vec![],
    )
    .await;
    let session_id = Uuid::from_u128(2000);
    append(
        &store,
        owner,
        session_id,
        0,
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            session_id,
            topic_id: topic.topic_id,
            owner_id: owner,
            title: r(2001),
            purpose: r(2002),
            question_limit: 5,
        }),
        vec![
            ContentWrite {
                reference: r(2001),
                body: "Private title".into(),
            },
            ContentWrite {
                reference: r(2002),
                body: "Private purpose".into(),
            },
        ],
    )
    .await;
    append(
        &store,
        owner,
        session_id,
        1,
        DomainEvent::AiSession(AiSessionEvent::InsightRecorded {
            session_id,
            owner_id: owner,
            insight_id: Uuid::from_u128(2003),
            body: r(2004),
        }),
        vec![ContentWrite {
            reference: r(2004),
            body: "Only the selected insight".into(),
        }],
    )
    .await;
    append(
        &store,
        owner,
        session_id,
        2,
        DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
            session_id,
            owner_id: owner,
            question: r(2011),
            answer: r(2007),
        }),
        vec![
            ContentWrite {
                reference: r(2011),
                body: "Selected question".into(),
            },
            ContentWrite {
                reference: r(2007),
                body: "Selected answer".into(),
            },
        ],
    )
    .await;
    append(
        &store,
        owner,
        Uuid::from_u128(2008),
        0,
        DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
            schema_version: 1,
            material_id: Uuid::from_u128(2008),
            topic_id: topic.topic_id,
            title: r(2012),
            body: r(2013),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: ideapot_application::MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        }),
        vec![
            ContentWrite {
                reference: r(2012),
                body: "Attached material".into(),
            },
            ContentWrite {
                reference: r(2013),
                body: "Selected material body".into(),
            },
        ],
    )
    .await;
    let output = r(2005);
    append(
        &store,
        owner,
        session_id,
        3,
        DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
            session_id,
            owner_id: owner,
            summary_id: Uuid::from_u128(2006),
            turns: vec![r(2007)],
            materials: vec![ideapot_application::MaterialCitation {
                material_id: Uuid::from_u128(2008),
                version: 1,
            }],
            output: output.clone(),
        }),
        vec![ContentWrite {
            reference: output.clone(),
            body: "Stored summary output".into(),
        }],
    )
    .await;
    let session = store.session_content(session_id).await.unwrap().unwrap();
    assert_eq!(session.insights[0].body, r(2004));
    assert_eq!(session.turns[0].answer_ref, r(2007));
    assert_eq!(session.summaries[0].turns, vec![r(2007)]);
    assert_eq!(
        session.summaries[0].materials[0].material_id,
        Uuid::from_u128(2008)
    );
    assert_eq!(session.summaries[0].output, output);
    assert_eq!(
        store.get(&output).await.unwrap().as_deref(),
        Some("Stored summary output")
    );
    let share_id = Uuid::from_u128(2010);
    let item = SharedItem::Summary {
        session_id,
        summary_id: Uuid::from_u128(2006),
        output,
        inputs: vec![
            DerivativeInput::Turn { answer: r(2007) },
            DerivativeInput::Material {
                material_id: Uuid::from_u128(2008),
                version: 1,
            },
        ],
    };
    append(
        &store,
        owner,
        share_id,
        0,
        DomainEvent::ItemShared(ItemShared {
            schema_version: 1,
            share_id,
            topic_id: topic.topic_id,
            sharer: owner,
            recipients: vec![recipient],
            item: item.clone(),
        }),
        vec![],
    )
    .await;
    let snapshot = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert!(active_shared(&snapshot.events, share_id));
    assert!(visible(recipient, &snapshot, share_id));
    assert!(snapshot
        .events
        .iter()
        .any(|event| matches!(&event.event, DomainEvent::ItemShared(share) if share.item == item)));
    // Projection loss must be repaired from the ledger, including a live grant.
    sqlx::query("DELETE FROM topic_workbench_stream_projection")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO projection_state_versions (projection_name, generation, checkpoint) \
         VALUES ('topic_projection', 0, 0) \
         ON CONFLICT (projection_name) DO UPDATE SET checkpoint = 0",
    )
    .execute(&pool)
    .await
    .unwrap();
    let rebuilt = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert!(visible(recipient, &rebuilt, share_id));
    assert_eq!(rebuilt.events, snapshot.events);
    append(
        &store,
        owner,
        share_id,
        1,
        DomainEvent::ShareStopped(ShareStopped {
            schema_version: 1,
            share_id,
            topic_id: topic.topic_id,
            stopped_by: owner,
        }),
        vec![],
    )
    .await;
    let stopped = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert!(!active_shared(&stopped.events, share_id));
    assert!(!visible(recipient, &stopped, share_id));
    sqlx::query("DELETE FROM topic_workbench_stream_projection")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO projection_state_versions (projection_name, generation, checkpoint) \
         VALUES ('topic_projection', 0, 0) \
         ON CONFLICT (projection_name) DO UPDATE SET checkpoint = 0",
    )
    .execute(&pool)
    .await
    .unwrap();
    let rebuilt = PgTopicStore::new(pool.clone(), [7; 32])
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rebuilt.events, stopped.events);
    assert!(!active_shared(&rebuilt.events, share_id));
    assert!(!visible(recipient, &rebuilt, share_id));
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
