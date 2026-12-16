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
