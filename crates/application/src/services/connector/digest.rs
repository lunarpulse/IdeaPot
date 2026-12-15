// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The idempotency digest of `RegisterOnlineMaterial`.
//!
//! SHA-256 of `"online-material-v1"`, the topic id (16 bytes), the
//! length-prefixed connection id, normalized address and trimmed title, then
//! the expectation: `0x00` and the previewed SHA-256 (32 raw bytes) or `0x01`
//! for an unconfirmed registration. A length prefix is the u64 big-endian byte
//! length of the UTF-8 text.
use crate::services::topic_command::length_prefixed;
use crate::{ConversationScope, GitObjectId, Uuid};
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

/// What the member saw in the Git preview.
pub(super) enum GitExpectation {
    Fetched {
        sha256: ContentDigest,
        commit: GitObjectId,
    },
    Unconfirmed,
}

/// The idempotency digest of `RegisterGitDocument`: SHA-256 of
/// `"git-document-v1"`, the topic id (16 bytes), the length-prefixed
/// connection id, repository and path, the reference kind (`0x00` branch,
/// `0x01` tag, `0x02` commit), the length-prefixed reference (a commit in
/// lowercase) and trimmed title, then the expectation: `0x00`, the previewed
/// SHA-256 (32 raw bytes) and the length-prefixed commit, or `0x01` for an
/// unconfirmed registration.
pub(super) fn git_register_digest(
    topic_id: Uuid,
    target: [&str; 3],
    reference: (u8, &str),
    title: &str,
    expectation: &GitExpectation,
) -> [u8; 32] {
    let [connection, repository, path] = target;
    let mut hasher = Sha256::new();
    hasher.update(b"git-document-v1");
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, connection);
    length_prefixed(&mut hasher, repository);
    length_prefixed(&mut hasher, path);
    hasher.update([reference.0]);
    length_prefixed(&mut hasher, reference.1);
    length_prefixed(&mut hasher, title);
    match expectation {
        GitExpectation::Fetched { sha256, commit } => {
            hasher.update([0x00]);
            hasher.update(sha256.as_bytes());
            length_prefixed(&mut hasher, commit.as_str());
        }
        GitExpectation::Unconfirmed => hasher.update([0x01]),
    }
    hasher.finalize().into()
}

/// The idempotency digest of `RegisterConversation`: SHA-256 of
/// `"conversation-material-v1"`, the topic id (16 bytes), the length-prefixed
/// connection id and channel, the range (`0x00` and the length-prefixed root
/// timestamp for a thread, `0x01` and the window's start and end as i64
/// big-endian microseconds), the length-prefixed trimmed title, then the
/// expectation like [`register_digest`]. A thread is identified by its
/// timestamp alone, so two links to the same thread are the same request.
pub(super) fn conversation_register_digest(
    topic_id: Uuid,
    connection: &str,
    scope: &ConversationScope,
    title: &str,
    expectation: &Expectation,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"conversation-material-v1");
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, connection);
    length_prefixed(&mut hasher, scope.channel());
    match scope {
        ConversationScope::Thread { root, .. } => {
            hasher.update([0x00]);
            length_prefixed(&mut hasher, root);
        }
        ConversationScope::Window {
            from_micros,
            to_micros,
            ..
        } => {
            hasher.update([0x01]);
            hasher.update(from_micros.to_be_bytes());
            hasher.update(to_micros.to_be_bytes());
        }
    }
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

/// The idempotency digest of `ImportOnlineMaterialAgain`: SHA-256 of
/// `"online-import-again-v1"`, the topic id (16 bytes), the material id (16
/// bytes) and the expected material version (u64 big-endian). Every field has
/// a fixed width, so no field can run into the next.
pub(super) fn import_again_digest(
    topic_id: Uuid,
    material_id: Uuid,
    expected_version: u64,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"online-import-again-v1");
    hasher.update(topic_id.as_bytes());
    hasher.update(material_id.as_bytes());
    hasher.update(expected_version.to_be_bytes());
    hasher.finalize().into()
}

/// The idempotency digest of `RefreshOnlineMaterial`: SHA-256 of
/// `"online-refresh-v1"`, the topic id (16 bytes), the material id (16 bytes)
/// and the expected material version (u64 big-endian).
pub(super) fn refresh_digest(topic_id: Uuid, material_id: Uuid, expected_version: u64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"online-refresh-v1");
    hasher.update(topic_id.as_bytes());
    hasher.update(material_id.as_bytes());
    hasher.update(expected_version.to_be_bytes());
    hasher.finalize().into()
}

/// The idempotency digest of `AdoptOnlineMaterialVersion`: SHA-256 of
/// `"online-adopt-v1"`, the topic id, the material id, the expected material
/// version (u64 big-endian) and the adopted body's SHA-256 (32 raw bytes).
pub(super) fn adopt_digest(
    topic_id: Uuid,
    material_id: Uuid,
    expected_version: u64,
    sha256: &ContentDigest,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"online-adopt-v1");
    hasher.update(topic_id.as_bytes());
    hasher.update(material_id.as_bytes());
    hasher.update(expected_version.to_be_bytes());
    hasher.update(sha256.as_bytes());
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

    #[test]
    fn import_again_digest_matches_the_documented_layout_and_every_field_matters() {
        let (topic, material) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let mut bytes = b"online-import-again-v1".to_vec();
        bytes.extend_from_slice(&1u128.to_be_bytes());
        bytes.extend_from_slice(&2u128.to_be_bytes());
        bytes.extend_from_slice(&7u64.to_be_bytes());
        let mut expected = [0u8; 32];
        expected.copy_from_slice(&Sha256::digest(&bytes));
        assert_eq!(import_again_digest(topic, material, 7), expected);
        let base = import_again_digest(topic, material, 7);
        assert_ne!(base, import_again_digest(Uuid::from_u128(3), material, 7));
        assert_ne!(base, import_again_digest(topic, Uuid::from_u128(3), 7));
        assert_ne!(base, import_again_digest(topic, material, 8));
        // Swapping the two ids is a different request.
        assert_ne!(base, import_again_digest(material, topic, 7));
        // And it never equals a registration digest.
        assert_ne!(
            base,
            register_digest(topic, "c", "a", "t", &Expectation::Unconfirmed)
        );
    }

    fn git_by_hand(
        topic: u128,
        texts: [&str; 3],
        kind: u8,
        reference: &str,
        title: &str,
        tail: &[u8],
    ) -> [u8; 32] {
        let mut bytes = b"git-document-v1".to_vec();
        bytes.extend_from_slice(&topic.to_be_bytes());
        let push = |bytes: &mut Vec<u8>, text: &str| {
            bytes.extend_from_slice(&(text.len() as u64).to_be_bytes());
            bytes.extend_from_slice(text.as_bytes());
        };
        for text in texts {
            push(&mut bytes, text);
        }
        bytes.push(kind);
        push(&mut bytes, reference);
        push(&mut bytes, title);
        bytes.extend_from_slice(tail);
        let mut out = [0u8; 32];
        out.copy_from_slice(&Sha256::digest(&bytes));
        out
    }

    #[test]
    fn git_digest_matches_the_documented_layout_and_every_field_matters() {
        let topic = Uuid::from_u128(7);
        let commit = GitObjectId::parse(&"ab".repeat(20)).expect("commit");
        let sha = ContentDigest::of(b"text");
        let mut fetched = vec![0x00];
        fetched.extend_from_slice(sha.as_bytes());
        fetched.extend_from_slice(&40u64.to_be_bytes());
        fetched.extend_from_slice(commit.as_str().as_bytes());
        let target = ["fake-git", "team/handbook", "docs/guide.md"];
        let expectation = GitExpectation::Fetched {
            sha256: sha,
            commit: commit.clone(),
        };
        let base = git_register_digest(topic, target, (0, "main"), "Tītle", &expectation);
        assert_eq!(base, git_by_hand(7, target, 0, "main", "Tītle", &fetched));
        assert_eq!(
            git_register_digest(topic, target, (2, "x"), "t", &GitExpectation::Unconfirmed),
            git_by_hand(7, target, 2, "x", "t", &[0x01])
        );
        let others = [
            git_register_digest(
                Uuid::from_u128(8),
                target,
                (0, "main"),
                "Tītle",
                &expectation,
            ),
            git_register_digest(
                topic,
                ["other", "team/handbook", "docs/guide.md"],
                (0, "main"),
                "Tītle",
                &expectation,
            ),
            git_register_digest(
                topic,
                ["fake-git", "team/other", "docs/guide.md"],
                (0, "main"),
                "Tītle",
                &expectation,
            ),
            git_register_digest(
                topic,
                ["fake-git", "team/handbook", "docs/other.md"],
                (0, "main"),
                "Tītle",
                &expectation,
            ),
            git_register_digest(topic, target, (1, "main"), "Tītle", &expectation),
            git_register_digest(topic, target, (0, "dev"), "Tītle", &expectation),
            git_register_digest(topic, target, (0, "main"), "Other", &expectation),
            git_register_digest(
                topic,
                target,
                (0, "main"),
                "Tītle",
                &GitExpectation::Fetched {
                    sha256: ContentDigest::of(b"other"),
                    commit: commit.clone(),
                },
            ),
            git_register_digest(
                topic,
                target,
                (0, "main"),
                "Tītle",
                &GitExpectation::Fetched {
                    sha256: sha,
                    commit: GitObjectId::parse(&"cd".repeat(20)).expect("commit"),
                },
            ),
            git_register_digest(
                topic,
                target,
                (0, "main"),
                "Tītle",
                &GitExpectation::Unconfirmed,
            ),
        ];
        for other in others {
            assert_ne!(base, other);
        }
    }

    #[test]
    fn refresh_and_adopt_digests_match_the_documented_layout_and_every_field_matters() {
        let (topic, material) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let sha = ContentDigest::of(b"newer");
        let mut refresh = b"online-refresh-v1".to_vec();
        refresh.extend_from_slice(&1u128.to_be_bytes());
        refresh.extend_from_slice(&2u128.to_be_bytes());
        refresh.extend_from_slice(&7u64.to_be_bytes());
        let mut adopt = b"online-adopt-v1".to_vec();
        adopt.extend_from_slice(&1u128.to_be_bytes());
        adopt.extend_from_slice(&2u128.to_be_bytes());
        adopt.extend_from_slice(&7u64.to_be_bytes());
        adopt.extend_from_slice(sha.as_bytes());
        let oracle = |bytes: &[u8]| {
            let mut out = [0u8; 32];
            out.copy_from_slice(&Sha256::digest(bytes));
            out
        };
        assert_eq!(refresh_digest(topic, material, 7), oracle(&refresh));
        assert_eq!(adopt_digest(topic, material, 7, &sha), oracle(&adopt));
        let base = adopt_digest(topic, material, 7, &sha);
        assert_ne!(
            base,
            adopt_digest(topic, material, 7, &ContentDigest::of(b"other"))
        );
        assert_ne!(base, adopt_digest(topic, material, 8, &sha));
        assert_ne!(base, adopt_digest(material, topic, 7, &sha));
        assert_ne!(
            refresh_digest(topic, material, 7),
            import_again_digest(topic, material, 7)
        );
        assert_ne!(
            refresh_digest(topic, material, 7),
            refresh_digest(topic, material, 8)
        );
        assert_ne!(
            refresh_digest(topic, material, 7),
            refresh_digest(material, topic, 7)
        );
    }

    #[test]
    fn the_conversation_digest_matches_the_documented_layout() {
        let topic = Uuid::from_u128(7);
        let sha = ContentDigest::of(b"text");
        let lp = |bytes: &mut Vec<u8>, text: &str| {
            bytes.extend_from_slice(&(text.len() as u64).to_be_bytes());
            bytes.extend_from_slice(text.as_bytes());
        };
        let oracle = |bytes: &[u8]| {
            let mut out = [0u8; 32];
            out.copy_from_slice(&Sha256::digest(bytes));
            out
        };
        let mut thread = b"conversation-material-v1".to_vec();
        thread.extend_from_slice(topic.as_bytes());
        lp(&mut thread, "fake-slack");
        lp(&mut thread, "C0ABCDEFGH");
        thread.push(0x00);
        lp(&mut thread, "1762765920.000100");
        lp(&mut thread, "Title");
        thread.push(0x00);
        thread.extend_from_slice(sha.as_bytes());
        assert_eq!(
            conversation_register_digest(
                topic,
                "fake-slack",
                &ConversationScope::Thread {
                    channel: "C0ABCDEFGH".into(),
                    root: "1762765920.000100".into()
                },
                "Title",
                &Expectation::Fetched(sha)
            ),
            oracle(&thread)
        );
        let mut window = b"conversation-material-v1".to_vec();
        window.extend_from_slice(topic.as_bytes());
        lp(&mut window, "fake-slack");
        lp(&mut window, "C0ABCDEFGH");
        window.push(0x01);
        window.extend_from_slice(&60_000_000i64.to_be_bytes());
        window.extend_from_slice(&120_000_000i64.to_be_bytes());
        lp(&mut window, "Title");
        window.push(0x01);
        assert_eq!(
            conversation_register_digest(
                topic,
                "fake-slack",
                &ConversationScope::Window {
                    channel: "C0ABCDEFGH".into(),
                    from_micros: 60_000_000,
                    to_micros: 120_000_000
                },
                "Title",
                &Expectation::Unconfirmed
            ),
            oracle(&window)
        );
    }
}
