// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Generated artifacts (S-10): any current topic member generates one draft
//! of a chosen kind (PRD, UX, Architecture, Epic or Story) from the topic's
//! current official content and reads the drafts with their per-section
//! lineage. A draft is never official content, an agreement or a
//! verification.
//!
//! Each topic has one generated-artifact stream shared by every kind; a draft
//! is identified by `(kind, version)` and the versions count per kind, so the
//! number alone never names a draft. The command is judged on one
//! `workbench_snapshot` (the official record, its premise chain, the
//! common-visible evidence and the open points all come from it), renders a
//! deterministic template and commits, in one batch, the body (`ContentWrite`),
//! one `DraftGenerated` event carrying the body reference and the lineage,
//! and the receipt. It declares the topic, official and generated streams and
//! every source stream it used, and the topic-wide snapshot guard, so a new
//! public objection, material or member change after the judgement is a
//! `Conflict`. The read takes one snapshot, recomputes the lineage of the
//! current snapshot with the same collector (no body read) and shows a
//! stored draft as current, review needed or unavailable.
mod commands;
mod context;
mod digest;
mod handoff;
mod impact;
mod judge;
mod kind;
mod read;
mod render;
mod revise;

pub use commands::generate_artifact;
pub(crate) use handoff::{DraftStanding, GeneratedInputs};
pub(crate) use impact::{cause_sentence, derive, for_review, DraftImpact, DraftKey, ReviewDrafts};
pub(crate) use read::section_heading;
pub use read::ArtifactService;
pub use revise::{mark_artifact_official, update_artifact};

use super::workbench::WorkbenchError;
use crate::{
    ClockPort, CommitPort, ContentStorePort, DomainEvent, GeneratedArtifactState, IdPort,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::artifact::generated::{self, generated_artifact_stream_id};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

const SERVICE: &str = "artifact_generated";
const COMMAND_TYPE: &str = "GenerateArtifact";
const UPDATE_COMMAND_TYPE: &str = "UpdateArtifact";
const MARK_COMMAND_TYPE: &str = "MarkArtifactOfficial";
/// Part of the request digest, so a future digest layout cannot collide.
const DIGEST_VERSION: &str = "artifact-generate-v1";
const UPDATE_DIGEST_VERSION: &str = "artifact-update-v1";
const MARK_DIGEST_VERSION: &str = "artifact-mark-v1";
const NOT_HUMAN: &str = "Only a person can generate an artifact draft.";
const KIND_MESSAGES: [&str; 3] = [
    "Choose the kind of artifact to generate.",
    "Remove control characters from the artifact kind.",
    "Choose PRD, UX, Architecture, Epic or Story.",
];

/// The ports a generation commits and reads through: the topic command ports
/// plus the content store the official bodies are read from.
#[derive(Clone, Copy)]
pub struct ArtifactPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub content: &'a dyn ContentStorePort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// Generates one draft of `kind` (`prd`, `ux`, `architecture`, `epic` or
/// `story`) from the current official content. `topic_version`,
/// `official_version` and `generated_version` are the versions the member read
/// (`ArtifactsWire::topic_version`, `official_stream_version` and
/// `generated_version`); a stale one is a `Conflict`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateArtifactRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub kind: String,
    pub topic_version: u64,
    pub official_version: u64,
    pub generated_version: u64,
}

/// Receipt of a generation: the draft's number; the cursor is filled from the
/// commit receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerateArtifactReceipt {
    pub version: u64,
    pub cursor: String,
}

/// Updates the newest draft of `kind`: the parts the current input reaches
/// are rendered again and every other part is kept byte for byte. The request
/// names neither parts nor causes; the server judges them on its snapshot.
/// `base_version` is the newest draft of `kind` the member read and the other
/// three versions are the ones a generation declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateArtifactRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub kind: String,
    pub base_version: u64,
    pub topic_version: u64,
    pub official_version: u64,
    pub generated_version: u64,
}

/// Receipt of an update: the new draft's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateArtifactReceipt {
    pub version: u64,
    pub cursor: String,
}

/// Marks one exact draft (`kind` and `version`) as an official artifact. A
/// current related member who reviewed it says so; the mark is not a
/// decision, an agreement or a verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkArtifactRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub kind: String,
    pub version: u64,
    pub topic_version: u64,
    pub official_version: u64,
    pub generated_version: u64,
}

/// Receipt of a mark: the marked draft's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkArtifactReceipt {
    pub version: u64,
    pub cursor: String,
}

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    version: u64,
}

/// The generated-artifact stream of the snapshot's topic, folded in ledger
/// order from the snapshot the caller already took.
fn fold_generated(snapshot: &WorkbenchSnapshot) -> Result<GeneratedArtifactState, WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = generated_artifact_stream_id(topic_id);
    let mut state = GeneratedArtifactState::default();
    for recorded in &snapshot.events {
        if let DomainEvent::GeneratedArtifact(event) = &recorded.event {
            if recorded.header.stream_id == stream_id && event.topic_id() == topic_id {
                generated::evolve(&mut state, recorded.header.event_id, event)
                    .map_err(|_| WorkbenchError::Unavailable)?;
            }
        }
    }
    Ok(state)
}
