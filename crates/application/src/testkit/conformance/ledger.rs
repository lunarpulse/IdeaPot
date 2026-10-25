// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! D32 ledger port conformance suite.
//!
//! Five portable scenarios that every `LedgerWriterPort` + `LedgerReaderPort`
//! implementation must satisfy. Run this suite against:
//! - The in-memory fake (`InMemoryLedgerWriter` / `InMemoryLedgerReader`)
//! - The real Postgres adapter (`PgLedgerWriter` / `PgLedgerReader`)
//!
//! Hash-chain columns (`event_hash`, `prev_hash`) are NOT in this suite;
//! hash-chain correctness is a Pg-only concern (the port interface does not
//! expose hashes). See `crates/adapters/tests/pg_ledger.rs` for hash tests.

use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Decimal, Uuid,
};

use crate::{
    ports::ledger::{LedgerReaderPort, LedgerWriteError, LedgerWriterPort},
    CommentAdded, CommentVisibility, DomainEvent, RecordedDomainEvent,
};

// ── Fixture helpers ───────────────────────────────────────────────────────────

fn test_actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "conformance-tester".to_owned(),
    }
}

fn make_event(
    stream_id: Uuid,
    comment_id: u64,
    legacy_event_id: u64,
    recorded_at: i64,
) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id,
        author_id: "conformance-tester".to_owned(),
        body: format!("conformance comment {comment_id}"),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    let payload = crate::canonicalize(&event);
    // Deterministic v7-shaped fixture id (fixed 48-bit timestamp, counter in
    // the low bits) and matching AD-7 causation envelope.
    let base: u128 = 0x018f_1cd1_5f65_7000_8000_0000_0000_0000;
    let event_id = Uuid::from_u128(base | u128::from(legacy_event_id));
    let causation_id = Uuid::from_u128(base | 0xdead_0000 | u128::from(legacy_event_id));
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id,
            causation_id,
            correlation_id: causation_id,
            actor: test_actor(),
            recorded_at,
            stream_id,
            payload,
        },
        event,
    }
}

// ── Conformance suite ─────────────────────────────────────────────────────────

/// Run all 5 D32 ledger conformance scenarios.
///
/// Each adapter test calls this function with its concrete adapter instances.
/// The function panics with a descriptive message on any failure — no harness needed.
pub async fn ledger_conformance_suite<W, R>(writer: &W, reader: &R)
where
    W: LedgerWriterPort,
    R: LedgerReaderPort,
{
    scenario_1_append_and_load_round_trip(writer, reader).await;
    scenario_2_version_conflict_on_stale_expected_version(writer, reader).await;
    scenario_3_duplicate_command_id_returns_first_outcome(writer, reader).await;
    scenario_4_ordering_is_by_stream_version_not_recorded_at(writer, reader).await;
    scenario_5_append_with_correct_version_increments_version(writer, reader).await;
}

/// Scenario 1 — append + load round-trip: events stored and retrievable.
async fn scenario_1_append_and_load_round_trip<W: LedgerWriterPort, R: LedgerReaderPort>(
    writer: &W,
    reader: &R,
) {
    let stream_id = Uuid::new_v4();
    let command_id = Uuid::new_v4();
    let event = make_event(stream_id, 1, 1001, 1_719_400_000_000);

    let result = writer
        .append(stream_id, command_id, 0, vec![event.clone().into()])
        .await
        .expect("scenario 1: append must succeed");

    assert_eq!(result.new_version, 1, "scenario 1: new_version must be 1");
    assert_eq!(
        result.sequence_numbers.len(),
        1,
        "scenario 1: one sequence number per event"
    );

    let loaded = reader
        .load_events(stream_id)
        .await
        .expect("scenario 1: load must succeed");

    assert_eq!(loaded.len(), 1, "scenario 1: one event after one append");
    let loaded_event = &loaded[0];
    assert_eq!(
        loaded_event.header.event_id, event.header.event_id,
        "scenario 1: event_id must round-trip"
    );
    assert_eq!(
        loaded_event.header.causation_id, event.header.causation_id,
        "scenario 1: causation_id must round-trip"
    );
    assert_eq!(
        loaded_event.header.correlation_id, event.header.correlation_id,
        "scenario 1: correlation_id must round-trip"
    );
    assert_eq!(
        loaded_event.header.stream_id, stream_id,
        "scenario 1: stream_id must round-trip"
    );
}

/// Scenario 2 — version conflict on stale `expected_version`.
async fn scenario_2_version_conflict_on_stale_expected_version<
    W: LedgerWriterPort,
    R: LedgerReaderPort,
>(
    writer: &W,
    _reader: &R,
) {
    let stream_id = Uuid::new_v4();
    let cmd1 = Uuid::new_v4();
    let event1 = make_event(stream_id, 1, 1001, 1_719_400_000_000);

    writer
        .append(stream_id, cmd1, 0, vec![event1.into()])
        .await
        .expect("scenario 2: first append must succeed");

    // Attempt with stale expected_version = 0 (actual is 1).
    let cmd2 = Uuid::new_v4();
    let event2 = make_event(stream_id, 2, 1002, 1_719_400_001_000);
    let result = writer.append(stream_id, cmd2, 0, vec![event2.into()]).await;

    assert!(
        matches!(result, Err(LedgerWriteError::VersionConflict { .. })),
        "scenario 2: stale expected_version must yield VersionConflict, got {result:?}"
    );
}

/// Scenario 3 — duplicate `(stream_id, command_id)` returns `DuplicateCommand`.
async fn scenario_3_duplicate_command_id_returns_first_outcome<
    W: LedgerWriterPort,
    R: LedgerReaderPort,
>(
    writer: &W,
    reader: &R,
) {
    let stream_id = Uuid::new_v4();
    let command_id = Uuid::new_v4();
    let event1 = make_event(stream_id, 1, 1001, 1_719_400_000_000);

    let r1 = writer
        .append(stream_id, command_id, 0, vec![event1.into()])
        .await
        .expect("scenario 3: first append must succeed");

    // Second delivery with the same command_id.
    let event_dup = make_event(stream_id, 2, 1002, 1_719_400_001_000);
    let second_result = writer
        .append(stream_id, command_id, 1, vec![event_dup.into()])
        .await;

    let first_outcome = match second_result {
        Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => first_outcome,
        other => {
            panic!("scenario 3: duplicate command_id must yield DuplicateCommand, got {other:?}")
        }
    };

    assert_eq!(
        first_outcome.new_version, r1.new_version,
        "scenario 3: first_outcome.new_version must match first append"
    );
    assert_eq!(
        first_outcome.sequence_numbers, r1.sequence_numbers,
        "scenario 3: first_outcome.sequence_numbers must match first append"
    );

    // No second event stored.
    let loaded = reader
        .load_events(stream_id)
        .await
        .expect("scenario 3: load must succeed");
    assert_eq!(
        loaded.len(),
        1,
        "scenario 3: only one event must be stored after duplicate delivery"
    );
}

/// Scenario 4 — ordering is by `stream_version`, not `recorded_at`.
///
/// Append three events with deliberately out-of-order `recorded_at` timestamps.
/// `load_events` must return them in stream_version order (insertion order),
/// not timestamp order.
async fn scenario_4_ordering_is_by_stream_version_not_recorded_at<
    W: LedgerWriterPort,
    R: LedgerReaderPort,
>(
    writer: &W,
    reader: &R,
) {
    let stream_id = Uuid::new_v4();
    // recorded_at values intentionally reverse-ordered.
    let timestamps = [1_719_400_003_000i64, 1_719_400_001_000, 1_719_400_002_000];

    for (i, &ts) in timestamps.iter().enumerate() {
        let cmd = Uuid::new_v4();
        let event = make_event(stream_id, (i + 1) as u64, 1000 + i as u64, ts);
        writer
            .append(stream_id, cmd, i as u64, vec![event.into()])
            .await
            .unwrap_or_else(|e| panic!("scenario 4: append {i} failed: {e:?}"));
    }

    let loaded = reader
        .load_events(stream_id)
        .await
        .expect("scenario 4: load must succeed");

    assert_eq!(loaded.len(), 3, "scenario 4: three events must be stored");

    // Verify stream_version order: comment_id 1, 2, 3.
    for (pos, event) in loaded.iter().enumerate() {
        let expected_comment_id = (pos + 1) as u64;
        match &event.event {
            DomainEvent::CommentAdded(ca) => assert_eq!(
                ca.comment_id, expected_comment_id,
                "scenario 4: events must be returned in stream_version order"
            ),
            _ => panic!("scenario 4: only CommentAdded events are expected in this fixture"),
        }
    }
}

/// Scenario 5 — append with correct version succeeds and increments version.
async fn scenario_5_append_with_correct_version_increments_version<
    W: LedgerWriterPort,
    R: LedgerReaderPort,
>(
    writer: &W,
    reader: &R,
) {
    let stream_id = Uuid::new_v4();
    let base_ts = 1_719_400_000_000i64;

    for i in 0u64..5 {
        let cmd = Uuid::new_v4();
        let event = make_event(stream_id, i + 1, 2000 + i, base_ts + i as i64 * 1000);
        let result = writer
            .append(stream_id, cmd, i, vec![event.into()])
            .await
            .unwrap_or_else(|e| panic!("scenario 5: append {i} failed: {e:?}"));

        assert_eq!(
            result.new_version,
            i + 1,
            "scenario 5: new_version must be {} after append {}",
            i + 1,
            i
        );
    }

    let loaded = reader
        .load_events(stream_id)
        .await
        .expect("scenario 5: load must succeed");
    assert_eq!(loaded.len(), 5, "scenario 5: five events must be stored");
}
