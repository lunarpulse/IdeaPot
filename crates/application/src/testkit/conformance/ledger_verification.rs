// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ledger verification conformance: one authenticated checkpoint against the
//! stored rows of a real backend, same expected result on every backend.
//!
//! Replacement and shortened ledgers are built by committing different events
//! to a second fresh database, so they are internally consistent by
//! construction; only the stored payload change edits a row in place.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::persistence::{batch, CommitStage, PersistenceHarness};
use crate::{
    checkpoint::{
        CheckpointDay, LedgerMismatch, LedgerMismatchAt, LedgerMismatchReason, LedgerVerified,
        StreamCheckpoint, StreamTail,
    },
    ports::{
        CommitBatch, CommitPort, LedgerVerificationReadPort, LedgerVerifyError,
        StreamCheckpointReadPort,
    },
};
use ideapot_kernel::{
    canonical::Hash,
    hashchain::{event_hash, genesis_prev_hash},
    Uuid,
};
use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc, time::Duration};

const A: u128 = 0xc0a;
const B: u128 = 0xc0b;
const C: u128 = 0xc0c;

/// The adapters read 256 rows per page; these streams span more than two.
const PAGED_FIRST_STREAM_EVENTS: usize = 600;
const PAGED_SECOND_STREAM_EVENTS: usize = 300;

type Verdict = Result<LedgerVerified, LedgerVerifyError>;

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

fn ok(signed_through: u64, observed_through: u64) -> Verdict {
    Ok(LedgerVerified {
        signed_through,
        observed_through,
    })
}

fn mismatch(reason: LedgerMismatchReason, stream: u128, version: u64) -> Verdict {
    Err(LedgerVerifyError::Mismatch(LedgerMismatch {
        reason,
        at: Some(LedgerMismatchAt {
            stream_id: id(stream),
            version,
        }),
    }))
}

fn checkpoint(cutoff: u64, tails: Vec<StreamTail>) -> StreamCheckpoint {
    StreamCheckpoint::new(
        id(0x1edae5),
        CheckpointDay::parse("2026-12-16").expect("day"),
        cutoff,
        tails,
    )
    .expect("checkpoint")
}

/// The checkpoint an operator would have signed: the stored tails at `cutoff`.
async fn signed_at(reader: &dyn StreamCheckpointReadPort, cutoff: Option<u64>) -> StreamCheckpoint {
    let read = reader
        .read_stream_tails(cutoff)
        .await
        .expect("stream tails");
    checkpoint(read.position, read.tails)
}

/// Streams A1, B1, A2, then one atomic batch B2 + C1: positions 1 to 5.
fn history(owner: Uuid, base: u128) -> Vec<CommitBatch> {
    vec![
        batch(owner, base + 1, &[(id(A), 0, 1)]),
        batch(owner, base + 2, &[(id(B), 0, 1)]),
        batch(owner, base + 3, &[(id(A), 1, 1)]),
        batch(owner, base + 4, &[(id(B), 1, 1), (id(C), 0, 1)]),
    ]
}

async fn commit_all(commit: &dyn CommitPort, batches: &[CommitBatch]) {
    for committed in batches {
        commit.commit(committed.clone()).await.expect("commit");
    }
}

/// Chain ends after the first `through` events, by an oracle that never reads
/// a stored hash. Positions of a fresh ledger are 1, 2, 3, and so on.
fn tails_through(batches: &[CommitBatch], through: usize) -> Vec<StreamTail> {
    let mut ends: BTreeMap<Uuid, (u64, Hash)> = BTreeMap::new();
    for event in batches
        .iter()
        .flat_map(|committed| &committed.events)
        .take(through)
    {
        let stream = event.header.stream_id;
        let (version, prev) = ends
            .get(&stream)
            .copied()
            .unwrap_or((0, genesis_prev_hash()));
        ends.insert(stream, (version + 1, event_hash(&prev, &event.header)));
    }
    ends.into_iter()
        .map(|(stream_id, (version, hash))| StreamTail {
            stream_id,
            version,
            tail: *hash.as_bytes(),
        })
        .collect()
}

/// Runs every scenario and returns how many ran; 0 means the backend exposes
/// no ledger verification reader (the memory backend).
///
/// Each scenario future is boxed to stay off the caller's stack.
pub fn run(h: &impl PersistenceHarness) -> Pin<Box<dyn Future<Output = usize> + Send + '_>> {
    Box::pin(async move {
        let owner = h.fixture_principals()[0];
        let _ = h.fresh().await;
        let Some(verifier) = h.ledger_verification_reader().await else {
            return 0;
        };
        Box::pin(empty_ledger(verifier.as_ref())).await;
        Box::pin(append_after_signature(h, owner)).await;
        Box::pin(changed_stored_event(h, owner)).await;
        Box::pin(shortened_ledger(h, owner)).await;
        Box::pin(recomputed_chain(h, owner)).await;
        Box::pin(paged_rows(h, owner)).await;
        Box::pin(undecodable_metadata(h, owner)).await;
        Box::pin(broken_link_after_page_boundary(h, owner)).await;
        Box::pin(concurrent_batch(h, owner)).await;
        9
    })
}

async fn empty_ledger(verifier: &dyn LedgerVerificationReadPort) {
    assert_eq!(
        verifier
            .verify_against_checkpoint(&checkpoint(0, vec![]))
            .await,
        ok(0, 0),
        "empty signed set on an empty ledger"
    );
    assert_eq!(
        verifier
            .verify_against_checkpoint(&checkpoint(
                3,
                vec![StreamTail {
                    stream_id: id(A),
                    version: 1,
                    tail: [1; 32],
                }]
            ))
            .await,
        mismatch(LedgerMismatchReason::Missing, A, 1),
        "a signed stream of an empty ledger is missing at version 1"
    );
}

/// Signed prefix, then a normal append and a new stream: the signed range is
/// unchanged and the suffix is observed, never signed.
async fn append_after_signature(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    let batches = history(owner, 300);
    commit_all(ports.commit.as_ref(), &batches).await;
    let latest = signed_at(tails.as_ref(), None).await;
    let after_a2 = signed_at(tails.as_ref(), Some(3)).await;
    assert_eq!(verifier.verify_against_checkpoint(&latest).await, ok(5, 5));
    assert_eq!(
        verifier.verify_against_checkpoint(&after_a2).await,
        ok(3, 5),
        "an earlier cutoff leaves the later rows unattested"
    );

    // Position 4 is inside the B2 + C1 batch, whatever the tails say.
    let inside_batch = checkpoint(4, tails_through(&batches, 4));
    assert_eq!(
        verifier.verify_against_checkpoint(&inside_batch).await,
        Err(LedgerVerifyError::Mismatch(LedgerMismatch {
            reason: LedgerMismatchReason::Boundary,
            at: None,
        }))
    );

    commit_all(
        ports.commit.as_ref(),
        &[
            batch(owner, 305, &[(id(A), 2, 1)]),
            batch(owner, 306, &[(id(0xc0d), 0, 1)]),
        ],
    )
    .await;
    assert_eq!(verifier.verify_against_checkpoint(&latest).await, ok(5, 7));
    assert_eq!(
        verifier.verify_against_checkpoint(&after_a2).await,
        ok(3, 7)
    );
}

async fn changed_stored_event(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    commit_all(ports.commit.as_ref(), &history(owner, 300)).await;
    let latest = signed_at(tails.as_ref(), None).await;
    let nothing_signed = signed_at(tails.as_ref(), Some(0)).await;
    h.change_stored_payload(3).await;
    assert_eq!(
        verifier.verify_against_checkpoint(&latest).await,
        mismatch(LedgerMismatchReason::Payload, A, 2)
    );
    assert_eq!(
        verifier.verify_against_checkpoint(&nothing_signed).await,
        mismatch(LedgerMismatchReason::Payload, A, 2),
        "an unsigned suffix row still gets its local integrity check"
    );
}

/// A ledger with fewer events than were signed, including one that lacks the
/// cutoff row itself and one with H below the cutoff.
async fn shortened_ledger(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    let batches = history(owner, 300);
    commit_all(ports.commit.as_ref(), &batches).await;
    let latest = signed_at(tails.as_ref(), None).await;

    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    commit_all(ports.commit.as_ref(), &batches[..3]).await;
    assert_eq!(
        verifier.verify_against_checkpoint(&latest).await,
        mismatch(LedgerMismatchReason::Missing, B, 2),
        "a stream cut short is not an unsigned append"
    );

    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    commit_all(
        ports.commit.as_ref(),
        &[batches[0].clone(), batches[2].clone()],
    )
    .await;
    assert_eq!(
        verifier.verify_against_checkpoint(&latest).await,
        mismatch(LedgerMismatchReason::Missing, B, 1),
        "an absent stream is missing at version 1 even when the head is below the cutoff"
    );
}

/// Every payload, link and hash of the replacement recomputes; only the
/// externally signed tail tells it from the original.
async fn recomputed_chain(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    commit_all(ports.commit.as_ref(), &history(owner, 300)).await;
    let original = signed_at(tails.as_ref(), None).await;

    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    commit_all(ports.commit.as_ref(), &history(owner, 400)).await;
    assert_eq!(
        verifier.verify_against_checkpoint(&original).await,
        mismatch(LedgerMismatchReason::Tail, A, 2)
    );
    let resigned = signed_at(tails.as_ref(), None).await;
    assert_eq!(
        verifier.verify_against_checkpoint(&resigned).await,
        ok(5, 5),
        "the same replacement verifies against evidence that signed it"
    );
}

/// Rows spanning several reader pages: a changed row is found on the first and
/// last row of a page, and the earliest in stream order wins.
async fn paged_rows(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    let (p, q) = (id(0xc10), id(0xc11));
    let half = PAGED_FIRST_STREAM_EVENTS / 2;
    commit_all(
        ports.commit.as_ref(),
        &[
            batch(owner, 501, &[(p, 0, half)]),
            batch(owner, 502, &[(p, half as u64, half)]),
            batch(owner, 503, &[(q, 0, PAGED_SECOND_STREAM_EVENTS)]),
        ],
    )
    .await;
    let first_stream_end = PAGED_FIRST_STREAM_EVENTS as u64;
    let head = first_stream_end + PAGED_SECOND_STREAM_EVENTS as u64;
    let signed = signed_at(tails.as_ref(), Some(first_stream_end)).await;
    assert_eq!(
        verifier.verify_against_checkpoint(&signed).await,
        ok(first_stream_end, head)
    );
    // Each change is earlier than the last: a row in the unsigned stream, the
    // first and last rows of two pages, then the page boundary at 256/257.
    for (position, stream, version) in [
        (700, 0xc11, 100),
        (513, 0xc10, 513),
        (512, 0xc10, 512),
        (257, 0xc10, 257),
        (256, 0xc10, 256),
    ] {
        h.change_stored_payload(position).await;
        assert_eq!(
            verifier.verify_against_checkpoint(&signed).await,
            mismatch(LedgerMismatchReason::Payload, stream, version),
            "changed row at position {position}"
        );
    }
}

/// Stored JSON deeper than a decoder recurses is a row that does not
/// reconstruct, located like any changed event, never a crash.
async fn undecodable_metadata(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    commit_all(ports.commit.as_ref(), &history(owner, 300)).await;
    let latest = signed_at(tails.as_ref(), None).await;
    h.nest_stored_metadata(3, 1000).await;
    assert_eq!(
        verifier.verify_against_checkpoint(&latest).await,
        mismatch(LedgerMismatchReason::Payload, A, 2)
    );
}

/// The first unsigned row after a full page has a broken predecessor whose own
/// hash was recomputed to match: only the link check can find it, and it is
/// the first row of the second page.
async fn broken_link_after_page_boundary(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    // The adapters read 256 rows per page.
    const PAGE_ROWS: usize = 256;
    let (signed_stream, unsigned_stream) = (id(0xc20), id(0xc21));
    let unsigned = batch(owner, 602, &[(unsigned_stream, 0, 3)]);
    commit_all(
        ports.commit.as_ref(),
        &[
            batch(owner, 601, &[(signed_stream, 0, PAGE_ROWS)]),
            unsigned.clone(),
        ],
    )
    .await;
    let cutoff = PAGE_ROWS as u64;
    let signed = signed_at(tails.as_ref(), Some(cutoff)).await;
    assert_eq!(
        verifier.verify_against_checkpoint(&signed).await,
        ok(cutoff, cutoff + 3)
    );
    let bogus_prev = [9u8; 32];
    let recomputed = event_hash(&Hash::from_bytes(bogus_prev), &unsigned.events[0].header);
    h.rewrite_stored_link(cutoff + 1, bogus_prev, *recomputed.as_bytes())
        .await;
    assert_eq!(
        verifier.verify_against_checkpoint(&signed).await,
        mismatch(LedgerMismatchReason::Chain, 0xc21, 1)
    );
}

/// A batch in flight is observed entirely or not at all.
async fn concurrent_batch(h: &impl PersistenceHarness, owner: Uuid) {
    let ports = h.fresh().await;
    let verifier = h.ledger_verification_reader().await.expect("verifier");
    let tails = h.stream_checkpoint_reader().await.expect("tail reader");
    commit_all(ports.commit.as_ref(), &history(owner, 300)).await;
    let signed = Arc::new(signed_at(tails.as_ref(), None).await);

    let held_batch = batch(owner, 307, &[(id(0xc0e), 0, 1), (id(0xc0f), 0, 1)]);
    let hold = h.hold_next_commit_at(CommitStage::AfterFirstEvent).await;
    let commit = Arc::clone(&ports.commit);
    let held = tokio::spawn(async move { commit.commit(held_batch).await });
    tokio::time::timeout(Duration::from_secs(5), hold.wait_held())
        .await
        .expect("writer must be held in flight");

    let reading = Arc::clone(&verifier);
    let reading_signed = Arc::clone(&signed);
    let mut read =
        tokio::spawn(async move { reading.verify_against_checkpoint(&reading_signed).await });
    // A backend may answer from the pre-commit snapshot or wait behind the writer.
    let early = tokio::time::timeout(Duration::from_millis(200), &mut read)
        .await
        .ok();
    assert!(!held.is_finished(), "writer escaped hold");
    hold.release();
    held.await.expect("held task").expect("held commit");
    let during = match early {
        Some(result) => result,
        None => read.await,
    }
    .expect("verification task");
    assert!(
        during == ok(5, 5) || during == ok(5, 7),
        "a verification during an atomic batch sees all of it or none of it: {during:?}"
    );
    assert_eq!(
        verifier.verify_against_checkpoint(&signed).await,
        ok(5, 7),
        "after the commit the batch is an unattested suffix"
    );
}
