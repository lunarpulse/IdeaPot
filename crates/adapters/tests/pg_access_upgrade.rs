// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Upgrade coverage for existing topic/session access and topic stream versions.
//! Requires DATABASE_URL with CREATE permission on that database; no CREATEDB is needed.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use std::{borrow::Cow, str::FromStr, sync::Arc};

use ideapot_adapters::pg::{
    accounts::PgAccounts, ledger::make_pg_ledger, topic_store::PgTopicStore,
};
use ideapot_application::{
    canonicalize, handle_membership,
    ports::{AiSessionReadPort, ClockPort, LedgerReaderPort, LedgerWriterPort, TopicListPort},
    AccessService, Actor, ActorKind, AiSessionEvent, ContentRef, DomainEvent, MembershipAction,
    MembershipRequest, Principal, RecordedDomainEvent, TopicOpened, Uuid,
};
use ideapot_kernel::hashchain::EventHeader;
use sqlx::{
    migrate::Migrator,
    postgres::{PgConnectOptions, PgPoolOptions},
    PgPool,
};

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

fn record(
    event: DomainEvent,
    stream_id: Uuid,
    event_id: u64,
    actor: &Actor,
) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(u128::from(event_id)),
            causation_id: Uuid::from_u128(0xdead),
            correlation_id: Uuid::from_u128(0xdead),
            actor: actor.clone(),
            recorded_at: TestClock.now_micros(),
            stream_id,
            payload: canonicalize(&event),
        },
        event,
    }
}

async fn migrate_through(pool: &PgPool, version: i64) {
    let all = sqlx::migrate!("../../migrations");
    Migrator {
        migrations: Cow::Owned(
            all.iter()
                .filter(|migration| migration.version <= version)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
    .run(pool)
    .await
    .expect("apply migrations through requested version");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL with schema CREATE permission"]
async fn pg_0010_preserves_existing_topic_and_session_access_and_backfills_command_version() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is required");
    let options = PgConnectOptions::from_str(&url).expect("valid DATABASE_URL");
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .expect("PostgreSQL connection");
    // The identifier is generated exclusively from ASCII hex, never from DATABASE_URL or input.
    let schema = format!("ideapot_access_upgrade_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA \"{schema}\""))
        .execute(&admin)
        .await
        .expect("create isolated upgrade schema");

    // Catch assertion panics at the task boundary so schema cleanup runs on failure as well.
    // Every connection searches only this schema (plus PostgreSQL's implicit pg_catalog).
    let scenario_options = options.options([("search_path", schema.clone())]);
    let outcome = tokio::spawn(async move {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(scenario_options)
            .await
            .expect("isolated schema pool");
        upgrade_existing_data(&pool).await;
        pool.close().await;
    })
    .await;
    sqlx::query(&format!("DROP SCHEMA \"{schema}\" CASCADE"))
        .execute(&admin)
        .await
        .expect("drop only this test's schema");
    admin.close().await;
    if let Err(error) = outcome {
        if error.is_panic() {
            std::panic::resume_unwind(error.into_panic());
        }
        panic!("upgrade scenario task failed: {error}");
    }
}

async fn upgrade_existing_data(pool: &PgPool) {
    migrate_through(pool, 9).await;
    // The current commit adapter binds the story-2.2 identity columns, so a
    // pre-0013 schema cannot host its appends. Add them nullable exactly as
    // 0013 later will (IF NOT EXISTS makes the eventual migration a no-op);
    // the 0010 upgrade under test is unaffected.
    sqlx::query(
        "ALTER TABLE events ADD COLUMN IF NOT EXISTS event_id TEXT, \
                ADD COLUMN IF NOT EXISTS causation_id TEXT, \
                ADD COLUMN IF NOT EXISTS correlation_id TEXT",
    )
    .execute(pool)
    .await
    .unwrap();
    let applied: i64 = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(applied, 9);
    let access_table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('topic_member_projection')::text")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        access_table, None,
        "fixture must precede access projections"
    );

    let accounts = PgAccounts::new(pool.clone());
    let owner = accounts
        .create("upgrade-owner", "upgrade-owner-password")
        .await
        .expect("create real owner account")
        .account_id;
    let other = accounts
        .create("upgrade-other", "upgrade-other-password")
        .await
        .expect("create real nonmember account")
        .account_id;
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let topic_id = Uuid::from_u128(10);
    let session_id = Uuid::from_u128(11);
    let title = ContentRef {
        content_id: Uuid::from_u128(12),
        version: 1,
    };
    let purpose = ContentRef {
        content_id: Uuid::from_u128(13),
        version: 1,
    };
    let (writer, reader) = make_pg_ledger(pool.clone());
    let topic_append = writer
        .append(
            topic_id,
            Uuid::from_u128(20),
            0,
            vec![record(
                DomainEvent::TopicOpened(TopicOpened {
                    schema_version: 1,
                    topic_id,
                    owner_id: owner,
                    title: title.clone(),
                    purpose: purpose.clone(),
                }),
                topic_id,
                1,
                &principal.actor,
            )
            .into()],
        )
        .await
        .expect("append real pre-upgrade TopicOpened");
    let session_append = writer
        .append(
            session_id,
            Uuid::from_u128(21),
            0,
            vec![record(
                DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                    session_id,
                    topic_id,
                    owner_id: owner,
                    title: title.clone(),
                    purpose: purpose.clone(),
                    question_limit: 3,
                }),
                session_id,
                2,
                &principal.actor,
            )
            .into()],
        )
        .await
        .expect("append real pre-upgrade session");

    // Materialize exactly the pre-0010 read models from those ledger facts. The
    // current commit adapter cannot run before 0010 because it also writes access tables.
    for (reference, body) in [(&title, "Existing title"), (&purpose, "Existing purpose")] {
        sqlx::query("INSERT INTO topic_content (content_id, version, body) VALUES ($1, 1, $2)")
            .bind(reference.content_id)
            .bind(body)
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO topic_list_projection \
         (topic_id, owner_id, title_content_id, title_version, purpose_content_id, purpose_version, ledger_position) \
         VALUES ($1, $2, $3, 1, $4, 1, $5)",
    )
    .bind(topic_id)
    .bind(owner)
    .bind(title.content_id)
    .bind(purpose.content_id)
    .bind(topic_append.sequence_numbers[0])
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ai_session_projection \
         (session_id, topic_id, owner_id, title_content_id, title_version, purpose_content_id, purpose_version, question_limit, ledger_position) \
         VALUES ($1, $2, $3, $4, 1, $5, 1, 3, $6)",
    )
    .bind(session_id)
    .bind(topic_id)
    .bind(owner)
    .bind(title.content_id)
    .bind(purpose.content_id)
    .bind(session_append.sequence_numbers[0])
    .execute(pool)
    .await
    .unwrap();
    let head: i64 = sqlx::query_scalar("SELECT MAX(sequence_number) FROM events")
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE topic_projection_checkpoint SET ledger_position = $1 WHERE singleton = TRUE",
    )
    .bind(head)
    .execute(pool)
    .await
    .unwrap();

    migrate_through(pool, 10).await;
    let store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
    let access = AccessService::new(store.clone());
    assert_eq!(
        access.visible_topic_ids(owner).await.unwrap(),
        vec![topic_id]
    );
    assert!(access.visible_topic_ids(other).await.unwrap().is_empty());
    let owner_topic = access.topic_access(owner, topic_id).await.unwrap().unwrap();
    assert!(
        owner_topic.allowed,
        "0010 must backfill existing owner membership"
    );
    assert_eq!(
        owner_topic.topic_version, 1,
        "0010 must backfill the ledger version"
    );
    assert!(
        !access
            .topic_access(other, topic_id)
            .await
            .unwrap()
            .unwrap()
            .allowed
    );

    let session = store
        .session_content(session_id)
        .await
        .unwrap()
        .expect("existing session survives upgrade");
    assert_eq!(session.state.session_id, session_id);
    assert_eq!(session.state.topic_id, topic_id);
    assert_eq!(session.state.owner_id, owner);
    assert_eq!(session.state.question_limit, 3);
    assert_eq!(session.version, 1);
    assert!(
        access
            .session_access(owner, session.state.topic_id, session.state.owner_id)
            .await
            .unwrap()
            .unwrap()
            .allowed
    );
    assert!(
        !access
            .session_access(other, session.state.topic_id, session.state.owner_id)
            .await
            .unwrap()
            .unwrap()
            .allowed
    );

    // A caught-up checkpoint prevents replay from hiding a missing migration backfill.
    let (topics, _) = store.list_topics(owner).await.unwrap();
    assert_eq!(topics.len(), 1);
    assert_eq!(topics[0].0.title, "Existing title");
    let checkpoint: i64 = sqlx::query_scalar(
        "SELECT ledger_position FROM topic_projection_checkpoint WHERE singleton = TRUE",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(checkpoint, head);

    // The current commit path also maintains the 0012 workbench stream index;
    // later migrations add no backfill that could mask a missing 0010 one.
    migrate_through(pool, 12).await;

    // Relating the already-member owner requires optimistic concurrency at version 1,
    // and leaves the other account denied rather than admitting it as a side effect.
    handle_membership(
        store.as_ref(),
        store.clone(),
        &TestIds(std::sync::atomic::AtomicU64::new(100)),
        &TestClock,
        &principal,
        MembershipRequest {
            command_id: Uuid::from_u128(22),
            topic_id,
            member_id: owner,
            action: MembershipAction::Relate {
                reason: "Existing owner remains involved".into(),
            },
        },
    )
    .await
    .expect("post-upgrade command uses the backfilled stream version");
    let events = reader.load_events(topic_id).await.unwrap();
    assert_eq!(events.len(), 2);
    assert!(matches!(
        events[1].event,
        DomainEvent::TopicMemberRelated(_)
    ));
    assert_eq!(
        access
            .topic_access(owner, topic_id)
            .await
            .unwrap()
            .unwrap()
            .topic_version,
        2
    );
    assert!(
        !access
            .topic_access(other, topic_id)
            .await
            .unwrap()
            .unwrap()
            .allowed
    );
    assert!(
        !access
            .session_access(other, session.state.topic_id, session.state.owner_id)
            .await
            .unwrap()
            .unwrap()
            .allowed
    );
}
