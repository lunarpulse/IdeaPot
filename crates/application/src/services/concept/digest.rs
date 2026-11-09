// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request digests: a command-specific v1 tag, then every logical input in
//! order with length-prefixed text. The candidate snapshot is part of the
//! digest only when the request chooses sources (it is not judged otherwise),
//! followed by the count and then each choice's kind, handle and version in
//! request order.
use super::{AddMeaningRequest, CorrectMeaningRequest, CreateConceptRequest};
use crate::services::topic_command::length_prefixed;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{ConceptSourceChoiceWire, ConceptSourceKindWire};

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
