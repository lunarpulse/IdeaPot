// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use crate::artifact::generated::GeneratedArtifactKind;
use std::collections::BTreeSet;

/// Most items one preview takes.
pub const MAX_HANDOFF_ITEMS: usize = 32;
/// Longest external target, in characters (one line).
pub const MAX_TARGET_CHARS: usize = 200;
/// Longest purpose, in characters.
pub const MAX_PURPOSE_CHARS: usize = 2000;
/// Most `(meaning, version)` pairs one concept item names; a request over it
/// cannot name what the topic holds.
pub const MAX_ITEM_MEANINGS: usize = 64;
/// Largest bundle JSON, in bytes.
pub const MAX_BUNDLE_BYTES: usize = 2 * 1024 * 1024;

/// One item a member chose, at the version the member saw. A draft is named by
/// its kind and its per-kind number, never by the number alone; a concept by
/// its number and the exact `(meaning, version)` list it was chosen with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandoffItemRef {
    /// The current official record, by its official version.
    OfficialRecord { official_version: u64 },
    /// A generated draft of `kind` at `version`.
    ArtifactDraft {
        kind: GeneratedArtifactKind,
        version: u64,
    },
    /// A concept with all its current meanings, `(meaning, version)`.
    Concept {
        concept: u64,
        meanings: Vec<(u64, u64)>,
    },
    /// An active relation at `version`.
    Relation { relation: u64, version: u64 },
}

/// What names an item regardless of the version it was chosen at; its `Ord`
/// is the bundle's item order: the official record, drafts by kind, concepts
/// by number, relations by number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HandoffItemKey {
    OfficialRecord,
    ArtifactDraft(GeneratedArtifactKind),
    Concept(u64),
    Relation(u64),
}

impl HandoffItemRef {
    pub fn key(&self) -> HandoffItemKey {
        match self {
            Self::OfficialRecord { .. } => HandoffItemKey::OfficialRecord,
            Self::ArtifactDraft { kind, .. } => HandoffItemKey::ArtifactDraft(*kind),
            Self::Concept { concept, .. } => HandoffItemKey::Concept(*concept),
            Self::Relation { relation, .. } => HandoffItemKey::Relation(*relation),
        }
    }

    /// What this item needs in the same bundle, when anything: a draft the
    /// official record it is based on, a relation both related concepts.
    pub fn lineage_need(&self) -> Option<LineageNeed> {
        match self {
            Self::OfficialRecord { .. } | Self::Concept { .. } => None,
            Self::ArtifactDraft { .. } => Some(LineageNeed::OfficialRecord),
            Self::Relation { .. } => Some(LineageNeed::BothConcepts),
        }
    }
}

/// Why a selection cannot be previewed at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionError {
    Empty,
    TooMany,
    /// The same item (whatever version) or the same meaning twice.
    Duplicate,
}

/// The selection's shape: 1 to [`MAX_HANDOFF_ITEMS`] items, each item and each
/// meaning of a concept at most once.
pub fn check_selection(items: &[HandoffItemRef]) -> Result<(), SelectionError> {
    if items.is_empty() {
        return Err(SelectionError::Empty);
    }
    if items.len() > MAX_HANDOFF_ITEMS {
        return Err(SelectionError::TooMany);
    }
    let mut keys = BTreeSet::new();
    for item in items {
        if !keys.insert(item.key()) {
            return Err(SelectionError::Duplicate);
        }
        if let HandoffItemRef::Concept { meanings, .. } = item {
            let mut seen = BTreeSet::new();
            if !meanings.iter().all(|(meaning, _)| seen.insert(*meaning)) {
                return Err(SelectionError::Duplicate);
            }
        }
    }
    Ok(())
}

/// How an item changed since the member chose it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleKind {
    /// A generated draft whose sources changed since it was generated.
    ReviewNeeded,
    /// The item's current version (or meaning list) is not the chosen one.
    ChangedSinceChosen,
}

/// What a lineage-bound item needs in the same bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineageNeed {
    OfficialRecord,
    BothConcepts,
}

/// Why an item is not in the bundle, in the order the judgement applies them
/// (after a non-member's whole `not found`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffExclusion {
    /// Private, Only me, private-session or shared with some members only.
    PrivateSource,
    /// Withdrawn, access lost or its text can no longer be read.
    Unavailable,
    Stale(StaleKind),
    LineageMissing(LineageNeed),
    NotConfirmed,
}

#[cfg(test)]
mod tests {
    use super::*;
    use GeneratedArtifactKind::{Prd, Ux};

    fn concept(concept: u64, meanings: &[(u64, u64)]) -> HandoffItemRef {
        HandoffItemRef::Concept {
            concept,
            meanings: meanings.to_vec(),
        }
    }

    #[test]
    fn selection_is_one_to_thirty_two_distinct_items() {
        assert_eq!(check_selection(&[]), Err(SelectionError::Empty));
        let many: Vec<_> = (1..=33).map(|n| concept(n, &[(n, 1)])).collect();
        assert_eq!(check_selection(&many), Err(SelectionError::TooMany));
        assert_eq!(check_selection(&many[..32]), Ok(()));
    }

    #[test]
    fn an_item_is_chosen_once_whatever_its_version() {
        let official = |official_version| HandoffItemRef::OfficialRecord { official_version };
        assert_eq!(
            check_selection(&[official(1), official(2)]),
            Err(SelectionError::Duplicate)
        );
        let draft = |kind, version| HandoffItemRef::ArtifactDraft { kind, version };
        assert_eq!(
            check_selection(&[draft(Prd, 1), draft(Ux, 1)]),
            Ok(()),
            "the numbers count per kind"
        );
        assert_eq!(
            check_selection(&[draft(Prd, 1), draft(Prd, 2)]),
            Err(SelectionError::Duplicate)
        );
        assert_eq!(
            check_selection(&[concept(1, &[(1, 1)]), concept(1, &[(1, 2)])]),
            Err(SelectionError::Duplicate)
        );
        assert_eq!(
            check_selection(&[concept(1, &[(1, 1), (1, 2)])]),
            Err(SelectionError::Duplicate)
        );
    }

    #[test]
    fn item_order_is_official_drafts_concepts_relations() {
        let mut keys = vec![
            HandoffItemKey::Relation(1),
            HandoffItemKey::Concept(2),
            HandoffItemKey::ArtifactDraft(GeneratedArtifactKind::Story),
            HandoffItemKey::Concept(1),
            HandoffItemKey::ArtifactDraft(Prd),
            HandoffItemKey::OfficialRecord,
        ];
        keys.sort();
        assert_eq!(
            keys,
            vec![
                HandoffItemKey::OfficialRecord,
                HandoffItemKey::ArtifactDraft(Prd),
                HandoffItemKey::ArtifactDraft(GeneratedArtifactKind::Story),
                HandoffItemKey::Concept(1),
                HandoffItemKey::Concept(2),
                HandoffItemKey::Relation(1),
            ]
        );
    }

    #[test]
    fn lineage_needs_follow_the_item_kind() {
        assert_eq!(
            HandoffItemRef::OfficialRecord {
                official_version: 1
            }
            .lineage_need(),
            None
        );
        assert_eq!(concept(1, &[]).lineage_need(), None);
        assert_eq!(
            HandoffItemRef::ArtifactDraft {
                kind: Prd,
                version: 1
            }
            .lineage_need(),
            Some(LineageNeed::OfficialRecord)
        );
        assert_eq!(
            HandoffItemRef::Relation {
                relation: 1,
                version: 1
            }
            .lineage_need(),
            Some(LineageNeed::BothConcepts)
        );
    }
}
