// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request digests: a command-specific v1 tag, then every logical input in
//! order with length-prefixed text. The candidate snapshot is part of the
//! digest only when the request chooses sources (it is not judged otherwise),
//! followed by the count and then each choice's kind, handle and version in
//! request order.
use super::{
    AddMeaningRequest, CorrectLinkRequest, CorrectMeaningRequest, CorrectRelationRequest,
    CreateConceptRequest, RecordLinkRequest, RecordRelationRequest, RetractLinkRequest,
    RetractRelationRequest,
};
use crate::services::topic_command::length_prefixed;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    ConceptSourceChoiceWire, ConceptSourceKindWire, LinkTargetChoiceWire, LinkTargetKindWire,
    MeaningEndWire, RelationTypeWire,
};

fn sources(hasher: &mut Sha256, candidate_snapshot: u64, choices: &[ConceptSourceChoiceWire]) {
    hasher.update((choices.len() as u64).to_be_bytes());
    if choices.is_empty() {
        return;
    }
    hasher.update(candidate_snapshot.to_be_bytes());
    for choice in choices {
        hasher.update([match choice.kind {
            ConceptSourceKindWire::Statement => 1u8,
            ConceptSourceKindWire::Material => 2u8,
        }]);
        hasher.update(choice.handle.to_be_bytes());
        hasher.update(choice.version.to_be_bytes());
    }
}

pub(super) fn create_digest(request: &CreateConceptRequest, term: &str, text: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-create-v1");
    hasher.update(request.topic_id.as_bytes());
    length_prefixed(&mut hasher, term);
    length_prefixed(&mut hasher, text);
    sources(&mut hasher, request.candidate_snapshot, &request.sources);
    hasher.finalize().into()
}

pub(super) fn add_digest(request: &AddMeaningRequest, text: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-add-meaning-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.concept.to_be_bytes());
    length_prefixed(&mut hasher, text);
    sources(&mut hasher, request.candidate_snapshot, &request.sources);
    hasher.finalize().into()
}

pub(super) fn correct_digest(
    request: &CorrectMeaningRequest,
    text: &str,
    reason: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-correct-meaning-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.concept.to_be_bytes());
    hasher.update(request.meaning.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    length_prefixed(&mut hasher, text);
    length_prefixed(&mut hasher, reason);
    sources(&mut hasher, request.candidate_snapshot, &request.sources);
    hasher.finalize().into()
}

fn end(hasher: &mut Sha256, end: &MeaningEndWire) {
    hasher.update(end.concept.to_be_bytes());
    hasher.update(end.meaning.to_be_bytes());
    hasher.update(end.version.to_be_bytes());
}

fn relation_type(hasher: &mut Sha256, relation_type: RelationTypeWire) {
    hasher.update([match relation_type {
        RelationTypeWire::DependsOn => 1u8,
        RelationTypeWire::Disputes => 2u8,
        RelationTypeWire::RelatedTo => 3u8,
    }]);
}

fn target(hasher: &mut Sha256, target: &LinkTargetChoiceWire, target_snapshot: u64) {
    hasher.update([match target.kind {
        LinkTargetKindWire::Claim => 1u8,
        LinkTargetKindWire::Decision => 2u8,
        LinkTargetKindWire::Official => 3u8,
        LinkTargetKindWire::Statement => 4u8,
    }]);
    hasher.update(target.handle.to_be_bytes());
    hasher.update(target.version.to_be_bytes());
    hasher.update(target_snapshot.to_be_bytes());
}

/// The condition is optional: a marker byte, then the length-prefixed text.
fn condition(hasher: &mut Sha256, condition: Option<&str>) {
    match condition {
        Some(text) => {
            hasher.update([1u8]);
            length_prefixed(hasher, text);
        }
        None => hasher.update([0u8]),
    }
}

pub(super) fn record_relation_digest(
    request: &RecordRelationRequest,
    text: Option<&str>,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-record-relation-v1");
    hasher.update(request.topic_id.as_bytes());
    end(&mut hasher, &request.from);
    end(&mut hasher, &request.to);
    relation_type(&mut hasher, request.relation_type);
    condition(&mut hasher, text);
    sources(&mut hasher, request.candidate_snapshot, &request.sources);
    hasher.finalize().into()
}

pub(super) fn correct_relation_digest(
    request: &CorrectRelationRequest,
    text: Option<&str>,
    reason: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-correct-relation-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.relation.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    end(&mut hasher, &request.from);
    end(&mut hasher, &request.to);
    relation_type(&mut hasher, request.relation_type);
    condition(&mut hasher, text);
    length_prefixed(&mut hasher, reason);
    sources(&mut hasher, request.candidate_snapshot, &request.sources);
    hasher.finalize().into()
}

pub(super) fn retract_relation_digest(request: &RetractRelationRequest, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-retract-relation-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.relation.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
}

pub(super) fn record_link_digest(request: &RecordLinkRequest, text: Option<&str>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-record-link-v1");
    hasher.update(request.topic_id.as_bytes());
    end(&mut hasher, &request.meaning);
    target(&mut hasher, &request.target, request.target_snapshot);
    condition(&mut hasher, text);
    sources(&mut hasher, request.candidate_snapshot, &request.sources);
    hasher.finalize().into()
}

pub(super) fn correct_link_digest(
    request: &CorrectLinkRequest,
    text: Option<&str>,
    reason: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-correct-link-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.link.to_be_bytes());
    hasher.update(request.link_snapshot.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    end(&mut hasher, &request.meaning);
    target(&mut hasher, &request.target, request.target_snapshot);
    condition(&mut hasher, text);
    length_prefixed(&mut hasher, reason);
    sources(&mut hasher, request.candidate_snapshot, &request.sources);
    hasher.finalize().into()
}

pub(super) fn retract_link_digest(request: &RetractLinkRequest, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-retract-link-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.link.to_be_bytes());
    hasher.update(request.link_snapshot.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
}
