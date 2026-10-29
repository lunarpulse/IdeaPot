// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stub ExtractionPort that records calls and returns a settable outcome.
//!
//! Does NOT parse PDF or DOCX — that's the real adapter's job. The default
//! outcome is `Unconfirmed { ReadFailed }`, what a header-only test PDF gets
//! from the real adapter; tests switch it with [`StubExtractionPort::set_outcome`]
//! to drive extracted and unconfirmed versions of the same material.

use async_trait::async_trait;
use parking_lot::Mutex;

use crate::input_budget::InputBudget;
use crate::ports::extraction::{ExtractionOutcome, ExtractionPort};
use crate::{ExtractionIssue, InputChannel};

pub struct StubExtractionPort {
    calls: Mutex<Vec<(InputChannel, Vec<u8>)>>,
    outcome: Mutex<ExtractionOutcome>,
}

impl StubExtractionPort {
    pub fn new() -> Self {
        Self::with_outcome(ExtractionOutcome::Unconfirmed {
            reason: ExtractionIssue::ReadFailed,
        })
    }

    pub fn with_outcome(outcome: ExtractionOutcome) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            outcome: Mutex::new(outcome),
        }
    }

    /// Outcome for every later call.
    pub fn set_outcome(&self, outcome: ExtractionOutcome) {
        *self.outcome.lock() = outcome;
    }

    /// Channel and bytes of every call, in order.
    pub fn calls(&self) -> Vec<(InputChannel, Vec<u8>)> {
        self.calls.lock().clone()
    }
}

impl Default for StubExtractionPort {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ExtractionPort for StubExtractionPort {
    async fn extract(
        &self,
        channel: InputChannel,
        bytes: Vec<u8>,
        _budget: &InputBudget,
    ) -> ExtractionOutcome {
        self.calls.lock().push((channel, bytes));
        self.outcome.lock().clone()
    }
}
