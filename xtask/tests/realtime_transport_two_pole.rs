// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Default-on two-pole mutation evidence for Story 3.1 realtime gates.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use ideapot_application::ports::realtime::{EventScope, ReplayBatch, SequencedEvent};
use ideapot_application::testkit::delivery_fault_stub::ScriptedDeliveryFaultPort;
use ideapot_application::testkit::realtime_reader_stub::ScriptedRealtimeEventReader;
use ideapot_application::{
    canonicalize, Actor, ActorKind, CommentAdded, CommentVisibility, DomainEvent, EventHeader,
    RecordedDomainEvent, Uuid,
};
use ideapot_kernel::Decimal;
use ideapot_server::realtime_truth::{run_realtime_truth_harness, run_realtime_truth_harness_with};
use ideapot_server::sse::replay_frames;
use ideapot_wire::SseFrame;

fn event(cursor: u64, stream_id: Uuid, stream_version: u64) -> SequencedEvent {
    let domain_event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: cursor,
        author_id: "realtime-two-pole".to_owned(),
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
                event_id: cursor + 100,
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "realtime-two-pole".to_owned(),
                },
                recorded_at: cursor as i64,
                stream_id,
                payload: canonicalize(&domain_event),
            },
            event: domain_event,
        },
    }
}

fn skip_first_committed_event_mutant(batch: &ReplayBatch) -> ReplayBatch {
    let mut mutant = batch.clone();
    if !mutant.events.is_empty() {
        mutant.events.remove(0);
    }
    mutant
}

#[test]
fn last_event_id_gap_free_two_pole_rejects_skipped_committed_event() {
    let stream = Uuid::from_u128(31);
    let batch = ReplayBatch {
        after_cursor: ideapot_application::LedgerPosition(0),
        watermark: ideapot_application::LedgerPosition(3),
        events: vec![event(1, stream, 1), event(3, stream, 2)],
        stream_versions_before: BTreeMap::new(),
        stream_versions_at_watermark: BTreeMap::from([(stream, 2)]),
    };

    assert_eq!(batch.validate_gap_free(), Ok(()));
    assert!(skip_first_committed_event_mutant(&batch)
        .validate_gap_free()
        .is_err());
}

#[test]
fn notify_missed_recovery_two_pole_reconciles_store_truth_not_doorbell_cursor() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let stream = Uuid::from_u128(32);
        let reader = ScriptedRealtimeEventReader::new(vec![event(4, stream, 1)], 4);
        let forged_doorbell_cursor = 999;

        let frames = replay_frames(&reader, 0, &EventScope::All)
            .await
            .expect("store replay");
        let [SseFrame::Durable(durable)] = frames.as_slice() else {
            panic!("store replay must contain one durable frame");
        };

        assert_eq!(durable.cursor, 4);
        assert_ne!(durable.cursor, forged_doorbell_cursor);
    });
}

fn fault_script() -> ScriptedDeliveryFaultPort {
    let mut script = vec![ideapot_application::ports::delivery_fault::DeliveryFault::Pass; 1_000];
    script[199] = ideapot_application::ports::delivery_fault::DeliveryFault::Delay { millis: 350 };
    script[399] = ideapot_application::ports::delivery_fault::DeliveryFault::Reorder;
    script[999] = ideapot_application::ports::delivery_fault::DeliveryFault::Drop;
    ScriptedDeliveryFaultPort::new(script)
}

#[test]
fn convergence_under_loss_two_pole_rejects_an_omitted_replay_event() {
    let faults = fault_script();

    let recovered = run_realtime_truth_harness(&faults);
    assert!(recovered.state_converged);
    assert!(recovered.last_event_id_gap_free);

    let omitted = run_realtime_truth_harness_with(&faults, &BTreeSet::from([50]));
    assert!(!omitted.state_converged);
    assert!(!omitted.last_event_id_gap_free);
    assert!(omitted.recovery_gaps > 0);
}

#[test]
fn delivery_fault_seam_shared_two_pole_records_real_fault_port_drops() {
    let faults = ScriptedDeliveryFaultPort::new(vec![
        ideapot_application::ports::delivery_fault::DeliveryFault::Drop,
    ]);

    let report = run_realtime_truth_harness(&faults);

    assert_eq!(report.dropped_attempts, report.sample_n);
    assert_eq!(report.replayed_events, report.sample_n);
    assert!(report.state_converged);
}
