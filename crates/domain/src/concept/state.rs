// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::decide::{check_sources, positive, ConceptError};
use super::events::*;
use crate::topic::ContentRef;
use ideapot_kernel::Uuid;

/// One version of a meaning with the header event id it was recorded by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeaningVersion {
    pub event_id: Uuid,
    pub version: u64,
    pub text: ContentRef,
    /// `None` for the first version; every correction has one.
    pub reason: Option<ContentRef>,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
    pub topic_version: u64,
}

/// One meaning: its newest version and every earlier one, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeaningRecord {
    pub meaning: u64,
    pub earlier: Vec<MeaningVersion>,
    pub current: MeaningVersion,
}

impl MeaningRecord {
    /// Every version, oldest first, ending with the current one.
    pub fn versions(&self) -> impl Iterator<Item = &MeaningVersion> {
        self.earlier.iter().chain(std::iter::once(&self.current))
    }
}

/// One concept: its term, who created it and its meanings in number order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConceptRecord {
    pub concept: u64,
    pub term: ContentRef,
    pub created_by: Uuid,
    pub event_id: Uuid,
    pub topic_version: u64,
    pub meanings: Vec<MeaningRecord>,
}

/// The topic's concept stream folded: concepts in number order. `version` is
/// the stream's event count; the business numbers are each concept's and each
/// meaning's own, counted apart from each other and never reused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConceptState {
    pub version: u64,
    topic_id: Option<Uuid>,
    pub concepts: Vec<ConceptRecord>,
}

impl ConceptState {
    pub fn topic(&self) -> Option<Uuid> {
        self.topic_id
    }

    pub fn concept(&self, concept: u64) -> Option<&ConceptRecord> {
        self.concepts
            .iter()
            .find(|record| record.concept == concept)
    }

    /// The meaning `meaning` of concept `concept`; a meaning number under
    /// another concept is not found.
    pub fn meaning(&self, concept: u64, meaning: u64) -> Option<&MeaningRecord> {
        self.concept(concept)?
            .meanings
            .iter()
            .find(|record| record.meaning == meaning)
    }

    pub fn next_concept(&self) -> Option<u64> {
        (self.concepts.len() as u64).checked_add(1)
    }

    /// Meaning numbers count over the whole topic.
    pub fn next_meaning(&self) -> Option<u64> {
        let meanings: usize = self
            .concepts
            .iter()
            .map(|concept| concept.meanings.len())
            .sum();
        (meanings as u64).checked_add(1)
    }
}

pub(super) fn check_created(event: &ConceptCreated) -> Result<(), ConceptError> {
    if event.concept == 0
        || event.meaning == 0
        || event.version != 1
        || event.topic_version == 0
        || !positive(&event.term)
        || !positive(&event.text)
    {
        return Err(ConceptError::InvalidReference);
    }
    check_sources(&event.sources)
}

pub(super) fn check_added(event: &MeaningAdded) -> Result<(), ConceptError> {
    if event.concept == 0
        || event.meaning == 0
        || event.version != 1
        || event.topic_version == 0
        || !positive(&event.text)
    {
        return Err(ConceptError::InvalidReference);
    }
    check_sources(&event.sources)
}

pub(super) fn check_corrected(event: &MeaningCorrected) -> Result<(), ConceptError> {
    if event.concept == 0
        || event.meaning == 0
        || event.previous_version == 0
        || event.version == 0
        || event.topic_version == 0
        || !positive(&event.text)
        || !positive(&event.reason)
    {
        return Err(ConceptError::InvalidReference);
    }
    if event.previous_version.checked_add(1) != Some(event.version) {
        return Err(ConceptError::OutOfOrder);
    }
    check_sources(&event.sources)
}

/// Applies one concept event. An event of another topic, a number that is
/// not the next, a concept or meaning that does not exist (or a meaning under
/// another concept), a previous version that is not the meaning's newest, a
/// zero number, version or reference, or an invalid source list is rejected
/// without changing the state.
pub fn evolve(
    state: &mut ConceptState,
    event_id: Uuid,
    event: &ConceptEvent,
) -> Result<(), ConceptError> {
    let version = state
        .version
        .checked_add(1)
        .ok_or(ConceptError::OutOfOrder)?;
    if state.topic().is_some_and(|topic| topic != event.topic_id()) {
        return Err(ConceptError::OutOfOrder);
    }
    match event {
        ConceptEvent::ConceptCreated(created) => {
            check_created(created)?;
            if state.next_concept() != Some(created.concept)
                || state.next_meaning() != Some(created.meaning)
            {
                return Err(ConceptError::OutOfOrder);
            }
            state.concepts.push(ConceptRecord {
                concept: created.concept,
                term: created.term.clone(),
                created_by: created.author,
                event_id,
                topic_version: created.topic_version,
                meanings: vec![MeaningRecord {
                    meaning: created.meaning,
                    earlier: Vec::new(),
                    current: MeaningVersion {
                        event_id,
                        version: 1,
                        text: created.text.clone(),
                        reason: None,
                        author: created.author,
                        sources: created.sources.clone(),
                        topic_version: created.topic_version,
                    },
                }],
            });
        }
        ConceptEvent::MeaningAdded(added) => {
            check_added(added)?;
            if state.next_meaning() != Some(added.meaning) {
                return Err(ConceptError::OutOfOrder);
            }
            let concept = state
                .concepts
                .iter_mut()
                .find(|record| record.concept == added.concept)
                .ok_or(ConceptError::OutOfOrder)?;
            concept.meanings.push(MeaningRecord {
                meaning: added.meaning,
                earlier: Vec::new(),
                current: MeaningVersion {
                    event_id,
                    version: 1,
                    text: added.text.clone(),
                    reason: None,
                    author: added.author,
                    sources: added.sources.clone(),
                    topic_version: added.topic_version,
                },
            });
        }
        ConceptEvent::MeaningCorrected(corrected) => {
            check_corrected(corrected)?;
            let record = state
                .concepts
                .iter_mut()
                .find(|record| record.concept == corrected.concept)
                .and_then(|concept| {
                    concept
                        .meanings
                        .iter_mut()
                        .find(|record| record.meaning == corrected.meaning)
                })
                .ok_or(ConceptError::OutOfOrder)?;
            if record.current.version != corrected.previous_version {
                return Err(ConceptError::OutOfOrder);
            }
            let replaced = std::mem::replace(
                &mut record.current,
                MeaningVersion {
                    event_id,
                    version: corrected.version,
                    text: corrected.text.clone(),
                    reason: Some(corrected.reason.clone()),
                    author: corrected.author,
                    sources: corrected.sources.clone(),
                    topic_version: corrected.topic_version,
                },
            );
            record.earlier.push(replaced);
        }
    }
    state.topic_id = Some(event.topic_id());
    state.version = version;
    Ok(())
}
