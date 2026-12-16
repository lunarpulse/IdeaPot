// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stream checkpoint v1: known-answer vector, tamper cases, key trust, format
//! rejection and the body-free allowlist.
//!
//! `tests/golden/stream_checkpoint_v1.txt` holds the signing preimage, the
//! signature and the signed file for a fixed public test key. Run with
//! `IDEAPOT_UPDATE_GOLDEN=1` to (re)write it after a deliberate format change.
// The golden file is test-side I/O.
#![allow(clippy::disallowed_methods)]
#![allow(clippy::expect_used)]

use ideapot_adapters::signing_key::{verify_stream_checkpoint, DeterministicSigningKey};
use ideapot_application::{
    checkpoint::{
        sign_checkpoint, CheckpointDay, CheckpointError, CheckpointSummary, KeyId,
        SignedStreamCheckpoint, StreamCheckpoint, StreamTail, CHECKPOINT_FORMAT_V1,
    },
    ports::signing_key::{SigningKeyPort, VerifyingKeyBytes},
    Uuid,
};
use std::path::PathBuf;

const SEED_A: [u8; 32] = [0x43; 32];
const SEED_B: [u8; 32] = [0x44; 32];

fn ledger() -> Uuid {
    Uuid::from_u128(0x1edae5)
}

fn tail_a() -> StreamTail {
    StreamTail {
        stream_id: Uuid::from_u128(0xa),
        version: 2,
        tail: [0xa2; 32],
    }
}

fn tail_b() -> StreamTail {
    StreamTail {
        stream_id: Uuid::from_u128(0xb),
        version: 1,
        tail: [0xb1; 32],
    }
}

fn checkpoint(streams: Vec<StreamTail>) -> StreamCheckpoint {
    StreamCheckpoint::new(
        ledger(),
        CheckpointDay::parse("2026-12-16").expect("day"),
        3,
        streams,
    )
    .expect("checkpoint")
}

async fn public_key(seed: [u8; 32]) -> VerifyingKeyBytes {
    DeterministicSigningKey::from_seed(seed)
        .verifying_key()
        .await
        .expect("public key")
}

async fn signed_file(seed: [u8; 32]) -> String {
    let key = DeterministicSigningKey::from_seed(seed);
    let signed = sign_checkpoint(&key, checkpoint(vec![tail_a(), tail_b()]))
        .await
        .expect("sign");
    String::from_utf8(signed.encode().expect("encode")).expect("utf8")
}

fn verify(
    file: &str,
    expected_ledger: Uuid,
    trusted: &[VerifyingKeyBytes],
) -> Result<CheckpointSummary, CheckpointError> {
    let signed = SignedStreamCheckpoint::decode(file.as_bytes())?;
    verify_stream_checkpoint(&signed, expected_ledger, trusted)
}

fn replace_once(file: &str, from: &str, to: &str) -> String {
    assert_eq!(
        file.matches(from).count(),
        1,
        "fixture must contain {from} once"
    );
    file.replacen(from, to, 1)
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/stream_checkpoint_v1.txt")
}

#[tokio::test]
async fn golden_vector_pins_preimage_signature_and_file_and_ignores_input_order() {
    let key = DeterministicSigningKey::from_seed(SEED_A);
    let public = public_key(SEED_A).await;
    let forward = sign_checkpoint(&key, checkpoint(vec![tail_a(), tail_b()]))
        .await
        .expect("sign");
    let reversed = sign_checkpoint(&key, checkpoint(vec![tail_b(), tail_a()]))
        .await
        .expect("sign");
    assert_eq!(
        forward, reversed,
        "input order must not reach the signature"
    );

    let rendered = format!(
        "public_key={}\nkey_id={}\npreimage={}\nsignature={}\nfile={}",
        to_hex(&public.0),
        forward.key_id().to_hex(),
        to_hex(forward.signing_bytes().as_bytes()),
        to_hex(&forward.signature().0),
        String::from_utf8(forward.encode().expect("encode")).expect("utf8"),
    );
    if std::env::var_os("IDEAPOT_UPDATE_GOLDEN").is_some() {
        let path = golden_path();
        std::fs::create_dir_all(path.parent().expect("parent")).expect("golden dir");
        std::fs::write(path, &rendered).expect("write golden vector");
    }
    let committed = std::fs::read_to_string(golden_path())
        .expect("missing golden vector; run with IDEAPOT_UPDATE_GOLDEN=1");
    assert_eq!(committed, rendered, "checkpoint v1 encoding changed");

    // The committed file alone must verify against the committed public key.
    let file = committed.split_once("file=").expect("file line").1;
    let summary = verify(file, ledger(), &[public]).expect("committed file verifies");
    assert_eq!(summary.cutoff, 3);
    assert_eq!(summary.stream_count, 2);
    assert_eq!(summary.day.as_str(), "2026-12-16");
    assert_eq!(summary.format, CHECKPOINT_FORMAT_V1);
}

// The gate registry discovers two-pole evidence only as a plain `#[test] fn`,
// so this one drives the async signer from its own runtime.
#[test]
fn checkpoint_signature_two_pole_rejects_changed_tail() {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime")
        .block_on(async {
            let file = signed_file(SEED_A).await;
            let trusted = [public_key(SEED_A).await];
            verify(&file, ledger(), &trusted).expect("untouched file verifies");

            let one_bit = replace_once(&file, &"a2".repeat(32), &format!("a3{}", "a2".repeat(31)));
            assert_eq!(
                verify(&one_bit, ledger(), &trusted),
                Err(CheckpointError::SignatureRejected)
            );
        });
}

#[tokio::test]
async fn every_signed_field_change_is_rejected() {
    let file = signed_file(SEED_A).await;
    let trusted = [public_key(SEED_A).await, public_key(SEED_B).await];
    verify(&file, ledger(), &trusted).expect("baseline verifies");

    let other_ledger = Uuid::from_u128(0x1edae6);
    let mut signature_bit = file.clone();
    let at = signature_bit.find("\"signature\":\"").expect("signature") + "\"signature\":\"".len();
    let flipped = if &file[at..=at] == "0" { "1" } else { "0" };
    signature_bit.replace_range(at..=at, flipped);

    let cases = [
        (
            "version",
            replace_once(&file, "\"version\":2", "\"version\":3"),
        ),
        (
            "cutoff",
            replace_once(&file, "\"cutoff\":3", "\"cutoff\":4"),
        ),
        ("day", replace_once(&file, "2026-12-16", "2026-12-17")),
        (
            "stream id",
            replace_once(
                &file,
                &Uuid::from_u128(0xb).hyphenated().to_string(),
                &Uuid::from_u128(0xc).hyphenated().to_string(),
            ),
        ),
        (
            "ledger id",
            replace_once(
                &file,
                &ledger().hyphenated().to_string(),
                &other_ledger.hyphenated().to_string(),
            ),
        ),
        ("signature", signature_bit),
    ];
    for (name, tampered) in cases {
        // The ledger case is checked against the edited id too, so only the
        // signature itself can be what rejects it.
        let expected = if name == "ledger id" {
            other_ledger
        } else {
            ledger()
        };
        assert_eq!(
            verify(&tampered, expected, &trusted),
            Err(CheckpointError::SignatureRejected),
            "{name} change must break the signature"
        );
    }

    // Naming another trusted key does not transfer its trust to this signature.
    let b_id = KeyId::of(&public_key(SEED_B).await).to_hex();
    let a_id = KeyId::of(&public_key(SEED_A).await).to_hex();
    assert_eq!(
        verify(&replace_once(&file, &a_id, &b_id), ledger(), &trusted),
        Err(CheckpointError::SignatureRejected)
    );
}

#[tokio::test]
async fn untrusted_or_file_supplied_keys_and_wrong_ledger_are_rejected() {
    let file = signed_file(SEED_A).await;
    let trusted_a = [public_key(SEED_A).await];
    let trusted_b = [public_key(SEED_B).await];

    assert_eq!(
        verify(&file, ledger(), &trusted_b),
        Err(CheckpointError::UntrustedKey),
        "a key outside the trust list must not verify, however valid its signature"
    );
    assert_eq!(
        verify(&file, ledger(), &[]),
        Err(CheckpointError::UntrustedKey)
    );
    assert_eq!(
        verify(&file, Uuid::from_u128(0x1edae6), &trusted_a),
        Err(CheckpointError::LedgerMismatch)
    );

    // A file signed by B but claiming A's fingerprint cannot ride on A's trust.
    let b_file = signed_file(SEED_B).await;
    let a_id = KeyId::of(&trusted_a[0]).to_hex();
    let b_id = KeyId::of(&trusted_b[0]).to_hex();
    assert_eq!(
        verify(&replace_once(&b_file, &b_id, &a_id), ledger(), &trusted_a),
        Err(CheckpointError::SignatureRejected)
    );
}

#[tokio::test]
async fn unsupported_or_malformed_files_are_rejected_without_echoing_content() {
    let file = signed_file(SEED_A).await;
    let tail_a = "a2".repeat(32);

    let cases: Vec<(&str, String, CheckpointError)> = vec![
        (
            "other format",
            replace_once(&file, CHECKPOINT_FORMAT_V1, "ideapot.stream-checkpoint.v2"),
            CheckpointError::UnsupportedFormat,
        ),
        (
            "future format with new fields",
            replace_once(
                &replace_once(&file, CHECKPOINT_FORMAT_V1, "ideapot.stream-checkpoint.v2"),
                "\"cutoff\":3",
                "\"cutoff\":3,\"extra\":1",
            ),
            CheckpointError::UnsupportedFormat,
        ),
        (
            "unknown top-level field",
            replace_once(&file, "\"cutoff\":3", "\"cutoff\":3,\"payload\":\"x\""),
            CheckpointError::Malformed,
        ),
        (
            "unknown row field",
            replace_once(&file, "\"version\":2", "\"version\":2,\"title\":\"x\""),
            CheckpointError::Malformed,
        ),
        (
            "duplicate field",
            replace_once(&file, "\"cutoff\":3", "\"cutoff\":3,\"cutoff\":3"),
            CheckpointError::Malformed,
        ),
        (
            "trailing bytes",
            format!("{file}{{}}"),
            CheckpointError::Malformed,
        ),
        (
            "negative cutoff",
            replace_once(&file, "\"cutoff\":3", "\"cutoff\":-3"),
            CheckpointError::Malformed,
        ),
        (
            "cutoff beyond i64",
            replace_once(&file, "\"cutoff\":3", "\"cutoff\":9223372036854775808"),
            CheckpointError::InvalidCutoff,
        ),
        (
            "zero version",
            replace_once(&file, "\"version\":2", "\"version\":0"),
            CheckpointError::InvalidVersion,
        ),
        (
            "short tail",
            replace_once(&file, &tail_a, &tail_a[..62]),
            CheckpointError::InvalidTail,
        ),
        (
            "uppercase tail",
            replace_once(&file, &tail_a, &tail_a.to_uppercase()),
            CheckpointError::InvalidTail,
        ),
        (
            "uppercase uuid",
            replace_once(
                &file,
                &Uuid::from_u128(0xa).hyphenated().to_string(),
                &Uuid::from_u128(0xa).hyphenated().to_string().to_uppercase(),
            ),
            CheckpointError::InvalidStreamId,
        ),
        (
            "non-hyphenated ledger id",
            replace_once(
                &file,
                &ledger().hyphenated().to_string(),
                &ledger().simple().to_string(),
            ),
            CheckpointError::InvalidLedgerId,
        ),
        (
            "impossible date",
            replace_once(&file, "2026-12-16", "2026-02-30"),
            CheckpointError::InvalidDay,
        ),
        (
            "truncated signature",
            {
                let mut cut = file.trim_end().trim_end_matches("\"}").to_owned();
                cut.truncate(cut.len() - 2);
                cut + "\"}"
            },
            CheckpointError::InvalidSignature,
        ),
        (
            "bad key id",
            replace_once(
                &file,
                &KeyId::of(&public_key(SEED_A).await).to_hex(),
                "abcd",
            ),
            CheckpointError::InvalidKeyId,
        ),
        (
            "not json",
            "checkpoint".to_owned(),
            CheckpointError::Malformed,
        ),
    ];
    for (name, bytes, expected) in cases {
        let error = SignedStreamCheckpoint::decode(bytes.as_bytes())
            .expect_err(&format!("{name} must be rejected"));
        assert_eq!(error, expected, "{name}");
        let shown = error.to_string();
        assert!(
            !shown.contains(&tail_a) && !shown.contains("payload"),
            "diagnostics must not echo file content: {name}"
        );
    }

    // Duplicate and reversed streams in an otherwise valid file.
    let id_a = Uuid::from_u128(0xa).hyphenated().to_string();
    let id_b = Uuid::from_u128(0xb).hyphenated().to_string();
    assert_eq!(
        SignedStreamCheckpoint::decode(replace_once(&file, &id_b, &id_a).as_bytes()),
        Err(CheckpointError::DuplicateStream)
    );
    let swapped = file
        .replace(&id_a, "@")
        .replace(&id_b, &id_a)
        .replace('@', &id_b);
    assert_eq!(
        SignedStreamCheckpoint::decode(swapped.as_bytes()),
        Err(CheckpointError::StreamOrder)
    );
}

#[tokio::test]
async fn unsigned_file_round_trips_and_refuses_signature_fields() {
    let unsigned = checkpoint(vec![tail_b(), tail_a()]);
    let bytes = unsigned.encode().expect("encode");
    assert_eq!(StreamCheckpoint::decode(&bytes).expect("decode"), unsigned);
    assert_eq!(bytes.last(), Some(&b'\n'));

    let signed = signed_file(SEED_A).await;
    assert_eq!(
        StreamCheckpoint::decode(signed.as_bytes()),
        Err(CheckpointError::Malformed),
        "a signed file is not an unsigned input"
    );
    assert_eq!(
        StreamCheckpoint::new(
            ledger(),
            CheckpointDay::parse("2026-12-16").expect("day"),
            0,
            Vec::new()
        )
        .and_then(|empty| StreamCheckpoint::decode(&empty.encode()?)),
        StreamCheckpoint::new(
            ledger(),
            CheckpointDay::parse("2026-12-16").expect("day"),
            0,
            Vec::new()
        ),
        "an empty ledger yields a verifiable empty list"
    );
}

#[tokio::test]
async fn file_carries_only_the_allowlisted_fields() {
    let file = signed_file(SEED_A).await;
    // A body or body digest would need a key outside this set; strict decode
    // already refuses extra keys, and the encoder never emits any.
    let mut keys: Vec<&str> = file
        .split('"')
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|pair| pair[1].starts_with(':'))
        .map(|pair| pair[0])
        .collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(
        keys,
        [
            "cutoff",
            "day",
            "format",
            "id",
            "key_id",
            "ledger_id",
            "signature",
            "streams",
            "tail",
            "version"
        ]
    );
}

#[tokio::test]
async fn stream_rows_are_objects_and_may_be_reordered() {
    let file = signed_file(SEED_A).await;
    let trusted = [public_key(SEED_A).await];
    let id_a = Uuid::from_u128(0xa).hyphenated().to_string();
    let tail_a = "a2".repeat(32);
    let object = format!("{{\"id\":\"{id_a}\",\"version\":2,\"tail\":\"{tail_a}\"}}");

    // The positional-array spelling of the same row is not a second valid encoding.
    let positional = replace_once(&file, &object, &format!("[\"{id_a}\",2,\"{tail_a}\"]"));
    assert_eq!(
        SignedStreamCheckpoint::decode(positional.as_bytes()),
        Err(CheckpointError::Malformed)
    );

    // Field order and whitespace are not part of the signed content.
    let reordered = replace_once(
        &file,
        &object,
        &format!("{{ \"tail\": \"{tail_a}\", \"version\": 2, \"id\": \"{id_a}\" }}"),
    );
    verify(&reordered, ledger(), &trusted).expect("reordered row verifies");
}

mod ledger_comparison {
    use super::{ledger, CheckpointDay};
    use ideapot_application::{
        checkpoint::{
            compare_ledger_rows, LedgerMismatch, LedgerMismatchAt, LedgerMismatchReason,
            LedgerRowFacts, LedgerSnapshotFacts, LedgerVerified, StreamCheckpoint, StreamTail,
        },
        Uuid,
    };
    use LedgerMismatchReason::{Boundary, Chain, Missing, Payload, Tail, Unexpected};

    const A: u128 = 0xa;
    const B: u128 = 0xb;
    const C: u128 = 0xc;

    fn link_hash(stream: u128, version: u64, salt: u8) -> [u8; 32] {
        let mut hash = [salt; 32];
        hash[..16].copy_from_slice(&stream.to_be_bytes());
        hash[16..24].copy_from_slice(&version.to_be_bytes());
        hash
    }

    /// One internally consistent stream whose versions sit at the given global sequences.
    fn chain(stream: u128, seqs: &[u64], salt: u8) -> Vec<LedgerRowFacts> {
        let mut prev = [0u8; 32];
        seqs.iter()
            .zip(1u64..)
            .map(|(&global_seq, version)| {
                let hash = link_hash(stream, version, salt);
                let row = LedgerRowFacts {
                    global_seq,
                    stream_id: Uuid::from_u128(stream),
                    version,
                    payload_valid: true,
                    prev_hash: prev,
                    stored_hash: hash,
                    computed_hash: hash,
                };
                prev = hash;
                row
            })
            .collect()
    }

    fn ordered(streams: Vec<Vec<LedgerRowFacts>>) -> Vec<LedgerRowFacts> {
        let mut rows: Vec<_> = streams.into_iter().flatten().collect();
        rows.sort_by_key(|row| (*row.stream_id.as_bytes(), row.global_seq));
        rows
    }

    fn signed(cutoff: u64, streams: &[(u128, u64)]) -> StreamCheckpoint {
        let tails = streams
            .iter()
            .map(|&(stream, version)| StreamTail {
                stream_id: Uuid::from_u128(stream),
                version,
                tail: link_hash(stream, version, 0),
            })
            .collect();
        StreamCheckpoint::new(
            ledger(),
            CheckpointDay::parse("2026-12-16").expect("day"),
            cutoff,
            tails,
        )
        .expect("checkpoint")
    }

    fn snapshot(observed_through: u64) -> LedgerSnapshotFacts {
        LedgerSnapshotFacts {
            observed_through,
            cutoff_is_boundary: true,
        }
    }

    fn run(
        checkpoint: &StreamCheckpoint,
        rows: &[LedgerRowFacts],
        observed_through: u64,
    ) -> Result<LedgerVerified, LedgerMismatch> {
        compare_ledger_rows(checkpoint, rows, snapshot(observed_through))
    }

    fn at(reason: LedgerMismatchReason, stream: u128, version: u64) -> LedgerMismatch {
        LedgerMismatch {
            reason,
            at: Some(LedgerMismatchAt {
                stream_id: Uuid::from_u128(stream),
                version,
            }),
        }
    }

    fn ok(signed_through: u64, observed_through: u64) -> Result<LedgerVerified, LedgerMismatch> {
        Ok(LedgerVerified {
            signed_through,
            observed_through,
        })
    }

    #[test]
    fn empty_and_new_streams_only_are_unattested_ranges() {
        assert_eq!(run(&signed(0, &[]), &[], 0), ok(0, 0));
        let rows = ordered(vec![chain(A, &[1, 3], 0), chain(B, &[2], 0)]);
        assert_eq!(run(&signed(0, &[]), &rows, 3), ok(0, 3));
    }

    #[test]
    fn signed_prefix_with_appends_and_new_streams_verifies() {
        let rows = ordered(vec![
            chain(A, &[1, 3, 4], 0),
            chain(B, &[2], 0),
            chain(C, &[5], 0),
        ]);
        let cp = signed(3, &[(A, 2), (B, 1)]);
        assert_eq!(run(&cp, &rows, 5), ok(3, 5));
        let prefix_only: Vec<_> = rows
            .iter()
            .filter(|row| row.global_seq <= 3)
            .copied()
            .collect();
        assert_eq!(run(&cp, &prefix_only, 3), ok(3, 3));
    }

    #[test]
    fn absent_signed_streams_are_found_at_both_ends_and_even_below_the_cutoff() {
        let lowest = Uuid::from_bytes([0u8; 16]);
        let highest = Uuid::from_bytes([0xff; 16]);
        let make = |ids: &[Uuid]| {
            let tails = ids
                .iter()
                .map(|&stream_id| StreamTail {
                    stream_id,
                    version: 1,
                    tail: [1; 32],
                })
                .collect();
            StreamCheckpoint::new(
                ledger(),
                CheckpointDay::parse("2026-12-16").expect("day"),
                5,
                tails,
            )
            .expect("checkpoint")
        };
        let missing = |id| LedgerMismatch {
            reason: Missing,
            at: Some(LedgerMismatchAt {
                stream_id: id,
                version: 1,
            }),
        };
        let rows = ordered(vec![chain(A, &[9], 0)]);
        let observed = snapshot(9);
        assert_eq!(
            compare_ledger_rows(&make(&[lowest]), &rows, observed),
            Err(missing(lowest))
        );
        assert_eq!(
            compare_ledger_rows(&make(&[highest]), &rows, observed),
            Err(missing(highest))
        );
        // No rows at all and H < C: the absent stream is reported, not the boundary.
        assert_eq!(
            compare_ledger_rows(&make(&[lowest, highest]), &[], snapshot(0)),
            Err(missing(lowest))
        );
    }

    #[test]
    fn cutoff_above_every_row_is_a_boundary_only_without_a_located_cause() {
        assert_eq!(
            run(&signed(3, &[]), &[], 0),
            Err(LedgerMismatch {
                reason: Boundary,
                at: None
            })
        );
        let rows = ordered(vec![chain(A, &[1, 2, 3], 0)]);
        let not_boundary = LedgerSnapshotFacts {
            observed_through: 3,
            cutoff_is_boundary: false,
        };
        assert_eq!(
            compare_ledger_rows(&signed(3, &[(A, 3)]), &rows, not_boundary),
            Err(LedgerMismatch {
                reason: Boundary,
                at: None
            })
        );
        // A shortened signed stream is located even though the cutoff is also bad.
        assert_eq!(
            compare_ledger_rows(&signed(3, &[(A, 4)]), &rows, not_boundary),
            Err(at(Missing, A, 4))
        );
    }

    #[test]
    fn truncation_extra_rows_and_unsigned_prefix_streams_are_located() {
        let cp = signed(4, &[(A, 3)]);
        // Truncated after v1, including when the row at the cutoff vanished.
        let rows = ordered(vec![chain(A, &[1], 0)]);
        assert_eq!(run(&cp, &rows, 1), Err(at(Missing, A, 2)));
        // v3 crosses the cutoff: not an unsigned append.
        let rows = ordered(vec![chain(A, &[1, 2, 5], 0)]);
        assert_eq!(run(&cp, &rows, 5), Err(at(Missing, A, 3)));
        // Extra prefix row beyond the signed version.
        let rows = ordered(vec![chain(A, &[1, 2, 3, 4], 0)]);
        assert_eq!(run(&cp, &rows, 4), Err(at(Unexpected, A, 4)));
        // Wholly extra stream below the cutoff.
        let rows = ordered(vec![chain(A, &[1, 2, 3], 0), chain(B, &[4], 0)]);
        assert_eq!(run(&cp, &rows, 4), Err(at(Unexpected, B, 1)));
    }

    #[test]
    fn rows_fail_in_gap_duplicate_payload_link_order_inside_a_stream() {
        let cp = signed(3, &[(A, 3)]);
        let mut gap = chain(A, &[1, 2, 3], 0);
        gap.remove(1);
        assert_eq!(run(&cp, &gap, 3), Err(at(Missing, A, 2)));

        let mut dup = chain(A, &[1, 2, 3], 0);
        dup[2].version = 2;
        assert_eq!(run(&cp, &dup, 3), Err(at(Chain, A, 2)));

        let mut payload = chain(A, &[1, 2, 3], 0);
        payload[1].payload_valid = false;
        payload[1].prev_hash = [9; 32];
        assert_eq!(run(&cp, &payload, 3), Err(at(Payload, A, 2)));

        let mut link = chain(A, &[1, 2, 3], 0);
        link[1].prev_hash = [9; 32];
        assert_eq!(run(&cp, &link, 3), Err(at(Chain, A, 2)));

        let mut stored = chain(A, &[1, 2, 3], 0);
        stored[2].stored_hash = [9; 32];
        assert_eq!(run(&cp, &stored, 3), Err(at(Chain, A, 3)));
    }

    #[test]
    fn earliest_stream_in_uuid_order_wins_and_prefix_beats_suffix() {
        let cp = signed(4, &[(A, 2), (B, 2)]);
        let mut a = chain(A, &[1, 2, 5, 6], 0);
        a[2].prev_hash = [9; 32];
        let mut b = chain(B, &[3, 4], 0);
        b[0].payload_valid = false;
        let mut c = chain(C, &[7], 0);
        c[0].payload_valid = false;
        // The unsigned suffix break of A does not hide B's prefix break.
        assert_eq!(
            run(&cp, &ordered(vec![a.clone(), b.clone(), c.clone()]), 7),
            Err(at(Payload, B, 1))
        );
        // Without a prefix fault the first suffix fault is reported, not C's.
        b[0].payload_valid = true;
        assert_eq!(
            run(&cp, &ordered(vec![a.clone(), b.clone(), c]), 7),
            Err(at(Chain, A, 3))
        );
        // Two broken prefixes: only the first stream appears.
        b[1].prev_hash = [8; 32];
        a[1].payload_valid = false;
        assert_eq!(run(&cp, &ordered(vec![a, b]), 7), Err(at(Payload, A, 2)));
    }

    #[test]
    fn suffix_rows_get_local_checks_but_no_signature_credit() {
        let cp = signed(2, &[(A, 2)]);
        let mut rows = chain(A, &[1, 2, 3, 4], 0);
        rows[2].prev_hash = [7; 32];
        assert_eq!(run(&cp, &ordered(vec![rows]), 4), Err(at(Chain, A, 3)));
        // A new stream beginning above version 1 is a gap, not an allowed start.
        let mut new_stream = chain(B, &[3, 4], 0);
        new_stream.remove(0);
        new_stream[0].global_seq = 3;
        let rows = ordered(vec![chain(A, &[1, 2], 0), new_stream]);
        assert_eq!(run(&cp, &rows, 3), Err(at(Missing, B, 1)));
    }

    #[test]
    fn ledger_verification_two_pole_rejects_recomputed_prefix() {
        let cp = signed(3, &[(A, 3)]);
        let clean = ordered(vec![chain(A, &[1, 2, 3], 0)]);
        assert_eq!(run(&cp, &clean, 3), ok(3, 3));

        // Every payload, link and hash recomputes, only the chain differs.
        let replaced = ordered(vec![chain(A, &[1, 2, 3], 7)]);
        assert_eq!(run(&cp, &replaced, 3), Err(at(Tail, A, 3)));
        // The same replacement verifies against evidence that signed it.
        let resigned = StreamCheckpoint::new(
            ledger(),
            CheckpointDay::parse("2026-12-16").expect("day"),
            3,
            vec![StreamTail {
                stream_id: Uuid::from_u128(A),
                version: 3,
                tail: link_hash(A, 3, 7),
            }],
        )
        .expect("checkpoint");
        assert_eq!(run(&resigned, &replaced, 3), ok(3, 3));
    }
}
