// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Real-Postgres integration tests for the ledger adapter.
//!
//! Tests need PostgreSQL. With `DATABASE_URL` set (credentials may come from
//! PGUSER, PGPASSWORD and PGDATABASE; the role needs CREATEDB), each test gets
//! its own throwaway database on that server. Without it they start a
//! PostgreSQL 18 testcontainer, which needs Docker. Each test is marked
//! `#[ignore]` so the prerequisite stays visible in test output without
//! breaking the CI build.
//!
//! Run with:
//!   cargo test -p ideapot-adapters --features pg
//!
//! To actually execute the ignored tests:
//!   cargo test -p ideapot-adapters --features pg -- --ignored
//!   DATABASE_URL=postgres://host:port cargo test -p ideapot-adapters --features pg --test pg_ledger -- --ignored
//!
//! Guard A: this file depends on `ideapot_adapters::pg::ledger` (not domain).
//! Domain types reach here through `ideapot_application` re-exports.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

mod support;

use std::collections::BTreeSet;

use sqlx::Row;
use support::start_pg_and_migrate;

use ideapot_adapters::pg::ledger::{
    make_pg_ledger, PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS,
};
use ideapot_application::{
    canonicalize,
    ports::{
        ledger::{LedgerReaderPort, LedgerWriteError, LedgerWriterPort},
        realtime::EventScope,
        PortError,
    },
    testkit::conformance::ledger::ledger_conformance_suite,
    CommentAdded, CommentVisibility, DomainEvent, LedgerPosition, RecordedDomainEvent,
};
use ideapot_kernel::{
    hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader},
    Decimal, Uuid,
};

// ── Test helpers ──────────────────────────────────────────────────────────────

fn make_test_event(
    stream_id: Uuid,
    comment_id: u64,
    event_id: u128,
    command_id: Uuid,
) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id,
        author_id: "test-user".to_owned(),
        body: format!("pg integration test comment {comment_id}"),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(event_id),
            causation_id: command_id,
            correlation_id: command_id,
            actor: Actor {
                kind: ActorKind::Human,
                id: "test-user".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id,
            payload,
        },
        event,
    }
}

// ── D32 conformance suite via real Pg ─────────────────────────────────────────

/// Run the D32 conformance suite against the real Postgres adapter.
/// Prerequisite: DATABASE_URL (role with CREATEDB) or Docker.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_conformance_suite() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool);
    ledger_conformance_suite(&writer, &reader).await;
}

// ── Real UNIQUE constraint idempotency ────────────────────────────────────────

/// Real `(stream_id, command_id)` dedup via UNIQUE constraint on processed_commands.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_real_unique_constraint_dedup() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool);

    let stream_id = Uuid::new_v4();
    let command_id = Uuid::new_v4();
    let event = make_test_event(stream_id, 1, 1001, command_id);

    // First append succeeds.
    writer
        .append(stream_id, command_id, 0, vec![event.clone().into()])
        .await
        .expect("first append must succeed");

    // Second append with same command_id — DB UNIQUE constraint fires.
    let event2 = make_test_event(stream_id, 2, 1002, command_id);
    let result = writer
        .append(stream_id, command_id, 1, vec![event2.into()])
        .await;
    assert!(
        matches!(result, Err(LedgerWriteError::DuplicateCommand { .. })),
        "expected DuplicateCommand, got {result:?}"
    );
}

// ── Hash-chain verification ────────────────────────────────────────────────────

/// Hash-chain columns are populated correctly and verifiable.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_hash_chain_columns_correct() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());

    let stream_id = Uuid::new_v4();
    let cmd1 = Uuid::new_v4();
    let event1 = make_test_event(stream_id, 1, 1001, cmd1);
    let expected_hash1 = event_hash(&genesis_prev_hash(), &event1.header);

    writer
        .append(stream_id, cmd1, 0, vec![event1.clone().into()])
        .await
        .expect("append must succeed");

    // Read back the stored hashes via raw SQL.
    let row = sqlx::query(
        "SELECT event_hash, prev_hash FROM events WHERE stream_id = $1 ORDER BY stream_version",
    )
    .bind(stream_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("fetch hash row");

    let stored_event_hash: Vec<u8> = row.try_get("event_hash").expect("event_hash column");
    let stored_prev_hash: Vec<u8> = row.try_get("prev_hash").expect("prev_hash column");

    assert_eq!(
        stored_event_hash,
        expected_hash1.as_bytes().as_slice(),
        "event_hash must match kernel::event_hash(genesis, header)"
    );
    assert_eq!(
        stored_prev_hash,
        genesis_prev_hash().as_bytes().as_slice(),
        "prev_hash for genesis event must be 32 zero bytes"
    );
}

/// Story 2.3: identifier columns are stored as canonical lowercase-hyphen
/// UUID TEXT (AD-2/AD-12), not native `uuid` — matching the Turso TEXT form.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_uuid_identity_columns_are_canonical_text() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());

    let stream_id = Uuid::new_v4();
    let command_id = Uuid::new_v4();
    let event = make_test_event(stream_id, 1, 1001, command_id);
    writer
        .append(stream_id, command_id, 0, vec![event.into()])
        .await
        .expect("append must succeed");

    // Column format: every converted identifier column is TEXT.
    let typed: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name || '.' || column_name, data_type FROM information_schema.columns \
         WHERE table_schema = 'public' AND column_name IN \
               ('stream_id', 'command_id', 'account_id', 'topic_id', 'content_id') \
         GROUP BY table_name, column_name, data_type",
    )
    .fetch_all(&pool)
    .await
    .expect("inspect identifier column types");
    assert!(!typed.is_empty(), "expected identifier columns to inspect");
    for (column, data_type) in &typed {
        assert_eq!(data_type, "text", "{column} must be TEXT, got {data_type}");
    }

    // Stored values: canonical lowercase-hyphen UUID text, byte-identical to
    // the bound value, and the roundtrip read reconstructs the same header.
    let stored: (String, String) =
        sqlx::query_as("SELECT stream_id, command_id FROM events WHERE stream_id = $1")
            .bind(stream_id.to_string())
            .fetch_one(&pool)
            .await
            .expect("stored identity row");
    assert_eq!(stored.0, stream_id.to_string());
    assert_eq!(stored.1, command_id.to_string());
    let canonical: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM events \
         WHERE stream_id !~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' \
            OR command_id !~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' \
            OR event_id !~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'",
    )
    .fetch_one(&pool)
    .await
    .expect("canonical form scan");
    assert_eq!(
        canonical, 0,
        "every stored identity must be canonical UUID text"
    );

    let replayed = reader.load_events(stream_id).await.expect("replay");
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].header.stream_id, stream_id);
    assert_eq!(replayed[0].header.causation_id, command_id);
}

/// Story 2.3: storage corruption with noncanonical UUID text (uppercase,
/// unhyphenated, braced, URN) is rejected on read — never silently normalized.
/// The adapter itself always writes canonical text (typed `Uuid` bound via
/// `to_string`), so this class of stored bytes is only reachable via raw SQL
/// corruption; the test plants it with raw SQL and asserts the loud failure.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_rejects_noncanonical_stored_uuid_text() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());

    let stream_id = Uuid::new_v4();
    let event = make_test_event(stream_id, 1, 1001, Uuid::new_v4());
    writer
        .append(stream_id, Uuid::new_v4(), 0, vec![event.into()])
        .await
        .expect("append must succeed");

    // Plant corrupt storage: uppercase (noncanonical) stream_id text.
    sqlx::query("UPDATE events SET stream_id = upper(stream_id)")
        .execute(&pool)
        .await
        .expect("corrupt stored stream_id via raw SQL");

    // Exact-match reads bind canonical text and simply miss the row.
    let missed = reader
        .load_events(stream_id)
        .await
        .expect("exact-match read must not fail");
    assert!(missed.is_empty());

    // Global replay decodes stored text and MUST reject it loudly.
    let replay = reader
        .load_events_after_global(LedgerPosition(0), &EventScope::All)
        .await;
    match replay {
        Err(PortError::Unavailable(message)) => {
            assert!(
                message.contains("stream_id"),
                "expected stream_id decode error, got: {message}"
            );
        }
        other => panic!("expected PortError::Unavailable, got {other:?}"),
    }
}

/// Story 2.3 / migration 0014: the nine UUID-dependent foreign keys dropped
/// for the uuid→TEXT conversion are restored on TEXT columns and validated,
/// and referential integrity still rejects orphan children.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_migration_0014_restores_uuid_foreign_keys() {
    let (_container, pool) = start_pg_and_migrate().await;

    let restored = [
        "auth_sessions_account_id_fkey",
        "topic_list_projection_owner_id_fkey",
        "ai_session_projection_owner_id_fkey",
        "data_processing_approval_approver_id_fkey",
        "topic_member_projection_topic_id_fkey",
        "topic_member_projection_member_id_fkey",
        "topic_related_projection_topic_id_fkey",
        "topic_related_projection_member_id_fkey",
        "topic_access_version_projection_topic_id_fkey",
    ];

    // Every restored FK exists on public tables, its referencing column is
    // TEXT, and the constraint is validated.
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT tc.constraint_name, kcu.column_name, cols.data_type \
         FROM information_schema.table_constraints tc \
         JOIN information_schema.key_column_usage kcu \
              ON kcu.constraint_schema = tc.constraint_schema \
             AND kcu.constraint_name = tc.constraint_name \
         JOIN information_schema.columns cols \
              ON cols.table_schema = tc.constraint_schema \
             AND cols.table_name = tc.table_name \
             AND cols.column_name = kcu.column_name \
         WHERE tc.constraint_schema = 'public' AND tc.constraint_type = 'FOREIGN KEY' \
           AND tc.constraint_name = ANY($1)",
    )
    .bind(&restored[..])
    .fetch_all(&pool)
    .await
    .expect("inspect restored foreign keys");
    assert_eq!(
        rows.len(),
        9,
        "expected exactly the nine restored UUID FKs, got {rows:?}"
    );
    for (constraint, column, data_type) in &rows {
        assert!(
            restored.contains(&constraint.as_str()),
            "unexpected constraint {constraint}"
        );
        assert_eq!(
            data_type, "text",
            "{constraint} column {column} must be TEXT, got {data_type}"
        );
    }

    // Referential integrity is live: an orphan child referencing a
    // nonexistent parent topic is rejected (SQLSTATE 23503).
    let orphan = orphan_insert_rejected(&pool).await;
    assert!(
        orphan,
        "orphan topic_access_version_projection insert must be rejected"
    );
}

async fn orphan_insert_rejected(pool: &sqlx::PgPool) -> bool {
    let result = sqlx::query(
        "INSERT INTO topic_access_version_projection \
             (topic_id, stream_version, ledger_position) \
         VALUES ($1, 1, 1)",
    )
    .bind(Uuid::new_v4().to_string())
    .execute(pool)
    .await;
    match result {
        Ok(_) => false,
        Err(error) => {
            error
                .as_database_error()
                .and_then(|db| db.code())
                .as_deref()
                == Some("23503")
        }
    }
}

/// Second event in a stream: prev_hash = first event's event_hash.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_hash_chain_links_second_event() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());

    let stream_id = Uuid::new_v4();

    let cmd1 = Uuid::new_v4();
    let event1 = make_test_event(stream_id, 1, 1001, cmd1);
    let hash1 = event_hash(&genesis_prev_hash(), &event1.header);
    writer
        .append(stream_id, cmd1, 0, vec![event1.into()])
        .await
        .unwrap();

    let cmd2 = Uuid::new_v4();
    let event2 = make_test_event(stream_id, 2, 1002, cmd2);
    writer
        .append(stream_id, cmd2, 1, vec![event2.into()])
        .await
        .unwrap();

    // Second row: prev_hash must equal first event's event_hash.
    let row = sqlx::query(
        "SELECT prev_hash FROM events WHERE stream_id = $1 ORDER BY stream_version DESC LIMIT 1",
    )
    .bind(stream_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();

    let stored_prev: Vec<u8> = row.try_get("prev_hash").unwrap();
    assert_eq!(
        stored_prev,
        hash1.as_bytes().as_slice(),
        "second event's prev_hash must equal first event's event_hash"
    );
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_global_replay_is_scoped_commit_safe_and_allows_sequence_holes() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());
    let stream_a = Uuid::new_v4();
    let stream_b = Uuid::new_v4();

    let first = writer
        .append(
            stream_a,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_a, 1, 1_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("first append");
    writer
        .append(
            stream_b,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_b, 2, 2_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("interleaved append");
    let second = writer
        .append(
            stream_a,
            Uuid::new_v4(),
            1,
            vec![make_test_event(stream_a, 3, 1_002, Uuid::new_v4()).into()],
        )
        .await
        .expect("second stream-a append");

    let skipped_sequence: i64 = sqlx::query_scalar("SELECT nextval('events_sequence_number_seq')")
        .fetch_one(&pool)
        .await
        .expect("reserve legal BIGSERIAL hole");
    let third = writer
        .append(
            stream_a,
            Uuid::new_v4(),
            2,
            vec![make_test_event(stream_a, 4, 1_003, Uuid::new_v4()).into()],
        )
        .await
        .expect("third stream-a append");

    assert_eq!(first.sequence_numbers, vec![1]);
    assert_eq!(second.sequence_numbers, vec![3]);
    assert_eq!(skipped_sequence, 4);
    assert_eq!(third.sequence_numbers, vec![5]);

    let scope = EventScope::Streams(BTreeSet::from([stream_a]));
    let batch = reader
        .load_events_after_global(ideapot_application::LedgerPosition(1), &scope)
        .await
        .expect("global replay");
    assert_eq!(
        batch
            .events
            .iter()
            .map(|event| event.cursor.get())
            .collect::<Vec<_>>(),
        vec![3, 5]
    );
    assert_eq!(
        batch
            .events
            .iter()
            .map(|event| event.recorded.header.event_id)
            .collect::<Vec<_>>(),
        vec![Uuid::from_u128(1_002), Uuid::from_u128(1_003)]
    );
    assert_eq!(batch.validate_gap_free(), Ok(()));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_global_replay_heads_are_bounded_to_streams_changed_after_the_cursor() {
    use ideapot_application::{ports::realtime::REPLAY_PAGE_LIMIT, LedgerPosition};
    let (_database, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());
    let active = Uuid::new_v4();
    for index in 0..REPLAY_PAGE_LIMIT + 3 {
        let stream = if index == 0 { active } else { Uuid::new_v4() };
        writer
            .append(
                stream,
                Uuid::new_v4(),
                0,
                vec![make_test_event(stream, index as u64, index as u128, Uuid::new_v4()).into()],
            )
            .await
            .unwrap();
    }
    let head: i64 = sqlx::query_scalar("SELECT MAX(sequence_number) FROM events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let after = LedgerPosition(head as u64);
    let idle = reader
        .load_events_after_global(after, &EventScope::All)
        .await
        .unwrap();
    assert!(idle.events.is_empty());
    assert!(idle.stream_versions_before.is_empty());
    assert!(idle.stream_versions_at_watermark.is_empty());
    idle.validate_gap_free().unwrap();

    let new_stream = Uuid::new_v4();
    for (stream, version) in [(active, 1), (new_stream, 0)] {
        writer
            .append(
                stream,
                Uuid::new_v4(),
                version,
                vec![make_test_event(stream, 1000, 1000, Uuid::new_v4()).into()],
            )
            .await
            .unwrap();
    }
    let mut page = reader
        .load_events_after_global(after, &EventScope::All)
        .await
        .unwrap();
    assert_eq!(page.events.len(), 2);
    assert_eq!(page.stream_versions_before, [(active, 1)].into());
    assert_eq!(
        page.stream_versions_at_watermark,
        [(active, 2), (new_stream, 1)].into()
    );
    page.validate_gap_free().unwrap();
    page.events.pop();
    assert!(
        page.validate_gap_free().is_err(),
        "an entirely omitted stream must still be detected"
    );
}

// ── Durable-identity migration (story 2.2) ───────────────────────────────────

/// Rewrite a normally-appended row into the exact shape a pre-2.2 writer left
/// behind: identity columns NULL, `metadata.event_id` numeric (late legacy) or
/// stripped (early legacy), placeholder hash chain — the migration under test
/// must recompute all of it.
async fn regress_to_legacy_row(
    pool: &sqlx::PgPool,
    stream_id: Uuid,
    stream_version: i64,
    metadata_event_id: Option<i64>,
) {
    let metadata = match metadata_event_id {
        Some(id) => format!("jsonb_set(metadata - 'causation_id' - 'correlation_id', '{{event_id}}', to_jsonb({id}::bigint))"),
        None => "metadata - 'event_id' - 'causation_id' - 'correlation_id'".to_string(),
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE events SET event_id = NULL, causation_id = NULL, correlation_id = NULL, \
                metadata = {metadata}, event_hash = $1, prev_hash = $1 \
         WHERE stream_id = $2 AND stream_version = {stream_version}",
    )))
    .bind([0u8; 32].as_slice())
    .bind(stream_id.to_string())
    .execute(pool)
    .await
    .expect("regress row to legacy shape");
}

/// Story 2.2 one-shot backfill: legacy u64 ids map to deterministic v5 UUIDs,
/// the envelope is filled from the row's command_id, the per-stream hash chain
/// is recomputed under the new encoding, and a rerun changes nothing.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_durable_identity_migration_backfills_legacy_rows() {
    use ideapot_adapters::{legacy_identity::legacy_event_uuid, pg::migrate::migrate};

    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());
    let stream = Uuid::new_v4();
    let command_v0 = Uuid::new_v4();
    let command_v1 = Uuid::new_v4();

    writer
        .append(
            stream,
            command_v0,
            0,
            vec![make_test_event(stream, 1, 1001, command_v0).into()],
        )
        .await
        .expect("seed row 0");
    writer
        .append(
            stream,
            command_v1,
            1,
            vec![make_test_event(stream, 2, 1002, command_v1).into()],
        )
        .await
        .expect("seed row 1");
    // Row 0 keeps a numeric metadata.event_id (late legacy); row 1 has none, so
    // the migration must fall back to its stream_version.
    regress_to_legacy_row(&pool, stream, 1, Some(1001)).await;
    regress_to_legacy_row(&pool, stream, 2, None).await;

    migrate(&pool).await.expect("durable-identity migration");

    let (_writer, reader) = make_pg_ledger(pool.clone());
    let events = reader.load_events(stream).await.expect("load_events");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].header.event_id, legacy_event_uuid(stream, 1001));
    assert_eq!(events[0].header.causation_id, command_v0);
    assert_eq!(events[0].header.correlation_id, command_v0);
    assert_eq!(events[1].header.event_id, legacy_event_uuid(stream, 2));
    assert_eq!(events[1].header.causation_id, command_v1);
    assert_eq!(events[1].header.correlation_id, command_v1);

    // The stored chain was recomputed under the new encoding, link by link, and
    // the metadata copy is the text form of the column value.
    let mut prev = genesis_prev_hash();
    for (version, event) in events.iter().enumerate() {
        let row = sqlx::query(
            "SELECT event_hash, prev_hash, metadata->>'event_id' AS metadata_event_id \
             FROM events WHERE stream_id = $1 AND stream_version = $2",
        )
        .bind(stream.to_string())
        .bind(version as i64 + 1)
        .fetch_one(&pool)
        .await
        .expect("select stored row");
        let stored_hash: Vec<u8> = row.get("event_hash");
        let stored_prev: Vec<u8> = row.get("prev_hash");
        let metadata_event_id: String = row.get("metadata_event_id");
        let expected = event_hash(&prev, &event.header);
        assert_eq!(stored_hash.as_slice(), expected.as_bytes().as_slice());
        assert_eq!(stored_prev.as_slice(), prev.as_bytes().as_slice());
        assert_eq!(metadata_event_id, event.header.event_id.to_string());
        prev = expected;
    }

    // Idempotence: a rerun changes nothing.
    let snapshot = "SELECT stream_version, event_id::text, event_hash FROM events \
         WHERE stream_id = $1 ORDER BY stream_version";
    let map_row = |row: sqlx::postgres::PgRow| -> (i64, String, Vec<u8>) {
        (row.get(0), row.get(1), row.get(2))
    };
    let before: Vec<(i64, String, Vec<u8>)> = sqlx::query(snapshot)
        .bind(stream.to_string())
        .map(map_row)
        .fetch_all(&pool)
        .await
        .expect("snapshot before rerun");
    migrate(&pool)
        .await
        .expect("migration rerun must be idempotent");
    let after: Vec<(i64, String, Vec<u8>)> = sqlx::query(snapshot)
        .bind(stream.to_string())
        .map(map_row)
        .fetch_all(&pool)
        .await
        .expect("snapshot after rerun");
    assert_eq!(before, after);
}

/// A legacy `metadata.event_id` that is not numeric is real corruption: the
/// migration fails loudly instead of silently remapping.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_durable_identity_migration_fails_loudly_on_malformed_metadata() {
    use ideapot_adapters::pg::migrate::migrate;

    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());
    let stream = Uuid::new_v4();
    writer
        .append(
            stream,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream, 1, 1, Uuid::new_v4()).into()],
        )
        .await
        .expect("seed row");
    sqlx::query(
        "UPDATE events SET event_id = NULL, causation_id = NULL, correlation_id = NULL, \
                metadata = jsonb_set(metadata, '{event_id}', '\"not-a-number\"') \
         WHERE stream_id = $1",
    )
    .bind(stream.to_string())
    .execute(&pool)
    .await
    .expect("corrupt legacy metadata");

    let result = migrate(&pool).await;
    assert!(
        result.is_err(),
        "malformed legacy metadata.event_id must fail the migration, got {result:?}"
    );
}

// ── Advisory barrier commit-safe replay ───────────────────────────────────────

/// The advisory barrier serializes replay with sequence allocation: while
/// the barrier is held by a writer, a concurrent replay reader cannot
/// derive its watermark. This test verifies:
///
/// 1. The barrier is actually acquired by the adapter (pg_try_advisory_xact_lock
///    returns false from another connection while a writer's barrier is held).
/// 2. Once released, the reader produces a commit-safe watermark that does
///    not advance past a missing committed predecessor.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_advisory_barrier_serializes_replay_against_writer() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());
    let stream_a = Uuid::new_v4();

    // Commit seq=1.
    writer
        .append(
            stream_a,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_a, 1, 1_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("seq=1");

    // Hold the advisory barrier in an open raw transaction, simulating an
    // in-flight writer that has not committed yet.
    let mut hold_tx = pool.begin().await.expect("begin hold tx");
    sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
        .bind(PG_ADVISORY_LEDGER_NS)
        .bind(PG_ADVISORY_LEDGER_BARRIER)
        .execute(&mut *hold_tx)
        .await
        .expect("acquire advisory barrier");

    // While the barrier is held, no other transaction can acquire it — a
    // concurrent replay reader would block here, proving its watermark
    // cannot be derived until the in-flight writer commits.
    let would_block: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1, $2)")
        .bind(PG_ADVISORY_LEDGER_NS)
        .bind(PG_ADVISORY_LEDGER_BARRIER)
        .fetch_one(&pool)
        .await
        .expect("try advisory lock");
    assert!(
        !would_block,
        "advisory barrier must be held; a concurrent replay would block"
    );

    // Release the barrier (simulating the writer's commit).
    hold_tx.commit().await.expect("release barrier");

    // The reader can now proceed. Its watermark is commit-safe: every
    // sequence_number <= watermark is from a committed transaction. The
    // reader does not advance past a missing committed predecessor.
    let batch = reader
        .load_events_after_global(ideapot_application::LedgerPosition(0), &EventScope::All)
        .await
        .expect("global replay");

    assert_eq!(batch.events.len(), 1);
    assert_eq!(
        batch.events[0].cursor,
        ideapot_application::LedgerPosition(1)
    );
    assert_eq!(batch.watermark, ideapot_application::LedgerPosition(1));
    assert_eq!(batch.validate_gap_free(), Ok(()));
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn global_reader_rejects_position_outside_bigint_range() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (_, reader) = make_pg_ledger(pool);
    let result = reader
        .load_events_after_global(
            ideapot_application::LedgerPosition(u64::MAX),
            &EventScope::All,
        )
        .await;
    assert!(matches!(
        result,
        Err(ideapot_application::PortError::Unavailable(_))
    ));
}

// ── Durable-identity migration review patch (genuine legacy shapes) ─────────

/// Pre-patch canonical encoders, byte-for-byte: the frozen codec format with
/// the OLD UUID encoding (`u` + ASCII decimal of the u128). Used to build
/// genuine legacy payloads that the migration must re-encode.
mod legacy_canonical {
    use ideapot_kernel::Uuid;

    fn put_len(out: &mut Vec<u8>, len: usize) {
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }

    fn tagged(tag: u8, ascii: &str) -> Vec<u8> {
        let mut out = vec![tag];
        put_len(&mut out, ascii.len());
        out.extend_from_slice(ascii.as_bytes());
        out
    }

    pub fn string(value: &str) -> Vec<u8> {
        tagged(b's', value)
    }

    pub fn u64(value: u64) -> Vec<u8> {
        tagged(b'u', &value.to_string())
    }

    pub fn i64(value: i64) -> Vec<u8> {
        tagged(b'i', &value.to_string())
    }

    pub fn uuid(value: Uuid) -> Vec<u8> {
        tagged(b'u', &value.as_u128().to_string())
    }

    pub fn content_ref(content_id: Uuid, version: u64) -> Vec<u8> {
        map(vec![
            ("content_id", uuid(content_id)),
            ("version", u64(version)),
        ])
    }

    pub fn map(mut fields: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
        fields.sort_by(|a, b| a.0.cmp(b.0));
        let mut out = vec![b'm'];
        put_len(&mut out, fields.len());
        for (key, value) in fields {
            put_len(&mut out, key.len());
            out.extend_from_slice(key.as_bytes());
            put_len(&mut out, value.len());
            out.extend_from_slice(&value);
        }
        out
    }

    pub fn array(items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![b'a'];
        put_len(&mut out, items.len());
        for item in items {
            put_len(&mut out, item.len());
            out.extend_from_slice(item);
        }
        out
    }

    pub fn root(inner: Vec<u8>) -> Vec<u8> {
        let mut out = vec![ideapot_kernel::canonical::CANONICAL_VERSION];
        out.extend_from_slice(&inner);
        out
    }
}

/// Insert a row exactly as the pre-2.2 writer would have: identity columns
/// NULL, numeric `metadata.event_id`, placeholder chain links, and a payload
/// canonicalized under the legacy numeric UUID encoding.
#[allow(clippy::disallowed_types)] // legacy metadata JSON is genuine fixture input
async fn insert_legacy_row(
    pool: &sqlx::PgPool,
    stream_id: Uuid,
    command_id: Uuid,
    stream_version: i64,
    event_type: &str,
    payload: &[u8],
    metadata: serde_json::Value,
) {
    sqlx::query(
        "INSERT INTO events (stream_id, stream_version, schema_version, event_type, command_id, \
                actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at) \
         VALUES ($1, $2, 1, $3, $4, 'Human', 'migration-test', $5, $6, $7, $7, \
                 to_timestamp($8::numeric / 1000.0))",
    )
    .bind(stream_id.to_string())
    .bind(stream_version)
    .bind(event_type)
    .bind(command_id.to_string())
    .bind(payload)
    .bind(metadata)
    .bind([0u8; 32].as_slice())
    .bind(1_719_400_000_000i64)
    .execute(pool)
    .await
    .expect("insert genuine legacy row");
}

/// Genuine pre-patch `TopicOpened` and `AiSession::EvidenceUsed` rows: numeric
/// canonical UUID encodings in the payload and JSON-number `used_event_ids`
/// that no longer deserialize as `EventId = Uuid`. The migration must
/// reconstruct/upcast them, map the embedded event-id references, regenerate
/// payload + metadata, and recompute the chain so the read path verifies.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_durable_identity_migration_reencodes_genuine_legacy_payloads() {
    use ideapot_adapters::{legacy_identity::legacy_event_uuid, pg::migrate::migrate};
    use ideapot_application::{AiSessionEvent, ContentRef, TopicOpened};

    let (_container, pool) = start_pg_and_migrate().await;

    // ── Genuine legacy TopicOpened ─────────────────────────────────────────
    let topic_stream = Uuid::new_v4();
    let topic_command = Uuid::new_v4();
    let topic_id = Uuid::new_v4();
    let owner_id = Uuid::new_v4();
    let title = ContentRef {
        content_id: Uuid::new_v4(),
        version: 3,
    };
    let purpose = ContentRef {
        content_id: Uuid::new_v4(),
        version: 4,
    };
    let topic_opened = TopicOpened {
        schema_version: 1,
        topic_id,
        owner_id,
        title: title.clone(),
        purpose: purpose.clone(),
    };
    let legacy_topic_payload = legacy_canonical::root(legacy_canonical::map(vec![
        ("owner_id", legacy_canonical::uuid(owner_id)),
        (
            "purpose",
            legacy_canonical::content_ref(purpose.content_id, purpose.version),
        ),
        ("schema_version", legacy_canonical::u64(1)),
        (
            "title",
            legacy_canonical::content_ref(title.content_id, title.version),
        ),
        ("topic_id", legacy_canonical::uuid(topic_id)),
    ]));
    let mut topic_metadata = serde_json::json!({ "event": topic_opened });
    topic_metadata["event_id"] = serde_json::json!(5u64);
    insert_legacy_row(
        &pool,
        topic_stream,
        topic_command,
        1,
        "TopicOpened",
        &legacy_topic_payload,
        topic_metadata.clone(),
    )
    .await;
    // A second legacy source in ANOTHER stream carries legacy id 6, so both
    // evidence references resolve to events outside the session stream.
    let second_topic_stream = Uuid::new_v4();
    let mut second_topic_metadata = topic_metadata;
    second_topic_metadata["event_id"] = serde_json::json!(6u64);
    insert_legacy_row(
        &pool,
        second_topic_stream,
        Uuid::new_v4(),
        1,
        "TopicOpened",
        &legacy_topic_payload,
        second_topic_metadata,
    )
    .await;

    // ── Genuine legacy AiSession EvidenceUsed ─────────────────────────────
    let session_stream = Uuid::new_v4();
    let session_command = Uuid::new_v4();
    let output = ContentRef {
        content_id: Uuid::new_v4(),
        version: 7,
    };
    let recipient = Uuid::new_v4();
    let evidence_used = AiSessionEvent::EvidenceUsed {
        output_id: output.clone(),
        purpose: "answer-assembly".to_owned(),
        facilitation_mode: None,
        recipient_id: recipient,
        model_id: "test-model".to_owned(),
        assembly_version: "1".to_owned(),
        used_content: vec![],
        used_event_ids: vec![/* migrated below */],
        authorization_position: 12,
        excluded_count: 0,
        excluded_reason: String::new(),
    };
    let legacy_session_payload = legacy_canonical::root(legacy_canonical::map(vec![
        ("assembly_version", legacy_canonical::string("1")),
        ("authorization_position", legacy_canonical::i64(12)),
        ("event_type", legacy_canonical::string("EvidenceUsed")),
        ("excluded_count", legacy_canonical::u64(0)),
        ("excluded_reason", legacy_canonical::string("")),
        ("model_id", legacy_canonical::string("test-model")),
        (
            "output_id",
            legacy_canonical::content_ref(output.content_id, output.version),
        ),
        ("purpose", legacy_canonical::string("answer-assembly")),
        ("recipient_id", legacy_canonical::uuid(recipient)),
        ("used_content", legacy_canonical::array(&[])),
        (
            "used_event_ids",
            legacy_canonical::array(&[legacy_canonical::u64(5), legacy_canonical::u64(6)]),
        ),
    ]));
    let mut session_metadata = serde_json::json!({ "event": evidence_used });
    // Legacy wire form: used_event_ids are JSON numbers (pre-patch EventId = u64).
    session_metadata["event"]["EvidenceUsed"]["used_event_ids"] = serde_json::json!([5u64, 6u64]);
    session_metadata["event_id"] = serde_json::json!(7u64);
    insert_legacy_row(
        &pool,
        session_stream,
        session_command,
        1,
        "AiSession",
        &legacy_session_payload,
        session_metadata,
    )
    .await;

    migrate(&pool).await.expect("durable-identity migration");

    // TopicOpened: read path verifies re-encoded payload against metadata.
    let (_writer, reader) = make_pg_ledger(pool.clone());
    let topic_events = reader.load_events(topic_stream).await.expect("topic load");
    assert_eq!(topic_events.len(), 1);
    assert_eq!(
        topic_events[0].header.event_id,
        legacy_event_uuid(topic_stream, 5)
    );
    assert_eq!(
        topic_events[0].event,
        DomainEvent::TopicOpened(topic_opened.clone())
    );
    let stored_topic_payload: Vec<u8> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE stream_id = $1 AND stream_version = 1",
    )
    .bind(topic_stream.to_string())
    .fetch_one(&pool)
    .await
    .expect("topic payload");
    assert_eq!(
        stored_topic_payload,
        *canonicalize(&DomainEvent::TopicOpened(topic_opened)).as_bytes(),
        "legacy numeric-encoded payload must be replaced by the new encoding"
    );

    // EvidenceUsed: numeric used_event_ids mapped to v5 UUIDs, event readable.
    let session_events = reader
        .load_events(session_stream)
        .await
        .expect("session load");
    assert_eq!(session_events.len(), 1);
    assert_eq!(
        session_events[0].header.event_id,
        legacy_event_uuid(session_stream, 7)
    );
    let DomainEvent::AiSession(AiSessionEvent::EvidenceUsed { used_event_ids, .. }) =
        &session_events[0].event
    else {
        panic!("expected EvidenceUsed");
    };
    // References map through the ORIGINAL event's stream, not the session's.
    assert_eq!(
        *used_event_ids,
        vec![
            legacy_event_uuid(topic_stream, 5),
            legacy_event_uuid(second_topic_stream, 6)
        ]
    );
    let stored_session_payload: Vec<u8> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE stream_id = $1 AND stream_version = 1",
    )
    .bind(session_stream.to_string())
    .fetch_one(&pool)
    .await
    .expect("session payload");
    assert_eq!(
        stored_session_payload,
        *canonicalize(&session_events[0].event).as_bytes()
    );

    // Every migrated stream's chain restarts at genesis and recomputes link by
    // link from the decoded headers (load_events alone never checks hashes).
    for stream in [topic_stream, second_topic_stream, session_stream] {
        assert_stored_chain_verifies(&pool, stream).await;
    }
}

/// Walk a stream's stored `event_hash`/`prev_hash` from `genesis_prev_hash()`
/// against hashes recomputed from the decoded headers.
async fn assert_stored_chain_verifies(pool: &sqlx::PgPool, stream: Uuid) {
    let (_writer, reader) = make_pg_ledger(pool.clone());
    let events = reader.load_events(stream).await.expect("load_events");
    assert!(!events.is_empty(), "stream {stream} has events");
    let mut prev = genesis_prev_hash();
    for (version, event) in events.iter().enumerate() {
        let row = sqlx::query(
            "SELECT event_hash, prev_hash FROM events WHERE stream_id = $1 AND stream_version = $2",
        )
        .bind(stream.to_string())
        .bind(version as i64 + 1)
        .fetch_one(pool)
        .await
        .expect("select stored chain row");
        let stored_hash: Vec<u8> = row.get("event_hash");
        let stored_prev: Vec<u8> = row.get("prev_hash");
        let expected = event_hash(&prev, &event.header);
        assert_eq!(
            stored_prev.as_slice(),
            prev.as_bytes().as_slice(),
            "{stream}"
        );
        assert_eq!(
            stored_hash.as_slice(),
            expected.as_bytes().as_slice(),
            "{stream}"
        );
        prev = expected;
    }
}

/// Fresh databases complete migration with the identity constraints installed
/// even though there is nothing to backfill, and duplicate event ids are
/// rejected afterwards.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_durable_identity_migration_finalizes_constraints_on_fresh_database() {
    use ideapot_adapters::pg::migrate::migrate;

    let (_container, pool) = start_pg_and_migrate().await;
    migrate(&pool).await.expect("fresh-database migration");

    let nullable: Vec<(String, bool)> = sqlx::query(
        "SELECT a.attname, a.attnotnull FROM pg_attribute a \
         JOIN pg_class c ON a.attrelid = c.oid WHERE c.relname = 'events' \
           AND a.attname IN ('event_id', 'causation_id', 'correlation_id') \
         ORDER BY a.attname",
    )
    .map(|row: sqlx::postgres::PgRow| (row.get(0), row.get(1)))
    .fetch_all(&pool)
    .await
    .expect("constraint introspection");
    assert_eq!(nullable.len(), 3, "all three identity columns exist");
    for (name, not_null) in &nullable {
        assert!(not_null, "{name} must be NOT NULL on a fresh database");
    }

    let unique: bool = sqlx::query_scalar(
        "SELECT i.indisunique FROM pg_index i \
         JOIN pg_class c ON i.indexrelid = c.oid WHERE c.relname = 'idx_events_event_id'",
    )
    .fetch_one(&pool)
    .await
    .expect("index introspection");
    assert!(unique, "idx_events_event_id must be a unique index");

    // Duplicate event ids must now be rejected at write time.
    let (writer, _reader) = make_pg_ledger(pool.clone());
    let stream = Uuid::new_v4();
    let command = Uuid::new_v4();
    writer
        .append(
            stream,
            command,
            0,
            vec![make_test_event(stream, 1, 42, command).into()],
        )
        .await
        .expect("seed row");
    let existing: String = sqlx::query_scalar(
        "SELECT event_id FROM events WHERE stream_id = $1 AND stream_version = 1",
    )
    .bind(stream.to_string())
    .fetch_one(&pool)
    .await
    .expect("seed event_id");
    let duplicate = sqlx::query(
        "INSERT INTO events (stream_id, stream_version, event_type, command_id, \
                actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at, \
                event_id, causation_id, correlation_id) \
         VALUES ($1, 2, 'CommentAdded', $2, 'Human', 'dup', X'01', '{}', $3, $3, \
                 to_timestamp(1), $4, $4, $4)",
    )
    .bind(stream.to_string())
    .bind(command)
    .bind([0u8; 32].as_slice())
    .bind(existing)
    .execute(&pool)
    .await;
    assert!(
        duplicate.is_err(),
        "duplicate event_id must be rejected by the unique index"
    );
}

/// The backfill is one transaction: a mid-stream failure leaves NO partial
/// state behind and a rerun after fixing the data completes cleanly.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_durable_identity_migration_is_atomic_across_failure_and_restart() {
    use ideapot_adapters::{legacy_identity::legacy_event_uuid, pg::migrate::migrate};

    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());
    let stream = Uuid::new_v4();
    writer
        .append(
            stream,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream, 1, 21, Uuid::new_v4()).into()],
        )
        .await
        .expect("seed row 0");
    writer
        .append(
            stream,
            Uuid::new_v4(),
            1,
            vec![make_test_event(stream, 2, 22, Uuid::new_v4()).into()],
        )
        .await
        .expect("seed row 1");
    regress_to_legacy_row(&pool, stream, 1, Some(11)).await;
    regress_to_legacy_row(&pool, stream, 2, Some(12)).await;
    // Corrupt only the SECOND row so the failure happens after the first
    // row's UPDATE has executed inside the migration's transaction.
    sqlx::query(
        "UPDATE events SET metadata = jsonb_set(metadata, '{event_id}', '\"corrupt\"') \
         WHERE stream_id = $1 AND stream_version = 2",
    )
    .bind(stream.to_string())
    .execute(&pool)
    .await
    .expect("corrupt second row");

    let failed = migrate(&pool).await;
    assert!(failed.is_err(), "corrupted row must fail the migration");
    let untouched: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM events WHERE stream_id = $1 AND event_id IS NOT NULL")
            .bind(stream.to_string())
            .fetch_one(&pool)
            .await
            .expect("post-failure introspection");
    assert_eq!(
        untouched.0, 0,
        "failed migration must roll back the first row's rewrite too"
    );

    // Repair the corruption and rerun: the restart must succeed end to end.
    sqlx::query(
        "UPDATE events SET metadata = jsonb_set(metadata, '{event_id}', '12') \
         WHERE stream_id = $1 AND stream_version = 2",
    )
    .bind(stream.to_string())
    .execute(&pool)
    .await
    .expect("repair second row");
    migrate(&pool)
        .await
        .expect("migration restart after rollback");

    let (_writer, reader) = make_pg_ledger(pool.clone());
    let events = reader.load_events(stream).await.expect("load_events");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].header.event_id, legacy_event_uuid(stream, 11));
    assert_eq!(events[1].header.event_id, legacy_event_uuid(stream, 12));

    // The recomputed chain verifies link by link against stored hashes.
    let mut prev = genesis_prev_hash();
    for event in &events {
        let stored: Vec<u8> = sqlx::query_scalar(
            "SELECT event_hash FROM events WHERE stream_id = $1 AND event_id = $2::text",
        )
        .bind(stream.to_string())
        .bind(event.header.event_id.to_string())
        .fetch_one(&pool)
        .await
        .expect("stored hash");
        let expected = event_hash(&prev, &event.header);
        assert_eq!(stored.as_slice(), expected.as_bytes().as_slice());
        prev = expected;
    }
}

/// The backfill takes the SAME transaction-scoped ledger barrier the writers
/// use, BEFORE reading tails or selecting streams. A full migration-vs-append
/// interleaving is not deterministically observable from a test, so this pins
/// the ordering property instead: while a writer holds the barrier the
/// migration parks on an advisory lock (visible as a NOT-granted advisory
/// waiter in pg_locks scoped to this database) and cannot complete, and it
/// finishes as soon as the barrier is released.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_durable_identity_migration_waits_for_the_ledger_barrier() {
    use ideapot_adapters::pg::migrate::migrate;
    use tokio::time::{sleep, Duration};

    let (_container, pool) = start_pg_and_migrate().await;

    // Seed one legacy row so the backfill has real work to serialize.
    let (writer, _reader) = make_pg_ledger(pool.clone());
    let stream = Uuid::new_v4();
    writer
        .append(
            stream,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream, 1, 31, Uuid::new_v4()).into()],
        )
        .await
        .expect("seed row");
    regress_to_legacy_row(&pool, stream, 1, Some(31)).await;

    // Hold the writers' barrier exactly as PgLedgerWriter::append does.
    let mut hold_tx = pool.begin().await.expect("begin hold tx");
    sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
        .bind(PG_ADVISORY_LEDGER_NS)
        .bind(PG_ADVISORY_LEDGER_BARRIER)
        .execute(&mut *hold_tx)
        .await
        .expect("hold ledger barrier");

    // Run the migration concurrently with a probe that waits until some
    // session in THIS database is parked on an ungranted advisory lock. The
    // only contended advisory lock here is our barrier (MIGRATION_LOCK is
    // uncontended), so the waiter can only be the migration queueing behind
    // the writer — proof that it takes the barrier before doing any work.
    let migration = migrate(&pool);
    tokio::pin!(migration);
    let probe = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM pg_locks l \
                 JOIN pg_stat_activity a ON a.pid = l.pid \
                      AND a.datname = current_database() \
                 WHERE l.locktype = 'advisory' AND NOT l.granted",
            )
            .fetch_one(&pool)
            .await
            .expect("pg_locks probe");
            if waiting > 0 {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
    };
    tokio::select! {
        _ = &mut migration => {
            panic!("migration must not complete while a writer holds the ledger barrier");
        }
        _ = probe => {}
    }

    // Release the barrier (as the in-flight writer's commit would) and let
    // the parked migration finish.
    hold_tx.commit().await.expect("release barrier");
    let done = tokio::time::timeout(Duration::from_secs(30), &mut migration).await;
    assert!(
        matches!(done, Ok(Ok(()))),
        "migration must complete after the barrier is released"
    );
}

/// Legacy ids that repeat within one stream (possible pre-patch because only
/// (stream_id, stream_version) was unique) are disambiguated by stream
/// position up front — the migration never first discovers the collision at
/// unique-index creation.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_durable_identity_migration_disambiguates_repeated_legacy_ids() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());
    let stream = Uuid::new_v4();
    for version in 1u64..=3u64 {
        writer
            .append(
                stream,
                Uuid::new_v4(),
                version - 1,
                vec![
                    make_test_event(stream, version, u128::from(40 + version), Uuid::new_v4())
                        .into(),
                ],
            )
            .await
            .expect("seed row");
    }
    // Server restart + append could reuse numeric id 77; version 3 is unique.
    regress_to_legacy_row(&pool, stream, 1, Some(77)).await;
    regress_to_legacy_row(&pool, stream, 2, Some(77)).await;
    regress_to_legacy_row(&pool, stream, 3, Some(9)).await;

    ideapot_adapters::pg::migrate::migrate(&pool)
        .await
        .expect("collision-free migration");

    let (_writer, reader) = make_pg_ledger(pool.clone());
    let events = reader.load_events(stream).await.expect("load_events");
    assert_eq!(events.len(), 3);
    assert_eq!(
        events[0].header.event_id,
        ideapot_adapters::legacy_identity::legacy_event_uuid_at_position(stream, 77, 1)
    );
    assert_eq!(
        events[1].header.event_id,
        ideapot_adapters::legacy_identity::legacy_event_uuid_at_position(stream, 77, 2)
    );
    assert_eq!(
        events[2].header.event_id,
        ideapot_adapters::legacy_identity::legacy_event_uuid(stream, 9)
    );
    let distinct: std::collections::HashSet<_> =
        events.iter().map(|event| event.header.event_id).collect();
    assert_eq!(distinct.len(), 3, "ambiguous rows must map to distinct ids");
}

// ── Epic 2 retro A1/A2: source-stream references and membership receipts ────

/// Insert a genuine legacy `TopicOpened` row carrying `legacy_id` and return
/// its ledger sequence number.
async fn insert_legacy_topic_opened(
    pool: &sqlx::PgPool,
    stream_id: Uuid,
    command_id: Uuid,
    stream_version: i64,
    legacy_id: u64,
) -> i64 {
    use ideapot_application::{ContentRef, TopicOpened};
    let title = ContentRef {
        content_id: Uuid::new_v4(),
        version: 1,
    };
    let purpose = ContentRef {
        content_id: Uuid::new_v4(),
        version: 1,
    };
    let topic_id = Uuid::new_v4();
    let owner_id = Uuid::new_v4();
    let payload = legacy_canonical::root(legacy_canonical::map(vec![
        ("owner_id", legacy_canonical::uuid(owner_id)),
        (
            "purpose",
            legacy_canonical::content_ref(purpose.content_id, purpose.version),
        ),
        ("schema_version", legacy_canonical::u64(1)),
        (
            "title",
            legacy_canonical::content_ref(title.content_id, title.version),
        ),
        ("topic_id", legacy_canonical::uuid(topic_id)),
    ]));
    let mut metadata = serde_json::json!({ "event": TopicOpened {
        schema_version: 1,
        topic_id,
        owner_id,
        title,
        purpose,
    } });
    metadata["event_id"] = serde_json::json!(legacy_id);
    insert_legacy_row(
        pool,
        stream_id,
        command_id,
        stream_version,
        "TopicOpened",
        &payload,
        metadata,
    )
    .await;
    sqlx::query_scalar(
        "SELECT sequence_number FROM events WHERE stream_id = $1 AND stream_version = $2",
    )
    .bind(stream_id.to_string())
    .bind(stream_version)
    .fetch_one(pool)
    .await
    .expect("legacy topic sequence")
}

/// Insert a genuine legacy `EvidenceUsed` row referencing `references`.
async fn insert_legacy_evidence(
    pool: &sqlx::PgPool,
    stream_id: Uuid,
    command_id: Uuid,
    stream_version: i64,
    legacy_id: u64,
    references: &[u64],
) {
    use ideapot_application::{AiSessionEvent, ContentRef};
    let output = ContentRef {
        content_id: Uuid::new_v4(),
        version: 1,
    };
    let recipient = Uuid::new_v4();
    let payload = legacy_canonical::root(legacy_canonical::map(vec![
        ("assembly_version", legacy_canonical::string("1")),
        ("authorization_position", legacy_canonical::i64(1)),
        ("event_type", legacy_canonical::string("EvidenceUsed")),
        ("excluded_count", legacy_canonical::u64(0)),
        ("excluded_reason", legacy_canonical::string("")),
        ("model_id", legacy_canonical::string("test-model")),
        (
            "output_id",
            legacy_canonical::content_ref(output.content_id, output.version),
        ),
        ("purpose", legacy_canonical::string("answer-assembly")),
        ("recipient_id", legacy_canonical::uuid(recipient)),
        ("used_content", legacy_canonical::array(&[])),
        (
            "used_event_ids",
            legacy_canonical::array(
                &references
                    .iter()
                    .map(|id| legacy_canonical::u64(*id))
                    .collect::<Vec<_>>(),
            ),
        ),
    ]));
    let mut metadata = serde_json::json!({ "event": AiSessionEvent::EvidenceUsed {
        output_id: output,
        purpose: "answer-assembly".to_owned(),
        facilitation_mode: None,
        recipient_id: recipient,
        model_id: "test-model".to_owned(),
        assembly_version: "1".to_owned(),
        used_content: vec![],
        used_event_ids: vec![],
        authorization_position: 1,
        excluded_count: 0,
        excluded_reason: String::new(),
    } });
    metadata["event"]["EvidenceUsed"]["used_event_ids"] = serde_json::json!(references);
    metadata["event_id"] = serde_json::json!(legacy_id);
    insert_legacy_row(
        pool,
        stream_id,
        command_id,
        stream_version,
        "AiSession",
        &payload,
        metadata,
    )
    .await;
}

async fn evidence_references(pool: &sqlx::PgPool, stream_id: Uuid) -> Vec<Uuid> {
    use ideapot_application::AiSessionEvent;
    let (_writer, reader) = make_pg_ledger(pool.clone());
    let events = reader.load_events(stream_id).await.expect("session load");
    let DomainEvent::AiSession(AiSessionEvent::EvidenceUsed { used_event_ids, .. }) =
        &events[0].event
    else {
        panic!("expected EvidenceUsed");
    };
    used_event_ids.clone()
}

/// Full byte snapshot of every event row and receipt.
async fn ledger_bytes(
    pool: &sqlx::PgPool,
) -> Vec<(i64, Option<String>, Vec<u8>, String, Vec<u8>, Vec<u8>)> {
    sqlx::query(
        "SELECT sequence_number, event_id, payload, metadata::text, event_hash, prev_hash \
         FROM events ORDER BY sequence_number",
    )
    .map(|row: sqlx::postgres::PgRow| {
        (
            row.get(0),
            row.get(1),
            row.get(2),
            row.get(3),
            row.get(4),
            row.get(5),
        )
    })
    .fetch_all(pool)
    .await
    .expect("ledger snapshot")
}

async fn receipt_bytes(pool: &sqlx::PgPool) -> Vec<Vec<u8>> {
    sqlx::query_scalar(
        "SELECT result_bytes FROM command_idempotency ORDER BY principal_id, idempotency_key",
    )
    .fetch_all(pool)
    .await
    .expect("receipt snapshot")
}

/// A batch whose evidence references a LATER row of the same batch resolves to
/// that row; a later batch re-using the legacy id is not a candidate.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_legacy_references_resolve_same_batch_and_skip_later_batches() {
    use ideapot_adapters::{legacy_identity::legacy_event_uuid, pg::migrate::migrate};

    let (_container, pool) = start_pg_and_migrate().await;
    let batch = Uuid::new_v4();
    let session_stream = Uuid::new_v4();
    let answer_stream = Uuid::new_v4();
    let later_stream = Uuid::new_v4();
    insert_legacy_evidence(&pool, session_stream, batch, 1, 8, &[9]).await;
    insert_legacy_topic_opened(&pool, answer_stream, batch, 1, 9).await;
    insert_legacy_topic_opened(&pool, later_stream, Uuid::new_v4(), 1, 9).await;

    migrate(&pool).await.expect("durable-identity migration");

    assert_eq!(
        evidence_references(&pool, session_stream).await,
        vec![legacy_event_uuid(answer_stream, 9)]
    );
    for stream in [session_stream, answer_stream, later_stream] {
        assert_stored_chain_verifies(&pool, stream).await;
    }
}

/// An ambiguous reference (two earlier sources) and an unresolvable one (no
/// source) each fail the migration and leave every row untouched.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_legacy_ambiguous_or_unresolvable_references_roll_back() {
    use ideapot_adapters::pg::migrate::migrate;

    for references in [&[5u64][..], &[6u64][..]] {
        let (_container, pool) = start_pg_and_migrate().await;
        insert_legacy_topic_opened(&pool, Uuid::new_v4(), Uuid::new_v4(), 1, 5).await;
        insert_legacy_topic_opened(&pool, Uuid::new_v4(), Uuid::new_v4(), 1, 5).await;
        let session_stream = Uuid::new_v4();
        insert_legacy_evidence(&pool, session_stream, Uuid::new_v4(), 1, 7, references).await;
        let before = ledger_bytes(&pool).await;

        let error = migrate(&pool)
            .await
            .expect_err("unresolved legacy reference must fail the migration")
            .to_string();
        let expected = if references == [5] {
            "ambiguous"
        } else {
            "unresolvable"
        };
        assert!(error.contains(expected), "{error}");
        assert!(error.contains(&session_stream.to_string()), "{error}");
        assert_eq!(
            ledger_bytes(&pool).await,
            before,
            "migration must roll back"
        );
    }
}

#[allow(clippy::disallowed_types)] // legacy receipt JSON is genuine fixture input
async fn insert_membership_receipt(
    pool: &sqlx::PgPool,
    key: &ideapot_application::IdempotencyKey,
    digest: [u8; 32],
    result: &serde_json::Value,
    sequence: i64,
) {
    sqlx::query(
        "INSERT INTO command_idempotency (principal_id, command_type, scope_marker, \
                idempotency_key, request_digest, result_bytes, sequence_numbers, cursor_tokens) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(key.principal_id.to_string())
    .bind(&key.command_type)
    .bind(&key.scope_marker)
    .bind(key.key.to_string())
    .bind(digest.as_slice())
    .bind(serde_json::to_vec(result).unwrap())
    .bind(vec![sequence])
    .bind(vec![format!("pg:{sequence}")])
    .execute(pool)
    .await
    .expect("insert legacy receipt");
}

fn membership_key(topic_stream: Uuid) -> ideapot_application::IdempotencyKey {
    ideapot_application::IdempotencyKey {
        principal_id: Uuid::new_v4(),
        command_type: "TopicMember".to_owned(),
        scope_marker: topic_stream.to_string(),
        key: Uuid::new_v4(),
    }
}

/// A pre-patch TopicMember receipt with a numeric `event_id` is rewritten to
/// the committed event's durable UUID, replays through the commit port with
/// the same key/digest, and a rerun changes no event or receipt byte.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_legacy_membership_receipt_is_rewritten_and_replays() {
    use ideapot_adapters::{
        legacy_identity::legacy_event_uuid,
        pg::{migrate::migrate, topic_store::PgTopicStore},
    };
    use ideapot_application::{ports::CommitPort, MembershipResult};

    let (_container, pool) = start_pg_and_migrate().await;
    let topic_stream = Uuid::new_v4();
    let sequence = insert_legacy_topic_opened(&pool, topic_stream, Uuid::new_v4(), 1, 5).await;
    let key = membership_key(topic_stream);
    let member_id = Uuid::new_v4();
    let digest = [7u8; 32];
    insert_membership_receipt(
        &pool,
        &key,
        digest,
        &serde_json::json!({ "topic_id": topic_stream, "member_id": member_id, "event_id": 5 }),
        sequence,
    )
    .await;

    migrate(&pool).await.expect("durable-identity migration");

    let expected = MembershipResult {
        topic_id: topic_stream,
        member_id,
        event_id: legacy_event_uuid(topic_stream, 5),
    };
    assert_eq!(
        receipt_bytes(&pool).await,
        vec![serde_json::to_vec(&expected).unwrap()]
    );
    let store = PgTopicStore::new(pool.clone(), [3u8; 32]);
    let receipt = store
        .lookup_idempotent(&key, digest)
        .await
        .expect("replay lookup")
        .expect("receipt present");
    let replayed: MembershipResult =
        serde_json::from_slice(&receipt.result_bytes).expect("current MembershipResult");
    assert_eq!(replayed, expected);

    let (events, receipts) = (ledger_bytes(&pool).await, receipt_bytes(&pool).await);
    migrate(&pool).await.expect("rerun");
    assert_eq!(ledger_bytes(&pool).await, events, "rerun must be a no-op");
    assert_eq!(
        receipt_bytes(&pool).await,
        receipts,
        "rerun must be a no-op"
    );
}

/// On an already-migrated database (UUID events, numeric receipt) the
/// receipt is rewritten only when the event really carries the mapped legacy
/// id; a mismatching receipt fails and is left as it was.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_numeric_receipt_on_migrated_events_is_verified_then_rewritten() {
    use ideapot_adapters::{legacy_identity::legacy_event_uuid, pg::migrate::migrate};
    use ideapot_application::MembershipResult;

    let (_container, pool) = start_pg_and_migrate().await;
    let topic_stream = Uuid::new_v4();
    let sequence = insert_legacy_topic_opened(&pool, topic_stream, Uuid::new_v4(), 1, 5).await;
    migrate(&pool).await.expect("event migration");

    let member_id = Uuid::new_v4();
    let mismatch = membership_key(topic_stream);
    insert_membership_receipt(
        &pool,
        &mismatch,
        [1u8; 32],
        &serde_json::json!({ "topic_id": topic_stream, "member_id": member_id, "event_id": 6 }),
        sequence,
    )
    .await;
    let before = receipt_bytes(&pool).await;
    let error = migrate(&pool)
        .await
        .expect_err("mismatching receipt must fail")
        .to_string();
    assert!(error.contains("does not match"), "{error}");
    assert_eq!(receipt_bytes(&pool).await, before);

    sqlx::query("DELETE FROM command_idempotency WHERE idempotency_key = $1")
        .bind(mismatch.key.to_string())
        .execute(&pool)
        .await
        .expect("drop mismatching fixture");
    insert_membership_receipt(
        &pool,
        &membership_key(topic_stream),
        [2u8; 32],
        &serde_json::json!({ "topic_id": topic_stream, "member_id": member_id, "event_id": 5 }),
        sequence,
    )
    .await;
    migrate(&pool).await.expect("receipt migration");
    assert_eq!(
        receipt_bytes(&pool).await,
        vec![serde_json::to_vec(&MembershipResult {
            topic_id: topic_stream,
            member_id,
            event_id: legacy_event_uuid(topic_stream, 5),
        })
        .unwrap()]
    );
}
