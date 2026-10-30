// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Default-on mutation evidence against the AD-15 delivery read loop.
#![allow(clippy::unwrap_used)]
use ideapot_application::{
    canonicalize,
    ports::{
        access::NotificationReadPort,
        realtime::{ReplayBatch, SequencedEvent, REPLAY_PAGE_LIMIT},
        WorkbenchSnapshot,
    },
    testkit::{
        delivery_fault_stub::ScriptedDeliveryFaultPort, notification_reads::NotificationReads,
        realtime_reader_stub::ScriptedRealtimeEventReader,
    },
    AccessService, Actor, ActorKind, DomainEvent, EventHeader, LedgerPosition, RecordedDomainEvent,
    TopicAccessFacts, TopicAccessSnapshot, Uuid,
};
use ideapot_server::{
    realtime_truth::run_realtime_truth_harness,
    sse::{read_notification_page, SseHub},
};
use std::sync::Arc;

fn event(cursor: u64) -> SequencedEvent {
    let domain_event = DomainEvent::TopicMemberAdmitted(ideapot_application::TopicMemberAdmitted {
        schema_version: 1,
        topic_id: Uuid::from_u128(31),
        member_id: Uuid::from_u128(1),
    });
    SequencedEvent {
        cursor: LedgerPosition(cursor),
        stream_version: cursor,
        recorded: RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(u128::from(cursor) + 100),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(1).to_string(),
                },
                recorded_at: cursor as i64,
                stream_id: Uuid::from_u128(31),
                payload: canonicalize(&domain_event),
            },
            event: domain_event,
        },
    }
}
fn access() -> AccessService<dyn NotificationReadPort> {
    let reads = NotificationReads::default();
    reads.topics.lock().insert(
        Uuid::from_u128(31),
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: Uuid::from_u128(31),
                    members: [Uuid::from_u128(1)].into(),
                    related: Default::default(),
                    version: 1,
                },
                authorization_position: LedgerPosition(1000),
            },
            events: Vec::new(),
            handles: Default::default(),
            artifact_streams: Default::default(),
        },
    );
    AccessService::new(Arc::new(reads) as Arc<dyn NotificationReadPort>)
}
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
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
    runtime().block_on(async {
        let count = (REPLAY_PAGE_LIMIT * 2 + 1) as u64;
        let reader = ScriptedRealtimeEventReader::new((1..=count).map(event).collect(), count);
        let access = access();
        let mut cursor = LedgerPosition::ZERO;
        let mut observed = Vec::new();
        loop {
            let (page, notifications) =
                read_notification_page(&reader, &access, Uuid::from_u128(1), cursor)
                    .await
                    .unwrap();
            assert!(page.events.len() <= REPLAY_PAGE_LIMIT);
            if page.events.is_empty() {
                break;
            }
            assert!(notifications.iter().all(Option::is_some));
            assert!(skip_first_committed_event_mutant(&page)
                .validate_gap_free()
                .is_err());
            observed.extend(page.events.iter().map(|event| event.cursor.0));
            cursor = page.watermark;
        }
        assert_eq!(observed, (1..=count).collect::<Vec<_>>());
    });
}

#[test]
fn notify_missed_recovery_two_pole_reconciles_store_truth_not_doorbell_cursor() {
    runtime().block_on(async {
        let mut committed = event(1);
        committed.cursor = LedgerPosition(4);
        let reader = ScriptedRealtimeEventReader::new(vec![committed], 4);
        let hub = SseHub::new(1);
        let mut receiver = hub.subscribe();
        hub.ring(999);
        receiver.try_recv().unwrap();
        let (page, notifications) =
            read_notification_page(&reader, &access(), Uuid::from_u128(1), LedgerPosition::ZERO)
                .await
                .unwrap();
        assert_eq!(page.events.len(), 1);
        assert_eq!(notifications.len(), 1);
        assert!(notifications[0].is_some());
        assert_eq!(page.events[0].cursor, LedgerPosition(4));
        let (mutant, _) =
            read_notification_page(&reader, &access(), Uuid::from_u128(1), LedgerPosition(999))
                .await
                .unwrap();
        assert!(
            mutant.events.is_empty(),
            "trusting a forged doorbell would miss the commit"
        );
    });
}

#[test]
fn convergence_under_loss_two_pole_rejects_an_omitted_replay_event() {
    runtime().block_on(async {
        let count = REPLAY_PAGE_LIMIT as u64 + 8;
        let events: Vec<_> = (1..=count).map(event).collect();
        let reader = ScriptedRealtimeEventReader::new(events.clone(), count);
        let omitted = ScriptedRealtimeEventReader::new(events, count)
            .with_omitted_cursor(REPLAY_PAGE_LIMIT as u64 + 2);
        let access = access();
        let (first, _) =
            read_notification_page(&reader, &access, Uuid::from_u128(1), LedgerPosition::ZERO)
                .await
                .unwrap();
        assert_eq!(first.events.len(), REPLAY_PAGE_LIMIT);
        let (second, _) =
            read_notification_page(&reader, &access, Uuid::from_u128(1), first.watermark)
                .await
                .unwrap();
        assert_eq!(first.events.len() + second.events.len(), count as usize);
        assert!(
            read_notification_page(&omitted, &access, Uuid::from_u128(1), first.watermark)
                .await
                .is_err()
        );
    });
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
