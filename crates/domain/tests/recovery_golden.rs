// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Golden vectors of the recovery record codec (13.18), shared with epic 8's 8.7.
//!
//! Each file under `tests/golden/` holds one hex line per segment. The vectors
//! are built here with the same `seal` function the product uses and compared
//! with the committed files, so a codec change fails loudly. Run with
//! `IDEAPOT_UPDATE_GOLDEN=1` to (re)write the files.
// Reading and writing the golden files is test-side I/O, not domain logic.
#![allow(clippy::disallowed_methods)]

use ideapot_domain::recovery::{
    verify_chain, ChainError, DecodeError, EffectKind, RecoveryEffect, Segment,
};
use ideapot_kernel::Uuid;
use std::path::PathBuf;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn effect(kind: EffectKind) -> RecoveryEffect {
    let n = u128::from(kind.tag());
    let mut e = RecoveryEffect {
        kind,
        topic_id: None,
        share_id: None,
        member_id: None,
        material_id: None,
        account_id: None,
        grant_id: None,
        provider: None,
        purpose: None,
        actor_id: None,
        cause_event_id: id(0x100 + n),
        cause_position: if n % 2 == 0 {
            Some(u64::try_from(n * 1000).expect("small"))
        } else {
            None
        },
        recorded_at: 1_700_000_000_000_000 + n as i64,
    };
    match kind {
        EffectKind::ShareStopped => {
            e.topic_id = Some(id(2));
            e.share_id = Some(id(1));
            e.actor_id = Some(id(3));
        }
        EffectKind::TopicMemberRemoved => {
            e.topic_id = Some(id(2));
            e.member_id = Some(id(4));
            // A person actor is optional for this kind; the vector carries one.
            e.actor_id = Some(id(3));
        }
        EffectKind::MaterialWithdrawn
        | EffectKind::MaterialAccessLost
        | EffectKind::MaterialDeletionRequested => {
            e.topic_id = Some(id(2));
            e.material_id = Some(id(5));
            e.actor_id = Some(id(3));
        }
        EffectKind::SharingAdminRevoked => {
            e.account_id = Some(id(6));
            e.actor_id = Some(id(3));
        }
        EffectKind::DataProcessingApprovalRevoked => {
            e.topic_id = Some(id(2));
            e.provider = Some("provider-a".to_owned());
            e.purpose = Some("summaries".to_owned());
            e.actor_id = Some(id(3));
        }
        EffectKind::ScopeReduced => {
            e.topic_id = Some(id(2));
            e.member_id = Some(id(4));
            e.actor_id = Some(id(3));
        }
        EffectKind::DataProcessingApprovalReplaced => {
            e.topic_id = Some(id(2));
            e.provider = Some("provider-a".to_owned());
            e.purpose = Some("summaries".to_owned());
            e.actor_id = Some(id(3));
        }
        EffectKind::ConnectorScopeRevoked => {
            e.topic_id = Some(id(2));
            e.grant_id = Some(id(7));
            e.actor_id = Some(id(3));
        }
        // A commit outcome carries the cause id and the stamp only.
        EffectKind::RequestAccepted | EffectKind::RequestRejected => {}
    }
    e
}

/// The kinds codec v1 had before the deletion request: its vector is kept
/// byte for byte so an older record still decodes.
fn legacy_kinds() -> Vec<RecoveryEffect> {
    (1..=9u8)
        .filter_map(EffectKind::from_tag)
        .map(effect)
        .collect()
}

fn all_kinds() -> Vec<RecoveryEffect> {
    (1..=10u8)
        .filter_map(EffectKind::from_tag)
        .map(effect)
        .collect()
}

const INSTALLATION: u128 = 0x0188_0000_0000_7000_8000_0000_0000_0001;
/// Offset of the first effect's kind tag in an encoded segment.
const FIRST_KIND: usize = 4 + 4 + 16 + 8 + 32 + 4;

fn genesis() -> Segment {
    Segment::genesis(id(INSTALLATION))
}

fn full() -> Segment {
    genesis().next(all_kinds())
}

fn flip(mut bytes: Vec<u8>, at: usize, value: u8) -> Vec<u8> {
    bytes[at] = value;
    bytes
}

/// A vector: file stem, its segments' bytes, and what decoding/verifying it must give.
#[derive(Debug, PartialEq)]
enum Expect {
    Valid,
    Decode(DecodeError),
    Chain(ChainError),
}

fn vectors() -> Vec<(&'static str, Vec<Vec<u8>>, Expect)> {
    let g = genesis();
    let f = full();
    let fb = f.encode();
    let last = fb.len() - 1;
    let mut truncated = fb.clone();
    truncated.pop();
    let mut trailing = fb.clone();
    trailing.push(0);
    let mut unknown_version = fb.clone();
    unknown_version[7] = 2;
    let gap = Segment::seal(id(INSTALLATION), 2, g.digest, Vec::new());
    let mismatch = Segment::seal(id(INSTALLATION), 1, [9u8; 32], Vec::new());
    let other_installation = Segment::seal(id(INSTALLATION + 1), 1, g.digest, Vec::new());
    vec![
        ("genesis", vec![g.encode()], Expect::Valid),
        ("all_kinds", vec![g.encode(), fb.clone()], Expect::Valid),
        (
            "legacy_kinds",
            vec![g.encode(), genesis().next(legacy_kinds()).encode()],
            Expect::Valid,
        ),
        (
            "unknown_next_kind",
            vec![flip(fb.clone(), FIRST_KIND, 0x0d)],
            Expect::Decode(DecodeError::UnknownKind(13)),
        ),
        (
            "truncated",
            vec![truncated],
            Expect::Decode(DecodeError::Truncated),
        ),
        (
            "trailing_byte",
            vec![trailing],
            Expect::Decode(DecodeError::Trailing),
        ),
        (
            "bad_kind_tag",
            vec![flip(fb.clone(), FIRST_KIND, 0x63)],
            Expect::Decode(DecodeError::UnknownKind(0x63)),
        ),
        (
            "bad_digest",
            vec![flip(fb.clone(), last, fb[last] ^ 1)],
            Expect::Decode(DecodeError::BadDigest),
        ),
        (
            "unknown_version",
            vec![unknown_version],
            Expect::Decode(DecodeError::UnknownVersion(2)),
        ),
        (
            "sequence_gap",
            vec![g.encode(), gap.encode()],
            Expect::Chain(ChainError::SequenceGap {
                expected: 1,
                found: 2,
            }),
        ),
        (
            "prev_digest_mismatch",
            vec![g.encode(), mismatch.encode()],
            Expect::Chain(ChainError::PrevDigestMismatch { sequence: 1 }),
        ),
        (
            "installation_change",
            vec![g.encode(), other_installation.encode()],
            Expect::Chain(ChainError::InstallationChanged),
        ),
    ]
}

fn path(stem: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("recovery_{stem}.hex"))
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text
        .bytes()
        .map(|c| match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            _ => 0xff,
        })
        .collect();
    assert!(digits.iter().all(|d| *d < 16), "non-hex digit in vector");
    assert!(digits.len().is_multiple_of(2), "odd hex length");
    digits.chunks(2).map(|p| p[0] << 4 | p[1]).collect()
}

fn render(segments: &[Vec<u8>]) -> String {
    segments.iter().map(|s| to_hex(s) + "\n").collect()
}

#[test]
fn recovery_vectors_match_committed_files_and_fail_as_expected() {
    let update = std::env::var_os("IDEAPOT_UPDATE_GOLDEN").is_some();
    for (stem, segments, expect) in vectors() {
        let rendered = render(&segments);
        if update {
            std::fs::write(path(stem), &rendered).expect("write golden vector");
        }
        let committed = std::fs::read_to_string(path(stem)).unwrap_or_else(|e| {
            panic!("missing vector {stem} ({e}); run with IDEAPOT_UPDATE_GOLDEN=1")
        });
        assert_eq!(
            committed, rendered,
            "vector {stem} differs from the codec output"
        );

        let raw: Vec<Vec<u8>> = committed.lines().map(from_hex).collect();
        let mut decoded = Vec::new();
        let mut decode_error = None;
        for bytes in &raw {
            match Segment::decode(bytes) {
                Ok(segment) => {
                    assert_eq!(
                        &segment.encode(),
                        bytes,
                        "vector {stem} re-encodes differently"
                    );
                    decoded.push(segment);
                }
                Err(e) => {
                    decode_error = Some(e);
                    break;
                }
            }
        }
        match expect {
            Expect::Valid => {
                assert_eq!(decode_error, None, "vector {stem}");
                assert!(verify_chain(&decoded).is_ok(), "vector {stem}");
            }
            Expect::Decode(expected) => assert_eq!(decode_error, Some(expected), "vector {stem}"),
            Expect::Chain(expected) => {
                assert_eq!(decode_error, None, "vector {stem}");
                assert_eq!(verify_chain(&decoded), Err(expected), "vector {stem}");
            }
        }
    }
}

#[test]
fn all_kinds_vector_holds_every_kind_once() {
    let kinds: Vec<u8> = full().effects.iter().map(|e| e.kind.tag()).collect();
    assert_eq!(kinds, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
}

#[test]
fn commit_outcomes_round_trip_in_a_chain_and_carry_the_cause_only() {
    let intent = effect(EffectKind::MaterialDeletionRequested);
    let accepted = RecoveryEffect::accepted_for(&intent);
    let rejected = RecoveryEffect::rejected_for(&intent);
    assert_eq!(
        (accepted.kind.tag(), rejected.kind.tag()),
        (11, 12),
        "the marker tags are part of the codec"
    );
    for marker in [&accepted, &rejected] {
        assert_eq!(marker.cause_event_id, intent.cause_event_id);
        assert_eq!(marker.recorded_at, intent.recorded_at);
        assert_eq!(marker.cause_position, None);
        assert_eq!(
            (
                marker.topic_id,
                marker.share_id,
                marker.member_id,
                marker.material_id,
                marker.account_id,
                marker.grant_id,
                marker.actor_id
            ),
            (None, None, None, None, None, None, None)
        );
        assert_eq!((&marker.provider, &marker.purpose), (&None, &None));
    }

    let after = genesis().next(vec![intent.clone()]);
    let outcome = after.next(vec![accepted.clone(), rejected.clone()]);
    let bytes = outcome.encode();
    assert_eq!(Segment::decode(&bytes), Ok(outcome.clone()));
    assert_eq!(
        verify_chain(&[genesis(), after, outcome.clone()]),
        Ok(outcome.head())
    );

    // The material, topic and person of the request never reach a marker's bytes.
    let marker_only = genesis().next(vec![accepted.clone(), rejected]).encode();
    for secret in [id(2), id(3), id(5)] {
        assert!(!marker_only
            .windows(16)
            .any(|window| window == secret.as_bytes().as_slice()));
    }

    let mut shaped = accepted;
    shaped.material_id = Some(id(5));
    let bytes = Segment::seal(id(INSTALLATION), 1, [1u8; 32], vec![shaped]).encode();
    assert_eq!(Segment::decode(&bytes), Err(DecodeError::BadShape));
}

#[test]
fn legacy_vector_holds_kinds_one_to_nine_only() {
    let kinds: Vec<u8> = genesis()
        .next(legacy_kinds())
        .effects
        .iter()
        .map(|e| e.kind.tag())
        .collect();
    assert_eq!(kinds, vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
}
