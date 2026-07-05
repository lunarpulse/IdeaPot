//! Golden vector test for the constitution value object (Story 2.1, Task 2).
//!
//! Unlike the event goldens (`comment_golden.rs`, `canonical_golden.rs`), the
//! constitution is a pure value object, not an event — there is no
//! `EventHeader`/hash-chain wrapping. The golden bytes are the canonical
//! encoding of `Constitution` directly.

use ideapot_domain::{
    constitution_version, reference_constitution, reference_constitution_canonical_bytes,
    reference_constitution_sha256, ApprovalPolicy, Constitution, GroundingFormula,
    LazyConsensusPolicy, VoteBudgetPolicy, WeightFormula,
};
use ideapot_kernel::canonical::CANONICAL_VERSION;
use ideapot_kernel::Decimal;

const BYTE_HASH_MISMATCH: &str = "golden byte/hash mismatch";

struct GoldenVector {
    canonical_hex: &'static str,
    sha256_hex: &'static str,
}

fn constitution_vector() -> GoldenVector {
    GoldenVector {
        canonical_hex: include_str!("golden/constitution.canonical.hex"),
        sha256_hex: include_str!("golden/constitution.sha256.hex"),
    }
}

#[test]
fn constitution_reference_golden_replays_byte_for_byte() {
    assert_constitution_golden_replays().unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn constitution_mutant_encoder_fails_golden_vectors() {
    assert_constitution_mutant_is_rejected().unwrap_or_else(|e| panic!("{e}"));
}

fn assert_constitution_golden_replays() -> Result<(), String> {
    let vector = constitution_vector();
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    let actual_bytes = reference_constitution_canonical_bytes();
    if actual_bytes.as_bytes() != expected_bytes.as_slice() {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: canonical bytes differ for constitution reference"
        ));
    }

    let expected_sha256 = vector.sha256_hex.trim();
    let actual_sha256 = reference_constitution_sha256();
    if actual_sha256.to_string() != expected_sha256 {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: sha256 differs for constitution reference"
        ));
    }

    // constitution_version() must equal the frozen SHA-256 (Task 2/AC2).
    let version = constitution_version(&reference_constitution());
    if version.to_string() != expected_sha256 {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: constitution_version() differs from frozen sha256"
        ));
    }
    Ok(())
}

fn assert_constitution_mutant_is_rejected() -> Result<(), String> {
    match compare_mutant_to_golden() {
        Ok(()) => Err("mutant encoder was NOT rejected by the goldens".to_owned()),
        Err(e) if e.contains(BYTE_HASH_MISMATCH) => Ok(()),
        Err(e) => Err(format!("mutant failed for an unrelated reason: {e}")),
    }
}

fn compare_mutant_to_golden() -> Result<(), String> {
    let vector = constitution_vector();
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    let mutant = mutant_constitution_bytes(&reference_constitution());
    if mutant != expected_bytes {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: mutant canonical bytes differ as required"
        ));
    }
    Ok(())
}

/// Hand-rolled encoder that deliberately emits every map (top-level and
/// nested SHAPE payloads) in reverse-alphabetical field order. The real
/// `CanonicalEncoder` sorts map keys via an internal `BTreeMap` regardless of
/// `.field()` call order, so it is structurally incapable of producing this
/// output — this function bypasses it to prove the golden vectors catch
/// field-order drift (same anti-vacuous-mutant pattern as Story 1.2/1.9).
fn mutant_constitution_bytes(c: &Constitution) -> Vec<u8> {
    let mut root = Vec::new();
    root.push(CANONICAL_VERSION);
    let fields = vec![
        (
            "weight_formula",
            mutant_weight_formula_bytes(&c.weight_formula),
        ),
        (
            "vote_budget_policy",
            mutant_vote_budget_policy_bytes(&c.vote_budget_policy),
        ),
        (
            "lazy_consensus_policy",
            mutant_lazy_consensus_policy_bytes(&c.lazy_consensus_policy),
        ),
        (
            "grounding_formula",
            mutant_grounding_formula_bytes(&c.grounding_formula),
        ),
        (
            "approval_policy",
            mutant_approval_policy_bytes(&c.approval_policy),
        ),
    ];
    root.extend_from_slice(&map_bytes_in_given_order(fields));
    root
}

fn mutant_weight_formula_bytes(w: &WeightFormula) -> Vec<u8> {
    match w {
        WeightFormula::LinearV1 {
            w_evidence,
            w_intensity,
            w_relevance,
            w_expertise,
        } => map_bytes_in_given_order(vec![(
            "LinearV1",
            map_bytes_in_given_order(vec![
                ("w_relevance", decimal_bytes(w_relevance)),
                ("w_intensity", decimal_bytes(w_intensity)),
                ("w_expertise", decimal_bytes(w_expertise)),
                ("w_evidence", decimal_bytes(w_evidence)),
            ]),
        )]),
    }
}

fn mutant_grounding_formula_bytes(g: &GroundingFormula) -> Vec<u8> {
    match g {
        GroundingFormula::StepV1 { required_strength } => map_bytes_in_given_order(vec![(
            "StepV1",
            map_bytes_in_given_order(vec![(
                "required_strength",
                decimal_bytes(required_strength),
            )]),
        )]),
    }
}

fn mutant_approval_policy_bytes(a: &ApprovalPolicy) -> Vec<u8> {
    match a {
        ApprovalPolicy::ConsentV1 {
            threshold,
            quorum,
            supermajority_fallback,
        } => map_bytes_in_given_order(vec![(
            "ConsentV1",
            map_bytes_in_given_order(vec![
                ("threshold", decimal_bytes(threshold)),
                (
                    "supermajority_fallback",
                    decimal_bytes(supermajority_fallback),
                ),
                ("quorum", decimal_bytes(quorum)),
            ]),
        )]),
    }
}

fn mutant_lazy_consensus_policy_bytes(l: &LazyConsensusPolicy) -> Vec<u8> {
    match l {
        LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms,
            backstop_window_ms,
        } => map_bytes_in_given_order(vec![(
            "OpportunityBasedV1",
            map_bytes_in_given_order(vec![
                ("backstop_window_ms", decimal_bytes(backstop_window_ms)),
                ("active_window_ms", decimal_bytes(active_window_ms)),
            ]),
        )]),
    }
}

fn mutant_vote_budget_policy_bytes(v: &VoteBudgetPolicy) -> Vec<u8> {
    match v {
        VoteBudgetPolicy::FixedPerRoundV1 { budget } => map_bytes_in_given_order(vec![(
            "FixedPerRoundV1",
            map_bytes_in_given_order(vec![("budget", decimal_bytes(budget))]),
        )]),
    }
}

fn map_bytes_in_given_order(fields: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'm');
    append_len(&mut out, fields.len());
    for (key, value) in fields {
        append_len(&mut out, key.len());
        out.extend_from_slice(key.as_bytes());
        append_len(&mut out, value.len());
        out.extend_from_slice(&value);
    }
    out
}

fn decimal_bytes(value: &Decimal) -> Vec<u8> {
    ascii_number_bytes(b'd', &value.normalize().to_string())
}

fn ascii_number_bytes(tag: u8, value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(tag);
    append_len(&mut out, value.len());
    out.extend_from_slice(value.as_bytes());
    out
}

fn append_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u64).to_be_bytes());
}

fn decode_hex(input: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim();
    if !trimmed.len().is_multiple_of(2) {
        return Err("hex input has odd length".to_owned());
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let bytes = trimmed.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let high = hex_value(bytes[index])?;
        let low = hex_value(bytes[index + 1])?;
        out.push((high << 4) | low);
        index += 2;
    }
    Ok(out)
}

fn hex_value(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!("invalid hex byte: {byte}")),
    }
}
