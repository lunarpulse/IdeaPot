// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stream checkpoint read conformance: per-stream tails at one commit boundary.
//!
//! Expected tails come from an oracle that chains `event_hash` over the headers
//! the scenario itself committed, so they are independent of the stored
//! `event_hash` column the adapters read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::persistence::{batch, CommitStage, PersistenceHarness};
use crate::{
    checkpoint::StreamTail,
    ports::{
        CommitBatch, CommitPort, CommitReceipt, StreamCheckpointRead, StreamCheckpointReadError,
        StreamCheckpointReadPort,
    },
};
use ideapot_kernel::{
    canonical::Hash,
    hashchain::{event_hash, genesis_prev_hash},
    Uuid,
};
use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc, time::Duration};

#[derive(Clone, Default)]
struct Oracle {
    /// (position, stream, ends its batch)
    positions: Vec<(u64, Uuid, bool)>,
    /// Chain end after each position, by stream.
    tails: Vec<(u64, Uuid, u64, Hash)>,
    versions: BTreeMap<Uuid, u64>,
    ends: BTreeMap<Uuid, Hash>,
}

impl Oracle {
    fn record(&mut self, committed: &CommitBatch, receipt: &CommitReceipt) {
        assert_eq!(committed.events.len(), receipt.sequence_numbers.len());
        let count = committed.events.len();
        for (index, (event, position)) in committed
            .events
            .iter()
            .zip(&receipt.sequence_numbers)
            .enumerate()
        {
            let stream = event.header.stream_id;
            let version = self.versions.entry(stream).or_insert(0);
            *version += 1;
            let prev = self
                .ends
                .get(&stream)
                .copied()
                .unwrap_or_else(genesis_prev_hash);
            let hash = event_hash(&prev, &event.header);
            self.ends.insert(stream, hash);
            self.positions
                .push((position.0, stream, index + 1 == count));
            self.tails.push((position.0, stream, *version, hash));
        }
    }

    fn latest(&self) -> u64 {
        self.positions.iter().map(|row| row.0).max().unwrap_or(0)
    }

    fn is_boundary(&self, position: u64) -> bool {
        position == 0 || self.positions.iter().any(|row| row.0 == position && row.2)
    }

    fn tails_at(&self, position: u64) -> Vec<StreamTail> {
        let mut last: BTreeMap<Uuid, (u64, Hash)> = BTreeMap::new();
        for (at, stream, version, hash) in &self.tails {
            if *at <= position {
                last.insert(*stream, (*version, *hash));
            }
        }
        last.into_iter()
            .map(|(stream_id, (version, hash))| StreamTail {
                stream_id,
                version,
                tail: *hash.as_bytes(),
            })
            .collect()
    }

    fn read_at(&self, position: u64) -> StreamCheckpointRead {
        StreamCheckpointRead {
            position,
            tails: self.tails_at(position),
        }
    }
}

/// Runs every scenario and returns how many ran; 0 means the backend exposes
/// no checkpoint reader (the memory backend), which callers must not count as
/// a pass for a real backend.
///
/// The scenario futures are large; boxing each keeps them off the caller's
/// stack, which a Turso runner thread cannot spare.
pub fn run(h: &impl PersistenceHarness) -> Pin<Box<dyn Future<Output = usize> + Send + '_>> {
    Box::pin(async move {
        let owner = h.fixture_principals()[0];
        let ports = h.fresh().await;
        let Some(reader) = h.stream_checkpoint_reader().await else {
            return 0;
        };
        let mut oracle = Oracle::default();
        Box::pin(empty_ledger(reader.as_ref())).await;
        Box::pin(history_and_cutoffs(
            h,
            owner,
            ports.commit.as_ref(),
            reader.as_ref(),
            &mut oracle,
        ))
        .await;
        Box::pin(concurrent_batch(
            h,
            owner,
            Arc::clone(&ports.commit),
            reader,
            &oracle,
        ))
        .await;
        3
    })
}

async fn empty_ledger(reader: &dyn StreamCheckpointReadPort) {
    let empty = StreamCheckpointRead {
        position: 0,
        tails: Vec::new(),
    };
    assert_eq!(
        reader.read_stream_tails(None).await.expect("empty latest"),
        empty,
        "empty ledger latest"
    );
    assert_eq!(
        reader
            .read_stream_tails(Some(0))
            .await
            .expect("empty cutoff 0"),
        empty,
        "empty ledger cutoff 0"
    );
    assert!(
        matches!(
            reader.read_stream_tails(Some(1)).await,
            Err(StreamCheckpointReadError::NotACommitBoundary)
        ),
        "a future position on an empty ledger is rejected"
    );
}

/// Every position up to past the head is either a true commit boundary with the
/// oracle's tails, or rejected: no interpolation, no clamping.
async fn assert_every_cutoff(reader: &dyn StreamCheckpointReadPort, oracle: &Oracle, label: &str) {
    let latest = oracle.latest();
    for position in 0..=latest + 2 {
        let got = reader.read_stream_tails(Some(position)).await;
        if oracle.is_boundary(position) {
            assert_eq!(
                got.unwrap_or_else(|e| panic!("{label}: cutoff {position}: {e}")),
                oracle.read_at(position),
                "{label}: cutoff {position}"
            );
        } else {
            assert!(
                matches!(got, Err(StreamCheckpointReadError::NotACommitBoundary)),
                "{label}: cutoff {position} is not a commit boundary"
            );
        }
    }
    assert_eq!(
        reader.read_stream_tails(None).await.expect(label),
        oracle.read_at(latest),
        "{label}: latest"
    );
}

async fn history_and_cutoffs(
    h: &impl PersistenceHarness,
    owner: Uuid,
    commit: &dyn CommitPort,
    reader: &dyn StreamCheckpointReadPort,
    oracle: &mut Oracle,
) {
    let (a, b, c, d) = (
        Uuid::from_u128(0xc0a),
        Uuid::from_u128(0xc0b),
        Uuid::from_u128(0xc0c),
        Uuid::from_u128(0xc0d),
    );
    // A1, B1, A2, then one atomic batch B2 + C1.
    for committed in [
        batch(owner, 301, &[(a, 0, 1)]),
        batch(owner, 302, &[(b, 0, 1)]),
        batch(owner, 303, &[(a, 1, 1)]),
        batch(owner, 304, &[(b, 1, 1), (c, 0, 1)]),
    ] {
        let receipt = commit.commit(committed.clone()).await.expect("history");
        oracle.record(&committed, &receipt);
    }
    // Past boundary: after A2 only A (version 2) and B (version 1) exist.
    let after_a2 = oracle.positions[2].0;
    let past = reader
        .read_stream_tails(Some(after_a2))
        .await
        .expect("past boundary");
    assert_eq!(past.position, after_a2);
    assert_eq!(past.tails.len(), 2, "later streams must not appear");
    assert_eq!(
        past.tails.iter().map(|t| t.version).collect::<Vec<_>>(),
        {
            let mut by_id = [(a, 2), (b, 1)];
            by_id.sort_by_key(|(id, _)| *id.as_bytes());
            by_id.map(|(_, v)| v).to_vec()
        },
        "past boundary versions"
    );
    assert_every_cutoff(reader, oracle, "history").await;

    // A rolled-back commit may burn a position; the gap must not become a boundary.
    let rolled_back = batch(owner, 305, &[(d, 0, 1)]);
    h.fail_next_commit_at(CommitStage::TransactionCommit).await;
    commit
        .commit(rolled_back)
        .await
        .expect_err("faulted commit must fail");
    let committed = batch(owner, 306, &[(d, 0, 1)]);
    let receipt = commit.commit(committed.clone()).await.expect("after gap");
    oracle.record(&committed, &receipt);
    assert_every_cutoff(reader, oracle, "after rollback").await;
}

/// A two-stream batch in flight is seen entirely or not at all.
async fn concurrent_batch(
    h: &impl PersistenceHarness,
    owner: Uuid,
    commit: Arc<dyn CommitPort>,
    reader: Arc<dyn StreamCheckpointReadPort>,
    oracle: &Oracle,
) {
    let (e, f) = (Uuid::from_u128(0xc0e), Uuid::from_u128(0xc0f));
    let held_batch = batch(owner, 307, &[(e, 0, 1), (f, 0, 1)]);
    let before = oracle.clone();
    let hold = h.hold_next_commit_at(CommitStage::AfterFirstEvent).await;
    let writer_batch = held_batch.clone();
    let held = tokio::spawn(async move { commit.commit(writer_batch).await });
    tokio::time::timeout(Duration::from_secs(5), hold.wait_held())
        .await
        .expect("writer must be held in flight");

    let latest_reader = Arc::clone(&reader);
    let mut latest = tokio::spawn(async move { latest_reader.read_stream_tails(None).await });
    let past_position = before.latest();
    let past_reader = Arc::clone(&reader);
    let mut past =
        tokio::spawn(async move { past_reader.read_stream_tails(Some(past_position)).await });
    // A backend may answer from the pre-commit snapshot or wait behind the writer.
    let early_latest = tokio::time::timeout(Duration::from_millis(200), &mut latest)
        .await
        .ok();
    let early_past = tokio::time::timeout(Duration::from_millis(200), &mut past)
        .await
        .ok();
    assert!(!held.is_finished(), "writer escaped hold");
    hold.release();
    let receipt = held.await.expect("held task").expect("held commit");
    let mut after = before.clone();
    after.record(&held_batch, &receipt);

    let latest = match early_latest {
        Some(result) => result,
        None => latest.await,
    }
    .expect("latest task")
    .expect("latest read");
    assert!(
        latest == before.read_at(before.latest()) || latest == after.read_at(after.latest()),
        "a read during an atomic batch must see all of it or none of it"
    );
    let past = match early_past {
        Some(result) => result,
        None => past.await,
    }
    .expect("past task")
    .expect("past read");
    assert_eq!(
        past,
        before.read_at(past_position),
        "a boundary before the batch is unaffected by it"
    );

    assert_every_cutoff(reader.as_ref(), &after, "after concurrent batch").await;
    assert!(
        !after.is_boundary(receipt.sequence_numbers[0].0),
        "inside the batch there is no boundary"
    );
}
