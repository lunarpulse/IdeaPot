// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Directed relations between two meanings (S-06): a member records that one
//! meaning depends on, disputes or is related to another, with an optional
//! human-written condition and the sources the member chose. A relation has
//! its own number and versions; a correction replaces the whole value with a
//! reason, a retraction closes it with a reason, and nothing earlier is ever
//! overwritten. The condition is context a person wrote, never a fact, an
//! agreement or a verification, and nothing here is inferred, reversed or
//! followed transitively.

use super::decide::{check_sources, member, positive, ConceptError};
use super::events::ConceptSource;
use super::state::ConceptState;
use crate::access::TopicAccessFacts;
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// One end of a relation or the origin of a link: a meaning of a concept at
/// the exact version the member chose. A later correction of the meaning never
/// moves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MeaningEnd {
    pub concept: u64,
    pub meaning: u64,
    pub version: u64,
}

impl CanonicalEncode for MeaningEnd {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("concept", &self.concept);
        enc.field("meaning", &self.meaning);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// The closed set of relation types. The direction is always explicit: the
/// relation runs from its first end to its second and has no reverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RelationType {
    /// The first meaning depends on the second.
    DependsOn,
    /// The first meaning disagrees with the second.
    Disputes,
    /// The first meaning is recorded as related to the second.
    RelatedTo,
}

impl CanonicalEncode for RelationType {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::DependsOn => "DependsOn",
            Self::Disputes => "Disputes",
            Self::RelatedTo => "RelatedTo",
        });
    }
}

/// A member recorded a directed relation. `condition` is optional context
/// (never a fact); `sources` is the explicit list of the first version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationRecorded {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub relation: u64,
    /// Always 1.
    pub version: u64,
    pub from: MeaningEnd,
    pub to: MeaningEnd,
    pub relation_type: RelationType,
    pub condition: Option<ContentRef>,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
}

impl CanonicalEncode for RelationRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("condition", &self.condition);
        enc.field("event_type", "RelationRecorded");
        enc.field("from", &self.from);
        enc.field("relation", &self.relation);
        enc.field("relation_type", &self.relation_type);
        enc.field("sources", &self.sources);
        enc.field("to", &self.to);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A member replaced the whole value of a relation at the version they saw,
/// with a reason. Earlier versions stay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationCorrected {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub relation: u64,
    pub previous_version: u64,
    pub version: u64,
    pub from: MeaningEnd,
    pub to: MeaningEnd,
    pub relation_type: RelationType,
    pub condition: Option<ContentRef>,
    pub reason: ContentRef,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
}

impl CanonicalEncode for RelationCorrected {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("condition", &self.condition);
        enc.field("event_type", "RelationCorrected");
        enc.field("from", &self.from);
        enc.field("previous_version", &self.previous_version);
        enc.field("reason", &self.reason);
        enc.field("relation", &self.relation);
        enc.field("relation_type", &self.relation_type);
        enc.field("sources", &self.sources);
        enc.field("to", &self.to);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A member retracted a relation at the version they saw, with a reason. The
/// relation and every version of it stay as history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationRetracted {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub relation: u64,
    pub previous_version: u64,
    pub reason: ContentRef,
    pub author: Uuid,
}

impl CanonicalEncode for RelationRetracted {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("event_type", "RelationRetracted");
        enc.field("previous_version", &self.previous_version);
        enc.field("reason", &self.reason);
        enc.field("relation", &self.relation);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// One version of a relation with the header event id it was recorded by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationVersion {
    pub event_id: Uuid,
    pub version: u64,
    pub from: MeaningEnd,
    pub to: MeaningEnd,
    pub relation_type: RelationType,
    pub condition: Option<ContentRef>,
    /// `None` for the first version; every correction has one.
    pub reason: Option<ContentRef>,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
    pub topic_version: u64,
}

/// The retraction that closed a relation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retraction {
    pub event_id: Uuid,
    /// The version the retraction closed.
    pub version: u64,
    pub reason: ContentRef,
    pub author: Uuid,
    pub topic_version: u64,
}

/// One relation: its newest version, every earlier one (oldest first) and its
/// retraction, if any. Invariant the snapshot hashes rely on: any change of
/// content always bumps `current.version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationRecord {
    pub relation: u64,
    pub earlier: Vec<RelationVersion>,
    pub current: RelationVersion,
    pub retracted: Option<Retraction>,
}

impl RelationRecord {
    /// Every version, oldest first, ending with the current one.
    pub fn versions(&self) -> impl Iterator<Item = &RelationVersion> {
        self.earlier.iter().chain(std::iter::once(&self.current))
    }

    /// Who first recorded the relation.
    pub fn created_by(&self) -> Uuid {
        self.earlier.first().unwrap_or(&self.current).author
    }

    pub fn is_active(&self) -> bool {
        self.retracted.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordRelation {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub from: MeaningEnd,
    pub to: MeaningEnd,
    pub relation_type: RelationType,
    pub condition: Option<ContentRef>,
    pub sources: Vec<ConceptSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectRelation {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub relation: u64,
    pub previous_version: u64,
    pub from: MeaningEnd,
    pub to: MeaningEnd,
    pub relation_type: RelationType,
    pub condition: Option<ContentRef>,
    pub reason: ContentRef,
    pub sources: Vec<ConceptSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetractRelation {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub relation: u64,
    pub previous_version: u64,
    pub reason: ContentRef,
}

/// A meaning end must be a real, positive reference.
pub(super) fn check_end(end: &MeaningEnd) -> Result<(), ConceptError> {
    if end.concept == 0 || end.meaning == 0 || end.version == 0 {
        return Err(ConceptError::InvalidReference);
    }
    Ok(())
}

/// The end must name an existing meaning of its own concept at that
/// meaning's current version; a different version is stale, never rebased.
pub(super) fn check_current_end(
    state: &ConceptState,
    end: &MeaningEnd,
) -> Result<(), ConceptError> {
    state
        .concept(end.concept)
        .ok_or(ConceptError::NoSuchConcept)?;
    let record = state
        .meaning(end.concept, end.meaning)
        .ok_or(ConceptError::NoSuchMeaning)?;
    if record.current.version != end.version {
        return Err(ConceptError::StaleVersion);
    }
    Ok(())
}

pub(super) fn check_optional_ref(reference: &Option<ContentRef>) -> Result<(), ConceptError> {
    if reference
        .as_ref()
        .is_some_and(|reference| !positive(reference))
    {
        return Err(ConceptError::InvalidReference);
    }
    Ok(())
}

fn check_shape(
    topic_version: u64,
    from: &MeaningEnd,
    to: &MeaningEnd,
    condition: &Option<ContentRef>,
    sources: &[ConceptSource],
) -> Result<(), ConceptError> {
    if topic_version == 0 {
        return Err(ConceptError::InvalidReference);
    }
    check_end(from)?;
    check_end(to)?;
    check_optional_ref(condition)?;
    // A meaning is never related to itself, whatever the versions.
    if from.meaning == to.meaning {
        return Err(ConceptError::SelfRelation);
    }
    check_sources(sources)
}

pub(super) fn check_recorded(
    state: &ConceptState,
    event: &RelationRecorded,
) -> Result<(), ConceptError> {
    if event.relation == 0 || event.version != 1 {
        return Err(ConceptError::InvalidReference);
    }
    check_shape(
        event.topic_version,
        &event.from,
        &event.to,
        &event.condition,
        &event.sources,
    )?;
    if state.next_relation() != Some(event.relation) {
        return Err(ConceptError::OutOfOrder);
    }
    check_current_end(state, &event.from)?;
    check_current_end(state, &event.to)?;
    if state.relation_key_taken(
        event.from.meaning,
        event.to.meaning,
        event.relation_type,
        None,
    ) {
        return Err(ConceptError::DuplicateRelation);
    }
    Ok(())
}

pub(super) fn check_corrected(
    state: &ConceptState,
    event: &RelationCorrected,
) -> Result<(), ConceptError> {
    if event.relation == 0 || event.previous_version == 0 || event.version == 0 {
        return Err(ConceptError::InvalidReference);
    }
    if !positive(&event.reason) {
        return Err(ConceptError::InvalidReference);
    }
    check_shape(
        event.topic_version,
        &event.from,
        &event.to,
        &event.condition,
        &event.sources,
    )?;
    if event.previous_version.checked_add(1) != Some(event.version) {
        return Err(ConceptError::OutOfOrder);
    }
    let record = state
        .relation(event.relation)
        .ok_or(ConceptError::NoSuchRelation)?;
    if record.retracted.is_some() {
        return Err(ConceptError::Retracted);
    }
    if record.current.version != event.previous_version {
        return Err(ConceptError::StaleVersion);
    }
    check_current_end(state, &event.from)?;
    check_current_end(state, &event.to)?;
    if state.relation_key_taken(
        event.from.meaning,
        event.to.meaning,
        event.relation_type,
        Some(event.relation),
    ) {
        return Err(ConceptError::DuplicateRelation);
    }
    Ok(())
}

pub(super) fn check_retracted(
    state: &ConceptState,
    event: &RelationRetracted,
) -> Result<(), ConceptError> {
    if event.relation == 0
        || event.previous_version == 0
        || event.topic_version == 0
        || !positive(&event.reason)
    {
        return Err(ConceptError::InvalidReference);
    }
    let record = state
        .relation(event.relation)
        .ok_or(ConceptError::NoSuchRelation)?;
    if record.retracted.is_some() {
        return Err(ConceptError::Retracted);
    }
    if record.current.version != event.previous_version {
        return Err(ConceptError::StaleVersion);
    }
    Ok(())
}

pub fn decide_record_relation(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: RecordRelation,
) -> Result<RelationRecorded, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    let event = RelationRecorded {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        relation: state.next_relation().ok_or(ConceptError::OutOfOrder)?,
        version: 1,
        from: command.from,
        to: command.to,
        relation_type: command.relation_type,
        condition: command.condition,
        author: command.author,
        sources: command.sources,
    };
    check_recorded(state, &event)?;
    Ok(event)
}

pub fn decide_correct_relation(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: CorrectRelation,
) -> Result<RelationCorrected, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    let event = RelationCorrected {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        relation: command.relation,
        previous_version: command.previous_version,
        version: command
            .previous_version
            .checked_add(1)
            .ok_or(ConceptError::OutOfOrder)?,
        from: command.from,
        to: command.to,
        relation_type: command.relation_type,
        condition: command.condition,
        reason: command.reason,
        author: command.author,
        sources: command.sources,
    };
    check_corrected(state, &event)?;
    Ok(event)
}

pub fn decide_retract_relation(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: RetractRelation,
) -> Result<RelationRetracted, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    let event = RelationRetracted {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        relation: command.relation,
        previous_version: command.previous_version,
        reason: command.reason,
        author: command.author,
    };
    check_retracted(state, &event)?;
    Ok(event)
}

/// Applies the validated event to the state.
pub(super) fn apply_recorded(state: &mut ConceptState, event_id: Uuid, event: &RelationRecorded) {
    state.relations.push(RelationRecord {
        relation: event.relation,
        earlier: Vec::new(),
        current: RelationVersion {
            event_id,
            version: 1,
            from: event.from,
            to: event.to,
            relation_type: event.relation_type,
            condition: event.condition.clone(),
            reason: None,
            author: event.author,
            sources: event.sources.clone(),
            topic_version: event.topic_version,
        },
        retracted: None,
    });
}

pub(super) fn apply_corrected(state: &mut ConceptState, event_id: Uuid, event: &RelationCorrected) {
    if let Some(record) = state
        .relations
        .iter_mut()
        .find(|record| record.relation == event.relation)
    {
        let replaced = std::mem::replace(
            &mut record.current,
            RelationVersion {
                event_id,
                version: event.version,
                from: event.from,
                to: event.to,
                relation_type: event.relation_type,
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

pub(super) fn apply_retracted(state: &mut ConceptState, event_id: Uuid, event: &RelationRetracted) {
    if let Some(record) = state
        .relations
        .iter_mut()
        .find(|record| record.relation == event.relation)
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
