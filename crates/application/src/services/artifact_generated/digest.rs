// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::topic_command::length_prefixed;
use super::{
    GenerateArtifactRequest, MarkArtifactRequest, UpdateArtifactRequest, DIGEST_VERSION,
    MARK_DIGEST_VERSION, UPDATE_DIGEST_VERSION,
};
use crate::GeneratedArtifactKind;
use ideapot_kernel::sha2::{Digest, Sha256};

/// The kind's digest text; the only kind of this version is `prd`.
fn kind_text(kind: GeneratedArtifactKind) -> &'static str {
    match kind {
        GeneratedArtifactKind::Prd => "prd",
    }
}

/// Digest of one generation request: the digest version, the topic, the
/// checked kind and the three versions the member read, with the kind
/// length-prefixed so no field can borrow bytes from its neighbour.
pub(super) fn generate_digest(
    request: &GenerateArtifactRequest,
    kind: GeneratedArtifactKind,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    length_prefixed(&mut hasher, DIGEST_VERSION);
    hasher.update(request.topic_id.as_bytes());
    length_prefixed(&mut hasher, kind_text(kind));
    hasher.update(request.topic_version.to_be_bytes());
    hasher.update(request.official_version.to_be_bytes());
    hasher.update(request.generated_version.to_be_bytes());
    hasher.finalize().into()
}

/// Digest of one update: the digest version, the topic and every version the
/// member read (the base draft and the three expected versions).
pub(super) fn update_digest(request: &UpdateArtifactRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    length_prefixed(&mut hasher, UPDATE_DIGEST_VERSION);
    hasher.update(request.topic_id.as_bytes());
    for value in [
        request.base_version,
        request.topic_version,
        request.official_version,
        request.generated_version,
    ] {
        hasher.update(value.to_be_bytes());
    }
    hasher.finalize().into()
}

/// Digest of one official mark: the digest version, the topic, the exact
/// draft version and the three expected versions.
pub(super) fn mark_digest(request: &MarkArtifactRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    length_prefixed(&mut hasher, MARK_DIGEST_VERSION);
    hasher.update(request.topic_id.as_bytes());
    for value in [
        request.version,
        request.topic_version,
        request.official_version,
        request.generated_version,
    ] {
        hasher.update(value.to_be_bytes());
    }
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Uuid;

    fn request() -> GenerateArtifactRequest {
        GenerateArtifactRequest {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::from_u128(2),
            kind: "prd".into(),
            topic_version: 5,
            official_version: 3,
            generated_version: 0,
        }
    }

    #[test]
    fn digest_covers_the_topic_and_every_expected_version_but_not_the_command_id() {
        let base = generate_digest(&request(), GeneratedArtifactKind::Prd);
        let mut other = request();
        other.command_id = Uuid::from_u128(9);
        assert_eq!(base, generate_digest(&other, GeneratedArtifactKind::Prd));
        for change in [
            |r: &mut GenerateArtifactRequest| r.topic_id = Uuid::from_u128(7),
            |r: &mut GenerateArtifactRequest| r.topic_version += 1,
            |r: &mut GenerateArtifactRequest| r.official_version += 1,
            |r: &mut GenerateArtifactRequest| r.generated_version += 1,
        ] {
            let mut changed = request();
            change(&mut changed);
            assert_ne!(base, generate_digest(&changed, GeneratedArtifactKind::Prd));
        }
    }

    #[test]
    fn update_and_mark_digests_cover_every_field_and_differ_from_each_other() {
        let update = UpdateArtifactRequest {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::from_u128(2),
            base_version: 2,
            topic_version: 5,
            official_version: 3,
            generated_version: 4,
        };
        let base = update_digest(&update);
        let mut other = update.clone();
        other.command_id = Uuid::from_u128(9);
        assert_eq!(base, update_digest(&other), "the command id is the key");
        for change in [
            |r: &mut UpdateArtifactRequest| r.topic_id = Uuid::from_u128(7),
            |r: &mut UpdateArtifactRequest| r.base_version += 1,
            |r: &mut UpdateArtifactRequest| r.topic_version += 1,
            |r: &mut UpdateArtifactRequest| r.official_version += 1,
            |r: &mut UpdateArtifactRequest| r.generated_version += 1,
        ] {
            let mut changed = update.clone();
            change(&mut changed);
            assert_ne!(base, update_digest(&changed));
        }
        let mark = MarkArtifactRequest {
            topic_id: update.topic_id,
            command_id: update.command_id,
            version: update.base_version,
            topic_version: update.topic_version,
            official_version: update.official_version,
            generated_version: update.generated_version,
        };
        let marked = mark_digest(&mark);
        assert_ne!(marked, base, "the same numbers are another command");
        for change in [
            |r: &mut MarkArtifactRequest| r.topic_id = Uuid::from_u128(7),
            |r: &mut MarkArtifactRequest| r.version += 1,
            |r: &mut MarkArtifactRequest| r.topic_version += 1,
            |r: &mut MarkArtifactRequest| r.official_version += 1,
            |r: &mut MarkArtifactRequest| r.generated_version += 1,
        ] {
            let mut changed = mark.clone();
            change(&mut changed);
            assert_ne!(marked, mark_digest(&changed));
        }
    }
}
