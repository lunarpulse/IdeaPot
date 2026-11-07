// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Generated artifacts: deterministic drafts a topic member generates from the
//! topic's current official content (S-10), each tied to the official record,
//! the premises, the evidence and the open points it was built from.
//!
//! Every generated draft of one topic lives on that topic's own stream
//! (`generated_artifact_stream_id`), never on the imported-artifact streams
//! and never on the topic stream: generating never moves the topic version,
//! the agreement, the official content or any import. Draft numbers count
//! from 1 per kind in stream order and share nothing with imported artifact
//! versions. A draft is always a draft: it is neither the official content, a
//! person's agreement nor a verification of any fact. The body is a
//! `ContentRef` (AD-4); the event holds the per-section lineage by id, state
//! and version and never a body or a person's name.

mod decide;
mod events;
mod state;

pub use decide::*;
pub use events::*;
pub use state::*;
