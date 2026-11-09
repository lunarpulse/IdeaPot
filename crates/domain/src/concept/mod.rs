// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Concepts and their independent meanings (S-06): the terms a topic's
//! members use and what each member means by them, with where each meaning
//! comes from and how it was corrected.
//!
//! Every concept fact of one topic lives on that topic's own concept stream
//! (`concept_stream_id`), never on the topic stream: recording a concept or a
//! meaning never moves the topic version, the agreement or the official
//! content. Concept numbers and meaning numbers each count from 1 in
//! concept-stream order and are never reused, apart from each other; a
//! meaning number is unique in the topic and belongs to the one concept it
//! was added under. `(concept, meaning, version)` is the exact target of a
//! correction.
//!
//! A meaning is independent: two members' meanings of one term, or of the
//! same spelling in two concepts, are never merged, ranked or compared by
//! text. A correction adds the next version of the same meaning with the
//! corrector and a reason; the earlier versions, their author and their
//! sources stay. Recording a meaning is not agreement or verification.
//!
//! The term, the meaning and the reason are shared topic content a member
//! writes and saves on purpose (AD-4: each is a `ContentRef` of its own, no
//! text in the event). A source is an optional internal reference (a client
//! statement number and version, or a material and its version); every
//! version records its own full, explicit list, so a private source is never
//! copied from an earlier version implicitly.
//!
//! A relation is a directed, typed (`DependsOn`, `Disputes`, `RelatedTo`)
//! record from one meaning at an exact version to another, with an optional
//! human-written condition (context, never a fact) and the same explicit
//! sources; a link ties a meaning at an exact version to a claim, a decision
//! wording, the official record or a client statement at the version the
//! member chose. Relations and links have their own versions: a correction
//! replaces the whole value with a reason, a retraction closes it with a
//! reason, and no earlier version is overwritten. Nothing is inferred,
//! reversed or followed transitively, and a link neither gives the target
//! evidence nor changes its state.

mod decide;
mod events;
mod link;
mod relation;
mod state;

pub use decide::*;
pub use events::*;
pub use link::*;
pub use relation::*;
pub use state::*;
