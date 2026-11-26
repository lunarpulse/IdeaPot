// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Job progress port — where a long-running job reports the stage it has
//! entered. Job kinds and stages are the closed registry in
//! `ideapot_wire::progress`.
//!
//! A sink never fails the job: losing the requester's access or connection
//! is the delivery side's concern, and the job keeps to its own re-checks.

use async_trait::async_trait;
use ideapot_wire::{JobKindWire, ProgressStageWire};

/// Receives each stage a job enters, in order, after the job's initial
/// authorization has passed.
#[async_trait]
pub trait JobProgress: Send + Sync {
    async fn entered(&self, job: JobKindWire, stage: ProgressStageWire);
}

/// A job run without anyone watching its progress.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoProgress;

#[async_trait]
impl JobProgress for NoProgress {
    async fn entered(&self, _job: JobKindWire, _stage: ProgressStageWire) {}
}

/// Runs after a stage of `job` is reported, with `probe`: the requester's own
/// text of that job (the question, the requested areas, the selected Q&A's
/// questions), or the topic title for a wording suggestion, which has none.
/// The production assembly has none; test kits use it to pace stages.
#[async_trait]
pub trait StageHook: Send + Sync {
    async fn after_stage(&self, job: JobKindWire, stage: ProgressStageWire, probe: &str);
}
