// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_adapters::turso::{connect, migrate, TursoCommit};
use ideapot_application::{
    ports::{realtime::EventScope, CommitPort, ContentStorePort, LedgerReaderPort, PortError},
    AnchorReceiptRecorded, CommitBatch, ContentRef, ContentWrite, DomainEvent,
    ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, RecordedDomainEvent,
};
use ideapot_kernel::{
    canonical::Hash,
    hashchain::{Actor, ActorKind, EventHeader},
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
                    event_id: version + index as u64 + 1,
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
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_commits_and_replay_are_atomic() {
    let (_file, database) = FileDb::open().await;
    migrate(&database).await.unwrap();
    let commit = TursoCommit::new(database);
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
    let next = batch(stream, 4, 100);
    let writer = tokio::spawn({
        let commit = commit.clone();
        async move { commit.commit(next).await.unwrap() }
    });
    for _ in 0..20 {
        let replay = ledger
            .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
            .await
            .unwrap();
        replay.validate_gap_free().unwrap();
        assert!(
            matches!(replay.events.len(), 4 | 104),
            "partial batch observed"
        );
        tokio::task::yield_now().await;
    }
    writer.await.unwrap();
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
