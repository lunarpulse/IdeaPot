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
        for suffix in ["", "-wal", "-shm", "-log"] {
            let path = PathBuf::from(format!("{}{suffix}", self.path.display()));
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => panic!("temporary database cleanup: {e}"),
            }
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
    let connection = connect(&database).unwrap();
    connection.execute_batch("BEGIN EXCLUSIVE;").await.unwrap();
    let next = batch(stream, 4, 100);
    let writer = tokio::spawn({
        let commit = commit.clone();
        async move { commit.commit(next).await.unwrap() }
    });
    let mut overlapped_replays = 0;
    let mut completed_replays = 0;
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
                completed_replays += 1;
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
    assert!(completed_replays > 0);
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
    current.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard {
        topic_id: topic_a,
        snapshot_position: head,
    });
    assert_eq!(
        commit.commit(current).await.unwrap().sequence_numbers[0].0,
        head.0 + 1
    );
    // Stale snapshot: matching stream versions must still conflict on the
    // topic guard and leave no partial rows.
    let mut stale = attributed_batch(owner, 4, topic_a, Uuid::from_u128(0x55), 0);
    stale.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard {
        topic_id: topic_a,
        snapshot_position: head,
    });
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
    foreign.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard {
        topic_id: topic_b,
        snapshot_position: LedgerPosition::ZERO,
    });
    commit.commit(foreign).await.unwrap();
    // First attribution wins: the shared stream keeps topic A even after an
    // unguarded topic B event, so only a topic B guard passes.
    let reassigned = commit
        .commit(attributed_batch(owner, 6, topic_b, shared, 1))
        .await
        .unwrap()
        .sequence_numbers[0];
    let mut guard_a = attributed_batch(owner, 7, topic_a, Uuid::from_u128(0x57), 0);
    guard_a.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard {
        topic_id: topic_a,
        snapshot_position: head,
    });
    assert_eq!(
        commit.commit(guard_a).await,
        Err(PortError::Conflict),
        "the stream keeps its first topic for the guard"
    );
    let mut guard_b = attributed_batch(owner, 8, topic_b, Uuid::from_u128(0x58), 0);
    guard_b.topic_guard = Some(ideapot_application::ports::TopicSnapshotGuard {
        topic_id: topic_b,
        snapshot_position: head,
    });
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
