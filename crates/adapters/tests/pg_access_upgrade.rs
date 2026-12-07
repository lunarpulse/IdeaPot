// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Upgrade coverage for existing topic/session access, topic stream versions
//! and material attachments.
//! Requires DATABASE_URL with CREATE permission on that database; no CREATEDB is needed.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use std::{borrow::Cow, str::FromStr, sync::Arc};

use ideapot_adapters::pg::{ledger::make_pg_ledger, topic_store::PgTopicStore};
use ideapot_application::{
    canonicalize, handle_membership,
    ports::{AiSessionReadPort, AppendResult, ClockPort, LedgerReaderPort, TopicListPort},
    AccessService, Actor, ActorKind, AiSessionEvent, ContentRef, DomainEvent, MembershipAction,
    MembershipRequest, Principal, RecordedDomainEvent, TopicOpened, Uuid,
};
use ideapot_kernel::hashchain::EventHeader;
use sqlx::{
    migrate::Migrator,
    postgres::{PgConnectOptions, PgPoolOptions},
    PgPool, Row,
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

/// Insert a fully-modern ledger row into the pre-0014 uuid schema with
/// explicit casts. Returns the allocated sequence number.
#[allow(clippy::disallowed_types)] // metadata JSON is the storage format
async fn insert_pre_upgrade_row(
    pool: &PgPool,
    recorded: &RecordedDomainEvent,
    command_id: Uuid,
    event_type: &str,
    event_json: &serde_json::Value,
) -> AppendResult {
    let metadata = serde_json::json!({
        "event": event_json,
        "event_id": recorded.header.event_id.to_string(),
        "causation_id": command_id.to_string(),
        "correlation_id": command_id.to_string(),
    });
    let row = sqlx::query(
        "INSERT INTO events (stream_id, stream_version, schema_version, event_type, command_id, \
                event_id, causation_id, correlation_id, \
                actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at) \
         VALUES ($1::uuid, 1, 1, $2, $3::uuid, $4, $5, $6, 'Human', $7, $8, $9, $10, $10, \
                 to_timestamp($11::numeric / 1000000.0)) \
         RETURNING sequence_number",
    )
    .bind(recorded.header.stream_id.to_string())
    .bind(event_type)
    .bind(command_id.to_string())
    .bind(recorded.header.event_id.to_string())
    .bind(command_id.to_string())
    .bind(command_id.to_string())
    .bind(recorded.header.actor.id.clone())
    .bind(recorded.header.payload.as_bytes())
    .bind(metadata)
    .bind([0u8; 32].as_slice())
    .bind(recorded.header.recorded_at)
    .fetch_one(pool)
    .await
    .expect("insert pre-upgrade ledger row");
    let sequence_number: i64 = row.get("sequence_number");
    AppendResult {
        new_version: 1,
        sequence_numbers: vec![sequence_number],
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
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{schema}\"")))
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
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA \"{schema}\" CASCADE"
    )))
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

    // Fixture rows are written with raw SQL: the current adapter binds the
    // canonical TEXT representation (0014), which cannot host on the pre-0014
    // uuid schema this scenario simulates, so explicit ::uuid casts bridge the
    // gap exactly as a production pre-0010 database would require.
    let owner = Uuid::from_u128(100);
    let other = Uuid::from_u128(101);
    for (id, handle) in [(owner, "upgrade-owner"), (other, "upgrade-other")] {
        sqlx::query(
            "INSERT INTO accounts (account_id, handle, password_salt, password_hash) \
             VALUES ($1::uuid, $2, $3, $4)",
        )
        .bind(id.to_string())
        .bind(handle)
        .bind(b"upgrade-fixture-salt".as_slice())
        .bind(b"upgrade-fixture-hash".as_slice())
        .execute(pool)
        .await
        .unwrap();
    }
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
    let topic_opened = TopicOpened {
        schema_version: 1,
        topic_id,
        owner_id: owner,
        title: title.clone(),
        purpose: purpose.clone(),
    };
    let session_opened = AiSessionEvent::SessionOpened {
        session_id,
        topic_id,
        owner_id: owner,
        title: title.clone(),
        purpose: purpose.clone(),
        question_limit: 3,
    };
    let topic_append = insert_pre_upgrade_row(
        pool,
        &record(
            DomainEvent::TopicOpened(topic_opened.clone()),
            topic_id,
            1,
            &principal.actor,
        ),
        Uuid::from_u128(20),
        "TopicOpened",
        &serde_json::to_value(&topic_opened).unwrap(),
    )
    .await;
    let session_append = insert_pre_upgrade_row(
        pool,
        &record(
            DomainEvent::AiSession(session_opened.clone()),
            session_id,
            2,
            &principal.actor,
        ),
        Uuid::from_u128(21),
        "AiSession",
        &serde_json::to_value(&session_opened).unwrap(),
    )
    .await;
    let (_, reader) = make_pg_ledger(pool.clone());

    // Materialize exactly the pre-0010 read models from those ledger facts. The
    // current commit adapter cannot run before 0010 because it also writes access tables.
    for (reference, body) in [(&title, "Existing title"), (&purpose, "Existing purpose")] {
        sqlx::query(
            "INSERT INTO topic_content (content_id, version, body) VALUES ($1::uuid, 1, $2)",
        )
        .bind(reference.content_id.to_string())
        .bind(body)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO topic_list_projection \
         (topic_id, owner_id, title_content_id, title_version, purpose_content_id, purpose_version, ledger_position) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, 1, $4::uuid, 1, $5)",
    )
    .bind(topic_id.to_string())
    .bind(owner.to_string())
    .bind(title.content_id.to_string())
    .bind(purpose.content_id.to_string())
    .bind(topic_append.sequence_numbers[0])
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ai_session_projection \
         (session_id, topic_id, owner_id, title_content_id, title_version, purpose_content_id, purpose_version, question_limit, ledger_position) \
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, 1, $5::uuid, 1, 3, $6)",
    )
    .bind(session_id.to_string())
    .bind(topic_id.to_string())
    .bind(owner.to_string())
    .bind(title.content_id.to_string())
    .bind(purpose.content_id.to_string())
    .bind(session_append.sequence_numbers[0])
    .execute(pool)
    .await
    .unwrap();
    // 0010 must observe the fixture; 0011-0014 (incl. the 0014 uuid→TEXT
    // conversion) run here so the current adapter can host on the result.
    migrate_through(pool, 14).await;

    // A caught-up checkpoint prevents replay from hiding a missing migration
    // backfill. Set it through the unified projection version store (0015)
    // after the migrations that create it.
    let head: i64 = sqlx::query_scalar("SELECT MAX(sequence_number) FROM events")
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO projection_state_versions (projection_name, generation, checkpoint) \
         VALUES ('topic_projection', 0, $1) \
         ON CONFLICT (projection_name) DO UPDATE SET checkpoint = EXCLUDED.checkpoint",
    )
    .bind(head)
    .execute(pool)
    .await
    .unwrap();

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
        "SELECT checkpoint FROM projection_state_versions \
         WHERE projection_name = 'topic_projection'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(checkpoint, head);

    // The current commit path also maintains the 0012 workbench stream index;
    // later migrations add no backfill that could mask a missing 0010 one.
    // 0012 already ran with the 0014 batch above; re-running a filtered list
    // that omits applied versions would trip VersionMissing.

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

/// Story 2.7 patch pass: exercise migration 0015 itself against a published
/// legacy `topic_projection_checkpoint`. A tracer-era deployment whose
/// checkpoint actually advanced must carry it into the unified version store
/// under the reserved name, retire the singleton, and stay stable on rerun.
#[tokio::test]
#[ignore = "requires DATABASE_URL with schema CREATE permission"]
async fn pg_0015_carries_published_legacy_checkpoint() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is required");
    let options = PgConnectOptions::from_str(&url).expect("valid DATABASE_URL");
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .expect("PostgreSQL connection");
    let schema = format!("ideapot_checkpoint_upgrade_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{schema}\"")))
        .execute(&admin)
        .await
        .expect("create isolated upgrade schema");
    let scenario_options = options.options([("search_path", schema.clone())]);
    let outcome = tokio::spawn(async move {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(scenario_options)
            .await
            .expect("isolated schema pool");
        migrate_through(&pool, 14).await;
        // A published checkpoint: the tracer projection had advanced past 0.
        let updated = sqlx::query(
            "UPDATE topic_projection_checkpoint SET ledger_position = 7 \
             WHERE singleton = TRUE",
        )
        .execute(&pool)
        .await
        .unwrap()
        .rows_affected();
        assert_eq!(updated, 1, "0007 seeds the legacy singleton at zero");
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let carried: (i64, i64) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT generation::bigint, checkpoint FROM projection_state_versions \
             WHERE projection_name = 'topic_projection'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            carried,
            (0, 7),
            "0015 must carry the published legacy checkpoint verbatim"
        );
        let legacy: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('topic_projection_checkpoint')::text")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(legacy, None, "0015 must retire the legacy singleton table");
        // Re-running the migration entry point is stable.
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let reread: (i64, i64) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT generation::bigint, checkpoint FROM projection_state_versions \
             WHERE projection_name = 'topic_projection'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(reread, (0, 7));
        pool.close().await;
    })
    .await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA \"{schema}\" CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop only this test's schema");
    admin.close().await;
    if let Err(error) = outcome {
        if error.is_panic() {
            std::panic::resume_unwind(error.into_panic());
        }
        panic!("checkpoint upgrade scenario task failed: {error}");
    }
}

/// A never-published (zero) legacy checkpoint stays unseeded: (0, 0) equals
/// the adapter's materialized unpublished version, so 0015 must not insert.
#[tokio::test]
#[ignore = "requires DATABASE_URL with schema CREATE permission"]
async fn pg_0015_leaves_zero_checkpoint_unseeded() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is required");
    let options = PgConnectOptions::from_str(&url).expect("valid DATABASE_URL");
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .expect("PostgreSQL connection");
    let schema = format!("ideapot_checkpoint_zero_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{schema}\"")))
        .execute(&admin)
        .await
        .expect("create isolated upgrade schema");
    let scenario_options = options.options([("search_path", schema.clone())]);
    let outcome = tokio::spawn(async move {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(scenario_options)
            .await
            .expect("isolated schema pool");
        migrate_through(&pool, 15).await;
        let seeded: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM projection_state_versions \
             WHERE projection_name = 'topic_projection'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            seeded, 0,
            "a zero legacy checkpoint must remain unseeded for the adapter to materialize"
        );
        let legacy: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('topic_projection_checkpoint')::text")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(legacy, None);
        pool.close().await;
    })
    .await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA \"{schema}\" CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop only this test's schema");
    admin.close().await;
    if let Err(error) = outcome {
        if error.is_panic() {
            std::panic::resume_unwind(error.into_panic());
        }
        panic!("zero-checkpoint scenario task failed: {error}");
    }
}

/// Story 3.5: 0018 keys `material_attachment` by `(material_id, version)`.
/// A row recorded under 0016 becomes version 1 with no extraction issue, a
/// second version of the same material can then be recorded, and the same
/// `(material_id, version)` stays unique.
#[tokio::test]
#[ignore = "requires DATABASE_URL with schema CREATE permission"]
async fn pg_0018_keeps_existing_attachments_as_version_one() {
    use ideapot_application::{
        ports::ContentStorePort, BlobKey, BlobRef, ExtractionState, InputChannel,
        MaterialAttachment, PDF_MEDIA_TYPE,
    };
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is required");
    let options = PgConnectOptions::from_str(&url).expect("valid DATABASE_URL");
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .expect("PostgreSQL connection");
    let schema = format!("ideapot_attachment_upgrade_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{schema}\"")))
        .execute(&admin)
        .await
        .expect("create isolated upgrade schema");
    let scenario_options = options.options([("search_path", schema.clone())]);
    let outcome = tokio::spawn(async move {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(scenario_options)
            .await
            .expect("isolated schema pool");
        migrate_through(&pool, 17).await;
        let material = Uuid::from_u128(0x3501);
        let blob = BlobRef::of(BlobKey(Uuid::from_u128(0x3502)), b"%PDF-1.7 pre-0018");
        let insert_v1 = |pool: PgPool| async move {
            sqlx::query(
                "INSERT INTO material_attachment \
                     (material_id, topic_id, blob_key, digest, size_bytes, media_type, \
                      channel, extraction) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'Pdf', 'Unconfirmed')",
            )
            .bind(material.to_string())
            .bind(Uuid::from_u128(0x3503).to_string())
            .bind(blob.key.0.to_string())
            .bind(blob.digest.to_string())
            .bind(i64::try_from(blob.size_bytes).unwrap())
            .bind(PDF_MEDIA_TYPE)
            .execute(&pool)
            .await
        };
        insert_v1(pool.clone())
            .await
            .expect("pre-0018 attachment row");
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let store = PgTopicStore::new(pool.clone(), [7; 32]);
        assert_eq!(
            store.attachment(material, 1).await.unwrap(),
            Some(MaterialAttachment {
                channel: InputChannel::Pdf,
                blob,
                media_type: PDF_MEDIA_TYPE.into(),
                extraction: ExtractionState::Unconfirmed,
                extraction_issue: None,
            }),
            "0018 keeps the registration original as version 1"
        );
        assert_eq!(store.attachment(material, 2).await.unwrap(), None);
        // The version column keeps no default: every writer names the version.
        assert!(
            insert_v1(pool.clone())
                .await
                .unwrap_err()
                .as_database_error()
                .is_some_and(|error| error.kind() == sqlx::error::ErrorKind::NotNullViolation),
            "0018 drops the version default after the backfill"
        );
        let copy_as = |version: i64| {
            let pool = pool.clone();
            async move {
                sqlx::query(
                    "INSERT INTO material_attachment \
                     (material_id, version, topic_id, blob_key, digest, size_bytes, media_type, \
                      channel, extraction, extraction_issue) \
                     SELECT material_id, $2, topic_id, blob_key, digest, size_bytes, media_type, \
                            channel, extraction, 'ReadFailed' \
                     FROM material_attachment WHERE material_id = $1 AND version = 1",
                )
                .bind(material.to_string())
                .bind(version)
                .execute(&pool)
                .await
            }
        };
        copy_as(2)
            .await
            .expect("a second version of the same material");
        assert!(
            copy_as(2)
                .await
                .unwrap_err()
                .as_database_error()
                .is_some_and(|error| error.is_unique_violation()),
            "(material_id, version) stays unique"
        );
        assert_eq!(
            store
                .attachment(material, 2)
                .await
                .unwrap()
                .and_then(|attachment| attachment.extraction_issue),
            Some(ideapot_application::ExtractionIssue::ReadFailed)
        );
        // Re-running the migration entry point is stable.
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM material_attachment")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 2);
        pool.close().await;
    })
    .await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA \"{schema}\" CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop only this test's schema");
    admin.close().await;
    if let Err(error) = outcome {
        if error.is_panic() {
            std::panic::resume_unwind(error.into_panic());
        }
        panic!("attachment upgrade scenario task failed: {error}");
    }
}

/// Runs `scenario` in a throwaway schema migrated through 0018, with the
/// remaining migrations left to the scenario.
async fn through_0018_in_isolated_schema<F, Fut>(scenario: F)
where
    F: FnOnce(PgPool) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is required");
    let options = PgConnectOptions::from_str(&url).expect("valid DATABASE_URL");
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .expect("PostgreSQL connection");
    let schema = format!("ideapot_approval_upgrade_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{schema}\"")))
        .execute(&admin)
        .await
        .expect("create isolated upgrade schema");
    let scenario_options = options.options([("search_path", schema.clone())]);
    let outcome = tokio::spawn(async move {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(scenario_options)
            .await
            .expect("isolated schema pool");
        migrate_through(&pool, 18).await;
        scenario(pool.clone()).await;
        pool.close().await;
    })
    .await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA \"{schema}\" CASCADE"
    )))
    .execute(&admin)
    .await
    .expect("drop only this test's schema");
    admin.close().await;
    if let Err(error) = outcome {
        if error.is_panic() {
            std::panic::resume_unwind(error.into_panic());
        }
        panic!("approval upgrade scenario task failed: {error}");
    }
}

/// 0019 cutover: only the LAST list-shaped approval seeds keyed approvals,
/// each listed topic at version 1; the earlier list stays history and the
/// list rows are left untouched.
#[tokio::test]
#[ignore = "requires DATABASE_URL with schema CREATE permission"]
async fn pg_0019_seeds_keyed_approvals_from_the_last_list_only() {
    through_0018_in_isolated_schema(|pool| async move {
        let approver = Uuid::from_u128(0x7F01);
        sqlx::query(
            "INSERT INTO accounts (account_id, handle, password_salt, password_hash) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(approver.to_string())
        .bind("approval-upgrade")
        .bind(b"upgrade-fixture-salt".as_slice())
        .bind(b"upgrade-fixture-hash".as_slice())
        .execute(&pool)
        .await
        .unwrap();
        let (a, b, c) = (
            Uuid::from_u128(0x7F11),
            Uuid::from_u128(0x7F12),
            Uuid::from_u128(0x7F13),
        );
        for (position, model, topics) in [
            (5_i64, "model-early", vec![a, b]),
            (9, "model-last", vec![b, c]),
        ] {
            sqlx::query(
                "INSERT INTO data_processing_approval \
                 (approval_id, provider, model_id, purpose, store_responses, hosted_tools, \
                  approver_id, approved_topic_ids, ledger_position) \
                 VALUES ($1, 'openai', $2, 'demo', FALSE, '[]'::jsonb, $3, $4, $5)",
            )
            .bind(Uuid::from_u128(0x7F20 + position as u128).to_string())
            .bind(model)
            .bind(approver.to_string())
            .bind(topics.iter().map(Uuid::to_string).collect::<Vec<_>>())
            .bind(position)
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let keys: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT topic_id, model_id, version, ledger_position \
             FROM data_processing_key_approval ORDER BY topic_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            keys,
            vec![
                (b.to_string(), "model-last".to_owned(), 1, 9),
                (c.to_string(), "model-last".to_owned(), 1, 9),
            ],
            "only the last list seeds keys; topic a of the earlier list has no approval"
        );
        let lists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM data_processing_approval")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(lists, 2, "the list-shaped history stays");
        // Re-running the migration entry point is stable.
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM data_processing_key_approval")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 2);
    })
    .await;
}

/// 0019 cutover: a database that never approved anything stays empty.
#[tokio::test]
#[ignore = "requires DATABASE_URL with schema CREATE permission"]
async fn pg_0019_leaves_a_database_without_approvals_empty() {
    through_0018_in_isolated_schema(|pool| async move {
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM data_processing_key_approval")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 0);
    })
    .await;
}
