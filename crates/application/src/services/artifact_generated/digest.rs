// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::topic_command::length_prefixed;
use super::{GenerateArtifactRequest, DIGEST_VERSION};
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
}
