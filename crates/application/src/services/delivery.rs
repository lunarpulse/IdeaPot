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
//! A re-delivery is a new cycle that links an export to the earlier,
//! delivered export it re-delivers (same target text, byte for byte): the link
//! is the one extra fact (`HandoffRedeliveryLinked`), written in the export's
//! own atomic batch. What changed since a delivery is never stored: `compare`
//! derives it on every read from the export's recorded items, versions and
//! inputs, the same for every member.
//!
//! The service holds the workbench read, access, content and clock ports and
//! never an AI-session port, so private-session content cannot be read here.
//! One request takes one full workbench snapshot and one light access recheck
//! after every text is read: a viewer removed meanwhile is `not found`, a
//! topic that advanced is a `Conflict`, and no partial result escapes.
//!
//! Exporting and confirming a delivery are the two commands that record
//! (`export_handoff`, `confirm_handoff_delivery`): an export judges the same
//! request again with the one judgement the preview uses, on the command's own
//! member snapshot, and records the exact bytes' digest, items, versions and
//! recorded inputs on the topic's delivery stream; a delivery statement is the
//! member's own word that they gave one exported file to its recipient. The
//! product never sends a bundle and never learns whether it arrived.
mod bundle;
mod commands;
pub(crate) mod compare;
mod digest;
mod items;
mod read;
mod records;
mod redelivery;

pub use commands::{confirm_handoff_delivery, export_handoff};
pub(crate) use items::Context;
pub use read::HandoffService;
pub(crate) use records::pending_and_heads;

use super::workbench::WorkbenchError;
use super::{one_line, text_block, LineProblem};
use crate::{
    AccessReadPort, ClockPort, CommitPort, ContentStorePort, DomainEvent, GeneratedArtifactKind,
    IdPort, PortError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::delivery::{
    self, delivery_stream_id, DeliveryState, HandoffItemRef, SelectionError,
};
use ideapot_kernel::Uuid;
use ideapot_wire::{BundleArtifactKindV1, HandoffItemWire, HandoffSelectionWire};

const SERVICE: &str = "delivery";
const NOT_HUMAN_EXPORT: &str = "Only a person can export a handoff bundle.";
const NOT_HUMAN_DELIVERY: &str = "Only a person can record a delivery.";
/// The refusals of an export and of a delivery statement in the member's
/// words; each is also a constant of the web screen.
pub(crate) const PREVIEW_AGAIN: &str = "Preview the bundle again before exporting.";
pub(crate) const CONFIRM_EVERY_ITEM: &str =
    "Confirm external sharing of every chosen item before exporting.";
pub(crate) const NOT_ALL_INCLUDED: &str =
    "Not exported: some chosen items can no longer be included. Preview again to see why.";
pub(crate) const BUNDLE_CHANGED: &str =
    "Not exported: the bundle changed since your preview. Preview again before exporting.";
pub(crate) const ENTER_DELIVERY_DATE: &str = "Enter the delivery date.";
pub(crate) const DELIVERED_IN_FUTURE: &str = "The delivery date cannot be later than today.";
pub(crate) const DELIVERED_BEFORE_EXPORT: &str =
    "The delivery date cannot be earlier than the day of the export.";
pub(crate) const CONFIRM_FILE: &str = "Confirm that you gave exactly this file to the recipient.";
pub(crate) const ALREADY_DELIVERED: &str = "This export is already recorded as delivered.";
pub(crate) const EXPORT_CHANGED: &str = "The export changed. Reload the handoff.";

/// The ports an export or a delivery statement commits and reads through.
/// `access` is the one light access recheck a retried export takes before it
/// hands back the bundle bytes.
#[derive(Clone, Copy)]
pub struct HandoffPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub access: &'a dyn AccessReadPort,
    pub content: &'a dyn ContentStorePort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// Export the bundle of the chosen and confirmed items a member previewed.
/// `bundle_sha256` is the digest the preview showed; the export is recorded
/// only when the bundle built now has exactly those bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportHandoffRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub target: String,
    pub purpose: String,
    pub items: Vec<HandoffSelectionWire>,
    pub bundle_sha256: String,
    /// The earlier, delivered export this export re-delivers, when it does.
    pub redelivers: Option<u64>,
}

/// Receipt of an export: its number, the digest and the exact bytes. The bytes
/// are `None` only on a retry of an earlier export whose bytes today's
/// judgement no longer builds; the cursor is filled from the commit receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffExportReceipt {
    pub export: u64,
    pub bundle_sha256: String,
    pub bundle_json: Option<String>,
    pub cursor: String,
}

/// State that the file of export `export` was given to its recipient on the
/// UTC day starting at `delivered_on_micros`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmHandoffDeliveryRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub export: u64,
    pub delivered_on_micros: i64,
    pub acknowledged: bool,
}

/// Receipt of a delivery statement: its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffDeliveryReceipt {
    pub delivery: u64,
    pub cursor: String,
}

/// The delivery stream of the snapshot's topic, folded in ledger order from
/// the snapshot the caller already holds. A delivery event of another stream
/// or topic, or one the fold rejects, is a storage fault, never skipped.
pub(crate) fn fold_delivery(snapshot: &WorkbenchSnapshot) -> Result<DeliveryState, WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = delivery_stream_id(topic_id);
    let mut state = DeliveryState::default();
    for recorded in &snapshot.events {
        if let DomainEvent::Delivery(event) = &recorded.event {
            if recorded.header.stream_id != stream_id || event.topic_id() != topic_id {
                return Err(WorkbenchError::Unavailable);
            }
            delivery::evolve(
                &mut state,
                recorded.header.event_id,
                recorded.header.recorded_at,
                event,
            )
            .map_err(|_| WorkbenchError::Unavailable)?;
        }
    }
    Ok(state)
}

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

/// The raw refusal of a selection the caps already rule out.
pub(crate) fn selection_changed() -> WorkbenchError {
    invalid(SELECTION_CHANGED)
}

/// Why the one judgement did not judge a request: the selection no longer
/// names what it named on this snapshot (an item that names nothing, or one
/// resting on a source not written for every member), or a read failed. Kept
/// typed so a caller words the refusal itself and never mistakes a failed
/// read, or another `Invalid`, for it.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    SelectionChanged,
    Failed(WorkbenchError),
}

impl From<WorkbenchError> for Refusal {
    fn from(error: WorkbenchError) -> Self {
        Self::Failed(error)
    }
}

impl From<PortError> for Refusal {
    fn from(error: PortError) -> Self {
        Self::Failed(error.into())
    }
}

impl Refusal {
    /// The refusal as a read words it (the preview).
    fn into_read_error(self) -> WorkbenchError {
        match self {
            Self::SelectionChanged => selection_changed(),
            Self::Failed(error) => error,
        }
    }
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
