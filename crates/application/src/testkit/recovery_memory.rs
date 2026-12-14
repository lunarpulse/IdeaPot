// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-memory recovery record (13.18) with fault injection for tests.

use async_trait::async_trait;
use ideapot_domain::recovery::{RecordHead, RecoveryEffect, Segment};
use ideapot_kernel::Uuid;
use parking_lot::Mutex;

use crate::ports::{RecoveryRecordError, RecoveryRecordPort};

#[derive(Default)]
struct State {
    segments: Vec<Segment>,
    /// Remaining appends to fail, with the error to return.
    failing_appends: Option<(usize, RecoveryRecordError)>,
    head_failing: bool,
}

#[derive(Default)]
pub struct MemoryRecoveryRecord {
    state: Mutex<State>,
}

impl MemoryRecoveryRecord {
    /// The next `n` appends fail with `error` and store nothing.
    pub fn fail_next_appends(&self, n: usize, error: RecoveryRecordError) {
        self.state.lock().failing_appends = (n > 0).then_some((n, error));
    }

    /// `head` and `read_all` fail with `Unavailable` until [`Self::heal_head`].
    pub fn fail_head(&self) {
        self.state.lock().head_failing = true;
    }

    pub fn heal_head(&self) {
        self.state.lock().head_failing = false;
    }

    /// Flips a bit of the stored digest of segment `index`, so reads report `Corrupt`.
    pub fn corrupt_segment(&self, index: usize) {
        self.state.lock().segments[index].digest[0] ^= 0x01;
    }

    /// Every effect appended so far, in order, across all segments.
    pub fn appended_effects(&self) -> Vec<RecoveryEffect> {
        self.state
            .lock()
            .segments
            .iter()
            .flat_map(|segment| segment.effects.iter().cloned())
            .collect()
    }

    /// Stored segments, genesis first (including any corruption injected).
    pub fn segments(&self) -> Vec<Segment> {
        self.state.lock().segments.clone()
    }
}

fn checked_head(segments: &[Segment]) -> Result<Option<RecordHead>, RecoveryRecordError> {
    match segments.last() {
        None => Ok(None),
        Some(last) if last.digest_is_valid() => Ok(Some(last.head())),
        Some(last) => Err(RecoveryRecordError::Corrupt(format!(
            "segment {} digest mismatch",
            last.sequence
        ))),
    }
}

#[async_trait]
impl RecoveryRecordPort for MemoryRecoveryRecord {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        let mut state = self.state.lock();
        if !state.segments.is_empty() {
            return Err(RecoveryRecordError::Rejected(
                "record already exists".into(),
            ));
        }
        state.segments.push(Segment::genesis(installation_id));
        Ok(state.segments[0].head())
    }

    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        let mut state = self.state.lock();
        if let Some((remaining, error)) = state.failing_appends.take() {
            if remaining > 1 {
                state.failing_appends = Some((remaining - 1, error.clone()));
            }
            return Err(error);
        }
        let Some(last) = state.segments.last() else {
            return Err(RecoveryRecordError::Rejected(
                "record not initialised".into(),
            ));
        };
        let next = last.next(effects.to_vec());
        state.segments.push(next);
        // Read back from the stored state, as a real store must.
        checked_head(&state.segments)?
            .ok_or_else(|| RecoveryRecordError::Unavailable("read-back found no head".into()))
    }

    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        let state = self.state.lock();
        if state.head_failing {
            return Err(RecoveryRecordError::Unavailable(
                "injected head failure".into(),
            ));
        }
        checked_head(&state.segments)
    }

    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        let state = self.state.lock();
        if state.head_failing {
            return Err(RecoveryRecordError::Unavailable(
                "injected read failure".into(),
            ));
        }
        if let Some(bad) = state.segments.iter().find(|s| !s.digest_is_valid()) {
            return Err(RecoveryRecordError::Corrupt(format!(
                "segment {} digest mismatch",
                bad.sequence
            )));
        }
        Ok(state.segments.clone())
    }
}
