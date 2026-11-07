// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::events::*;
use super::state::GeneratedArtifactState;
use crate::access::TopicAccessFacts;
use crate::topic::ContentRef;
use ideapot_kernel::Uuid;

/// Most lineage entries one draft records.
pub const MAX_LINEAGE_ENTRIES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedArtifactError {
    /// The generator is not a current member of the topic.
    NotMember,
    /// A draft needs a recorded official version.
    NoOfficial,
    /// An event of another topic, a number out of order or an overflow.
    OutOfOrder,
    /// A zero version or content reference.
    InvalidReference,
    /// No lineage, more than `MAX_LINEAGE_ENTRIES`, or entries out of order.
    InvalidLineage,
}

impl core::fmt::Display for GeneratedArtifactError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotMember => "not a member of the topic",
            Self::NoOfficial => "Official content is required before generating a PRD draft.",
            Self::OutOfOrder => "generated artifact event out of order",
            Self::InvalidReference => "versions and content references must be positive",
            Self::InvalidLineage => "a draft needs ordered lineage within its limit",
        })
    }
}
impl std::error::Error for GeneratedArtifactError {}

/// Records one PRD draft from the official content the application judged on
/// one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateDraft {
    pub topic_id: Uuid,
    pub generated_by: Uuid,
    pub kind: GeneratedArtifactKind,
    pub generated_topic_version: u64,
    /// `None` while the topic has no official record.
    pub official: Option<OfficialBasis>,
    pub body: ContentRef,
    pub lineage: Vec<LineageEntry>,
}

/// The official record a draft is based on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfficialBasis {
    pub event_id: Uuid,
    pub official_version: u64,
    pub wording_version: u64,
    pub topic_version: u64,
}

fn positive(reference: &ContentRef) -> bool {
    reference.version > 0
}

/// The checks every recorded draft keeps, shared by decide and the fold.
pub(super) fn check_draft(draft: &DraftGenerated) -> Result<(), GeneratedArtifactError> {
    if draft.version == 0
        || draft.official_version == 0
        || draft.wording_version == 0
        || draft.official_topic_version == 0
        || !positive(&draft.body)
        || draft.lineage.iter().any(|entry| {
            entry.content.as_ref().is_some_and(|c| !positive(c)) || entry.version == Some(0)
        })
    {
        return Err(GeneratedArtifactError::InvalidReference);
    }
    if draft.lineage.is_empty()
        || draft.lineage.len() > MAX_LINEAGE_ENTRIES
        || draft
            .lineage
            .windows(2)
            .any(|pair| pair[0].section > pair[1].section)
    {
        return Err(GeneratedArtifactError::InvalidLineage);
    }
    Ok(())
}

pub fn decide_generate(
    state: &GeneratedArtifactState,
    facts: &TopicAccessFacts,
    command: GenerateDraft,
) -> Result<DraftGenerated, GeneratedArtifactError> {
    if facts.topic_id != command.topic_id || !facts.members.contains(&command.generated_by) {
        return Err(GeneratedArtifactError::NotMember);
    }
    let official = command.official.ok_or(GeneratedArtifactError::NoOfficial)?;
    let version = state
        .next_version(command.kind)
        .ok_or(GeneratedArtifactError::OutOfOrder)?;
    let draft = DraftGenerated {
        topic_id: command.topic_id,
        version,
        kind: command.kind,
        generated_by: command.generated_by,
        generated_topic_version: command.generated_topic_version,
        official_event_id: official.event_id,
        official_version: official.official_version,
        wording_version: official.wording_version,
        official_topic_version: official.topic_version,
        body: command.body,
        lineage: command.lineage,
    };
    check_draft(&draft)?;
    Ok(draft)
}
