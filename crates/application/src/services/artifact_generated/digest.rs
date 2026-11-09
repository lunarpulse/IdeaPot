// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::topic_command::length_prefixed;
use super::kind::request_text;
use super::{
    GenerateArtifactRequest, MarkArtifactRequest, UpdateArtifactRequest, DIGEST_VERSION,
    MARK_DIGEST_VERSION, UPDATE_DIGEST_VERSION,
};
use crate::GeneratedArtifactKind;
use ideapot_kernel::sha2::{Digest, Sha256};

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
    length_prefixed(&mut hasher, request_text(kind));
    hasher.update(request.topic_version.to_be_bytes());
    hasher.update(request.official_version.to_be_bytes());
    hasher.update(request.generated_version.to_be_bytes());
    hasher.finalize().into()
}

/// Adds the kind of an update or a mark after its numbers. A PRD adds nothing
/// (its digest is the one recorded before other kinds existed, so a retry of
/// an earlier PRD command still replays); any other kind adds its
/// length-prefixed request text, so the same numbers of two kinds are two
/// different commands.
fn add_kind(hasher: &mut Sha256, kind: GeneratedArtifactKind) {
    if kind != GeneratedArtifactKind::Prd {
        length_prefixed(hasher, request_text(kind));
    }
}

/// Digest of one update: the digest version, the topic and every version the
/// member read (the base draft and the three expected versions), then the
/// kind of the draft.
pub(super) fn update_digest(
    request: &UpdateArtifactRequest,
    kind: GeneratedArtifactKind,
) -> [u8; 32] {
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
    add_kind(&mut hasher, kind);
    hasher.finalize().into()
}

/// Digest of one official mark: the digest version, the topic, the exact
/// draft version and the three expected versions, then the kind of the draft.
pub(super) fn mark_digest(request: &MarkArtifactRequest, kind: GeneratedArtifactKind) -> [u8; 32] {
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
    add_kind(&mut hasher, kind);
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
            kind: "prd".into(),
            base_version: 2,
            topic_version: 5,
            official_version: 3,
            generated_version: 4,
        };
        let prd = GeneratedArtifactKind::Prd;
        let base = update_digest(&update, prd);
        let mut other = update.clone();
        other.command_id = Uuid::from_u128(9);
        assert_eq!(
            base,
            update_digest(&other, prd),
            "the command id is the key"
        );
        for change in [
            |r: &mut UpdateArtifactRequest| r.topic_id = Uuid::from_u128(7),
            |r: &mut UpdateArtifactRequest| r.base_version += 1,
            |r: &mut UpdateArtifactRequest| r.topic_version += 1,
            |r: &mut UpdateArtifactRequest| r.official_version += 1,
            |r: &mut UpdateArtifactRequest| r.generated_version += 1,
        ] {
            let mut changed = update.clone();
            change(&mut changed);
            assert_ne!(base, update_digest(&changed, prd));
        }
        let mark = MarkArtifactRequest {
            topic_id: update.topic_id,
            command_id: update.command_id,
            kind: "prd".into(),
            version: update.base_version,
            topic_version: update.topic_version,
            official_version: update.official_version,
            generated_version: update.generated_version,
        };
        let marked = mark_digest(&mark, prd);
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
            assert_ne!(marked, mark_digest(&changed, prd));
        }
    }

    #[test]
    fn the_kind_is_part_of_every_digest_and_a_prd_keeps_its_earlier_bytes() {
        let update = UpdateArtifactRequest {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::from_u128(2),
            kind: "ux".into(),
            base_version: 1,
            topic_version: 5,
            official_version: 3,
            generated_version: 4,
        };
        let mark = MarkArtifactRequest {
            topic_id: update.topic_id,
            command_id: update.command_id,
            kind: "ux".into(),
            version: 1,
            topic_version: 5,
            official_version: 3,
            generated_version: 4,
        };
        let kinds = crate::GENERATED_ARTIFACT_KINDS;
        let updates: Vec<_> = kinds.iter().map(|k| update_digest(&update, *k)).collect();
        let marks: Vec<_> = kinds.iter().map(|k| mark_digest(&mark, *k)).collect();
        let generates: Vec<_> = kinds
            .iter()
            .map(|k| generate_digest(&request(), *k))
            .collect();
        for digests in [&updates, &marks, &generates] {
            let unique: std::collections::BTreeSet<_> = digests.iter().collect();
            assert_eq!(unique.len(), kinds.len(), "the same numbers of two kinds");
        }
        // A PRD update or mark hashes exactly what it did before other kinds
        // existed: the digest version, the topic and the four numbers.
        let mut earlier = Sha256::new();
        length_prefixed(&mut earlier, UPDATE_DIGEST_VERSION);
        earlier.update(update.topic_id.as_bytes());
        for value in [1_u64, 5, 3, 4] {
            earlier.update(value.to_be_bytes());
        }
        let earlier: [u8; 32] = earlier.finalize().into();
        assert_eq!(updates[0], earlier);
        let mut earlier = Sha256::new();
        length_prefixed(&mut earlier, MARK_DIGEST_VERSION);
        earlier.update(mark.topic_id.as_bytes());
        for value in [1_u64, 5, 3, 4] {
            earlier.update(value.to_be_bytes());
        }
        let earlier: [u8; 32] = earlier.finalize().into();
        assert_eq!(marks[0], earlier);
    }
}
