// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::events::*;
use super::state::ConceptState;
use crate::access::TopicAccessFacts;
use crate::topic::ContentRef;
use ideapot_kernel::Uuid;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConceptError {
    /// The author is not a current member of the topic.
    NotMember,
    /// An event of another topic, a number or version out of order, or an
    /// overflow.
    OutOfOrder,
    /// A zero number or version, or a content reference that is not version 1.
    InvalidReference,
    /// More than `MAX_SOURCES` sources, or the same source twice.
    InvalidSources,
    /// The named concept does not exist.
    NoSuchConcept,
    /// The named meaning does not exist under the named concept.
    NoSuchMeaning,
    /// The version the corrector saw is not the current version of the
    /// meaning, relation, link or relation end it names.
    StaleVersion,
    /// A relation of a meaning with itself, whatever the versions.
    SelfRelation,
    /// An active relation already has the same from meaning, to meaning and
    /// type.
    DuplicateRelation,
    /// An active link already has the same meaning and target.
    DuplicateLink,
    /// The named relation does not exist.
    NoSuchRelation,
    /// The named link does not exist.
    NoSuchLink,
    /// The relation or link was retracted and takes no further change.
    Retracted,
}

impl core::fmt::Display for ConceptError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotMember => "not a member of the topic",
            Self::OutOfOrder => "concept event out of order",
            Self::InvalidReference => {
                "numbers and versions must be positive and every body is content version 1"
            }
            Self::InvalidSources => "a meaning lists at most ten different sources",
            Self::NoSuchConcept => "no such concept",
            Self::NoSuchMeaning => "no such meaning",
            Self::StaleVersion => "the record changed since it was read",
            Self::SelfRelation => "a meaning is not related to itself",
            Self::DuplicateRelation => "that relation is already recorded",
            Self::DuplicateLink => "that link is already recorded",
            Self::NoSuchRelation => "no such relation",
            Self::NoSuchLink => "no such link",
            Self::Retracted => "a retracted record takes no further change",
        })
    }
}
impl std::error::Error for ConceptError {}

/// Creates a concept and its first meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateConcept {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub term: ContentRef,
    pub text: ContentRef,
    pub sources: Vec<ConceptSource>,
}

/// Adds a new, independent meaning under the chosen concept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddMeaning {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub concept: u64,
    pub text: ContentRef,
    pub sources: Vec<ConceptSource>,
}

/// Corrects one meaning at the version the corrector saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectMeaning {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub topic_version: u64,
    pub concept: u64,
    pub meaning: u64,
    pub previous_version: u64,
    pub text: ContentRef,
    pub reason: ContentRef,
    pub sources: Vec<ConceptSource>,
}

/// A concept body is always the first version of its own content write
/// (AD-4): the term, the meaning and the reason are each written once.
pub(super) fn positive(reference: &ContentRef) -> bool {
    reference.version == 1
}

/// The source list checks shared by decide and the fold, in the order the
/// application judges a request: at most `MAX_SOURCES`, then per source no
/// zero number or version, and no source twice. A source is named by its kind
/// and its statement number or material, never by the version cited, so one
/// source at two versions is the same source twice.
pub(super) fn check_sources(sources: &[ConceptSource]) -> Result<(), ConceptError> {
    if sources.len() > MAX_SOURCES {
        return Err(ConceptError::InvalidSources);
    }
    let mut seen = BTreeSet::new();
    for source in sources {
        let (zero, name) = match source {
            ConceptSource::ClientStatement { statement, version } => {
                (*statement == 0 || *version == 0, (0u8, *statement as u128))
            }
            ConceptSource::Material {
                material_id,
                version,
            } => (*version == 0, (1u8, material_id.as_u128())),
        };
        if zero {
            return Err(ConceptError::InvalidReference);
        }
        if !seen.insert(name) {
            return Err(ConceptError::InvalidSources);
        }
    }
    Ok(())
}

pub(super) fn member(
    facts: &TopicAccessFacts,
    topic_id: Uuid,
    author: Uuid,
) -> Result<(), ConceptError> {
    if facts.topic_id != topic_id || !facts.members.contains(&author) {
        return Err(ConceptError::NotMember);
    }
    Ok(())
}

pub fn decide_create(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: CreateConcept,
) -> Result<ConceptCreated, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    let event = ConceptCreated {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        concept: state.next_concept().ok_or(ConceptError::OutOfOrder)?,
        meaning: state.next_meaning().ok_or(ConceptError::OutOfOrder)?,
        version: 1,
        term: command.term,
        text: command.text,
        author: command.author,
        sources: command.sources,
    };
    super::state::check_created(&event)?;
    Ok(event)
}

pub fn decide_add_meaning(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: AddMeaning,
) -> Result<MeaningAdded, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    state
        .concept(command.concept)
        .ok_or(ConceptError::NoSuchConcept)?;
    let event = MeaningAdded {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        concept: command.concept,
        meaning: state.next_meaning().ok_or(ConceptError::OutOfOrder)?,
        version: 1,
        text: command.text,
        author: command.author,
        sources: command.sources,
    };
    super::state::check_added(&event)?;
    Ok(event)
}

pub fn decide_correct_meaning(
    state: &ConceptState,
    facts: &TopicAccessFacts,
    command: CorrectMeaning,
) -> Result<MeaningCorrected, ConceptError> {
    member(facts, command.topic_id, command.author)?;
    state
        .concept(command.concept)
        .ok_or(ConceptError::NoSuchConcept)?;
    let record = state
        .meaning(command.concept, command.meaning)
        .ok_or(ConceptError::NoSuchMeaning)?;
    if record.current.version != command.previous_version {
        return Err(ConceptError::StaleVersion);
    }
    let event = MeaningCorrected {
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        concept: command.concept,
        meaning: command.meaning,
        previous_version: command.previous_version,
        version: command
            .previous_version
            .checked_add(1)
            .ok_or(ConceptError::OutOfOrder)?,
        text: command.text,
        reason: command.reason,
        author: command.author,
        sources: command.sources,
    };
    super::state::check_corrected(&event)?;
    Ok(event)
}
