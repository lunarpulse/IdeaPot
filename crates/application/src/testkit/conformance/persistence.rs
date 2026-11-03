// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Backend-neutral persistence scenarios. Transcripts contain no backend identities.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::{
    canonicalize,
    ports::realtime::{EventScope, ReplayBatch},
    ports::*,
    BlobKey, BlobRef, CommentAdded, CommentVisibility, ContentRef, DomainEvent, ExtractionIssue,
    ExtractionState, InputChannel, MaterialAttachment, RecordedDomainEvent, JPEG_MEDIA_TYPE,
    PDF_MEDIA_TYPE, PNG_MEDIA_TYPE,
};
use async_trait::async_trait;
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Decimal, LedgerPosition, Uuid,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitStage {
    ContentWrite,
    AfterFirstEvent,
    ProjectionUpdate,
    IdempotencyRecord,
    TransactionCommit,
}

pub struct PersistencePorts {
    pub commit: Arc<dyn CommitPort>,
    pub content: Arc<dyn ContentStorePort>,
    pub reader: Arc<dyn LedgerReaderPort>,
    pub projections: Arc<dyn ProjectionStorePort>,
    pub sessions: Arc<dyn AiSessionReadPort>,
    pub workbench: Arc<dyn WorkbenchReadPort>,
    pub access: Arc<dyn AccessReadPort>,
}

#[async_trait]
pub trait PersistenceHarness: Send + Sync {
    async fn fresh(&self) -> PersistencePorts;
    async fn fail_next_commit_at(&self, stage: CommitStage);
    async fn hold_next_commit_at(&self, stage: CommitStage) -> Box<dyn CommitHold>;
    fn fixture_principals(&self) -> Vec<Uuid>;
}

/// Test-only control of a commit paused before it becomes visible.
#[async_trait]
pub trait CommitHold: Send {
    async fn wait_held(&self);
    fn release(self: Box<Self>);
}

pub(crate) fn batch(owner: Uuid, identity: u128, streams: &[(Uuid, u64, usize)]) -> CommitBatch {
    let mut events = Vec::new();
    for (stream, _, count) in streams {
        for index in 0..*count {
            let event = DomainEvent::CommentAdded(CommentAdded {
                comment_id: identity as u64 * 100 + index as u64,
                author_id: owner.to_string(),
                body: "conformance".into(),
                reputation_score: Decimal::new(100, 0),
                parent_id: None,
                visibility: CommentVisibility::Public,
            });
            events.push(RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    // Deterministic v7-shaped fixture id (fixed 48-bit
                    // timestamp + counter) and matching AD-7 envelope.
                    event_id: fixture_uuid(identity * 100 + events.len() as u128),
                    causation_id: fixture_uuid(identity),
                    correlation_id: fixture_uuid(identity),
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: owner.to_string(),
                    },
                    recorded_at: 1,
                    stream_id: *stream,
                    payload: canonicalize(&event),
                },
                event,
            });
        }
    }
    CommitBatch {
        topic_guard: None,
        expected_versions: streams
            .iter()
            .map(|(stream_id, version, _)| ExpectedStreamVersion {
                stream_id: *stream_id,
                version: *version,
            })
            .collect(),
        events,
        content_writes: vec![ContentWrite {
            reference: ContentRef {
                content_id: Uuid::from_u128(identity + 10000),
                version: 1,
            },
            body: "body".into(),
        }],
        attachment_writes: vec![],
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: owner,
                command_type: "PersistenceConformance".into(),
                scope_marker: "suite".into(),
                key: Uuid::from_u128(identity),
            },
            request_digest: [1; 32],
            result_bytes: vec![1, 2, 3],
        },
    }
}

/// Deterministic v7-shaped fixture UUID: fixed 48-bit timestamp with the
/// counter in the low bits, so lexicographic order follows counter order.
pub(crate) fn fixture_uuid(counter: u128) -> Uuid {
    Uuid::from_u128(0x018f_1cd1_5f65_7000_8000_0000_0000_0000 | counter)
}

async fn replay(p: &PersistencePorts, scenario: &str) -> ReplayBatch {
    p.reader
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
        .await
        .expect(scenario)
}

async fn assert_empty(p: &PersistencePorts, b: &CommitBatch, scenario: &str) {
    let read = replay(p, scenario).await;
    assert!(read.events.is_empty(), "{scenario}: partial global events");
    read.validate_gap_free().expect(scenario);
    for expected in &b.expected_versions {
        assert!(
            p.reader
                .load_events(expected.stream_id)
                .await
                .expect(scenario)
                .is_empty(),
            "{scenario}: partial stream events"
        );
    }
    for write in &b.content_writes {
        assert!(
            p.content
                .get(&write.reference)
                .await
                .expect(scenario)
                .is_none(),
            "{scenario}: partial content"
        );
    }
    assert!(
        p.commit
            .lookup_idempotent(&b.idempotency.key, b.idempotency.request_digest)
            .await
            .expect(scenario)
            .is_none(),
        "{scenario}: partial receipt"
    );
}

/// Executes every scenario against fresh stores and returns deterministic evidence.
pub async fn run(h: &impl PersistenceHarness) -> String {
    let owner = h.fixture_principals()[0];
    let a = Uuid::from_u128(100);
    let b = Uuid::from_u128(101);
    let c = Uuid::from_u128(102);
    let mut transcript = String::new();
    let p = h.fresh().await;
    let multi = batch(owner, 1, &[(a, 0, 2), (b, 0, 2), (c, 0, 0)]);
    let receipt = p
        .commit
        .commit(multi.clone())
        .await
        .expect("multi_stream_commit");
    assert_eq!(receipt.sequence_numbers.len(), 4, "multi_stream_commit");
    assert_eq!(
        receipt.result_bytes, multi.idempotency.result_bytes,
        "multi_stream_commit: result bytes"
    );
    assert_eq!(
        receipt.cursor_tokens.len(),
        multi.events.len(),
        "multi_stream_commit: token per event"
    );
    assert!(
        receipt.cursor_tokens.iter().all(|token| !token.is_empty()),
        "multi_stream_commit: empty token"
    );
    assert_eq!(
        receipt
            .cursor_tokens
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        multi.events.len(),
        "multi_stream_commit: tokens must identify distinct event positions"
    );
    assert!(
        receipt.sequence_numbers.windows(2).all(|w| w[0] < w[1]),
        "multi_stream_commit: positions"
    );
    let stream = p
        .reader
        .load_events(a)
        .await
        .expect("multi_stream_commit: stream read");
    assert_eq!(
        stream.iter().map(|e| &e.event).collect::<Vec<_>>(),
        multi.events[..2]
            .iter()
            .map(|e| &e.event)
            .collect::<Vec<_>>(),
        "multi_stream_commit: immediate stream"
    );
    let incremental = p
        .reader
        .load_events_from(a, 1)
        .await
        .expect("multi_stream_commit: incremental read");
    assert_eq!(
        incremental.iter().map(|e| &e.event).collect::<Vec<_>>(),
        multi.events[1..2]
            .iter()
            .map(|e| &e.event)
            .collect::<Vec<_>>(),
        "multi_stream_commit: stream checkpoint"
    );
    assert_eq!(
        p.content
            .get(&multi.content_writes[0].reference)
            .await
            .expect("multi_stream_commit: immediate content"),
        Some("body".into()),
        "multi_stream_commit: immediate content"
    );
    let all = replay(&p, "multi_stream_commit").await;
    assert_eq!(
        all.events
            .iter()
            .map(|e| (&e.recorded.event, e.recorded.header.stream_id))
            .collect::<Vec<_>>(),
        multi
            .events
            .iter()
            .map(|e| (&e.event, e.header.stream_id))
            .collect::<Vec<_>>(),
        "multi_stream_commit: immediate global"
    );
    all.validate_gap_free().expect("multi_stream_commit");
    assert_eq!(
        receipt.sequence_numbers,
        all.events
            .iter()
            .map(|event| event.cursor)
            .collect::<Vec<_>>(),
        "multi_stream_commit: receipt event order"
    );
    let retried = p
        .commit
        .commit(multi.clone())
        .await
        .expect("multi_stream_commit: token lookup");
    assert_eq!(
        retried
            .sequence_numbers
            .iter()
            .zip(&retried.cursor_tokens)
            .collect::<Vec<_>>(),
        receipt
            .sequence_numbers
            .iter()
            .zip(&receipt.cursor_tokens)
            .collect::<Vec<_>>(),
        "multi_stream_commit: stable ordered position/token correspondence"
    );
    let scoped = p
        .reader
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::Streams([a].into()))
        .await
        .expect("scoped_read");
    assert_eq!(
        scoped
            .events
            .iter()
            .map(|e| (&e.recorded.event, e.recorded.header.stream_id))
            .collect::<Vec<_>>(),
        multi.events[..2]
            .iter()
            .map(|e| (&e.event, e.header.stream_id))
            .collect::<Vec<_>>(),
        "scoped_read: ordered identities"
    );
    for heads in [
        &scoped.stream_versions_before,
        &scoped.stream_versions_at_watermark,
    ] {
        assert!(
            heads.keys().all(|stream| *stream == a),
            "scoped_read: foreign stream head"
        );
    }
    scoped.validate_gap_free().expect("scoped_read");
    transcript
        .push_str("multi_stream_commit: atomic ordered readable\nscoped_read: ordered gap_free\n");

    // Durable identity + AD-7 causation envelope round-trip (story 2.2):
    // every committed header must read back with the exact event_id,
    // causation_id, and correlation_id the batch assembled.
    let durable = replay(&p, "durable_identity").await;
    assert_eq!(
        durable.events.len(),
        multi.events.len(),
        "durable_identity: event count"
    );
    for (loaded, expected) in durable.events.iter().zip(&multi.events) {
        assert_eq!(
            loaded.recorded.header.event_id, expected.header.event_id,
            "durable_identity: event_id round-trip"
        );
        assert_eq!(
            loaded.recorded.header.causation_id, expected.header.causation_id,
            "durable_identity: causation_id round-trip"
        );
        assert_eq!(
            loaded.recorded.header.correlation_id, expected.header.correlation_id,
            "durable_identity: correlation_id round-trip"
        );
    }
    transcript.push_str("durable_identity: uuidv7_envelope_round_trip\n");
    let beyond = p
        .reader
        .load_events_after_global(LedgerPosition(all.watermark.0 + 100), &EventScope::All)
        .await
        .expect("cursor_beyond_head");
    assert!(beyond.events.is_empty(), "cursor_beyond_head");
    assert_eq!(beyond.watermark, all.watermark, "cursor_beyond_head");
    beyond
        .validate_gap_free()
        .expect("cursor_beyond_head: coherent snapshot");
    transcript.push_str("cursor_beyond_head: empty watermark=head\n");

    let paged = h.fresh().await;
    let limit = crate::ports::realtime::REPLAY_PAGE_LIMIT;
    let paging_receipt = paged
        .commit
        .commit(batch(owner, 2000, &[(a, 0, limit + 7), (b, 0, limit + 11)]))
        .await
        .expect("bounded_paging: commit");
    let mut cursor = LedgerPosition::ZERO;
    let mut positions = Vec::new();
    loop {
        let page = paged
            .reader
            .load_events_after_global(cursor, &EventScope::All)
            .await
            .expect("bounded_paging: read");
        page.validate_gap_free()
            .expect("bounded_paging: gap free across pages");
        assert!(
            page.events.len() <= limit,
            "bounded_paging: unbounded result"
        );
        let changed_streams: BTreeSet<_> = page
            .events
            .iter()
            .map(|event| event.recorded.header.stream_id)
            .collect();
        assert_eq!(
            page.stream_versions_at_watermark
                .keys()
                .copied()
                .collect::<BTreeSet<_>>(),
            changed_streams,
            "bounded_paging: heads contain only streams changed in the page interval"
        );
        assert!(
            page.stream_versions_before
                .keys()
                .all(|stream| changed_streams.contains(stream)),
            "bounded_paging: prior heads contain no idle historical streams"
        );
        if !page.events.is_empty() {
            let mut omitted = page.clone();
            omitted.events.pop();
            assert!(
                omitted.validate_gap_free().is_err(),
                "bounded_paging: independent heads detect an omitted event"
            );
        }
        if page.events.len() == limit {
            assert_eq!(
                page.watermark,
                page.events.last().unwrap().cursor,
                "bounded_paging: bound heads to page"
            );
        }
        if page.events.is_empty() {
            break;
        }
        positions.extend(page.events.iter().map(|event| event.cursor));
        cursor = page.watermark;
    }
    assert_eq!(
        positions, paging_receipt.sequence_numbers,
        "bounded_paging: exact receipt order"
    );
    assert_eq!(cursor, *paging_receipt.sequence_numbers.last().unwrap());
    transcript.push_str("bounded_paging: bounded ordered gap_free receipt_exact\n");

    let p = h.fresh().await;
    let first_content = batch(owner, 5, &[]);
    let mut second_content = batch(owner, 6, &[]);
    second_content.content_writes[0].reference = ContentRef {
        content_id: first_content.content_writes[0].reference.content_id,
        version: 2,
    };
    second_content.content_writes[0].body = "second body".into();
    p.commit
        .commit(first_content.clone())
        .await
        .expect("content_versions: first commit");
    p.commit
        .commit(second_content.clone())
        .await
        .expect("content_versions: second commit");
    for write in [
        &first_content.content_writes[0],
        &second_content.content_writes[0],
    ] {
        assert_eq!(
            p.content
                .get(&write.reference)
                .await
                .expect("content_versions: historical read"),
            Some(write.body.clone()),
            "content_versions: historical body"
        );
    }
    let missing = ContentRef {
        content_id: first_content.content_writes[0].reference.content_id,
        version: 3,
    };
    assert_eq!(
        p.content
            .get(&missing)
            .await
            .expect("content_versions: missing read"),
        None,
        "content_versions: missing version"
    );
    transcript.push_str("content_versions: historical distinct missing_none\n");

    for (index, scenario) in [
        "stale_read_only_stream",
        "duplicate_expected",
        "undeclared_stream",
        "duplicate_content",
        "existing_content",
    ]
    .into_iter()
    .enumerate()
    {
        let p = h.fresh().await;
        let mut candidate = batch(
            owner,
            10 + index as u128,
            &[(a, 0, 2), (b, 0, 1), (c, 0, 0)],
        );
        match index {
            0 => {
                p.commit
                    .commit(batch(owner, 98, &[(c, 0, 1)]))
                    .await
                    .expect(scenario);
            }
            1 => candidate
                .expected_versions
                .push(candidate.expected_versions[0].clone()),
            2 => {
                candidate.expected_versions.remove(0);
            }
            3 => candidate
                .content_writes
                .push(candidate.content_writes[0].clone()),
            4 => {
                let mut seed = batch(owner, 99, &[]);
                seed.content_writes = candidate.content_writes.clone();
                p.commit.commit(seed).await.expect(scenario);
            }
            _ => unreachable!(),
        }
        let error = p
            .commit
            .commit(candidate.clone())
            .await
            .expect_err(scenario);
        if (1..=3).contains(&index) {
            assert!(
                matches!(error, PortError::Unavailable(_)),
                "{scenario}: {error:?}"
            );
        } else {
            assert_eq!(error, PortError::Conflict, "{scenario}");
        }
        if index == 0 {
            let seeded = batch(owner, 98, &[(c, 0, 1)]);
            let all = replay(&p, scenario).await;
            assert_eq!(
                all.events.len(),
                1,
                "{scenario}: candidate events persisted"
            );
            assert_eq!(
                all.events[0].recorded.event, seeded.events[0].event,
                "{scenario}: seed changed"
            );
            assert_eq!(all.events[0].recorded.header.stream_id, c, "{scenario}");
            all.validate_gap_free().expect(scenario);
            let stream = p.reader.load_events(c).await.expect(scenario);
            assert_eq!(stream.len(), 1, "{scenario}: read-only stream changed");
            assert_eq!(
                stream[0].event, seeded.events[0].event,
                "{scenario}: read-only stream changed"
            );
            for stream in [a, b] {
                assert!(
                    p.reader
                        .load_events(stream)
                        .await
                        .expect(scenario)
                        .is_empty(),
                    "{scenario}: candidate stream persisted"
                );
            }
            assert!(
                p.content
                    .get(&candidate.content_writes[0].reference)
                    .await
                    .expect(scenario)
                    .is_none(),
                "{scenario}: candidate content persisted"
            );
            assert!(
                p.commit
                    .lookup_idempotent(
                        &candidate.idempotency.key,
                        candidate.idempotency.request_digest
                    )
                    .await
                    .expect(scenario)
                    .is_none(),
                "{scenario}: candidate receipt persisted"
            );
        } else if index != 4 {
            assert_empty(&p, &candidate, scenario).await;
        } else {
            assert!(replay(&p, scenario).await.events.is_empty(), "{scenario}");
            assert!(
                p.reader.load_events(a).await.expect(scenario).is_empty(),
                "{scenario}: partial stream"
            );
            assert_eq!(
                p.content
                    .get(&candidate.content_writes[0].reference)
                    .await
                    .expect(scenario),
                Some("body".into()),
                "{scenario}: existing content mutated"
            );
            assert!(
                p.commit
                    .lookup_idempotent(
                        &candidate.idempotency.key,
                        candidate.idempotency.request_digest
                    )
                    .await
                    .expect(scenario)
                    .is_none(),
                "{scenario}: receipt persisted"
            );
        }
        transcript.push_str(&format!("{scenario}: rejected atomic\n"));
    }

    let p = h.fresh().await;
    let original = batch(owner, 30, &[(a, 0, 2)]);
    let first = p
        .commit
        .commit(original.clone())
        .await
        .expect("idempotency");
    p.commit
        .commit(batch(owner, 31, &[(a, 2, 1)]))
        .await
        .expect("idempotency advance");
    assert_eq!(
        p.commit
            .commit(original.clone())
            .await
            .expect("lost_response_retry"),
        first,
        "lost_response_retry"
    );
    assert_eq!(
        p.commit
            .lookup_idempotent(&original.idempotency.key, [1; 32])
            .await
            .expect("lost_response_retry: receipt_lookup"),
        Some(first),
        "receipt_lookup"
    );
    let mut changed = original.clone();
    changed.idempotency.request_digest = [2; 32];
    assert_eq!(
        p.commit.commit(changed).await.expect_err("digest_conflict"),
        PortError::Conflict,
        "digest_conflict"
    );
    assert_eq!(
        p.commit
            .lookup_idempotent(&original.idempotency.key, [2; 32])
            .await
            .expect_err("digest_conflict_lookup"),
        PortError::Conflict,
        "digest_conflict_lookup"
    );
    assert_eq!(
        replay(&p, "digest_conflict").await.events.len(),
        3,
        "idempotency: event count"
    );
    transcript.push_str("lost_response_retry: original receipt unchanged_count\ndigest_conflict: rejected unchanged\n");

    let second_principal = h
        .fixture_principals()
        .into_iter()
        .find(|principal| *principal != owner)
        .unwrap_or(Uuid::from_u128(999_999));
    let p = h.fresh().await;
    let base = batch(owner, 32, &[(a, 0, 1)]);
    let mut candidates = vec![base.clone()];
    for index in 0..3 {
        let mut candidate = batch(owner, 33 + index, &[(Uuid::from_u128(110 + index), 0, 1)]);
        candidate.idempotency.key = base.idempotency.key.clone();
        match index {
            0 => candidate.idempotency.key.principal_id = second_principal,
            1 => candidate.idempotency.key.command_type = "OtherCommand".into(),
            2 => candidate.idempotency.key.scope_marker = "other_scope".into(),
            _ => unreachable!(),
        }
        candidate.idempotency.result_bytes = vec![index as u8 + 10];
        candidates.push(candidate);
    }
    let mut expected = Vec::new();
    let mut positions = std::collections::BTreeSet::new();
    for candidate in candidates {
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("idempotency_scope: commit");
        assert_eq!(
            receipt.result_bytes, candidate.idempotency.result_bytes,
            "idempotency_scope: separate result"
        );
        assert_eq!(
            receipt.sequence_numbers.len(),
            1,
            "idempotency_scope: separate effect"
        );
        assert!(
            positions.insert(receipt.sequence_numbers[0]),
            "idempotency_scope: reused effect"
        );
        assert_eq!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .expect("idempotency_scope: lookup"),
            Some(receipt),
            "idempotency_scope: separate receipt"
        );
        expected.extend(candidate.events);
    }
    let read = replay(&p, "idempotency_scope").await;
    assert_eq!(
        read.events
            .iter()
            .map(|e| (&e.recorded.event, e.recorded.header.stream_id))
            .collect::<Vec<_>>(),
        expected
            .iter()
            .map(|e| (&e.event, e.header.stream_id))
            .collect::<Vec<_>>(),
        "idempotency_scope: separate ordered effects"
    );
    transcript.push_str("idempotency_scope: principal command scope independent\n");

    for same_key in [false, true] {
        let scenario = if same_key {
            "concurrent_duplicate"
        } else {
            "concurrent_same_version"
        };
        let p = h.fresh().await;
        let mut tasks = Vec::new();
        let start = Arc::new(tokio::sync::Barrier::new(9));
        for index in 0..8 {
            let commit = p.commit.clone();
            let start = start.clone();
            let candidate = batch(owner, if same_key { 40 } else { 40 + index }, &[(a, 0, 2)]);
            tasks.push(tokio::spawn(async move {
                start.wait().await;
                commit.commit(candidate).await
            }));
        }
        start.wait().await;
        let mut receipts = Vec::new();
        let mut conflicts = 0;
        for task in tasks {
            match task.await.expect(scenario) {
                Ok(receipt) => receipts.push(receipt),
                Err(PortError::Conflict) => conflicts += 1,
                Err(PortError::Unavailable(message)) => {
                    panic!("{scenario}: unavailable {message}")
                }
                Err(PortError::Denied) => panic!("{scenario}: denied"),
                Err(PortError::NotFound) => panic!("{scenario}: not found"),
            }
        }
        if same_key {
            assert_eq!(receipts.len(), 8, "concurrent_duplicate");
            assert!(
                receipts.iter().all(|r| r == &receipts[0]),
                "concurrent_duplicate: receipts"
            );
            transcript.push_str("concurrent_duplicate: ok=8 batches=1 same_receipt\n");
        } else {
            assert_eq!(
                (receipts.len(), conflicts),
                (1, 7),
                "concurrent_same_version"
            );
            transcript.push_str("concurrent_same_version: ok=1 conflict=7\n");
        }
        assert_eq!(
            replay(&p, scenario).await.events.len(),
            2,
            "concurrent same stream count"
        );
    }

    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        let mut candidate = batch(owner, 60, &[(a, 0, 1), (b, 0, 1)]);
        let title = candidate.content_writes[0].reference.clone();
        let event = DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
            topic_id: a,
            owner_id: owner,
            title: title.clone(),
            purpose: title,
        }));
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "fault_{stage:?}: wrong result"
        );
        assert_empty(&p, &candidate, &format!("fault_{stage:?}")).await;
        p.commit
            .commit(candidate.clone())
            .await
            .expect("fault recovery same batch");
        assert_eq!(
            replay(&p, &format!("fault_{stage:?}")).await.events.len(),
            2,
            "fault_{stage:?}: recovery"
        );
        for stream in [a, b] {
            assert_eq!(
                p.reader
                    .load_events(stream)
                    .await
                    .expect("fault recovery: stream read")
                    .iter()
                    .map(|event| &event.event)
                    .collect::<Vec<_>>(),
                candidate
                    .events
                    .iter()
                    .filter(|event| event.header.stream_id == stream)
                    .map(|event| &event.event)
                    .collect::<Vec<_>>(),
                "fault_{stage:?}: recovered stream identities"
            );
        }
        transcript.push_str(&format!("fault_{stage:?}: unavailable atomic recovered\n"));
    }

    // AD-2 topic-scoped commit guard (epic-backend-parity entry 4): the
    // same concurrent topic history must produce the same order and the
    // same conflict outcomes on every backend.
    {
        let attributed = |owner: Uuid, identity: u128, topic: Uuid, stream: Uuid| {
            let mut candidate = batch(owner, identity, &[(stream, 0, 1)]);
            let reference = ContentRef {
                content_id: Uuid::from_u128(identity + 20_000),
                version: 1,
            };
            let event = DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                schema_version: 1,
                material_id: Uuid::from_u128(identity + 21_000),
                topic_id: topic,
                title: reference.clone(),
                body: reference,
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: crate::MaterialAudience::TopicMembers,
                registered_by: owner,
                attachment: None,
                offline: None,
            });
            candidate.events[0].header.payload = canonicalize(&event);
            candidate.events[0].event = event;
            candidate
        };
        let open_topic = |owner: Uuid, identity: u128, topic: Uuid| {
            let mut candidate = batch(owner, identity, &[(topic, 0, 1)]);
            let title = candidate.content_writes[0].reference.clone();
            let event = DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: topic,
                owner_id: owner,
                title: title.clone(),
                purpose: title,
            }));
            candidate.events[0].header.payload = canonicalize(&event);
            candidate.events[0].event = event;
            candidate
        };

        let p = h.fresh().await;
        let topic = Uuid::from_u128(300);
        p.commit
            .commit(open_topic(owner, 299, topic))
            .await
            .expect("topic_guard: open");
        let seed = attributed(owner, 300, topic, Uuid::from_u128(301));
        let head = p
            .commit
            .commit(seed)
            .await
            .expect("topic_guard: seed")
            .sequence_numbers[0];
        let mut current = attributed(owner, 301, topic, Uuid::from_u128(302));
        current.topic_guard = Some(TopicSnapshotGuard::for_topic(topic, head));
        let current_receipt = p
            .commit
            .commit(current)
            .await
            .expect("topic_guard_current: fresh stream with current snapshot must commit");
        let mut stale = attributed(owner, 302, topic, Uuid::from_u128(303));
        stale.topic_guard = Some(TopicSnapshotGuard::for_topic(topic, head));
        assert_eq!(
            p.commit.commit(stale.clone()).await,
            Err(PortError::Conflict),
            "topic_guard_stale: matching stream versions must still conflict on the topic guard"
        );
        assert!(
            p.reader
                .load_events(Uuid::from_u128(303))
                .await
                .expect("topic_guard_stale: stream read")
                .is_empty(),
            "topic_guard_stale: conflicting stream must stay empty"
        );
        assert!(
            p.commit
                .lookup_idempotent(&stale.idempotency.key, stale.idempotency.request_digest)
                .await
                .expect("topic_guard_stale: receipt lookup")
                .is_none(),
            "topic_guard_stale: rejected batch must leave no receipt"
        );
        let mut other_topic = attributed(owner, 303, topic, Uuid::from_u128(304));
        other_topic.topic_guard = Some(TopicSnapshotGuard::for_topic(
            Uuid::from_u128(399),
            LedgerPosition::ZERO,
        ));
        p.commit
            .commit(other_topic)
            .await
            .expect("topic_guard_other_topic: a foreign topic guard must ignore this history");
        assert_eq!(
            replay(&p, "topic_guard").await.events.len(),
            4,
            "topic_guard: conflict must not append events"
        );
        assert_eq!(
            current_receipt.sequence_numbers[0].0,
            head.0 + 1,
            "topic_guard: identical global order"
        );
        transcript.push_str(
            "topic_guard_stale: conflict atomic\ntopic_guard_current: ok order_identical\n\
             topic_guard_other_topic: scoped\n",
        );

        let p = h.fresh().await;
        let topic = Uuid::from_u128(310);
        p.commit
            .commit(open_topic(owner, 309, topic))
            .await
            .expect("topic_guard_concurrent: open");
        let seed = attributed(owner, 310, topic, Uuid::from_u128(311));
        let head = p
            .commit
            .commit(seed)
            .await
            .expect("topic_guard_concurrent: seed")
            .sequence_numbers[0];
        let start = Arc::new(tokio::sync::Barrier::new(9));
        let mut tasks = Vec::new();
        for index in 0..8 {
            let commit = p.commit.clone();
            let start = start.clone();
            let mut candidate = attributed(owner, 320 + index, topic, Uuid::from_u128(320 + index));
            candidate.topic_guard = Some(TopicSnapshotGuard::for_topic(topic, head));
            tasks.push(tokio::spawn(async move {
                start.wait().await;
                commit.commit(candidate).await
            }));
        }
        start.wait().await;
        let mut receipts = 0;
        let mut conflicts = 0;
        for task in tasks {
            match task.await.expect("topic_guard_concurrent") {
                Ok(_) => receipts += 1,
                Err(PortError::Conflict) => conflicts += 1,
                Err(PortError::Unavailable(message)) => {
                    panic!("topic_guard_concurrent: unavailable {message}")
                }
                Err(PortError::Denied) => panic!("topic_guard_concurrent: denied"),
                Err(PortError::NotFound) => panic!("topic_guard_concurrent: not found"),
            }
        }
        assert_eq!(
            (receipts, conflicts),
            (1, 7),
            "topic_guard_concurrent: exactly one snapshot survives"
        );
        let read = replay(&p, "topic_guard_concurrent").await;
        read.validate_gap_free()
            .expect("topic_guard_concurrent: gap free");
        assert_eq!(
            read.events.len(),
            3,
            "topic_guard_concurrent: open seed plus winner"
        );
        transcript.push_str("topic_guard_concurrent: ok=1 conflict=7 gap_free\n");
        // First attribution is immutable: one stream attributed to two
        // topics must keep its FIRST topic on every backend (AD-2 parity).
        let p = h.fresh().await;
        let topic_a = Uuid::from_u128(330);
        let topic_b = Uuid::from_u128(331);
        let stream = Uuid::from_u128(332);
        p.commit
            .commit(open_topic(owner, 329, topic_a))
            .await
            .expect("topic_guard_first_attribution: open a");
        p.commit
            .commit(open_topic(owner, 328, topic_b))
            .await
            .expect("topic_guard_first_attribution: open b");
        let head = p
            .commit
            .commit(attributed(owner, 327, topic_a, stream))
            .await
            .expect("topic_guard_first_attribution: first topic event")
            .sequence_numbers[0];
        let mut reassigned = attributed(owner, 326, topic_b, stream);
        reassigned.expected_versions[0].version = 1;
        p.commit
            .commit(reassigned)
            .await
            .expect("topic_guard_first_attribution: unguarded second topic event");
        let mut guard_a = attributed(owner, 325, topic_a, Uuid::from_u128(333));
        guard_a.topic_guard = Some(TopicSnapshotGuard::for_topic(
            topic_a,
            LedgerPosition(head.0 - 1),
        ));
        assert_eq!(
            p.commit.commit(guard_a.clone()).await,
            Err(PortError::Conflict),
            "topic_guard_first_attribution: the stream keeps its first topic for the guard"
        );
        let mut guard_b = attributed(owner, 324, topic_b, Uuid::from_u128(334));
        guard_b.topic_guard = Some(TopicSnapshotGuard::for_topic(
            topic_b,
            LedgerPosition(head.0 - 1),
        ));
        p.commit
            .commit(guard_b.clone())
            .await
            .expect("topic_guard_first_attribution: a later topic must not own the stream");
        assert!(
            p.commit
                .lookup_idempotent(&guard_a.idempotency.key, guard_a.idempotency.request_digest)
                .await
                .expect("topic_guard_first_attribution: receipt lookup")
                .is_none(),
            "topic_guard_first_attribution: conflicting batch leaves no receipt"
        );
        transcript.push_str("topic_guard_first_attribution: first_topic_wins\n");
    }

    concurrent_reads(h, owner, &mut transcript).await;
    projections(h, &mut transcript).await;
    let p = h.fresh().await;
    let key = batch(owner, 90, &[]).idempotency.key;
    let held = p
        .commit
        .acquire_command_guard(&key)
        .await
        .expect("command_guard");
    let commit = p.commit.clone();
    let key2 = key.clone();
    let mut waiting = tokio::spawn(async move { commit.acquire_command_guard(&key2).await });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(100), &mut waiting)
            .await
            .is_err(),
        "command_guard: same key must wait while first guard is held"
    );
    let mut other = key.clone();
    other.key = Uuid::from_u128(91);
    let independent = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        p.commit.acquire_command_guard(&other),
    )
    .await
    .expect("command_guard: unrelated key blocked")
    .expect("command_guard: unrelated key acquisition");
    drop(independent);
    for dimension in 0..3 {
        let mut scoped = key.clone();
        match dimension {
            0 => scoped.principal_id = second_principal,
            1 => scoped.command_type = "OtherCommand".into(),
            2 => scoped.scope_marker = "other_scope".into(),
            _ => unreachable!(),
        }
        let independent = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            p.commit.acquire_command_guard(&scoped),
        )
        .await
        .expect("command_guard_scope: scoped identity blocked")
        .expect("command_guard_scope: acquisition");
        drop(independent);
    }
    drop(held);
    drop(
        tokio::time::timeout(std::time::Duration::from_secs(5), waiting)
            .await
            .expect("command_guard: drop must release")
            .expect("command_guard: waiting task")
            .expect("command_guard: same key acquisition after drop"),
    );
    transcript.push_str("command_guard: same_key_waits different_key_independent drop_releases\n");
    material_attachment(h, owner, &mut transcript).await;
    ai_session_provenance(h, owner, &mut transcript).await;
    breadth_depth_check_partition(h, owner, &mut transcript).await;
    wording_clarification_partition(h, owner, &mut transcript).await;
    key_question_set_fold(h, owner, second_principal, &mut transcript).await;
    only_me_revision(h, owner, second_principal, &mut transcript).await;
    material_grant_guard(h, owner, second_principal, &mut transcript).await;
    objection_correction(h, owner, &mut transcript).await;
    artifact_links(h, owner, second_principal, &mut transcript).await;
    sharing_policy(h, owner, &mut transcript).await;
    sharing_policy_conflicts(h, owner, &mut transcript).await;
    expert_request_budget(h, owner, &mut transcript).await;
    expert_request_delivery_reads(h, owner, &mut transcript).await;
    expert_exchange_lifecycle(h, owner, &mut transcript).await;
    notification_preferences_stream(h, owner, &mut transcript).await;
    decision_officialization(h, owner, second_principal, &mut transcript).await;
    execution_records(h, owner, second_principal, &mut transcript).await;
    decision_premise_change(h, owner, second_principal, &mut transcript).await;
    decision_reconsideration(h, owner, second_principal, &mut transcript).await;
    execution_freeze(h, owner, second_principal, &mut transcript).await;
    participation_scope_objection(h, owner, second_principal, &mut transcript).await;
    transcript.push_str(
        &super::attachment_lifecycle::run(h, &crate::testkit::blob_memory::MemoryBlobStore::new())
            .await,
    );
    transcript
}

/// A selected AI output guards only newly visible historical material grants,
/// never the versions of material that was hidden from its deciding viewer.
async fn material_grant_guard(
    h: &impl PersistenceHarness,
    owner: Uuid,
    viewer: Uuid,
    transcript: &mut String,
) {
    let topic = Uuid::from_u128(490);
    let other_topic = Uuid::from_u128(491);
    let material = Uuid::from_u128(492);
    let unrelated_material = Uuid::from_u128(493);
    let output_stream = Uuid::from_u128(494);
    let share = Uuid::from_u128(495);
    let replace_event = |candidate: &mut CommitBatch, event: DomainEvent| {
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
    };
    for (scenario, grant, conflicts) in [
        ("matching", Some((topic, material, viewer)), true),
        ("hidden_revision", None, false),
        (
            "unrelated_material",
            Some((topic, unrelated_material, viewer)),
            false,
        ),
        ("different_viewer", Some((topic, material, owner)), false),
        ("other_topic", Some((other_topic, material, viewer)), false),
    ] {
        let p = h.fresh().await;
        for (identity, topic_id) in [(490, topic), (491, other_topic)] {
            let mut opened = batch(owner, identity, &[(topic_id, 0, 1)]);
            let reference = opened.content_writes[0].reference.clone();
            replace_event(
                &mut opened,
                DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                    topic_id,
                    owner_id: owner,
                    title: reference.clone(),
                    purpose: reference,
                })),
            );
            p.commit.commit(opened).await.unwrap();
        }
        let mut head = LedgerPosition::ZERO;
        for (identity, material_id) in [(492, material), (493, unrelated_material)] {
            let mut registered = batch(owner, identity, &[(material_id, 0, 1)]);
            let reference = registered.content_writes[0].reference.clone();
            replace_event(
                &mut registered,
                DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                    schema_version: 1,
                    material_id,
                    topic_id: topic,
                    title: reference.clone(),
                    body: reference,
                    original_location: None,
                    source_revision: None,
                    authored_at_micros: None,
                    audience: crate::MaterialAudience::Registrant,
                    registered_by: owner,
                    attachment: None,
                    offline: None,
                }),
            );
            head = p.commit.commit(registered).await.unwrap().sequence_numbers[0];
        }
        let mut selected_output = batch(owner, 494, &[(output_stream, 0, 1)]);
        selected_output.topic_guard = Some(TopicSnapshotGuard::material_grants(
            topic,
            head,
            viewer,
            BTreeSet::from([material]),
        ));
        // Deliberately no hidden material expected-version guard: the unseen
        // source may change without invalidating an output until it is shared.
        let mut revision = batch(owner, 496, &[(material, 1, 1)]);
        let body = revision.content_writes[0].reference.clone();
        replace_event(
            &mut revision,
            DomainEvent::MaterialRevised(crate::MaterialRevised {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                version: 2,
                body: body.clone(),
                reason: body,
                revised_by: owner,
                attachment: None,
            }),
        );
        p.commit.commit(revision).await.unwrap();
        if let Some((topic_id, material_id, recipient)) = grant {
            let mut shared = batch(owner, 495, &[(share, 0, 1)]);
            shared.content_writes.clear();
            replace_event(
                &mut shared,
                DomainEvent::ItemShared(crate::ItemShared {
                    schema_version: 1,
                    share_id: share,
                    topic_id,
                    sharer: owner,
                    recipients: vec![recipient],
                    item: crate::SharedItem::Material { material_id },
                }),
            );
            p.commit.commit(shared).await.unwrap();
        }
        let before = replay(&p, scenario).await;
        let result = p.commit.commit(selected_output.clone()).await;
        if conflicts {
            assert_eq!(result, Err(PortError::Conflict), "{scenario}");
            let after = replay(&p, scenario).await;
            assert_eq!(after.events, before.events, "{scenario}: atomic ledger");
            assert_eq!(after.watermark, before.watermark, "{scenario}: watermark");
            assert!(
                p.reader
                    .load_events(output_stream)
                    .await
                    .unwrap()
                    .is_empty(),
                "{scenario}: rejected output stream"
            );
            for write in &selected_output.content_writes {
                assert!(
                    p.content.get(&write.reference).await.unwrap().is_none(),
                    "{scenario}: rejected output content"
                );
            }
            assert!(
                p.commit
                    .lookup_idempotent(
                        &selected_output.idempotency.key,
                        selected_output.idempotency.request_digest,
                    )
                    .await
                    .unwrap()
                    .is_none(),
                "{scenario}: rejected output receipt"
            );
        } else {
            let receipt = result.expect(scenario);
            assert_eq!(receipt.sequence_numbers[0].0, before.watermark.0 + 1);
            assert_eq!(
                p.reader.load_events(output_stream).await.unwrap(),
                selected_output.events,
                "{scenario}: selected output survives unrelated hidden changes"
            );
            for write in &selected_output.content_writes {
                assert_eq!(
                    p.content.get(&write.reference).await.unwrap(),
                    Some(write.body.clone()),
                    "{scenario}: output content"
                );
            }
            assert_eq!(
                p.commit
                    .lookup_idempotent(
                        &selected_output.idempotency.key,
                        selected_output.idempotency.request_digest,
                    )
                    .await
                    .unwrap(),
                Some(receipt),
                "{scenario}: committed output receipt"
            );
        }
        replay(&p, scenario).await.validate_gap_free().unwrap();
        transcript.push_str(&format!(
            "material_grant_guard_{scenario}: {} gap_free\n",
            if conflicts { "conflict atomic" } else { "ok" },
        ));
    }
}

/// Joins are output-scoped, not adjacency-scoped; summary selections remain
/// independent facts even when a legacy output has no use record.
/// Selected facilitation modes survive every backend; absent legacy/unselected
/// modes and summaries remain `None` without changing evidence lineage.
async fn ai_session_provenance(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    use crate::{AiSessionEvent, MaterialCitation, SessionProvenance};

    let p = h.fresh().await;
    let session_id = Uuid::from_u128(470);
    let topic_id = Uuid::from_u128(471);
    let reference = |id, version| ContentRef {
        content_id: Uuid::from_u128(id),
        version,
    };
    let question = reference(472, 1);
    let legacy_answer = reference(473, 1);
    let answer_v1 = reference(474, 1);
    let answer_v2 = reference(474, 2);
    let summary_output = reference(475, 1);
    let legacy_summary_output = reference(476, 1);
    let material = MaterialCitation {
        material_id: Uuid::from_u128(477),
        version: 3,
    };
    let selected = vec![answer_v1.clone(), answer_v2.clone()];
    let used_content = vec![reference(478, 2), reference(479, 4), reference(478, 2)];
    let used_event_ids = vec![fixture_uuid(480), fixture_uuid(481), fixture_uuid(480)];
    let evidence =
        |output_id: ContentRef, purpose: &str, content, event_ids, mode: Option<&str>| {
            let event = AiSessionEvent::EvidenceUsed {
                output_id,
                purpose: purpose.into(),
                facilitation_mode: mode.map(str::to_owned),
                recipient_id: owner,
                model_id: "fixture".into(),
                assembly_version: "fixture".into(),
                used_content: content,
                used_event_ids: event_ids,
                authorization_position: 0,
                excluded_count: 0,
                excluded_reason: String::new(),
            };
            let encoded = serde_json::to_string(&event).expect("encode evidence use");
            if mode.is_none() {
                assert!(
                    !encoded.contains("\"facilitation_mode\""),
                    "unselected evidence retains the legacy wire shape"
                );
            }
            serde_json::from_str(&encoded).expect("decode selected or legacy evidence use")
        };
    let events = vec![
        AiSessionEvent::SessionOpened {
            session_id,
            topic_id,
            owner_id: owner,
            title: question.clone(),
            purpose: question.clone(),
            question_limit: 10,
        },
        AiSessionEvent::QuestionAnswered {
            session_id,
            owner_id: owner,
            question: question.clone(),
            answer: legacy_answer.clone(),
        },
        AiSessionEvent::QuestionAnswered {
            session_id,
            owner_id: owner,
            question: question.clone(),
            answer: answer_v1.clone(),
        },
        AiSessionEvent::QuestionAnswered {
            session_id,
            owner_id: owner,
            question: question.clone(),
            answer: answer_v2.clone(),
        },
        AiSessionEvent::SummaryComposed {
            session_id,
            owner_id: owner,
            summary_id: Uuid::from_u128(482),
            turns: selected.clone(),
            materials: vec![material.clone()],
            output: summary_output.clone(),
        },
        AiSessionEvent::SummaryComposed {
            session_id,
            owner_id: owner,
            summary_id: Uuid::from_u128(483),
            turns: selected.clone(),
            materials: vec![material.clone()],
            output: legacy_summary_output.clone(),
        },
        // Deliberately nonadjacent and reverse output order.
        evidence(
            answer_v2.clone(),
            "private-question",
            vec![answer_v1.clone()],
            vec![fixture_uuid(484)],
            Some("clarification"),
        ),
        evidence(
            summary_output.clone(),
            "share-summary",
            used_content.clone(),
            used_event_ids.clone(),
            None,
        ),
        evidence(
            answer_v1.clone(),
            "private-question",
            used_content.clone(),
            used_event_ids.clone(),
            None,
        ),
        evidence(
            reference(474, 3),
            "private-question",
            Vec::new(),
            Vec::new(),
            None,
        ),
    ];
    let mut candidate = batch(owner, 485, &[(session_id, 0, events.len())]);
    for (recorded, event) in candidate.events.iter_mut().zip(events) {
        let event = DomainEvent::AiSession(event);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
    let command_id = candidate.events[0].header.causation_id;
    let answer_event_id = candidate.events[2].header.event_id;
    candidate.content_writes = [
        question,
        legacy_answer,
        answer_v1.clone(),
        answer_v2.clone(),
        summary_output.clone(),
        legacy_summary_output,
    ]
    .into_iter()
    .map(|reference| ContentWrite {
        reference,
        body: "identical output body".into(),
    })
    .collect();
    let receipt = p
        .commit
        .commit(candidate)
        .await
        .expect("session provenance commit");
    let view = p
        .sessions
        .session_content(session_id)
        .await
        .expect("session provenance read")
        .expect("session exists");
    assert_eq!(view.version, 10);
    assert_eq!(
        view.authorization_position,
        *receipt.sequence_numbers.last().unwrap()
    );
    assert_eq!(view.turns.len(), 3);
    assert_eq!(view.turns[1].event_id, answer_event_id);
    assert_eq!(
        view.turns[0].provenance, None,
        "legacy answer remains unknown"
    );
    assert_eq!(
        view.turns[1].provenance,
        Some(SessionProvenance {
            output_id: answer_v1,
            command_id,
            used_content: used_content.clone(),
            used_event_ids: used_event_ids.clone(),
            facilitation_mode: None,
            purpose: "private-question".into(),
        })
    );
    assert_eq!(
        view.turns[2].provenance,
        Some(SessionProvenance {
            output_id: answer_v2,
            command_id,
            used_content: vec![selected[0].clone()],
            used_event_ids: vec![fixture_uuid(484)],
            facilitation_mode: Some("clarification".into()),
            purpose: "private-question".into(),
        }),
        "same content id must retain its own version's lineage and selected mode"
    );
    assert_eq!(view.summaries.len(), 2);
    assert_eq!(
        view.summaries[0].provenance,
        Some(SessionProvenance {
            output_id: summary_output,
            command_id,
            used_content,
            used_event_ids,
            facilitation_mode: None,
            purpose: "share-summary".into(),
        })
    );
    assert_eq!(
        view.summaries[1].provenance, None,
        "legacy summary remains unknown"
    );
    for summary in &view.summaries {
        assert_eq!(summary.turns, selected);
        assert_eq!(summary.materials, vec![material.clone()]);
    }
    assert_eq!(
        p.sessions.session_content(session_id).await.unwrap(),
        Some(view),
        "repeated verified reads retain identical facts"
    );
    transcript.push_str(
        "ai_session_provenance: exact_output_join lineage_order_and_duplicates selected_turns material_pins selected_mode legacy_unselected_mode_none legacy_missing repeated_read\n",
    );
}

/// A breadth and depth check is recorded with the question events; every
/// backend must move it from `turns` into `breadth_depth_checks` using the
/// recorded `EvidenceUsed.purpose`, keep order, bodies and provenance, and
/// leave a turn without provenance (legacy) a plain turn.
async fn breadth_depth_check_partition(
    h: &impl PersistenceHarness,
    owner: Uuid,
    transcript: &mut String,
) {
    use crate::{AiSessionEvent, SessionProvenance, BREADTH_DEPTH_CHECK_PURPOSE};

    let p = h.fresh().await;
    let session_id = Uuid::from_u128(490);
    let topic_id = Uuid::from_u128(491);
    let reference = |id, version| ContentRef {
        content_id: Uuid::from_u128(id),
        version,
    };
    let legacy_question = reference(492, 1);
    let legacy_answer = reference(493, 1);
    let check_request = reference(494, 1);
    let check_output = reference(495, 1);
    let question = reference(496, 1);
    let answer = reference(497, 1);
    let check_content = vec![reference(498, 1), reference(499, 2)];
    let check_events = vec![fixture_uuid(500), fixture_uuid(501)];
    let evidence =
        |output_id: ContentRef, purpose: &str, content, event_ids| AiSessionEvent::EvidenceUsed {
            output_id,
            purpose: purpose.into(),
            facilitation_mode: None,
            recipient_id: owner,
            model_id: "fixture".into(),
            assembly_version: "fixture".into(),
            used_content: content,
            used_event_ids: event_ids,
            authorization_position: 0,
            excluded_count: 0,
            excluded_reason: String::new(),
        };
    let asked = |question: &ContentRef, answer: &ContentRef| AiSessionEvent::QuestionAnswered {
        session_id,
        owner_id: owner,
        question: question.clone(),
        answer: answer.clone(),
    };
    let events = vec![
        AiSessionEvent::SessionOpened {
            session_id,
            topic_id,
            owner_id: owner,
            title: legacy_question.clone(),
            purpose: legacy_question.clone(),
            question_limit: 10,
        },
        asked(&legacy_question, &legacy_answer),
        asked(&check_request, &check_output),
        asked(&question, &answer),
        evidence(answer.clone(), "private-question", Vec::new(), Vec::new()),
        evidence(
            check_output.clone(),
            BREADTH_DEPTH_CHECK_PURPOSE,
            check_content.clone(),
            check_events.clone(),
        ),
    ];
    let mut candidate = batch(owner, 502, &[(session_id, 0, events.len())]);
    for (recorded, event) in candidate.events.iter_mut().zip(events) {
        let event = DomainEvent::AiSession(event);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
    let command_id = candidate.events[0].header.causation_id;
    let check_event_id = candidate.events[2].header.event_id;
    let question_event_id = candidate.events[3].header.event_id;
    let bodies = [
        (legacy_question.clone(), "legacy question"),
        (legacy_answer.clone(), "legacy answer"),
        (check_request.clone(), "check request"),
        (check_output.clone(), "check output"),
        (question.clone(), "asked question"),
        (answer.clone(), "asked answer"),
    ];
    candidate.content_writes = bodies
        .iter()
        .map(|(reference, body)| ContentWrite {
            reference: reference.clone(),
            body: (*body).into(),
        })
        .collect();
    p.commit
        .commit(candidate)
        .await
        .expect("breadth depth check commit");
    let view = p
        .sessions
        .session_content(session_id)
        .await
        .expect("breadth depth check read")
        .expect("session exists");
    assert_eq!(
        view.turns
            .iter()
            .map(|turn| (turn.question.as_str(), turn.answer.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("legacy question", "legacy answer"),
            ("asked question", "asked answer")
        ],
        "checks never appear among the Q&A turns"
    );
    assert_eq!(view.turns[1].event_id, question_event_id);
    assert_eq!(view.turns[0].provenance, None, "legacy turn stays a turn");
    assert_eq!(
        view.turns[1]
            .provenance
            .as_ref()
            .map(|provenance| provenance.purpose.as_str()),
        Some("private-question")
    );
    assert_eq!(view.breadth_depth_checks.len(), 1);
    let check = &view.breadth_depth_checks[0];
    assert_eq!(check.question, "check request");
    assert_eq!(check.answer, "check output");
    assert_eq!(check.event_id, check_event_id);
    assert_eq!(check.question_ref, check_request);
    assert_eq!(check.answer_ref, check_output);
    assert_eq!(
        check.provenance,
        Some(SessionProvenance {
            output_id: check_output,
            command_id,
            used_content: check_content,
            used_event_ids: check_events,
            facilitation_mode: None,
            purpose: BREADTH_DEPTH_CHECK_PURPOSE.into(),
        })
    );
    assert_eq!(
        p.sessions.session_content(session_id).await.unwrap(),
        Some(view),
        "repeated verified reads retain identical facts"
    );
    transcript.push_str(
        "breadth_depth_check_partition: checks_split_from_turns order_and_bodies purpose_in_provenance legacy_stays_turn repeated_read\n",
    );
}

/// An AI wording clarification is recorded with the question events; every
/// backend must move it from `turns` into `wording_clarifications` using the
/// recorded `EvidenceUsed.purpose`, keep ledger order, bodies and provenance,
/// leave breadth and depth checks in `breadth_depth_checks` and a turn without
/// provenance (legacy) a plain turn, whatever the interleaving.
async fn wording_clarification_partition(
    h: &impl PersistenceHarness,
    owner: Uuid,
    transcript: &mut String,
) {
    use crate::{
        AiSessionEvent, SessionProvenance, BREADTH_DEPTH_CHECK_PURPOSE,
        WORDING_CLARIFICATION_PURPOSE,
    };

    let p = h.fresh().await;
    let session_id = Uuid::from_u128(560);
    let topic_id = Uuid::from_u128(561);
    let reference = |id, version| ContentRef {
        content_id: Uuid::from_u128(id),
        version,
    };
    let first_request = reference(562, 1);
    let first_output = reference(563, 1);
    let legacy_question = reference(564, 1);
    let legacy_answer = reference(565, 1);
    let check_request = reference(566, 1);
    let check_output = reference(567, 1);
    let question = reference(568, 1);
    let answer = reference(569, 1);
    let second_request = reference(570, 1);
    let second_output = reference(571, 1);
    let first_content = vec![reference(572, 1), reference(573, 2)];
    let first_events = vec![fixture_uuid(574), fixture_uuid(575)];
    let second_content = vec![reference(576, 3)];
    let second_events = vec![fixture_uuid(577)];
    let evidence =
        |output_id: ContentRef, purpose: &str, content, event_ids| AiSessionEvent::EvidenceUsed {
            output_id,
            purpose: purpose.into(),
            facilitation_mode: None,
            recipient_id: owner,
            model_id: "fixture".into(),
            assembly_version: "fixture".into(),
            used_content: content,
            used_event_ids: event_ids,
            authorization_position: 0,
            excluded_count: 0,
            excluded_reason: String::new(),
        };
    let asked = |question: &ContentRef, answer: &ContentRef| AiSessionEvent::QuestionAnswered {
        session_id,
        owner_id: owner,
        question: question.clone(),
        answer: answer.clone(),
    };
    // Ledger order: clarification 1, legacy turn, check, question,
    // clarification 2 — each recorded output followed by its evidence.
    let events = vec![
        AiSessionEvent::SessionOpened {
            session_id,
            topic_id,
            owner_id: owner,
            title: legacy_question.clone(),
            purpose: legacy_question.clone(),
            question_limit: 10,
        },
        asked(&first_request, &first_output),
        evidence(
            first_output.clone(),
            WORDING_CLARIFICATION_PURPOSE,
            first_content.clone(),
            first_events.clone(),
        ),
        asked(&legacy_question, &legacy_answer),
        asked(&check_request, &check_output),
        evidence(
            check_output.clone(),
            BREADTH_DEPTH_CHECK_PURPOSE,
            Vec::new(),
            Vec::new(),
        ),
        asked(&question, &answer),
        evidence(answer.clone(), "private-question", Vec::new(), Vec::new()),
        asked(&second_request, &second_output),
        evidence(
            second_output.clone(),
            WORDING_CLARIFICATION_PURPOSE,
            second_content.clone(),
            second_events.clone(),
        ),
    ];
    let mut candidate = batch(owner, 560, &[(session_id, 0, events.len())]);
    for (recorded, event) in candidate.events.iter_mut().zip(events) {
        let event = DomainEvent::AiSession(event);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
    let command_id = candidate.events[0].header.causation_id;
    let first_event_id = candidate.events[1].header.event_id;
    let legacy_event_id = candidate.events[3].header.event_id;
    let check_event_id = candidate.events[4].header.event_id;
    let question_event_id = candidate.events[6].header.event_id;
    let second_event_id = candidate.events[8].header.event_id;
    let bodies = [
        (first_request.clone(), "clarification request 1"),
        (first_output.clone(), "clarification output 1"),
        (legacy_question.clone(), "legacy question"),
        (legacy_answer.clone(), "legacy answer"),
        (check_request.clone(), "check request"),
        (check_output.clone(), "check output"),
        (question.clone(), "asked question"),
        (answer.clone(), "asked answer"),
        (second_request.clone(), "clarification request 2"),
        (second_output.clone(), "clarification output 2"),
    ];
    candidate.content_writes = bodies
        .iter()
        .map(|(reference, body)| ContentWrite {
            reference: reference.clone(),
            body: (*body).into(),
        })
        .collect();
    p.commit
        .commit(candidate)
        .await
        .expect("wording clarification commit");
    let view = p
        .sessions
        .session_content(session_id)
        .await
        .expect("wording clarification read")
        .expect("session exists");

    // turns: the legacy turn and the ordinary question only, in ledger order.
    assert_eq!(
        view.turns
            .iter()
            .map(|turn| (turn.question.as_str(), turn.answer.as_str(), turn.event_id))
            .collect::<Vec<_>>(),
        vec![
            ("legacy question", "legacy answer", legacy_event_id),
            ("asked question", "asked answer", question_event_id),
        ],
        "clarifications and checks never appear among the Q&A turns"
    );
    assert_eq!(view.turns[0].provenance, None, "legacy turn stays a turn");
    assert_eq!(
        view.turns[1]
            .provenance
            .as_ref()
            .map(|provenance| provenance.purpose.as_str()),
        Some("private-question")
    );

    // breadth_depth: the check only.
    assert_eq!(
        view.breadth_depth_checks
            .iter()
            .map(|check| (
                check.question.as_str(),
                check.answer.as_str(),
                check.event_id
            ))
            .collect::<Vec<_>>(),
        vec![("check request", "check output", check_event_id)],
        "a check is never a clarification"
    );
    assert_eq!(
        view.breadth_depth_checks[0]
            .provenance
            .as_ref()
            .map(|provenance| provenance.purpose.as_str()),
        Some(BREADTH_DEPTH_CHECK_PURPOSE)
    );

    // wording_clarification: both clarifications, ledger order, bodies,
    // references and provenance.
    assert_eq!(view.wording_clarifications.len(), 2);
    for (clarification, (question_ref, answer_ref, question, answer, event_id, content, ids)) in
        view.wording_clarifications.iter().zip([
            (
                &first_request,
                &first_output,
                "clarification request 1",
                "clarification output 1",
                first_event_id,
                &first_content,
                &first_events,
            ),
            (
                &second_request,
                &second_output,
                "clarification request 2",
                "clarification output 2",
                second_event_id,
                &second_content,
                &second_events,
            ),
        ])
    {
        assert_eq!(clarification.question, question);
        assert_eq!(clarification.answer, answer);
        assert_eq!(clarification.event_id, event_id);
        assert_eq!(&clarification.question_ref, question_ref);
        assert_eq!(&clarification.answer_ref, answer_ref);
        assert_eq!(
            clarification.provenance,
            Some(SessionProvenance {
                output_id: answer_ref.clone(),
                command_id,
                used_content: content.clone(),
                used_event_ids: ids.clone(),
                facilitation_mode: None,
                purpose: WORDING_CLARIFICATION_PURPOSE.into(),
            })
        );
    }

    // legacy: a turn without provenance stays in `turns` on a repeated read.
    assert_eq!(
        p.sessions.session_content(session_id).await.unwrap(),
        Some(view),
        "repeated verified reads retain identical facts"
    );
    transcript.push_str(
        "wording_clarification_partition: turns breadth_depth wording_clarification legacy\n",
    );
}

/// Private key-question sets fold identically on every backend: ledger
/// order, set identity, bound topic version, `edited`, bodies and misunderstanding
/// bodies, leaving the Q&A turns and checks untouched and never appearing in
/// another member's session. A recorded understanding check with private
/// answers decodes with the same values.
async fn key_question_set_fold(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::{
        AdoptedKeyQuestion, AiSessionEvent, AlignmentRecorded, KeyQuestionAnswer,
        MarkedMisunderstanding, MisunderstandingMark, PersonalKeyQuestionAnswer,
        PersonalKeyQuestions, BREADTH_DEPTH_CHECK_PURPOSE,
    };

    let p = h.fresh().await;
    let owner_session = Uuid::from_u128(510);
    let member_session = Uuid::from_u128(511);
    let topic_id = Uuid::from_u128(512);
    let reference = |id: u128| ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    };
    let check_request = reference(513);
    let check_output = reference(514);
    let legacy_question = reference(515);
    let legacy_answer = reference(516);
    let adopted =
        |question_id: u128, proposal: u32, question: u128, edited: bool, points: &[u128]| {
            AdoptedKeyQuestion {
                question_id: Uuid::from_u128(question_id),
                proposal,
                question: reference(question),
                edited,
                misunderstandings: points.iter().map(|point| reference(*point)).collect(),
            }
        };
    let first_set = Uuid::from_u128(520);
    let second_set = Uuid::from_u128(521);
    let member_set = Uuid::from_u128(522);
    let owner_events = vec![
        AiSessionEvent::SessionOpened {
            session_id: owner_session,
            topic_id,
            owner_id: owner,
            title: legacy_question.clone(),
            purpose: legacy_question.clone(),
            question_limit: 10,
        },
        AiSessionEvent::QuestionAnswered {
            session_id: owner_session,
            owner_id: owner,
            question: check_request.clone(),
            answer: check_output.clone(),
        },
        AiSessionEvent::EvidenceUsed {
            output_id: check_output.clone(),
            purpose: BREADTH_DEPTH_CHECK_PURPOSE.into(),
            facilitation_mode: None,
            recipient_id: owner,
            model_id: "fixture".into(),
            assembly_version: "fixture".into(),
            used_content: vec![],
            used_event_ids: vec![],
            authorization_position: 0,
            excluded_count: 0,
            excluded_reason: String::new(),
        },
        AiSessionEvent::KeyQuestionsAdopted {
            session_id: owner_session,
            owner_id: owner,
            set_id: first_set,
            source: check_output.clone(),
            topic_version: 3,
            questions: vec![
                adopted(530, 1, 531, true, &[532, 533]),
                adopted(534, 2, 535, false, &[]),
            ],
        },
        AiSessionEvent::KeyQuestionsAdopted {
            session_id: owner_session,
            owner_id: owner,
            set_id: second_set,
            source: check_output.clone(),
            topic_version: 4,
            questions: vec![adopted(536, 2, 537, false, &[538])],
        },
        AiSessionEvent::QuestionAnswered {
            session_id: owner_session,
            owner_id: owner,
            question: legacy_question.clone(),
            answer: legacy_answer.clone(),
        },
    ];
    let mut candidate = batch(owner, 523, &[(owner_session, 0, owner_events.len())]);
    for (recorded, event) in candidate.events.iter_mut().zip(owner_events) {
        let event = DomainEvent::AiSession(event);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
    let set_event_ids = [
        candidate.events[3].header.event_id,
        candidate.events[4].header.event_id,
    ];
    let body = |id: u128, text: &str| ContentWrite {
        reference: reference(id),
        body: text.into(),
    };
    candidate.content_writes = vec![
        body(513, "check request"),
        body(514, "check output"),
        body(515, "legacy question"),
        body(516, "legacy answer"),
        body(531, "Edited first question"),
        body(532, "First point"),
        body(533, "Second point"),
        body(535, "Second question"),
        body(537, "Replacing question"),
        body(538, "Replacing point"),
    ];
    p.commit.commit(candidate).await.expect("owner sets commit");

    let member_events = vec![
        AiSessionEvent::SessionOpened {
            session_id: member_session,
            topic_id,
            owner_id: member,
            title: legacy_question.clone(),
            purpose: legacy_question.clone(),
            question_limit: 10,
        },
        AiSessionEvent::KeyQuestionsAdopted {
            session_id: member_session,
            owner_id: member,
            set_id: member_set,
            source: check_output.clone(),
            topic_version: 3,
            questions: vec![adopted(540, 1, 541, false, &[])],
        },
    ];
    let mut candidate = batch(member, 524, &[(member_session, 0, member_events.len())]);
    for (recorded, event) in candidate.events.iter_mut().zip(member_events) {
        let event = DomainEvent::AiSession(event);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
    candidate.content_writes = vec![body(541, "Member question")];
    p.commit.commit(candidate).await.expect("member set commit");

    let view = p
        .sessions
        .session_content(owner_session)
        .await
        .expect("owner view read")
        .expect("owner session");
    assert_eq!(
        view.key_question_sets
            .iter()
            .map(|set| (set.set_id, set.topic_version, set.source.clone()))
            .collect::<Vec<_>>(),
        vec![
            (first_set, 3, check_output.clone()),
            (second_set, 4, check_output.clone())
        ],
        "sets keep ledger order, identity, source and bound topic version"
    );
    assert_eq!(
        view.key_question_sets
            .iter()
            .map(|set| set.event_id)
            .collect::<Vec<_>>(),
        set_event_ids
    );
    let first = &view.key_question_sets[0];
    assert_eq!(first.questions.len(), 2);
    assert_eq!(first.questions[0].question_id, Uuid::from_u128(530));
    assert_eq!(first.questions[0].proposal, 1);
    assert!(first.questions[0].edited);
    assert_eq!(first.questions[0].question, "Edited first question");
    assert_eq!(first.questions[0].question_ref, reference(531));
    assert_eq!(
        first.questions[0].misunderstandings,
        vec![
            (reference(532), "First point".to_owned()),
            (reference(533), "Second point".to_owned())
        ]
    );
    assert!(!first.questions[1].edited);
    assert_eq!(first.questions[1].question, "Second question");
    assert!(first.questions[1].misunderstandings.is_empty());
    let second = &view.key_question_sets[1];
    assert_eq!(second.questions.len(), 1);
    assert_eq!(second.questions[0].question, "Replacing question");
    assert_eq!(
        second.questions[0].misunderstandings,
        vec![(reference(538), "Replacing point".to_owned())]
    );
    assert_eq!(
        view.breadth_depth_checks.len(),
        1,
        "check partition is unchanged"
    );
    assert_eq!(view.breadth_depth_checks[0].answer, "check output");
    assert_eq!(
        view.turns
            .iter()
            .map(|turn| turn.question.as_str())
            .collect::<Vec<_>>(),
        vec!["legacy question"],
        "sets never become turns"
    );
    assert_eq!(view.version, 6);

    let member_view = p
        .sessions
        .session_content(member_session)
        .await
        .expect("member view read")
        .expect("member session");
    assert_eq!(member_view.key_question_sets.len(), 1);
    assert_eq!(member_view.key_question_sets[0].set_id, member_set);
    assert_eq!(
        member_view.key_question_sets[0].questions[0].question,
        "Member question"
    );
    assert!(
        member_view
            .key_question_sets
            .iter()
            .all(|set| set.set_id != first_set && set.set_id != second_set),
        "a member's session never holds the owner's sets"
    );
    assert_eq!(
        p.sessions.session_content(owner_session).await.unwrap(),
        Some(view),
        "repeated reads retain identical facts"
    );

    // An understanding check with private answers decodes with the same values.
    let alignment_stream = Uuid::from_u128(525);
    let personal = PersonalKeyQuestions {
        session_id: owner_session,
        set_id: second_set,
        answers: vec![PersonalKeyQuestionAnswer {
            question_id: Uuid::from_u128(536),
            question: reference(537),
            answer: Some(reference(539)),
            misunderstandings: vec![MarkedMisunderstanding {
                misunderstanding: reference(538),
                mark: MisunderstandingMark::Disagree,
            }],
        }],
    };
    let recorded = DomainEvent::AlignmentRecorded(AlignmentRecorded {
        schema_version: 1,
        alignment_id: alignment_stream,
        topic_id,
        member: owner,
        topic_version: 4,
        answers: vec![KeyQuestionAnswer {
            question_id: Uuid::from_u128(526),
            answer: None,
            meaning_unclear: true,
        }],
        reason: reference(527),
        outcome: crate::AlignmentOutcome::Held,
        personal: Some(personal.clone()),
    });
    let mut candidate = batch(owner, 528, &[(alignment_stream, 0, 1)]);
    candidate.events[0].header.payload = canonicalize(&recorded);
    candidate.events[0].event = recorded;
    candidate.content_writes = vec![body(527, "reason"), body(539, "private answer")];
    p.commit
        .commit(candidate)
        .await
        .expect("personal alignment commit");
    let events = p
        .reader
        .load_events(alignment_stream)
        .await
        .expect("alignment read");
    assert_eq!(events.len(), 1);
    let DomainEvent::AlignmentRecorded(read) = &events[0].event else {
        panic!("an AlignmentRecorded event");
    };
    assert_eq!(read.personal.as_ref(), Some(&personal));
    transcript.push_str(
        "key_question_set_fold: ledger_order set_identity bound_topic_version edited_and_bodies turns_and_checks_unchanged no_cross_member_sets personal_answers_decode repeated_read\n",
    );
}

/// Only-me revisions use the existing source event and topic snapshot guard,
/// with no topic/alignment reaction or persisted cause.
async fn only_me_revision(
    h: &impl PersistenceHarness,
    owner: Uuid,
    recipient: Uuid,
    transcript: &mut String,
) {
    let topic = Uuid::from_u128(460);
    let material = Uuid::from_u128(461);
    let alignment = Uuid::from_u128(462);
    let other_topic = Uuid::from_u128(463);
    let replace_event = |candidate: &mut CommitBatch, event: DomainEvent| {
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
    };
    let open = |identity, topic| {
        let mut candidate = batch(owner, identity, &[(topic, 0, 1)]);
        let reference = candidate.content_writes[0].reference.clone();
        replace_event(
            &mut candidate,
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: topic,
                owner_id: owner,
                title: reference.clone(),
                purpose: reference,
            })),
        );
        candidate
    };
    let registered = || {
        let mut candidate = batch(owner, 466, &[(material, 0, 1)]);
        let reference = candidate.content_writes[0].reference.clone();
        replace_event(
            &mut candidate,
            DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                title: reference.clone(),
                body: reference,
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: crate::MaterialAudience::Registrant,
                registered_by: owner,
                attachment: None,
                offline: None,
            }),
        );
        candidate
    };
    let revised = |head| {
        let mut candidate = batch(owner, 467, &[(material, 1, 1)]);
        let body = ContentRef {
            content_id: Uuid::from_u128(24_467),
            version: 2,
        };
        let reason = ContentRef {
            content_id: Uuid::from_u128(25_467),
            version: 1,
        };
        candidate.content_writes = vec![
            ContentWrite {
                reference: body.clone(),
                body: "Only-me revised body".into(),
            },
            ContentWrite {
                reference: reason.clone(),
                body: "Only-me revision reason".into(),
            },
        ];
        candidate.topic_guard = Some(TopicSnapshotGuard::for_topic(topic, head));
        replace_event(
            &mut candidate,
            DomainEvent::MaterialRevised(crate::MaterialRevised {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                version: 2,
                body,
                reason,
                revised_by: owner,
                attachment: None,
            }),
        );
        candidate
    };
    let shared = || {
        let share = Uuid::from_u128(468);
        let mut candidate = batch(owner, 469, &[(share, 0, 1)]);
        candidate.content_writes.clear();
        candidate.expected_versions.push(ExpectedStreamVersion {
            stream_id: material,
            version: 1,
        });
        replace_event(
            &mut candidate,
            DomainEvent::ItemShared(crate::ItemShared {
                schema_version: 1,
                share_id: share,
                topic_id: topic,
                sharer: owner,
                recipients: vec![recipient],
                item: crate::SharedItem::Material {
                    material_id: material,
                },
            }),
        );
        candidate
    };

    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        p.commit.commit(open(464, topic)).await.unwrap();
        p.commit.commit(open(465, other_topic)).await.unwrap();
        let head = p
            .commit
            .commit(registered())
            .await
            .unwrap()
            .sequence_numbers[0];
        let candidate = revised(head);
        let before = replay(&p, "only_me_revision: before").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "only_me_revision_{stage:?}: injected failure"
        );
        let rolled_back = replay(&p, "only_me_revision: rollback").await;
        assert_eq!(
            rolled_back.events, before.events,
            "only_me_revision_{stage:?}: ledger must roll back atomically"
        );
        assert_eq!(rolled_back.watermark, before.watermark);
        for write in &candidate.content_writes {
            assert!(
                p.content.get(&write.reference).await.unwrap().is_none(),
                "only_me_revision_{stage:?}: no body or reason after rollback"
            );
        }
        assert!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "only_me_revision_{stage:?}: no failed receipt"
        );
        let receipt = p.commit.commit(candidate.clone()).await.unwrap();
        assert_eq!(receipt.sequence_numbers.len(), 1);
        assert_eq!(p.commit.commit(candidate.clone()).await.unwrap(), receipt);
        assert_eq!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .unwrap()
                .unwrap(),
            receipt
        );
        let replayed = replay(&p, "only_me_revision: replay").await;
        replayed.validate_gap_free().unwrap();
        assert_eq!(replayed.events.len(), before.events.len() + 1);
        let source = p.reader.load_events(material).await.unwrap();
        assert_eq!(
            source.len(),
            2,
            "only_me_revision: retry never appends twice"
        );
        assert_eq!(source[1], candidate.events[0]);
        assert_eq!(source[1].header.payload, canonicalize(&source[1].event));
        for write in &candidate.content_writes {
            assert_eq!(
                p.content.get(&write.reference).await.unwrap(),
                Some(write.body.clone())
            );
        }
        assert_eq!(p.reader.load_events(topic).await.unwrap().len(), 1);
        assert!(p.reader.load_events(alignment).await.unwrap().is_empty());
        assert_eq!(p.reader.load_events(other_topic).await.unwrap().len(), 1);
        transcript.push_str(&format!(
            "only_me_revision_{stage:?}: source_only atomic recovered retry replay canonical\n"
        ));
    }

    // A new share stream defeats an already-decided revision even when the
    // material's own expected stream version still matches.
    let p = h.fresh().await;
    p.commit.commit(open(464, topic)).await.unwrap();
    let head = p
        .commit
        .commit(registered())
        .await
        .unwrap()
        .sequence_numbers[0];
    let candidate = revised(head);
    p.commit.commit(shared()).await.unwrap();
    assert_eq!(
        p.commit.commit(candidate.clone()).await,
        Err(PortError::Conflict)
    );
    assert_eq!(p.reader.load_events(material).await.unwrap().len(), 1);
    for write in &candidate.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(
            &candidate.idempotency.key,
            candidate.idempotency.request_digest
        )
        .await
        .unwrap()
        .is_none());
    transcript
        .push_str("only_me_revision_share_inserted: conflict source_content_receipt_unchanged\n");

    // Both guarded transactions may start together, but only one can commit
    // from that snapshot. A share can never silently open a racing revision.
    let p = h.fresh().await;
    p.commit.commit(open(464, topic)).await.unwrap();
    let head = p
        .commit
        .commit(registered())
        .await
        .unwrap()
        .sequence_numbers[0];
    let revision = revised(head);
    let share = shared();
    let start = Arc::new(tokio::sync::Barrier::new(3));
    let mut tasks = Vec::new();
    for candidate in [revision.clone(), share.clone()] {
        let commit = p.commit.clone();
        let start = start.clone();
        tasks.push(tokio::spawn(async move {
            start.wait().await;
            commit.commit(candidate).await
        }));
    }
    start.wait().await;
    let mut committed = 0;
    let mut conflicts = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => committed += 1,
            Err(PortError::Conflict) => conflicts += 1,
            error => panic!("only_me_revision_share_race: unexpected {error:?}"),
        }
    }
    assert_eq!((committed, conflicts), (1, 1));
    let replayed = replay(&p, "only_me_revision_share_race").await;
    replayed.validate_gap_free().unwrap();
    assert_eq!(replayed.events.len(), 3);
    let revised = p.reader.load_events(material).await.unwrap().len() == 2;
    assert_eq!(
        p.reader
            .load_events(share.events[0].header.stream_id)
            .await
            .unwrap()
            .is_empty(),
        revised,
        "only_me_revision_share_race: exactly one guarded stream advances"
    );
    assert_eq!(
        p.commit
            .lookup_idempotent(
                &revision.idempotency.key,
                revision.idempotency.request_digest
            )
            .await
            .unwrap()
            .is_some(),
        revised
    );
    assert_eq!(
        p.commit
            .lookup_idempotent(&share.idempotency.key, share.idempotency.request_digest)
            .await
            .unwrap()
            .is_some(),
        !revised
    );
    for write in &revision.content_writes {
        assert_eq!(
            p.content.get(&write.reference).await.unwrap().is_some(),
            revised
        );
    }
    transcript.push_str("only_me_revision_share_race: ok=1 conflict=1 gap_free\n");
}

/// Judgment time of the tracer attachment commits; their reservations
/// straddle it.
const RESERVATION_JUDGED_AT: i64 = 1_700_000_000_000_000;

/// PDF tracer: attachment metadata commits in the same transaction as its
/// `MaterialRegistered` event and reads back exactly; a rejected or faulted
/// commit leaves no attachment row, and a material version owns at most one
/// row. Story 3.5: a revision records its own original under its version,
/// next to (never over) the earlier ones.
async fn material_attachment(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    let topic = Uuid::from_u128(400);
    let open = |identity: u128| {
        let mut candidate = batch(owner, identity, &[(topic, 0, 1)]);
        let title = candidate.content_writes[0].reference.clone();
        let event = DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
            topic_id: topic,
            owner_id: owner,
            title: title.clone(),
            purpose: title,
        }));
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        candidate
    };
    let attachment = |identity: u128| MaterialAttachment {
        channel: InputChannel::Pdf,
        blob: BlobRef::of(
            BlobKey(fixture_uuid(identity + 22_000)),
            format!("%PDF-1.7 conformance {identity}").as_bytes(),
        ),
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: None,
    };
    // An extraction outcome of story 3.5: `None` is a clean extraction.
    let original = |identity: u128, channel: InputChannel, issue: Option<ExtractionIssue>| {
        MaterialAttachment {
            channel,
            blob: BlobRef::of(
                BlobKey(fixture_uuid(identity + 22_000)),
                format!("{channel:?} conformance {identity}").as_bytes(),
            ),
            media_type: channel.media_types()[0].into(),
            extraction: if issue.is_some() {
                ExtractionState::Unconfirmed
            } else {
                ExtractionState::Extracted
            },
            extraction_issue: issue,
        }
    };
    let registered = |identity: u128,
                      stream: Uuid,
                      version: u64,
                      material_id: Uuid,
                      attachment: Option<MaterialAttachment>| {
        let mut candidate = batch(owner, identity, &[(stream, version, 1)]);
        let reference = candidate.content_writes[0].reference.clone();
        let event = DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id,
            topic_id: topic,
            title: reference.clone(),
            body: reference,
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: crate::MaterialAudience::TopicMembers,
            registered_by: owner,
            attachment: attachment.clone(),
            offline: None,
        });
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        candidate.attachment_writes = attachment
            .into_iter()
            .map(|attachment| AttachmentWrite {
                material_id,
                version: 1,
                topic_id: topic,
                attachment,
            })
            .collect();
        if !candidate.attachment_writes.is_empty() {
            candidate.reservation_judged_at_micros = Some(RESERVATION_JUDGED_AT);
        }
        candidate
    };
    // AD-12: every attachment commit needs an unexpired reservation.
    let reserve = |p: &PersistencePorts, identity: u128| {
        let content = p.content.clone();
        let key = attachment(identity).blob.key;
        async move {
            content
                .reserve_attachment(&AttachmentReservation {
                    key,
                    principal_id: owner,
                    topic_id: topic,
                    state: ReservationState::Reserved,
                    reserved_at_micros: RESERVATION_JUDGED_AT - 1,
                    expires_at_micros: RESERVATION_JUDGED_AT + 1,
                })
                .await
                .expect("material_attachment: reserve");
        }
    };
    let read = |p: &PersistencePorts, material_id: Uuid, scenario: &'static str| {
        let content = p.content.clone();
        async move { content.attachment(material_id, 1).await.expect(scenario) }
    };
    let read_version =
        |p: &PersistencePorts, material_id: Uuid, version: u64, scenario: &'static str| {
            let content = p.content.clone();
            async move {
                content
                    .attachment(material_id, version)
                    .await
                    .expect(scenario)
            }
        };

    let p = h.fresh().await;
    p.commit
        .commit(open(410))
        .await
        .expect("material_attachment: open");
    for identity in [413, 421, 422, 425] {
        reserve(&p, identity).await;
    }
    let material = Uuid::from_u128(411);
    let stream = Uuid::from_u128(412);
    let pdf = registered(413, stream, 0, material, Some(attachment(413)));
    let receipt = p
        .commit
        .commit(pdf.clone())
        .await
        .expect("material_attachment: commit");
    assert_eq!(
        read(&p, material, "material_attachment: read").await,
        Some(attachment(413)),
        "material_attachment: committed attachment must round-trip"
    );
    assert_eq!(
        p.commit
            .commit(pdf.clone())
            .await
            .expect("material_attachment: retry"),
        receipt,
        "material_attachment: retry replays the original receipt"
    );
    assert_eq!(
        read(&p, material, "material_attachment: reread").await,
        Some(attachment(413)),
        "material_attachment: retry must not change the attachment"
    );
    let markdown = Uuid::from_u128(414);
    p.commit
        .commit(registered(415, Uuid::from_u128(416), 0, markdown, None))
        .await
        .expect("material_attachment: markdown commit");
    assert_eq!(
        read(&p, markdown, "material_attachment: markdown read").await,
        None,
        "material_attachment: a material without attachment has none"
    );
    assert_eq!(
        read(
            &p,
            Uuid::from_u128(419),
            "material_attachment: unknown read"
        )
        .await,
        None,
        "material_attachment: an unknown material has none"
    );
    transcript.push_str("material_attachment: round_trip retry_stable absent_none\n");

    let stale_material = Uuid::from_u128(420);
    let stale = registered(421, stream, 0, stale_material, Some(attachment(421)));
    assert_eq!(
        p.commit.commit(stale.clone()).await,
        Err(PortError::Conflict),
        "material_attachment_stale: stale expected version must conflict"
    );
    assert_eq!(
        read(&p, stale_material, "material_attachment_stale: read").await,
        None,
        "material_attachment_stale: conflicting commit must leave no attachment"
    );
    assert!(
        p.commit
            .lookup_idempotent(&stale.idempotency.key, stale.idempotency.request_digest)
            .await
            .expect("material_attachment_stale: receipt lookup")
            .is_none(),
        "material_attachment_stale: conflicting commit must leave no receipt"
    );
    transcript.push_str("material_attachment_stale: conflict atomic\n");

    let duplicate_stream = Uuid::from_u128(423);
    let duplicate = registered(422, duplicate_stream, 0, material, Some(attachment(422)));
    assert_eq!(
        p.commit.commit(duplicate.clone()).await,
        Err(PortError::Conflict),
        "material_attachment_duplicate: an existing material attachment must conflict"
    );
    assert!(
        p.reader
            .load_events(duplicate_stream)
            .await
            .expect("material_attachment_duplicate: stream read")
            .is_empty(),
        "material_attachment_duplicate: conflicting commit must append no events"
    );
    assert!(
        p.content
            .get(&duplicate.content_writes[0].reference)
            .await
            .expect("material_attachment_duplicate: content read")
            .is_none(),
        "material_attachment_duplicate: conflicting commit must write no content"
    );
    assert_eq!(
        read(&p, material, "material_attachment_duplicate: read").await,
        Some(attachment(413)),
        "material_attachment_duplicate: the first attachment must stay unchanged"
    );
    transcript.push_str("material_attachment_duplicate: conflict unchanged\n");

    let faulted_material = Uuid::from_u128(424);
    let faulted_stream = Uuid::from_u128(426);
    let faulted = registered(
        425,
        faulted_stream,
        0,
        faulted_material,
        Some(attachment(425)),
    );
    h.fail_next_commit_at(CommitStage::IdempotencyRecord).await;
    assert!(
        matches!(
            p.commit.commit(faulted.clone()).await,
            Err(PortError::Unavailable(_))
        ),
        "material_attachment_fault: injected failure must be unavailable"
    );
    assert_eq!(
        read(&p, faulted_material, "material_attachment_fault: read").await,
        None,
        "material_attachment_fault: failed commit must leave no attachment"
    );
    assert!(
        p.reader
            .load_events(faulted_stream)
            .await
            .expect("material_attachment_fault: stream read")
            .is_empty(),
        "material_attachment_fault: failed commit must append no events"
    );
    p.commit
        .commit(faulted)
        .await
        .expect("material_attachment_fault: recovery");
    assert_eq!(
        read(
            &p,
            faulted_material,
            "material_attachment_fault: recovered read"
        )
        .await,
        Some(attachment(425)),
        "material_attachment_fault: recovery commits the attachment"
    );
    transcript.push_str("material_attachment_fault: unavailable atomic recovered\n");

    // Story 3.5: a non-Markdown revision records the new version's original
    // in its own row; every version reads back independently.
    let revised = |identity: u128,
                   stream: Uuid,
                   material_id: Uuid,
                   version: u64,
                   attachment: MaterialAttachment| {
        let mut candidate = batch(owner, identity, &[(stream, version - 1, 1)]);
        let reference = candidate.content_writes[0].reference.clone();
        let event = DomainEvent::MaterialRevised(crate::MaterialRevised {
            schema_version: 1,
            material_id,
            topic_id: topic,
            version,
            body: reference.clone(),
            reason: reference,
            revised_by: owner,
            attachment: Some(attachment.clone()),
        });
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        candidate.attachment_writes = vec![AttachmentWrite {
            material_id,
            version,
            topic_id: topic,
            attachment,
        }];
        candidate.reservation_judged_at_micros = Some(RESERVATION_JUDGED_AT);
        candidate
    };
    for identity in [432, 433, 434, 437] {
        reserve(&p, identity).await;
    }
    let versioned = Uuid::from_u128(430);
    let versioned_stream = Uuid::from_u128(431);
    let extracted = original(432, InputChannel::Pdf, None);
    let unconfirmed = original(
        433,
        InputChannel::Pdf,
        Some(ExtractionIssue::PageWithoutText),
    );
    p.commit
        .commit(registered(
            432,
            versioned_stream,
            0,
            versioned,
            Some(extracted.clone()),
        ))
        .await
        .expect("material_attachment_version: v1 commit");
    p.commit
        .commit(revised(
            433,
            versioned_stream,
            versioned,
            2,
            unconfirmed.clone(),
        ))
        .await
        .expect("material_attachment_version: v2 commit");
    assert_eq!(
        read_version(&p, versioned, 1, "material_attachment_version: v1 read").await,
        Some(extracted.clone()),
        "material_attachment_version: the extracted v1 original must stay readable"
    );
    assert_eq!(
        read_version(&p, versioned, 2, "material_attachment_version: v2 read").await,
        Some(unconfirmed.clone()),
        "material_attachment_version: the unconfirmed v2 original keeps its issue"
    );
    assert_eq!(
        read_version(&p, versioned, 3, "material_attachment_version: v3 read").await,
        None,
        "material_attachment_version: an unwritten version has none"
    );
    assert_eq!(
        read_version(&p, material, 2, "material_attachment_version: other read").await,
        None,
        "material_attachment_version: versions are per material"
    );
    transcript.push_str(
        "material_attachment_version: v2_committed versions_independent \
         extracted_unconfirmed_issue unwritten_none\n",
    );

    let duplicate = revised(
        434,
        versioned_stream,
        versioned,
        3,
        original(434, InputChannel::Pdf, None),
    );
    // Same (material, version) as the committed v2 at the current stream
    // version: only the attachment row can conflict.
    let mut duplicate_version = duplicate.clone();
    duplicate_version.expected_versions[0].version = 2;
    duplicate_version.attachment_writes[0].version = 2;
    assert_eq!(
        p.commit.commit(duplicate_version.clone()).await,
        Err(PortError::Conflict),
        "material_attachment_version_duplicate: an existing material version must conflict"
    );
    assert_eq!(
        p.reader
            .load_events(versioned_stream)
            .await
            .expect("material_attachment_version_duplicate: stream read")
            .len(),
        2,
        "material_attachment_version_duplicate: conflicting commit must append no events"
    );
    assert!(
        p.content
            .get(&duplicate_version.content_writes[0].reference)
            .await
            .expect("material_attachment_version_duplicate: content read")
            .is_none(),
        "material_attachment_version_duplicate: conflicting commit must write no content"
    );
    assert!(
        p.commit
            .lookup_idempotent(
                &duplicate_version.idempotency.key,
                duplicate_version.idempotency.request_digest
            )
            .await
            .expect("material_attachment_version_duplicate: receipt lookup")
            .is_none(),
        "material_attachment_version_duplicate: conflicting commit must leave no receipt"
    );
    assert_eq!(
        read_version(
            &p,
            versioned,
            2,
            "material_attachment_version_duplicate: read"
        )
        .await,
        Some(unconfirmed),
        "material_attachment_version_duplicate: the committed v2 must stay unchanged"
    );
    assert_eq!(
        p.content
            .reservation(&original(434, InputChannel::Pdf, None).blob.key)
            .await
            .expect("material_attachment_version_duplicate: reservation read")
            .map(|reservation| reservation.state),
        Some(ReservationState::Reserved),
        "material_attachment_version_duplicate: the conflicting reservation stays reserved"
    );
    p.commit
        .commit(duplicate)
        .await
        .expect("material_attachment_version_duplicate: next version commits");
    assert_eq!(
        read_version(
            &p,
            versioned,
            3,
            "material_attachment_version_duplicate: v3 read"
        )
        .await,
        Some(original(434, InputChannel::Pdf, None)),
        "material_attachment_version_duplicate: the next version keeps its original"
    );
    transcript
        .push_str("material_attachment_version_duplicate: conflict atomic unchanged next_ok\n");

    let docx = Uuid::from_u128(435);
    let docx_original = original(437, InputChannel::Docx, None);
    p.commit
        .commit(registered(
            437,
            Uuid::from_u128(436),
            0,
            docx,
            Some(docx_original.clone()),
        ))
        .await
        .expect("material_attachment_docx: commit");
    assert_eq!(
        read(&p, docx, "material_attachment_docx: read").await,
        Some(docx_original),
        "material_attachment_docx: a DOCX original must round-trip"
    );
    transcript.push_str("material_attachment_docx: round_trip\n");

    // Story 3.6: an image original is always a contributor's unconfirmed
    // interpretation; a new version may change the image format.
    let image = |identity: u128, media_type: &str| MaterialAttachment {
        channel: InputChannel::Image,
        blob: BlobRef::of(
            BlobKey(fixture_uuid(identity + 22_000)),
            format!("{media_type} conformance {identity}").as_bytes(),
        ),
        media_type: media_type.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::ContributorInterpretation),
    };
    for identity in [440, 441] {
        reserve(&p, identity).await;
    }
    let pictured = Uuid::from_u128(438);
    let pictured_stream = Uuid::from_u128(439);
    let png = image(440, PNG_MEDIA_TYPE);
    let jpeg = image(441, JPEG_MEDIA_TYPE);
    p.commit
        .commit(registered(
            440,
            pictured_stream,
            0,
            pictured,
            Some(png.clone()),
        ))
        .await
        .expect("material_attachment_image: v1 commit");
    p.commit
        .commit(revised(441, pictured_stream, pictured, 2, jpeg.clone()))
        .await
        .expect("material_attachment_image: v2 commit");
    assert_eq!(
        read_version(&p, pictured, 1, "material_attachment_image: v1 read").await,
        Some(png),
        "material_attachment_image: the PNG v1 original keeps its contributor reason"
    );
    assert_eq!(
        read_version(&p, pictured, 2, "material_attachment_image: v2 read").await,
        Some(jpeg),
        "material_attachment_image: the JPEG v2 original must round-trip"
    );
    transcript.push_str("material_attachment_image: round_trip contributor_unconfirmed v2\n");

    // Story 3.7: an offline record commits with no attachment row; its kind
    // and participation context round-trip in the stored event.
    let offline = Uuid::from_u128(442);
    let offline_stream = Uuid::from_u128(443);
    let mut candidate = batch(owner, 444, &[(offline_stream, 0, 1)]);
    let reference = candidate.content_writes[0].reference.clone();
    let event = DomainEvent::MaterialRegistered(crate::MaterialRegistered {
        schema_version: 1,
        material_id: offline,
        topic_id: topic,
        title: reference.clone(),
        body: reference.clone(),
        original_location: None,
        source_revision: None,
        authored_at_micros: Some(RESERVATION_JUDGED_AT),
        audience: crate::MaterialAudience::TopicMembers,
        registered_by: owner,
        attachment: None,
        offline: Some(crate::OfflineRecord {
            kind: crate::OfflineKind::Missing,
            participation_context: reference,
        }),
    });
    candidate.events[0].header.payload = canonicalize(&event);
    candidate.events[0].event = event.clone();
    p.commit
        .commit(candidate)
        .await
        .expect("material_offline: commit");
    let stream = p
        .reader
        .load_events(offline_stream)
        .await
        .expect("material_offline: stream read");
    assert_eq!(stream.len(), 1, "material_offline: one registration");
    assert_eq!(
        stream[0].event, event,
        "material_offline: the offline record must round-trip"
    );
    assert_eq!(
        stream[0].header.payload,
        canonicalize(&event),
        "material_offline: the canonical payload must round-trip"
    );
    assert_eq!(
        read(&p, offline, "material_offline: attachment read").await,
        None,
        "material_offline: an offline record has no attachment row"
    );
    transcript.push_str("material_offline: round_trip missing no_attachment\n");

    // Story 3.8: source facts and their caused topic/alignment reactions are
    // one retryable transaction and retain the cause through stored codecs.
    for lost in [false, true] {
        let p = h.fresh().await;
        p.commit
            .commit(open(450))
            .await
            .expect("material_withdrawal: open");
        let material = Uuid::from_u128(451);
        let alignment = Uuid::from_u128(452);
        p.commit
            .commit(registered(453, material, 0, material, None))
            .await
            .expect("material_withdrawal: register");
        let mut candidate = batch(
            owner,
            454,
            &[(material, 1, 1), (topic, 1, 1), (alignment, 0, 1)],
        );
        let reference = candidate.content_writes[0].reference.clone();
        let cause = crate::ChangeCause {
            kind: if lost {
                crate::ChangeCauseKind::MaterialAccessLost
            } else {
                crate::ChangeCauseKind::MaterialWithdrawn
            },
            target: crate::ChangeTarget::Material { id: material },
            event_id: candidate.events[0].header.event_id,
        };
        let source = if lost {
            DomainEvent::MaterialAccessLost(crate::MaterialAccessLost {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                reported_by: owner,
                reason: reference.clone(),
            })
        } else {
            DomainEvent::MaterialWithdrawn(crate::MaterialWithdrawn {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                withdrawn_by: owner,
                reason: reference.clone(),
            })
        };
        let events = [
            source,
            DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                advanced_by: owner,
                material_id: Some(material),
                material_version: Some(1),
                cause: Some(cause.clone()),
            }),
            DomainEvent::AlignmentInvalidated(crate::AlignmentInvalidated {
                schema_version: 1,
                alignment_id: alignment,
                topic_id: topic,
                member: owner,
                topic_version: 2,
                material_id: Some(material),
                material_version: Some(1),
                cause: Some(cause.clone()),
            }),
        ];
        for (index, (record, event)) in candidate.events.iter_mut().zip(events.iter()).enumerate() {
            record.header.payload = canonicalize(event);
            record.event = event.clone();
            if index > 0 {
                record.header.causation_id = cause.event_id;
            }
        }
        h.fail_next_commit_at(CommitStage::AfterFirstEvent).await;
        assert!(matches!(
            p.commit.commit(candidate.clone()).await,
            Err(PortError::Unavailable(_))
        ));
        assert_eq!(
            p.reader
                .load_events(material)
                .await
                .expect("material_withdrawal: rollback")
                .len(),
            1
        );
        assert!(p
            .content
            .get(&reference)
            .await
            .expect("material_withdrawal: reason rollback")
            .is_none());
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("material_withdrawal: recovery");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("material_withdrawal: retry"),
            receipt
        );
        for (index, stream) in [material, topic, alignment].into_iter().enumerate() {
            let stored = p
                .reader
                .load_events(stream)
                .await
                .expect("material_withdrawal: read");
            let stored = stored.last().expect("material_withdrawal: appended");
            assert_eq!(stored.event, events[index]);
            assert_eq!(stored.header.payload, canonicalize(&events[index]));
            assert_eq!(
                stored.header.causation_id,
                candidate.events[index].header.causation_id
            );
        }
        transcript.push_str(if lost {
            "material_access_lost: atomic recovered replay cause_round_trip\n"
        } else {
            "material_withdrawn: atomic recovered replay cause_round_trip\n"
        });
    }
}

/// Story 3.11: every backend runs the same objection/review/reaction transaction,
/// including failed writes, replay, stream guards and objection-only attribution.
async fn objection_correction(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    let topic = Uuid::from_u128(600);
    let claim = Uuid::from_u128(601);
    let objection = Uuid::from_u128(602);
    let material = Uuid::from_u128(603);
    let alignment = Uuid::from_u128(604);
    let replace_events = |candidate: &mut CommitBatch, events: Vec<DomainEvent>| {
        assert_eq!(candidate.events.len(), events.len());
        for (record, event) in candidate.events.iter_mut().zip(events) {
            record.header.payload = canonicalize(&event);
            record.event = event;
        }
    };
    let seed = || {
        let mut candidate = batch(
            owner,
            600,
            &[
                (topic, 0, 1),
                (material, 0, 1),
                (claim, 0, 1),
                (objection, 0, 1),
                (alignment, 0, 1),
            ],
        );
        let reference = candidate.content_writes[0].reference.clone();
        replace_events(
            &mut candidate,
            vec![
                DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                    topic_id: topic,
                    owner_id: owner,
                    title: reference.clone(),
                    purpose: reference.clone(),
                })),
                DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                    schema_version: 1,
                    material_id: material,
                    topic_id: topic,
                    title: reference.clone(),
                    body: reference.clone(),
                    original_location: None,
                    source_revision: None,
                    authored_at_micros: None,
                    audience: crate::MaterialAudience::TopicMembers,
                    registered_by: owner,
                    attachment: None,
                    offline: None,
                }),
                DomainEvent::ClaimRecorded(crate::ClaimRecorded {
                    schema_version: 1,
                    claim_id: claim,
                    topic_id: topic,
                    body: reference.clone(),
                    form: crate::ContributionForm::Claim,
                    state: crate::EpistemicState::Uncertainty,
                    evidence: vec![],
                    condition: None,
                    scope: None,
                    review_result: None,
                    contributor: owner,
                }),
                DomainEvent::ObjectionRaised(crate::ObjectionRaised {
                    schema_version: 1,
                    objection_id: objection,
                    topic_id: topic,
                    claim_id: claim,
                    claim_version: 1,
                    cited_evidence: None,
                    reason: reference.clone(),
                    raised_by: owner,
                }),
                DomainEvent::AlignmentRecorded(crate::AlignmentRecorded {
                    schema_version: 1,
                    alignment_id: alignment,
                    topic_id: topic,
                    member: owner,
                    topic_version: 1,
                    answers: vec![],
                    reason: reference,
                    outcome: crate::AlignmentOutcome::Aligned,
                    personal: None,
                }),
            ],
        );
        candidate
    };
    let correction = |head| {
        let mut candidate = batch(
            owner,
            601,
            &[
                (claim, 1, 1),
                (objection, 1, 1),
                (topic, 1, 1),
                (alignment, 1, 1),
                (material, 1, 0),
            ],
        );
        candidate.topic_guard = Some(TopicSnapshotGuard::for_topic(topic, head));
        let reference = candidate.content_writes[0].reference.clone();
        let review_event_id = candidate.events[0].header.event_id;
        let cause = crate::ChangeCause {
            kind: crate::ChangeCauseKind::ClaimCorrected,
            target: crate::ChangeTarget::Claim { id: claim },
            event_id: review_event_id,
        };
        replace_events(
            &mut candidate,
            vec![
                DomainEvent::ClaimReviewed(crate::ClaimReviewed {
                    schema_version: 1,
                    claim_id: claim,
                    topic_id: topic,
                    state: crate::EpistemicState::VerifiedFact,
                    evidence: vec![crate::MaterialCitation {
                        material_id: material,
                        version: 1,
                    }],
                    condition: None,
                    result: reference,
                    reviewer: owner,
                }),
                DomainEvent::ObjectionResolved(crate::ObjectionResolved {
                    schema_version: 1,
                    objection_id: objection,
                    topic_id: topic,
                    claim_id: claim,
                    status: crate::ObjectionStatus::Accepted,
                    resolved_by: owner,
                    known_reason: None,
                    review_event_id: Some(review_event_id),
                }),
                DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
                    schema_version: 1,
                    topic_id: topic,
                    material_id: None,
                    material_version: None,
                    cause: Some(cause.clone()),
                    advanced_by: owner,
                }),
                DomainEvent::AlignmentInvalidated(crate::AlignmentInvalidated {
                    schema_version: 1,
                    alignment_id: alignment,
                    topic_id: topic,
                    member: owner,
                    topic_version: 2,
                    material_id: None,
                    material_version: None,
                    cause: Some(cause),
                }),
            ],
        );
        for record in candidate.events.iter_mut().skip(1) {
            record.header.causation_id = review_event_id;
        }
        candidate
    };
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        let seeded = p.commit.commit(seed()).await.expect("objection: seed");
        let head = *seeded
            .sequence_numbers
            .last()
            .expect("objection: seed head");
        let candidate = correction(head);
        h.fail_next_commit_at(stage).await;
        assert!(matches!(
            p.commit.commit(candidate.clone()).await,
            Err(PortError::Unavailable(_))
        ));
        let before = replay(&p, "objection: rollback").await;
        assert_eq!(before.events.len(), 5, "objection: no partial correction");
        for stream in [claim, objection, topic, alignment, material] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 1);
        }
        assert!(p
            .content
            .get(&candidate.content_writes[0].reference)
            .await
            .unwrap()
            .is_none());
        assert!(p
            .commit
            .lookup_idempotent(
                &candidate.idempotency.key,
                candidate.idempotency.request_digest
            )
            .await
            .unwrap()
            .is_none());
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("objection: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("objection: retry"),
            receipt
        );
        let after = replay(&p, "objection: replay").await;
        assert_eq!(after.events.len(), 9);
        after.validate_gap_free().unwrap();
        for (index, stream) in [claim, objection, topic, alignment].into_iter().enumerate() {
            let stored = p.reader.load_events(stream).await.unwrap();
            assert_eq!(stored.len(), 2);
            assert_eq!(stored[1], candidate.events[index]);
        }
        let mut conflict = candidate.clone();
        conflict.idempotency.key.key = Uuid::from_u128(602);
        assert!(matches!(
            p.commit.commit(conflict.clone()).await,
            Err(PortError::Conflict)
        ));
        assert!(p
            .commit
            .lookup_idempotent(
                &conflict.idempotency.key,
                conflict.idempotency.request_digest
            )
            .await
            .unwrap()
            .is_none());
        let mut digest_conflict = candidate.clone();
        digest_conflict.idempotency.request_digest = [2; 32];
        assert!(matches!(
            p.commit.commit(digest_conflict).await,
            Err(PortError::Conflict)
        ));
        assert_eq!(replay(&p, "objection: conflicts").await.events.len(), 9);
        transcript.push_str(&format!("objection_correction_{stage:?}: atomic recovered retry conflict uuid_cause_round_trip\n"));
    }

    // A stale guard on any one dependency, including read-only evidence, must
    // roll back the entire correction even while the topic snapshot is current.
    let p = h.fresh().await;
    let seeded = p.commit.commit(seed()).await.unwrap();
    let candidate = correction(*seeded.sequence_numbers.last().unwrap());
    for (index, dependency) in ["claim", "objection", "topic", "alignment", "evidence"]
        .into_iter()
        .enumerate()
    {
        let mut stale = candidate.clone();
        stale.expected_versions[index].version = 0;
        assert!(matches!(
            p.commit.commit(stale.clone()).await,
            Err(PortError::Conflict)
        ));
        assert_eq!(
            replay(&p, "objection: stale dependency").await.events.len(),
            5
        );
        assert!(p
            .content
            .get(&stale.content_writes[0].reference)
            .await
            .unwrap()
            .is_none());
        assert!(p
            .commit
            .lookup_idempotent(&stale.idempotency.key, stale.idempotency.request_digest)
            .await
            .unwrap()
            .is_none());
        transcript.push_str(&format!("objection_guard_{dependency}: conflict atomic\n"));
    }

    // Each objection variant on a newly attributed stream must participate in
    // the topic guard, without requiring a claim or topic stream write.
    for (index, event) in [
        DomainEvent::ObjectionRaised(crate::ObjectionRaised {
            schema_version: 1,
            objection_id: Uuid::from_u128(610),
            topic_id: topic,
            claim_id: claim,
            claim_version: 1,
            cited_evidence: None,
            reason: ContentRef {
                content_id: Uuid::from_u128(10600),
                version: 1,
            },
            raised_by: owner,
        }),
        DomainEvent::ObjectionPositionMaintained(crate::ObjectionPositionMaintained {
            schema_version: 1,
            objection_id: Uuid::from_u128(611),
            topic_id: topic,
            claim_id: claim,
            member: owner,
            known_reason: None,
        }),
        DomainEvent::ObjectionResolved(crate::ObjectionResolved {
            schema_version: 1,
            objection_id: Uuid::from_u128(612),
            topic_id: topic,
            claim_id: claim,
            status: crate::ObjectionStatus::Rejected,
            resolved_by: owner,
            known_reason: None,
            review_event_id: None,
        }),
    ]
    .into_iter()
    .enumerate()
    {
        let p = h.fresh().await;
        let seeded = p.commit.commit(seed()).await.unwrap();
        let head = *seeded.sequence_numbers.last().unwrap();
        let stream = Uuid::from_u128(610 + index as u128);
        let mut changed = batch(owner, 610 + index as u128, &[(stream, 0, 1)]);
        replace_events(&mut changed, vec![event]);
        let changed_receipt = p.commit.commit(changed).await.unwrap();
        let mut guarded = batch(owner, 620 + index as u128, &[]);
        guarded.topic_guard = Some(TopicSnapshotGuard::for_topic(topic, head));
        assert!(matches!(
            p.commit.commit(guarded.clone()).await,
            Err(PortError::Conflict)
        ));
        assert!(p
            .content
            .get(&guarded.content_writes[0].reference)
            .await
            .unwrap()
            .is_none());
        guarded.topic_guard = Some(TopicSnapshotGuard::for_topic(
            topic,
            changed_receipt.sequence_numbers[0],
        ));
        p.commit
            .commit(guarded)
            .await
            .expect("objection: refreshed topic guard");
        transcript.push_str(&format!(
            "objection_attribution_{index}: stale_conflict refreshed_ok\n"
        ));
    }
}

async fn concurrent_reads(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    in_flight_reads(h, owner).await;
    let p = h.fresh().await;
    let start = Arc::new(tokio::sync::Barrier::new(9));
    let mut tasks = Vec::new();
    for index in 0..8 {
        let commit = p.commit.clone();
        let start = start.clone();
        tasks.push(tokio::spawn(async move {
            start.wait().await;
            commit
                .commit(batch(
                    owner,
                    100 + index,
                    &[(Uuid::from_u128(1000 + index), 0, 3)],
                ))
                .await
                .expect("concurrent_different_streams")
        }));
    }
    start.wait().await;
    let mut cursor = LedgerPosition::ZERO;
    let mut observed = Vec::new();
    loop {
        let read = p
            .reader
            .load_events_after_global(cursor, &EventScope::All)
            .await
            .expect("global_monotonicity");
        read.validate_gap_free().expect("snapshot_read: gap free");
        assert!(
            read.watermark >= cursor,
            "global_monotonicity: watermark regression"
        );
        assert_eq!(read.events.len() % 3, 0, "snapshot_read: partial batch");
        for event in &read.events {
            assert!(
                event.cursor > cursor,
                "global_monotonicity: late event below watermark"
            );
        }
        observed.extend(read.events);
        cursor = read.watermark;
        for index in 0..8 {
            let stream = p
                .reader
                .load_events(Uuid::from_u128(1000 + index))
                .await
                .expect("snapshot_read");
            assert!(
                stream.is_empty() || stream.len() == 3,
                "snapshot_read: partial stream"
            );
        }
        if tasks.iter().all(|task| task.is_finished()) {
            break;
        }
        tokio::task::yield_now().await;
    }
    let mut receipts = Vec::new();
    for task in tasks {
        receipts.push(task.await.expect("concurrent_different_streams"));
    }
    let final_read = p
        .reader
        .load_events_after_global(cursor, &EventScope::All)
        .await
        .expect("global_monotonicity: final read");
    final_read
        .validate_gap_free()
        .expect("global_monotonicity final");
    observed.extend(final_read.events);
    assert_eq!(observed.len(), 24, "global_monotonicity: missing events");
    for chunk in observed.as_chunks::<3>().0 {
        assert!(
            chunk
                .iter()
                .all(|e| e.recorded.header.stream_id == chunk[0].recorded.header.stream_id),
            "concurrent_different_streams: interleaved batch"
        );
        assert_eq!(
            chunk.iter().map(|e| e.stream_version).collect::<Vec<_>>(),
            vec![1, 2, 3],
            "concurrent_different_streams: stream ordering"
        );
        assert!(
            receipts
                .iter()
                .any(|r| r.sequence_numbers == chunk.iter().map(|e| e.cursor).collect::<Vec<_>>()),
            "concurrent_different_streams: receipt ordering"
        );
    }
    transcript.push_str("concurrent_different_streams: ok=8 contiguous_batches\nsnapshot_read: all_or_none gap_free\nglobal_monotonicity: no_late_events\n");
}

async fn in_flight_reads(h: &impl PersistenceHarness, owner: Uuid) {
    let p = h.fresh().await;
    let x = Uuid::from_u128(2000);
    let y = Uuid::from_u128(2001);
    let x2 = Uuid::from_u128(2002);
    let y2 = Uuid::from_u128(2003);
    let held_batch = batch(owner, 200, &[(x, 0, 1), (x2, 0, 2)]);
    let expected_held = held_batch.clone();
    let hold = h.hold_next_commit_at(CommitStage::AfterFirstEvent).await;
    let commit = p.commit.clone();
    let held = tokio::spawn(async move { commit.commit(held_batch).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), hold.wait_held())
        .await
        .expect("snapshot_read: writer must be held in flight");
    assert!(!held.is_finished(), "snapshot_read: hold must stop commit");
    for stream in [x, x2] {
        assert!(
            p.reader
                .load_events(stream)
                .await
                .expect("snapshot_read: held stream")
                .is_empty(),
            "snapshot_read: held stream must be invisible"
        );
    }
    assert_eq!(
        p.content
            .get(&expected_held.content_writes[0].reference)
            .await
            .expect("snapshot_read: held content"),
        None,
        "snapshot_read: held content must be invisible"
    );
    assert_eq!(
        p.commit
            .lookup_idempotent(
                &expected_held.idempotency.key,
                expected_held.idempotency.request_digest
            )
            .await
            .expect("snapshot_read: held receipt"),
        None,
        "snapshot_read: held receipt must be invisible"
    );

    let commit = p.commit.clone();
    let mut other = tokio::spawn(async move {
        commit
            .commit(batch(owner, 201, &[(y, 0, 1), (y2, 0, 2)]))
            .await
    });
    // A nonblocking backend can finish Y before R; an ordering barrier may
    // instead keep both waiting until X is released.
    let other_result = tokio::time::timeout(std::time::Duration::from_millis(100), &mut other)
        .await
        .ok();
    let reader = p.reader.clone();
    let mut reading = tokio::spawn(async move {
        reader
            .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
            .await
    });
    let read_result = tokio::time::timeout(std::time::Duration::from_millis(100), &mut reading)
        .await
        .ok();
    if let Some(result) = &read_result {
        let before_release = result
            .as_ref()
            .expect("snapshot_read: held global task")
            .as_ref()
            .expect("snapshot_read: held global read");
        assert!(
            before_release
                .events
                .iter()
                .all(|event| ![x, x2].contains(&event.recorded.header.stream_id)),
            "snapshot_read: held batch visible before release"
        );
    }
    assert!(!held.is_finished(), "snapshot_read: writer escaped hold");
    hold.release();
    held.await
        .expect("snapshot_read: held task")
        .expect("snapshot_read: held commit");
    match other_result {
        Some(result) => result,
        None => other.await,
    }
    .expect("snapshot_read: concurrent task")
    .expect("snapshot_read: concurrent commit");
    let read = match read_result {
        Some(result) => result,
        None => reading.await,
    }
    .expect("snapshot_read: overlapping read task")
    .expect("snapshot_read: overlapping global read");
    read.validate_gap_free()
        .expect("snapshot_read: in-flight gap free");
    for streams in [[x, x2], [y, y2]] {
        let counts = streams.map(|stream| {
            read.events
                .iter()
                .filter(|event| event.recorded.header.stream_id == stream)
                .count()
        });
        assert!(
            counts == [0, 0] || counts == [1, 2],
            "snapshot_read: partial multistream batch"
        );
    }
    let all = replay(&p, "snapshot_read: completed global read").await;
    all.validate_gap_free()
        .expect("snapshot_read: completed gap free");
    for expected in [&expected_held, &batch(owner, 201, &[(y, 0, 1), (y2, 0, 2)])] {
        let streams = expected
            .expected_versions
            .iter()
            .map(|version| version.stream_id)
            .collect::<Vec<_>>();
        assert_eq!(
            all.events
                .iter()
                .filter(|event| streams.contains(&event.recorded.header.stream_id))
                .map(|event| (&event.recorded.event, event.recorded.header.stream_id))
                .collect::<Vec<_>>(),
            expected
                .events
                .iter()
                .map(|event| (&event.event, event.header.stream_id))
                .collect::<Vec<_>>(),
            "snapshot_read: completed batch identities"
        );
    }
    let identity = |event: &crate::ports::realtime::SequencedEvent| {
        (
            event.cursor,
            event.recorded.header.stream_id,
            event.stream_version,
        )
    };
    assert_eq!(
        all.events
            .iter()
            .filter(|event| event.cursor <= read.watermark)
            .map(identity)
            .collect::<Vec<_>>(),
        read.events.iter().map(identity).collect::<Vec<_>>(),
        "global_monotonicity: late event below observed watermark"
    );
    let suffix = p
        .reader
        .load_events_after_global(read.watermark, &EventScope::All)
        .await
        .expect("global_monotonicity: continue observed cursor");
    suffix
        .validate_gap_free()
        .expect("global_monotonicity: suffix gap free");
    assert_eq!(
        all.events.iter().map(identity).collect::<Vec<_>>(),
        read.events
            .iter()
            .chain(&suffix.events)
            .map(identity)
            .collect::<Vec<_>>(),
        "global_monotonicity: exact prefix and suffix identities"
    );
    assert_eq!(
        read.events.len() + suffix.events.len(),
        6,
        "global_monotonicity: cursor continuation lost events"
    );
}

fn version(generation: u64, checkpoint: u64) -> ProjectionVersion {
    ProjectionVersion {
        generation,
        checkpoint: LedgerPosition(checkpoint),
    }
}

async fn projections(h: &impl PersistenceHarness, transcript: &mut String) {
    let p = h.fresh().await;
    let keys = vec!["a".into(), "b".into(), "c".into(), "sentinel".into()];
    let other = ProjectionSnapshot {
        version: version(1, 7),
        states: BTreeMap::from([
            ("a".into(), vec![70]),
            ("b".into(), vec![71]),
            ("sentinel".into(), vec![72]),
        ]),
    };
    p.projections
        .publish_rebuild(
            "other_view",
            version(0, 0),
            other.version,
            other.states.clone(),
        )
        .await
        .expect("projection_names: seed");
    let initial = p
        .projections
        .read("view", &keys)
        .await
        .expect("projection_unpublished");
    assert_eq!(initial.version, version(0, 0), "projection_unpublished");
    assert!(
        initial.states.is_empty(),
        "projection_unpublished: empty state"
    );
    assert_eq!(
        p.projections
            .publish_incremental(
                "view",
                version(0, 0),
                version(0, 0),
                vec![ProjectionWrite::Put {
                    key: "c".into(),
                    state: vec![99],
                }],
            )
            .await
            .expect_err("projection_initial_equal_checkpoint"),
        PortError::Conflict,
        "projection_initial_equal_checkpoint"
    );
    assert_eq!(
        p.projections
            .read("view", &keys)
            .await
            .expect("projection_initial_equal_checkpoint"),
        initial,
        "projection_initial_equal_checkpoint: mutation"
    );
    for (name, expected, next) in [
        ("view", version(0, 0), version(0, 10)),
        ("view", version(0, 10), version(0, 19)),
    ] {
        let mut tasks = Vec::new();
        let start = Arc::new(tokio::sync::Barrier::new(9));
        for index in 0..8u8 {
            let store = p.projections.clone();
            let start = start.clone();
            tasks.push(tokio::spawn(async move {
                start.wait().await;
                let mut writes = vec![ProjectionWrite::Put {
                    key: "a".into(),
                    state: vec![next.checkpoint.0 as u8, index],
                }];
                if expected == version(0, 0) {
                    writes.push(ProjectionWrite::Put {
                        key: "sentinel".into(),
                        state: vec![88],
                    });
                }
                let result = store
                    .publish_incremental(name, expected, next, writes)
                    .await;
                (result, index)
            }));
        }
        start.wait().await;
        loop {
            let snapshot = p
                .projections
                .read(name, &keys)
                .await
                .expect("projection_snapshot concurrent read");
            assert!(
                snapshot.version == expected || snapshot.version == next,
                "projection_snapshot: impossible version"
            );
            if snapshot.version == version(0, 0) {
                assert!(
                    snapshot.states.is_empty(),
                    "projection_snapshot: unpublished state"
                );
            } else {
                assert_eq!(
                    snapshot.states.len(),
                    2,
                    "projection_snapshot: state/version split"
                );
                assert_eq!(
                    snapshot.states["a"][0], snapshot.version.checkpoint.0 as u8,
                    "projection_snapshot: state/version split"
                );
                assert_eq!(
                    snapshot.states["sentinel"],
                    vec![88],
                    "projection_snapshot: retained sentinel"
                );
            }
            if tasks.iter().all(|task| task.is_finished()) {
                break;
            }
            tokio::task::yield_now().await;
        }
        let mut winner = None;
        let mut conflicts = 0;
        for task in tasks {
            let (result, index) = task.await.expect("projection_concurrent");
            match result {
                Ok(()) => {
                    assert!(
                        winner.replace(index).is_none(),
                        "projection_concurrent: multiple winners"
                    );
                }
                Err(PortError::Conflict) => conflicts += 1,
                Err(PortError::Unavailable(message)) => panic!("projection_concurrent: {message}"),
                Err(PortError::Denied) => panic!("projection_concurrent: denied"),
                Err(PortError::NotFound) => panic!("projection_concurrent: not found"),
            }
        }
        assert_eq!(
            (usize::from(winner.is_some()), conflicts),
            (1, 7),
            "projection_concurrent"
        );
        let snapshot = p
            .projections
            .read(name, &keys)
            .await
            .expect("projection_concurrent");
        assert_eq!(snapshot.version, next, "projection_snapshot");
        let winner = winner.expect("projection_concurrent: winner");
        assert_eq!(
            snapshot.states,
            BTreeMap::from([
                ("a".into(), vec![next.checkpoint.0 as u8, winner]),
                ("sentinel".into(), vec![88]),
            ]),
            "projection_concurrent: entire snapshot belongs to winner"
        );
    }
    for (requested, states) in [
        (
            vec!["a".into(), "missing".into()],
            BTreeMap::from([(
                "a".into(),
                p.projections
                    .read("view", &keys)
                    .await
                    .expect("projection_keyed: full read")
                    .states["a"]
                    .clone(),
            )]),
        ),
        (vec!["missing".into()], BTreeMap::new()),
        (Vec::new(), BTreeMap::new()),
    ] {
        assert_eq!(
            p.projections
                .read("view", &requested)
                .await
                .expect("projection_keyed: read"),
            ProjectionSnapshot {
                version: version(0, 19),
                states
            },
            "projection_keyed: exact subset and shared version"
        );
    }
    p.projections
        .publish_incremental(
            "view",
            version(0, 19),
            version(0, 20),
            vec![
                ProjectionWrite::Remove { key: "a".into() },
                ProjectionWrite::Put {
                    key: "b".into(),
                    state: vec![42],
                },
            ],
        )
        .await
        .expect("projection_incremental_advancing_checkpoint");
    let snapshot = p
        .projections
        .read("view", &keys)
        .await
        .expect("projection_incremental");
    assert_eq!(
        snapshot.states,
        BTreeMap::from([("b".into(), vec![42]), ("sentinel".into(), vec![88])]),
        "projection_remove"
    );
    assert_eq!(
        p.projections
            .read("other_view", &keys)
            .await
            .expect("projection_names: after incremental"),
        other,
        "projection_names: incremental isolation"
    );
    for (expected, next) in [
        (version(0, 10), version(0, 30)),
        (version(0, 20), version(0, 20)),
        (version(0, 20), version(0, 19)),
        (version(0, 20), version(1, 30)),
    ] {
        assert_eq!(
            p.projections
                .publish_incremental(
                    "view",
                    expected,
                    next,
                    vec![ProjectionWrite::Remove { key: "b".into() }]
                )
                .await
                .expect_err("projection_invalid_incremental"),
            PortError::Conflict,
            "projection_invalid_incremental"
        );
        assert_eq!(
            p.projections
                .read("view", &keys)
                .await
                .expect("projection_invalid_incremental"),
            snapshot,
            "projection_invalid_incremental: mutation"
        );
    }
    p.projections
        .publish_rebuild(
            "view",
            version(0, 20),
            version(1, 20),
            BTreeMap::from([("c".into(), vec![9])]),
        )
        .await
        .expect("projection_rebuild");
    let rebuilt = p
        .projections
        .read("view", &keys)
        .await
        .expect("projection_rebuild");
    assert_eq!(
        rebuilt.version,
        version(1, 20),
        "projection_rebuild: version"
    );
    assert_eq!(
        rebuilt.states,
        BTreeMap::from([("c".into(), vec![9])]),
        "projection_rebuild replaces"
    );
    assert_eq!(
        p.projections
            .read("other_view", &keys)
            .await
            .expect("projection_names: after rebuild"),
        other,
        "projection_names: rebuild isolation"
    );
    for (expected, next) in [
        (version(0, 20), version(1, 30)),
        (version(1, 20), version(2, 19)),
        (version(1, 20), version(1, 30)),
        (version(1, 20), version(3, 30)),
    ] {
        assert_eq!(
            p.projections
                .publish_rebuild("view", expected, next, BTreeMap::new())
                .await
                .expect_err("projection_invalid_rebuild"),
            PortError::Conflict,
            "projection_invalid_rebuild"
        );
        assert_eq!(
            p.projections
                .read("view", &keys)
                .await
                .expect("projection_invalid_rebuild"),
            rebuilt,
            "projection_invalid_rebuild: mutation"
        );
    }
    p.projections
        .publish_incremental(
            "view",
            version(1, 20),
            version(1, 21),
            vec![ProjectionWrite::Put {
                key: "b".into(),
                state: vec![43],
            }],
        )
        .await
        .expect("projection_post_rebuild: incremental");
    let post_rebuild = ProjectionSnapshot {
        version: version(1, 21),
        states: BTreeMap::from([("b".into(), vec![43]), ("c".into(), vec![9])]),
    };
    assert_eq!(
        p.projections
            .read("view", &keys)
            .await
            .expect("projection_post_rebuild: read"),
        post_rebuild,
        "projection_post_rebuild: retained keys"
    );
    assert_eq!(
        p.projections
            .publish_incremental(
                "view",
                version(0, 20),
                version(0, 22),
                vec![ProjectionWrite::Remove { key: "c".into() }]
            )
            .await
            .expect_err("projection_post_rebuild: stale"),
        PortError::Conflict,
        "projection_post_rebuild: stale generation"
    );
    assert_eq!(
        p.projections
            .read("view", &keys)
            .await
            .expect("projection_post_rebuild: unchanged"),
        post_rebuild,
        "projection_post_rebuild: stale mutation"
    );
    p.projections
        .publish_rebuild("view", version(1, 21), version(2, 30), BTreeMap::new())
        .await
        .expect("projection_rebuild advancing checkpoint");
    let advanced = p
        .projections
        .read("view", &keys)
        .await
        .expect("projection_rebuild advancing snapshot");
    assert_eq!(
        advanced.version,
        version(2, 30),
        "projection_rebuild advancing checkpoint"
    );
    assert!(
        advanced.states.is_empty(),
        "projection_rebuild empty replacement"
    );
    let start = Arc::new(tokio::sync::Barrier::new(8));
    let mut tasks = Vec::new();
    for index in 0..8u8 {
        let projections = p.projections.clone();
        let start = start.clone();
        tasks.push(tokio::spawn(async move {
            let states =
                BTreeMap::from([("a".into(), vec![index]), ("c".into(), vec![index, index])]);
            let next = version(3, 40 + u64::from(index));
            start.wait().await;
            let result = projections
                .publish_rebuild("view", version(2, 30), next, states.clone())
                .await;
            (result, next, states)
        }));
    }
    let mut winner = None;
    let mut conflicts = 0;
    for task in tasks {
        let (result, next, states) = task.await.expect("projection_concurrent_rebuild");
        match result {
            Ok(()) => {
                assert!(
                    winner.is_none(),
                    "projection_concurrent_rebuild: multiple winners"
                );
                winner = Some((next, states));
            }
            Err(PortError::Conflict) => conflicts += 1,
            Err(error) => panic!("projection_concurrent_rebuild: unexpected {error:?}"),
        }
    }
    assert_eq!(conflicts, 7, "projection_concurrent_rebuild: conflicts");
    let (next, states) = winner.expect("projection_concurrent_rebuild: one winner");
    assert_eq!(
        p.projections
            .read("view", &keys)
            .await
            .expect("projection_concurrent_rebuild"),
        ProjectionSnapshot {
            version: next,
            states
        },
        "projection_concurrent_rebuild: version and entire state belong to winner"
    );
    assert_eq!(
        p.projections
            .read("other_view", &keys)
            .await
            .expect("projection_names: final read"),
        other,
        "projection_names: concurrent rebuild isolation"
    );
    let view = p
        .projections
        .read("view", &keys)
        .await
        .expect("projection_names: primary before secondary update");
    p.projections
        .publish_incremental(
            "other_view",
            other.version,
            version(1, 8),
            vec![
                ProjectionWrite::Remove { key: "a".into() },
                ProjectionWrite::Put {
                    key: "b".into(),
                    state: vec![73],
                },
            ],
        )
        .await
        .expect("projection_names: secondary incremental");
    assert_eq!(
        p.projections
            .read("other_view", &keys)
            .await
            .expect("projection_names: secondary updated read"),
        ProjectionSnapshot {
            version: version(1, 8),
            states: BTreeMap::from([("b".into(), vec![73]), ("sentinel".into(), vec![72]),]),
        },
        "projection_names: secondary incremental state"
    );
    assert_eq!(
        p.projections
            .read("view", &keys)
            .await
            .expect("projection_names: primary after secondary update"),
        view,
        "projection_names: secondary update isolation"
    );
    transcript.push_str("projection_keyed: subset absent empty same_version\nprojection_names: overlapping_keys isolated\nprojection_post_rebuild: incremental retained stale_rejected\n");
    transcript.push_str("projection_unpublished: version=0,0 empty\nprojection_concurrent: first_and_existing ok=1 conflict=7\nprojection_incremental: put_remove strictly_advancing equal_checkpoint_rejected stale_rejected\nprojection_rebuild: generation_cas replacement stale_rejected\n");
}

/// Every backend exercises the real association service, privacy boundary and
/// guarded artifact reactions, not merely event-codec round trips.
async fn artifact_links(
    h: &impl PersistenceHarness,
    owner: Uuid,
    outsider: Uuid,
    transcript: &mut String,
) {
    use crate::services::artifact_handler::{
        artifact_impacts, artifact_invariant_impacts, handle_link_artifact, ArtifactLinkRequest,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use ideapot_wire::{WorkbenchActionWire, WorkbenchCommandWire};
    async fn revise(
        p: &PersistencePorts,
        ids: &FakeId,
        clock: &FakeClock,
        principal: &crate::Principal,
        request: WorkbenchCommandWire,
    ) -> Result<ideapot_wire::WorkbenchResultWire, WorkbenchError> {
        crate::handle_workbench(
            crate::WorkbenchCommandPorts {
                commit: p.commit.as_ref(),
                reads: p.workbench.clone(),
                access: p.access.clone(),
                blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: p.content.as_ref(),
                extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                ids,
                clock,
            },
            principal,
            request,
        )
        .await
    }
    let p = h.fresh().await;
    let topic = Uuid::from_u128(0x31301);
    let other = Uuid::from_u128(0x31302);
    let artifact = Uuid::from_u128(0x31303);
    let invariant = Uuid::from_u128(0x31304);
    let additional = Uuid::from_u128(0x31305);
    let foreign = Uuid::from_u128(0x31306);
    let principal = crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let denied = crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: outsider.to_string(),
        },
    };
    let ids = FakeId::new(0x313000, 0x313000);
    let clock = FakeClock::new(313);
    let fact_batch = |identity, stream, version, event: DomainEvent| {
        let mut candidate = batch(owner, identity, &[(stream, version, 1)]);
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        candidate
    };
    for (offset, topic_id) in [topic, other].into_iter().enumerate() {
        let reference = ContentRef {
            content_id: Uuid::from_u128(0x31320 + offset as u128),
            version: 1,
        };
        p.commit
            .commit(fact_batch(
                0x31320 + offset as u128,
                topic_id,
                0,
                DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                    topic_id,
                    owner_id: owner,
                    title: reference.clone(),
                    purpose: reference,
                })),
            ))
            .await
            .unwrap();
    }
    for (offset, (topic_id, id, version)) in [
        (topic, invariant, 1),
        (topic, additional, 2),
        (other, foreign, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let reference = ContentRef {
            content_id: Uuid::from_u128(0x31330 + offset as u128),
            version: 1,
        };
        p.commit
            .commit(fact_batch(
                0x31330 + offset as u128,
                topic_id,
                version,
                DomainEvent::TopicInvariantProposed(crate::TopicInvariantProposed {
                    schema_version: 1,
                    topic_id,
                    invariant_id: id,
                    statement: reference.clone(),
                    source: reference.clone(),
                    applicability: reference,
                    proposed_by: owner,
                }),
            ))
            .await
            .unwrap();
    }
    let hash = ideapot_kernel::canonical::Hash::from_bytes([3; 32]);
    p.commit
        .commit(fact_batch(
            0x31340,
            artifact,
            0,
            DomainEvent::ArtifactImported(crate::ArtifactImported {
                artifact_id: artifact,
                content_hash: hash,
                markdown_body: "PRIVATE_IMPORTED_BODY".into(),
                metadata: [("secret".into(), "PRIVATE_METADATA".into())].into(),
                source_ref: crate::SourceRef {
                    kind: crate::SourceKind::LocalFile,
                    uri: "/PRIVATE_PATH".into(),
                    content_hash: hash,
                },
                span_anchors: Vec::new(),
                title: Some("PRIVATE_TITLE".into()),
                version_number: 1,
            }),
        ))
        .await
        .unwrap();
    assert_eq!(
        workbench_topic_of(&p.reader.load_events(artifact).await.unwrap()[0].event),
        None
    );
    assert!(p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap()
        .artifact_streams
        .is_empty());
    let request = ArtifactLinkRequest {
        command_id: fixture_uuid(0x31350),
        artifact_id: artifact,
        artifact_version: 1,
        topic_id: topic,
        invariant_ids: vec![invariant, invariant],
    };
    for (index, invalid) in [
        ArtifactLinkRequest {
            invariant_ids: Vec::new(),
            ..request.clone()
        },
        ArtifactLinkRequest {
            invariant_ids: vec![foreign],
            ..request.clone()
        },
        ArtifactLinkRequest {
            artifact_version: 2,
            ..request.clone()
        },
        ArtifactLinkRequest {
            artifact_id: Uuid::from_u128(0xdead313),
            ..request.clone()
        },
        ArtifactLinkRequest {
            topic_id: Uuid::from_u128(0xdead314),
            ..request.clone()
        },
    ]
    .into_iter()
    .enumerate()
    {
        let mut invalid = invalid;
        invalid.command_id = fixture_uuid(0x31400 + index as u128);
        assert!(handle_link_artifact(
            &crate::services::artifact_handler::ArtifactLinkPorts {
                commit: p.commit.as_ref(),
                reader: p.reader.as_ref(),
                reads: p.workbench.as_ref(),
                ids: &ids,
                clock: &clock,
            },
            &principal,
            invalid
        )
        .await
        .is_err());
    }
    assert_eq!(
        handle_link_artifact(
            &crate::services::artifact_handler::ArtifactLinkPorts {
                commit: p.commit.as_ref(),
                reader: p.reader.as_ref(),
                reads: p.workbench.as_ref(),
                ids: &ids,
                clock: &clock,
            },
            &denied,
            request.clone()
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    let first = handle_link_artifact(
        &crate::services::artifact_handler::ArtifactLinkPorts {
            commit: p.commit.as_ref(),
            reader: p.reader.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &ids,
            clock: &clock,
        },
        &principal,
        request.clone(),
    )
    .await
    .unwrap();
    assert_eq!(first.event_ids.len(), 1);
    assert_eq!(
        handle_link_artifact(
            &crate::services::artifact_handler::ArtifactLinkPorts {
                commit: p.commit.as_ref(),
                reader: p.reader.as_ref(),
                reads: p.workbench.as_ref(),
                ids: &ids,
                clock: &clock,
            },
            &principal,
            request.clone()
        )
        .await
        .unwrap(),
        first
    );
    let duplicate = ArtifactLinkRequest {
        command_id: fixture_uuid(0x31351),
        ..request.clone()
    };
    assert!(handle_link_artifact(
        &crate::services::artifact_handler::ArtifactLinkPorts {
            commit: p.commit.as_ref(),
            reader: p.reader.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &ids,
            clock: &clock,
        },
        &principal,
        duplicate
    )
    .await
    .unwrap()
    .event_ids
    .is_empty());
    let addition = ArtifactLinkRequest {
        command_id: fixture_uuid(0x31352),
        invariant_ids: vec![invariant, additional],
        ..request.clone()
    };
    handle_link_artifact(
        &crate::services::artifact_handler::ArtifactLinkPorts {
            commit: p.commit.as_ref(),
            reader: p.reader.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &ids,
            clock: &clock,
        },
        &principal,
        addition,
    )
    .await
    .unwrap();
    assert!(
        matches!(&p.reader.load_events(artifact).await.unwrap()[2].event,
        DomainEvent::ArtifactLinkedToTopic(link) if link.invariant_ids == vec![additional])
    );
    let before_foreign = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    let second_topic = ArtifactLinkRequest {
        command_id: fixture_uuid(0x31353),
        topic_id: other,
        invariant_ids: vec![foreign],
        ..request.clone()
    };
    handle_link_artifact(
        &crate::services::artifact_handler::ArtifactLinkPorts {
            commit: p.commit.as_ref(),
            reader: p.reader.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &ids,
            clock: &clock,
        },
        &principal,
        second_topic,
    )
    .await
    .unwrap();
    for (topic_id, expected_links) in [(topic, 2), (other, 1)] {
        let snapshot = p
            .workbench
            .workbench_snapshot(topic_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.artifact_streams[&artifact].stream_version, 4);
        assert_eq!(snapshot.artifact_streams[&artifact].current_version, 1);
        let facts: Vec<_> = snapshot
            .events
            .iter()
            .filter(|event| event.header.stream_id == artifact)
            .collect();
        assert_eq!(facts.len(), expected_links);
        assert!(facts.iter().all(|recorded| matches!(&recorded.event,
            DomainEvent::ArtifactLinkedToTopic(link) if link.topic_id == topic_id)));
    }
    // A newly discovered second-topic link invalidates the first topic snapshot,
    // even without declaring the existing artifact head in this candidate.
    let mut stale = batch(owner, 0x31360, &[(Uuid::from_u128(0x31361), 0, 1)]);
    stale.topic_guard = Some(TopicSnapshotGuard::for_topic(
        topic,
        before_foreign.access.authorization_position,
    ));
    assert_eq!(
        p.commit.commit(stale.clone()).await,
        Err(PortError::Conflict)
    );
    assert!(p
        .reader
        .load_events(Uuid::from_u128(0x31361))
        .await
        .unwrap()
        .is_empty());
    assert!(p
        .commit
        .lookup_idempotent(&stale.idempotency.key, stale.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());
    let alignment = Uuid::from_u128(0x31362);
    p.commit
        .commit(fact_batch(
            0x31363,
            alignment,
            0,
            DomainEvent::AlignmentRecorded(crate::AlignmentRecorded {
                schema_version: 1,
                alignment_id: alignment,
                topic_id: topic,
                member: owner,
                topic_version: 3,
                answers: Vec::new(),
                reason: ContentRef {
                    content_id: Uuid::from_u128(0x31364),
                    version: 1,
                },
                outcome: crate::AlignmentOutcome::Held,
                personal: None,
            }),
        ))
        .await
        .unwrap();
    let snapshot = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    let revision = WorkbenchCommandWire {
        command_id: fixture_uuid(0x31370),
        topic_id: topic,
        action: WorkbenchActionWire::ReviseInvariant {
            invariant_id: invariant,
            version: 1,
            statement: "Revised constraint".into(),
            source: "Reviewed source".into(),
            applicability: "All runs".into(),
            reason: "Review changed constraint".into(),
        },
    };
    let before_revision = replay(&p, "artifact_revision_before").await.events.len();
    h.fail_next_commit_at(CommitStage::AfterFirstEvent).await;
    assert_eq!(
        revise(&p, &ids, &clock, &principal, revision.clone()).await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(
        replay(&p, "artifact_revision_rollback").await.events.len(),
        before_revision
    );
    assert_eq!(p.reader.load_events(topic).await.unwrap().len(), 3);
    assert_eq!(p.reader.load_events(alignment).await.unwrap().len(), 1);
    assert_eq!(p.reader.load_events(artifact).await.unwrap().len(), 4);
    assert!(
        artifact_impacts(p.workbench.as_ref(), &principal, topic, invariant)
            .await
            .unwrap()
            .is_empty()
    );
    let outcome = revise(&p, &ids, &clock, &principal, revision.clone())
        .await
        .unwrap();
    let after_revision = replay(&p, "artifact_revision").await;
    assert_eq!(after_revision.events.len(), before_revision + 3);
    let revision_event = p.reader.load_events(topic).await.unwrap().pop().unwrap();
    assert!(
        matches!(&revision_event.event, DomainEvent::TopicInvariantRevised(event)
        if event.invariant_id == invariant)
    );
    let cause = crate::ChangeCause {
        kind: crate::ChangeCauseKind::InvariantRevised,
        target: crate::ChangeTarget::Invariant { id: invariant },
        event_id: revision_event.header.event_id,
    };
    assert!(after_revision
        .events
        .iter()
        .filter(|recorded| matches!(
            &recorded.recorded.event,
            DomainEvent::AlignmentInvalidated(_) | DomainEvent::ArtifactImpactRecorded(_)
        ))
        .all(|event| event.recorded.header.causation_id == cause.event_id));
    assert_eq!(
        revise(&p, &ids, &clock, &principal, revision)
            .await
            .unwrap(),
        outcome
    );
    assert_eq!(
        replay(&p, "artifact_revision_replay").await.events.len(),
        before_revision + 3
    );
    let reactions = artifact_invariant_impacts(&snapshot, invariant, &cause).unwrap();
    assert_eq!(reactions.len(), 1);
    assert!(artifact_invariant_impacts(
        &snapshot,
        foreign,
        &crate::ChangeCause {
            target: crate::ChangeTarget::Invariant { id: foreign },
            ..cause.clone()
        }
    )
    .unwrap()
    .is_empty());
    let committed_impact = p.reader.load_events(artifact).await.unwrap().pop().unwrap();
    let invalidation = p
        .reader
        .load_events(alignment)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert!(
        matches!(&invalidation.event, DomainEvent::AlignmentInvalidated(event)
        if event.cause.as_ref() == Some(&cause))
    );
    let impacts = artifact_impacts(p.workbench.as_ref(), &principal, topic, invariant)
        .await
        .unwrap();
    assert_eq!(impacts.len(), 1);
    assert_eq!(impacts[0].cause, cause);
    assert_eq!(impacts[0].artifact_version, 1);
    assert_eq!(impacts[0].recorded_at, committed_impact.header.recorded_at);
    assert_eq!(
        artifact_impacts(p.workbench.as_ref(), &denied, topic, invariant).await,
        Err(WorkbenchError::NotFound)
    );
    assert!(
        artifact_impacts(p.workbench.as_ref(), &principal, other, foreign)
            .await
            .unwrap()
            .is_empty()
    );
    let snapshot = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    assert!(artifact_invariant_impacts(&snapshot, invariant, &cause)
        .unwrap()
        .is_empty());
    // Reimport advances business version without inheriting the old links.
    let new_version = DomainEvent::ArtifactVersionCreated(crate::ArtifactVersionCreated {
        artifact_id: artifact,
        content_hash: hash,
        markdown_body: "PRIVATE_V2".into(),
        metadata: BTreeMap::new(),
        source_ref: crate::SourceRef {
            kind: crate::SourceKind::LocalFile,
            uri: "/PRIVATE_V2".into(),
            content_hash: hash,
        },
        span_anchors: Vec::new(),
        title: None,
        version_number: 2,
    });
    // Commit the competing reimport after the real handler has discovered its
    // reactions, before delegating its batch to the unchanged backend.
    struct ReimportBeforeCommit {
        inner: Arc<dyn CommitPort>,
        content_store: Arc<dyn ContentStorePort>,
        competing: CommitBatch,
        artifact: Uuid,
    }
    #[async_trait]
    impl CommitPort for ReimportBeforeCommit {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.inner.acquire_command_guard(key).await
        }
        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.inner.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
            assert!(candidate
                .expected_versions
                .iter()
                .any(|head| head.stream_id == self.artifact && head.version == 5));
            self.inner.commit(self.competing.clone()).await?;
            let content = candidate.content_writes.clone();
            let key = candidate.idempotency.key.clone();
            let digest = candidate.idempotency.request_digest;
            let outcome = self.inner.commit(candidate).await;
            assert!(self.inner.lookup_idempotent(&key, digest).await?.is_none());
            assert!(!content.is_empty());
            for write in content {
                assert!(self.content_store.get(&write.reference).await?.is_none());
            }
            outcome
        }
    }
    let racer = ReimportBeforeCommit {
        inner: p.commit.clone(),
        content_store: p.content.clone(),
        competing: fact_batch(0x31372, artifact, 5, new_version),
        artifact,
    };
    let race_result = crate::handle_workbench(
        crate::WorkbenchCommandPorts {
            commit: &racer,
            reads: p.workbench.clone(),
            access: p.access.clone(),
            blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: p.content.as_ref(),
            extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &FakeId::new(0x413000, 0x413000),
            clock: &FakeClock::new(414),
        },
        &principal,
        WorkbenchCommandWire {
            command_id: fixture_uuid(0x41370),
            topic_id: topic,
            action: WorkbenchActionWire::ReviseInvariant {
                invariant_id: invariant,
                version: 2,
                statement: "Racing constraint".into(),
                source: "Source".into(),
                applicability: "All".into(),
                reason: "Race".into(),
            },
        },
    )
    .await;
    assert_eq!(race_result, Err(WorkbenchError::Conflict));
    assert_eq!(p.reader.load_events(topic).await.unwrap().len(), 4);
    assert_eq!(p.reader.load_events(alignment).await.unwrap().len(), 2);
    assert_eq!(
        artifact_impacts(p.workbench.as_ref(), &principal, topic, invariant)
            .await
            .unwrap()
            .len(),
        1
    );
    let mut raced = batch(owner, 0x31373, &[(Uuid::from_u128(0x31374), 0, 1)]);
    raced.topic_guard = Some(TopicSnapshotGuard::for_topic(
        other,
        snapshot.access.authorization_position,
    ));
    assert_eq!(p.commit.commit(raced).await, Err(PortError::Conflict));
    let refreshed = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(refreshed.artifact_streams[&artifact].current_version, 2);
    assert_eq!(refreshed.artifact_streams[&artifact].stream_version, 6);
    assert!(artifact_invariant_impacts(
        &refreshed,
        invariant,
        &crate::ChangeCause {
            event_id: fixture_uuid(0x31375),
            ..cause
        }
    )
    .unwrap()
    .is_empty());
    transcript.push_str("artifact_links: validated deduplicated additive replay member_only\nartifact_snapshot: multi_topic body_free full_head legacy_unattributed\nartifact_guard: concurrent_link reimport_conflict atomic_rollback\nartifact_impacts: version_scoped timestamp cause member_only\n");
}

/// Policy streams round-trip through each backend without entering a topic's
/// workbench snapshot or granting its owner implicit administrator authority.
async fn sharing_policy(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    use crate::services::sharing_policy::{
        designate_sharing_admin, read_sharing_policy, read_workspace_sharing_default,
        set_sharing_default, SharingPolicyCommandPorts, SharingPolicyError,
    };
    use crate::sharing_policy::{
        topic_policy_stream_id, workspace_policy_stream_id, SharingAdminDesignated,
        SharingAdminRevoked, SharingAudience, SharingDefaultSet, SharingScope,
    };
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};

    let p = h.fresh().await;
    let topic = Uuid::from_u128(0x31501);
    sharing_topic_fixture(&p, owner, topic).await;
    let principal = crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let ids = FakeId::new(0x315000, 0x315000);
    let clock = FakeClock::new(315);
    let commands = || SharingPolicyCommandPorts {
        commit: p.commit.as_ref(),
        ledger: p.reader.as_ref(),
        ids: &ids,
        clock: &clock,
    };
    let baseline = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    let empty = read_sharing_policy(p.reader.as_ref(), p.access.as_ref(), &principal, topic)
        .await
        .unwrap();
    assert!(empty.effective_default.is_none());
    assert!(!empty.can_edit);
    for scope in [
        SharingScope::Workspace,
        SharingScope::Topic { topic_id: topic },
    ] {
        assert!(matches!(
            set_sharing_default(
                commands(),
                p.access.as_ref(),
                &principal,
                scope,
                SharingAudience::TopicMembers,
                fixture_uuid(0x31510),
                None,
            )
            .await,
            Err(SharingPolicyError::Denied)
        ));
    }
    assert_eq!(replay(&p, "sharing: owner denied").await.events.len(), 1);
    assert!(p
        .reader
        .load_events(workspace_policy_stream_id())
        .await
        .unwrap()
        .is_empty());
    assert!(p
        .reader
        .load_events(topic_policy_stream_id(topic))
        .await
        .unwrap()
        .is_empty());

    let designation = fixture_uuid(0x31511);
    designate_sharing_admin(commands(), &principal, owner, true, designation)
        .await
        .unwrap();
    designate_sharing_admin(commands(), &principal, owner, true, designation)
        .await
        .unwrap();
    designate_sharing_admin(commands(), &principal, owner, true, fixture_uuid(0x31512))
        .await
        .unwrap();
    assert_eq!(
        p.reader
            .load_events(workspace_policy_stream_id())
            .await
            .unwrap()
            .len(),
        1
    );
    let workspace_command = fixture_uuid(0x31513);
    set_sharing_default(
        commands(),
        p.access.as_ref(),
        &principal,
        SharingScope::Workspace,
        SharingAudience::OnlyMe,
        workspace_command,
        None,
    )
    .await
    .unwrap();
    let inherited = read_sharing_policy(p.reader.as_ref(), p.access.as_ref(), &principal, topic)
        .await
        .unwrap();
    assert_eq!(inherited.workspace_default.as_deref(), Some("Only me"));
    assert!(inherited.topic_default.is_none());
    assert_eq!(inherited.effective_default.as_deref(), Some("Only me"));
    assert_eq!(inherited.source.as_deref(), Some("Workspace default"));
    assert!(inherited.can_edit);
    let topic_command = fixture_uuid(0x31514);
    set_sharing_default(
        commands(),
        p.access.as_ref(),
        &principal,
        SharingScope::Topic { topic_id: topic },
        SharingAudience::TopicMembers,
        topic_command,
        None,
    )
    .await
    .unwrap();
    set_sharing_default(
        commands(),
        p.access.as_ref(),
        &principal,
        SharingScope::Topic { topic_id: topic },
        SharingAudience::TopicMembers,
        topic_command,
        None,
    )
    .await
    .unwrap();
    assert!(matches!(
        set_sharing_default(
            commands(),
            p.access.as_ref(),
            &principal,
            SharingScope::Topic { topic_id: topic },
            SharingAudience::OnlyMe,
            topic_command,
            None,
        )
        .await,
        Err(SharingPolicyError::Conflict)
    ));
    let effective = read_sharing_policy(p.reader.as_ref(), p.access.as_ref(), &principal, topic)
        .await
        .unwrap();
    assert_eq!(effective.workspace_default.as_deref(), Some("Only me"));
    assert_eq!(effective.topic_default.as_deref(), Some("Topic members"));
    assert_eq!(
        effective.effective_default.as_deref(),
        Some("Topic members")
    );
    assert_eq!(effective.source.as_deref(), Some("Topic default"));
    assert_eq!(
        read_workspace_sharing_default(p.reader.as_ref(), &principal)
            .await
            .unwrap()
            .effective_default
            .as_deref(),
        Some("Only me")
    );
    let revoke = fixture_uuid(0x31515);
    designate_sharing_admin(commands(), &principal, owner, false, revoke)
        .await
        .unwrap();
    designate_sharing_admin(commands(), &principal, owner, false, revoke)
        .await
        .unwrap();
    designate_sharing_admin(commands(), &principal, owner, false, fixture_uuid(0x31516))
        .await
        .unwrap();
    // A committed command keeps its first result even after authorization changes.
    set_sharing_default(
        commands(),
        p.access.as_ref(),
        &principal,
        SharingScope::Workspace,
        SharingAudience::OnlyMe,
        workspace_command,
        None,
    )
    .await
    .unwrap();
    assert!(matches!(
        set_sharing_default(
            commands(),
            p.access.as_ref(),
            &principal,
            SharingScope::Workspace,
            SharingAudience::TopicMembers,
            fixture_uuid(0x31517),
            None,
        )
        .await,
        Err(SharingPolicyError::Denied)
    ));
    let after_revoke = read_sharing_policy(p.reader.as_ref(), p.access.as_ref(), &principal, topic)
        .await
        .unwrap();
    assert_eq!(after_revoke.effective_default, effective.effective_default);
    assert!(!after_revoke.can_edit);
    let workspace = p
        .reader
        .load_events(workspace_policy_stream_id())
        .await
        .unwrap();
    let topic_policy = p
        .reader
        .load_events(topic_policy_stream_id(topic))
        .await
        .unwrap();
    assert_eq!(
        workspace
            .iter()
            .map(|recorded| &recorded.event)
            .collect::<Vec<_>>(),
        vec![
            &DomainEvent::SharingAdminDesignated(SharingAdminDesignated {
                account: owner,
                designated_by: owner,
            }),
            &DomainEvent::SharingDefaultSet(SharingDefaultSet {
                scope: SharingScope::Workspace,
                audience: SharingAudience::OnlyMe,
                set_by: owner,
            }),
            &DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
                account: owner,
                revoked_by: owner,
            }),
        ]
    );
    assert_eq!(topic_policy.len(), 1);
    assert_eq!(
        topic_policy[0].event,
        DomainEvent::SharingDefaultSet(SharingDefaultSet {
            scope: SharingScope::Topic { topic_id: topic },
            audience: SharingAudience::TopicMembers,
            set_by: owner,
        })
    );
    for recorded in workspace.iter().chain(&topic_policy) {
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), None);
    }
    let after = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.events, baseline.events);
    assert_eq!(after.access.facts, baseline.access.facts);
    // Policy changes do not invalidate a workbench guard read before them.
    let mut guarded = batch(owner, 0x31518, &[]);
    guarded.content_writes.clear();
    guarded.topic_guard = Some(TopicSnapshotGuard::for_topic(
        topic,
        baseline.access.authorization_position,
    ));
    p.commit.commit(guarded).await.unwrap();
    replay(&p, "sharing: durable policy")
        .await
        .validate_gap_free()
        .unwrap();
    transcript.push_str("sharing_policy: durable_admin_defaults owner_denied retry_stable digest_conflict revoked_denied topic_snapshot_unchanged\n");
}

async fn sharing_topic_fixture(p: &PersistencePorts, owner: Uuid, topic: Uuid) {
    let mut open = batch(owner, 0x31502, &[(topic, 0, 1)]);
    let reference = open.content_writes[0].reference.clone();
    let event = DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
        topic_id: topic,
        owner_id: owner,
        title: reference.clone(),
        purpose: reference,
    }));
    open.events[0].header.payload = canonicalize(&event);
    open.events[0].event = event;
    p.commit.commit(open).await.unwrap();
}

/// Pause at the service/commit boundary, before backend transaction locks.
/// Competing commands can then invalidate exactly the state already judged by
/// the real handler, rather than relying on scheduler timing or DB deadlocks.
struct PausedSharingCommit {
    inner: Arc<dyn CommitPort>,
    pending: parking_lot::Mutex<Option<CommitBatch>>,
    reached: tokio::sync::Notify,
    released: tokio::sync::Notify,
}

#[async_trait]
impl CommitPort for PausedSharingCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        *self.pending.lock() = Some(batch);
        self.reached.notify_one();
        self.released.notified().await;
        let batch = self.pending.lock().take().expect("held sharing batch");
        self.inner.commit(batch).await
    }
}

/// Every commit waits until `parties` commits have been judged against the same
/// stream versions, then commits one at a time: the first lands and the rest
/// hold a stale expected version.
struct GatedCommit {
    inner: Arc<dyn CommitPort>,
    barrier: tokio::sync::Barrier,
    serial: tokio::sync::Mutex<()>,
}

#[async_trait]
impl CommitPort for GatedCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.barrier.wait().await;
        let _turn = self.serial.lock().await;
        self.inner.commit(batch).await
    }
}

/// Remembers the last batch handed to the inner commit port, so a failed
/// commit can be checked for leftovers.
struct CapturingCommit {
    inner: Arc<dyn CommitPort>,
    last: parking_lot::Mutex<Option<CommitBatch>>,
}

#[async_trait]
impl CommitPort for CapturingCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        *self.last.lock() = Some(batch.clone());
        self.inner.commit(batch).await
    }
}

struct ExpertWorld {
    p: PersistencePorts,
    topic: Uuid,
    session: Uuid,
    turn: Uuid,
    owner: Uuid,
    expert: Uuid,
    principal: crate::Principal,
    ids: Arc<crate::testkit::determinism_fakes::FakeId>,
    clock: Arc<crate::testkit::determinism_fakes::FakeClock>,
}

impl ExpertWorld {
    /// A topic with the owner and one expert member (related only when asked),
    /// plus an owner session (limit 4) that already answered one question.
    async fn open(h: &impl PersistenceHarness, owner: Uuid, expert: Uuid, related: bool) -> Self {
        use crate::testkit::determinism_fakes::{FakeClock, FakeId};
        use crate::{handle_membership, AiSessionEvent, MembershipAction, MembershipRequest};

        let p = h.fresh().await;
        let topic = Uuid::from_u128(0x44001);
        let session = Uuid::from_u128(0x44002);
        sharing_topic_fixture(&p, owner, topic).await;
        let world_ids = Arc::new(FakeId::new(0x4_4000_0000, 0x4_4000_0000));
        let world_clock = Arc::new(FakeClock::new(440));
        let principal = crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: owner.to_string(),
            },
        };
        let mut membership = vec![(expert, MembershipAction::Admit)];
        if related {
            membership.push((
                expert,
                MembershipAction::Relate {
                    reason: "knows the subject".into(),
                },
            ));
        }
        for (index, (member, action)) in membership.into_iter().enumerate() {
            handle_membership(
                p.commit.as_ref(),
                p.access.clone(),
                world_ids.as_ref(),
                world_clock.as_ref(),
                &principal,
                MembershipRequest {
                    command_id: fixture_uuid(0x44010 + index as u128),
                    topic_id: topic,
                    member_id: member,
                    action,
                },
            )
            .await
            .expect("expert request: membership fixture");
        }
        let reference = |id: u128| ContentRef {
            content_id: Uuid::from_u128(id),
            version: 1,
        };
        let opening = reference(0x31502 + 10000);
        let events = vec![
            AiSessionEvent::SessionOpened {
                session_id: session,
                topic_id: topic,
                owner_id: owner,
                title: opening.clone(),
                purpose: opening,
                question_limit: 4,
            },
            AiSessionEvent::QuestionAnswered {
                session_id: session,
                owner_id: owner,
                question: reference(0x44020),
                answer: reference(0x44021),
            },
            AiSessionEvent::QuestionBudgetDebited {
                session_id: session,
                used: 1,
            },
        ];
        let mut seed = batch(owner, 0x44030, &[(session, 0, events.len())]);
        for (recorded, event) in seed.events.iter_mut().zip(events) {
            let event = DomainEvent::AiSession(event);
            recorded.header.payload = canonicalize(&event);
            recorded.event = event;
        }
        let turn = seed.events[1].header.event_id;
        seed.content_writes = [(0x44020, "seed question"), (0x44021, "seed answer")]
            .into_iter()
            .map(|(id, body)| ContentWrite {
                reference: reference(id),
                body: body.into(),
            })
            .collect();
        p.commit
            .commit(seed)
            .await
            .expect("expert request: session fixture");
        Self {
            p,
            topic,
            session,
            turn,
            owner,
            expert,
            principal,
            ids: world_ids,
            clock: world_clock,
        }
    }

    async fn request_with(
        &self,
        commit: &dyn CommitPort,
        principal: &crate::Principal,
        command: u128,
        recipient: Uuid,
        turn: Uuid,
        question: &str,
    ) -> Result<crate::ExpertRequestSummary, crate::AiSessionCommandError> {
        crate::request_expert_clarification(
            &crate::ExpertRequestPorts {
                commit,
                reader: self.p.sessions.as_ref(),
                ids: self.ids.as_ref(),
                clock: self.clock.as_ref(),
            },
            principal,
            crate::ExpertClarificationRequest {
                session_id: self.session,
                command_id: fixture_uuid(command),
                recipient_id: recipient,
                source_turn_id: turn,
                question: question.into(),
                reason: "reason".into(),
            },
        )
        .await
    }

    async fn request(
        &self,
        command: u128,
        question: &str,
    ) -> Result<crate::ExpertRequestSummary, crate::AiSessionCommandError> {
        self.request_with(
            self.p.commit.as_ref(),
            &self.principal,
            command,
            self.expert,
            self.turn,
            question,
        )
        .await
    }

    async fn dispatch(
        &self,
        command: u128,
        request: Uuid,
    ) -> Result<crate::ExpertRequestSummary, crate::AiSessionCommandError> {
        crate::dispatch_expert_request(
            &crate::ExpertRequestPorts {
                commit: self.p.commit.as_ref(),
                reader: self.p.sessions.as_ref(),
                ids: self.ids.as_ref(),
                clock: self.clock.as_ref(),
            },
            &self.principal,
            crate::ExpertRequestDispatchRequest {
                session_id: self.session,
                command_id: fixture_uuid(command),
                request_id: request,
            },
        )
        .await
    }

    fn human(id: Uuid) -> crate::Principal {
        crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id.to_string(),
            },
        }
    }

    async fn exchange_events(&self, request: Uuid) -> usize {
        self.p.reader.load_events(request).await.unwrap().len()
    }

    async fn answer(
        &self,
        commit: &dyn CommitPort,
        responder: Uuid,
        request: Uuid,
        command: u128,
        text: &str,
    ) -> Result<crate::IncomingExpertRequest, crate::AiSessionCommandError> {
        crate::answer_expert_request(
            &crate::ExpertExchangePorts {
                commit,
                sessions: self.p.sessions.as_ref(),
                workbench: self.p.workbench.as_ref(),
                content: self.p.content.as_ref(),
                ids: self.ids.as_ref(),
                clock: self.clock.as_ref(),
            },
            &Self::human(responder),
            crate::ExpertAnswerRequest {
                topic_id: self.topic,
                request_id: request,
                command_id: fixture_uuid(command),
                answer: text.into(),
            },
        )
        .await
    }

    async fn decline(
        &self,
        responder: Uuid,
        request: Uuid,
        command: u128,
        note: Option<&str>,
    ) -> Result<crate::IncomingExpertRequest, crate::AiSessionCommandError> {
        crate::decline_expert_request(
            &crate::ExpertExchangePorts {
                commit: self.p.commit.as_ref(),
                sessions: self.p.sessions.as_ref(),
                workbench: self.p.workbench.as_ref(),
                content: self.p.content.as_ref(),
                ids: self.ids.as_ref(),
                clock: self.clock.as_ref(),
            },
            &Self::human(responder),
            crate::ExpertDeclineRequest {
                topic_id: self.topic,
                request_id: request,
                command_id: fixture_uuid(command),
                note: note.map(str::to_owned),
            },
        )
        .await
    }

    async fn withdraw_answer(
        &self,
        responder: Uuid,
        request: Uuid,
        command: u128,
    ) -> Result<crate::IncomingExpertRequest, crate::AiSessionCommandError> {
        crate::withdraw_expert_answer(
            &crate::ExpertExchangePorts {
                commit: self.p.commit.as_ref(),
                sessions: self.p.sessions.as_ref(),
                workbench: self.p.workbench.as_ref(),
                content: self.p.content.as_ref(),
                ids: self.ids.as_ref(),
                clock: self.clock.as_ref(),
            },
            &Self::human(responder),
            crate::ExpertAnswerWithdrawalRequest {
                topic_id: self.topic,
                request_id: request,
                command_id: fixture_uuid(command),
            },
        )
        .await
    }

    async fn withdraw_request(
        &self,
        commit: &dyn CommitPort,
        requester: Uuid,
        request: Uuid,
        command: u128,
    ) -> Result<crate::SentExpertRequest, crate::AiSessionCommandError> {
        crate::withdraw_expert_request(
            &crate::ExpertExchangePorts {
                commit,
                sessions: self.p.sessions.as_ref(),
                workbench: self.p.workbench.as_ref(),
                content: self.p.content.as_ref(),
                ids: self.ids.as_ref(),
                clock: self.clock.as_ref(),
            },
            &Self::human(requester),
            crate::ExpertRequestWithdrawalRequest {
                session_id: self.session,
                request_id: request,
                command_id: fixture_uuid(command),
            },
        )
        .await
    }

    /// Moves the topic stream: the expert leaves, is admitted again and is
    /// related again, each a topic-guarded commit by the owner.
    async fn relate_again(&self, command: u128, reason: &str) {
        for (offset, action) in [
            crate::MembershipAction::Remove,
            crate::MembershipAction::Admit,
            crate::MembershipAction::Relate {
                reason: reason.into(),
            },
        ]
        .into_iter()
        .enumerate()
        {
            crate::handle_membership(
                self.p.commit.as_ref(),
                self.p.access.clone(),
                self.ids.as_ref(),
                self.clock.as_ref(),
                &self.principal,
                crate::MembershipRequest {
                    command_id: fixture_uuid(command + offset as u128),
                    topic_id: self.topic,
                    member_id: self.expert,
                    action,
                },
            )
            .await
            .expect("topic change fixture");
        }
    }

    async fn exchange_of(&self, participant: Uuid, request: Uuid) -> crate::ExpertExchangeRecord {
        self.p
            .sessions
            .expert_exchanges_for(self.topic, participant)
            .await
            .unwrap()
            .entries
            .into_iter()
            .find(|entry| entry.request.request_id == request)
            .expect("exchange entry")
            .exchange
    }

    async fn events(&self) -> usize {
        self.p.reader.load_events(self.session).await.unwrap().len()
    }

    async fn view(&self) -> crate::AiSessionView {
        self.p
            .sessions
            .session_content(self.session)
            .await
            .unwrap()
            .unwrap()
    }

    async fn requests(&self) -> Vec<crate::ExpertRequestSummary> {
        crate::expert_requests(self.p.sessions.as_ref(), &self.principal, self.session)
            .await
            .unwrap()
    }
}

/// Expert requests spend the originating session's question budget atomically
/// on every backend; blocked requests stay unresolved until an explicit send.
async fn expert_request_budget(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    use crate::{
        AiSessionCommandError as Error, AiSessionEvent, ExpertRequestBlock as Block,
        ExpertRequestStatus as Status,
    };

    // Persistent backends seed a second fixture principal (foreign keys); the memory
    // harness has none, so the expert falls back to a synthetic account there.
    let expert = h
        .fixture_principals()
        .into_iter()
        .find(|principal| *principal != owner)
        .unwrap_or(Uuid::from_u128(999_999));
    let ineligible = || Error::Invalid("Choose a related topic member other than yourself".into());

    // Every commit stage leaves no request, debit, body or receipt, and the
    // same command then succeeds exactly once.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let w = ExpertWorld::open(h, owner, expert, true).await;
        let capture = CapturingCommit {
            inner: w.p.commit.clone(),
            last: parking_lot::Mutex::new(None),
        };
        let before = w.events().await;
        h.fail_next_commit_at(stage).await;
        assert_eq!(
            w.request_with(&capture, &w.principal, 1, w.expert, w.turn, "Q1")
                .await,
            Err(Error::Storage),
            "expert_request fault_{stage:?}"
        );
        let failed = capture.last.lock().take().expect("failed batch");
        assert_eq!(w.events().await, before, "fault_{stage:?}: events");
        assert!(w.view().await.expert_requests.is_empty());
        assert_eq!(w.view().await.state.questions_used, 1);
        for write in &failed.content_writes {
            assert!(
                w.p.content.get(&write.reference).await.unwrap().is_none(),
                "fault_{stage:?}: body"
            );
        }
        assert!(
            w.p.commit
                .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
                .await
                .unwrap()
                .is_none(),
            "fault_{stage:?}: receipt"
        );
        let recovered = w.request(1, "Q1").await.expect("fault recovery");
        assert_eq!(recovered.status, Status::Pending);
        assert_eq!(w.events().await, before + 3);
        assert_eq!(w.request(1, "Q1").await, Ok(recovered));
        assert_eq!(w.events().await, before + 3, "replay adds nothing");
    }

    let w = ExpertWorld::open(h, owner, expert, false).await;
    let seeded = w.events().await;
    // A member who is not related, the requester and an unknown id are all
    // rejected with the same message and no writes.
    for recipient in [w.owner, w.expert, Uuid::from_u128(0x44099)] {
        assert_eq!(
            w.request_with(
                w.p.commit.as_ref(),
                &w.principal,
                1,
                recipient,
                w.turn,
                "Q1"
            )
            .await,
            Err(ineligible())
        );
    }
    assert_eq!(w.events().await, seeded);
    crate::handle_membership(
        w.p.commit.as_ref(),
        w.p.access.clone(),
        w.ids.as_ref(),
        w.clock.as_ref(),
        &w.principal,
        crate::MembershipRequest {
            command_id: fixture_uuid(0x44050),
            topic_id: w.topic,
            member_id: w.expert,
            action: crate::MembershipAction::Relate {
                reason: "knows the subject".into(),
            },
        },
    )
    .await
    .unwrap();

    // A request with budget records, sends and debits in one commit; replay is
    // current, not a second debit, and a different body under the same
    // command is a conflict.
    let first = w.request(1, "Q1").await.expect("first request");
    assert_eq!(first.status, Status::Pending);
    assert_eq!(first.blocked_by, None);
    assert_eq!(
        (first.remaining, first.context_topic_version > 0),
        (2, true)
    );
    assert_eq!(first.source_turn_id, w.turn);
    assert_eq!(
        (first.question.as_str(), first.reason.as_str()),
        ("Q1", "reason")
    );
    let sent = w.events().await;
    assert_eq!(sent, seeded + 3);
    assert_eq!(w.request(1, "Q1").await, Ok(first.clone()));
    assert_eq!(w.request(1, "Another question").await, Err(Error::Conflict));
    assert_eq!(w.events().await, sent);

    // Ineligible recipients and bad inputs leave nothing behind.
    assert_eq!(
        w.request_with(w.p.commit.as_ref(), &w.principal, 2, w.owner, w.turn, "Q")
            .await,
        Err(ineligible())
    );
    assert_eq!(
        w.request_with(
            w.p.commit.as_ref(),
            &w.principal,
            2,
            w.expert,
            Uuid::from_u128(0x44098),
            "Q"
        )
        .await,
        Err(Error::NotFound)
    );
    assert!(matches!(
        w.request(2, "  ").await,
        Err(Error::Invalid(reason)) if reason == "Write the question and the reason"
    ));
    let expert_principal = crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: w.expert.to_string(),
        },
    };
    assert_eq!(
        w.request_with(
            w.p.commit.as_ref(),
            &expert_principal,
            2,
            w.expert,
            w.turn,
            "Q"
        )
        .await,
        Err(Error::NotFound),
        "non-owner member learns nothing"
    );
    let agent = crate::Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: w.owner.to_string(),
        },
    };
    assert_eq!(
        w.request_with(w.p.commit.as_ref(), &agent, 2, w.expert, w.turn, "Q")
            .await,
        Err(Error::Denied)
    );
    assert_eq!(w.events().await, sent, "rejections write nothing");

    // Four concurrent requests compete for two remaining questions. All read
    // the same versions, so one commits and the rest conflict; retrying the
    // losers with the same commands re-judges each against the new state.
    let gate = Arc::new(GatedCommit {
        inner: w.p.commit.clone(),
        barrier: tokio::sync::Barrier::new(4),
        serial: tokio::sync::Mutex::new(()),
    });
    let w = Arc::new(w);
    let mut wave = Vec::new();
    for command in 10..14u128 {
        let (gate, w) = (gate.clone(), w.clone());
        wave.push(tokio::spawn(async move {
            w.request_with(
                gate.as_ref(),
                &w.principal,
                command,
                w.expert,
                w.turn,
                &format!("Q{command}"),
            )
            .await
        }));
    }
    let mut winners = 0;
    let mut losers = Vec::new();
    for (index, handle) in wave.into_iter().enumerate() {
        match handle.await.unwrap() {
            Ok(_) => winners += 1,
            Err(Error::Conflict) => losers.push(10 + index as u128),
            other => panic!("expert_request concurrency: {other:?}"),
        }
    }
    assert_eq!((winners, losers.len()), (1, 3));
    for command in &losers {
        w.request(*command, &format!("Q{command}"))
            .await
            .expect("expert_request: loser retry");
    }
    let w = Arc::into_inner(w).expect("wave finished");
    let view = w.view().await;
    let count = |status| {
        view.expert_requests
            .iter()
            .filter(|request| request.status == status)
            .count()
    };
    assert_eq!((count(Status::Pending), count(Status::Unresolved)), (3, 2));
    assert_eq!(
        view.state.questions_used as usize,
        1 + count(Status::Pending),
        "debits equal answered questions plus sent requests"
    );
    assert_eq!(view.state.questions_used, view.state.question_limit);
    assert!(view.state.exhausted);

    // Exhausted: a request is only recorded.
    let blocked = w.request(20, "Q20").await.expect("exhausted request");
    assert_eq!(
        (blocked.status, blocked.blocked_by, blocked.remaining),
        (Status::Unresolved, Some(Block::QuestionLimit), 0)
    );
    let recorded_only = w.events().await;
    assert_eq!(
        recorded_only,
        sent + 9 + 1,
        "wave events plus the unresolved record"
    );
    assert_eq!(w.request(20, "Q20").await, Ok(blocked.clone()));
    assert_eq!(w.events().await, recorded_only);
    let unresolved: Vec<_> = w
        .requests()
        .await
        .into_iter()
        .filter(|request| request.status == Status::Unresolved)
        .collect();
    assert_eq!(unresolved.len(), 3);
    let pending = w
        .requests()
        .await
        .into_iter()
        .find(|request| request.status == Status::Pending)
        .unwrap();
    assert_eq!(
        w.dispatch(30, unresolved[0].request_id).await,
        Err(Error::BudgetExhausted)
    );
    assert!(matches!(
        w.dispatch(30, pending.request_id).await,
        Err(Error::Invalid(reason)) if reason == "This request was already sent"
    ));
    assert_eq!(w.events().await, recorded_only);

    // A raise alone leaves the session paused; a resume alone sends nothing.
    let admin = |command| (fixture_uuid(command), w.principal.clone());
    let (raise_command, operator) = admin(40);
    crate::raise_question_limit(
        &crate::AiSessionCommandPorts {
            commit: w.p.commit.as_ref(),
            reader: w.p.sessions.as_ref(),
            ids: w.ids.as_ref(),
            clock: w.clock.as_ref(),
        },
        &operator,
        crate::RaiseQuestionLimitRequest {
            session_id: w.session,
            new_limit: 6,
            command_id: raise_command,
        },
    )
    .await
    .unwrap();
    let after_raise = w.requests().await;
    assert!(after_raise
        .iter()
        .filter(|request| request.status == Status::Unresolved)
        .all(|request| request.blocked_by == Some(Block::SessionPaused)));
    assert_eq!(
        w.dispatch(31, unresolved[0].request_id).await,
        Err(Error::BudgetExhausted)
    );
    crate::resume_ai_session(
        w.p.commit.as_ref(),
        w.p.sessions.as_ref(),
        w.ids.as_ref(),
        w.clock.as_ref(),
        &w.principal,
        w.session,
        fixture_uuid(41),
    )
    .await
    .unwrap();
    let after_resume = w.requests().await;
    assert!(after_resume
        .iter()
        .filter(|request| request.status == Status::Unresolved)
        .all(|request| request.blocked_by.is_none()));
    assert_eq!(
        after_resume
            .iter()
            .filter(|request| request.status == Status::Pending)
            .count(),
        3,
        "raise and resume never send by themselves"
    );

    // Only explicit sends spend the new questions.
    let events_before_send = w.events().await;
    let sent_one = w.dispatch(32, unresolved[0].request_id).await.unwrap();
    assert_eq!((sent_one.status, sent_one.remaining), (Status::Pending, 1));
    assert_eq!(w.events().await, events_before_send + 2);
    assert_eq!(w.dispatch(32, unresolved[0].request_id).await, Ok(sent_one));
    assert_eq!(
        w.dispatch(32, unresolved[1].request_id).await,
        Err(Error::Conflict)
    );
    assert_eq!(
        w.events().await,
        events_before_send + 2,
        "replay adds nothing"
    );
    let sent_two = w.dispatch(33, unresolved[1].request_id).await.unwrap();
    assert_eq!((sent_two.status, sent_two.remaining), (Status::Pending, 0));
    assert_eq!(
        w.events().await,
        events_before_send + 2 + 3,
        "last send exhausts"
    );
    assert_eq!(
        w.dispatch(34, unresolved[2].request_id).await,
        Err(Error::BudgetExhausted)
    );
    let view = w.view().await;
    assert_eq!(view.state.questions_used, view.state.question_limit);
    assert_eq!(
        view.expert_requests
            .iter()
            .filter(|request| request.status == Status::Pending)
            .count()
            + 1,
        view.state.questions_used as usize
    );

    // A recipient who left the topic outranks every budget reason.
    crate::handle_membership(
        w.p.commit.as_ref(),
        w.p.access.clone(),
        w.ids.as_ref(),
        w.clock.as_ref(),
        &w.principal,
        crate::MembershipRequest {
            command_id: fixture_uuid(42),
            topic_id: w.topic,
            member_id: w.expert,
            action: crate::MembershipAction::Remove,
        },
    )
    .await
    .unwrap();
    let left = w.requests().await;
    assert_eq!(
        left[left.len() - 1].blocked_by,
        Some(Block::RecipientUnavailable)
    );
    assert!(left
        .iter()
        .filter(|request| request.status == Status::Pending)
        .all(|request| request.blocked_by.is_none()));
    assert_eq!(
        w.dispatch(35, unresolved[2].request_id).await,
        Err(ineligible())
    );

    // A topic change or a competing session write between the read and the
    // commit loses with no events, and the same command then succeeds.
    for scenario in ["topic_changed", "question_answered"] {
        let w = Arc::new(ExpertWorld::open(h, owner, expert, true).await);
        let before = w.events().await;
        let paused = Arc::new(PausedSharingCommit {
            inner: w.p.commit.clone(),
            pending: parking_lot::Mutex::new(None),
            reached: tokio::sync::Notify::new(),
            released: tokio::sync::Notify::new(),
        });
        let in_flight = {
            let (paused, w) = (paused.clone(), w.clone());
            tokio::spawn(async move {
                w.request_with(paused.as_ref(), &w.principal, 1, w.expert, w.turn, "Q1")
                    .await
            })
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), paused.reached.notified())
            .await
            .expect("expert request reaches commit");
        if scenario == "topic_changed" {
            crate::handle_membership(
                w.p.commit.as_ref(),
                w.p.access.clone(),
                w.ids.as_ref(),
                w.clock.as_ref(),
                &w.principal,
                crate::MembershipRequest {
                    command_id: fixture_uuid(43),
                    topic_id: w.topic,
                    member_id: w.expert,
                    action: crate::MembershipAction::Remove,
                },
            )
            .await
            .unwrap();
        } else {
            let version = w.view().await.version;
            let mut answered = batch(owner, 0x44040, &[(w.session, version, 2)]);
            let reference = |id: u128| ContentRef {
                content_id: Uuid::from_u128(id),
                version: 1,
            };
            let events = vec![
                AiSessionEvent::QuestionAnswered {
                    session_id: w.session,
                    owner_id: owner,
                    question: reference(0x44041),
                    answer: reference(0x44042),
                },
                AiSessionEvent::QuestionBudgetDebited {
                    session_id: w.session,
                    used: 2,
                },
            ];
            for (recorded, event) in answered.events.iter_mut().zip(events) {
                let event = DomainEvent::AiSession(event);
                recorded.header.payload = canonicalize(&event);
                recorded.event = event;
            }
            answered.content_writes = [0x44041, 0x44042]
                .into_iter()
                .map(|id| ContentWrite {
                    reference: reference(id),
                    body: "competing answer".into(),
                })
                .collect();
            w.p.commit.commit(answered).await.unwrap();
        }
        let after_competitor = w.events().await;
        paused.released.notify_one();
        assert_eq!(
            in_flight.await.unwrap(),
            Err(Error::Conflict),
            "expert_request {scenario}"
        );
        assert_eq!(
            w.events().await,
            after_competitor,
            "{scenario}: loser wrote"
        );
        assert!(w.view().await.expert_requests.is_empty());
        assert!(after_competitor >= before);
        if scenario == "topic_changed" {
            assert_eq!(w.request(1, "Q1").await, Err(ineligible()));
        } else {
            let retried = w.request(1, "Q1").await.expect("retry after conflict");
            assert_eq!(retried.status, Status::Pending);
        }
    }
    transcript.push_str(
        "expert_request_budget: fault_rollback atomic_debit replay_current digest_conflict ineligible_one_message owner_human_only concurrent_never_overdraw exhausted_unresolved raise_alone_paused resume_alone_unresolved explicit_send_debits recipient_left_blocked stale_topic_conflict stale_session_conflict\n",
    );
}

/// Seeds a private session of `owner` in `topic` that answered one question
/// and returns the session id with the answered turn's event id.
async fn seed_answered_session(
    p: &PersistencePorts,
    owner: Uuid,
    topic: Uuid,
    session: Uuid,
    identity: u128,
    opening: ContentRef,
) -> Uuid {
    use crate::AiSessionEvent;
    let reference = |id: u128| ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    };
    let events = vec![
        AiSessionEvent::SessionOpened {
            session_id: session,
            topic_id: topic,
            owner_id: owner,
            title: opening.clone(),
            purpose: opening,
            question_limit: 4,
        },
        AiSessionEvent::QuestionAnswered {
            session_id: session,
            owner_id: owner,
            question: reference(identity + 1),
            answer: reference(identity + 2),
        },
        AiSessionEvent::QuestionBudgetDebited {
            session_id: session,
            used: 1,
        },
    ];
    let mut seed = batch(owner, identity, &[(session, 0, events.len())]);
    for (recorded, event) in seed.events.iter_mut().zip(events) {
        let event = DomainEvent::AiSession(event);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
    let turn = seed.events[1].header.event_id;
    seed.content_writes = [
        (identity + 1, "seed question"),
        (identity + 2, "seed answer"),
    ]
    .into_iter()
    .map(|(id, body)| ContentWrite {
        reference: reference(id),
        body: body.into(),
    })
    .collect();
    p.commit
        .commit(seed)
        .await
        .expect("expert request delivery: session fixture");
    turn
}

/// Each party's narrow `expert_exchanges_for` read returns the requests they
/// received and the requests they sent, in send order with their bodies, the
/// same on every backend; requests of another topic are never mixed in, and
/// revocation is judged on current facts.
async fn expert_request_delivery_reads(
    h: &impl PersistenceHarness,
    owner: Uuid,
    transcript: &mut String,
) {
    use crate::{
        handle_membership, AiSessionCommandError as Error, ExpertRequestDelivery,
        ExpertRequestScope, ExpertRequestStatus as Status, MembershipAction, MembershipRequest,
    };

    let expert = h
        .fixture_principals()
        .into_iter()
        .find(|principal| *principal != owner)
        .unwrap_or(Uuid::from_u128(999_999));
    let w = ExpertWorld::open(h, owner, expert, true).await;
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };

    // The owner's session: three requests are sent, then the limit blocks one.
    let mut sent = Vec::new();
    for (command, millis) in [(60u128, 1_000i64), (61, 2_000), (62, 3_000)] {
        w.clock.set_time(millis);
        sent.push(
            w.request(command, &format!("Q{command}"))
                .await
                .expect("sent request"),
        );
    }
    w.clock.set_time(4_000);
    let blocked = w.request(63, "Q63").await.expect("blocked request");
    assert_eq!(blocked.status, Status::Unresolved);

    // The expert's own session addresses the owner, who is related too.
    handle_membership(
        w.p.commit.as_ref(),
        w.p.access.clone(),
        w.ids.as_ref(),
        w.clock.as_ref(),
        &w.principal,
        MembershipRequest {
            command_id: fixture_uuid(0x44061),
            topic_id: w.topic,
            member_id: owner,
            action: MembershipAction::Relate {
                reason: "asked the question".into(),
            },
        },
    )
    .await
    .expect("relate owner");
    let opening = ContentRef {
        content_id: Uuid::from_u128(0x31502 + 10000),
        version: 1,
    };
    let expert_session = Uuid::from_u128(0x44102);
    let expert_turn = seed_answered_session(
        &w.p,
        expert,
        w.topic,
        expert_session,
        0x44120,
        opening.clone(),
    )
    .await;
    w.clock.set_time(5_000);
    let expert_request = crate::request_expert_clarification(
        &crate::ExpertRequestPorts {
            commit: w.p.commit.as_ref(),
            reader: w.p.sessions.as_ref(),
            ids: w.ids.as_ref(),
            clock: w.clock.as_ref(),
        },
        &human(expert),
        crate::ExpertClarificationRequest {
            session_id: expert_session,
            command_id: fixture_uuid(70),
            recipient_id: owner,
            source_turn_id: expert_turn,
            question: "E1".into(),
            reason: "expert reason".into(),
        },
    )
    .await
    .expect("expert's request");
    assert_eq!(expert_request.status, Status::Pending);

    // A second topic with the same people and one request of its own.
    let other_topic = Uuid::from_u128(0x44200);
    let mut open = batch(owner, 0x44200, &[(other_topic, 0, 1)]);
    let title = open.content_writes[0].reference.clone();
    let event = DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
        topic_id: other_topic,
        owner_id: owner,
        title: title.clone(),
        purpose: title.clone(),
    }));
    open.events[0].header.payload = canonicalize(&event);
    open.events[0].event = event;
    w.p.commit.commit(open).await.expect("second topic");
    for (index, action) in [
        MembershipAction::Admit,
        MembershipAction::Relate {
            reason: "second topic expert".into(),
        },
    ]
    .into_iter()
    .enumerate()
    {
        handle_membership(
            w.p.commit.as_ref(),
            w.p.access.clone(),
            w.ids.as_ref(),
            w.clock.as_ref(),
            &w.principal,
            MembershipRequest {
                command_id: fixture_uuid(0x44210 + index as u128),
                topic_id: other_topic,
                member_id: expert,
                action,
            },
        )
        .await
        .expect("second topic membership");
    }
    let other_session = Uuid::from_u128(0x44202);
    let other_turn =
        seed_answered_session(&w.p, owner, other_topic, other_session, 0x44220, title).await;
    w.clock.set_time(6_000);
    let other_request = crate::request_expert_clarification(
        &crate::ExpertRequestPorts {
            commit: w.p.commit.as_ref(),
            reader: w.p.sessions.as_ref(),
            ids: w.ids.as_ref(),
            clock: w.clock.as_ref(),
        },
        &w.principal,
        crate::ExpertClarificationRequest {
            session_id: other_session,
            command_id: fixture_uuid(80),
            recipient_id: expert,
            source_turn_id: other_turn,
            question: "Other topic".into(),
            reason: "other reason".into(),
        },
    )
    .await
    .expect("other topic request");

    // The expert's exchanges in the first topic: the dispatched requests they
    // received and the one they sent, newest first, with the requests' own
    // bodies and no response yet.
    let addressed =
        w.p.sessions
            .expert_exchanges_for(w.topic, expert)
            .await
            .expect("expert exchanges");
    let seen: Vec<_> = addressed
        .entries
        .iter()
        .map(|item| {
            (
                item.request.request_id,
                item.request.question.as_str(),
                item.request.reason.as_str(),
                item.request.dispatched_at_micros,
            )
        })
        .collect();
    assert_eq!(
        seen,
        vec![
            (
                expert_request.request_id,
                "E1",
                "expert reason",
                Some(5_000_000)
            ),
            (sent[2].request_id, "Q62", "reason", Some(3_000_000)),
            (sent[1].request_id, "Q61", "reason", Some(2_000_000)),
            (sent[0].request_id, "Q60", "reason", Some(1_000_000)),
        ],
        "newest first; the unresolved and other-topic requests are absent"
    );
    for item in &addressed.entries {
        assert_eq!(item.topic_id, w.topic);
        assert_eq!(item.request.status, Status::Pending);
        assert_eq!(item.request.scope, ExpertRequestScope::Recipient);
        assert!(item.request.context_topic_version > 0);
        assert_eq!(
            item.exchange,
            crate::ExpertExchangeRecord::open(item.request.request_id),
            "no exchange event yet: open, version 0, no bodies"
        );
    }
    assert_eq!(
        (
            addressed.entries[0].session_id,
            addressed.entries[0].requester_id,
            addressed.entries[0].request.recipient_id,
        ),
        (expert_session, expert, owner)
    );
    for item in &addressed.entries[1..] {
        assert_eq!(
            (
                item.session_id,
                item.requester_id,
                item.request.recipient_id
            ),
            (w.session, owner, expert)
        );
        assert_eq!(item.request.source_turn_id, w.turn);
    }
    assert_eq!(addressed.entries[1].request.command_id, fixture_uuid(62));
    let head =
        w.p.access
            .topic_access_snapshot(w.topic)
            .await
            .unwrap()
            .expect("topic")
            .authorization_position;
    assert_eq!(addressed.position, head, "read position is the ledger head");

    // The owner is a party to the three requests their session sent and to the
    // one the expert's session sent them.
    let to_owner =
        w.p.sessions
            .expert_exchanges_for(w.topic, owner)
            .await
            .unwrap();
    assert_eq!(
        to_owner
            .entries
            .iter()
            .map(|item| (
                item.session_id,
                item.request.request_id,
                item.request.question.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![
            (expert_session, expert_request.request_id, "E1"),
            (w.session, sent[2].request_id, "Q62"),
            (w.session, sent[1].request_id, "Q61"),
            (w.session, sent[0].request_id, "Q60"),
        ]
    );

    // The second topic's request belongs to that topic alone.
    let elsewhere =
        w.p.sessions
            .expert_exchanges_for(other_topic, expert)
            .await
            .unwrap();
    assert_eq!(
        elsewhere
            .entries
            .iter()
            .map(|item| (item.request.request_id, item.topic_id, item.session_id))
            .collect::<Vec<_>>(),
        vec![(other_request.request_id, other_topic, other_session)]
    );
    // Someone nothing was sent to gets an empty answer.
    assert!(w
        .p
        .sessions
        .expert_exchanges_for(w.topic, Uuid::from_u128(0x44099))
        .await
        .unwrap()
        .entries
        .is_empty());

    // Notification-side metadata: the recorded recipient, nothing else.
    let sessions = w.p.sessions.as_ref();
    for request in sent.iter().chain([&blocked]) {
        assert_eq!(
            sessions
                .expert_request_recipient(w.session, request.request_id)
                .await
                .unwrap(),
            Some(expert)
        );
    }
    assert_eq!(
        sessions
            .expert_request_recipient(expert_session, expert_request.request_id)
            .await
            .unwrap(),
        Some(owner)
    );
    assert_eq!(
        sessions
            .expert_request_recipient(w.session, expert_request.request_id)
            .await
            .unwrap(),
        None,
        "a request id on another session's stream is unknown"
    );
    assert_eq!(
        sessions
            .expert_request_recipient(w.session, Uuid::from_u128(0x44098))
            .await
            .unwrap(),
        None
    );

    // The service over the same ports: current facts decide, twice.
    let w = &w;
    let delivery = ExpertRequestDelivery {
        sessions,
        workbench: w.p.workbench.as_ref(),
        content: w.p.content.as_ref(),
    };
    let incoming = |viewer: Uuid| {
        let delivery = &delivery;
        let principal = human(viewer);
        async move { delivery.incoming_reflected(&principal, w.topic).await }
    };
    assert_eq!(
        incoming(expert)
            .await
            .unwrap()
            .0
            .iter()
            .map(|request| request.question.as_str())
            .collect::<Vec<_>>(),
        vec!["Q62", "Q61", "Q60"]
    );
    assert_eq!(
        incoming(owner)
            .await
            .unwrap()
            .0
            .iter()
            .map(|request| request.question.as_str())
            .collect::<Vec<_>>(),
        vec!["E1"]
    );
    let candidates = delivery
        .candidates(&human(owner), w.session)
        .await
        .expect("candidates");
    assert_eq!(
        candidates
            .iter()
            .map(|candidate| (candidate.member_id, candidate.reason.as_str()))
            .collect::<Vec<_>>(),
        vec![(expert, "knows the subject")]
    );
    assert_eq!(
        delivery
            .member_handles(w.topic)
            .await
            .unwrap()
            .keys()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        [owner, expert].into()
    );
    let membership = |command: u128, action| async move {
        handle_membership(
            w.p.commit.as_ref(),
            w.p.access.clone(),
            w.ids.as_ref(),
            w.clock.as_ref(),
            &w.principal,
            MembershipRequest {
                command_id: fixture_uuid(command),
                topic_id: w.topic,
                member_id: expert,
                action,
            },
        )
        .await
        .expect("revocation fixture");
    };
    membership(0x44070, MembershipAction::Remove).await;
    assert_eq!(incoming(expert).await.map(|_| ()), Err(Error::NotFound));
    membership(0x44071, MembershipAction::Admit).await;
    assert!(incoming(expert).await.unwrap().0.is_empty());
    membership(
        0x44072,
        MembershipAction::Relate {
            reason: "again".into(),
        },
    )
    .await;
    assert_eq!(incoming(expert).await.unwrap().0.len(), 3);
    transcript.push_str(
        "expert_request_delivery_reads: addressed_order_and_bodies unresolved_hidden topic_scoped recipient_scoped recipient_metadata_only service_two_snapshots revocation_and_relate\n",
    );
}

/// One person's own stream of delivery settings and read marks: written only
/// by that person's commands, ordered and guarded by its own version, and
/// attributed to no topic.
async fn notification_preferences_stream(
    h: &impl PersistenceHarness,
    owner: Uuid,
    transcript: &mut String,
) {
    use crate::notification::{
        decide_mark_read, notification_preferences_stream_id, AttentionItemKey,
        NotificationDelivery, NotificationEvent, NotificationPreferences,
    };
    use crate::services::attention::{
        read_notification_settings, set_notification_settings, AttentionCommandPorts,
        AttentionError,
    };
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use ideapot_wire::{NotificationDeliveryWire as Wire, NotificationSettingsWire};

    let principal = crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let stream = notification_preferences_stream_id(owner);
    let settings = |expert_requests, changes_affecting_me| NotificationSettingsWire {
        expert_requests,
        changes_affecting_me,
    };

    // Every commit stage leaves nothing behind, and the same command then
    // succeeds exactly once.
    for stage in [
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        // A prior event, so a fault "after the first event" also has one to follow.
        sharing_topic_fixture(&p, owner, Uuid::from_u128(0x47101)).await;
        let ids = FakeId::new(0x47000, 0x47000);
        let clock = FakeClock::new(47);
        let commands = || AttentionCommandPorts {
            commit: p.commit.as_ref(),
            ledger: p.reader.as_ref(),
            ids: &ids,
            clock: &clock,
        };
        let command = fixture_uuid(0x47001);
        h.fail_next_commit_at(stage).await;
        assert_eq!(
            set_notification_settings(
                commands(),
                &principal,
                Wire::DailySummary,
                Wire::Immediate,
                command
            )
            .await,
            Err(AttentionError::Storage),
            "notification fault_{stage:?}"
        );
        assert!(
            p.reader.load_events(stream).await.unwrap().is_empty(),
            "notification fault_{stage:?}: events"
        );
        assert_eq!(
            read_notification_settings(p.reader.as_ref(), &principal)
                .await
                .unwrap(),
            settings(Wire::Immediate, Wire::Immediate),
            "notification fault_{stage:?}: defaults"
        );
        let saved = set_notification_settings(
            commands(),
            &principal,
            Wire::DailySummary,
            Wire::Immediate,
            command,
        )
        .await
        .unwrap();
        assert_eq!(saved, settings(Wire::DailySummary, Wire::Immediate));
        assert_eq!(
            set_notification_settings(
                commands(),
                &principal,
                Wire::DailySummary,
                Wire::Immediate,
                command
            )
            .await,
            Ok(saved),
            "replay is the current settings"
        );
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 1);
    }

    let p = h.fresh().await;
    let topic = Uuid::from_u128(0x47100);
    sharing_topic_fixture(&p, owner, topic).await;
    let topic_events = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap()
        .events
        .len();
    let ids = FakeId::new(0x47200, 0x47200);
    let clock = FakeClock::new(47);
    let commands = || AttentionCommandPorts {
        commit: p.commit.as_ref(),
        ledger: p.reader.as_ref(),
        ids: &ids,
        clock: &clock,
    };
    assert!(p.reader.load_events(stream).await.unwrap().is_empty());
    let first = fixture_uuid(0x47010);
    set_notification_settings(
        commands(),
        &principal,
        Wire::DailySummary,
        Wire::DailySummary,
        first,
    )
    .await
    .unwrap();
    assert_eq!(
        set_notification_settings(
            commands(),
            &principal,
            Wire::Immediate,
            Wire::DailySummary,
            first
        )
        .await,
        Err(AttentionError::Conflict),
        "the same command with other values is a conflict"
    );
    // Identical values under a new command record nothing.
    set_notification_settings(
        commands(),
        &principal,
        Wire::DailySummary,
        Wire::DailySummary,
        fixture_uuid(0x47011),
    )
    .await
    .unwrap();
    assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 1);

    // Read marks use the stream's own version; a stale writer conflicts.
    let mark = |identity: u128, keys: &[u8], version: u64| {
        let keys = keys
            .iter()
            .map(|byte| AttentionItemKey([*byte; 32]))
            .collect();
        let event = DomainEvent::Notification(
            decide_mark_read(&NotificationPreferences::default(), owner, &keys)
                .expect("keys to mark"),
        );
        CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: fixture_uuid(0x47300 + identity),
                    causation_id: fixture_uuid(0x47400 + identity),
                    correlation_id: fixture_uuid(0x47400 + identity),
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: owner.to_string(),
                    },
                    recorded_at: 47_000_000 + identity as i64,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: owner,
                    command_type: "MarkAttentionRead".into(),
                    scope_marker: "personal-notification-preferences".into(),
                    key: fixture_uuid(0x47400 + identity),
                },
                request_digest: [identity as u8; 32],
                result_bytes: Vec::new(),
            },
        }
    };
    p.commit.commit(mark(1, &[9, 3], 1)).await.unwrap();
    assert_eq!(
        p.commit.commit(mark(2, &[5], 1)).await,
        Err(PortError::Conflict),
        "a stale version never lands"
    );
    assert!(
        p.commit
            .lookup_idempotent(
                &mark(2, &[5], 1).idempotency.key,
                mark(2, &[5], 1).idempotency.request_digest
            )
            .await
            .unwrap()
            .is_none(),
        "the loser leaves no receipt"
    );
    p.commit.commit(mark(2, &[5], 2)).await.unwrap();

    // Ledger order and decode are identical on every backend.
    let recorded = p.reader.load_events(stream).await.unwrap();
    let kinds: Vec<_> = recorded
        .iter()
        .map(|recorded| match &recorded.event {
            DomainEvent::Notification(NotificationEvent::NotificationDeliverySet {
                expert_requests,
                changes_affecting_me,
                ..
            }) => format!("set:{expert_requests:?}:{changes_affecting_me:?}"),
            DomainEvent::Notification(NotificationEvent::AttentionItemsMarkedRead {
                item_keys,
                ..
            }) => format!(
                "read:{}",
                item_keys
                    .iter()
                    .map(|key| key.0[0].to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            other => panic!("unexpected event on the personal stream: {other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            format!(
                "set:{:?}:{:?}",
                NotificationDelivery::DailySummary,
                NotificationDelivery::DailySummary
            ),
            "read:3,9".to_string(),
            "read:5".to_string(),
        ]
    );
    for entry in &recorded {
        assert_eq!(entry.header.stream_id, stream);
        assert_eq!(crate::ports::workbench_topic_of(&entry.event), None);
    }
    // Attributed to no topic: the topic read is exactly what it was.
    assert_eq!(
        p.workbench
            .workbench_snapshot(topic)
            .await
            .unwrap()
            .unwrap()
            .events
            .len(),
        topic_events
    );
    // Only this person's stream holds them.
    let other = h
        .fixture_principals()
        .into_iter()
        .find(|principal| *principal != owner)
        .unwrap_or(Uuid::from_u128(999_999));
    assert!(p
        .reader
        .load_events(notification_preferences_stream_id(other))
        .await
        .unwrap()
        .is_empty());
    replay(&p, "notification stream")
        .await
        .validate_gap_free()
        .unwrap();
    transcript.push_str(
        "notification_preferences_stream: fault_rollback replay_digest_conflict stale_version_conflict ordered_decode topic_unattributed\n",
    );
}

const OFFICIALIZATION_TOPIC: Uuid = Uuid::from_u128(0x51000);
const OFFICIALIZATION_OWNER_STATEMENT: Uuid = Uuid::from_u128(0x51010);
const OFFICIALIZATION_MEMBER_STATEMENT: Uuid = Uuid::from_u128(0x51011);
const OFFICIALIZATION_DISSENT_STATEMENT: Uuid = Uuid::from_u128(0x51012);
const OFFICIALIZATION_WORDING: ContentRef = ContentRef {
    content_id: Uuid::from_u128(0x51020),
    version: 1,
};
const OFFICIALIZATION_CONDITIONS: ContentRef = ContentRef {
    content_id: Uuid::from_u128(0x51021),
    version: 1,
};
const OFFICIALIZATION_REASON: ContentRef = ContentRef {
    content_id: Uuid::from_u128(0x51022),
    version: 1,
};

fn officialization_events(candidate: &mut CommitBatch, events: Vec<DomainEvent>) {
    assert_eq!(candidate.events.len(), events.len());
    for (recorded, event) in candidate.events.iter_mut().zip(events) {
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
}

fn officialization_statement(
    statement_id: Uuid,
    member: Uuid,
    position: crate::DecisionPosition,
    reason: ContentRef,
) -> DomainEvent {
    DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
        schema_version: 1,
        statement_id,
        decision_id: crate::agreement::decision_stream_id(OFFICIALIZATION_TOPIC),
        topic_id: OFFICIALIZATION_TOPIC,
        member,
        wording_version: 1,
        topic_version: 4,
        position,
        reason,
        audience: crate::StatementAudience::Holder,
    })
}

/// Raw fixture at topic version 4: the owner opens the topic, admits the
/// member and relates both; the owner proposes wording v1 with conditions and
/// no uncertainty; both related members agree on v1 at topic version 4.
async fn officialization_fixture(p: &PersistencePorts, owner: Uuid, member: Uuid) {
    let topic = OFFICIALIZATION_TOPIC;
    let mut membership = batch(owner, 0x51001, &[(topic, 0, 4)]);
    let reference = membership.content_writes[0].reference.clone();
    officialization_events(
        &mut membership,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: topic,
                owner_id: owner,
                title: reference.clone(),
                purpose: reference.clone(),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: topic,
                member_id: owner,
                reason: reference.clone(),
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
                reason: reference,
            }),
        ],
    );
    p.commit
        .commit(membership)
        .await
        .expect("decision_officialization: membership fixture");
    let decision = crate::agreement::decision_stream_id(topic);
    let mut proposal = batch(owner, 0x51002, &[(decision, 0, 1)]);
    proposal.content_writes = vec![
        ContentWrite {
            reference: OFFICIALIZATION_WORDING,
            body: "Officialize the bounded pilot".into(),
        },
        ContentWrite {
            reference: OFFICIALIZATION_CONDITIONS,
            body: "Only reversible steps".into(),
        },
    ];
    officialization_events(
        &mut proposal,
        vec![DomainEvent::DecisionProposed(crate::DecisionProposed {
            schema_version: 1,
            decision_id: decision,
            topic_id: topic,
            topic_version: 4,
            wording: OFFICIALIZATION_WORDING,
            conditions: Some(OFFICIALIZATION_CONDITIONS),
            uncertainty: None,
            proposed_by: owner,
            premises: None,
        })],
    );
    p.commit
        .commit(proposal)
        .await
        .expect("decision_officialization: proposal fixture");
    let mut statements = batch(
        owner,
        0x51003,
        &[
            (OFFICIALIZATION_OWNER_STATEMENT, 0, 1),
            (OFFICIALIZATION_MEMBER_STATEMENT, 0, 1),
        ],
    );
    statements.content_writes = vec![ContentWrite {
        reference: OFFICIALIZATION_REASON,
        body: "Agreed on the pilot".into(),
    }];
    officialization_events(
        &mut statements,
        vec![
            officialization_statement(
                OFFICIALIZATION_OWNER_STATEMENT,
                owner,
                crate::DecisionPosition::Agree,
                OFFICIALIZATION_REASON,
            ),
            officialization_statement(
                OFFICIALIZATION_MEMBER_STATEMENT,
                member,
                crate::DecisionPosition::Agree,
                OFFICIALIZATION_REASON,
            ),
        ],
    );
    p.commit
        .commit(statements)
        .await
        .expect("decision_officialization: statement fixture");
}

/// Story 5.1: officializing appends exactly one `DecisionOfficialized` to the
/// topic's own official stream (never the topic, decision or statement
/// streams), attributed to the topic so the one workbench snapshot carries it
/// and the official read folds it identically on every backend. A replay
/// returns the first receipt, another command finds the wording already
/// official, a statement committed after the judged snapshot trips the topic
/// guard, and every commit fault rolls back both event and receipt.
async fn decision_officialization(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::official::{
        officialize_decision, OfficialContentService, OfficialMemberRecord, OfficializationPorts,
        OfficializeDecisionRequest,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{AgreementError, DecisionOfficialized, OfficialAgreement};
    use ideapot_kernel::sha2::{Digest, Sha256};

    /// Hands every command the snapshot taken before a competing commit.
    struct PinnedWorkbench(WorkbenchSnapshot);
    #[async_trait]
    impl WorkbenchReadPort for PinnedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
        }
    }

    let topic = OFFICIALIZATION_TOPIC;
    let decision = decision_stream_id(topic);
    let official = official_stream_id(topic);
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let request = |command: u128| OfficializeDecisionRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        topic_version: 4,
        wording_version: 1,
    };
    let key = |principal: Uuid, command: u128| IdempotencyKey {
        principal_id: principal,
        command_type: "OfficializeDecision".into(),
        scope_marker: topic.to_string(),
        key: fixture_uuid(command),
    };
    let digest: [u8; 32] = {
        let mut hasher = Sha256::new();
        hasher.update(b"decision-officialize-v1");
        hasher.update(topic.as_bytes());
        hasher.update(4u64.to_be_bytes());
        hasher.update(1u64.to_be_bytes());
        hasher.finalize().into()
    };
    let mut related = [owner, member];
    related.sort();
    let statement_of = |who: Uuid| {
        if who == owner {
            OFFICIALIZATION_OWNER_STATEMENT
        } else {
            OFFICIALIZATION_MEMBER_STATEMENT
        }
    };
    let clock = Arc::new(FakeClock::new(51));

    // Officialized by the related member who is not the owner.
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let ids = FakeId::new(0x51100, 0x51100);
    let ports = OfficializationPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };
    let receipt = officialize_decision(&ports, &human(member), request(0x51030))
        .await
        .expect("decision_officialization: officialize");
    assert_eq!(receipt.official_version, 1);
    assert!(!receipt.cursor.is_empty());
    let stream = p.reader.load_events(official).await.unwrap();
    assert_eq!(
        stream.len(),
        1,
        "decision_officialization: one official event"
    );
    let recorded = &stream[0];
    assert_eq!(
        recorded.event,
        DomainEvent::DecisionOfficialized(DecisionOfficialized {
            schema_version: 1,
            official_version: 1,
            decision_id: decision,
            topic_id: topic,
            wording_version: 1,
            topic_version: 4,
            wording: OFFICIALIZATION_WORDING,
            conditions: Some(OFFICIALIZATION_CONDITIONS),
            uncertainty: None,
            agreements: related
                .iter()
                .map(|who| OfficialAgreement {
                    member: *who,
                    statement_id: statement_of(*who),
                })
                .collect(),
            officialized_by: member,
        })
    );
    assert_eq!(recorded.header.event_id, fixture_uuid(0x51100));
    assert_eq!(recorded.header.causation_id, fixture_uuid(0x51030));
    assert_eq!(recorded.header.correlation_id, fixture_uuid(0x51030));
    assert_eq!(recorded.header.actor, human(member).actor);
    assert_eq!(recorded.header.recorded_at, 51_000);
    assert_eq!(recorded.header.stream_id, official);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    // Nothing is written to the topic, decision or statement streams.
    assert_eq!(p.reader.load_events(topic).await.unwrap().len(), 4);
    assert_eq!(p.reader.load_events(decision).await.unwrap().len(), 1);
    for statement in [
        OFFICIALIZATION_OWNER_STATEMENT,
        OFFICIALIZATION_MEMBER_STATEMENT,
    ] {
        assert_eq!(p.reader.load_events(statement).await.unwrap().len(), 1);
    }

    assert_eq!(workbench_topic_of(&recorded.event), Some(topic));
    let snapshot = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 4);
    assert_eq!(snapshot.events.last(), Some(recorded));
    let service = OfficialContentService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let (content, position) = service.official_content(owner, topic).await.unwrap();
    assert_eq!(position, snapshot.access.authorization_position);
    assert_eq!(content.topic_id, topic);
    assert_eq!(content.topic_version, 4);
    assert_eq!(content.current_wording_version, Some(1));
    assert_eq!(content.records.len(), 1);
    let record = &content.records[0];
    assert_eq!(record.official_version, 1);
    assert_eq!(record.event_id, recorded.header.event_id);
    assert_eq!(record.decision_id, decision);
    assert_eq!(record.wording_version, 1);
    assert_eq!(record.topic_version, 4);
    assert_eq!(record.wording_ref, OFFICIALIZATION_WORDING);
    assert_eq!(record.wording, "Officialize the bounded pilot");
    assert_eq!(record.conditions_ref, Some(OFFICIALIZATION_CONDITIONS));
    assert_eq!(record.conditions.as_deref(), Some("Only reversible steps"));
    assert_eq!(record.uncertainty_ref, None);
    assert_eq!(record.uncertainty, None);
    assert_eq!(record.officialized_at_micros, 51_000);
    // Backends differ only in which accounts carry handles; the naming rule
    // (a current member's handle, otherwise "a former member") is the same.
    let name = |who: Uuid| {
        snapshot
            .handles
            .get(&who)
            .cloned()
            .unwrap_or_else(|| "a former member".into())
    };
    let mut agreements: Vec<OfficialMemberRecord> = related
        .iter()
        .map(|who| OfficialMemberRecord {
            member_id: *who,
            statement_id: Some(statement_of(*who)),
            handle: name(*who),
        })
        .collect();
    agreements.sort_by(|left, right| left.handle.cmp(&right.handle));
    assert_eq!(record.agreements, agreements);
    assert_eq!(
        record.officialized_by,
        OfficialMemberRecord {
            member_id: member,
            statement_id: None,
            handle: name(member),
        }
    );
    assert_eq!(
        service.official_content(member, topic).await.unwrap(),
        (content.clone(), position),
        "decision_officialization: every current member reads the same record"
    );
    for (viewer, topic_id) in [
        (Uuid::from_u128(0x51099), topic),
        (owner, Uuid::from_u128(0x51098)),
    ] {
        assert_eq!(
            service.official_content(viewer, topic_id).await,
            Err(WorkbenchError::NotFound),
            "decision_officialization: outsiders and missing topics look alike"
        );
    }

    assert_eq!(
        officialize_decision(&ports, &human(member), request(0x51030)).await,
        Ok(receipt.clone()),
        "decision_officialization: the same command replays its receipt"
    );
    assert_eq!(
        officialize_decision(
            &ports,
            &human(member),
            OfficializeDecisionRequest {
                topic_version: 3,
                ..request(0x51030)
            },
        )
        .await,
        Err(WorkbenchError::Conflict),
        "decision_officialization: the same command id with other versions"
    );
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);

    assert_eq!(
        officialize_decision(&ports, &human(owner), request(0x51031)).await,
        Err(WorkbenchError::Invalid(
            AgreementError::AlreadyOfficial.to_string()
        ))
    );
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);
    assert!(p
        .commit
        .lookup_idempotent(&key(owner, 0x51031), digest)
        .await
        .unwrap()
        .is_none());
    replay(&p, "decision_officialization")
        .await
        .validate_gap_free()
        .unwrap();

    // A related member's Dissent on a new statement stream after the judged
    // snapshot: no expected version names it, the topic guard does.
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let pinned = PinnedWorkbench(
        p.workbench
            .workbench_snapshot(topic)
            .await
            .unwrap()
            .unwrap(),
    );
    let dissent_reason = ContentRef {
        content_id: Uuid::from_u128(0x51023),
        version: 1,
    };
    let mut dissent = batch(owner, 0x51004, &[(OFFICIALIZATION_DISSENT_STATEMENT, 0, 1)]);
    dissent.content_writes = vec![ContentWrite {
        reference: dissent_reason.clone(),
        body: "The pilot scope changed".into(),
    }];
    officialization_events(
        &mut dissent,
        vec![officialization_statement(
            OFFICIALIZATION_DISSENT_STATEMENT,
            member,
            crate::DecisionPosition::Dissent,
            dissent_reason,
        )],
    );
    p.commit.commit(dissent).await.unwrap();
    let ids = FakeId::new(0x51200, 0x51200);
    let before = replay(&p, "decision_officialization: guard").await;
    assert_eq!(
        officialize_decision(
            &OfficializationPorts {
                commit: p.commit.as_ref(),
                reads: &pinned,
                ids: &ids,
                clock: clock.as_ref(),
            },
            &human(owner),
            request(0x51032),
        )
        .await,
        Err(WorkbenchError::Conflict),
        "decision_officialization: guard after the judged snapshot"
    );
    assert_eq!(
        replay(&p, "decision_officialization: guard").await.events,
        before.events
    );
    assert!(p.reader.load_events(official).await.unwrap().is_empty());
    assert!(p
        .commit
        .lookup_idempotent(&key(owner, 0x51032), digest)
        .await
        .unwrap()
        .is_none());
    // Judged again on the current snapshot, the Dissent blocks consensus.
    assert_eq!(
        officialize_decision(
            &OfficializationPorts {
                commit: p.commit.as_ref(),
                reads: p.workbench.as_ref(),
                ids: &ids,
                clock: clock.as_ref(),
            },
            &human(owner),
            request(0x51032),
        )
        .await,
        Err(WorkbenchError::Invalid(
            AgreementError::NotConsensus.to_string()
        ))
    );
    assert!(p.reader.load_events(official).await.unwrap().is_empty());

    for stage in [
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        officialization_fixture(&p, owner, member).await;
        let ids = FakeId::new(0x51300, 0x51300);
        let ports = OfficializationPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        };
        let before = replay(&p, "decision_officialization: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert_eq!(
            officialize_decision(&ports, &human(member), request(0x51033)).await,
            Err(WorkbenchError::Unavailable),
            "decision_officialization fault_{stage:?}"
        );
        let rolled_back = replay(&p, "decision_officialization: rollback").await;
        assert_eq!(
            rolled_back.events, before.events,
            "decision_officialization fault_{stage:?}: ledger rolls back"
        );
        assert!(p.reader.load_events(official).await.unwrap().is_empty());
        assert!(
            p.commit
                .lookup_idempotent(&key(member, 0x51033), digest)
                .await
                .unwrap()
                .is_none(),
            "decision_officialization fault_{stage:?}: no receipt"
        );
        let retried = officialize_decision(&ports, &human(member), request(0x51033))
            .await
            .unwrap();
        assert_eq!(retried.official_version, 1);
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);
    }
    transcript.push_str(
        "decision_officialization: official_stream attributed replay already_official guard_conflict rollback\n",
    );
}

/// Story 5.3 uses the same topic/official/execution stream declarations on every
/// backend, including rollback at every persistence boundary.
async fn execution_records(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::services::execution::{
        record_execution_progress, register_execution, state_execution_judgment, ExecutionPorts,
        ExecutionService, RecordExecutionProgressRequest, RegisterExecutionRequest,
        StateExecutionJudgmentRequest,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{ExecutionEvent, ExecutionJudgment, Reversibility};

    // Synthetic handles make the command fixture independent of whether the
    // backend requires account rows. No production port is added for tests.
    struct NamedWorkbench {
        inner: Arc<dyn WorkbenchReadPort>,
        pinned: Option<WorkbenchSnapshot>,
        owner: Uuid,
        member: Uuid,
    }
    #[async_trait]
    impl WorkbenchReadPort for NamedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            let snapshot = match &self.pinned {
                Some(snapshot) => Some(snapshot.clone()),
                None => self.inner.workbench_snapshot(topic_id).await?,
            };
            Ok(snapshot.map(|mut snapshot| {
                snapshot
                    .handles
                    .insert(self.owner, "execution_owner".into());
                snapshot
                    .handles
                    .insert(self.member, "execution_member".into());
                snapshot
            }))
        }
    }
    struct ObservedCommit {
        inner: Arc<dyn CommitPort>,
        batches: std::sync::Mutex<Vec<CommitBatch>>,
    }
    #[async_trait]
    impl CommitPort for ObservedCommit {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.inner.acquire_command_guard(key).await
        }
        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.inner.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
            assert!(candidate.topic_guard.is_none());
            self.batches.lock().unwrap().push(candidate.clone());
            self.inner.commit(candidate).await
        }
    }
    let topic = OFFICIALIZATION_TOPIC;
    let stream = crate::execution_stream_id(topic);
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let registration = |command| RegisterExecutionRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        official_version: 1,
        name: "Pilot rollout".into(),
        description: "A bounded team pilot".into(),
        assignee: "execution_member".into(),
        reversibility: Reversibility::Unclassified,
    };
    let progress = |command, version| RecordExecutionProgressRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        number: 1,
        version,
        note: "First team onboarded".into(),
        completes: false,
    };
    let judgment = |command, version| StateExecutionJudgmentRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        number: 1,
        version,
        judgment: ExecutionJudgment::Stop,
        reason: "Contract unsigned".into(),
        conditions: None,
        review_condition: "When the contract is signed".into(),
    };
    let clock = Arc::new(FakeClock::new(53));
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let official_ids = FakeId::new(0x53000, 0x53000);
    crate::officialize_decision(
        &crate::OfficializationPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &official_ids,
            clock: clock.as_ref(),
        },
        &human(owner),
        crate::OfficializeDecisionRequest {
            topic_id: topic,
            command_id: fixture_uuid(0x53001),
            topic_version: 4,
            wording_version: 1,
        },
    )
    .await
    .unwrap();
    let reads = Arc::new(NamedWorkbench {
        inner: p.workbench.clone(),
        pinned: None,
        owner,
        member,
    });
    let observed = ObservedCommit {
        inner: p.commit.clone(),
        batches: std::sync::Mutex::new(Vec::new()),
    };
    let ids = FakeId::new(0x53100, 0x53100);
    let ports = ExecutionPorts {
        commit: &observed,
        reads: reads.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };
    let registered = register_execution(&ports, &human(member), registration(0x53002))
        .await
        .unwrap();
    assert_eq!(
        (registered.number, registered.version, registered.held),
        (1, 1, None)
    );
    let events = p.reader.load_events(stream).await.unwrap();
    assert_eq!(events.len(), 1);
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(record)) = &events[0].event
    else {
        panic!("execution registration")
    };
    assert_eq!(record.number, 1);
    assert_eq!(record.topic_version, 4);
    assert_eq!(record.official_version, 1);
    assert_eq!(record.assignee, member);
    assert_eq!(record.reversibility, Reversibility::Unclassified);
    assert_eq!(
        record.official_event_id,
        p.reader
            .load_events(crate::official_stream_id(topic))
            .await
            .unwrap()[0]
            .header
            .event_id
    );
    assert_eq!(workbench_topic_of(&events[0].event), Some(topic));
    let snapshot = reads.workbench_snapshot(topic).await.unwrap().unwrap();
    assert!(snapshot.events.contains(&events[0]));
    {
        let batches = observed.batches.lock().unwrap();
        let declarations: BTreeMap<_, _> = batches[0]
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect();
        assert_eq!(
            declarations,
            [
                (topic, 4),
                (crate::official_stream_id(topic), 1),
                (stream, 0)
            ]
            .into()
        );
        assert_eq!(batches[0].content_writes.len(), 2);
    }
    assert_eq!(
        register_execution(&ports, &human(member), registration(0x53002))
            .await
            .unwrap(),
        registered,
    );
    assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 1);
    let progressed = record_execution_progress(&ports, &human(member), progress(0x53003, 1))
        .await
        .unwrap();
    assert_eq!(progressed.version, 2);
    let stated = state_execution_judgment(&ports, &human(owner), judgment(0x53004, 2))
        .await
        .unwrap();
    assert_eq!((stated.version, stated.held), (3, None));
    let held = state_execution_judgment(&ports, &human(member), judgment(0x53005, 3))
        .await
        .unwrap();
    assert_eq!(
        (held.version, held.held),
        (5, Some(ExecutionJudgment::Stop))
    );
    let events = p.reader.load_events(stream).await.unwrap();
    assert_eq!(events.len(), 5);
    let DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentHeld(record)) = &events[4].event
    else {
        panic!("held in same batch")
    };
    assert_eq!(record.round, 1);
    assert_eq!(record.statements.len(), 2);
    assert_eq!(
        record
            .statements
            .iter()
            .map(|s| s.judge)
            .collect::<BTreeSet<_>>(),
        [owner, member].into()
    );
    assert_eq!(
        record_execution_progress(&ports, &human(member), progress(0x53006, 5)).await,
        Err(WorkbenchError::Invalid(
            ideapot_domain::execution::ExecutionError::Stopped.to_string()
        )),
    );
    let service = ExecutionService::new(
        reads.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let (wire, position) = service.read_reflected(owner, topic).await.unwrap();
    assert_eq!(
        position,
        reads
            .workbench_snapshot(topic)
            .await
            .unwrap()
            .unwrap()
            .access
            .authorization_position
    );
    assert_eq!(wire.executions.len(), 1);
    assert_eq!(
        wire.executions[0].state,
        ideapot_wire::ExecutionStateWire::Stopped
    );
    assert!(wire.executions[0].treated_as_irreversible);
    assert_eq!(wire.executions[0].held.len(), 1);
    assert_eq!(wire.executions[0].held[0].statements.len(), 2);
    let (member_wire, _) = service.read_reflected(member, topic).await.unwrap();
    assert_eq!(wire, member_wire);

    // An old judged snapshot loses to any other write on the execution stream,
    // even when its topic and official stream declarations still match.
    let pinned = NamedWorkbench {
        inner: p.workbench.clone(),
        pinned: Some(reads.workbench_snapshot(topic).await.unwrap().unwrap()),
        owner,
        member,
    };
    register_execution(&ports, &human(member), registration(0x53007))
        .await
        .unwrap();
    let before = p.reader.load_events(stream).await.unwrap();
    assert_eq!(
        state_execution_judgment(
            &ExecutionPorts {
                reads: &pinned,
                ..ports
            },
            &human(owner),
            judgment(0x53008, 5),
        )
        .await,
        Err(WorkbenchError::Conflict),
    );
    assert_eq!(p.reader.load_events(stream).await.unwrap(), before);

    // Each failure rolls back content, events and the idempotent receipt.
    for (index, stage) in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ]
    .into_iter()
    .enumerate()
    {
        let request = registration(0x53200 + index as u128);
        let before = p.reader.load_events(stream).await.unwrap();
        // PG snapshot reads catch projections up as a transaction of their
        // own. Arm faults only after that read, so the injected error exercises
        // this command's commit, not a read-side projection catch-up.
        let fault_reads = NamedWorkbench {
            inner: p.workbench.clone(),
            pinned: Some(reads.workbench_snapshot(topic).await.unwrap().unwrap()),
            owner,
            member,
        };
        let fault_ports = ExecutionPorts {
            reads: &fault_reads,
            ..ports
        };
        h.fail_next_commit_at(stage).await;
        assert_eq!(
            register_execution(&fault_ports, &human(member), request.clone()).await,
            Err(WorkbenchError::Unavailable)
        );
        assert_eq!(p.reader.load_events(stream).await.unwrap(), before);
        let failed = observed.batches.lock().unwrap().last().unwrap().clone();
        for write in &failed.content_writes {
            assert!(p.content.get(&write.reference).await.unwrap().is_none());
        }
        let idempotency = &failed.idempotency;
        assert!(p
            .commit
            .lookup_idempotent(&idempotency.key, idempotency.request_digest)
            .await
            .unwrap()
            .is_none());
        assert!(register_execution(&ports, &human(member), request)
            .await
            .is_ok());
    }
    replay(&p, "execution_records")
        .await
        .validate_gap_free()
        .unwrap();
    transcript.push_str("execution_records: registered progress joint_stop refused attributed replay stream_conflict rollback\n");
}

/// Story 5.4: a person links premise P (citing Topic members material M,
/// `P DependsOn Q`) to wording v1. Reviewing unlinked U leaves the topic as
/// it is; changing Q advances it once with a `PremiseChanged` cause and
/// invalidates the current alignment; revising M keeps the direct material
/// advance and adds a premise advance (+2). Every review declares the decision
/// stream and every chain claim stream, so a `DependsOn` committed after the
/// judged snapshot conflicts; the retried command replays its receipt. The
/// recorded premise changes and their S-08 texts fold the same on every backend.
async fn decision_premise_change(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::premise::recorded_changes;
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{PremiseHit, PremiseSourceKind, RecordedPremiseChange};
    use ideapot_wire::agreement::{AgreementActionWire, AgreementCommandWire};
    use ideapot_wire::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire};

    const TOPIC: Uuid = Uuid::from_u128(0x54000);
    const MATERIAL: Uuid = Uuid::from_u128(0x54001);
    const PREMISE: Uuid = Uuid::from_u128(0x54002);
    const DEPENDENCY: Uuid = Uuid::from_u128(0x54003);
    const UNLINKED: Uuid = Uuid::from_u128(0x54004);
    const ALIGNMENT: Uuid = Uuid::from_u128(0x54005);

    fn human(id: Uuid) -> crate::Principal {
        crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id.to_string(),
            },
        }
    }
    /// Hands a command the snapshot taken before a competing commit.
    struct PinnedWorkbench(WorkbenchSnapshot);
    #[async_trait]
    impl WorkbenchReadPort for PinnedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
        }
    }
    /// Records every candidate batch so declarations and reactions are exact.
    struct ObservedCommit {
        inner: Arc<dyn CommitPort>,
        batches: std::sync::Mutex<Vec<CommitBatch>>,
    }
    #[async_trait]
    impl CommitPort for ObservedCommit {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.inner.acquire_command_guard(key).await
        }
        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.inner.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
            self.batches.lock().unwrap().push(candidate.clone());
            self.inner.commit(candidate).await
        }
    }
    impl ObservedCommit {
        fn last(&self) -> CommitBatch {
            self.batches.lock().unwrap().last().unwrap().clone()
        }
        fn count(&self) -> usize {
            self.batches.lock().unwrap().len()
        }
    }
    fn declarations(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
        candidate
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect()
    }
    /// One workbench command through the real service and the observed commit.
    struct Commands<'a> {
        p: &'a PersistencePorts,
        commit: &'a ObservedCommit,
        ids: &'a FakeId,
        clock: &'a FakeClock,
    }
    impl Commands<'_> {
        async fn workbench(
            &self,
            reads: Arc<dyn WorkbenchReadPort>,
            who: Uuid,
            command: u128,
            action: WorkbenchActionWire,
        ) -> Result<WorkbenchResultWire, WorkbenchError> {
            crate::handle_workbench(
                crate::WorkbenchCommandPorts {
                    commit: self.commit,
                    reads,
                    access: self.p.access.clone(),
                    blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: self.p.content.as_ref(),
                    extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: self.ids,
                    clock: self.clock,
                },
                &human(who),
                WorkbenchCommandWire {
                    command_id: fixture_uuid(command),
                    topic_id: TOPIC,
                    action,
                },
            )
            .await
        }
    }
    let review = |claim_id: Uuid, version: u64, state: &str, result: &str| {
        WorkbenchActionWire::ReviewClaim {
            claim_id,
            version,
            condition: None,
            state: state.into(),
            evidence: Vec::new(),
            result: result.into(),
        }
    };
    let reference = |counter: u128| ContentRef {
        content_id: Uuid::from_u128(0x54020 + counter),
        version: 1,
    };
    let decision = decision_stream_id(TOPIC);
    // Story 5.8: every cause batch declares the official stream at its s1
    // version (0 without an official record), whether or not it opens.
    let official = official_stream_id(TOPIC);
    let premise_cause = |event_id: Uuid| crate::ChangeCause {
        kind: crate::ChangeCauseKind::PremiseChanged,
        target: crate::ChangeTarget::Decision { id: decision },
        event_id,
    };

    // Raw fixture at topic version 4 (account-backed principals only): both
    // members related, Topic members material M, claims Q, U and P (a
    // conditional assumption citing M, `P DependsOn Q`) and one alignment.
    let p = h.fresh().await;
    let mut seed = batch(
        owner,
        0x54050,
        &[
            (TOPIC, 0, 4),
            (MATERIAL, 0, 1),
            (DEPENDENCY, 0, 1),
            (UNLINKED, 0, 1),
            (PREMISE, 0, 2),
            (ALIGNMENT, 0, 1),
        ],
    );
    seed.content_writes = [
        "Premise pilot",
        "Decide the pilot",
        "Owns the pilot",
        "Pilot log",
        "Day one notes",
        "Teams keep meeting notes",
        "The office has two floors",
        "Most decisions are written down",
        "Confirm with the decision log audit",
        "Understood the pilot",
    ]
    .into_iter()
    .enumerate()
    .map(|(counter, body)| ContentWrite {
        reference: reference(counter as u128),
        body: body.into(),
    })
    .collect();
    let claim = |claim_id: Uuid, body: ContentRef| crate::ClaimRecorded {
        schema_version: 1,
        claim_id,
        topic_id: TOPIC,
        body,
        form: crate::ContributionForm::Claim,
        state: crate::EpistemicState::Uncertainty,
        evidence: vec![],
        condition: None,
        scope: None,
        review_result: None,
        contributor: owner,
    };
    officialization_events(
        &mut seed,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: TOPIC,
                owner_id: owner,
                title: reference(0),
                purpose: reference(1),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: owner,
                reason: reference(2),
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
                reason: reference(2),
            }),
            DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                schema_version: 1,
                material_id: MATERIAL,
                topic_id: TOPIC,
                title: reference(3),
                body: reference(4),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: crate::MaterialAudience::TopicMembers,
                registered_by: owner,
                attachment: None,
                offline: None,
            }),
            DomainEvent::ClaimRecorded(claim(DEPENDENCY, reference(5))),
            DomainEvent::ClaimRecorded(claim(UNLINKED, reference(6))),
            DomainEvent::ClaimRecorded(crate::ClaimRecorded {
                state: crate::EpistemicState::ConditionalAssumption,
                evidence: vec![crate::MaterialCitation {
                    material_id: MATERIAL,
                    version: 1,
                }],
                condition: Some(reference(8)),
                ..claim(PREMISE, reference(7))
            }),
            DomainEvent::ClaimRelated(crate::ClaimRelated {
                schema_version: 1,
                claim_id: PREMISE,
                topic_id: TOPIC,
                related_claim_id: DEPENDENCY,
                kind: crate::RelationKind::DependsOn,
                recorded_by: owner,
            }),
            DomainEvent::AlignmentRecorded(crate::AlignmentRecorded {
                schema_version: 1,
                alignment_id: ALIGNMENT,
                topic_id: TOPIC,
                member: owner,
                topic_version: 4,
                answers: vec![],
                reason: reference(9),
                outcome: crate::AlignmentOutcome::Aligned,
                personal: None,
            }),
        ],
    );
    p.commit
        .commit(seed)
        .await
        .expect("decision_premise_change: seed");
    let clock = Arc::new(FakeClock::new(54));
    let ids = FakeId::new(0x54100, 0x54100);
    let observed = ObservedCommit {
        inner: p.commit.clone(),
        batches: std::sync::Mutex::new(Vec::new()),
    };
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: clock.as_ref(),
    };
    let topic_reader = p.reader.clone();
    let topic_events = || {
        let reader = topic_reader.clone();
        async move { reader.load_events(TOPIC).await.unwrap() }
    };

    // A person links P; the stored wording carries exactly that premise.
    crate::handle_agreement(
        &observed,
        p.workbench.clone(),
        p.access.clone(),
        &ids,
        clock.as_ref(),
        &human(owner),
        AgreementCommandWire {
            command_id: fixture_uuid(0x54011),
            topic_id: TOPIC,
            action: AgreementActionWire::ProposeDecision {
                topic_version: 4,
                wording: "Adopt a written-decision pilot".into(),
                conditions: String::new(),
                uncertainty: String::new(),
                premises: vec![PREMISE],
            },
        },
    )
    .await
    .expect("decision_premise_change: propose");
    let proposed = p.reader.load_events(decision).await.unwrap();
    assert_eq!(proposed.len(), 1);
    let DomainEvent::DecisionProposed(proposal) = &proposed[0].event else {
        panic!("decision_premise_change: proposal")
    };
    assert_eq!(proposal.premises, Some(vec![PREMISE]));
    assert_eq!(proposed[0].header.payload, canonicalize(&proposed[0].event));
    assert_eq!(workbench_topic_of(&proposed[0].event), Some(TOPIC));

    // Unlinked U: only the review is written, yet the judged decision and
    // chain claim streams are declared; no topic-wide guard.
    let before = replay(&p, "decision_premise_change: unlinked").await;
    commands
        .workbench(
            p.workbench.clone(),
            member,
            0x54012,
            review(UNLINKED, 1, "If premise", "The floors were counted"),
        )
        .await
        .expect("decision_premise_change: unlinked review");
    let unlinked = observed.last();
    assert!(unlinked.topic_guard.is_none());
    assert_eq!(unlinked.events.len(), 1);
    assert!(matches!(
        unlinked.events[0].event,
        DomainEvent::ClaimReviewed(_)
    ));
    assert_eq!(
        declarations(&unlinked),
        [
            (TOPIC, 4),
            (UNLINKED, 1),
            (decision, 1),
            (PREMISE, 2),
            (DEPENDENCY, 1)
        ]
        .into()
    );
    assert_eq!(
        replay(&p, "decision_premise_change: unlinked")
            .await
            .events
            .len(),
        before.events.len() + 1
    );
    assert_eq!(topic_events().await.len(), 4);
    assert_eq!(p.reader.load_events(ALIGNMENT).await.unwrap().len(), 1);

    // Q changes state: the review, one `PremiseChanged` advance and the
    // current alignment's invalidation, all caused by the review.
    commands
        .workbench(
            p.workbench.clone(),
            member,
            0x54013,
            review(DEPENDENCY, 1, "If premise", "Notes are kept only sometimes"),
        )
        .await
        .expect("decision_premise_change: chain review");
    let advanced = observed.last();
    assert!(advanced.topic_guard.is_none());
    assert_eq!(
        declarations(&advanced),
        [
            (TOPIC, 4),
            (DEPENDENCY, 1),
            (decision, 1),
            (PREMISE, 2),
            (ALIGNMENT, 1),
            (official, 0)
        ]
        .into()
    );
    assert_eq!(advanced.events.len(), 3);
    let review_id = advanced.events[0].header.event_id;
    assert!(matches!(
        &advanced.events[0].event,
        DomainEvent::ClaimReviewed(event) if event.claim_id == DEPENDENCY
    ));
    assert_eq!(
        advanced.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(review_id)),
            advanced_by: member,
        })
    );
    assert_eq!(
        advanced.events[2].event,
        DomainEvent::AlignmentInvalidated(crate::AlignmentInvalidated {
            schema_version: 1,
            alignment_id: ALIGNMENT,
            topic_id: TOPIC,
            member: owner,
            topic_version: 5,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(review_id)),
        })
    );
    for (stream, recorded) in [DEPENDENCY, TOPIC, ALIGNMENT]
        .into_iter()
        .zip(&advanced.events)
    {
        assert_eq!(recorded.header.stream_id, stream);
        assert_eq!(
            p.reader.load_events(stream).await.unwrap().last(),
            Some(recorded),
            "decision_premise_change: stored reaction round-trips"
        );
    }
    for reaction in &advanced.events[1..] {
        assert_eq!(reaction.header.causation_id, review_id);
    }
    assert_eq!(topic_events().await.len(), 5);

    // M is cited by P: the direct material advance stays, then one premise
    // advance; the alignment is already invalidated.
    commands
        .workbench(
            p.workbench.clone(),
            owner,
            0x54014,
            WorkbenchActionWire::ReviseMaterial {
                material_id: MATERIAL,
                version: 1,
                filename: "pilot-log.md".into(),
                body: "Day two notes".into(),
                reason: "Added day two".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await
        .expect("decision_premise_change: material revision");
    let revised = observed.last();
    assert!(revised.topic_guard.is_none());
    assert_eq!(
        declarations(&revised),
        [
            (TOPIC, 5),
            (MATERIAL, 1),
            (decision, 1),
            (PREMISE, 2),
            (DEPENDENCY, 2),
            (official, 0)
        ]
        .into()
    );
    assert_eq!(revised.events.len(), 3);
    let revision_id = revised.events[0].header.event_id;
    assert!(matches!(
        &revised.events[0].event,
        DomainEvent::MaterialRevised(event) if event.material_id == MATERIAL && event.version == 2
    ));
    assert_eq!(
        revised.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: Some(MATERIAL),
            material_version: Some(2),
            cause: Some(crate::ChangeCause {
                kind: crate::ChangeCauseKind::MaterialRevised,
                target: crate::ChangeTarget::Material { id: MATERIAL },
                event_id: revision_id,
            }),
            advanced_by: owner,
        })
    );
    assert_eq!(
        revised.events[2].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(revision_id)),
            advanced_by: owner,
        })
    );
    for reaction in &revised.events[1..] {
        assert_eq!(reaction.header.causation_id, revision_id);
    }
    let stored_topic = topic_events().await;
    assert_eq!(stored_topic.len(), 7);
    assert_eq!(stored_topic[5..], revised.events[1..]);
    assert_eq!(p.reader.load_events(ALIGNMENT).await.unwrap().len(), 2);

    // Every backend re-derives the same verified changes from its ledger.
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let review_change = RecordedPremiseChange {
        cause: premise_cause(review_id),
        topic_version: 5,
        hit: PremiseHit {
            wording_versions: vec![1],
            premise: PREMISE,
            path: vec![PREMISE, DEPENDENCY],
            material: None,
        },
        previous_state: Some(crate::EpistemicState::Uncertainty),
        state: Some(crate::EpistemicState::IfPremise),
        corrected: false,
        source: PremiseSourceKind::Review,
        recorded_at: advanced.events[0].header.recorded_at,
    };
    let material_change = RecordedPremiseChange {
        cause: premise_cause(revision_id),
        topic_version: 7,
        hit: PremiseHit {
            wording_versions: vec![1],
            premise: PREMISE,
            path: vec![PREMISE],
            material: Some(MATERIAL),
        },
        previous_state: None,
        state: None,
        corrected: false,
        source: PremiseSourceKind::MaterialRevised { version: 2 },
        recorded_at: revised.events[0].header.recorded_at,
    };
    assert_eq!(
        recorded_changes(&snapshot),
        vec![review_change.clone(), material_change.clone()]
    );
    let agreement = crate::TopicAgreementService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let wording = agreement
        .read(owner, TOPIC)
        .await
        .unwrap()
        .decision
        .expect("decision_premise_change: current wording");
    assert_eq!(
        wording
            .premises
            .iter()
            .map(|premise| premise.claim_id)
            .collect::<Vec<_>>(),
        [PREMISE]
    );
    let premise_review = wording
        .premise_review
        .clone()
        .expect("decision_premise_change: premise review");
    assert!(premise_review.review_needed);
    assert_eq!(
        premise_review
            .changes
            .iter()
            .map(|change| (
                change.topic_version,
                change.premise_claim_id,
                change.text.as_str(),
                change.path.clone()
            ))
            .collect::<Vec<_>>(),
        [
            (
                5,
                PREMISE,
                "Premise changed — review needed: “Teams keep meeting notes”, on which decision premise “Most decisions are written down” depends, changed from Uncertainty to If premise at Topic v5.",
                vec![
                    "Most decisions are written down".to_string(),
                    "Teams keep meeting notes".to_string()
                ]
            ),
            (
                7,
                PREMISE,
                "Premise changed — review needed: “Pilot log” changed from v1 to v2 at Topic v7; it is cited by decision premise “Most decisions are written down”.",
                vec!["Most decisions are written down".to_string()]
            ),
        ]
    );
    assert_eq!(
        agreement.read(member, TOPIC).await.unwrap().decision,
        Some(wording),
        "decision_premise_change: every member reads the same premises"
    );

    // A `DependsOn` from P committed after the judged snapshot moves P's
    // stream: the pinned review conflicts with nothing written.
    let pinned: Arc<dyn WorkbenchReadPort> = Arc::new(PinnedWorkbench(snapshot));
    commands
        .workbench(
            p.workbench.clone(),
            owner,
            0x54015,
            WorkbenchActionWire::RelateClaim {
                claim_id: PREMISE,
                related_claim_id: UNLINKED,
                kind: "Depends on".into(),
            },
        )
        .await
        .expect("decision_premise_change: relate");
    let before = replay(&p, "decision_premise_change: conflict").await;
    let retried = review(DEPENDENCY, 2, "Uncertainty", "Notes are kept again");
    assert_eq!(
        commands
            .workbench(pinned, member, 0x54016, retried.clone())
            .await,
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(declarations(&failed)[&PREMISE], 2);
    assert_eq!(
        replay(&p, "decision_premise_change: conflict").await.events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());

    // The same command judged again on the new chain commits, then replays.
    let result = commands
        .workbench(p.workbench.clone(), member, 0x54016, retried.clone())
        .await
        .expect("decision_premise_change: retried review");
    let committed = observed.last();
    assert_eq!(
        declarations(&committed),
        [
            (TOPIC, 7),
            (DEPENDENCY, 2),
            (decision, 1),
            (PREMISE, 3),
            (UNLINKED, 2),
            (official, 0)
        ]
        .into()
    );
    assert_eq!(committed.events.len(), 2);
    let retried_id = committed.events[0].header.event_id;
    assert_eq!(
        committed.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(retried_id)),
            advanced_by: member,
        })
    );
    let batches = observed.count();
    let ledger = replay(&p, "decision_premise_change: replay").await;
    assert_eq!(
        commands
            .workbench(p.workbench.clone(), member, 0x54016, retried)
            .await,
        Ok(result),
        "decision_premise_change: the same command replays its receipt"
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "decision_premise_change: replay").await.events,
        ledger.events
    );
    assert_eq!(topic_events().await.len(), 8);
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        recorded_changes(&snapshot),
        vec![
            review_change,
            material_change,
            RecordedPremiseChange {
                cause: premise_cause(retried_id),
                topic_version: 8,
                hit: PremiseHit {
                    wording_versions: vec![1],
                    premise: PREMISE,
                    path: vec![PREMISE, DEPENDENCY],
                    material: None,
                },
                previous_state: Some(crate::EpistemicState::IfPremise),
                state: Some(crate::EpistemicState::Uncertainty),
                corrected: false,
                source: PremiseSourceKind::Review,
                recorded_at: committed.events[0].header.recorded_at,
            },
        ]
    );
    ledger.validate_gap_free().unwrap();
    transcript.push_str("decision_premise_change: unlinked_no_advance premise_advance material_double_advance chain_conflict replay\n");
}

/// Story 5.8: a recorded cause opens reconsideration of the current official
/// record in the cause's own batch on the topic's official stream, attributed
/// to the topic; a cause while one is open adds only the official stream
/// declaration; the last related member's "no change needed" confirmation
/// closes it in its own batch; a new cause opens the next one from the closed
/// topic version; re-officialization closes by fold alone. Replays, a cause
/// judged before a competing officialization, a confirmation judged before a
/// competing one and every commit fault behave the same on every backend.
async fn decision_reconsideration(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::official::{
        officialize_decision, OfficialContentService, OfficializationPorts, OfficializationReceipt,
        OfficializeDecisionRequest,
    };
    use crate::services::reconsideration::{
        confirm_no_change_needed, fold_reconsiderations, official_agreement_state,
        ConfirmNoChangeRequest, NoChangeReceipt, OfficialAgreementState, ReconsiderationPorts,
        ReconsiderationStatus,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        AgreedOfficial, Closure, NoChangeConfirmation, NoChangeConfirmed, ReconsiderationClosed,
        ReconsiderationEvent, ReconsiderationOpened,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire};

    const TOPIC: Uuid = Uuid::from_u128(0x58000);
    const MATERIAL: Uuid = Uuid::from_u128(0x58001);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x58010);
    const MEMBER_AGREE: Uuid = Uuid::from_u128(0x58011);
    const OWNER_AGAIN: Uuid = Uuid::from_u128(0x58012);
    const MEMBER_AGAIN: Uuid = Uuid::from_u128(0x58013);

    fn human(id: Uuid) -> crate::Principal {
        crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id.to_string(),
            },
        }
    }
    fn reference(counter: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(0x58020 + counter),
            version: 1,
        }
    }
    fn declarations(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
        candidate
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect()
    }
    fn is_reconsideration(recorded: &RecordedDomainEvent) -> bool {
        matches!(recorded.event, DomainEvent::Reconsideration(_))
    }
    fn statement(
        statement_id: Uuid,
        who: Uuid,
        topic_version: u64,
        reason: ContentRef,
    ) -> DomainEvent {
        DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
            schema_version: 1,
            statement_id,
            decision_id: decision_stream_id(TOPIC),
            topic_id: TOPIC,
            member: who,
            wording_version: 1,
            topic_version,
            position: crate::DecisionPosition::Agree,
            reason,
            audience: crate::StatementAudience::Holder,
        })
    }
    /// Hands a command the snapshot taken before a competing commit.
    struct PinnedWorkbench(WorkbenchSnapshot);
    #[async_trait]
    impl WorkbenchReadPort for PinnedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
        }
    }
    /// Records every candidate batch. With `capture` it commits nothing and
    /// reports the backend unavailable, so a fault can then be injected on
    /// exactly the batch the real command assembled.
    struct ObservedCommit {
        inner: Arc<dyn CommitPort>,
        capture: bool,
        batches: std::sync::Mutex<Vec<CommitBatch>>,
    }
    #[async_trait]
    impl CommitPort for ObservedCommit {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.inner.acquire_command_guard(key).await
        }
        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.inner.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
            self.batches.lock().unwrap().push(candidate.clone());
            if self.capture {
                return Err(PortError::Unavailable("captured".into()));
            }
            self.inner.commit(candidate).await
        }
    }
    impl ObservedCommit {
        fn new(inner: Arc<dyn CommitPort>, capture: bool) -> Self {
            Self {
                inner,
                capture,
                batches: std::sync::Mutex::new(Vec::new()),
            }
        }
        fn last(&self) -> CommitBatch {
            self.batches.lock().unwrap().last().unwrap().clone()
        }
        fn count(&self) -> usize {
            self.batches.lock().unwrap().len()
        }
    }
    /// The real cause, officialization and confirmation commands.
    struct Commands<'a> {
        p: &'a PersistencePorts,
        commit: &'a ObservedCommit,
        ids: &'a FakeId,
        clock: &'a FakeClock,
    }
    impl Commands<'_> {
        /// `who` revises the Topic members material from `version`.
        async fn revise(
            &self,
            reads: Arc<dyn WorkbenchReadPort>,
            who: Uuid,
            command: u128,
            version: u64,
        ) -> Result<WorkbenchResultWire, WorkbenchError> {
            crate::handle_workbench(
                crate::WorkbenchCommandPorts {
                    commit: self.commit,
                    reads,
                    access: self.p.access.clone(),
                    blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: self.p.content.as_ref(),
                    extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: self.ids,
                    clock: self.clock,
                },
                &human(who),
                WorkbenchCommandWire {
                    command_id: fixture_uuid(command),
                    topic_id: TOPIC,
                    action: WorkbenchActionWire::ReviseMaterial {
                        material_id: MATERIAL,
                        version,
                        filename: "pilot-log.md".into(),
                        body: format!("Notes v{}", version + 1),
                        reason: format!("Corrected v{version}"),
                        attachment: None,
                        interpretation: None,
                        position: None,
                    },
                },
            )
            .await
        }
        async fn officialize(
            &self,
            who: Uuid,
            command: u128,
            topic_version: u64,
        ) -> Result<OfficializationReceipt, WorkbenchError> {
            officialize_decision(
                &OfficializationPorts {
                    commit: self.commit,
                    reads: self.p.workbench.as_ref(),
                    ids: self.ids,
                    clock: self.clock,
                },
                &human(who),
                OfficializeDecisionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    topic_version,
                    wording_version: 1,
                },
            )
            .await
        }
        async fn confirm(
            &self,
            reads: &dyn WorkbenchReadPort,
            who: Uuid,
            command: u128,
            topic_version: u64,
            reason: &str,
        ) -> Result<NoChangeReceipt, WorkbenchError> {
            confirm_no_change_needed(
                &ReconsiderationPorts {
                    commit: self.commit,
                    reads,
                    ids: self.ids,
                    clock: self.clock,
                },
                &human(who),
                ConfirmNoChangeRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    reconsideration: 1,
                    topic_version,
                    reason: reason.into(),
                },
            )
            .await
        }
    }
    /// Raw fixture at topic version 4 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates both, registers
    /// the Topic members material M and proposes wording v1; both agree.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x58050,
            &[
                (TOPIC, 0, 4),
                (MATERIAL, 0, 1),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (MEMBER_AGREE, 0, 1),
            ],
        );
        seed.content_writes = [
            "Reconsideration pilot",
            "Decide the pilot",
            "Owns the pilot",
            "Pilot log",
            "Day one notes",
            "Adopt a written-decision pilot",
            "Agreed on the pilot",
        ]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(counter as u128),
            body: body.into(),
        })
        .collect();
        officialization_events(
            &mut seed,
            vec![
                DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                    topic_id: TOPIC,
                    owner_id: owner,
                    title: reference(0),
                    purpose: reference(1),
                })),
                DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: member,
                }),
                DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: owner,
                    reason: reference(2),
                }),
                DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: member,
                    reason: reference(2),
                }),
                DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                    schema_version: 1,
                    material_id: MATERIAL,
                    topic_id: TOPIC,
                    title: reference(3),
                    body: reference(4),
                    original_location: None,
                    source_revision: None,
                    authored_at_micros: None,
                    audience: crate::MaterialAudience::TopicMembers,
                    registered_by: owner,
                    attachment: None,
                    offline: None,
                }),
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 4,
                    wording: reference(5),
                    conditions: None,
                    uncertainty: None,
                    proposed_by: owner,
                    premises: None,
                }),
                statement(OWNER_AGREE, owner, 4, reference(6)),
                statement(MEMBER_AGREE, member, 4, reference(6)),
            ],
        );
        p.commit
            .commit(seed)
            .await
            .expect("decision_reconsideration: seed");
    }
    /// Both related members agree again at `topic_version` on new streams.
    async fn restate(p: &PersistencePorts, owner: Uuid, member: Uuid, topic_version: u64) {
        let mut statements = batch(owner, 0x58060, &[(OWNER_AGAIN, 0, 1), (MEMBER_AGAIN, 0, 1)]);
        statements.content_writes = vec![ContentWrite {
            reference: reference(7),
            body: "Still agreed on the pilot".into(),
        }];
        officialization_events(
            &mut statements,
            vec![
                statement(OWNER_AGAIN, owner, topic_version, reference(7)),
                statement(MEMBER_AGAIN, member, topic_version, reference(7)),
            ],
        );
        p.commit
            .commit(statements)
            .await
            .expect("decision_reconsideration: restatement");
    }
    /// A fault at `stage` leaves nothing of `candidate`; the same batch then
    /// commits once and its retry returns the same receipt.
    async fn rolled_back(
        h: &impl PersistenceHarness,
        p: &PersistencePorts,
        candidate: &CommitBatch,
        stage: CommitStage,
    ) {
        let before = replay(p, "decision_reconsideration: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "decision_reconsideration fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "decision_reconsideration: rollback").await.events,
            before.events,
            "decision_reconsideration fault_{stage:?}: ledger rolls back"
        );
        for write in &candidate.content_writes {
            assert!(p.content.get(&write.reference).await.unwrap().is_none());
        }
        assert!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "decision_reconsideration fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("decision_reconsideration: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("decision_reconsideration: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(58));
    let mut related = [owner, member];
    related.sort();
    let material_cause = |event_id: Uuid| crate::ChangeCause {
        kind: crate::ChangeCauseKind::MaterialRevised,
        target: crate::ChangeTarget::Material { id: MATERIAL },
        event_id,
    };
    let digest = |topic_version: u64, reason: &str| -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"reconsideration-no-change-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(1u64.to_be_bytes());
        hasher.update(topic_version.to_be_bytes());
        hasher.update((reason.len() as u64).to_be_bytes());
        hasher.update(reason.as_bytes());
        hasher.finalize().into()
    };
    let snapshot_of = |p: &PersistencePorts| {
        let workbench = p.workbench.clone();
        async move { workbench.workbench_snapshot(TOPIC).await.unwrap().unwrap() }
    };

    // Official version 1 at topic version 4.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x58100, 0x58100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: clock.as_ref(),
    };
    assert_eq!(
        commands
            .officialize(member, 0x58030, 4)
            .await
            .expect("decision_reconsideration: officialize")
            .official_version,
        1
    );
    let first_official = p.reader.load_events(official).await.unwrap();
    assert_eq!(first_official.len(), 1);
    let official_event_id = first_official[0].header.event_id;
    let snapshot = snapshot_of(&p).await;
    let (_, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 1,
            official_event_id,
            agreed_topic_version: 4,
        })
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::Current
    );

    // The owner revises M: the revision, the topic advance and the opening of
    // reconsideration 1 commit together; the batch declares the official
    // and empty execution streams beside the existing declarations.
    commands
        .revise(p.workbench.clone(), owner, 0x58031, 1)
        .await
        .expect("decision_reconsideration: first revision");
    let revised = observed.last();
    assert!(revised.topic_guard.is_none());
    assert_eq!(
        declarations(&revised),
        [
            (TOPIC, 4),
            (MATERIAL, 1),
            (decision, 1),
            (official, 1),
            (crate::execution_stream_id(TOPIC), 0),
        ]
        .into()
    );
    assert_eq!(revised.events.len(), 3);
    let revision_id = revised.events[0].header.event_id;
    assert!(matches!(
        &revised.events[0].event,
        DomainEvent::MaterialRevised(event) if event.material_id == MATERIAL && event.version == 2
    ));
    assert_eq!(
        revised.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: Some(MATERIAL),
            material_version: Some(2),
            cause: Some(material_cause(revision_id)),
            advanced_by: owner,
        })
    );
    let first_opening = ReconsiderationOpened {
        reconsideration: 1,
        topic_id: TOPIC,
        decision_id: decision,
        official_version: 1,
        official_event_id,
        agreed_topic_version: 4,
        topic_version: 5,
        causes: vec![material_cause(revision_id)],
    };
    let opened = &revised.events[2];
    assert_eq!(
        opened.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
            first_opening.clone()
        ))
    );
    assert_eq!(opened.header.stream_id, official);
    assert_eq!(opened.header.causation_id, revision_id);
    assert_eq!(opened.header.correlation_id, fixture_uuid(0x58031));
    assert_eq!(opened.header.actor, human(owner).actor);
    assert_eq!(opened.header.payload, canonicalize(&opened.event));
    assert_eq!(workbench_topic_of(&opened.event), Some(TOPIC));
    for (stream, recorded) in [MATERIAL, TOPIC, official].into_iter().zip(&revised.events) {
        assert_eq!(recorded.header.stream_id, stream);
        assert_eq!(
            p.reader.load_events(stream).await.unwrap().last(),
            Some(recorded),
            "decision_reconsideration: stored reaction round-trips"
        );
    }
    let stored = p.reader.load_events(official).await.unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0], first_official[0]);
    let global = replay(&p, "decision_reconsideration: batch order").await;
    assert_eq!(
        global.events[global.events.len() - 3..]
            .iter()
            .map(|event| &event.recorded)
            .collect::<Vec<_>>(),
        revised.events.iter().collect::<Vec<_>>(),
        "decision_reconsideration: one batch in its own order"
    );
    let snapshot = snapshot_of(&p).await;
    assert_eq!(snapshot.access.facts.version, 5);
    assert_eq!(snapshot.events.last(), Some(opened));
    let (folded, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!((folded.version, folded.records.len()), (2, 1));
    assert_eq!(
        state
            .open()
            .map(|record| (record.opened_event_id, record.opened.clone())),
        Some((opened.header.event_id, first_opening.clone()))
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 5,
        }
    );

    // Another cause while it is open: no reconsideration event, only the
    // official stream declaration.
    commands
        .revise(p.workbench.clone(), owner, 0x58032, 2)
        .await
        .expect("decision_reconsideration: second revision");
    let again = observed.last();
    assert!(again.topic_guard.is_none());
    assert_eq!(
        declarations(&again),
        [(TOPIC, 5), (MATERIAL, 2), (decision, 1), (official, 2)].into()
    );
    assert_eq!(again.events.len(), 2);
    assert!(!again.events.iter().any(is_reconsideration));
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);

    // The owner confirms at topic version 6: one confirmation, still open.
    let owner_reason = "  The log is mirrored elsewhere  ";
    let first = commands
        .confirm(p.workbench.as_ref(), owner, 0x58033, 6, owner_reason)
        .await
        .expect("decision_reconsideration: first confirmation");
    assert_eq!((first.reconsideration, first.closed), (1, false));
    assert!(!first.cursor.is_empty());
    let confirmed = observed.last();
    assert!(confirmed.topic_guard.is_none());
    assert_eq!(confirmed.expected_versions.len(), 2);
    assert_eq!(declarations(&confirmed), [(TOPIC, 6), (official, 2)].into());
    assert_eq!(confirmed.content_writes.len(), 1);
    let owner_reason_ref = confirmed.content_writes[0].reference.clone();
    assert_eq!(owner_reason_ref.version, 1);
    assert_eq!(
        confirmed.content_writes[0].body,
        "The log is mirrored elsewhere"
    );
    assert_eq!(
        confirmed.idempotency.key,
        IdempotencyKey {
            principal_id: owner,
            command_type: "ConfirmNoChangeNeeded".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x58033),
        }
    );
    assert_eq!(
        confirmed.idempotency.request_digest,
        digest(6, "The log is mirrored elsewhere")
    );
    assert_eq!(
        confirmed.idempotency.result_bytes,
        br#"{"reconsideration":1,"closed":false}"#
    );
    assert_eq!(confirmed.events.len(), 1);
    let owner_confirmation = &confirmed.events[0];
    assert_eq!(
        owner_confirmation.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
            reconsideration: 1,
            topic_id: TOPIC,
            topic_version: 6,
            member: owner,
            reason: owner_reason_ref.clone(),
        }))
    );
    assert_eq!(owner_confirmation.header.stream_id, official);
    assert_eq!(
        owner_confirmation.header.causation_id,
        fixture_uuid(0x58033)
    );
    assert_eq!(
        owner_confirmation.header.correlation_id,
        fixture_uuid(0x58033)
    );
    assert_eq!(owner_confirmation.header.actor, human(owner).actor);
    assert_eq!(
        owner_confirmation.header.payload,
        canonicalize(&owner_confirmation.event)
    );
    assert_eq!(workbench_topic_of(&owner_confirmation.event), Some(TOPIC));
    assert_eq!(
        p.content.get(&owner_reason_ref).await.unwrap().as_deref(),
        Some("The log is mirrored elsewhere")
    );
    assert_eq!(
        p.reader.load_events(official).await.unwrap().last(),
        Some(owner_confirmation)
    );

    // The member's confirmation closes it in the same batch, naming every
    // related member's counted confirmation in related-set order.
    let second = commands
        .confirm(
            p.workbench.as_ref(),
            member,
            0x58034,
            6,
            "Nothing in the decision moved",
        )
        .await
        .expect("decision_reconsideration: closing confirmation");
    assert_eq!((second.reconsideration, second.closed), (1, true));
    let closing = observed.last();
    assert!(closing.topic_guard.is_none());
    assert_eq!(declarations(&closing), [(TOPIC, 6), (official, 3)].into());
    assert_eq!(
        closing.idempotency.result_bytes,
        br#"{"reconsideration":1,"closed":true}"#
    );
    assert_eq!(closing.events.len(), 2);
    let member_confirmation = &closing.events[0];
    assert!(matches!(
        &member_confirmation.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(event))
            if event.member == member && event.topic_version == 6 && event.reconsideration == 1
    ));
    let first_closure = ReconsiderationClosed {
        reconsideration: 1,
        topic_id: TOPIC,
        topic_version: 6,
        confirmations: related
            .iter()
            .map(|who| NoChangeConfirmation {
                member: *who,
                confirmation_id: if *who == owner {
                    owner_confirmation.header.event_id
                } else {
                    member_confirmation.header.event_id
                },
            })
            .collect(),
    };
    assert_eq!(
        closing.events[1].event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(
            first_closure.clone()
        ))
    );
    for recorded in &closing.events {
        assert_eq!(recorded.header.stream_id, official);
        assert_eq!(recorded.header.causation_id, fixture_uuid(0x58034));
        assert_eq!(recorded.header.correlation_id, fixture_uuid(0x58034));
        assert_eq!(recorded.header.actor, human(member).actor);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    }
    let stored = p.reader.load_events(official).await.unwrap();
    assert_eq!(stored.len(), 5);
    assert_eq!(stored[3..], closing.events[..]);
    let snapshot = snapshot_of(&p).await;
    let (folded, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!(folded.version, 5);
    assert!(state.open().is_none());
    assert_eq!(
        state.reconsiderations[0].closure,
        Some(Closure::NoChangeNeeded {
            event_id: closing.events[1].header.event_id,
            closed: first_closure,
        })
    );
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 1,
            official_event_id,
            agreed_topic_version: 6,
        })
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::Current
    );

    // A new cause opens reconsideration 2 from the closed topic version.
    commands
        .revise(p.workbench.clone(), owner, 0x58035, 3)
        .await
        .expect("decision_reconsideration: third revision");
    let reopened = observed.last();
    assert_eq!(
        declarations(&reopened),
        [
            (TOPIC, 6),
            (MATERIAL, 3),
            (decision, 1),
            (official, 5),
            (crate::execution_stream_id(TOPIC), 0),
        ]
        .into()
    );
    assert_eq!(reopened.events.len(), 3);
    let reopening_id = reopened.events[0].header.event_id;
    assert_eq!(
        reopened.events[2].event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
            ReconsiderationOpened {
                reconsideration: 2,
                topic_id: TOPIC,
                decision_id: decision,
                official_version: 1,
                official_event_id,
                agreed_topic_version: 6,
                topic_version: 7,
                causes: vec![material_cause(reopening_id)],
            }
        ))
    );
    assert_eq!(reopened.events[2].header.causation_id, reopening_id);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 6);

    // Both agree again at topic version 7 and the owner officializes version
    // 2: one `DecisionOfficialized`, declared at the official stream version,
    // closes reconsideration 2 by fold.
    restate(&p, owner, member, 7).await;
    assert_eq!(
        commands
            .officialize(owner, 0x58036, 7)
            .await
            .expect("decision_reconsideration: officialize again")
            .official_version,
        2
    );
    let reofficialized = observed.last();
    assert_eq!(reofficialized.events.len(), 1);
    assert!(matches!(
        &reofficialized.events[0].event,
        DomainEvent::DecisionOfficialized(event)
            if event.official_version == 2 && event.topic_version == 7
    ));
    assert_eq!(declarations(&reofficialized)[&official], 6);
    let second_official_id = reofficialized.events[0].header.event_id;
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 7);
    let snapshot = snapshot_of(&p).await;
    let (folded, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!((folded.version, folded.records.len()), (7, 2));
    assert_eq!(state.reconsiderations.len(), 2);
    assert_eq!(
        state.reconsiderations[1].closure,
        Some(Closure::Reofficialized {
            official_version: 2,
            event_id: second_official_id,
        })
    );
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 2,
            official_event_id: second_official_id,
            agreed_topic_version: 7,
        })
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::Current
    );
    let service = OfficialContentService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let (content, _) = service.official_content(owner, TOPIC).await.unwrap();
    assert_eq!(content.agreement, OfficialAgreementState::Current);
    assert_eq!(
        content
            .records
            .iter()
            .map(|record| (record.official_version, record.closed_reconsideration))
            .collect::<Vec<_>>(),
        [(2, Some(2)), (1, None)]
    );
    assert_eq!(
        content
            .reconsiderations
            .iter()
            .map(|view| (view.number, view.status.clone()))
            .collect::<Vec<_>>(),
        [
            (
                2,
                ReconsiderationStatus::Reofficialized {
                    official_version: 2,
                    topic_version: 7,
                    at_micros: reofficialized.events[0].header.recorded_at,
                }
            ),
            (
                1,
                ReconsiderationStatus::NoChangeNeeded {
                    topic_version: 6,
                    at_micros: closing.events[1].header.recorded_at,
                }
            ),
        ]
    );
    assert_eq!(
        content
            .reconsiderations
            .iter()
            .map(|view| view
                .causes
                .iter()
                .map(|cause| (cause.topic_version, cause.opened))
                .collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [vec![(7, true)], vec![(5, true), (6, false)]]
    );
    assert_eq!(
        content.reconsiderations[1]
            .confirmations
            .iter()
            .map(|confirmation| (
                confirmation.member_id,
                confirmation.confirmation_id,
                confirmation.reason.as_str(),
                confirmation.counts
            ))
            .collect::<BTreeSet<_>>(),
        [
            (
                owner,
                owner_confirmation.header.event_id,
                "The log is mirrored elsewhere",
                true
            ),
            (
                member,
                member_confirmation.header.event_id,
                "Nothing in the decision moved",
                true
            ),
        ]
        .into()
    );

    // The owner's first command replays its receipt without a commit; the
    // same command id with another topic version conflicts.
    let batches = observed.count();
    let ledger = replay(&p, "decision_reconsideration: replay").await;
    assert_eq!(
        commands
            .confirm(p.workbench.as_ref(), owner, 0x58033, 6, owner_reason)
            .await,
        Ok(first.clone()),
        "decision_reconsideration: the same command replays its receipt"
    );
    assert_eq!(
        commands
            .confirm(p.workbench.as_ref(), owner, 0x58033, 7, owner_reason)
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "decision_reconsideration: replay").await.events,
        ledger.events
    );
    ledger.validate_gap_free().unwrap();

    // A cause judged on a snapshot without an official record, then an
    // officialization commits: the cause's official stream declaration (0)
    // conflicts and nothing is written; judged again it opens.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x58200, 0x58200);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: clock.as_ref(),
    };
    let pinned: Arc<dyn WorkbenchReadPort> = Arc::new(PinnedWorkbench(snapshot_of(&p).await));
    commands
        .officialize(member, 0x58040, 4)
        .await
        .expect("decision_reconsideration: competing officialization");
    let before = replay(&p, "decision_reconsideration: reaction conflict").await;
    assert_eq!(
        commands.revise(pinned, owner, 0x58041, 1).await,
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(declarations(&failed)[&official], 0);
    assert!(!failed.events.iter().any(is_reconsideration));
    assert_eq!(
        replay(&p, "decision_reconsideration: reaction conflict")
            .await
            .events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());
    commands
        .revise(p.workbench.clone(), owner, 0x58041, 1)
        .await
        .expect("decision_reconsideration: cause judged again");
    let retried = observed.last();
    assert_eq!(declarations(&retried)[&official], 1);
    assert!(matches!(
        &retried.events[2].event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(event))
            if event.reconsideration == 1 && event.agreed_topic_version == 4 && event.topic_version == 5
    ));
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);

    // A confirmation judged before another one commits conflicts on the
    // official stream; judged again it closes.
    let pinned = PinnedWorkbench(snapshot_of(&p).await);
    commands
        .confirm(
            p.workbench.as_ref(),
            member,
            0x58042,
            5,
            "No change for the member",
        )
        .await
        .expect("decision_reconsideration: competing confirmation");
    let before = replay(&p, "decision_reconsideration: confirmation conflict").await;
    assert_eq!(
        commands
            .confirm(&pinned, owner, 0x58043, 5, "No change for the owner")
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(declarations(&observed.last())[&official], 2);
    assert_eq!(
        replay(&p, "decision_reconsideration: confirmation conflict")
            .await
            .events,
        before.events
    );
    let closed = commands
        .confirm(
            p.workbench.as_ref(),
            owner,
            0x58043,
            5,
            "No change for the owner",
        )
        .await
        .expect("decision_reconsideration: confirmation judged again");
    assert_eq!((closed.reconsideration, closed.closed), (1, true));
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 5);

    // Every fault rolls back the whole cause batch (three streams) and the
    // whole confirmation batch, content and receipt included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x58300, 0x58300);
        let live = ObservedCommit::new(p.commit.clone(), false);
        Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: clock.as_ref(),
        }
        .officialize(member, 0x58044, 4)
        .await
        .expect("decision_reconsideration: fault fixture");
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let capturing = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: clock.as_ref(),
        };
        assert_eq!(
            capturing
                .revise(p.workbench.clone(), owner, 0x58045, 1)
                .await,
            Err(WorkbenchError::Unavailable)
        );
        let cause = capture.last();
        assert_eq!(cause.events.len(), 3);
        assert!(is_reconsideration(&cause.events[2]));
        rolled_back(h, &p, &cause, stage).await;
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);
        assert_eq!(
            capturing
                .confirm(p.workbench.as_ref(), owner, 0x58046, 5, "No change")
                .await,
            Err(WorkbenchError::Unavailable)
        );
        let confirmation = capture.last();
        assert_eq!(confirmation.events.len(), 1);
        rolled_back(h, &p, &confirmation, stage).await;
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 3);
        replay(&p, "decision_reconsideration: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "decision_reconsideration: opened_same_batch attributed already_open joint_closure reopened reofficialized replay reaction_conflict confirmation_conflict rollback\n",
    );
}

/// Story 5.9: the cause that opens reconsideration 1 of official version 1
/// also requests, in the same batch on the execution stream it declares, a
/// judgment on every incomplete execution linked to version 1: the
/// irreversible and unclassified executions are halted and refuse progress,
/// the reversible one continues with a judgment needed, and the completed one
/// is untouched. Only both judges' Resume in the round after the request lets
/// progress be recorded again. The cause replays its receipt, loses to an
/// execution write committed after its snapshot, and every commit fault rolls
/// back the source, the opening and the requests together on every backend.
async fn execution_freeze(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::execution::{
        record_execution_progress, register_execution, state_execution_judgment, ExecutionPorts,
        ExecutionReceipt, ExecutionService, RecordExecutionProgressRequest,
        RegisterExecutionRequest, StateExecutionJudgmentRequest,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        DecisionOfficialized, ExecutionEvent, ExecutionJudgment, ExecutionJudgmentRequested,
        JudgmentRequestEffect, OfficialAgreement, ReconsiderationEvent, Reversibility,
    };
    use ideapot_domain::execution::ExecutionError;
    use ideapot_wire::{
        ExecutionJudgmentWire, ExecutionStateWire, ExecutionsWire, JudgmentRequestEffectWire,
        WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x59000);
    const MATERIAL: Uuid = Uuid::from_u128(0x59001);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x59010);
    const MEMBER_AGREE: Uuid = Uuid::from_u128(0x59011);
    const OWNER_HANDLE: &str = "freeze_owner";
    const MEMBER_HANDLE: &str = "freeze_member";

    fn human(id: Uuid) -> crate::Principal {
        crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id.to_string(),
            },
        }
    }
    fn reference(counter: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(0x59020 + counter),
            version: 1,
        }
    }
    fn declarations(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
        candidate
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect()
    }
    fn statement(statement_id: Uuid, who: Uuid) -> DomainEvent {
        DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
            schema_version: 1,
            statement_id,
            decision_id: decision_stream_id(TOPIC),
            topic_id: TOPIC,
            member: who,
            wording_version: 1,
            topic_version: 4,
            position: crate::DecisionPosition::Agree,
            reason: reference(6),
            audience: crate::StatementAudience::Holder,
        })
    }
    /// Synthetic handles make the assignee fixture independent of whether the
    /// backend requires account rows; `pinned` hands a command the snapshot
    /// taken before a competing commit. No production port is added.
    struct NamedWorkbench {
        inner: Arc<dyn WorkbenchReadPort>,
        pinned: Option<WorkbenchSnapshot>,
        owner: Uuid,
        member: Uuid,
    }
    #[async_trait]
    impl WorkbenchReadPort for NamedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            let snapshot = match &self.pinned {
                Some(snapshot) => {
                    (snapshot.access.facts.topic_id == topic_id).then(|| snapshot.clone())
                }
                None => self.inner.workbench_snapshot(topic_id).await?,
            };
            Ok(snapshot.map(|mut snapshot| {
                snapshot.handles.insert(self.owner, OWNER_HANDLE.into());
                snapshot.handles.insert(self.member, MEMBER_HANDLE.into());
                snapshot
            }))
        }
    }
    /// Records every candidate batch. With `capture` it commits nothing and
    /// reports the backend unavailable, so a fault can then be injected on
    /// exactly the batch the real command assembled.
    struct ObservedCommit {
        inner: Arc<dyn CommitPort>,
        capture: bool,
        batches: std::sync::Mutex<Vec<CommitBatch>>,
    }
    #[async_trait]
    impl CommitPort for ObservedCommit {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.inner.acquire_command_guard(key).await
        }
        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.inner.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
            self.batches.lock().unwrap().push(candidate.clone());
            if self.capture {
                return Err(PortError::Unavailable("captured".into()));
            }
            self.inner.commit(candidate).await
        }
    }
    impl ObservedCommit {
        fn new(inner: Arc<dyn CommitPort>, capture: bool) -> Self {
            Self {
                inner,
                capture,
                batches: std::sync::Mutex::new(Vec::new()),
            }
        }
        fn last(&self) -> CommitBatch {
            self.batches.lock().unwrap().last().unwrap().clone()
        }
        fn count(&self) -> usize {
            self.batches.lock().unwrap().len()
        }
    }
    /// The real cause and execution commands and the execution read.
    struct Commands<'a> {
        p: &'a PersistencePorts,
        commit: &'a ObservedCommit,
        ids: &'a FakeId,
        clock: &'a Arc<FakeClock>,
        owner: Uuid,
        member: Uuid,
    }
    impl Commands<'_> {
        fn named(&self, pinned: Option<WorkbenchSnapshot>) -> NamedWorkbench {
            NamedWorkbench {
                inner: self.p.workbench.clone(),
                pinned,
                owner: self.owner,
                member: self.member,
            }
        }
        /// The owner revises the Topic members material from `version`.
        async fn revise(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            command: u128,
            version: u64,
        ) -> Result<WorkbenchResultWire, WorkbenchError> {
            crate::handle_workbench(
                crate::WorkbenchCommandPorts {
                    commit: self.commit,
                    reads: Arc::new(self.named(pinned)),
                    access: self.p.access.clone(),
                    blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: self.p.content.as_ref(),
                    extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.owner),
                WorkbenchCommandWire {
                    command_id: fixture_uuid(command),
                    topic_id: TOPIC,
                    action: WorkbenchActionWire::ReviseMaterial {
                        material_id: MATERIAL,
                        version,
                        filename: "pilot-log.md".into(),
                        body: format!("Notes v{}", version + 1),
                        reason: format!("Corrected v{version}"),
                        attachment: None,
                        interpretation: None,
                        position: None,
                    },
                },
            )
            .await
        }
        /// The member registers an execution under official version 1.
        async fn register(
            &self,
            command: u128,
            reversibility: Reversibility,
            assignee: &str,
        ) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            register_execution(
                &ExecutionPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                RegisterExecutionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    official_version: 1,
                    name: format!("Pilot step {command:x}"),
                    description: "A bounded team pilot".into(),
                    assignee: assignee.into(),
                    reversibility,
                },
            )
            .await
        }
        async fn progress(
            &self,
            command: u128,
            number: u64,
            version: u64,
            completes: bool,
        ) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            record_execution_progress(
                &ExecutionPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                RecordExecutionProgressRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    number,
                    version,
                    note: "Another team onboarded".into(),
                    completes,
                },
            )
            .await
        }
        async fn resume(
            &self,
            who: Uuid,
            command: u128,
            number: u64,
            version: u64,
        ) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            state_execution_judgment(
                &ExecutionPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                StateExecutionJudgmentRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    number,
                    version,
                    judgment: ExecutionJudgment::Resume,
                    reason: "The revised log leaves the step as it is".into(),
                    conditions: Some("Only the two pilot teams".into()),
                    review_condition: "When the reconsideration closes".into(),
                },
            )
            .await
        }
        async fn read(&self, viewer: Uuid) -> ExecutionsWire {
            ExecutionService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
            .read_reflected(viewer, TOPIC)
            .await
            .expect("execution_freeze: read")
            .0
        }
    }
    /// Raw fixture at topic version 4 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates both, registers
    /// the Topic members material M and proposes wording v1; both agree and
    /// the member's officialization records official version 1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x59050,
            &[
                (TOPIC, 0, 4),
                (MATERIAL, 0, 1),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (MEMBER_AGREE, 0, 1),
                (official_stream_id(TOPIC), 0, 1),
            ],
        );
        seed.content_writes = [
            "Execution freeze pilot",
            "Decide the pilot",
            "Owns the pilot",
            "Pilot log",
            "Day one notes",
            "Adopt a written-decision pilot",
            "Agreed on the pilot",
        ]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(counter as u128),
            body: body.into(),
        })
        .collect();
        let mut agreements = [(owner, OWNER_AGREE), (member, MEMBER_AGREE)];
        agreements.sort();
        officialization_events(
            &mut seed,
            vec![
                DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                    topic_id: TOPIC,
                    owner_id: owner,
                    title: reference(0),
                    purpose: reference(1),
                })),
                DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: member,
                }),
                DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: owner,
                    reason: reference(2),
                }),
                DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: member,
                    reason: reference(2),
                }),
                DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                    schema_version: 1,
                    material_id: MATERIAL,
                    topic_id: TOPIC,
                    title: reference(3),
                    body: reference(4),
                    original_location: None,
                    source_revision: None,
                    authored_at_micros: None,
                    audience: crate::MaterialAudience::TopicMembers,
                    registered_by: owner,
                    attachment: None,
                    offline: None,
                }),
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 4,
                    wording: reference(5),
                    conditions: None,
                    uncertainty: None,
                    proposed_by: owner,
                    premises: None,
                }),
                statement(OWNER_AGREE, owner),
                statement(MEMBER_AGREE, member),
                DomainEvent::DecisionOfficialized(DecisionOfficialized {
                    schema_version: 1,
                    official_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    wording_version: 1,
                    topic_version: 4,
                    wording: reference(5),
                    conditions: None,
                    uncertainty: None,
                    agreements: agreements
                        .iter()
                        .map(|(who, statement_id)| OfficialAgreement {
                            member: *who,
                            statement_id: *statement_id,
                        })
                        .collect(),
                    officialized_by: member,
                }),
            ],
        );
        p.commit.commit(seed).await.expect("execution_freeze: seed");
    }
    /// A fault at `stage` leaves nothing of `candidate`: every declared stream
    /// stays at its declared version, with no content or receipt; the same
    /// batch then commits once and its retry returns the same receipt.
    async fn rolled_back(
        h: &impl PersistenceHarness,
        p: &PersistencePorts,
        candidate: &CommitBatch,
        stage: CommitStage,
    ) {
        let before = replay(p, "execution_freeze: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "execution_freeze fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "execution_freeze: rollback").await.events,
            before.events,
            "execution_freeze fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "execution_freeze fault_{stage:?}: no source, opening or request"
            );
        }
        for write in &candidate.content_writes {
            assert!(p.content.get(&write.reference).await.unwrap().is_none());
        }
        assert!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "execution_freeze fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("execution_freeze: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("execution_freeze: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let executions = crate::execution_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(59));
    let material_cause = |event_id: Uuid| crate::ChangeCause {
        kind: crate::ChangeCauseKind::MaterialRevised,
        target: crate::ChangeTarget::Material { id: MATERIAL },
        event_id,
    };
    let halted = || -> Result<ExecutionReceipt, WorkbenchError> {
        Err(WorkbenchError::Invalid(ExecutionError::Halted.to_string()))
    };

    // Official version 1 at topic version 4 with four linked executions:
    // irreversible, unclassified, reversible and an irreversible one that is
    // complete.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x59100, 0x59100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    for (number, (command, reversibility, assignee)) in (1u64..).zip([
        (0x59032, Reversibility::Irreversible, MEMBER_HANDLE),
        (0x59033, Reversibility::Unclassified, OWNER_HANDLE),
        (0x59034, Reversibility::Reversible, MEMBER_HANDLE),
        (0x59035, Reversibility::Irreversible, OWNER_HANDLE),
    ]) {
        let registered = commands
            .register(command, reversibility, assignee)
            .await
            .expect("execution_freeze: register");
        assert_eq!(
            (registered.number, registered.version, registered.held),
            (number, 1, None)
        );
    }
    for (command, version, completes) in [(0x59036, 1, false), (0x59037, 2, true)] {
        assert_eq!(
            commands
                .progress(command, 4, version, completes)
                .await
                .expect("execution_freeze: fourth execution")
                .version,
            version + 1
        );
    }
    let linked = p.reader.load_events(executions).await.unwrap();
    assert_eq!(linked.len(), 6);
    let registered: Vec<Uuid> = linked
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(event)) => {
                Some(event.execution_id)
            }
            _ => None,
        })
        .collect();
    assert_eq!(registered.len(), 4);

    // The owner revises M: the revision, the topic advance, the opening and
    // the requests for executions 1-3 (number order) commit together; the
    // batch declares the execution stream beside the official stream.
    let opened = commands
        .revise(None, 0x59031, 1)
        .await
        .expect("execution_freeze: revision");
    let cause = observed.last();
    assert!(cause.topic_guard.is_none());
    assert_eq!(
        declarations(&cause),
        [
            (TOPIC, 4),
            (MATERIAL, 1),
            (decision, 1),
            (official, 1),
            (executions, 6)
        ]
        .into()
    );
    assert_eq!(cause.events.len(), 6);
    let revision_id = cause.events[0].header.event_id;
    assert!(matches!(
        &cause.events[0].event,
        DomainEvent::MaterialRevised(event) if event.material_id == MATERIAL && event.version == 2
    ));
    assert!(matches!(
        &cause.events[1].event,
        DomainEvent::TopicContextAdvanced(event) if event.cause == Some(material_cause(revision_id))
    ));
    let opening = &cause.events[2];
    assert!(matches!(
        &opening.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(event))
            if event.reconsideration == 1
                && event.official_version == 1
                && event.agreed_topic_version == 4
                && event.topic_version == 5
                && event.causes == vec![material_cause(revision_id)]
    ));
    assert_eq!(opening.header.stream_id, official);
    for (recorded, (execution_id, effect)) in cause.events[3..].iter().zip([
        (registered[0], JudgmentRequestEffect::Halted),
        (registered[1], JudgmentRequestEffect::Halted),
        (registered[2], JudgmentRequestEffect::JudgmentNeeded),
    ]) {
        assert_eq!(
            recorded.event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id,
                    topic_id: TOPIC,
                    topic_version: 5,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect,
                }
            ))
        );
        assert_eq!(recorded.header.stream_id, executions);
        assert_eq!(recorded.header.causation_id, revision_id);
        assert_eq!(recorded.header.correlation_id, fixture_uuid(0x59031));
        assert_eq!(recorded.header.actor, human(owner).actor);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    }
    assert!(matches!(
        p.reader
            .load_events(official)
            .await
            .unwrap()
            .iter()
            .map(|recorded| &recorded.event)
            .collect::<Vec<_>>()
            .as_slice(),
        [
            DomainEvent::DecisionOfficialized(_),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_))
        ]
    ));
    let stored = p.reader.load_events(executions).await.unwrap();
    assert_eq!(stored.len(), 9);
    assert_eq!(stored[..6], linked[..]);
    assert_eq!(
        stored[6..],
        cause.events[3..],
        "execution_freeze: stored requests round-trip"
    );
    let global = replay(&p, "execution_freeze: batch order").await;
    assert_eq!(
        global.events[global.events.len() - 6..]
            .iter()
            .map(|event| &event.recorded)
            .collect::<Vec<_>>(),
        cause.events.iter().collect::<Vec<_>>(),
        "execution_freeze: one batch in its own order"
    );
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 5);
    assert_eq!(snapshot.events.last(), cause.events.last());

    // Every current member reads the halts and the judgment needed alike.
    let read = commands.read(owner).await;
    assert_eq!(commands.read(member).await, read);
    let request = |number: u64, effect| {
        Some((
            effect,
            1,
            1,
            5,
            true,
            stored[5 + usize::try_from(number).unwrap()]
                .header
                .recorded_at,
        ))
    };
    assert_eq!(
        read.executions
            .iter()
            .map(|execution| (
                execution.number,
                execution.state,
                execution.round,
                execution.completed,
                execution.judgment_request.map(|open| (
                    open.effect,
                    open.reconsideration,
                    open.official_version,
                    open.topic_version,
                    open.reconsideration_open,
                    open.requested_at_micros
                ))
            ))
            .collect::<Vec<_>>(),
        [
            (
                1,
                ExecutionStateWire::Halted,
                2,
                false,
                request(1, JudgmentRequestEffectWire::Halted)
            ),
            (
                2,
                ExecutionStateWire::Halted,
                2,
                false,
                request(2, JudgmentRequestEffectWire::Halted)
            ),
            (
                3,
                ExecutionStateWire::NotJudged,
                2,
                false,
                request(3, JudgmentRequestEffectWire::JudgmentNeeded)
            ),
            (4, ExecutionStateWire::NotJudged, 1, true, None),
        ]
    );
    assert_eq!(
        read.executions[0].allowed_judgments,
        [ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume]
    );

    // Halted executions refuse progress and completion without a write.
    let before = replay(&p, "execution_freeze: halted").await;
    for (command, number, completes) in
        [(0x59040, 1, false), (0x59041, 1, true), (0x59042, 2, false)]
    {
        assert_eq!(
            commands.progress(command, number, 2, completes).await,
            halted(),
            "execution_freeze: halted execution {number}"
        );
    }
    assert_eq!(
        replay(&p, "execution_freeze: halted").await.events,
        before.events
    );

    // The reversible execution continues.
    let continued = commands
        .progress(0x59043, 3, 2, false)
        .await
        .expect("execution_freeze: reversible progress");
    assert_eq!(
        (continued.number, continued.version, continued.held),
        (3, 3, None)
    );

    // The completed execution has no request and stays complete.
    assert!(!p
        .reader
        .load_events(executions)
        .await
        .unwrap()
        .iter()
        .any(|recorded| matches!(
            &recorded.event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
                if event.execution_id == registered[3]
        )));
    assert_eq!(
        commands.progress(0x59044, 4, 3, false).await,
        Err(WorkbenchError::Invalid(
            ExecutionError::Completed.to_string()
        ))
    );

    // The owner's Resume alone leaves execution 1 halted; the member's Resume
    // in the same round holds in its own batch and progress is recorded.
    let first = commands
        .resume(owner, 0x59045, 1, 2)
        .await
        .expect("execution_freeze: owner resumes");
    assert_eq!((first.version, first.held), (3, None));
    assert_eq!(commands.progress(0x59046, 1, 3, false).await, halted());
    let held = commands
        .resume(member, 0x59047, 1, 3)
        .await
        .expect("execution_freeze: member resumes");
    assert_eq!(
        (held.version, held.held),
        (5, Some(ExecutionJudgment::Resume))
    );
    let joint = observed.last();
    assert!(joint.topic_guard.is_none());
    assert_eq!(declarations(&joint), [(TOPIC, 5), (executions, 11)].into());
    assert_eq!(joint.events.len(), 2);
    assert!(matches!(
        &joint.events[1].event,
        DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentHeld(event))
            if event.round == 2
                && event.judgment == ExecutionJudgment::Resume
                && event.statements.len() == 2
    ));
    let resumed = commands
        .progress(0x59048, 1, 5, false)
        .await
        .expect("execution_freeze: progress after the joint Resume");
    assert_eq!(resumed.version, 6);
    let read = commands.read(member).await;
    assert_eq!(read.executions[0].state, ExecutionStateWire::Resumed);
    assert_eq!(read.executions[0].judgment_request, None);
    assert_eq!(read.executions[1].state, ExecutionStateWire::Halted);

    // The cause's command replays its receipt without a commit.
    let batches = observed.count();
    let ledger = replay(&p, "execution_freeze: replay").await;
    assert_eq!(
        commands.revise(None, 0x59031, 1).await,
        Ok(opened),
        "execution_freeze: the same cause replays its receipt"
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "execution_freeze: replay").await.events,
        ledger.events
    );
    ledger.validate_gap_free().unwrap();

    // A cause judged on a snapshot, then progress on the reversible execution
    // commits: the cause's execution stream declaration conflicts and nothing
    // is written; judged again it opens with the request.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x59200, 0x59200);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    commands
        .register(0x59050, Reversibility::Reversible, MEMBER_HANDLE)
        .await
        .expect("execution_freeze: race registration");
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    commands
        .progress(0x59051, 1, 1, false)
        .await
        .expect("execution_freeze: competing progress");
    let before = replay(&p, "execution_freeze: race").await;
    assert_eq!(
        commands.revise(Some(pinned), 0x59052, 1).await,
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(declarations(&failed)[&executions], 1);
    assert_eq!(failed.events.len(), 4);
    assert!(matches!(
        &failed.events[3].event,
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
            if event.effect == JudgmentRequestEffect::JudgmentNeeded && event.round == 1
    ));
    assert_eq!(
        replay(&p, "execution_freeze: race").await.events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());
    commands
        .revise(None, 0x59052, 1)
        .await
        .expect("execution_freeze: cause judged again");
    let retried = observed.last();
    assert_eq!(declarations(&retried)[&executions], 2);
    assert_eq!(retried.events.len(), 4);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);
    assert_eq!(p.reader.load_events(executions).await.unwrap().len(), 3);

    // Every fault rolls back the whole cause batch: source, opening and
    // request, content and receipt included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x59300, 0x59300);
        let live = ObservedCommit::new(p.commit.clone(), false);
        Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        }
        .register(0x59060, Reversibility::Irreversible, MEMBER_HANDLE)
        .await
        .expect("execution_freeze: fault fixture");
        let capture = ObservedCommit::new(p.commit.clone(), true);
        assert_eq!(
            Commands {
                p: &p,
                commit: &capture,
                ids: &ids,
                clock: &clock,
                owner,
                member,
            }
            .revise(None, 0x59061, 1)
            .await,
            Err(WorkbenchError::Unavailable)
        );
        let cause = capture.last();
        assert_eq!(cause.events.len(), 4);
        assert!(matches!(
            &cause.events[3].event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
                if event.effect == JudgmentRequestEffect::Halted
        ));
        rolled_back(h, &p, &cause, stage).await;
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);
        assert_eq!(p.reader.load_events(executions).await.unwrap().len(), 2);
        replay(&p, "execution_freeze: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "execution_freeze: opened_with_requests halted_refused reversible_continues completed_untouched resumed replay race_conflict rollback\n",
    );
}

/// Story 5.10: participation objections live on the topic's own objection
/// stream, attributed to the topic, and never advance the topic. A
/// non-related member raises (its own Accept); the owner and the objector
/// rejecting it resolves it in the last judgment's batch with the scope
/// unchanged; a new objection accepted by every required party relates the
/// objector, advances the topic with the participation cause and, in that
/// one batch, opens reconsideration of official version 1 and halts its
/// irreversible execution. Replays, a mismatched retry, a relation committed
/// after the judged snapshot and every commit fault behave the same on every
/// backend.
async fn participation_scope_objection(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::execution::{
        register_execution, ExecutionPorts, ExecutionReceipt, RegisterExecutionRequest,
    };
    use crate::services::impact::ImpactReviewService;
    use crate::services::official::OfficialContentService;
    use crate::services::reconsideration::{
        fold_reconsiderations, official_agreement_state, OfficialAgreementState,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        fold_scope_objections, judge_scope_objection, raise_scope_objection,
        scope_objection_stream_id, DecisionOfficialized, ExecutionEvent,
        ExecutionJudgmentRequested, JudgeScopeObjectionRequest, JudgmentRequestEffect,
        OfficialAgreement, RaiseScopeObjectionRequest, ReconsiderationEvent, ReconsiderationOpened,
        Reversibility, ScopeJudgment, ScopeJudgmentRef, ScopeObjectionError, ScopeObjectionEvent,
        ScopeObjectionJudged, ScopeObjectionPorts, ScopeObjectionRaised, ScopeObjectionReceipt,
        ScopeObjectionResolved, ScopeOutcome,
    };
    use ideapot_domain::topic::scope_objection::{
        objection_status, required_parties, ObjectionStatus,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ImpactCauseKindWire, ImpactReconsiderationWire, RelatedMemberWire, ScopeJudgmentWire,
        ScopeObjectionStatusWire, ScopeOutcomeWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x5A000);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x5A010);
    const OWNER_HANDLE: &str = "scope_owner";
    const MEMBER_HANDLE: &str = "scope_member";
    const IMPACT: &str = "My team runs the pilot rollout";
    const REASON: &str = "I operate the rollout scripts";
    const SECOND_IMPACT: &str = "The rollout now reaches my team";
    const SECOND_REASON: &str = "I operate the rollout scripts again";
    const OWNER_REJECT: &str = "The pilot does not reach your team";
    const MEMBER_REJECT: &str = "I can follow the decision without joining";
    const OWNER_ACCEPT: &str = "The rollout now depends on your scripts";

    fn human(id: Uuid) -> crate::Principal {
        crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id.to_string(),
            },
        }
    }
    fn reference(counter: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(0x5A020 + counter),
            version: 1,
        }
    }
    fn declarations(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
        candidate
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect()
    }
    fn written(candidate: &CommitBatch, body: &str) -> ContentRef {
        let write = candidate
            .content_writes
            .iter()
            .find(|write| write.body == body)
            .expect("participation_scope_objection: trimmed body written");
        assert_eq!(write.reference.version, 1);
        write.reference.clone()
    }
    fn objection_event(recorded: &RecordedDomainEvent) -> &ScopeObjectionEvent {
        match &recorded.event {
            DomainEvent::ScopeObjection(event) => event,
            other => panic!("participation_scope_objection: not an objection event: {other:?}"),
        }
    }
    /// Every event of one command: the stream it lands on, its causation
    /// (the command key, else the fact it reacts to) and the AD-7 envelope.
    fn assert_headers(
        candidate: &CommitBatch,
        who: Uuid,
        command: u128,
        placement: &[(Uuid, Uuid)],
    ) {
        assert_eq!(candidate.events.len(), placement.len());
        for (recorded, (stream, causation)) in candidate.events.iter().zip(placement) {
            assert_eq!(recorded.header.stream_id, *stream);
            assert_eq!(recorded.header.causation_id, *causation);
            assert_eq!(recorded.header.correlation_id, fixture_uuid(command));
            assert_eq!(recorded.header.actor, human(who).actor);
            assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
            assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
        }
    }
    fn lp(hasher: &mut Sha256, text: &str) {
        hasher.update((text.len() as u64).to_be_bytes());
        hasher.update(text.as_bytes());
    }
    fn raise_digest(impact: &str, reason: &str) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"scope-objection-raise-v1");
        hasher.update(TOPIC.as_bytes());
        lp(&mut hasher, impact);
        lp(&mut hasher, reason);
        hasher.finalize().into()
    }
    fn judge_digest(
        objection: u64,
        version: u64,
        judgment: ScopeJudgment,
        reason: &str,
    ) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"scope-objection-judgment-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(objection.to_be_bytes());
        hasher.update(version.to_be_bytes());
        hasher.update([match judgment {
            ScopeJudgment::Accept => 0u8,
            ScopeJudgment::Reject => 1u8,
        }]);
        lp(&mut hasher, reason);
        hasher.finalize().into()
    }
    fn outcome_of(receipt: &ScopeObjectionReceipt) -> (u64, u64, Option<ScopeOutcome>) {
        (receipt.objection, receipt.version, receipt.outcome)
    }
    /// Synthetic handles keep names independent of the backend's account
    /// rows; `pinned` hands a command the snapshot taken before a competing
    /// commit. No production port is added.
    struct NamedWorkbench {
        inner: Arc<dyn WorkbenchReadPort>,
        pinned: Option<WorkbenchSnapshot>,
        owner: Uuid,
        member: Uuid,
    }
    #[async_trait]
    impl WorkbenchReadPort for NamedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            let snapshot = match &self.pinned {
                Some(snapshot) => {
                    (snapshot.access.facts.topic_id == topic_id).then(|| snapshot.clone())
                }
                None => self.inner.workbench_snapshot(topic_id).await?,
            };
            Ok(snapshot.map(|mut snapshot| {
                snapshot.handles.insert(self.owner, OWNER_HANDLE.into());
                snapshot.handles.insert(self.member, MEMBER_HANDLE.into());
                snapshot
            }))
        }
    }
    /// Records every candidate batch. With `capture` it commits nothing and
    /// reports the backend unavailable, so a fault can then be injected on
    /// exactly the batch the real command assembled.
    struct ObservedCommit {
        inner: Arc<dyn CommitPort>,
        capture: bool,
        batches: std::sync::Mutex<Vec<CommitBatch>>,
    }
    #[async_trait]
    impl CommitPort for ObservedCommit {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.inner.acquire_command_guard(key).await
        }
        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.inner.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
            self.batches.lock().unwrap().push(candidate.clone());
            if self.capture {
                return Err(PortError::Unavailable("captured".into()));
            }
            self.inner.commit(candidate).await
        }
    }
    impl ObservedCommit {
        fn new(inner: Arc<dyn CommitPort>, capture: bool) -> Self {
            Self {
                inner,
                capture,
                batches: std::sync::Mutex::new(Vec::new()),
            }
        }
        fn last(&self) -> CommitBatch {
            self.batches.lock().unwrap().last().unwrap().clone()
        }
        fn count(&self) -> usize {
            self.batches.lock().unwrap().len()
        }
    }
    /// The real objection and execution commands and the S-09 and official
    /// reads, all over the named workbench.
    struct Commands<'a> {
        p: &'a PersistencePorts,
        commit: &'a ObservedCommit,
        ids: &'a FakeId,
        clock: &'a Arc<FakeClock>,
        owner: Uuid,
        member: Uuid,
    }
    impl Commands<'_> {
        fn named(&self, pinned: Option<WorkbenchSnapshot>) -> NamedWorkbench {
            NamedWorkbench {
                inner: self.p.workbench.clone(),
                pinned,
                owner: self.owner,
                member: self.member,
            }
        }
        async fn raise(
            &self,
            command: u128,
            impact: &str,
            reason: &str,
        ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
            let reads = self.named(None);
            raise_scope_objection(
                &ScopeObjectionPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                RaiseScopeObjectionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    impact: impact.into(),
                    reason: reason.into(),
                },
            )
            .await
        }
        async fn judge(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            (objection, version): (u64, u64),
            judgment: ScopeJudgment,
            reason: &str,
        ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            judge_scope_objection(
                &ScopeObjectionPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                JudgeScopeObjectionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    objection,
                    version,
                    judgment,
                    reason: reason.into(),
                },
            )
            .await
        }
        /// The owner registers an irreversible execution under official v1.
        async fn register(&self, command: u128) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            register_execution(
                &ExecutionPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.owner),
                RegisterExecutionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    official_version: 1,
                    name: "Roll out the pilot".into(),
                    description: "Switch every team to written decisions".into(),
                    assignee: OWNER_HANDLE.into(),
                    reversibility: Reversibility::Irreversible,
                },
            )
            .await
        }
        fn impact(&self) -> ImpactReviewService {
            ImpactReviewService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
        fn official(&self) -> OfficialContentService {
            OfficialContentService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
    }
    /// Raw fixture at topic version 3 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates only itself,
    /// proposes wording v1, agrees, and officializes version 1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x5A050,
            &[
                (TOPIC, 0, 3),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (official_stream_id(TOPIC), 0, 1),
            ],
        );
        seed.content_writes = [
            "Participation scope pilot",
            "Decide the pilot",
            "Owns the pilot",
            "Adopt a written-decision pilot",
            "Agreed on the pilot",
        ]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(counter as u128),
            body: body.into(),
        })
        .collect();
        officialization_events(
            &mut seed,
            vec![
                DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                    topic_id: TOPIC,
                    owner_id: owner,
                    title: reference(0),
                    purpose: reference(1),
                })),
                DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: member,
                }),
                DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: owner,
                    reason: reference(2),
                }),
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 3,
                    wording: reference(3),
                    conditions: None,
                    uncertainty: None,
                    proposed_by: owner,
                    premises: None,
                }),
                DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
                    schema_version: 1,
                    statement_id: OWNER_AGREE,
                    decision_id: decision,
                    topic_id: TOPIC,
                    member: owner,
                    wording_version: 1,
                    topic_version: 3,
                    position: crate::DecisionPosition::Agree,
                    reason: reference(4),
                    audience: crate::StatementAudience::Holder,
                }),
                DomainEvent::DecisionOfficialized(DecisionOfficialized {
                    schema_version: 1,
                    official_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    wording_version: 1,
                    topic_version: 3,
                    wording: reference(3),
                    conditions: None,
                    uncertainty: None,
                    agreements: vec![OfficialAgreement {
                        member: owner,
                        statement_id: OWNER_AGREE,
                    }],
                    officialized_by: owner,
                }),
            ],
        );
        p.commit
            .commit(seed)
            .await
            .expect("participation_scope_objection: seed");
    }
    /// A fault at `stage` leaves nothing of `candidate`: every declared stream
    /// stays at its declared version, with no content or receipt; the same
    /// batch then commits once and its retry returns the same receipt.
    async fn rolled_back(
        h: &impl PersistenceHarness,
        p: &PersistencePorts,
        candidate: &CommitBatch,
        stage: CommitStage,
    ) {
        let before = replay(p, "participation_scope_objection: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "participation_scope_objection fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "participation_scope_objection: rollback")
                .await
                .events,
            before.events,
            "participation_scope_objection fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "participation_scope_objection fault_{stage:?}: no partial stream"
            );
        }
        for write in &candidate.content_writes {
            assert!(p.content.get(&write.reference).await.unwrap().is_none());
        }
        assert!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "participation_scope_objection fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("participation_scope_objection: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("participation_scope_objection: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let executions = crate::execution_stream_id(TOPIC);
    let objections = scope_objection_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(510));
    let mut parties = [owner, member];
    parties.sort();
    let invalid =
        |error: ScopeObjectionError| -> Result<(u64, u64, Option<ScopeOutcome>), WorkbenchError> {
            Err(WorkbenchError::Invalid(error.to_string()))
        };

    // Official version 1 at topic version 3 with one irreversible execution;
    // the owner is the only related member.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let official_event_id = p.reader.load_events(official).await.unwrap()[0]
        .header
        .event_id;
    let ids = FakeId::new(0x5A100, 0x5A100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    commands
        .register(0x5A030)
        .await
        .expect("participation_scope_objection: register");
    let linked = p.reader.load_events(executions).await.unwrap();
    assert_eq!(linked.len(), 1);
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered)) = &linked[0].event
    else {
        panic!("participation_scope_objection: registration");
    };
    let execution_id = registered.execution_id;
    let topic_events = p.reader.load_events(TOPIC).await.unwrap();
    assert_eq!(topic_events.len(), 3);

    // The member raises objection 1: the raise and its own Accept on the
    // objection stream only, with both trimmed bodies; the topic stays at 3.
    let first = commands
        .raise(0x5A031, &format!("  {IMPACT}  "), &format!("\n{REASON} "))
        .await
        .expect("participation_scope_objection: raise");
    assert_eq!(outcome_of(&first), (1, 2, None));
    assert!(!first.cursor.is_empty());
    let raised_batch = observed.last();
    assert!(raised_batch.topic_guard.is_none());
    assert_eq!(
        declarations(&raised_batch),
        [(TOPIC, 3), (objections, 0)].into()
    );
    assert_eq!(raised_batch.content_writes.len(), 2);
    let impact_ref = written(&raised_batch, IMPACT);
    let reason_ref = written(&raised_batch, REASON);
    assert_eq!(
        raised_batch.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "RaiseScopeObjection".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x5A031),
        }
    );
    assert_eq!(
        raised_batch.idempotency.request_digest,
        raise_digest(IMPACT, REASON)
    );
    let ScopeObjectionEvent::ScopeObjectionRaised(first_raised) =
        objection_event(&raised_batch.events[0]).clone()
    else {
        panic!("participation_scope_objection: raise first");
    };
    assert!(!first_raised.objection_id.is_nil());
    assert!(raised_batch
        .events
        .iter()
        .all(|recorded| recorded.header.event_id != first_raised.objection_id));
    assert_eq!(
        first_raised,
        ScopeObjectionRaised {
            objection: 1,
            objection_id: first_raised.objection_id,
            topic_id: TOPIC,
            topic_version: 3,
            objector: member,
            impact: impact_ref.clone(),
            reason: reason_ref.clone(),
        }
    );
    assert_eq!(
        raised_batch.events[1].event,
        DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(
            ScopeObjectionJudged {
                objection: 1,
                topic_id: TOPIC,
                topic_version: 3,
                party: member,
                judgment: ScopeJudgment::Accept,
                reason: reason_ref.clone(),
            }
        ))
    );
    assert_headers(
        &raised_batch,
        member,
        0x5A031,
        &[
            (objections, fixture_uuid(0x5A031)),
            (objections, raised_batch.events[0].header.event_id),
        ],
    );
    assert_eq!(
        p.reader.load_events(objections).await.unwrap(),
        raised_batch.events
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    for (reference, body) in [(&impact_ref, IMPACT), (&reason_ref, REASON)] {
        assert_eq!(
            p.content.get(reference).await.unwrap().as_deref(),
            Some(body)
        );
    }
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 3);
    assert_eq!(
        snapshot.events[snapshot.events.len() - 2..],
        raised_batch.events[..]
    );
    let state = fold_scope_objections(&snapshot).unwrap();
    assert_eq!((state.version, state.objections.len()), (2, 1));
    assert_eq!(
        (
            state.objections[0].raised_event_id,
            &state.objections[0].raised,
            state.objections[0].version
        ),
        (raised_batch.events[0].header.event_id, &first_raised, 2)
    );
    let required = required_parties(owner, member, &snapshot.access.facts);
    assert_eq!(required.parties, parties.into());
    assert_eq!(
        objection_status(&state.objections[0], &required, &snapshot.access.facts),
        ObjectionStatus::Reviewing
    );

    // The owner rejects: one judgment, unresolved; the member rejects too:
    // the judgment and the rejection in one batch, the topic unchanged.
    let owner_reject = commands
        .judge(
            None,
            owner,
            0x5A032,
            (1, 2),
            ScopeJudgment::Reject,
            OWNER_REJECT,
        )
        .await
        .expect("participation_scope_objection: owner rejects");
    assert_eq!(outcome_of(&owner_reject), (1, 3, None));
    let owner_rejected = observed.last();
    assert!(owner_rejected.topic_guard.is_none());
    assert_eq!(
        declarations(&owner_rejected),
        [(TOPIC, 3), (objections, 2)].into()
    );
    assert_eq!(
        owner_rejected.idempotency.key,
        IdempotencyKey {
            principal_id: owner,
            command_type: "JudgeScopeObjection".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x5A032),
        }
    );
    assert_eq!(
        owner_rejected.idempotency.request_digest,
        judge_digest(1, 2, ScopeJudgment::Reject, OWNER_REJECT)
    );
    assert_eq!(
        owner_rejected.events[0].event,
        DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(
            ScopeObjectionJudged {
                objection: 1,
                topic_id: TOPIC,
                topic_version: 3,
                party: owner,
                judgment: ScopeJudgment::Reject,
                reason: written(&owner_rejected, OWNER_REJECT),
            }
        ))
    );
    assert_headers(
        &owner_rejected,
        owner,
        0x5A032,
        &[(objections, fixture_uuid(0x5A032))],
    );
    let member_reject = commands
        .judge(
            None,
            member,
            0x5A033,
            (1, 3),
            ScopeJudgment::Reject,
            MEMBER_REJECT,
        )
        .await
        .expect("participation_scope_objection: member rejects");
    assert_eq!(
        outcome_of(&member_reject),
        (1, 5, Some(ScopeOutcome::Rejected))
    );
    let rejected = observed.last();
    assert!(rejected.topic_guard.is_none());
    assert_eq!(
        declarations(&rejected),
        [(TOPIC, 3), (objections, 3)].into()
    );
    assert_eq!(rejected.content_writes.len(), 1);
    let member_judged_id = rejected.events[0].header.event_id;
    assert_headers(
        &rejected,
        member,
        0x5A033,
        &[
            (objections, fixture_uuid(0x5A033)),
            (objections, member_judged_id),
        ],
    );
    let judgment_ids = |owner_id: Uuid, member_id: Uuid| -> Vec<ScopeJudgmentRef> {
        parties
            .iter()
            .map(|party| ScopeJudgmentRef {
                party: *party,
                judgment_id: if *party == owner { owner_id } else { member_id },
            })
            .collect()
    };
    assert_eq!(
        rejected.events[1].event,
        DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(
            ScopeObjectionResolved {
                objection: 1,
                topic_id: TOPIC,
                topic_version: 3,
                outcome: ScopeOutcome::Rejected,
                judgments: judgment_ids(owner_rejected.events[0].header.event_id, member_judged_id),
            }
        ))
    );
    assert_eq!(p.reader.load_events(objections).await.unwrap().len(), 5);
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);

    // A new objection gets the next number from the same stream.
    let again = commands
        .raise(0x5A034, SECOND_IMPACT, SECOND_REASON)
        .await
        .expect("participation_scope_objection: raise again");
    assert_eq!(outcome_of(&again), (2, 2, None));
    let reraised = observed.last();
    assert_eq!(
        declarations(&reraised),
        [(TOPIC, 3), (objections, 5)].into()
    );
    let second_reason = written(&reraised, SECOND_REASON);
    let ScopeObjectionEvent::ScopeObjectionRaised(second_raised) =
        objection_event(&reraised.events[0]).clone()
    else {
        panic!("participation_scope_objection: raise again first");
    };
    assert_eq!(
        (
            second_raised.objection,
            second_raised.topic_version,
            second_raised.objector,
            &second_raised.reason
        ),
        (2, 3, member, &second_reason)
    );
    assert_ne!(second_raised.objection_id, first_raised.objection_id);
    let member_accept_id = reraised.events[1].header.event_id;

    // The owner accepts: the judgment and the acceptance on the objection
    // stream, the new related member and the caused advance on the topic
    // stream, the opening on the official stream and the halt on the
    // execution stream, all in one batch reacting to the acceptance.
    let accepted = commands
        .judge(
            None,
            owner,
            0x5A035,
            (2, 2),
            ScopeJudgment::Accept,
            OWNER_ACCEPT,
        )
        .await
        .expect("participation_scope_objection: owner accepts");
    assert_eq!(outcome_of(&accepted), (2, 4, Some(ScopeOutcome::Accepted)));
    let acceptance = observed.last();
    assert!(acceptance.topic_guard.is_none());
    assert_eq!(
        declarations(&acceptance),
        [(TOPIC, 3), (objections, 7), (official, 1), (executions, 1)].into()
    );
    assert_eq!(acceptance.content_writes.len(), 1);
    let owner_accept_id = acceptance.events[0].header.event_id;
    let resolved_id = acceptance.events[1].header.event_id;
    assert_headers(
        &acceptance,
        owner,
        0x5A035,
        &[
            (objections, fixture_uuid(0x5A035)),
            (objections, owner_accept_id),
            (TOPIC, resolved_id),
            (TOPIC, resolved_id),
            (official, resolved_id),
            (executions, resolved_id),
        ],
    );
    let cause = crate::ChangeCause {
        kind: crate::ChangeCauseKind::ParticipationScopeAccepted,
        target: crate::ChangeTarget::ScopeObjection {
            id: second_raised.objection_id,
        },
        event_id: resolved_id,
    };
    assert_eq!(
        acceptance
            .events
            .iter()
            .map(|recorded| recorded.event.clone())
            .collect::<Vec<_>>(),
        vec![
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(
                ScopeObjectionJudged {
                    objection: 2,
                    topic_id: TOPIC,
                    topic_version: 3,
                    party: owner,
                    judgment: ScopeJudgment::Accept,
                    reason: written(&acceptance, OWNER_ACCEPT),
                }
            )),
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(
                ScopeObjectionResolved {
                    objection: 2,
                    topic_id: TOPIC,
                    topic_version: 3,
                    outcome: ScopeOutcome::Accepted,
                    judgments: judgment_ids(owner_accept_id, member_accept_id),
                }
            )),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
                reason: second_reason.clone(),
            }),
            DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
                schema_version: 1,
                topic_id: TOPIC,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: owner,
            }),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: TOPIC,
                    decision_id: decision,
                    official_version: 1,
                    official_event_id,
                    agreed_topic_version: 3,
                    topic_version: 5,
                    causes: vec![cause.clone()],
                }
            )),
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id,
                    topic_id: TOPIC,
                    topic_version: 5,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                }
            )),
        ]
    );
    for (stream, stored, from) in [
        (objections, 9, 7),
        (TOPIC, 5, 3),
        (official, 2, 1),
        (executions, 2, 1),
    ] {
        let events = p.reader.load_events(stream).await.unwrap();
        assert_eq!(events.len(), stored);
        assert_eq!(
            events[from..],
            acceptance
                .events
                .iter()
                .filter(|recorded| recorded.header.stream_id == stream)
                .cloned()
                .collect::<Vec<_>>()[..],
            "participation_scope_objection: stored reaction round-trips"
        );
    }
    let global = replay(&p, "participation_scope_objection: batch order").await;
    assert_eq!(
        global.events[global.events.len() - 6..]
            .iter()
            .map(|event| &event.recorded)
            .collect::<Vec<_>>(),
        acceptance.events.iter().collect::<Vec<_>>(),
        "participation_scope_objection: one batch in its own order"
    );
    global.validate_gap_free().unwrap();
    assert_eq!(
        p.content.get(&second_reason).await.unwrap().as_deref(),
        Some(SECOND_REASON),
        "participation_scope_objection: the related reason is the objection's reason"
    );
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 5);
    assert_eq!(snapshot.access.facts.related, parties.into());
    let state = fold_scope_objections(&snapshot).unwrap();
    assert_eq!(
        (
            state.version,
            state
                .objections
                .iter()
                .map(|record| (record.raised.objection, record.version))
                .collect::<Vec<_>>()
        ),
        (9, vec![(1, 5), (2, 4)])
    );
    assert_eq!(
        state.objections[1]
            .resolution
            .as_ref()
            .map(|(event_id, resolved)| (*event_id, resolved.outcome)),
        Some((resolved_id, ScopeOutcome::Accepted))
    );
    let required = required_parties(owner, member, &snapshot.access.facts);
    assert_eq!(
        state
            .objections
            .iter()
            .map(|record| objection_status(record, &required, &snapshot.access.facts))
            .collect::<Vec<_>>(),
        [ObjectionStatus::Rejected, ObjectionStatus::Accepted]
    );
    let (_, reconsiderations) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &reconsiderations),
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 5,
        }
    );

    // The cause reads as the same participation sentence on the official
    // reconsideration and as its own S-09 row with the objection's reason;
    // S-09 shows the new related member's reason and both decided objections.
    let sentence = format!(
        "Participation scope changed: {MEMBER_HANDLE} became a related member at Topic v5 after participation objection 2 was accepted."
    );
    let (content, _) = commands
        .official()
        .official_content(member, TOPIC)
        .await
        .unwrap();
    assert_eq!(
        content.reconsiderations[0]
            .causes
            .iter()
            .map(|cause| (cause.topic_version, cause.text.as_str(), cause.opened))
            .collect::<Vec<_>>(),
        [(5, sentence.as_str(), true)]
    );
    let in_party_order = |judgment: ScopeJudgmentWire| {
        parties
            .iter()
            .map(|party| {
                let handle = if *party == owner {
                    OWNER_HANDLE
                } else {
                    MEMBER_HANDLE
                };
                (handle.to_owned(), judgment)
            })
            .collect::<Vec<_>>()
    };
    for viewer in [owner, member] {
        let (review, _) = commands
            .impact()
            .read_reflected(viewer, TOPIC)
            .await
            .unwrap();
        let row = review
            .changes
            .iter()
            .find(|change| change.scope_objection == Some(2))
            .expect("participation_scope_objection: acceptance row");
        assert_eq!(row.kinds, [ImpactCauseKindWire::ParticipationScopeAccepted]);
        assert_eq!(
            row.causes,
            [format!("{MEMBER_HANDLE} became a related member after participation objection 2 was accepted by every required party.")]
        );
        assert_eq!(row.reason.as_deref(), Some(SECOND_REASON));
        assert_eq!(row.changed_by, None);
        assert_eq!(row.material_id, None);
        assert_eq!(
            row.official.and_then(|official| official.reconsideration),
            Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: true,
            })
        );
        assert_eq!(
            review.scope.related,
            [
                RelatedMemberWire {
                    handle: MEMBER_HANDLE.into(),
                    reason: SECOND_REASON.into(),
                },
                RelatedMemberWire {
                    handle: OWNER_HANDLE.into(),
                    reason: "Owns the pilot".into(),
                },
            ]
        );
        assert!(!review.scope.viewer_may_raise);
        assert_eq!(review.scope.viewer_open_objection, None);
        assert_eq!(
            review
                .scope
                .objections
                .iter()
                .map(|objection| (
                    objection.objection,
                    objection.status,
                    objection.objector.as_str(),
                    objection.viewer_may_judge,
                    objection.resolution.as_ref().map(|resolution| (
                        resolution.outcome,
                        resolution.topic_version,
                        resolution.related_from_topic_version,
                        resolution
                            .judgments
                            .iter()
                            .map(|judgment| (judgment.party.clone(), judgment.judgment))
                            .collect::<Vec<_>>()
                    ))
                ))
                .collect::<Vec<_>>(),
            [
                (
                    2,
                    ScopeObjectionStatusWire::Accepted,
                    MEMBER_HANDLE,
                    false,
                    Some((
                        ScopeOutcomeWire::Accepted,
                        3,
                        Some(5),
                        in_party_order(ScopeJudgmentWire::Accept)
                    ))
                ),
                (
                    1,
                    ScopeObjectionStatusWire::Rejected,
                    MEMBER_HANDLE,
                    false,
                    Some((
                        ScopeOutcomeWire::Rejected,
                        3,
                        None,
                        in_party_order(ScopeJudgmentWire::Reject)
                    ))
                ),
            ]
        );
    }

    // The accepting command replays its receipt without a commit; the same
    // command id with another reason conflicts; a decided objection refuses
    // a new judgment; the member's first raise, retried now that the member
    // is related, is refused before any replay.
    let batches = observed.count();
    let ledger = replay(&p, "participation_scope_objection: replay").await;
    let replayed = commands
        .judge(
            None,
            owner,
            0x5A035,
            (2, 2),
            ScopeJudgment::Accept,
            OWNER_ACCEPT,
        )
        .await
        .expect("participation_scope_objection: replay");
    assert_eq!(
        (outcome_of(&replayed), replayed.cursor.clone()),
        (outcome_of(&accepted), accepted.cursor.clone())
    );
    assert_eq!(
        commands
            .judge(
                None,
                owner,
                0x5A035,
                (2, 2),
                ScopeJudgment::Accept,
                "Another reason"
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        commands
            .judge(
                None,
                owner,
                0x5A036,
                (1, 5),
                ScopeJudgment::Accept,
                OWNER_ACCEPT
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        invalid(ScopeObjectionError::Resolved)
    );
    assert_eq!(
        commands
            .raise(0x5A031, IMPACT, REASON)
            .await
            .map(|receipt| outcome_of(&receipt)),
        invalid(ScopeObjectionError::AlreadyRelated)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "participation_scope_objection: replay")
            .await
            .events,
        ledger.events
    );

    // A judgment on a snapshot taken before a relation (the CLI path)
    // commits conflicts on the topic stream and writes nothing; judged again
    // on fresh facts the objection is superseded and nothing is attempted.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x5A200, 0x5A200);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    commands
        .raise(0x5A040, IMPACT, REASON)
        .await
        .expect("participation_scope_objection: conflict fixture");
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    crate::handle_membership(
        p.commit.as_ref(),
        p.access.clone(),
        &ids,
        clock.as_ref(),
        &human(owner),
        crate::MembershipRequest {
            command_id: fixture_uuid(0x5A041),
            topic_id: TOPIC,
            member_id: member,
            action: crate::MembershipAction::Relate {
                reason: "Runs the rollout".into(),
            },
        },
    )
    .await
    .expect("participation_scope_objection: competing relation");
    let before = replay(&p, "participation_scope_objection: relation conflict").await;
    assert_eq!(
        commands
            .judge(
                Some(pinned),
                owner,
                0x5A042,
                (1, 2),
                ScopeJudgment::Accept,
                OWNER_ACCEPT
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(declarations(&failed)[&TOPIC], 3);
    assert_eq!(failed.events.len(), 5);
    assert_eq!(
        replay(&p, "participation_scope_objection: relation conflict")
            .await
            .events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());
    let batches = observed.count();
    assert_eq!(
        commands
            .judge(
                None,
                owner,
                0x5A042,
                (1, 2),
                ScopeJudgment::Accept,
                OWNER_ACCEPT
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        invalid(ScopeObjectionError::Superseded)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(p.reader.load_events(objections).await.unwrap().len(), 2);

    // Every fault rolls back the whole raise and the whole acceptance (four
    // streams), content and receipt included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x5A300, 0x5A300);
        let live = ObservedCommit::new(p.commit.clone(), false);
        Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        }
        .register(0x5A050)
        .await
        .expect("participation_scope_objection: fault fixture");
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let capturing = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        assert_eq!(
            capturing
                .raise(0x5A051, IMPACT, REASON)
                .await
                .map(|receipt| outcome_of(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let raise = capture.last();
        assert_eq!(raise.events.len(), 2);
        rolled_back(h, &p, &raise, stage).await;
        assert_eq!(p.reader.load_events(objections).await.unwrap().len(), 2);
        assert_eq!(
            capturing
                .judge(
                    None,
                    owner,
                    0x5A052,
                    (1, 2),
                    ScopeJudgment::Accept,
                    OWNER_ACCEPT
                )
                .await
                .map(|receipt| outcome_of(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let acceptance = capture.last();
        assert_eq!(acceptance.events.len(), 6);
        assert!(matches!(
            &acceptance.events[5].event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
                if event.effect == JudgmentRequestEffect::Halted
        ));
        rolled_back(h, &p, &acceptance, stage).await;
        for (stream, stored) in [(objections, 4), (TOPIC, 5), (official, 2), (executions, 2)] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        replay(&p, "participation_scope_objection: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "participation_scope_objection: raised attributed rejected reraised accepted_reaction related_reason cause_reads replay digest_conflict replay_authorized relation_conflict rollback\n",
    );
}

/// Responses and withdrawals live on one exchange stream per request; the
/// reads fold them identically on every backend and the commits are atomic,
/// serialized per request and never touch the requester's session stream.
async fn expert_exchange_lifecycle(
    h: &impl PersistenceHarness,
    owner: Uuid,
    transcript: &mut String,
) {
    use crate::{
        AiSessionCommandError as Error, ExpertExchangeStatus as Exchange,
        ExpertRequestStatus as Status,
    };

    let expert = h
        .fixture_principals()
        .into_iter()
        .find(|principal| *principal != owner)
        .unwrap_or(Uuid::from_u128(999_999));

    // Every commit stage leaves no event, body or receipt, and the same
    // command then succeeds exactly once.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let w = ExpertWorld::open(h, owner, expert, true).await;
        let request = w.request(1, "Q1").await.expect("sent").request_id;
        let capture = CapturingCommit {
            inner: w.p.commit.clone(),
            last: parking_lot::Mutex::new(None),
        };
        h.fail_next_commit_at(stage).await;
        assert_eq!(
            w.answer(&capture, expert, request, 10, "A1").await,
            Err(Error::Storage),
            "expert_exchange fault_{stage:?}"
        );
        let failed = capture.last.lock().take().expect("failed batch");
        assert_eq!(w.exchange_events(request).await, 0, "fault_{stage:?}");
        assert_eq!(
            w.exchange_of(expert, request).await,
            crate::ExpertExchangeRecord::open(request)
        );
        for write in &failed.content_writes {
            assert!(
                w.p.content.get(&write.reference).await.unwrap().is_none(),
                "fault_{stage:?}: body"
            );
        }
        assert!(
            w.p.commit
                .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
                .await
                .unwrap()
                .is_none(),
            "fault_{stage:?}: receipt"
        );
        let recovered = w
            .answer(w.p.commit.as_ref(), expert, request, 10, "A1")
            .await
            .expect("fault recovery");
        assert_eq!(w.exchange_events(request).await, 1);
        assert_eq!(
            w.answer(w.p.commit.as_ref(), expert, request, 10, "A1")
                .await,
            Ok(recovered),
            "replay is the current result"
        );
        assert_eq!(w.exchange_events(request).await, 1, "replay adds nothing");
    }

    // Three requests are sent; a fourth stays unresolved.
    let w = ExpertWorld::open(h, owner, expert, true).await;
    let mut sent = Vec::new();
    for (command, millis) in [(60u128, 1_000i64), (61, 2_000), (62, 3_000)] {
        w.clock.set_time(millis);
        sent.push(
            w.request(command, &format!("Q{command}"))
                .await
                .expect("sent request")
                .request_id,
        );
    }
    w.clock.set_time(4_000);
    let blocked = w.request(63, "Q63").await.expect("blocked");
    assert_eq!(blocked.status, Status::Unresolved);
    let used = w.view().await.state.questions_used;
    let session_events = w.events().await;
    let topic_events =
        w.p.workbench
            .workbench_snapshot(w.topic)
            .await
            .unwrap()
            .unwrap()
            .events
            .len();
    let topic_version =
        w.p.access
            .topic_access_snapshot(w.topic)
            .await
            .unwrap()
            .unwrap()
            .facts
            .version;
    let commit = w.p.commit.as_ref();

    // Nobody but the recorded recipient of a dispatched request can respond,
    // and every refusal looks the same and writes nothing.
    for (who, request) in [
        (owner, sent[0]),
        (expert, blocked.request_id),
        (expert, Uuid::from_u128(0x44097)),
        (Uuid::from_u128(0x44099), sent[0]),
    ] {
        assert_eq!(
            w.answer(commit, who, request, 20, "nope").await,
            Err(Error::NotFound)
        );
        assert_eq!(
            w.decline(who, request, 21, None).await,
            Err(Error::NotFound)
        );
        assert_eq!(
            w.withdraw_answer(who, request, 22).await,
            Err(Error::NotFound)
        );
    }
    assert_eq!(
        w.withdraw_request(commit, expert, sent[0], 23)
            .await
            .map(|_| ()),
        Err(Error::NotFound)
    );
    assert_eq!(
        w.withdraw_request(commit, owner, blocked.request_id, 24)
            .await
            .map(|_| ()),
        Err(Error::NotFound),
        "an unresolved request has no exchange"
    );
    assert!(matches!(
        w.answer(commit, expert, sent[0], 25, "   ").await,
        Err(Error::Invalid(reason)) if reason == "Write your answer"
    ));
    for request in sent.iter().chain([&blocked.request_id]) {
        assert_eq!(w.exchange_events(*request).await, 0);
    }

    // Answer, decline and request withdrawal, each on its own request.
    w.clock.set_time(10_000);
    let answered = w
        .answer(commit, expert, sent[0], 30, "A60")
        .await
        .expect("answer");
    let response = answered.response.clone().expect("response");
    assert_eq!(
        (
            response.status,
            response.answer.as_deref(),
            response.note.clone(),
            response.available
        ),
        (Exchange::Answered, Some("A60"), None, true)
    );
    assert_eq!(response.responded_at_micros, Some(10_000_000));
    assert!(response
        .context_topic_version
        .is_some_and(|version| version > 0));
    assert_eq!(
        w.answer(commit, expert, sent[0], 30, "A60").await,
        Ok(answered.clone())
    );
    assert_eq!(
        w.answer(commit, expert, sent[0], 30, "Another answer")
            .await,
        Err(Error::Conflict)
    );
    let no_longer_open = || Error::Invalid("This request is no longer open".into());
    assert_eq!(
        w.answer(commit, expert, sent[0], 31, "A60 again").await,
        Err(no_longer_open())
    );
    assert_eq!(
        w.decline(expert, sent[0], 32, Some("late")).await,
        Err(no_longer_open())
    );
    assert_eq!(
        w.withdraw_request(commit, owner, sent[0], 33)
            .await
            .map(|_| ()),
        Err(no_longer_open()),
        "a response ends the requester's withdrawal"
    );
    assert_eq!(w.exchange_events(sent[0]).await, 1);

    w.clock.set_time(11_000);
    let declined = w
        .decline(expert, sent[1], 34, Some("Not my area"))
        .await
        .expect("decline");
    let response = declined.response.expect("response");
    assert_eq!(
        (response.status, response.answer, response.note.as_deref()),
        (Exchange::Declined, None, Some("Not my area"))
    );
    assert_eq!(
        w.decline(expert, sent[1], 35, None).await,
        Err(no_longer_open())
    );
    assert_eq!(
        w.withdraw_answer(expert, sent[1], 36).await,
        Err(Error::Invalid("There is no answer to withdraw".into()))
    );

    w.clock.set_time(12_000);
    let withdrawn = w
        .withdraw_request(commit, owner, sent[2], 37)
        .await
        .expect("requester withdraws");
    assert_eq!(withdrawn.summary.request_id, sent[2]);
    assert_eq!(
        withdrawn.response.as_ref().map(|response| response.status),
        Some(Exchange::RequestWithdrawn)
    );
    assert_eq!(
        w.answer(commit, expert, sent[2], 38, "too late").await,
        Err(no_longer_open())
    );
    assert_eq!(
        w.decline(expert, sent[2], 39, None).await,
        Err(no_longer_open())
    );
    assert_eq!(
        w.withdraw_answer(expert, sent[2], 40).await,
        Err(Error::Invalid("There is no answer to withdraw".into()))
    );
    assert_eq!(
        w.withdraw_request(commit, owner, sent[2], 41)
            .await
            .map(|_| ()),
        Err(no_longer_open())
    );
    assert_eq!(
        w.withdraw_request(commit, owner, sent[2], 37)
            .await
            .map(|sent| sent.summary.request_id),
        Ok(sent[2]),
        "replay"
    );

    // The reads fold the three exchanges, with bodies only where one is due.
    let owner_view =
        w.p.sessions
            .expert_exchanges_for(w.topic, owner)
            .await
            .unwrap();
    let expert_view =
        w.p.sessions
            .expert_exchanges_for(w.topic, expert)
            .await
            .unwrap();
    assert_eq!(owner_view.entries, expert_view.entries);
    assert_eq!(
        owner_view
            .entries
            .iter()
            .map(|entry| entry.request.request_id)
            .collect::<Vec<_>>(),
        vec![sent[2], sent[1], sent[0]]
    );
    let states: Vec<_> = owner_view
        .entries
        .iter()
        .map(|entry| {
            (
                entry.exchange.status,
                entry.exchange.version,
                entry.exchange.answer.as_deref(),
                entry.exchange.note.as_deref(),
                entry.exchange.responder_id,
                entry.exchange.responded_at_micros,
                entry.exchange.closed_at_micros,
            )
        })
        .collect();
    assert_eq!(
        states,
        vec![
            (
                Exchange::RequestWithdrawn,
                1,
                None,
                None,
                None,
                None,
                Some(12_000_000)
            ),
            (
                Exchange::Declined,
                1,
                None,
                Some("Not my area"),
                Some(expert),
                Some(11_000_000),
                None
            ),
            (
                Exchange::Answered,
                1,
                Some("A60"),
                None,
                Some(expert),
                Some(10_000_000),
                None
            ),
        ]
    );

    // The answer is taken back: the status stays, the body is never read again.
    w.clock.set_time(13_000);
    let taken = w
        .withdraw_answer(expert, sent[0], 42)
        .await
        .expect("withdraw answer");
    let response = taken.response.expect("response");
    assert_eq!(
        (response.status, response.answer, response.note),
        (Exchange::AnswerWithdrawn, None, None)
    );
    let record = w.exchange_of(owner, sent[0]).await;
    assert_eq!(
        (
            record.status,
            record.version,
            record.answer,
            record.closed_at_micros
        ),
        (Exchange::AnswerWithdrawn, 2, None, Some(13_000_000))
    );
    assert!(
        record.answer_ref.is_some(),
        "the reference is kept as the record"
    );
    assert_eq!(
        w.withdraw_answer(expert, sent[0], 43).await,
        Err(Error::Invalid("There is no answer to withdraw".into()))
    );
    assert_eq!(
        w.answer(commit, expert, sent[0], 44, "again").await,
        Err(no_longer_open()),
        "a withdrawn answer is final"
    );

    // Responses never touch the requester's session or the topic's workbench
    // facts, the question limit, or other members' topic-guarded commits.
    assert_eq!(w.view().await.state.questions_used, used);
    assert_eq!(w.events().await, session_events, "session stream untouched");
    assert_eq!(
        w.p.workbench
            .workbench_snapshot(w.topic)
            .await
            .unwrap()
            .unwrap()
            .events
            .len(),
        topic_events
    );
    assert_eq!(
        w.p.access
            .topic_access_snapshot(w.topic)
            .await
            .unwrap()
            .unwrap()
            .facts
            .version,
        topic_version
    );
    for request in &sent {
        for recorded in w.p.reader.load_events(*request).await.unwrap() {
            assert_eq!(crate::ports::workbench_topic_of(&recorded.event), None);
            assert!(matches!(recorded.event, DomainEvent::ExpertExchange(_)));
            assert_eq!(recorded.header.stream_id, *request);
        }
    }
    w.relate_again(0x44080, "still knows the subject").await;

    // Serialization per request: a response decided before a competing commit
    // never lands, and the retry judges the new state.
    let w = ExpertWorld::open(h, owner, expert, true).await;
    let race = w.request(1, "Q1").await.expect("sent").request_id;
    let capture = CapturingCommit {
        inner: w.p.commit.clone(),
        last: parking_lot::Mutex::new(None),
    };
    h.fail_next_commit_at(CommitStage::TransactionCommit).await;
    assert_eq!(
        w.answer(&capture, expert, race, 50, "A").await,
        Err(Error::Storage)
    );
    let stale_topic = capture.last.lock().take().expect("batch");
    w.relate_again(0x44091, "topic changed after the check")
        .await;
    assert_eq!(
        w.p.commit.commit(stale_topic).await,
        Err(PortError::Conflict),
        "a topic change after the decision is a conflict"
    );
    assert_eq!(w.exchange_events(race).await, 0);
    h.fail_next_commit_at(CommitStage::TransactionCommit).await;
    assert_eq!(
        w.answer(&capture, expert, race, 51, "B").await,
        Err(Error::Storage)
    );
    let stale_answer = capture.last.lock().take().expect("batch");
    w.withdraw_request(w.p.commit.as_ref(), owner, race, 52)
        .await
        .expect("competing withdrawal");
    let bodies: Vec<_> = stale_answer
        .content_writes
        .iter()
        .map(|write| write.reference.clone())
        .collect();
    assert_eq!(
        w.p.commit.commit(stale_answer).await,
        Err(PortError::Conflict),
        "the exchange stream version serializes answer against withdrawal"
    );
    assert_eq!(w.exchange_events(race).await, 1, "only the winner");
    for reference in bodies {
        assert!(
            w.p.content.get(&reference).await.unwrap().is_none(),
            "loser body"
        );
    }
    assert_eq!(
        w.answer(w.p.commit.as_ref(), expert, race, 51, "B").await,
        Err(no_longer_open()),
        "the same command retried judges the new state"
    );

    let w = ExpertWorld::open(h, owner, expert, true).await;
    let race = w.request(1, "Q1").await.expect("sent").request_id;
    let capture = CapturingCommit {
        inner: w.p.commit.clone(),
        last: parking_lot::Mutex::new(None),
    };
    h.fail_next_commit_at(CommitStage::TransactionCommit).await;
    assert_eq!(
        w.withdraw_request(&capture, owner, race, 53)
            .await
            .map(|_| ()),
        Err(Error::Storage)
    );
    let stale_withdrawal = capture.last.lock().take().expect("batch");
    w.answer(w.p.commit.as_ref(), expert, race, 54, "A")
        .await
        .expect("competing answer");
    assert_eq!(
        w.p.commit.commit(stale_withdrawal).await,
        Err(PortError::Conflict)
    );
    assert_eq!(w.exchange_events(race).await, 1);
    assert_eq!(w.exchange_of(owner, race).await.status, Exchange::Answered);

    transcript.push_str(
        "expert_exchange_lifecycle: fault_rollback replay_digest_conflict closed_to_non_recipient answer_decline_withdraw_states bodies_by_status exchange_stream_only topic_unattributed answer_vs_withdraw_serialized stale_topic_conflict\n",
    );
}

async fn sharing_policy_conflicts(
    h: &impl PersistenceHarness,
    owner: Uuid,
    transcript: &mut String,
) {
    use crate::services::sharing_policy::{
        designate_sharing_admin, set_sharing_default, SharingPolicyCommandPorts, SharingPolicyError,
    };
    use crate::sharing_policy::{
        topic_policy_stream_id, workspace_policy_stream_id, SharingAudience, SharingScope,
    };
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};

    for scenario in ["absent_workspace", "absent_topic", "revoked_admin"] {
        let p = h.fresh().await;
        let topic = Uuid::from_u128(0x31501);
        sharing_topic_fixture(&p, owner, topic).await;
        let principal = crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: owner.to_string(),
            },
        };
        let ids = FakeId::new(0x315000, 0x315000);
        let clock = FakeClock::new(315);
        let commands = || SharingPolicyCommandPorts {
            commit: p.commit.as_ref(),
            ledger: p.reader.as_ref(),
            ids: &ids,
            clock: &clock,
        };
        if scenario != "absent_workspace" {
            designate_sharing_admin(commands(), &principal, owner, true, fixture_uuid(0x31520))
                .await
                .unwrap();
        }
        let paused = Arc::new(PausedSharingCommit {
            inner: p.commit.clone(),
            pending: parking_lot::Mutex::new(None),
            reached: tokio::sync::Notify::new(),
            released: tokio::sync::Notify::new(),
        });
        let writer = paused.clone();
        let ledger = p.reader.clone();
        let access = p.access.clone();
        let in_flight = tokio::spawn(async move {
            let ids = FakeId::new(0x315100, 0x315100);
            let clock = FakeClock::new(315);
            let principal = crate::Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: owner.to_string(),
                },
            };
            let ports = SharingPolicyCommandPorts {
                commit: writer.as_ref(),
                ledger: ledger.as_ref(),
                ids: &ids,
                clock: &clock,
            };
            if scenario == "absent_workspace" {
                designate_sharing_admin(ports, &principal, owner, true, fixture_uuid(0x31521)).await
            } else {
                set_sharing_default(
                    ports,
                    access.as_ref(),
                    &principal,
                    SharingScope::Topic { topic_id: topic },
                    SharingAudience::OnlyMe,
                    fixture_uuid(0x31521),
                    None,
                )
                .await
            }
        });
        tokio::time::timeout(std::time::Duration::from_secs(5), paused.reached.notified())
            .await
            .expect("sharing command reaches commit");
        let idempotency = {
            let pending = paused.pending.lock();
            let batch = pending.as_ref().unwrap();
            assert!(batch.content_writes.is_empty());
            assert!(batch.attachment_writes.is_empty());
            assert!(batch.expected_versions.contains(&ExpectedStreamVersion {
                stream_id: workspace_policy_stream_id(),
                version: u64::from(scenario != "absent_workspace"),
            }));
            if scenario != "absent_workspace" {
                assert!(batch.expected_versions.contains(&ExpectedStreamVersion {
                    stream_id: topic_policy_stream_id(topic),
                    version: 0,
                }));
            }
            batch.idempotency.clone()
        };
        match scenario {
            "absent_workspace" => {
                designate_sharing_admin(commands(), &principal, owner, true, fixture_uuid(0x31522))
                    .await
                    .unwrap();
            }
            "absent_topic" => {
                set_sharing_default(
                    commands(),
                    p.access.as_ref(),
                    &principal,
                    SharingScope::Topic { topic_id: topic },
                    SharingAudience::TopicMembers,
                    fixture_uuid(0x31522),
                    None,
                )
                .await
                .unwrap();
            }
            "revoked_admin" => {
                designate_sharing_admin(
                    commands(),
                    &principal,
                    owner,
                    false,
                    fixture_uuid(0x31522),
                )
                .await
                .unwrap();
            }
            _ => unreachable!(),
        }
        let committed = replay(&p, scenario).await;
        paused.released.notify_one();
        assert!(matches!(
            tokio::time::timeout(std::time::Duration::from_secs(5), in_flight)
                .await
                .expect("sharing guarded command completes")
                .unwrap(),
            Err(SharingPolicyError::Conflict)
        ));
        assert_eq!(replay(&p, scenario).await.events, committed.events);
        assert!(p
            .commit
            .lookup_idempotent(&idempotency.key, idempotency.request_digest)
            .await
            .unwrap()
            .is_none());
        if scenario == "revoked_admin" {
            assert!(p
                .reader
                .load_events(topic_policy_stream_id(topic))
                .await
                .unwrap()
                .is_empty());
        }
        replay(&p, scenario).await.validate_gap_free().unwrap();
        transcript.push_str(&format!(
            "sharing_policy_{scenario}: explicit_guard conflict_atomic no_receipt\n"
        ));
    }
}
