// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A re-delivery is a new cycle (preview, export, delivery statement) that an
//! export links to an earlier, delivered export to the same external target.
//! This module holds what the preview and the export share: the refusals in
//! the member's words, the target comparison (the earlier export's recorded
//! target text against the new one, byte for byte) and the rows that compare
//! the earlier items with the ones a preview would carry. The preview records
//! nothing; the link is recorded only with the export, in the same batch.
use super::records::item_label;
use super::{invalid, selection_changed};
use crate::services::workbench::WorkbenchError;
use crate::{ContentStorePort, GeneratedArtifactKind, Uuid};
use ideapot_domain::access::TopicAccessFacts;
use ideapot_domain::delivery::{
    decide_redelivery_link, DeliveryError, DeliveryState, ExportedItem, LinkRedelivery,
    RedeliveryError,
};
use ideapot_wire::{
    HANDOFF_REDELIVERY_ALREADY, HANDOFF_REDELIVERY_NOT_DELIVERED, HANDOFF_REDELIVERY_NOT_LATEST,
    HANDOFF_REDELIVERY_TARGET_DIFFERS,
};
use std::collections::BTreeMap;

/// The refusal of a re-delivery in the member's words. `previous` is the
/// export number the request named.
pub(super) fn redelivery_error(previous: u64, error: DeliveryError) -> WorkbenchError {
    match error {
        DeliveryError::NotMember => WorkbenchError::NotFound,
        DeliveryError::Redelivery(RedeliveryError::Missing) => selection_changed(),
        DeliveryError::Redelivery(RedeliveryError::NotDelivered) => {
            let [before, after] = HANDOFF_REDELIVERY_NOT_DELIVERED;
            invalid(&format!("{before}{previous}{after}"))
        }
        DeliveryError::Redelivery(RedeliveryError::NotLatest { by }) => {
            let [before, between, after] = HANDOFF_REDELIVERY_NOT_LATEST;
            invalid(&format!("{before}{previous}{between}{by}{after}"))
        }
        DeliveryError::Redelivery(RedeliveryError::TargetDiffers) => {
            let [before, after] = HANDOFF_REDELIVERY_TARGET_DIFFERS;
            invalid(&format!("{before}{previous}{after}"))
        }
        DeliveryError::Redelivery(RedeliveryError::AlreadyRedelivered) => {
            let [before, after] = HANDOFF_REDELIVERY_ALREADY;
            invalid(&format!("{before}{previous}{after}"))
        }
        _ => WorkbenchError::Unavailable,
    }
}

/// Whether `target` (the request's own text, checked for control characters
/// but not trimmed) is byte-identical to the target text the earlier export
/// recorded (which is trimmed). A missing earlier export is `false` (the decision refuses it
/// first); a recorded text that cannot be read is a failed read, never "the
/// targets differ".
pub(super) async fn same_target(
    content: &dyn ContentStorePort,
    state: &DeliveryState,
    previous: u64,
    target: &str,
) -> Result<bool, WorkbenchError> {
    let Some(record) = state.export(previous) else {
        return Ok(false);
    };
    let recorded = content
        .get(&record.exported.target)
        .await?
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(recorded == target)
}

/// The link the next export would record, or the refusal of it: the same
/// domain decision the export makes, so a preview and an export refuse a
/// re-delivery alike.
pub(super) fn check(
    facts: &TopicAccessFacts,
    state: &DeliveryState,
    member: Uuid,
    previous: u64,
    target_matches: bool,
) -> Result<(), WorkbenchError> {
    let export = state.next_export().ok_or(WorkbenchError::Unavailable)?;
    decide_redelivery_link(
        facts,
        state,
        LinkRedelivery {
            topic_id: facts.topic_id,
            linked_by: member,
            previous_export: previous,
            export,
            target_matches,
        },
    )
    .map(|_| ())
    .map_err(|error| redelivery_error(previous, error))
}

/// What names an item across versions: its kind and number, never its
/// version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Official,
    Draft(GeneratedArtifactKind),
    Concept(u64),
    Relation(u64),
}

fn key(item: &ExportedItem) -> Key {
    match item {
        ExportedItem::OfficialRecord { .. } => Key::Official,
        ExportedItem::ArtifactDraft { kind, .. } => Key::Draft(*kind),
        ExportedItem::Concept { concept, .. } => Key::Concept(*concept),
        ExportedItem::Relation { relation, .. } => Key::Relation(*relation),
    }
}

/// The rows of a re-delivery preview: each item the earlier export carried
/// (in its order) as unchanged, as now carried at another version, or no
/// longer carried; then each item carried now that the earlier export did
/// not carry. Labels are numbers and versions only.
pub(super) fn rows(earlier: &[ExportedItem], now: &[ExportedItem]) -> Vec<String> {
    let current: BTreeMap<Key, &ExportedItem> = now.iter().map(|item| (key(item), item)).collect();
    let mut rows = Vec::with_capacity(earlier.len() + now.len());
    for old in earlier {
        rows.push(match current.get(&key(old)) {
            None => format!("Delivered: {} → Not included", item_label(old)),
            Some(new) if same(old, new) => format!("Unchanged: {}", item_label(old)),
            Some(new) => format!("Delivered: {} → Now: {}", item_label(old), item_label(new)),
        });
    }
    let before: Vec<Key> = earlier.iter().map(key).collect();
    for item in now {
        if !before.contains(&key(item)) {
            rows.push(format!("New: {}", item_label(item)));
        }
    }
    rows
}

/// Whether two carried items of the same kind and number are the same
/// version of it: the same official record, the same draft, the same
/// meanings at the same versions, the same relation version.
fn same(old: &ExportedItem, new: &ExportedItem) -> bool {
    match (old, new) {
        (
            ExportedItem::OfficialRecord {
                official_version: a,
                official_event_id: a_event,
            },
            ExportedItem::OfficialRecord {
                official_version: b,
                official_event_id: b_event,
            },
        ) => a == b && a_event == b_event,
        (
            ExportedItem::ArtifactDraft { version: a, .. },
            ExportedItem::ArtifactDraft { version: b, .. },
        ) => a == b,
        (ExportedItem::Concept { meanings: a, .. }, ExportedItem::Concept { meanings: b, .. }) => {
            a == b
        }
        (ExportedItem::Relation { version: a, .. }, ExportedItem::Relation { version: b, .. }) => {
            a == b
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_domain::delivery::ExportedMeaning;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn official(version: u64) -> ExportedItem {
        ExportedItem::OfficialRecord {
            official_version: version,
            official_event_id: id(u128::from(version)),
        }
    }

    fn draft(kind: GeneratedArtifactKind, version: u64) -> ExportedItem {
        ExportedItem::ArtifactDraft {
            kind,
            version,
            draft_event_id: id(100 + u128::from(version)),
        }
    }

    fn concept(concept: u64, meanings: &[(u64, u64)]) -> ExportedItem {
        ExportedItem::Concept {
            concept,
            meanings: meanings
                .iter()
                .map(|(meaning, version)| ExportedMeaning {
                    meaning: *meaning,
                    version: *version,
                })
                .collect(),
        }
    }

    #[test]
    fn rows_say_unchanged_changed_dropped_and_new_in_that_order() {
        let earlier = [
            official(2),
            draft(GeneratedArtifactKind::Prd, 1),
            draft(GeneratedArtifactKind::Ux, 1),
            concept(1, &[(1, 1)]),
            ExportedItem::Relation {
                relation: 1,
                version: 1,
            },
        ];
        let now = [
            official(2),
            draft(GeneratedArtifactKind::Prd, 2),
            concept(1, &[(1, 2), (2, 1)]),
            draft(GeneratedArtifactKind::Story, 1),
        ];
        assert_eq!(
            rows(&earlier, &now),
            [
                "Unchanged: Official record v2",
                "Delivered: PRD draft v1 → Now: PRD draft v2",
                "Delivered: UX draft v1 → Not included",
                "Delivered: Concept 1 (1 meanings) → Now: Concept 1 (2 meanings)",
                "Delivered: Relation 1 v1 → Not included",
                "New: Story draft v1",
            ]
        );
    }

    #[test]
    fn a_draft_of_another_kind_is_another_item() {
        let rows = rows(
            &[draft(GeneratedArtifactKind::Prd, 1)],
            &[draft(GeneratedArtifactKind::Ux, 1)],
        );
        assert_eq!(
            rows,
            ["Delivered: PRD draft v1 → Not included", "New: UX draft v1"]
        );
    }

    #[test]
    fn the_same_meaning_versions_are_unchanged_and_a_new_official_record_is_a_change() {
        assert_eq!(
            rows(&[concept(3, &[(1, 2)])], &[concept(3, &[(1, 2)])]),
            ["Unchanged: Concept 3 (1 meanings)"]
        );
        assert_eq!(
            rows(&[official(1)], &[official(2)]),
            ["Delivered: Official record v1 → Now: Official record v2"]
        );
    }

    #[test]
    fn every_refusal_has_its_own_words_and_a_removed_member_is_not_found() {
        let said = |error| match redelivery_error(1, error) {
            WorkbenchError::Invalid(message) => message,
            other => panic!("expected Invalid, got {other:?}"),
        };
        assert_eq!(
            said(DeliveryError::Redelivery(RedeliveryError::NotDelivered)),
            "Export 1 can't be re-delivered because its delivery was never recorded."
        );
        assert_eq!(
            said(DeliveryError::Redelivery(RedeliveryError::NotLatest {
                by: 2
            })),
            "Export 1 was already re-delivered as Export 2. Start from the latest delivery."
        );
        assert_eq!(
            said(DeliveryError::Redelivery(RedeliveryError::TargetDiffers)),
            "A re-delivery goes to the same external target as Export 1. Start a new handoff for a different target."
        );
        assert_eq!(
            said(DeliveryError::Redelivery(
                RedeliveryError::AlreadyRedelivered
            )),
            "Export 1 was already re-delivered by another export. Reload the handoff."
        );
        assert_eq!(
            said(DeliveryError::Redelivery(RedeliveryError::Missing)),
            "The selection changed. Reload the handoff and choose again."
        );
        assert_eq!(
            redelivery_error(1, DeliveryError::NotMember),
            WorkbenchError::NotFound
        );
        assert_eq!(
            redelivery_error(1, DeliveryError::OutOfOrder),
            WorkbenchError::Unavailable
        );
    }
}
