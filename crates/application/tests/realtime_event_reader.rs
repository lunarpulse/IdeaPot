use ideapot_application::LedgerReaderPort;
use std::collections::{BTreeMap, BTreeSet};

use ideapot_application::ports::{
    ledger::LedgerWriterPort,
    realtime::{EventScope, ReplayBatch, ReplayGapError, SequencedEvent},
};
use ideapot_application::testkit::fakes::make_in_memory_ledger;
use ideapot_application::testkit::realtime_reader_stub::ScriptedRealtimeEventReader;
use ideapot_application::{
    canonicalize, Actor, ActorKind, CommentAdded, CommentVisibility, DomainEvent, EventHeader,
    EventWithMeta, RecordedDomainEvent, Uuid,
};
use ideapot_kernel::Decimal;

fn event(cursor: u64, stream_id: Uuid, stream_version: u64) -> SequencedEvent {
    let domain_event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: cursor,
        author_id: "replay-test".to_owned(),
        body: format!("event-{cursor}"),
        reputation_score: Decimal::ONE,
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    SequencedEvent {
        cursor: ideapot_application::LedgerPosition(cursor),
        stream_version,
        recorded: RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(u128::from(cursor) + 100),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "replay-test".to_owned(),
                },
                recorded_at: cursor as i64,
                stream_id,
                payload: canonicalize(&domain_event),
            },
            event: domain_event,
        },
    }
}

fn heads(entries: &[(Uuid, u64)]) -> BTreeMap<Uuid, u64> {
    entries.iter().copied().collect()
}

#[test]
fn legal_global_sequence_holes_do_not_fail_gap_validation() {
    let stream_a = Uuid::from_u128(1);
    let stream_b = Uuid::from_u128(2);
    let batch = ReplayBatch {
        after_cursor: ideapot_application::LedgerPosition(1),
        watermark: ideapot_application::LedgerPosition(6),
        events: vec![
            event(3, stream_b, 1),
            event(4, stream_a, 2),
            event(6, stream_a, 3),
        ],
        stream_versions_before: heads(&[(stream_a, 1)]),
        stream_versions_at_watermark: heads(&[(stream_a, 3), (stream_b, 1)]),
    };

    assert_eq!(batch.validate_gap_free(), Ok(()));
}

#[test]
fn omitted_committed_event_is_caught_by_per_stream_chain() {
    let stream_a = Uuid::from_u128(1);
    let batch = ReplayBatch {
        after_cursor: ideapot_application::LedgerPosition(1),
        watermark: ideapot_application::LedgerPosition(6),
        events: vec![event(6, stream_a, 3)],
        stream_versions_before: heads(&[(stream_a, 1)]),
        stream_versions_at_watermark: heads(&[(stream_a, 3)]),
    };

    assert_eq!(
        batch.validate_gap_free(),
        Err(ReplayGapError::StreamVersionGap {
            stream_id: stream_a,
            expected: 2,
            actual: 3,
        })
    );
}

#[test]
fn event_scope_is_explicit_and_fail_closed_for_empty_stream_set() {
    let stream = Uuid::from_u128(7);
    assert!(EventScope::All.includes(stream));
    assert!(!EventScope::Streams(BTreeSet::new()).includes(stream));
    assert!(EventScope::Streams(BTreeSet::from([stream])).includes(stream));
}

#[tokio::test]
async fn scripted_reader_applies_watermark_cursor_and_scope() {
    let stream_a = Uuid::from_u128(1);
    let stream_b = Uuid::from_u128(2);
    let reader = ScriptedRealtimeEventReader::new(
        vec![
            event(1, stream_a, 1),
            event(3, stream_b, 1),
            event(4, stream_a, 2),
            event(6, stream_a, 3),
        ],
        4,
    );

    let batch = reader
        .load_events_after_global(
            ideapot_application::LedgerPosition(1),
            &EventScope::Streams(BTreeSet::from([stream_a])),
        )
        .await
        .expect("scripted read should succeed");
    assert_eq!(
        batch
            .events
            .iter()
            .map(|event| event.cursor.get())
            .collect::<Vec<_>>(),
        vec![4]
    );
    assert_eq!(batch.watermark, ideapot_application::LedgerPosition(4));
    assert_eq!(batch.validate_gap_free(), Ok(()));
}

#[tokio::test]
async fn scripted_reader_mutant_proves_missing_committed_event_is_detected() {
    let stream = Uuid::from_u128(1);
    let reader = ScriptedRealtimeEventReader::new(
        vec![
            event(1, stream, 1),
            event(4, stream, 2),
            event(6, stream, 3),
        ],
        6,
    )
    .with_omitted_cursor(4);

    let batch = reader
        .load_events_after_global(ideapot_application::LedgerPosition(1), &EventScope::All)
        .await
        .expect("scripted read should succeed");
    assert_eq!(
        batch.validate_gap_free(),
        Err(ReplayGapError::StreamVersionGap {
            stream_id: stream,
            expected: 2,
            actual: 3,
        })
    );
}

#[tokio::test]
async fn in_memory_ledger_exposes_committed_events_in_global_order() {
    let stream = Uuid::from_u128(11);
    let command = Uuid::from_u128(12);
    let (writer, reader) = make_in_memory_ledger();
    let recorded = event(99, stream, 1).recorded;

    let append = writer
        .append(
            stream,
            command,
            0,
            vec![EventWithMeta::from(recorded.clone())],
        )
        .await
        .expect("append should commit");
    let batch = reader
        .load_events_after_global(ideapot_application::LedgerPosition(0), &EventScope::All)
        .await
        .expect("replay read should succeed");

    assert_eq!(append.sequence_numbers, vec![1]);
    assert_eq!(batch.events.len(), 1);
    assert_eq!(
        batch.events[0].cursor,
        ideapot_application::LedgerPosition(1)
    );
    assert_eq!(batch.events[0].stream_version, 1);
    assert_eq!(batch.events[0].recorded, recorded);
    assert_eq!(batch.validate_gap_free(), Ok(()));
}

#[tokio::test]
async fn unified_scripted_reader_returns_stream_versions_in_order() {
    let stream = Uuid::from_u128(71);
    let other = Uuid::from_u128(72);
    let first = event(2, stream, 1);
    let second = event(5, stream, 2);
    let reader = ScriptedRealtimeEventReader::new(
        vec![
            second.clone(),
            event(3, other, 1),
            first.clone(),
            event(8, stream, 3),
        ],
        5,
    );
    assert_eq!(
        reader.load_events(stream).await.expect("stream read"),
        vec![first.recorded, second.recorded.clone()]
    );
    assert_eq!(
        reader
            .load_events_from(stream, 1)
            .await
            .expect("version read"),
        vec![second.recorded]
    );
    let beyond_head = reader
        .load_events_after_global(ideapot_application::LedgerPosition(99), &EventScope::All)
        .await
        .expect("beyond-head read");
    assert!(beyond_head.events.is_empty());
    assert_eq!(
        beyond_head.watermark,
        ideapot_application::LedgerPosition(5)
    );
    assert_eq!(beyond_head.validate_gap_free(), Ok(()));
}
