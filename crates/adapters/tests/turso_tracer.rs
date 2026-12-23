// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_adapters::turso::{connect, migrate, TursoCommit};
use ideapot_application::{
    ports::{realtime::EventScope, CommitPort, ContentStorePort, LedgerReaderPort, PortError},
    AnchorReceiptRecorded, CommitBatch, ContentRef, ContentWrite, DomainEvent,
    ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, RecordedDomainEvent,
};
use ideapot_kernel::{
    canonical::Hash,
    hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader},
    LedgerPosition, Uuid,
};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc, time::Duration};

struct FileDb {
    path: PathBuf,
}
impl FileDb {
    async fn open() -> (Self, Arc<turso::Database>) {
        let path = std::env::temp_dir().join(format!("ideapot-turso-{}.db", Uuid::new_v4()));
        let database = Arc::new(
            turso::Builder::new_local(path.to_str().unwrap())
                .build()
                .await
                .unwrap(),
        );
        (Self { path }, database)
    }
}
impl Drop for FileDb {
    // The tracer cleans up its real temporary database files after each test.
    #[allow(clippy::disallowed_methods)]
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm", "-tshm", "-log"] {
            let path = PathBuf::from(format!("{}{suffix}", self.path.display()));
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => panic!("temporary database cleanup: {e}"),
            }
        }
        // The shared dev runtime keeps its command lock files beside the db.
        let locks = PathBuf::from(format!("{}.locks", self.path.display()));
        match std::fs::remove_dir_all(locks) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("temporary database cleanup: {e}"),
        }
    }
}
fn batch(stream: Uuid, version: u64, count: usize) -> CommitBatch {
    let events = (0..count)
        .map(|index| {
            let event = DomainEvent::AnchorReceiptRecorded(AnchorReceiptRecorded {
                anchor_kind: "test".into(),
                receipt: vec![index as u8],
                target_hash: Hash::from_bytes([7; 32]),
            });
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(u128::from(version) + index as u128 + 1),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: Uuid::new_v4().to_string(),
                    },
                    recorded_at: 1_792_800_000_123_456,
                    stream_id: stream,
                    payload: ideapot_application::canonicalize(&event),
                },
                event,
            }
        })
        .collect();
    CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: stream,
            version,
        }],
        events,
        content_writes: vec![ContentWrite {
            reference: ContentRef {
                content_id: Uuid::new_v4(),
                version: 1,
            },
            body: "original content".into(),
        }],
        attachment_writes: vec![],
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: Uuid::new_v4(),
                command_type: "Tracer".into(),
                scope_marker: stream.to_string(),
                key: Uuid::new_v4(),
            },
            request_digest: [5; 32],
            result_bytes: vec![0, 255, 1],
        },
    }
}
async fn scalar(connection: &turso::Connection, sql: &str) -> i64 {
    let mut rows = connection.query(sql, ()).await.unwrap();
    rows.next().await.unwrap().unwrap().get::<i64>(0).unwrap()
}

async fn hash_chain_rows(connection: &turso::Connection) -> Vec<(i64, Vec<u8>, Vec<u8>)> {
    let mut rows = connection
        .query(
            "SELECT sequence_number, event_hash, prev_hash FROM events ORDER BY sequence_number",
            (),
        )
        .await
        .unwrap();
    let mut out = Vec::new();
    while let Some(row) = rows.next().await.unwrap() {
        out.push((
            row.get::<i64>(0).unwrap(),
            row.get::<Vec<u8>>(1).unwrap(),
            row.get::<Vec<u8>>(2).unwrap(),
        ));
    }
    out
}
#[tokio::test]
async fn minimum_path_idempotency_and_atomic_conflicts() {
    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database.clone());
    let ledger = commit.ledger();
    let stream = Uuid::new_v4();
    let original = batch(stream, 0, 3);
    let receipt = commit.commit(original.clone()).await.unwrap();
    assert_eq!(receipt.result_bytes, original.idempotency.result_bytes);
    assert!(receipt
        .sequence_numbers
        .iter()
        .all(|p| *p > LedgerPosition::ZERO));
    assert!(receipt.sequence_numbers.windows(2).all(|p| p[0] < p[1]));
    assert_eq!(
        receipt.cursor_tokens.iter().collect::<BTreeSet<_>>().len(),
        3
    );
    assert!(receipt.cursor_tokens.iter().all(|token| !token.is_empty()));
    assert_eq!(ledger.load_events(stream).await.unwrap(), original.events);
    assert_eq!(
        ledger.load_events_from(stream, 1).await.unwrap(),
        original.events[1..]
    );
    assert_eq!(
        commit
            .get(&original.content_writes[0].reference)
            .await
            .unwrap(),
        Some(original.content_writes[0].body.clone())
    );
    let replay = ledger
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
        .await
        .unwrap();
    replay.validate_gap_free().unwrap();
    assert!(replay.watermark >= *receipt.sequence_numbers.last().unwrap());
    assert_eq!(
        commit
            .lookup_idempotent(
                &original.idempotency.key,
                original.idempotency.request_digest
            )
            .await
            .unwrap(),
        Some(receipt.clone())
    );
    assert_eq!(commit.commit(original.clone()).await.unwrap(), receipt);
    assert_eq!(ledger.load_events(stream).await.unwrap().len(), 3);
    assert_eq!(
        commit
            .lookup_idempotent(&original.idempotency.key, [6; 32])
            .await,
        Err(PortError::Conflict)
    );
    let mut different = original.clone();
    different.idempotency.request_digest = [6; 32];
    assert_eq!(commit.commit(different).await, Err(PortError::Conflict));
    let rejected = batch(stream, 0, 2);
    assert_eq!(
        commit.commit(rejected.clone()).await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        commit
            .get(&rejected.content_writes[0].reference)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        commit
            .lookup_idempotent(
                &rejected.idempotency.key,
                rejected.idempotency.request_digest
            )
            .await
            .unwrap(),
        None
    );
    let connection = connect(&database).unwrap();
    assert_eq!(scalar(&connection, "SELECT COUNT(*) FROM events").await, 3);
    assert_eq!(
        scalar(&connection, "SELECT COUNT(*) FROM topic_content").await,
        1
    );
    assert_eq!(
        scalar(&connection, "SELECT COUNT(*) FROM command_idempotency").await,
        1
    );
    // An error after staging content must roll back that content as well.
    connection.execute_batch("CREATE TRIGGER reject_event BEFORE INSERT ON events BEGIN SELECT RAISE(ABORT, 'injected event failure'); END;").await.unwrap();
    let failed = batch(stream, 3, 1);
    assert!(matches!(
        commit.commit(failed.clone()).await,
        Err(PortError::Unavailable(_))
    ));
    assert_eq!(
        commit
            .get(&failed.content_writes[0].reference)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        commit
            .lookup_idempotent(&failed.idempotency.key, [5; 32])
            .await
            .unwrap(),
        None
    );
    assert_eq!(scalar(&connection, "SELECT COUNT(*) FROM events").await, 3);
    println!("adapter: positive ordered positions, unique turso cursors, exact receipt replay, conflicts and atomic rollback verified");
}

#[tokio::test]
async fn stored_hash_chain_links_genesis_within_batch_and_across_commits() {
    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database.clone());
    let ledger = commit.ledger();
    let stream = Uuid::new_v4();
    let first = batch(stream, 0, 3);
    commit.commit(first.clone()).await.unwrap();
    let second = batch(stream, 3, 2);
    commit.commit(second.clone()).await.unwrap();
    let connection = connect(&database).unwrap();
    let rows = hash_chain_rows(&connection).await;
    assert_eq!(rows.len(), 5);
    assert!(rows.windows(2).all(|pair| pair[0].0 < pair[1].0));
    // Recompute the expected chain with the same public kernel function the
    // adapter writer uses (turso/commit.rs), which is practical here because
    // `kernel::hashchain::event_hash` is public and deterministic over the
    // original batch headers; exact equality is stronger than link-shape checks.
    let mut previous = genesis_prev_hash();
    for ((sequence, stored_hash, stored_prev), event) in
        rows.iter().zip(first.events.iter().chain(&second.events))
    {
        assert_eq!(
            stored_prev.as_slice(),
            previous.as_bytes(),
            "prev_hash at sequence {sequence} must link the preceding event"
        );
        let expected = event_hash(&previous, &event.header);
        assert_eq!(
            stored_hash.as_slice(),
            expected.as_bytes(),
            "event_hash at sequence {sequence} must match kernel::event_hash"
        );
        previous = expected;
    }
    assert_eq!(ledger.load_events(stream).await.unwrap().len(), 5);
    println!("adapter: stored hash chain verified from genesis through cross-commit continuation");
}

#[tokio::test]
async fn cursor_tokens_are_global_positions_disjoint_across_commits() {
    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database.clone());
    let stream = Uuid::new_v4();
    let first = batch(stream, 0, 3);
    let receipt_one = commit.commit(first.clone()).await.unwrap();
    let second = batch(stream, 3, 2);
    let receipt_two = commit.commit(second.clone()).await.unwrap();
    for (receipt, events) in [(&receipt_one, &first), (&receipt_two, &second)] {
        assert_eq!(receipt.cursor_tokens.len(), receipt.sequence_numbers.len());
        assert_eq!(receipt.cursor_tokens.len(), events.events.len());
        assert!(receipt.sequence_numbers.windows(2).all(|p| p[0] < p[1]));
        for (token, position) in receipt.cursor_tokens.iter().zip(&receipt.sequence_numbers) {
            assert_eq!(token, &format!("turso:{position}"));
        }
    }
    let tokens_one: BTreeSet<_> = receipt_one.cursor_tokens.iter().collect();
    let tokens_two: BTreeSet<_> = receipt_two.cursor_tokens.iter().collect();
    assert!(
        tokens_one.is_disjoint(&tokens_two),
        "cursor tokens must be global ledger positions, never batch-local indices"
    );
    assert!(
        *receipt_two.sequence_numbers.first().unwrap()
            > *receipt_one.sequence_numbers.last().unwrap()
    );
    println!("adapter: cursor tokens pin global positions and stay disjoint across commits");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_commits_and_replay_are_atomic() {
    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database.clone());
    let ledger = commit.ledger();
    let stream = Uuid::new_v4();
    let start = Arc::new(tokio::sync::Barrier::new(9));
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let commit = commit.clone();
        let start = start.clone();
        tasks.push(tokio::spawn(async move {
            start.wait().await;
            commit.commit(batch(stream, 0, 4)).await
        }));
    }
    start.wait().await;
    let mut successes = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => successes += 1,
            Err(error) => assert_eq!(error, PortError::Conflict),
        }
    }
    assert_eq!(successes, 1);
    let replay = ledger
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
        .await
        .unwrap();
    replay.validate_gap_free().unwrap();
    assert_eq!(replay.events.len(), 4);
    // Deterministic in-flight overlap: the test's own connection takes an
    // exclusive database lock before the writer starts, so the spawned writer
    // provably holds its open transaction (and the shared in-process barrier)
    // while the replay probes below run. Any replay that completes during that
    // window must still see a complete state; probes that cannot complete
    // queue behind the barrier, proving a replay attempt overlapped the
    // outstanding writer without relying on sleep-based timing.
    // Successful reads within this window are optional: the writer may take
    // the shared barrier first and legitimately queue every replay probe.
    let connection = connect(&database).unwrap();
    connection.execute_batch("BEGIN EXCLUSIVE;").await.unwrap();
    let next = batch(stream, 4, 100);
    let writer = tokio::spawn({
        let commit = commit.clone();
        async move { commit.commit(next).await.unwrap() }
    });
    let mut overlapped_replays = 0;
    for _ in 0..20 {
        let replay = ledger.load_events_after_global(LedgerPosition::ZERO, &EventScope::All);
        match tokio::time::timeout(Duration::from_millis(20), replay).await {
            Ok(replay) => {
                let replay = replay.unwrap();
                replay.validate_gap_free().unwrap();
                assert!(
                    matches!(replay.events.len(), 4 | 104),
                    "partial batch observed"
                );
            }
            Err(_elapsed) => {
                assert!(
                    !writer.is_finished(),
                    "replay stalled after the writer finished"
                );
                overlapped_replays += 1;
            }
        }
        tokio::task::yield_now().await;
    }
    assert!(
        overlapped_replays > 0,
        "no replay attempt overlapped the outstanding writer"
    );
    connection.execute_batch("ROLLBACK;").await.unwrap();
    let receipt = writer.await.unwrap();
    assert_eq!(receipt.sequence_numbers.len(), 100);
    let replay = ledger
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
        .await
        .unwrap();
    replay.validate_gap_free().unwrap();
    assert_eq!(replay.events.len(), 104);
    assert!(replay.watermark >= *receipt.sequence_numbers.last().unwrap());
    assert_eq!(ledger.load_events(stream).await.unwrap().len(), 104);
    println!("adapter concurrency: K=8 exactly one success, seven Conflict; concurrent replay observes only complete batches");
}
#[tokio::test]
async fn replay_pagination_and_scope() {
    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database);
    let ledger = commit.ledger();
    let stream = Uuid::new_v4();
    let other = Uuid::new_v4();
    commit.commit(batch(stream, 0, 260)).await.unwrap();
    commit.commit(batch(other, 0, 2)).await.unwrap();
    let first = ledger
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
        .await
        .unwrap();
    first.validate_gap_free().unwrap();
    assert_eq!(first.events.len(), 256);
    let second = ledger
        .load_events_after_global(first.watermark, &EventScope::All)
        .await
        .unwrap();
    second.validate_gap_free().unwrap();
    assert_eq!(second.events.len(), 6);
    let scope = EventScope::Streams(BTreeSet::from([other]));
    let scoped = ledger
        .load_events_after_global(LedgerPosition::ZERO, &scope)
        .await
        .unwrap();
    scoped.validate_gap_free().unwrap();
    assert_eq!(scoped.events.len(), 2);
    let empty = ledger
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::Streams(BTreeSet::new()))
        .await
        .unwrap();
    empty.validate_gap_free().unwrap();
    assert!(empty.events.is_empty());
}
#[tokio::test]
async fn engine_wal_contention_and_snapshot() {
    let (_file, database) = FileDb::open().await;
    let a = database.connect().unwrap();
    let b = database.connect().unwrap();
    a.busy_timeout(Duration::ZERO).unwrap();
    b.busy_timeout(Duration::ZERO).unwrap();
    a.execute_batch("CREATE TABLE probe(id INTEGER PRIMARY KEY, value INTEGER); INSERT INTO probe VALUES (1,0);").await.unwrap();
    a.execute("BEGIN IMMEDIATE", ()).await.unwrap();
    let error = b.execute("BEGIN IMMEDIATE", ()).await.unwrap_err();
    println!("WAL writer contention: {error:?}");
    assert!(matches!(error, turso::Error::Busy(_)));
    a.execute("ROLLBACK", ()).await.unwrap();
    a.execute("BEGIN DEFERRED", ()).await.unwrap();
    assert_eq!(scalar(&a, "SELECT value FROM probe WHERE id=1").await, 0);
    b.execute("UPDATE probe SET value=1 WHERE id=1", ())
        .await
        .unwrap();
    assert_eq!(scalar(&a, "SELECT value FROM probe WHERE id=1").await, 0);
    let error = a
        .execute("UPDATE probe SET value=2 WHERE id=1", ())
        .await
        .unwrap_err();
    println!("WAL stale snapshot promotion: {error:?}");
    assert!(matches!(error, turso::Error::BusySnapshot(_)));
    a.execute("ROLLBACK", ()).await.unwrap();
    assert_eq!(scalar(&a, "SELECT value FROM probe WHERE id=1").await, 1);
    println!("WAL snapshot: reader saw 0 across writer commit, then 1 after ending transaction");
}
#[tokio::test]
async fn engine_mvcc_nonoverlap_overlap_and_snapshot() {
    let (_file, database) = FileDb::open().await;
    let a = database.connect().unwrap();
    a.pragma_update("journal_mode", "'mvcc'").await.unwrap();
    a.execute_batch("CREATE TABLE probe(id INTEGER PRIMARY KEY, value INTEGER); INSERT INTO probe VALUES (1,0),(2,0);").await.unwrap();
    let b = database.connect().unwrap();
    a.execute("BEGIN CONCURRENT", ()).await.unwrap();
    b.execute("BEGIN CONCURRENT", ()).await.unwrap();
    a.execute("UPDATE probe SET value=1 WHERE id=1", ())
        .await
        .unwrap();
    b.execute("UPDATE probe SET value=2 WHERE id=2", ())
        .await
        .unwrap();
    a.execute("COMMIT", ()).await.unwrap();
    b.execute("COMMIT", ()).await.unwrap();
    assert_eq!(scalar(&a, "SELECT SUM(value) FROM probe").await, 3);
    println!("MVCC nonoverlapping BEGIN CONCURRENT writes: both committed");
    a.execute("BEGIN CONCURRENT", ()).await.unwrap();
    b.execute("BEGIN CONCURRENT", ()).await.unwrap();
    a.execute("UPDATE probe SET value=3 WHERE id=1", ())
        .await
        .unwrap();
    let overlap = b.execute("UPDATE probe SET value=4 WHERE id=1", ()).await;
    a.execute("COMMIT", ()).await.unwrap();
    let error = match overlap {
        Err(error) => error,
        Ok(_) => b.execute("COMMIT", ()).await.unwrap_err(),
    };
    println!("MVCC overlapping write: {error:?}");
    assert!(matches!(&error, turso::Error::Error(message) if message.contains("conflict")));
    // A write-write conflict aborts this engine transaction automatically.
    assert!(b.is_autocommit().unwrap());
    a.execute("BEGIN CONCURRENT", ()).await.unwrap();
    assert_eq!(scalar(&a, "SELECT value FROM probe WHERE id=1").await, 3);
    b.execute("UPDATE probe SET value=5 WHERE id=1", ())
        .await
        .unwrap();
    assert_eq!(scalar(&a, "SELECT value FROM probe WHERE id=1").await, 3);
    a.execute("COMMIT", ()).await.unwrap();
    assert_eq!(scalar(&a, "SELECT value FROM probe WHERE id=1").await, 5);
    println!("MVCC snapshot: reader saw 3 across writer commit, then 5 after ending transaction");
    a.execute("BEGIN CONCURRENT", ()).await.unwrap();
    let error = a
        .execute("CREATE TABLE forbidden(id INTEGER)", ())
        .await
        .unwrap_err();
    println!("MVCC in-transaction DDL: {error:?}");
    a.execute("ROLLBACK", ()).await.unwrap();
}

// Conformance inheritance (epic entry 5): the AD-2 topic-scoped guard and the
// stream → topic attribution table, pinned at the adapter level.
fn attributed_event(owner: Uuid, identity: u128, topic: Uuid) -> DomainEvent {
    DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
        schema_version: 1,
        material_id: Uuid::from_u128(identity + 21_000),
        topic_id: topic,
        title: ContentRef {
            content_id: Uuid::from_u128(identity + 20_000),
            version: 1,
        },
        body: ContentRef {
            content_id: Uuid::from_u128(identity + 20_001),
            version: 1,
        },
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: ideapot_application::MaterialAudience::TopicMembers,
        registered_by: owner,
        attachment: None,
        offline: None,
        connector: None,
    })
}

fn open_topic_batch(owner: Uuid, identity: u128, topic: Uuid) -> CommitBatch {
    let event = DomainEvent::TopicOpened(ideapot_application::decide_open_topic(
        ideapot_application::OpenTopic {
            topic_id: topic,
            owner_id: owner,
            title: ContentRef {
                content_id: Uuid::from_u128(identity + 20_000),
                version: 1,
            },
            purpose: ContentRef {
                content_id: Uuid::from_u128(identity + 20_001),
                version: 1,
            },
        },
    ));
    let mut candidate = batch(topic, 0, 1);
    candidate.events[0].header.payload = ideapot_application::canonicalize(&event);
    candidate.events[0].event = event;
    candidate
}

fn attributed_batch(
    owner: Uuid,
    identity: u128,
    topic: Uuid,
    stream: Uuid,
    version: u64,
) -> CommitBatch {
    let event = attributed_event(owner, identity, topic);
    let mut candidate = batch(stream, version, 1);
    candidate.events[0].header.payload = ideapot_application::canonicalize(&event);
    candidate.events[0].event = event;
    candidate
}

#[tokio::test]
async fn topic_guard_scopes_conflicts_and_keeps_first_attribution() {
    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database.clone());
    let owner = Uuid::from_u128(0x50);
    let topic_a = Uuid::from_u128(0x51);
    let topic_b = Uuid::from_u128(0x52);
    let shared = Uuid::from_u128(0x53);
    commit
        .commit(open_topic_batch(owner, 1, topic_a))
        .await
        .unwrap();
    let head = commit
        .commit(attributed_batch(owner, 2, topic_a, shared, 0))
        .await
        .unwrap()
        .sequence_numbers[0];
    // Current snapshot: fresh stream, guard at head — commits at head + 1.
    let mut current = attributed_batch(owner, 3, topic_a, Uuid::from_u128(0x54), 0);
    current.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard::for_topic(
        topic_a, head,
    ));
    assert_eq!(
        commit.commit(current).await.unwrap().sequence_numbers[0].0,
        head.0 + 1
    );
    // Stale snapshot: matching stream versions must still conflict on the
    // topic guard and leave no partial rows.
    let mut stale = attributed_batch(owner, 4, topic_a, Uuid::from_u128(0x55), 0);
    stale.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard::for_topic(
        topic_a, head,
    ));
    assert_eq!(commit.commit(stale.clone()).await, Err(PortError::Conflict));
    assert!(commit
        .ledger()
        .load_events(Uuid::from_u128(0x55))
        .await
        .unwrap()
        .is_empty());
    assert!(commit
        .lookup_idempotent(&stale.idempotency.key, stale.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());
    // A foreign topic guard ignores this history.
    let mut foreign = attributed_batch(owner, 5, topic_a, Uuid::from_u128(0x56), 0);
    foreign.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard::for_topic(
        topic_b,
        LedgerPosition::ZERO,
    ));
    commit.commit(foreign).await.unwrap();
    // First attribution wins: the shared stream keeps topic A even after an
    // unguarded topic B event, so only a topic B guard passes.
    let reassigned = commit
        .commit(attributed_batch(owner, 6, topic_b, shared, 1))
        .await
        .unwrap()
        .sequence_numbers[0];
    let mut guard_a = attributed_batch(owner, 7, topic_a, Uuid::from_u128(0x57), 0);
    guard_a.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard::for_topic(
        topic_a, head,
    ));
    assert_eq!(
        commit.commit(guard_a).await,
        Err(PortError::Conflict),
        "the stream keeps its first topic for the guard"
    );
    let mut guard_b = attributed_batch(owner, 8, topic_b, Uuid::from_u128(0x58), 0);
    guard_b.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard::for_topic(
        topic_b, head,
    ));
    commit.commit(guard_b).await.unwrap();
    let connection = connect(&database).unwrap();
    assert_eq!(
        scalar(
            &connection,
            &format!(
                "SELECT COUNT(*) FROM topic_workbench_stream_projection \
                 WHERE stream_id = '{}' AND topic_id = '{}'",
                shared, topic_a
            )
        )
        .await,
        1,
        "first attribution wins"
    );
    assert_eq!(
        scalar(
            &connection,
            &format!(
                "SELECT ledger_position FROM topic_workbench_stream_projection \
                 WHERE stream_id = '{}'",
                shared
            )
        )
        .await,
        i64::try_from(reassigned.0).unwrap(),
        "attribution ledger_position advances with later attributed events"
    );
    println!("adapter: topic guard scoped conflicts atomic; first attribution wins");
}
#[tokio::test]
async fn dev_runtime_command_guard_serializes_execution() {
    use ideapot_application::ports::CommitPort;

    let (file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let path = file.path.to_str().expect("utf-8 temp path").to_owned();
    let commit = TursoCommit::new_dev(database.clone(), &path).unwrap();
    let key = IdempotencyKey {
        principal_id: Uuid::new_v4(),
        command_type: "Tracer".into(),
        scope_marker: "dev-runtime".into(),
        key: Uuid::new_v4(),
    };
    let first = commit.acquire_command_guard(&key).await.unwrap();
    #[cfg(target_os = "linux")]
    {
        use std::{future::Future, task::Poll};
        let directory = std::fs::canonicalize(format!("{path}.locks")).unwrap();
        let open_locks = || {
            std::fs::read_dir("/proc/self/fd")
                .unwrap()
                .filter_map(Result::ok)
                .filter_map(|entry| std::fs::read_link(entry.path()).ok())
                .filter(|target| target.starts_with(&directory))
                .count()
        };
        assert_eq!(open_locks(), 1);
        let mut cancelled = Box::pin(commit.acquire_command_guard(&key));
        std::future::poll_fn(|cx| {
            assert!(cancelled.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        assert_eq!(open_locks(), 2, "waiting acquisition owns one descriptor");
        drop(cancelled);
        assert_eq!(
            open_locks(),
            1,
            "cancellation closes the waiting descriptor"
        );
    }
    // A second execution of the same command identity must wait: the dev
    // runtime shares the database across processes, so the guard is an OS
    // file lock rather than a process-local mutex map.
    let second = commit.acquire_command_guard(&key);
    assert!(
        tokio::time::timeout(Duration::from_millis(150), second)
            .await
            .is_err(),
        "duplicate execution must block while the guard is held"
    );
    drop(first);
    let guard = tokio::time::timeout(Duration::from_secs(5), commit.acquire_command_guard(&key))
        .await
        .expect("guard must be released when the holder drops")
        .unwrap();
    drop(guard);
    println!("adapter: dev-runtime command guard serializes duplicate execution");
}

#[tokio::test]
async fn runtime_receipt_cursors_use_the_shared_codec_and_replay_exact_tokens() {
    use ideapot_application::ports::CursorTokenPort;

    let (file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let path = file.path.to_str().expect("utf-8 temp path").to_owned();
    let codec = Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([9; 32]));
    let commit = TursoCommit::new_dev(database.clone(), &path)
        .unwrap()
        .with_cursor_codec(codec.clone());
    let stream = Uuid::new_v4();
    let original = batch(stream, 0, 2);
    let receipt = commit.commit(original.clone()).await.unwrap();
    for (token, position) in receipt.cursor_tokens.iter().zip(&receipt.sequence_numbers) {
        assert_eq!(codec.decode(token).as_ref().unwrap(), position);
    }
    // Reopen with a different encoder: replay must return persisted bytes,
    // never freshly encode the saved positions with the current configuration.
    drop(commit);
    drop(database);
    let database = Arc::new(turso::Builder::new_local(&path).build().await.unwrap());
    let reopened = TursoCommit::new_dev(database.clone(), &path)
        .unwrap()
        .with_cursor_codec(Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new(
            [10; 32],
        )));
    assert_eq!(
        reopened
            .lookup_idempotent(
                &original.idempotency.key,
                original.idempotency.request_digest
            )
            .await
            .unwrap(),
        Some(receipt.clone())
    );
    assert_eq!(reopened.commit(original).await.unwrap(), receipt);
    // The non-runtime composition keeps the conformance `turso:{position}` token.
    let plain = TursoCommit::new(database.clone());
    let conformance = plain.commit(batch(Uuid::new_v4(), 0, 1)).await.unwrap();
    assert_eq!(
        conformance.cursor_tokens,
        vec![format!("turso:{}", conformance.sequence_numbers[0].0)]
    );
    println!("adapter: runtime receipt cursors decode and replay exactly");
}

// Instrument only the port boundary: decisions, reads and commits remain the
// real workbench consumer over the shared file-backed runtime.
struct ObservedCommit {
    inner: TursoCommit,
    pause_empty_lookup: bool,
}
#[async_trait::async_trait]
impl CommitPort for ObservedCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn ideapot_application::ports::CommandExecutionGuard>, PortError> {
        println!("\nGUARD_ATTEMPT");
        let guard = self.inner.acquire_command_guard(key).await?;
        println!("GUARD_ACQUIRED");
        Ok(guard)
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<
        Box<dyn ideapot_application::ports::CommandExecutionGuard>,
        ideapot_application::ports::PortError,
    > {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        digest: [u8; 32],
    ) -> Result<Option<ideapot_application::CommitReceipt>, PortError> {
        let receipt = self.inner.lookup_idempotent(key, digest).await?;
        if receipt.is_none() && self.pause_empty_lookup {
            println!("LOOKUP_EMPTY");
            // This isolated child has no concurrent tasks: stdin is the
            // parent's explicit decision gate, not a scheduling delay.
            let mut line = String::new();
            assert!(std::io::stdin().read_line(&mut line).unwrap() > 0);
        }
        Ok(receipt)
    }
    async fn commit(
        &self,
        batch: CommitBatch,
    ) -> Result<ideapot_application::CommitReceipt, PortError> {
        self.inner.commit(batch).await
    }
}

#[tokio::test]
#[ignore = "child-process fixture, launched by the cross-process regression"]
async fn dev_runtime_workbench_child() {
    use ideapot_adapters::{
        cursor::ChaChaCursorToken,
        determinism::{SystemClock, UuidV7Id},
        turso::{open_dev_database, TursoTopicStore},
    };
    use ideapot_application::{
        handle_open_topic, services::workbench::handle_workbench, OpenTopicRequest, Principal,
    };
    use ideapot_wire::{WorkbenchActionWire, WorkbenchCommandWire};

    let path = std::env::var("IDEAPOT_GUARD_CHILD_DB").unwrap();
    let database = open_dev_database(&path).await.unwrap();
    let commit = TursoCommit::new_dev(database, &path)
        .unwrap()
        .with_cursor_codec(Arc::new(ChaChaCursorToken::from_env().unwrap()));
    let store = Arc::new(TursoTopicStore::new(commit.clone()).unwrap());
    let ids = UuidV7Id;
    let clock = SystemClock::default();
    let (owner, request): (Uuid, WorkbenchCommandWire) =
        if std::env::var_os("IDEAPOT_GUARD_CHILD_SETUP").is_some() {
            let owner = Uuid::new_v4();
            let principal = Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: owner.to_string(),
                },
            };
            let topic = handle_open_topic(
                &commit,
                &ids,
                &clock,
                &principal,
                OpenTopicRequest {
                    command_id: Uuid::new_v4(),
                    title: "Process-shared guard".into(),
                    purpose: "Initial purpose".into(),
                },
            )
            .await
            .unwrap();
            let request = WorkbenchCommandWire {
                command_id: Uuid::new_v4(),
                topic_id: topic.topic_id,
                action: WorkbenchActionWire::RevisePurpose {
                    purpose_version: 1,
                    purpose: "Revised purpose".into(),
                    reason: "Cross-process duplicate".into(),
                },
            };
            println!(
                "\nCONTEXT {}",
                serde_json::to_string(&(owner, request)).unwrap()
            );
            return;
        } else {
            serde_json::from_str(&std::env::var("IDEAPOT_GUARD_CHILD_CONTEXT").unwrap()).unwrap()
        };
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let observed = ObservedCommit {
        inner: commit,
        pause_empty_lookup: std::env::var_os("IDEAPOT_GUARD_CHILD_PAUSE").is_some(),
    };
    let result = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: &observed,
            reads: store.clone(),
            access: store,
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: &observed.inner,
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: &clock,
        },
        &principal,
        request,
    )
    .await
    .expect("duplicate must replay, not fail stale purpose_version validation");
    println!("RESULT {}", serde_json::to_string(&result).unwrap());
}

async fn child_line(
    lines: &mut tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
    prefix: &str,
) -> String {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let line = lines
                .next_line()
                .await
                .unwrap()
                .expect("child stdout closed");
            if line.starts_with(prefix) {
                return line;
            }
        }
    })
    .await
    .expect("child did not reach the expected command boundary")
}

fn workbench_child(path: &str) -> tokio::process::Command {
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "dev_runtime_workbench_child",
            "--ignored",
            "--nocapture",
        ])
        .env("IDEAPOT_GUARD_CHILD_DB", path)
        .env("CURSOR_KEY", hex::encode([9; 32]))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true);
    child
}

#[tokio::test]
async fn dev_runtime_duplicate_workbench_command_replays_across_processes() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let file = FileDb {
        path: std::env::temp_dir().join(format!("ideapot-turso-{}.db", Uuid::new_v4())),
    };
    let path = file.path.to_str().unwrap();
    #[cfg(unix)]
    let alias = FileDb {
        path: file.path.with_extension("alias.db"),
    };
    #[cfg(unix)]
    std::os::unix::fs::symlink(&file.path, &alias.path).unwrap();
    let database = ideapot_adapters::turso::open_dev_database(path)
        .await
        .unwrap();
    migrate(&database).await.unwrap();
    let mut setup = workbench_child(path)
        .env("IDEAPOT_GUARD_CHILD_SETUP", "1")
        .spawn()
        .unwrap();
    let mut setup_lines = tokio::io::BufReader::new(setup.stdout.take().unwrap()).lines();
    let context = child_line(&mut setup_lines, "CONTEXT ").await;
    assert!(setup.wait().await.unwrap().success());
    let context = context.strip_prefix("CONTEXT ").unwrap();
    let mut original = workbench_child(path)
        .env("IDEAPOT_GUARD_CHILD_CONTEXT", context)
        .env("IDEAPOT_GUARD_CHILD_PAUSE", "1")
        .spawn()
        .unwrap();
    let mut original_lines = tokio::io::BufReader::new(original.stdout.take().unwrap()).lines();
    child_line(&mut original_lines, "LOOKUP_EMPTY").await;
    #[cfg(unix)]
    let duplicate_path = alias.path.to_str().unwrap();
    #[cfg(not(unix))]
    let duplicate_path = path;
    let mut duplicate = workbench_child(duplicate_path)
        .env("IDEAPOT_GUARD_CHILD_CONTEXT", context)
        .spawn()
        .unwrap();
    let mut duplicate_lines = tokio::io::BufReader::new(duplicate.stdout.take().unwrap()).lines();
    child_line(&mut duplicate_lines, "GUARD_ATTEMPT").await;
    assert!(
        tokio::time::timeout(
            Duration::from_millis(150),
            child_line(&mut duplicate_lines, "GUARD_ACQUIRED"),
        )
        .await
        .is_err(),
        "duplicate process must wait before receipt lookup and decision"
    );
    original
        .stdin
        .take()
        .unwrap()
        .write_all(b"continue\n")
        .await
        .unwrap();
    let receipt = child_line(&mut original_lines, "RESULT ").await;
    let replayed = child_line(&mut duplicate_lines, "RESULT ").await;
    assert!(original.wait().await.unwrap().success());
    assert!(duplicate.wait().await.unwrap().success());
    assert_eq!(
        replayed, receipt,
        "consumer returns the identical opaque cursor"
    );
    assert_eq!(
        scalar(
            &connect(&database).unwrap(),
            "SELECT COUNT(*) FROM command_idempotency WHERE command_type = 'RevisePurpose'",
        )
        .await,
        1
    );
}

// ── Epic 2 retro A4: runtime catch-up rejects tampered rows atomically ──────

const TAMPER_PROJECTION_TABLES: [&str; 4] = [
    "topic_list_projection",
    "topic_member_projection",
    "topic_related_projection",
    "topic_access_version_projection",
];

async fn projection_counts(connection: &turso::Connection) -> Vec<i64> {
    let mut counts = Vec::new();
    for table in TAMPER_PROJECTION_TABLES {
        counts.push(scalar(connection, &format!("SELECT COUNT(*) FROM {table}")).await);
    }
    counts
}

async fn topic_projection_version(connection: &turso::Connection) -> (i64, i64) {
    (
        scalar(
            connection,
            "SELECT generation FROM projection_state_versions WHERE projection_name = 'topic_projection'",
        )
        .await,
        scalar(
            connection,
            "SELECT checkpoint FROM projection_state_versions WHERE projection_name = 'topic_projection'",
        )
        .await,
    )
}

async fn row_blob(connection: &turso::Connection, column: &str, sequence: i64) -> Vec<u8> {
    let mut rows = connection
        .query(
            &format!("SELECT {column} FROM events WHERE sequence_number = {sequence}"),
            (),
        )
        .await
        .unwrap();
    rows.next()
        .await
        .unwrap()
        .unwrap()
        .get::<Vec<u8>>(0)
        .unwrap()
}

async fn set_row(connection: &turso::Connection, column: &str, sequence: i64, value: turso::Value) {
    connection
        .execute(
            &format!("UPDATE events SET {column} = ? WHERE sequence_number = ?"),
            vec![value, turso::Value::Integer(sequence)],
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn runtime_catch_up_rejects_tampered_rows_and_preserves_projection_state() {
    use ideapot_adapters::{
        determinism::{SystemClock, UuidV7Id},
        turso::TursoTopicStore,
    };
    use ideapot_application::{
        handle_membership, handle_open_topic, ports::AccessReadPort, MembershipAction,
        MembershipRequest, OpenTopicRequest, Principal,
    };

    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database.clone());
    // The topic store reads its cursor key from the runtime environment.
    std::env::set_var("CURSOR_KEY", hex::encode([9u8; 32]));
    let store = Arc::new(TursoTopicStore::new(commit.clone()).unwrap());
    let owner = Uuid::new_v4();
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let clock = SystemClock::default();
    let topic = handle_open_topic(
        &commit,
        &UuidV7Id,
        &clock,
        &principal,
        OpenTopicRequest {
            command_id: Uuid::new_v4(),
            title: "Tamper".into(),
            purpose: "Initial purpose".into(),
        },
    )
    .await
    .unwrap();
    handle_membership(
        &commit,
        store.clone(),
        &UuidV7Id,
        &clock,
        &principal,
        MembershipRequest {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            member_id: Uuid::new_v4(),
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let baseline = store
        .topic_access_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();

    // Lag the checkpoint behind the head while keeping the folded rows: a
    // second admission commits after the handler's own catch-up, so the
    // projections hold everything up to the first admission and the replay
    // window is exactly the new terminal row.
    let second_member = Uuid::new_v4();
    handle_membership(
        &commit,
        store.clone(),
        &UuidV7Id,
        &clock,
        &principal,
        MembershipRequest {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            member_id: second_member,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let connection = connect(&database).unwrap();
    let locked_counts = projection_counts(&connection).await;
    let locked_version = topic_projection_version(&connection).await;
    let head = scalar(&connection, "SELECT MAX(sequence_number) FROM events").await;
    assert!(
        locked_counts.iter().take(2).all(|count| *count > 0),
        "folded topic and member rows survive at the lagging checkpoint: {locked_counts:?}"
    );
    assert!(
        locked_version.1 > 0 && locked_version.1 < head,
        "checkpoint {locked_version:?} must lag the head {head}"
    );

    let terminal = scalar(
        &connection,
        &format!(
            "SELECT MAX(sequence_number) FROM events WHERE stream_id = '{}'",
            topic.topic_id
        ),
    )
    .await;
    let payload = row_blob(&connection, "payload", terminal).await;
    let event_hash_bytes = row_blob(&connection, "event_hash", terminal).await;
    let metadata: String = {
        let mut rows = connection
            .query(
                &format!("SELECT metadata FROM events WHERE sequence_number = {terminal}"),
                (),
            )
            .await
            .unwrap();
        rows.next()
            .await
            .unwrap()
            .unwrap()
            .get::<String>(0)
            .unwrap()
    };
    let flip = |bytes: &[u8]| {
        let mut out = bytes.to_vec();
        *out.last_mut().unwrap() ^= 0x01;
        out
    };
    let expect_rejected = |result: Result<_, PortError>, marker: &str| {
        let Err(PortError::Unavailable(message)) = result else {
            panic!("tampered row must fail loudly, got {result:?}");
        };
        assert!(message.contains(marker), "unexpected rejection: {message}");
    };

    // 1. Payload byte flip.
    set_row(
        &connection,
        "payload",
        terminal,
        turso::Value::Blob(flip(&payload)),
    )
    .await;
    expect_rejected(
        store.topic_access_snapshot(topic.topic_id).await,
        "diverges from stored canonical payload",
    );
    assert_eq!(projection_counts(&connection).await, locked_counts);
    assert_eq!(topic_projection_version(&connection).await, locked_version);
    set_row(
        &connection,
        "payload",
        terminal,
        turso::Value::Blob(payload.clone()),
    )
    .await;

    // 2. Metadata swap that still deserializes.
    #[allow(clippy::disallowed_types)] // stored metadata JSON is the tamper target
    let swapped = {
        let mut value: serde_json::Value = serde_json::from_str(&metadata).unwrap();
        value["event"]["member_id"] = serde_json::json!(Uuid::new_v4());
        value.to_string()
    };
    set_row(
        &connection,
        "metadata",
        terminal,
        turso::Value::Text(swapped),
    )
    .await;
    expect_rejected(
        store.topic_access_snapshot(topic.topic_id).await,
        "diverges from stored canonical payload",
    );
    assert_eq!(projection_counts(&connection).await, locked_counts);
    assert_eq!(topic_projection_version(&connection).await, locked_version);
    set_row(
        &connection,
        "metadata",
        terminal,
        turso::Value::Text(metadata.clone()),
    )
    .await;

    // 3. Stored hash flip.
    set_row(
        &connection,
        "event_hash",
        terminal,
        turso::Value::Blob(flip(&event_hash_bytes)),
    )
    .await;
    expect_rejected(
        store.topic_access_snapshot(topic.topic_id).await,
        "stored event_hash does not match",
    );
    assert_eq!(projection_counts(&connection).await, locked_counts);
    assert_eq!(topic_projection_version(&connection).await, locked_version);
    set_row(
        &connection,
        "event_hash",
        terminal,
        turso::Value::Blob(event_hash_bytes.clone()),
    )
    .await;

    // 4. Self-consistent link forgery: the row verifies alone, but no longer
    //    links its stream predecessor.
    let events = commit.ledger().load_events(topic.topic_id).await.unwrap();
    let header = events.last().unwrap().header.clone();
    let prev_bytes = row_blob(&connection, "prev_hash", terminal).await;
    let forged_prev = Hash::from_bytes([0xBB; 32]);
    set_row(
        &connection,
        "prev_hash",
        terminal,
        turso::Value::Blob(forged_prev.as_bytes().to_vec()),
    )
    .await;
    set_row(
        &connection,
        "event_hash",
        terminal,
        turso::Value::Blob(event_hash(&forged_prev, &header).as_bytes().to_vec()),
    )
    .await;
    expect_rejected(
        store.topic_access_snapshot(topic.topic_id).await,
        "prev_hash does not link",
    );
    assert_eq!(projection_counts(&connection).await, locked_counts);
    assert_eq!(topic_projection_version(&connection).await, locked_version);
    set_row(
        &connection,
        "prev_hash",
        terminal,
        turso::Value::Blob(prev_bytes),
    )
    .await;
    set_row(
        &connection,
        "event_hash",
        terminal,
        turso::Value::Blob(event_hash_bytes),
    )
    .await;

    // Recovery: the honest terminal row folds on top of the preserved rows,
    // giving exactly the baseline plus the second admission.
    let mut expected = baseline;
    expected.facts.members.insert(second_member);
    expected.facts.version += 1;
    expected.authorization_position = LedgerPosition(u64::try_from(head).unwrap());
    assert_eq!(
        store
            .topic_access_snapshot(topic.topic_id)
            .await
            .unwrap()
            .unwrap(),
        expected
    );
    assert_eq!(
        topic_projection_version(&connection).await.1,
        head,
        "the checkpoint advances to the head once the row verifies"
    );
}

// ── 12.5: account id → handle read for the app shell identity ───────────────

#[tokio::test]
async fn turso_accounts_resolve_a_handle_from_the_account_id() {
    use ideapot_adapters::{auth::AccountStore, turso::TursoAccounts};

    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let accounts = TursoAccounts::new(database.clone());
    let created = accounts
        .create("tracer-owner", "correct horse battery staple")
        .await
        .unwrap();
    assert_eq!(
        accounts.handle(created.account_id).await.unwrap(),
        Some("tracer-owner".to_owned())
    );
    assert_eq!(
        accounts.handle(Uuid::new_v4()).await.unwrap(),
        None,
        "an unknown account id has no handle"
    );
}

// ── Epic 2 retro A5: real TursoSessions expiry boundary ─────────────────────

#[tokio::test]
async fn turso_sessions_expire_exactly_at_expires_at() {
    use ideapot_adapters::{auth::SessionStore, turso::TursoSessions};

    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let sessions = TursoSessions::new(database.clone());
    let account = Uuid::new_v4();
    let expires_at = 1_792_800_000_000_000i64;
    let token = sessions.issue(account, expires_at).await.unwrap();
    assert_eq!(
        sessions.resolve(&token, expires_at - 1).await.unwrap(),
        Some(account),
        "E-1 is still valid"
    );
    assert_eq!(
        sessions.resolve(&token, expires_at).await.unwrap(),
        None,
        "E is expired"
    );
    assert_eq!(
        sessions.resolve(&token, expires_at + 1).await.unwrap(),
        None,
        "E+1 is expired"
    );
}

async fn lock_test_commit(deadline: Duration) -> (FileDb, TursoCommit) {
    let (file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let path = file.path.to_str().expect("utf-8 temp path").to_owned();
    let commit = TursoCommit::new_dev(database.clone(), &path)
        .unwrap()
        .with_lock_deadline(deadline);
    (file, commit)
}
fn lock_test_key() -> IdempotencyKey {
    IdempotencyKey {
        principal_id: Uuid::new_v4(),
        command_type: "Tracer".into(),
        scope_marker: "lock-deadline".into(),
        key: Uuid::new_v4(),
    }
}

#[tokio::test]
async fn dev_runtime_lock_wait_times_out_naming_the_file() {
    use ideapot_application::ports::CommitPort;

    let (file, commit) = lock_test_commit(Duration::from_millis(100)).await;
    let key = lock_test_key();
    let _cmd = commit.acquire_command_guard(&key).await.unwrap();
    let _gate = commit.acquire_dispatch_gate(&key).await.unwrap();
    let locks = format!("{}.locks", file.path.to_str().expect("utf-8 temp path"));
    let lock_file = |family: &str| {
        let mut names: Vec<String> = std::fs::read_dir(&locks)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with(&format!("{family}-")) && name.ends_with(".lock"))
            .collect();
        assert_eq!(names.len(), 1, "one {family} lock file exists: {names:?}");
        names.remove(0)
    };
    for (family, result) in [
        (
            "cmd",
            tokio::time::timeout(Duration::from_secs(10), commit.acquire_command_guard(&key)).await,
        ),
        (
            "dispatch",
            tokio::time::timeout(Duration::from_secs(10), commit.acquire_dispatch_gate(&key)).await,
        ),
    ] {
        let Err(PortError::Unavailable(text)) = result.expect("wait must end at the deadline")
        else {
            panic!("{family}: expected Unavailable");
        };
        let name = lock_file(family);
        assert!(
            text.starts_with(&format!("Turso {family} lock {name} timed out after ")),
            "{text}"
        );
    }
}

#[tokio::test]
async fn dev_runtime_lock_wait_on_the_callers_own_file_times_out() {
    use ideapot_application::ports::CommitPort;

    let (_file, commit) = lock_test_commit(Duration::from_millis(100)).await;
    let key = lock_test_key();
    let _held = commit.acquire_command_guard(&key).await.unwrap();
    // The same task asks for its own file again: an error, not a hang.
    let outcome = tokio::time::timeout(Duration::from_secs(10), commit.acquire_command_guard(&key))
        .await
        .expect("self-wait must end at the deadline");
    assert!(matches!(outcome, Err(PortError::Unavailable(text)) if text.contains("cmd-")));
}

#[tokio::test]
async fn dev_runtime_lock_released_before_the_deadline_is_acquired() {
    use ideapot_application::ports::CommitPort;

    let (_file, commit) = lock_test_commit(Duration::from_secs(10)).await;
    let key = lock_test_key();
    let held = commit.acquire_command_guard(&key).await.unwrap();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(held);
    });
    let guard = tokio::time::timeout(Duration::from_secs(5), commit.acquire_command_guard(&key))
        .await
        .expect("waiter must acquire once the holder drops")
        .unwrap();
    release.await.unwrap();
    drop(guard);
}

/// A model call holds its command guard while it takes the dispatch gate. Both
/// are lock files picked by one digest byte, so the gate must not share the
/// command guards' files: a shared one deadlocks the call forever.
#[tokio::test]
async fn dev_runtime_dispatch_gate_never_waits_on_the_callers_own_command_guard() {
    use ideapot_application::ports::CommitPort;

    let (file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let path = file.path.to_str().expect("utf-8 temp path").to_owned();
    let commit = TursoCommit::new_dev(database.clone(), &path).unwrap();
    let gate = IdempotencyKey {
        principal_id: Uuid::nil(),
        command_type: "ModelDispatchGate".into(),
        scope_marker: "openai/demo".into(),
        key: Uuid::nil(),
    };
    // Far more keys than lock files: some command guard shares the gate key's
    // digest byte.
    for n in 0..4_000u128 {
        let command = IdempotencyKey {
            principal_id: Uuid::nil(),
            command_type: "AskQuestion".into(),
            scope_marker: "collision".into(),
            key: Uuid::from_u128(n),
        };
        let _held = commit.acquire_command_guard(&command).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), commit.acquire_dispatch_gate(&gate))
            .await
            .unwrap_or_else(|_| panic!("command {n}: the gate waits on the caller's own guard"))
            .unwrap();
    }
}

// ── 17.4: the home attention read and the topics the viewer cannot see ──────

#[allow(clippy::disallowed_types, clippy::disallowed_methods)] // measures real elapsed time
mod attention_growth {
    use super::*;
    use ideapot_adapters::{
        determinism::{SystemClock, UuidV7Id},
        turso::{Offloaded, TursoTopicStore},
    };
    use ideapot_application::{
        handle_open_topic,
        ports::{AccessReadPort, AiSessionReadPort, TopicListPort, WorkbenchReadPort},
        AttentionReadPorts, AttentionService, OpenTopicRequest, Principal,
    };
    use std::time::Instant;

    /// The production composition of `compose_turso`: the development
    /// database file, migrations, and every port behind `Offloaded`.
    pub struct Env {
        _file: FileDb,
        commit: Arc<Offloaded<TursoCommit>>,
        store: Arc<Offloaded<TursoTopicStore>>,
        ledger: Offloaded<ideapot_adapters::turso::TursoLedger>,
        database: Arc<turso::Database>,
        pub viewer: Uuid,
        pub topics: usize,
    }

    fn principal(id: Uuid) -> Principal {
        Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id.to_string(),
            },
        }
    }

    impl Env {
        pub async fn open() -> Self {
            std::env::set_var("CURSOR_KEY", hex::encode([9u8; 32]));
            let path = std::env::temp_dir().join(format!("ideapot-turso-{}.db", Uuid::new_v4()));
            let file = FileDb { path };
            let path = file.path.to_str().expect("utf-8 temp path").to_owned();
            let database = ideapot_adapters::turso::open_dev_database(&path)
                .await
                .unwrap();
            migrate(&database).await.unwrap();
            let commit = TursoCommit::new_dev(database.clone(), &path)
                .unwrap()
                .with_cursor_codec(Arc::new(
                    ideapot_adapters::cursor::ChaChaCursorToken::from_env().unwrap(),
                ));
            let store = Arc::new(Offloaded::new(Arc::new(
                TursoTopicStore::new(commit.clone()).unwrap(),
            )));
            let ledger = Offloaded::new(Arc::new(commit.ledger()));
            Self {
                _file: file,
                commit: Arc::new(Offloaded::new(Arc::new(commit))),
                store,
                ledger,
                database,
                viewer: Uuid::new_v4(),
                topics: 0,
            }
        }

        /// Opens `count` topics through the real handler, owned by `owner`.
        pub async fn open_topics(&mut self, owner: Uuid, count: usize) {
            for index in 0..count {
                handle_open_topic(
                    self.commit.as_ref(),
                    &UuidV7Id,
                    &SystemClock::default(),
                    &principal(owner),
                    OpenTopicRequest {
                        command_id: Uuid::new_v4(),
                        title: format!("Topic {index}"),
                        purpose: "Measure the attention read".into(),
                    },
                )
                .await
                .unwrap();
                self.topics += 1;
            }
        }

        /// Fills the database to `total` topics: the viewer's own are already
        /// there, the rest belong to other people and each also holds
        /// `events_per_topic` further events, committed through the real
        /// commit port on a stream of their own.
        pub async fn fill_to(&mut self, total: usize, events_per_topic: usize) {
            use ideapot_application::ports::CommitPort;
            let others: Vec<Uuid> = (0..20).map(|_| Uuid::new_v4()).collect();
            let mut index = 0;
            while self.topics < total {
                let owner = others[index % others.len()];
                index += 1;
                self.open_topics(owner, 1).await;
                if events_per_topic > 0 {
                    let mut candidate = batch(Uuid::new_v4(), 0, events_per_topic);
                    for event in &mut candidate.events {
                        event.header.event_id = Uuid::new_v4();
                    }
                    self.commit.commit(candidate).await.unwrap();
                }
            }
        }

        pub async fn events(&self) -> i64 {
            let connection = connect(&self.database).unwrap();
            scalar(&connection, "SELECT COUNT(*) FROM events").await
        }

        /// The engine's plan for the snapshot's events query.
        pub async fn snapshot_plan(&self) -> Result<Vec<String>, String> {
            let connection = connect(&self.database).unwrap();
            let sql = "EXPLAIN QUERY PLAN SELECT sequence_number FROM events \
                WHERE stream_id = ?1 OR stream_id IN \
                (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = ?1) \
                OR stream_id IN (SELECT stream_id FROM events \
                    WHERE event_type = 'ArtifactLinkedToTopic' \
                    AND json_extract(metadata, '$.event.topic_id') = ?1) \
                ORDER BY sequence_number";
            match connection.query(sql, [Uuid::new_v4().to_string()]).await {
                Ok(mut rows) => {
                    let mut out = Vec::new();
                    while let Some(row) = rows.next().await.unwrap() {
                        let cells: Vec<String> = (0..row.column_count())
                            .map(|i| format!("{:?}", row.get_value(i).unwrap()))
                            .collect();
                        out.push(cells.join(" | "));
                    }
                    Ok(out)
                }
                Err(error) => Err(error.to_string()),
            }
        }

        /// The plan must be a real one that uses the event-type index and
        /// scans no table.
        pub async fn assert_snapshot_plan(&self) -> Vec<String> {
            let plan = self
                .snapshot_plan()
                .await
                .unwrap_or_else(|error| panic!("EXPLAIN QUERY PLAN failed: {error}"));
            assert!(!plan.is_empty(), "EXPLAIN QUERY PLAN returned no rows");
            assert!(
                plan.iter()
                    .any(|line| line.contains("idx_events_type_stream")),
                "the artifact-link lookup does not use idx_events_type_stream: {plan:?}"
            );
            assert!(
                !plan.iter().any(|line| line.contains("SCAN events")),
                "the artifact-link lookup scans every event: {plan:?}"
            );
            plan
        }

        fn service(&self) -> AttentionService<'_> {
            AttentionService {
                ports: AttentionReadPorts {
                    topic_list: self.store.clone(),
                    access: self.store.clone(),
                    workbench: self.store.clone(),
                    sessions: Some(self.store.clone()),
                    content: self.commit.clone(),
                    ledger: &self.ledger,
                    clock: Arc::new(SystemClock::default()),
                },
            }
        }

        /// One home read of the viewer's attention: seconds and item count.
        pub async fn home_read(&self) -> (f64, usize) {
            let start = Instant::now();
            let (list, _) = self
                .service()
                .read_reflected(&principal(self.viewer), None)
                .await
                .unwrap();
            (start.elapsed().as_secs_f64(), list.items.len())
        }

        /// Seconds spent in each port the read calls, summed over the
        /// viewer's topics, for one pass of the read's port sequence.
        pub async fn port_breakdown(&self) -> Vec<(&'static str, f64)> {
            let mut out = Vec::new();
            let start = Instant::now();
            let (listed, _) = self.store.list_topics(self.viewer).await.unwrap();
            out.push(("list_topics", start.elapsed().as_secs_f64()));
            let ids: Vec<Uuid> = listed.iter().map(|(item, _)| item.topic_id).collect();
            let start = Instant::now();
            for id in &ids {
                self.store.workbench_snapshot(*id).await.unwrap();
            }
            out.push((
                "workbench_snapshot x member topics",
                start.elapsed().as_secs_f64(),
            ));
            let start = Instant::now();
            for id in &ids {
                self.store.session_facts_for_topic(*id).await.unwrap();
            }
            out.push((
                "session_facts_for_topic x member topics",
                start.elapsed().as_secs_f64(),
            ));
            let start = Instant::now();
            for id in &ids {
                self.store.topic_access_snapshot(*id).await.unwrap();
            }
            out.push((
                "topic_access_snapshot x member topics",
                start.elapsed().as_secs_f64(),
            ));
            let start = Instant::now();
            self.ledger
                .load_events(ideapot_application::notification_preferences_stream_id(
                    self.viewer,
                ))
                .await
                .unwrap();
            out.push((
                "preferences load_events (once)",
                start.elapsed().as_secs_f64(),
            ));
            out
        }
    }

    pub fn median(samples: &mut [f64]) -> f64 {
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
        samples[samples.len() / 2]
    }
}

/// 17.4, fast guard: the snapshot's artifact-link lookup uses the
/// `events(event_type, stream_id)` index and scans no table. Without it the
/// lookup scans every event once per member topic.
#[tokio::test]
async fn workbench_snapshot_artifact_link_lookup_uses_the_event_type_index() {
    attention_growth::Env::open()
        .await
        .assert_snapshot_plan()
        .await;
}

/// 17.4: the home read of a viewer with fixed membership must not grow with
/// the topics and events the viewer cannot see (ratio of medians at 200 and 20
/// topics; the 200-topic database holds 11,000 events). Medians, the per-port
/// breakdown, member growth and replay time are printed with `--nocapture`;
/// member growth and replay are diagnostics, not asserted. About 45 s, so it
/// is ignored in the default run; CI runs it in the `conformance` job.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "about 45 s timing measurement; run: cargo test -p ideapot-adapters --features turso --test turso_tracer reflected_attention_fixed_membership_topic_growth -- --ignored --nocapture"]
async fn reflected_attention_fixed_membership_topic_growth() {
    use attention_growth::{median, Env};
    const SAMPLES: usize = 15;
    const MEMBER_TOPICS: usize = 20;
    const SMALL: usize = 20;
    const LARGE: usize = 200;
    // Topics the viewer cannot see hold realistic histories: 180 x 60 events.
    const EVENTS_PER_HIDDEN_TOPIC: usize = 60;

    // Two databases, the viewer in the same 20 topics in both; one holds 20
    // topics in all, the other 200. Samples alternate between them so a
    // machine-load change hits both.
    let mut small = Env::open().await;
    let mut large = Env::open().await;
    for env in [&mut small, &mut large] {
        let viewer = env.viewer;
        env.open_topics(viewer, MEMBER_TOPICS).await;
    }
    small.fill_to(SMALL, 0).await;
    large.fill_to(LARGE, EVENTS_PER_HIDDEN_TOPIC).await;
    println!(
        "events in the database: {SMALL} topics {}, {LARGE} topics {}",
        small.events().await,
        large.events().await
    );

    // The first read of each folds the projection; it is not a sample.
    let (_, small_items) = small.home_read().await;
    let (_, large_items) = large.home_read().await;
    assert_eq!(
        small_items, large_items,
        "the same membership yields the same items"
    );

    let (mut small_times, mut large_times) = (Vec::new(), Vec::new());
    for _ in 0..SAMPLES {
        small_times.push(small.home_read().await.0);
        large_times.push(large.home_read().await.0);
    }
    let small_median = median(&mut small_times);
    let large_median = median(&mut large_times);
    let ratio = large_median / small_median;
    println!(
        "fixed membership ({MEMBER_TOPICS} topics), {SAMPLES} samples each: \
         {SMALL} topics median {small_median:.4}s, {LARGE} topics median {large_median:.4}s, \
         ratio {ratio:.2}"
    );
    for (label, env) in [("20", &small), ("200", &large)] {
        for (port, seconds) in env.port_breakdown().await {
            println!("  breakdown at {label} topics: {port}: {seconds:.4}s");
        }
    }

    for line in large.assert_snapshot_plan().await {
        println!("  snapshot events query plan: {line}");
    }

    // Diagnostic: the returned work grows with membership (not asserted).
    let mut wide = Env::open().await;
    let viewer = wide.viewer;
    wide.open_topics(viewer, LARGE).await;
    wide.home_read().await;
    let mut wide_times: Vec<f64> = Vec::new();
    for _ in 0..5 {
        wide_times.push(wide.home_read().await.0);
    }
    println!(
        "member growth: viewer in {LARGE} of {LARGE} topics, 5 samples, median {:.4}s",
        median(&mut wide_times)
    );

    // Diagnostic: a read behind the head replays the unfolded commits first.
    let viewer = large.viewer;
    large.open_topics(viewer, 10).await;
    let (lagged, _) = large.home_read().await;
    let (caught_up, _) = large.home_read().await;
    println!(
        "projection behind by 10 topic commits: first read {lagged:.4}s, next read {caught_up:.4}s"
    );

    // The bound is 2.0, not looser: the read measured 3.85 without the index
    // and 1.06 to 1.07 with it, so a bound of 4 would have accepted the bug.
    assert!(
        ratio <= 2.0,
        "home read grows with topics the viewer cannot see: \
         {SMALL} topics median {small_median:.4}s, {LARGE} topics median {large_median:.4}s, \
         ratio {ratio:.2} (bound 2)"
    );
}
