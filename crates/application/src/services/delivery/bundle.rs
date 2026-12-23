// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The bundle of one preview: assembled from the parts of the allowed items
//! only, in the fixed item order, as typed wire structs, and encoded once as
//! pretty JSON whose SHA-256 names exactly those bytes. Nothing here depends
//! on the viewer or on the order the items were chosen in.
use super::invalid;
use super::items::Part;
use crate::services::artifact_generated::GeneratedInputs;
use crate::services::workbench::WorkbenchError;
use ideapot_domain::delivery::MAX_BUNDLE_BYTES;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    BundleHandoffV1, BundleScopeV1, BundleTopicV1, HandoffBundleV1, MessageCodeWire,
    HANDOFF_BUNDLE_FORMAT, HANDOFF_BUNDLE_SCHEMA_VERSION, HANDOFF_SCOPE_NOTICE,
    HANDOFF_STATES_NOTICE,
};
use std::fmt::Write as _;

/// The topic header a bundle carries: the topic's title and its current
/// purpose, and the version the preview was judged on.
pub(super) struct TopicHeader {
    pub title: String,
    pub purpose: String,
    pub context_version: u64,
}

/// The bundle of `parts` (already in item order), `None` when nothing is
/// allowed.
pub(super) fn assemble(
    target: String,
    purpose: String,
    topic: TopicHeader,
    parts: Vec<Part>,
    inputs: &GeneratedInputs,
) -> Option<HandoffBundleV1> {
    let mut included = Vec::with_capacity(parts.len());
    let mut official_record = None;
    let mut artifacts = Vec::new();
    let mut concepts = Vec::new();
    let mut relations = Vec::new();
    for part in parts {
        match part {
            Part::Official(official) => {
                included.push(format!("official-record-v{}", official.official_version));
                official_record = Some(*official);
            }
            Part::Draft(draft) => {
                included.push(format!("{}-draft-v{}", draft.kind.as_str(), draft.version));
                artifacts.push(*draft);
            }
            Part::Concept(concept) => {
                included.push(format!("concept-{}", concept.concept));
                concepts.push(*concept);
            }
            Part::Relation(relation) => {
                included.push(format!("relation-{}", relation.relation));
                relations.push(*relation);
            }
            Part::Missing => {}
        }
    }
    if included.is_empty() {
        return None;
    }
    let omissions = if official_record.is_some() {
        inputs.omissions()
    } else {
        Vec::new()
    };
    Some(HandoffBundleV1 {
        schema_version: HANDOFF_BUNDLE_SCHEMA_VERSION,
        format: HANDOFF_BUNDLE_FORMAT.into(),
        handoff: BundleHandoffV1 { target, purpose },
        topic: BundleTopicV1 {
            title: topic.title,
            purpose: topic.purpose,
            context_version: topic.context_version,
        },
        allowed_scope: BundleScopeV1 {
            included,
            grants_write: false,
            grants_execution: false,
            recallable: false,
            notice: HANDOFF_SCOPE_NOTICE.into(),
        },
        states_notice: HANDOFF_STATES_NOTICE.into(),
        official_record,
        artifacts,
        concepts,
        relations,
        omissions,
    })
}

/// The bundle's canonical text and the lower-case hex SHA-256 of its bytes.
/// A bundle over [`MAX_BUNDLE_BYTES`] is the one `Invalid`.
pub(super) fn encode(bundle: &HandoffBundleV1) -> Result<(String, String), WorkbenchError> {
    let json = bundle
        .to_pretty_json()
        .map_err(|_| WorkbenchError::Unavailable)?;
    if json.len() > MAX_BUNDLE_BYTES {
        return Err(invalid(MessageCodeWire::HandoffTooLarge));
    }
    let sha = sha256_hex(json.as_bytes());
    Ok((json, sha))
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::{BundleConceptV1, BundleMeaningV1};

    fn bundle(text: String) -> HandoffBundleV1 {
        let parts = vec![Part::Concept(Box::new(BundleConceptV1 {
            concept: 1,
            term: "Account".into(),
            meanings: vec![BundleMeaningV1 {
                meaning: 1,
                version: 1,
                text,
                sources: Vec::new(),
            }],
        }))];
        assemble(
            "agent".into(),
            "plan".into(),
            TopicHeader {
                title: "Pilot".into(),
                purpose: "Decide".into(),
                context_version: 3,
            },
            parts,
            &GeneratedInputs::empty(),
        )
        .expect("a bundle")
    }

    #[test]
    fn the_sha_names_the_pretty_json_bytes_and_a_known_digest() {
        // SHA-256 of "abc" (FIPS 180-2 test vector).
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let bundle = bundle("small".into());
        let (json, sha) = encode(&bundle).expect("encoded");
        assert_eq!(json, serde_json::to_string_pretty(&bundle).unwrap());
        assert_eq!(sha.len(), 64);
        assert!(sha.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        assert_eq!(sha, sha256_hex(json.as_bytes()));
    }

    #[test]
    fn a_bundle_over_two_mebibytes_is_the_one_fixed_invalid() {
        let overhead = serde_json::to_string_pretty(&bundle(String::new()))
            .unwrap()
            .len();
        let exactly = bundle("x".repeat(MAX_BUNDLE_BYTES - overhead));
        assert_eq!(
            serde_json::to_string_pretty(&exactly).unwrap().len(),
            MAX_BUNDLE_BYTES
        );
        assert!(encode(&exactly).is_ok(), "the limit itself is allowed");
        let over = bundle("x".repeat(MAX_BUNDLE_BYTES - overhead + 1));
        assert_eq!(
            encode(&over).unwrap_err(),
            WorkbenchError::Invalid(MessageCodeWire::HandoffTooLarge)
        );
    }

    #[test]
    fn nothing_allowed_is_no_bundle_and_parts_keep_the_item_order() {
        let header = || TopicHeader {
            title: "t".into(),
            purpose: "p".into(),
            context_version: 1,
        };
        assert!(assemble(
            "a".into(),
            "b".into(),
            header(),
            vec![Part::Missing],
            &GeneratedInputs::empty()
        )
        .is_none());
        let bundle = bundle("x".into());
        assert_eq!(bundle.allowed_scope.included, ["concept-1"]);
        assert!(bundle.omissions.is_empty());
        assert!(bundle.official_record.is_none());
    }
}
