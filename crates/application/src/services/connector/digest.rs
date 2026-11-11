// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The idempotency digest of `RegisterOnlineMaterial`.
//!
//! SHA-256 of `"online-material-v1"`, the topic id (16 bytes), the
//! length-prefixed connection id, normalized address and trimmed title, then
//! the expectation: `0x00` and the previewed SHA-256 (32 raw bytes) or `0x01`
//! for an unconfirmed registration. A length prefix is the u64 big-endian byte
//! length of the UTF-8 text.
use crate::services::topic_command::length_prefixed;
use crate::Uuid;
use ideapot_kernel::blob::ContentDigest;
use ideapot_kernel::sha2::{Digest, Sha256};

/// What the member saw in the preview.
pub(super) enum Expectation {
    Fetched(ContentDigest),
    Unconfirmed,
}

pub(super) fn register_digest(
    topic_id: Uuid,
    connection: &str,
    normalized_address: &str,
    title: &str,
    expectation: &Expectation,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"online-material-v1");
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, connection);
    length_prefixed(&mut hasher, normalized_address);
    length_prefixed(&mut hasher, title);
    match expectation {
        Expectation::Fetched(sha256) => {
            hasher.update([0x00]);
            hasher.update(sha256.as_bytes());
        }
        Expectation::Unconfirmed => hasher.update([0x01]),
    }
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The documented byte layout written out by hand, independent of
    /// `length_prefixed`.
    fn by_hand(topic: Uuid, connection: &str, address: &str, title: &str, tail: &[u8]) -> [u8; 32] {
        let mut bytes = b"online-material-v1".to_vec();
        bytes.extend_from_slice(topic.as_bytes());
        for text in [connection, address, title] {
            bytes.extend_from_slice(&(text.len() as u64).to_be_bytes());
            bytes.extend_from_slice(text.as_bytes());
        }
        bytes.extend_from_slice(tail);
        let mut out = [0u8; 32];
        out.copy_from_slice(&Sha256::digest(&bytes));
        out
    }

    #[test]
    fn digest_matches_the_documented_layout() {
        let topic = Uuid::from_u128(7);
        let sha = ContentDigest::of(b"text");
        let mut fetched = vec![0x00];
        fetched.extend_from_slice(sha.as_bytes());
        assert_eq!(
            register_digest(
                topic,
                "fake-docs",
                "http://a.test/x.md",
                "Tītle",
                &Expectation::Fetched(sha)
            ),
            by_hand(topic, "fake-docs", "http://a.test/x.md", "Tītle", &fetched)
        );
        assert_eq!(
            register_digest(
                topic,
                "fake-docs",
                "http://a.test/x.md",
                "Tītle",
                &Expectation::Unconfirmed
            ),
            by_hand(topic, "fake-docs", "http://a.test/x.md", "Tītle", &[0x01])
        );
    }

    #[test]
    fn every_field_changes_the_digest() {
        let topic = Uuid::from_u128(7);
        let sha = ContentDigest::of(b"text");
        let base = register_digest(
            topic,
            "c",
            "http://a.test/x",
            "t",
            &Expectation::Fetched(sha),
        );
        let others = [
            register_digest(
                Uuid::from_u128(8),
                "c",
                "http://a.test/x",
                "t",
                &Expectation::Fetched(sha),
            ),
            register_digest(
                topic,
                "d",
                "http://a.test/x",
                "t",
                &Expectation::Fetched(sha),
            ),
            register_digest(
                topic,
                "c",
                "http://a.test/y",
                "t",
                &Expectation::Fetched(sha),
            ),
            register_digest(
                topic,
                "c",
                "http://a.test/x",
                "u",
                &Expectation::Fetched(sha),
            ),
            register_digest(
                topic,
                "c",
                "http://a.test/x",
                "t",
                &Expectation::Fetched(ContentDigest::of(b"other")),
            ),
            register_digest(
                topic,
                "c",
                "http://a.test/x",
                "t",
                &Expectation::Unconfirmed,
            ),
            // Length prefixes keep shifted boundaries apart.
            register_digest(
                topic,
                "cc",
                "http://a.test/x",
                "",
                &Expectation::Fetched(sha),
            ),
        ];
        for other in others {
            assert_ne!(base, other);
        }
    }
}
