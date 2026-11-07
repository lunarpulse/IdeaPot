// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::decide::GeneratedArtifactError;
use super::events::*;
use ideapot_kernel::Uuid;

/// One generated draft with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRecord {
    pub event_id: Uuid,
    pub generated: DraftGenerated,
}

/// The topic's generated-artifact stream folded: drafts in generation order.
/// `version` is the stream's event count; the PRD business version is each
/// draft's own `version`, counted apart from the import stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeneratedArtifactState {
    topic_id: Option<Uuid>,
    /// The stream's event count (the expected version a command declares).
    pub version: u64,
    /// Generation order; the newest is last.
    pub drafts: Vec<DraftRecord>,
}

impl GeneratedArtifactState {
    pub fn topic(&self) -> Option<Uuid> {
        self.topic_id
    }

    /// The number the next PRD draft gets; `None` when the counter would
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
}

/// Applies one generated-artifact event. A draft of another topic, a number
/// out of order, a zero version or reference, or a lineage out of section
/// order is rejected without changing the state.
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
                generated: generated.clone(),
            });
        }
    }
    state.topic_id = Some(event.topic_id());
    state.version = version;
    Ok(())
}
