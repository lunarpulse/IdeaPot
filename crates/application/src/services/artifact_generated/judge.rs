// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Where the newest draft stands against the current topic input, part by
//! part. One judgement serves the update, the official mark and the read, so
//! they cannot disagree: a part is affected when what it consumes now differs
//! from what it recorded (a source added, removed or changed, a recorded
//! official wording, conditions or uncertainty, a premise, a condition, an
//! invariant or a client citation), or when a recorded change or a
//! reconsideration names it. A recorded change no part is named by makes the
//! scope `undetermined`; nothing is guessed.
use super::impact::{part_marked, DraftImpact};
use super::read::lineage_matches;
use crate::{
    DraftPart, DraftRecord, DraftSection, GeneratedArtifactState, LineageEntry, PartCause,
    PartCauseKind, Uuid,
};
use std::collections::BTreeMap;

/// The scope of what the current input reaches in one draft.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Judgement {
    /// The causes of each affected part, in template order.
    pub(super) affected: BTreeMap<DraftSection, Vec<PartCause>>,
    /// A recorded change reaches the draft but no identifier names a part.
    pub(super) undetermined: bool,
}

impl Judgement {
    /// Nothing reaches the draft and nothing is unknown.
    pub(super) fn is_current(&self) -> bool {
        self.affected.is_empty() && !self.undetermined
    }

    /// The causes in section order, as a regeneration records them.
    pub(super) fn causes(&self) -> Vec<PartCause> {
        self.affected.values().flatten().copied().collect()
    }
}

fn section_of(recomputed: &[LineageEntry], section: DraftSection) -> Vec<LineageEntry> {
    recomputed
        .iter()
        .filter(|entry| entry.section == section)
        .cloned()
        .collect()
}

/// Whether a part's input differs from the recomputed lineage of its section.
/// The `Official decision` part also differs when the official record it was
/// rendered from is no longer the current one.
fn part_differs(
    generated: &GeneratedArtifactState,
    record: &DraftRecord,
    part: &DraftPart,
    current_event: Uuid,
    recomputed: &[LineageEntry],
) -> bool {
    !lineage_matches(
        &part.lineage,
        &section_of(recomputed, part.section),
        part_marked(generated, record, part),
    ) || (part.section == DraftSection::OfficialDecision
        && part.basis.official_event_id != current_event)
}

/// The judgement of `record` against the `recomputed` lineage of the current
/// snapshot and the `impacts` derived for it (only the ones of this draft: the
/// same kind and number, never another kind's draft of the same number).
pub(super) fn judge(
    generated: &GeneratedArtifactState,
    record: &DraftRecord,
    current_event: Uuid,
    recomputed: &[LineageEntry],
    impacts: &[DraftImpact],
) -> Judgement {
    let mut judgement = Judgement::default();
    for part in &record.parts {
        if part_differs(generated, record, part, current_event, recomputed) {
            judgement
                .affected
                .entry(part.section)
                .or_default()
                .push(PartCause {
                    section: part.section,
                    event_id: None,
                    kind: PartCauseKind::InputsChanged,
                });
        }
    }
    // A part recorded before the impact lineage cannot rule out a change to
    // the invariants or citations it never listed: the scope is unknown.
    if record
        .parts
        .iter()
        .any(|part| !part_marked(generated, record, part))
    {
        judgement.undetermined = true;
    }
    for impact in impacts
        .iter()
        .filter(|impact| impact.key() == (record.generated.kind, record.generated.version))
    {
        match impact.part {
            Some(section) => {
                let causes = judgement.affected.entry(section).or_default();
                let cause = PartCause {
                    section,
                    event_id: Some(impact.event_id),
                    kind: impact.kind,
                };
                if !causes.contains(&cause) {
                    causes.push(cause);
                }
            }
            None => judgement.undetermined = true,
        }
    }
    judgement
}

/// Whether every part of `record` still equals the recomputed input of its
/// section (the standing the read shows as current).
pub(super) fn parts_current(
    generated: &GeneratedArtifactState,
    record: &DraftRecord,
    current_event: Option<Uuid>,
    recomputed: &[LineageEntry],
) -> bool {
    let Some(current_event) = current_event else {
        return false;
    };
    record
        .parts
        .iter()
        .all(|part| !part_differs(generated, record, part, current_event, recomputed))
}
