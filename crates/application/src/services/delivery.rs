// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! External handoff preview (S-10): a current topic member chooses an
//! external target, a purpose and items, confirms external sharing for each
//! item and its lineage, and reads which items a deterministic, versioned JSON
//! bundle would include and why every other item is left out. A preview is a
//! read: no ledger event, content, receipt, attention or notification is
//! written, and nothing is exported or sent.
//!
//! External sharing is a request-scoped derived judgement
//! (`ideapot_domain::access::external_share_decision`), never a recorded
//! fact: being visible to topic members is only a necessary condition. Only
//! inputs every member can see are candidates or bundle inputs (the official
//! record, its premise chain and common-visible evidence, current generated
//! drafts, shared concepts and relations); Only-me, Registrant, private-session
//! and partially shared inputs, and everything derived from them, leave no
//! trace in a candidate, the bundle bytes, an error or a count. A source of a
//! meaning that is not common-visible is dropped from the bundle for everyone
//! and is named only to the one member whose own private material it is.
//!
//! The service holds the workbench read, access, content and clock ports and
//! never an AI-session port, so private-session content cannot be read here.
//! One request takes one full workbench snapshot and one light access recheck
//! after every text is read: a viewer removed meanwhile is `not found`, a
//! topic that advanced is a `Conflict`, and no partial result escapes.
mod bundle;
mod items;
mod read;

pub use read::HandoffService;

use super::workbench::WorkbenchError;
use super::{one_line, text_block, LineProblem};
use crate::GeneratedArtifactKind;
use ideapot_domain::delivery::{self, HandoffItemRef, SelectionError};
use ideapot_wire::{BundleArtifactKindV1, HandoffItemWire, HandoffSelectionWire};

pub(crate) const SELECTION_CHANGED: &str =
    "The selection changed. Reload the handoff and choose again.";
const TARGET_MESSAGES: [&str; 3] = [
    "Enter the external target.",
    "The external target must be one line without control characters.",
    "The external target is too long (200 characters at most).",
];
const PURPOSE_MESSAGES: [&str; 3] = [
    "Enter the purpose.",
    "The purpose can't contain control characters.",
    "The purpose is too long (2000 characters at most).",
];
const NO_ITEMS: &str = "Choose at least one item.";
const TOO_MANY_ITEMS: &str = "Choose at most 32 items.";
const DUPLICATE_ITEM: &str = "Each item can be chosen once.";
const TOO_LARGE: &str = "The bundle is too large. Choose fewer items.";

fn invalid(message: &str) -> WorkbenchError {
    WorkbenchError::Invalid(message.into())
}

pub(crate) fn selection_changed() -> WorkbenchError {
    invalid(SELECTION_CHANGED)
}

/// The external target: one line, checked raw before trimming, then 1 to 200
/// characters.
fn target(text: &str) -> Result<String, WorkbenchError> {
    if ideapot_wire::client_text_has_controls(text, false) {
        return Err(super::topic_command::line_problem_error(
            LineProblem::Control,
            TARGET_MESSAGES,
        ));
    }
    one_line(text, delivery::MAX_TARGET_CHARS)
        .map(str::to_owned)
        .map_err(|found| super::topic_command::line_problem_error(found, TARGET_MESSAGES))
}

/// The purpose: several lines, checked raw before trimming, then 1 to 2000
/// characters.
fn purpose(text: &str) -> Result<String, WorkbenchError> {
    if ideapot_wire::client_text_has_controls(text, true) {
        return Err(super::topic_command::line_problem_error(
            LineProblem::Control,
            PURPOSE_MESSAGES,
        ));
    }
    text_block(text, delivery::MAX_PURPOSE_CHARS)
        .map(str::to_owned)
        .map_err(|found| super::topic_command::line_problem_error(found, PURPOSE_MESSAGES))
}

/// One chosen item with its confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selection {
    pub item: HandoffItemRef,
    pub confirmed: bool,
}

/// The wire item as a domain item; an unsupported draft kind is the one
/// `Invalid` of a selection that no longer names what it named.
fn item_ref(item: &HandoffItemWire) -> Result<HandoffItemRef, WorkbenchError> {
    Ok(match item {
        HandoffItemWire::OfficialRecord { official_version } => HandoffItemRef::OfficialRecord {
            official_version: *official_version,
        },
        HandoffItemWire::ArtifactDraft {
            artifact_kind,
            version,
        } => HandoffItemRef::ArtifactDraft {
            kind: match artifact_kind {
                BundleArtifactKindV1::Prd => GeneratedArtifactKind::Prd,
                BundleArtifactKindV1::Ux => GeneratedArtifactKind::Ux,
                BundleArtifactKindV1::Architecture => GeneratedArtifactKind::Architecture,
                BundleArtifactKindV1::Epic => GeneratedArtifactKind::Epic,
                BundleArtifactKindV1::Story => GeneratedArtifactKind::Story,
            },
            version: *version,
        },
        HandoffItemWire::Concept { concept, meanings } => HandoffItemRef::Concept {
            concept: *concept,
            meanings: meanings
                .iter()
                .map(|meaning| (meaning.meaning, meaning.version))
                .collect(),
        },
        HandoffItemWire::Relation { relation, version } => HandoffItemRef::Relation {
            relation: *relation,
            version: *version,
        },
    })
}

/// The selection's raw checks, before any port call: 1 to 32 items, each
/// supported and chosen once.
fn selections(items: &[HandoffSelectionWire]) -> Result<Vec<Selection>, WorkbenchError> {
    // Caps first: nothing is allocated for a request that is over them.
    if items.is_empty() {
        return Err(invalid(NO_ITEMS));
    }
    if items.len() > delivery::MAX_HANDOFF_ITEMS {
        return Err(invalid(TOO_MANY_ITEMS));
    }
    if items.iter().any(|selection| {
        matches!(&selection.item, HandoffItemWire::Concept { meanings, .. }
            if meanings.len() > delivery::MAX_ITEM_MEANINGS)
    }) {
        return Err(selection_changed());
    }
    let selections = items
        .iter()
        .map(|selection| {
            Ok(Selection {
                item: item_ref(&selection.item)?,
                confirmed: selection.confirmed,
            })
        })
        .collect::<Result<Vec<_>, WorkbenchError>>()?;
    let refs: Vec<HandoffItemRef> = selections
        .iter()
        .map(|selection| selection.item.clone())
        .collect();
    delivery::check_selection(&refs).map_err(|problem| {
        invalid(match problem {
            SelectionError::Empty => NO_ITEMS,
            SelectionError::TooMany => TOO_MANY_ITEMS,
            SelectionError::Duplicate => DUPLICATE_ITEM,
        })
    })?;
    Ok(selections)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::HandoffMeaningWire;

    #[test]
    fn limits_equal_the_wire_limits_the_browser_checks() {
        assert_eq!(delivery::MAX_HANDOFF_ITEMS, ideapot_wire::HANDOFF_MAX_ITEMS);
        assert_eq!(
            delivery::MAX_TARGET_CHARS,
            ideapot_wire::HANDOFF_MAX_TARGET_CHARS
        );
        assert_eq!(
            delivery::MAX_PURPOSE_CHARS,
            ideapot_wire::HANDOFF_MAX_PURPOSE_CHARS
        );
        assert_eq!(
            delivery::MAX_BUNDLE_BYTES,
            ideapot_wire::HANDOFF_MAX_BUNDLE_BYTES
        );
        assert!(TARGET_MESSAGES[2].contains(&delivery::MAX_TARGET_CHARS.to_string()));
        assert!(PURPOSE_MESSAGES[2].contains(&delivery::MAX_PURPOSE_CHARS.to_string()));
        assert!(TOO_MANY_ITEMS.contains(&delivery::MAX_HANDOFF_ITEMS.to_string()));
    }

    fn message(error: WorkbenchError) -> String {
        match error {
            WorkbenchError::Invalid(message) => message,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn the_target_is_one_trimmed_line_checked_raw() {
        assert_eq!(
            target("  Implementation agent  ").unwrap(),
            "Implementation agent"
        );
        assert_eq!(message(target("   ").unwrap_err()), TARGET_MESSAGES[0]);
        assert_eq!(message(target("a\nb").unwrap_err()), TARGET_MESSAGES[1]);
        assert_eq!(message(target("a\tb").unwrap_err()), TARGET_MESSAGES[1]);
        assert_eq!(
            message(target("\u{85}agent").unwrap_err()),
            TARGET_MESSAGES[1],
            "a control character is refused before trimming"
        );
        assert_eq!(target(&"x".repeat(200)).unwrap().chars().count(), 200);
        assert_eq!(
            message(target(&"x".repeat(201)).unwrap_err()),
            TARGET_MESSAGES[2]
        );
        assert_eq!(
            target(&format!(" {} ", "é".repeat(200)))
                .unwrap()
                .chars()
                .count(),
            200,
            "characters, not bytes, after trimming"
        );
    }

    #[test]
    fn the_purpose_is_a_trimmed_block_checked_raw() {
        assert_eq!(purpose("  a\nb \n").unwrap(), "a\nb");
        assert_eq!(message(purpose(" \n ").unwrap_err()), PURPOSE_MESSAGES[0]);
        assert_eq!(
            message(purpose("a\u{b}b").unwrap_err()),
            PURPOSE_MESSAGES[1]
        );
        assert_eq!(message(purpose("a\rb").unwrap_err()), PURPOSE_MESSAGES[1]);
        assert_eq!(purpose(&"x".repeat(2000)).unwrap().chars().count(), 2000);
        assert_eq!(
            message(purpose(&"x".repeat(2001)).unwrap_err()),
            PURPOSE_MESSAGES[2]
        );
    }

    #[test]
    fn selections_refuse_bad_shapes_with_fixed_texts_before_mapping() {
        let draft = |kind| HandoffSelectionWire {
            item: HandoffItemWire::ArtifactDraft {
                artifact_kind: kind,
                version: 1,
            },
            confirmed: true,
        };
        assert_eq!(message(selections(&[]).unwrap_err()), NO_ITEMS);
        assert_eq!(
            message(
                selections(&[
                    draft(BundleArtifactKindV1::Prd),
                    draft(BundleArtifactKindV1::Prd)
                ])
                .unwrap_err()
            ),
            DUPLICATE_ITEM
        );
        assert_eq!(
            selections(&[
                draft(BundleArtifactKindV1::Prd),
                draft(BundleArtifactKindV1::Story)
            ])
            .unwrap()
            .len(),
            2
        );
        let concept = |n: u64| HandoffSelectionWire {
            item: HandoffItemWire::Concept {
                concept: n,
                meanings: vec![HandoffMeaningWire {
                    meaning: n,
                    version: 1,
                }],
            },
            confirmed: false,
        };
        let many: Vec<_> = (1..=33).map(concept).collect();
        assert_eq!(message(selections(&many).unwrap_err()), TOO_MANY_ITEMS);
        assert_eq!(selections(&many[..32]).unwrap().len(), 32);
        assert!(!selections(&many[..1]).unwrap()[0].confirmed);
        // A concept item naming more meanings than any concept can hold.
        let wide = HandoffSelectionWire {
            item: HandoffItemWire::Concept {
                concept: 1,
                meanings: (1..=65)
                    .map(|meaning| HandoffMeaningWire {
                        meaning,
                        version: 1,
                    })
                    .collect(),
            },
            confirmed: true,
        };
        assert_eq!(message(selections(&[wide]).unwrap_err()), SELECTION_CHANGED);
    }
}
