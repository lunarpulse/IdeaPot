// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::events::*;
use super::state::{DraftRecord, GeneratedArtifactState};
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
    /// Only a current related member marks a version as an official artifact.
    NotRelated,
    /// The named draft is not the newest one, or the update's base is not.
    NotLatest,
    /// The named draft does not exist.
    NoSuchVersion,
    /// The named draft version is already marked.
    AlreadyMarked,
}

impl core::fmt::Display for GeneratedArtifactError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotMember => "not a member of the topic",
            Self::NoOfficial => "Official content is required before generating a draft.",
            Self::OutOfOrder => "generated artifact event out of order",
            Self::InvalidReference => "versions and content references must be positive",
            Self::InvalidLineage => "a draft needs ordered lineage within its limit",
            Self::NotRelated => "Only related members can mark an artifact version as official.",
            Self::NotLatest => "Only the newest artifact version can be changed or marked.",
            Self::NoSuchVersion => "No such artifact version.",
            Self::AlreadyMarked => {
                "This artifact version is already marked as an official artifact."
            }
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

/// The most causes one regeneration records.
pub const MAX_PART_CAUSES: usize = 256;

/// The checks a regeneration keeps, shared by decide and the fold, against
/// the newest draft it is based on. Returns the draft in the shape of one
/// generation: lineage in section order and the `Official decision` part's
/// basis.
pub(super) fn check_regenerated(
    base: &DraftRecord,
    event: &DraftPartsRegenerated,
) -> Result<DraftGenerated, GeneratedArtifactError> {
    if event.version == 0
        || event.base_version == 0
        || event.base_version >= event.version
        || event.generated_topic_version == 0
        || !positive(&event.body)
        || event.parts.iter().any(|part| {
            let basis = &part.basis;
            basis.rendered_version == 0
                || basis.rendered_version > event.version
                || basis.topic_version == 0
                || basis.official_version == 0
                || basis.wording_version == 0
                || basis.official_topic_version == 0
                || part.lineage.iter().any(|entry| {
                    entry.content.as_ref().is_some_and(|c| !positive(c)) || entry.version == Some(0)
                })
        })
    {
        return Err(GeneratedArtifactError::InvalidReference);
    }
    let sections_in_order = event.parts.len() == DRAFT_SECTIONS.len()
        && event
            .parts
            .iter()
            .zip(DRAFT_SECTIONS)
            .all(|(part, section)| part.section == section);
    let lineage: Vec<LineageEntry> = event
        .parts
        .iter()
        .flat_map(|part| part.lineage.iter().cloned())
        .collect();
    let sections_own = event.parts.iter().all(|part| {
        part.lineage
            .iter()
            .all(|entry| entry.section == part.section)
    });
    if !sections_in_order
        || !sections_own
        || lineage.is_empty()
        || lineage.len() > MAX_LINEAGE_ENTRIES
        || event.causes.is_empty()
        || event.causes.len() > MAX_PART_CAUSES
        || event
            .causes
            .windows(2)
            .any(|pair| pair[0].section > pair[1].section)
    {
        return Err(GeneratedArtifactError::InvalidLineage);
    }
    // A part is either rendered again (its basis is this draft's, judged on
    // the regeneration's snapshot, and a cause names it) or the base's part,
    // copied with its bytes of lineage and basis.
    let mut rendered_any = false;
    let mut rendered_basis: Option<PartBasis> = None;
    for part in &event.parts {
        let rendered = part.basis.rendered_version == event.version;
        let caused = event
            .causes
            .iter()
            .any(|cause| cause.section == part.section);
        if rendered != caused {
            return Err(GeneratedArtifactError::InvalidLineage);
        }
        if rendered {
            rendered_any = true;
            if part.basis.topic_version != event.generated_topic_version
                || rendered_basis.is_some_and(|basis| basis != part.basis)
            {
                return Err(GeneratedArtifactError::InvalidLineage);
            }
            rendered_basis = Some(part.basis);
        } else if base.part(part.section) != Some(part) {
            return Err(GeneratedArtifactError::InvalidLineage);
        }
    }
    if !rendered_any {
        return Err(GeneratedArtifactError::InvalidLineage);
    }
    let basis = event
        .parts
        .first()
        .map(|part| part.basis)
        .ok_or(GeneratedArtifactError::InvalidLineage)?;
    // Every part rendered again shares one basis, and the draft's own
    // official fields (the `Official decision` part's) are that basis's.
    if rendered_basis.is_some_and(|rendered| {
        (
            rendered.official_event_id,
            rendered.official_version,
            rendered.wording_version,
            rendered.official_topic_version,
        ) != (
            basis.official_event_id,
            basis.official_version,
            basis.wording_version,
            basis.official_topic_version,
        )
    }) {
        return Err(GeneratedArtifactError::InvalidLineage);
    }
    Ok(DraftGenerated {
        topic_id: event.topic_id,
        version: event.version,
        kind: event.kind,
        generated_by: event.regenerated_by,
        generated_topic_version: event.generated_topic_version,
        official_event_id: basis.official_event_id,
        official_version: basis.official_version,
        wording_version: basis.wording_version,
        official_topic_version: basis.official_topic_version,
        body: event.body.clone(),
        lineage,
    })
}

/// Records a regeneration of the newest draft's parts the application judged
/// on one snapshot: every section's part (copied or rendered again) and the
/// cause of each part rendered again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegenerateParts {
    pub topic_id: Uuid,
    pub regenerated_by: Uuid,
    pub kind: GeneratedArtifactKind,
    pub base_version: u64,
    pub generated_topic_version: u64,
    pub body: ContentRef,
    pub parts: Vec<DraftPart>,
    pub causes: Vec<PartCause>,
}

pub fn decide_regenerate(
    state: &GeneratedArtifactState,
    facts: &TopicAccessFacts,
    command: RegenerateParts,
) -> Result<DraftPartsRegenerated, GeneratedArtifactError> {
    if facts.topic_id != command.topic_id || !facts.members.contains(&command.regenerated_by) {
        return Err(GeneratedArtifactError::NotMember);
    }
    let base = state
        .draft(command.kind, command.base_version)
        .ok_or(GeneratedArtifactError::NoSuchVersion)?;
    if state
        .latest(command.kind)
        .is_none_or(|latest| latest.generated.version != base.generated.version)
    {
        return Err(GeneratedArtifactError::NotLatest);
    }
    let version = state
        .next_version(command.kind)
        .ok_or(GeneratedArtifactError::OutOfOrder)?;
    let event = DraftPartsRegenerated {
        topic_id: command.topic_id,
        version,
        base_version: command.base_version,
        kind: command.kind,
        regenerated_by: command.regenerated_by,
        generated_topic_version: command.generated_topic_version,
        body: command.body,
        parts: command.parts,
        causes: command.causes,
    };
    check_regenerated(base, &event)?;
    Ok(event)
}

/// Marks one exact draft version as an official artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkVersion {
    pub topic_id: Uuid,
    pub marked_by: Uuid,
    pub kind: GeneratedArtifactKind,
    pub version: u64,
    pub marked_topic_version: u64,
}

/// The mark of a version: a current related member, the newest draft, not
/// yet marked. Whether the version's current input still matches is the
/// application's judgement on its snapshot.
pub fn decide_mark(
    state: &GeneratedArtifactState,
    facts: &TopicAccessFacts,
    command: MarkVersion,
) -> Result<ArtifactVersionOfficialMarked, GeneratedArtifactError> {
    if facts.topic_id != command.topic_id || !facts.members.contains(&command.marked_by) {
        return Err(GeneratedArtifactError::NotMember);
    }
    if !facts.related.contains(&command.marked_by) {
        return Err(GeneratedArtifactError::NotRelated);
    }
    let draft = state
        .draft(command.kind, command.version)
        .ok_or(GeneratedArtifactError::NoSuchVersion)?;
    if state
        .latest(command.kind)
        .is_none_or(|latest| latest.generated.version != draft.generated.version)
    {
        return Err(GeneratedArtifactError::NotLatest);
    }
    if state.mark_of(command.kind, command.version).is_some() {
        return Err(GeneratedArtifactError::AlreadyMarked);
    }
    if command.marked_topic_version == 0 {
        return Err(GeneratedArtifactError::InvalidReference);
    }
    Ok(ArtifactVersionOfficialMarked {
        topic_id: command.topic_id,
        kind: command.kind,
        version: command.version,
        marked_by: command.marked_by,
        marked_topic_version: command.marked_topic_version,
    })
}
