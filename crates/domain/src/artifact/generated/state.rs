// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::decide::GeneratedArtifactError;
use super::events::*;
use ideapot_kernel::Uuid;

/// How a draft came to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftOrigin {
    /// A whole draft rendered from the topic's input.
    Generated,
    /// The latest draft with some parts rendered again.
    Regenerated {
        base_version: u64,
        causes: Vec<PartCause>,
    },
}

/// One generated draft with its header event id.
///
/// `generated` is the draft in the shape of a whole generation: for a
/// regenerated draft its `lineage` is the parts' lineage in section order,
/// its official fields are those of the `Official decision` part, and its
/// generator and topic version are the regeneration's. `parts` is the same
/// draft by section with each part's own basis; for a draft recorded as one
/// generation every part has that generation's basis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRecord {
    pub event_id: Uuid,
    pub generated: DraftGenerated,
    pub parts: Vec<DraftPart>,
    pub origin: DraftOrigin,
}

impl DraftRecord {
    /// The part of `section`.
    pub fn part(&self, section: DraftSection) -> Option<&DraftPart> {
        self.parts.iter().find(|part| part.section == section)
    }

    /// The draft this one is based on; `None` for a whole generation.
    pub fn base_version(&self) -> Option<u64> {
        match &self.origin {
            DraftOrigin::Generated => None,
            DraftOrigin::Regenerated { base_version, .. } => Some(*base_version),
        }
    }

    /// The sections this draft rendered itself: all of them for a
    /// generation, the rendered-again ones for a regeneration.
    pub fn rendered_sections(&self) -> Vec<DraftSection> {
        self.parts
            .iter()
            .filter(|part| part.basis.rendered_version == self.generated.version)
            .map(|part| part.section)
            .collect()
    }
}

/// An official-artifact mark of one draft version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkRecord {
    pub event_id: Uuid,
    pub kind: GeneratedArtifactKind,
    pub version: u64,
    pub marked_by: Uuid,
    pub marked_topic_version: u64,
}

/// The topic's generated-artifact stream folded: drafts in generation order.
/// `version` is the stream's event count; the business version is each
/// draft's own `version`, counted per kind apart from the import stream and
/// from the marks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeneratedArtifactState {
    topic_id: Option<Uuid>,
    /// The stream's event count (the expected version a command declares).
    pub version: u64,
    /// Generation order; the newest is last.
    pub drafts: Vec<DraftRecord>,
    /// Official-artifact marks in stream order.
    pub marks: Vec<MarkRecord>,
}

impl GeneratedArtifactState {
    pub fn topic(&self) -> Option<Uuid> {
        self.topic_id
    }

    /// The number the next draft of `kind` gets; `None` when the counter would
    /// overflow.
    pub fn next_version(&self, kind: GeneratedArtifactKind) -> Option<u64> {
        self.drafts
            .iter()
            .filter(|record| record.generated.kind == kind)
            .count()
            .try_into()
            .ok()
            .and_then(|count: u64| count.checked_add(1))
    }

    /// The newest draft of `kind`.
    pub fn latest(&self, kind: GeneratedArtifactKind) -> Option<&DraftRecord> {
        self.drafts
            .iter()
            .rev()
            .find(|record| record.generated.kind == kind)
    }

    /// The draft of `kind` numbered `version`.
    pub fn draft(&self, kind: GeneratedArtifactKind, version: u64) -> Option<&DraftRecord> {
        self.drafts
            .iter()
            .find(|record| record.generated.kind == kind && record.generated.version == version)
    }

    /// The mark of the draft of `kind` numbered `version`, when one was
    /// recorded. Another kind's draft of the same number is not this one.
    pub fn mark_of(&self, kind: GeneratedArtifactKind, version: u64) -> Option<&MarkRecord> {
        self.marks
            .iter()
            .find(|mark| mark.kind == kind && mark.version == version)
    }
}

/// The parts of a draft recorded as one generation: its lineage split by
/// section, every part with the generation's basis.
fn parts_of_generation(generated: &DraftGenerated) -> Vec<DraftPart> {
    let basis = PartBasis {
        rendered_version: generated.version,
        topic_version: generated.generated_topic_version,
        official_event_id: generated.official_event_id,
        official_version: generated.official_version,
        wording_version: generated.wording_version,
        official_topic_version: generated.official_topic_version,
    };
    DRAFT_SECTIONS
        .iter()
        .map(|section| DraftPart {
            section: *section,
            basis,
            lineage: generated
                .lineage
                .iter()
                .filter(|entry| entry.section == *section)
                .cloned()
                .collect(),
        })
        .collect()
}

/// Applies one generated-artifact event. A draft of another topic, a number
/// out of order, a zero version or reference, a lineage out of section order,
/// a regeneration that does not keep the base's other parts, or a mark of a
/// version that is not the newest or is already marked is rejected without
/// changing the state.
pub fn evolve(
    state: &mut GeneratedArtifactState,
    event_id: Uuid,
    event: &GeneratedArtifactEvent,
) -> Result<(), GeneratedArtifactError> {
    let version = state
        .version
        .checked_add(1)
        .ok_or(GeneratedArtifactError::OutOfOrder)?;
    if state.topic().is_some_and(|topic| topic != event.topic_id()) {
        return Err(GeneratedArtifactError::OutOfOrder);
    }
    match event {
        GeneratedArtifactEvent::DraftGenerated(generated) => {
            if state.next_version(generated.kind) != Some(generated.version) {
                return Err(GeneratedArtifactError::OutOfOrder);
            }
            super::decide::check_draft(generated)?;
            state.drafts.push(DraftRecord {
                event_id,
                parts: parts_of_generation(generated),
                generated: generated.clone(),
                origin: DraftOrigin::Generated,
            });
        }
        GeneratedArtifactEvent::DraftPartsRegenerated(regenerated) => {
            if state.next_version(regenerated.kind) != Some(regenerated.version) {
                return Err(GeneratedArtifactError::OutOfOrder);
            }
            let base = state
                .latest(regenerated.kind)
                .filter(|record| record.generated.version == regenerated.base_version)
                .ok_or(GeneratedArtifactError::OutOfOrder)?;
            let generated = super::decide::check_regenerated(base, regenerated)?;
            state.drafts.push(DraftRecord {
                event_id,
                parts: regenerated.parts.clone(),
                generated,
                origin: DraftOrigin::Regenerated {
                    base_version: regenerated.base_version,
                    causes: regenerated.causes.clone(),
                },
            });
        }
        GeneratedArtifactEvent::ArtifactVersionOfficialMarked(marked) => {
            if marked.version == 0
                || marked.marked_topic_version == 0
                || state
                    .latest(marked.kind)
                    .is_none_or(|record| record.generated.version != marked.version)
                || state.mark_of(marked.kind, marked.version).is_some()
            {
                return Err(GeneratedArtifactError::OutOfOrder);
            }
            state.marks.push(MarkRecord {
                event_id,
                kind: marked.kind,
                version: marked.version,
                marked_by: marked.marked_by,
                marked_topic_version: marked.marked_topic_version,
            });
        }
    }
    state.topic_id = Some(event.topic_id());
    state.version = version;
    Ok(())
}
