// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The request digests of the two delivery commands. Every variable-length
//! field is length-prefixed and every number fixed-width big-endian, so no
//! field can borrow bytes from its neighbour. The command id is part of the
//! idempotency key, never of the digest.
use super::super::topic_command::length_prefixed;
use super::Selection;
use crate::{GeneratedArtifactKind, Uuid};
use ideapot_domain::delivery::HandoffItemRef;
use ideapot_kernel::sha2::{Digest, Sha256};

/// Part of the export digest, so a future layout cannot collide.
const EXPORT_DIGEST_VERSION: &str = "handoff-export-v1";
const DELIVERY_DIGEST_VERSION: &str = "handoff-delivery-v1";
/// Names the earlier export number a re-delivery appends to the export layout.
const REDELIVERS_FIELD: &str = "redelivers";

fn kind_code(kind: GeneratedArtifactKind) -> u8 {
    match kind {
        GeneratedArtifactKind::Prd => 0,
        GeneratedArtifactKind::Ux => 1,
        GeneratedArtifactKind::Architecture => 2,
        GeneratedArtifactKind::Epic => 3,
        GeneratedArtifactKind::Story => 4,
    }
}

fn item(hasher: &mut Sha256, item: &HandoffItemRef) {
    match item {
        HandoffItemRef::OfficialRecord { official_version } => {
            hasher.update([0u8]);
            hasher.update(official_version.to_be_bytes());
        }
        HandoffItemRef::ArtifactDraft { kind, version } => {
            hasher.update([1u8, kind_code(*kind)]);
            hasher.update(version.to_be_bytes());
        }
        HandoffItemRef::Concept { concept, meanings } => {
            hasher.update([2u8]);
            hasher.update(concept.to_be_bytes());
            hasher.update((meanings.len() as u64).to_be_bytes());
            for (meaning, version) in meanings {
                hasher.update(meaning.to_be_bytes());
                hasher.update(version.to_be_bytes());
            }
        }
        HandoffItemRef::Relation { relation, version } => {
            hasher.update([3u8]);
            hasher.update(relation.to_be_bytes());
            hasher.update(version.to_be_bytes());
        }
    }
}

/// Digest of one export request: the digest version, the topic, the trimmed
/// target and purpose, every chosen item with its confirmation in the order
/// the member sent them, the submitted bundle digest and, only for a
/// re-delivery, the field name and the earlier export number.
pub(super) fn export_digest(
    topic_id: Uuid,
    target: &str,
    purpose: &str,
    selections: &[Selection],
    bundle_sha256: &str,
    redelivers: Option<u64>,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    length_prefixed(&mut hasher, EXPORT_DIGEST_VERSION);
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, target);
    length_prefixed(&mut hasher, purpose);
    hasher.update((selections.len() as u64).to_be_bytes());
    for selection in selections {
        item(&mut hasher, &selection.item);
        hasher.update([u8::from(selection.confirmed)]);
    }
    length_prefixed(&mut hasher, bundle_sha256);
    // A re-delivery extends the layout; an export that redelivers nothing
    // hashes exactly the bytes it always did.
    if let Some(previous) = redelivers {
        length_prefixed(&mut hasher, REDELIVERS_FIELD);
        hasher.update(previous.to_be_bytes());
    }
    hasher.finalize().into()
}

/// Digest of one delivery statement: the digest version, the topic, the
/// export number, the stated day and the acknowledgement.
pub(super) fn delivery_digest(
    topic_id: Uuid,
    export: u64,
    delivered_on_micros: i64,
    acknowledged: bool,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    length_prefixed(&mut hasher, DELIVERY_DIGEST_VERSION);
    hasher.update(topic_id.as_bytes());
    hasher.update(export.to_be_bytes());
    hasher.update(delivered_on_micros.to_be_bytes());
    hasher.update([u8::from(acknowledged)]);
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The independent oracle: the documented byte layout written out by hand
    /// into one buffer, hashed once. It shares no helper with the production
    /// hasher.
    fn put_text(bytes: &mut Vec<u8>, text: &str) {
        bytes.extend_from_slice(&(text.len() as u64).to_be_bytes());
        bytes.extend_from_slice(text.as_bytes());
    }

    fn put_u64(bytes: &mut Vec<u8>, value: u64) {
        bytes.extend_from_slice(&value.to_be_bytes());
    }

    fn oracle_kind(kind: GeneratedArtifactKind) -> u8 {
        match kind {
            GeneratedArtifactKind::Prd => 0,
            GeneratedArtifactKind::Ux => 1,
            GeneratedArtifactKind::Architecture => 2,
            GeneratedArtifactKind::Epic => 3,
            GeneratedArtifactKind::Story => 4,
        }
    }

    fn export_oracle(
        topic: Uuid,
        target: &str,
        purpose: &str,
        selections: &[Selection],
        sha: &str,
        redelivers: Option<u64>,
    ) -> [u8; 32] {
        let mut bytes = Vec::new();
        put_text(&mut bytes, "handoff-export-v1");
        bytes.extend_from_slice(topic.as_bytes());
        put_text(&mut bytes, target);
        put_text(&mut bytes, purpose);
        put_u64(&mut bytes, selections.len() as u64);
        for selection in selections {
            match &selection.item {
                HandoffItemRef::OfficialRecord { official_version } => {
                    bytes.push(0);
                    put_u64(&mut bytes, *official_version);
                }
                HandoffItemRef::ArtifactDraft { kind, version } => {
                    bytes.push(1);
                    bytes.push(oracle_kind(*kind));
                    put_u64(&mut bytes, *version);
                }
                HandoffItemRef::Concept { concept, meanings } => {
                    bytes.push(2);
                    put_u64(&mut bytes, *concept);
                    put_u64(&mut bytes, meanings.len() as u64);
                    for (meaning, version) in meanings {
                        put_u64(&mut bytes, *meaning);
                        put_u64(&mut bytes, *version);
                    }
                }
                HandoffItemRef::Relation { relation, version } => {
                    bytes.push(3);
                    put_u64(&mut bytes, *relation);
                    put_u64(&mut bytes, *version);
                }
            }
            bytes.push(u8::from(selection.confirmed));
        }
        put_text(&mut bytes, sha);
        if let Some(previous) = redelivers {
            put_text(&mut bytes, "redelivers");
            put_u64(&mut bytes, previous);
        }
        Sha256::digest(&bytes).into()
    }

    fn delivery_oracle(topic: Uuid, export: u64, delivered_on: i64, ack: bool) -> [u8; 32] {
        let mut bytes = Vec::new();
        put_text(&mut bytes, "handoff-delivery-v1");
        bytes.extend_from_slice(topic.as_bytes());
        put_u64(&mut bytes, export);
        bytes.extend_from_slice(&delivered_on.to_be_bytes());
        bytes.push(u8::from(ack));
        Sha256::digest(&bytes).into()
    }

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn topic() -> Uuid {
        Uuid::from_u128(0x0011_2233_4455_6677_8899_aabb_ccdd_eeff)
    }

    fn every_item() -> Vec<Selection> {
        let mut items = vec![Selection {
            item: HandoffItemRef::OfficialRecord {
                official_version: 7,
            },
            confirmed: true,
        }];
        for (index, kind) in [
            GeneratedArtifactKind::Prd,
            GeneratedArtifactKind::Ux,
            GeneratedArtifactKind::Architecture,
            GeneratedArtifactKind::Epic,
            GeneratedArtifactKind::Story,
        ]
        .into_iter()
        .enumerate()
        {
            items.push(Selection {
                item: HandoffItemRef::ArtifactDraft {
                    kind,
                    version: index as u64 + 2,
                },
                confirmed: true,
            });
        }
        items.push(Selection {
            item: HandoffItemRef::Concept {
                concept: 3,
                meanings: vec![(1, 2), (4, 1)],
            },
            confirmed: false,
        });
        items.push(Selection {
            item: HandoffItemRef::Relation {
                relation: 9,
                version: 5,
            },
            confirmed: true,
        });
        items
    }

    #[test]
    fn export_digest_equals_the_hand_written_layout_for_every_item_kind() {
        let items = every_item();
        assert_eq!(
            export_digest(topic(), "Agent", "Build it\nwell", &items, SHA, None),
            export_oracle(topic(), "Agent", "Build it\nwell", &items, SHA, None)
        );
        // Each item alone, so a wrong tag or kind code cannot hide behind
        // another item's bytes.
        for selection in &items {
            let one = std::slice::from_ref(selection);
            assert_eq!(
                export_digest(topic(), "t", "p", one, SHA, None),
                export_oracle(topic(), "t", "p", one, SHA, None),
                "{selection:?}"
            );
        }
    }

    /// A re-delivery appends exactly the field name and the earlier export
    /// number; an export that redelivers nothing hashes the layout it always
    /// did (a fixed digest recorded before the field existed).
    #[test]
    fn a_re_delivery_extends_the_export_digest_and_nothing_else_changes() {
        let items = every_item();
        for previous in [1_u64, 2, u64::MAX] {
            assert_eq!(
                export_digest(topic(), "Agent", "Purpose", &items, SHA, Some(previous)),
                export_oracle(topic(), "Agent", "Purpose", &items, SHA, Some(previous))
            );
        }
        let plain = export_digest(topic(), "Agent", "Purpose", &items, SHA, None);
        let one = export_digest(topic(), "Agent", "Purpose", &items, SHA, Some(1));
        let two = export_digest(topic(), "Agent", "Purpose", &items, SHA, Some(2));
        assert_ne!(plain, one, "the same export is a different request");
        assert_ne!(one, two, "the earlier export number is part of the request");
        // The same layout as before the field existed, written once more by
        // hand without the extension.
        let mut bytes = Vec::new();
        put_text(&mut bytes, "handoff-export-v1");
        bytes.extend_from_slice(topic().as_bytes());
        put_text(&mut bytes, "t");
        put_text(&mut bytes, "p");
        put_u64(&mut bytes, 0);
        put_text(&mut bytes, SHA);
        let expected: [u8; 32] = Sha256::digest(&bytes).into();
        assert_eq!(export_digest(topic(), "t", "p", &[], SHA, None), expected);
    }

    #[test]
    fn delivery_digest_equals_the_hand_written_layout() {
        for (export, day, ack) in [
            (1, 86_400_000_000_i64, true),
            (u64::MAX, i64::MAX, false),
            (42, -86_400_000_000, true),
        ] {
            assert_eq!(
                delivery_digest(topic(), export, day, ack),
                delivery_oracle(topic(), export, day, ack)
            );
        }
    }

    #[test]
    fn every_export_field_and_the_item_order_change_the_digest() {
        let items = every_item();
        let base = export_digest(topic(), "Agent", "Purpose", &items, SHA, None);
        let mut seen = vec![base];
        let mut differs = |digest: [u8; 32], what: &str| {
            assert!(!seen.contains(&digest), "{what} did not change the digest");
            seen.push(digest);
        };
        differs(
            export_digest(Uuid::from_u128(1), "Agent", "Purpose", &items, SHA, None),
            "topic",
        );
        differs(
            export_digest(topic(), "Agent2", "Purpose", &items, SHA, None),
            "target",
        );
        differs(
            export_digest(topic(), "Agent", "Purpose2", &items, SHA, None),
            "purpose",
        );
        // Length prefixes: moving a character between target and purpose.
        differs(
            export_digest(topic(), "AgentP", "urpose", &items, SHA, None),
            "target/purpose boundary",
        );
        let other_sha = SHA.replace('0', "f");
        differs(
            export_digest(topic(), "Agent", "Purpose", &items, &other_sha, None),
            "bundle digest",
        );
        let mut reversed = items.clone();
        reversed.reverse();
        differs(
            export_digest(topic(), "Agent", "Purpose", &reversed, SHA, None),
            "item order",
        );
        differs(
            export_digest(
                topic(),
                "Agent",
                "Purpose",
                &items[..items.len() - 1],
                SHA,
                None,
            ),
            "item count",
        );
        for index in 0..items.len() {
            let mut flipped = items.clone();
            flipped[index].confirmed = !flipped[index].confirmed;
            differs(
                export_digest(topic(), "Agent", "Purpose", &flipped, SHA, None),
                "a confirmation",
            );
            let mut bumped = items.clone();
            bumped[index].item = match bumped[index].item.clone() {
                HandoffItemRef::OfficialRecord { official_version } => {
                    HandoffItemRef::OfficialRecord {
                        official_version: official_version + 100,
                    }
                }
                HandoffItemRef::ArtifactDraft { kind, version } => HandoffItemRef::ArtifactDraft {
                    kind,
                    version: version + 100,
                },
                HandoffItemRef::Concept { concept, meanings } => HandoffItemRef::Concept {
                    concept,
                    meanings: meanings
                        .into_iter()
                        .map(|(meaning, version)| (meaning, version + 100))
                        .collect(),
                },
                HandoffItemRef::Relation { relation, version } => HandoffItemRef::Relation {
                    relation,
                    version: version + 100,
                },
            };
            differs(
                export_digest(topic(), "Agent", "Purpose", &bumped, SHA, None),
                "an item version",
            );
        }
        // The draft kind, not only the number, names a draft.
        let prd = [Selection {
            item: HandoffItemRef::ArtifactDraft {
                kind: GeneratedArtifactKind::Prd,
                version: 1,
            },
            confirmed: true,
        }];
        let ux = [Selection {
            item: HandoffItemRef::ArtifactDraft {
                kind: GeneratedArtifactKind::Ux,
                version: 1,
            },
            confirmed: true,
        }];
        assert_ne!(
            export_digest(topic(), "a", "b", &prd, SHA, None),
            export_digest(topic(), "a", "b", &ux, SHA, None)
        );
        // The meaning list, not only its versions.
        let meanings = |meanings: Vec<(u64, u64)>| {
            [Selection {
                item: HandoffItemRef::Concept {
                    concept: 1,
                    meanings,
                },
                confirmed: true,
            }]
        };
        assert_ne!(
            export_digest(
                topic(),
                "a",
                "b",
                &meanings(vec![(1, 1), (2, 1)]),
                SHA,
                None
            ),
            export_digest(
                topic(),
                "a",
                "b",
                &meanings(vec![(2, 1), (1, 1)]),
                SHA,
                None
            )
        );
        assert_ne!(
            export_digest(topic(), "a", "b", &meanings(vec![(1, 1)]), SHA, None),
            export_digest(
                topic(),
                "a",
                "b",
                &meanings(vec![(1, 1), (2, 1)]),
                SHA,
                None
            )
        );
    }

    #[test]
    fn every_delivery_field_changes_the_digest() {
        let base = delivery_digest(topic(), 1, 86_400_000_000, true);
        for (digest, what) in [
            (
                delivery_digest(Uuid::from_u128(1), 1, 86_400_000_000, true),
                "topic",
            ),
            (delivery_digest(topic(), 2, 86_400_000_000, true), "export"),
            (delivery_digest(topic(), 1, 172_800_000_000, true), "day"),
            (
                delivery_digest(topic(), 1, 86_400_000_000, false),
                "acknowledgement",
            ),
        ] {
            assert_ne!(digest, base, "{what} did not change the digest");
        }
    }

    #[test]
    fn the_two_commands_never_share_a_digest_and_carry_no_command_id() {
        // Neither function takes a command id: it is part of the idempotency
        // key only. The version strings keep the two layouts apart even for
        // the smallest inputs.
        let export = export_digest(topic(), "", "", &[], "", None);
        let delivery = delivery_digest(topic(), 0, 0, false);
        assert_ne!(export, delivery);
        assert_eq!(export, export_oracle(topic(), "", "", &[], "", None));
        assert_eq!(delivery, delivery_oracle(topic(), 0, 0, false));
        // Deterministic: the same input gives the same digest.
        assert_eq!(
            export_digest(topic(), "a", "b", &every_item(), SHA, None),
            export_digest(topic(), "a", "b", &every_item(), SHA, None)
        );
    }
}
