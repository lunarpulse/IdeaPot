// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Links from a meaning to an existing claim, decision wording, official
//! record or client statement (S-06). A link is a human-recorded context: it
//! names the exact version of the meaning and the exact version of the target
//! the member chose, an optional condition and the sources the member chose.
//! It never grants the target evidence, changes a claim's state, agrees or
//! verifies anything, and a later change of the target never moves the
//! recorded version. A link has its own internal id and versions; a
//! correction replaces the whole value with a reason, a retraction closes it
//! with a reason, and nothing earlier is overwritten.

use super::decide::{check_sources, member, positive, ConceptError};
use super::events::ConceptSource;
use super::relation::{check_current_end, check_end, check_optional_ref, MeaningEnd, Retraction};
use super::state::ConceptState;
use crate::access::TopicAccessFacts;
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// What a link points at, with the version of it the member chose. The four
/// target kinds are distinct identities: a claim's review version, a decision
/// wording version, an official version (with the wording version and topic
/// version of that record) and a client statement's wording version never
/// stand in for one another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LinkTarget {
    /// A claim of the topic at its review version.
    Claim { claim_id: Uuid, version: u64 },
    /// The topic's decision at a wording version.
    Decision { wording_version: u64 },
    /// The topic's official record at an official version, with the wording
    /// version it made official and the topic version it was recorded at.
    Official {
        official_version: u64,
        wording_version: u64,
        topic_version: u64,
    },
    /// A client statement at its wording version.
    Statement { statement: u64, version: u64 },
}

/// What a link target is, apart from its version: the part that makes two
/// links to the same thing a duplicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LinkTargetIdentity {
    Claim(Uuid),
    Decision,
    Official,
    Statement(u64),
}

impl LinkTarget {
    pub fn identity(&self) -> LinkTargetIdentity {
        match self {
            Self::Claim { claim_id, .. } => LinkTargetIdentity::Claim(*claim_id),
            Self::Decision { .. } => LinkTargetIdentity::Decision,
            Self::Official { .. } => LinkTargetIdentity::Official,
            Self::Statement { statement, .. } => LinkTargetIdentity::Statement(*statement),
        }
    }

    fn valid(&self) -> bool {
        match self {
            Self::Claim { claim_id, version } => !claim_id.is_nil() && *version != 0,
            Self::Decision { wording_version } => *wording_version != 0,
            Self::Official {
                official_version,
                wording_version,
                topic_version,
            } => *official_version != 0 && *wording_version != 0 && *topic_version != 0,
            Self::Statement { statement, version } => *statement != 0 && *version != 0,
        }
    }
}

impl CanonicalEncode for LinkTarget {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Claim { claim_id, version } => {
                enc.field("claim_id", claim_id);
                enc.field("kind", "Claim");
                enc.field("version", version);
            }
            Self::Decision { wording_version } => {
                enc.field("kind", "Decision");
                enc.field("wording_version", wording_version);
            }
            Self::Official {
                official_version,
                wording_version,
                topic_version,
            } => {
                enc.field("kind", "Official");
                enc.field("official_version", official_version);
                enc.field("topic_version", topic_version);
                enc.field("wording_version", wording_version);
            }
            Self::Statement { statement, version } => {
                enc.field("kind", "Statement");
                enc.field("statement", statement);
                enc.field("version", version);
            }
        }
        enc.finish_map();
    }
}

/// A member linked a meaning (at an exact version) to a target (at an exact
/// version).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningLinkRecorded {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub link_id: Uuid,
    /// Always 1.
    pub version: u64,
    pub meaning: MeaningEnd,
    pub target: LinkTarget,
    pub condition: Option<ContentRef>,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
}

impl CanonicalEncode for MeaningLinkRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("condition", &self.condition);
        enc.field("event_type", "MeaningLinkRecorded");
        enc.field("link_id", &self.link_id);
        enc.field("meaning", &self.meaning);
        enc.field("sources", &self.sources);
        enc.field("target", &self.target);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A member replaced the whole value of a link at the version they saw, with
/// a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningLinkCorrected {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub link_id: Uuid,
    pub previous_version: u64,
    pub version: u64,
    pub meaning: MeaningEnd,
    pub target: LinkTarget,
    pub condition: Option<ContentRef>,
    pub reason: ContentRef,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
}

impl CanonicalEncode for MeaningLinkCorrected {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("condition", &self.condition);
        enc.field("event_type", "MeaningLinkCorrected");
        enc.field("link_id", &self.link_id);
        enc.field("meaning", &self.meaning);
        enc.field("previous_version", &self.previous_version);
        enc.field("reason", &self.reason);
        enc.field("sources", &self.sources);
        enc.field("target", &self.target);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A member retracted a link at the version they saw, with a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningLinkRetracted {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub link_id: Uuid,
    pub previous_version: u64,
    pub reason: ContentRef,
    pub author: Uuid,
}

impl CanonicalEncode for MeaningLinkRetracted {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("event_type", "MeaningLinkRetracted");
        enc.field("link_id", &self.link_id);
        enc.field("previous_version", &self.previous_version);
        enc.field("reason", &self.reason);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// One version of a link with the header event id it was recorded by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkVersion {
    pub event_id: Uuid,
    pub version: u64,
    pub meaning: MeaningEnd,
    pub target: LinkTarget,
    pub condition: Option<ContentRef>,
    /// `None` for the first version; every correction has one.
    pub reason: Option<ContentRef>,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
    pub topic_version: u64,
}

/// One link: its newest version, every earlier one (oldest first) and its
/// retraction, if any. Invariant the snapshot hashes rely on: any change of
/// content always bumps `current.version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRecord {
    pub link_id: Uuid,
    pub earlier: Vec<LinkVersion>,
    pub current: LinkVersion,
    pub retracted: Option<Retraction>,
}

impl LinkRecord {
    /// Every version, oldest first, ending with the current one.
    pub fn versions(&self) -> impl Iterator<Item = &LinkVersion> {
        self.earlier.iter().chain(std::iter::once(&self.current))
    }

    /// Who first recorded the link.
    pub fn created_by(&self) -> Uuid {
        self.earlier.first().unwrap_or(&self.current).author
    }

    pub fn is_active(&self) -> bool {
        self.retracted.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordLink {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    /// The new link's internal id, minted by the caller.
    pub link_id: Uuid,
    pub meaning: MeaningEnd,
    pub target: LinkTarget,
    pub condition: Option<ContentRef>,
    pub sources: Vec<ConceptSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectLink {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub link_id: Uuid,
    pub previous_version: u64,
    pub meaning: MeaningEnd,
    pub target: LinkTarget,
    pub condition: Option<ContentRef>,
    pub reason: ContentRef,
    pub sources: Vec<ConceptSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetractLink {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub link_id: Uuid,
    pub previous_version: u64,
    pub reason: ContentRef,
}

fn check_shape(
    topic_version: u64,
    meaning: &MeaningEnd,
    target: &LinkTarget,
    condition: &Option<ContentRef>,
    sources: &[ConceptSource],
) -> Result<(), ConceptError> {
    if topic_version == 0 || !target.valid() {
        return Err(ConceptError::InvalidReference);
    }
    check_end(meaning)?;
    check_optional_ref(condition)?;
    check_sources(sources)
}

pub(super) fn check_recorded(
    state: &ConceptState,
    event: &MeaningLinkRecorded,
) -> Result<(), ConceptError> {
    if event.link_id.is_nil() || event.version != 1 {
        return Err(ConceptError::InvalidReference);
    }
    check_shape(
        event.topic_version,
        &event.meaning,
        &event.target,
        &event.condition,
        &event.sources,
    )?;
    if state.link(event.link_id).is_some() {
        return Err(ConceptError::OutOfOrder);
    }
    check_current_end(state, &event.meaning)?;
    if state.link_key_taken(event.meaning.meaning, event.target.identity(), None) {
        return Err(ConceptError::DuplicateLink);
    }
    Ok(())
}

pub(super) fn check_corrected(
    state: &ConceptState,
    event: &MeaningLinkCorrected,
) -> Result<(), ConceptError> {
    if event.link_id.is_nil()
        || event.previous_version == 0
        || event.version == 0
        || !positive(&event.reason)
    {
        return Err(ConceptError::InvalidReference);
    }
    check_shape(
        event.topic_version,
        &event.meaning,
        &event.target,
        &event.condition,
        &event.sources,
    )?;
    if event.previous_version.checked_add(1) != Some(event.version) {
        return Err(ConceptError::OutOfOrder);
    }
    let record = state.link(event.link_id).ok_or(ConceptError::NoSuchLink)?;
    if record.retracted.is_some() {
        return Err(ConceptError::Retracted);
    }
    if record.current.version != event.previous_version {
        return Err(ConceptError::StaleVersion);
    }
    check_current_end(state, &event.meaning)?;
    if state.link_key_taken(
        event.meaning.meaning,
        event.target.identity(),
        Some(event.link_id),
    ) {
        return Err(ConceptError::DuplicateLink);
    }
    Ok(())
}

pub(super) fn check_retracted(
    state: &ConceptState,
    event: &MeaningLinkRetracted,
) -> Result<(), ConceptError> {
    if event.link_id.is_nil()
        || event.previous_version == 0
        || event.topic_version == 0
        || !positive(&event.reason)
    {
        return Err(ConceptError::InvalidReference);
    }
    let record = state.link(event.link_id).ok_or(ConceptError::NoSuchLink)?;
    if record.retracted.is_some() {
        return Err(ConceptError::Retracted);
    }
    if record.current.version != event.previous_version {
        return Err(ConceptError::StaleVersion);
    }
    Ok(())
}

pub fn decide_record_link(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: RecordLink,
) -> Result<MeaningLinkRecorded, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    let event = MeaningLinkRecorded {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        link_id: command.link_id,
        version: 1,
        meaning: command.meaning,
        target: command.target,
        condition: command.condition,
        author: command.author,
        sources: command.sources,
    };
    check_recorded(state, &event)?;
    Ok(event)
}

pub fn decide_correct_link(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: CorrectLink,
) -> Result<MeaningLinkCorrected, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    let event = MeaningLinkCorrected {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        link_id: command.link_id,
        previous_version: command.previous_version,
        version: command
            .previous_version
            .checked_add(1)
            .ok_or(ConceptError::OutOfOrder)?,
        meaning: command.meaning,
        target: command.target,
        condition: command.condition,
        reason: command.reason,
        author: command.author,
        sources: command.sources,
    };
    check_corrected(state, &event)?;
    Ok(event)
}

pub fn decide_retract_link(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: RetractLink,
) -> Result<MeaningLinkRetracted, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    let event = MeaningLinkRetracted {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        link_id: command.link_id,
        previous_version: command.previous_version,
        reason: command.reason,
        author: command.author,
    };
    check_retracted(state, &event)?;
    Ok(event)
}

pub(super) fn apply_recorded(
    state: &mut ConceptState,
    event_id: Uuid,
    event: &MeaningLinkRecorded,
) {
    state.links.push(LinkRecord {
        link_id: event.link_id,
        earlier: Vec::new(),
        current: LinkVersion {
            event_id,
            version: 1,
            meaning: event.meaning,
            target: event.target,
            condition: event.condition.clone(),
            reason: None,
            author: event.author,
            sources: event.sources.clone(),
            topic_version: event.topic_version,
        },
        retracted: None,
    });
}

pub(super) fn apply_corrected(
    state: &mut ConceptState,
    event_id: Uuid,
    event: &MeaningLinkCorrected,
) {
    if let Some(record) = state
        .links
        .iter_mut()
        .find(|record| record.link_id == event.link_id)
    {
        let replaced = std::mem::replace(
            &mut record.current,
            LinkVersion {
                event_id,
                version: event.version,
                meaning: event.meaning,
                target: event.target,
                condition: event.condition.clone(),
                reason: Some(event.reason.clone()),
                author: event.author,
                sources: event.sources.clone(),
                topic_version: event.topic_version,
            },
        );
        record.earlier.push(replaced);
    }
}

pub(super) fn apply_retracted(
    state: &mut ConceptState,
    event_id: Uuid,
    event: &MeaningLinkRetracted,
) {
    if let Some(record) = state
        .links
        .iter_mut()
        .find(|record| record.link_id == event.link_id)
    {
        record.retracted = Some(Retraction {
            event_id,
            version: event.previous_version,
            reason: event.reason.clone(),
            author: event.author,
            topic_version: event.topic_version,
        });
    }
}
