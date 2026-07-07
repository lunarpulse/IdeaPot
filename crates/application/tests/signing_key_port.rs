// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! SigningKeyPort integration tests — Story 2.3 Task 5.
//!
//! These tests pin the externally observable genesis-signing contract:
//! a deterministic edge key signs the canonical Constitution bytes, verification
//! is performed over the raw stored bytes, and a one-byte payload tamper maps to
//! genesis start-refusal.

#![allow(clippy::expect_used)]

use ideapot_adapters::signing_key::{
    verify_genesis_event_bytes, verify_genesis_signature_bytes, DeterministicSigningKey,
};
use ideapot_application::{ports::signing_key::SigningKeyPort, BreakKind, ConstitutionGenesis};
use ideapot_domain::{
    canonicalize, constitution_version, default_constitution_0, verify_descent, DescentCheck,
    DescentVerificationInput, REDUCER_VERSION,
};
use ideapot_kernel::canonical::CanonicalBytes;

const TEST_SIGNING_KEY_SEED: [u8; 32] = [0x42; 32];

#[tokio::test]
async fn deterministic_key_signs_default_genesis_constitution_and_verifies_raw_bytes() {
    let signing_key = DeterministicSigningKey::from_seed(TEST_SIGNING_KEY_SEED);
    let genesis_constitution = default_constitution_0();
    let canonical_genesis = canonicalize(&genesis_constitution);

    let public_key = signing_key
        .verifying_key()
        .await
        .expect("deterministic test signing key exposes its verifying key");
    let signature = signing_key
        .sign(&canonical_genesis)
        .await
        .expect("deterministic test signing key signs canonical constitution bytes");

    assert_eq!(
        public_key.0.len(),
        32,
        "ed25519 verifying keys stored on ConstitutionGenesis are raw 32-byte keys"
    );
    assert_eq!(
        signature.0.len(),
        64,
        "ed25519 signatures stored on ConstitutionGenesis are raw 64-byte signatures"
    );
    assert_eq!(
        verify_genesis_signature_bytes(&canonical_genesis, public_key, signature),
        Ok(()),
        "valid genesis signatures must verify against the raw canonical Constitution bytes"
    );

    let genesis = ConstitutionGenesis {
        constitution_hash: constitution_version(&genesis_constitution),
        public_key: public_key.0,
        signature: signature.0,
        min_reducer_version: REDUCER_VERSION,
    };
    let verified = verify_genesis_event_bytes(&canonical_genesis, &genesis)
        .expect("real ed25519 signature verifies genesis canonical bytes");
    assert_eq!(
        verify_descent(
            &verified,
            &[],
            DescentVerificationInput::new(REDUCER_VERSION, 10, 11)
        ),
        DescentCheck::Valid,
        "verified genesis witness must be accepted by the pure descent path"
    );
}

#[tokio::test]
async fn magic_constant_genesis_signature_is_rejected_without_real_ed25519_verification() {
    let genesis_constitution = default_constitution_0();
    let canonical_genesis = canonicalize(&genesis_constitution);
    let genesis = ConstitutionGenesis {
        constitution_hash: constitution_version(&genesis_constitution),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    };

    assert_eq!(
        verify_genesis_event_bytes(&canonical_genesis, &genesis),
        Err(BreakKind::GenesisSignatureInvalid),
        "magic constants alone must not construct a verified genesis witness"
    );
}

#[tokio::test]
async fn raw_payload_tamper_maps_to_genesis_signature_invalid_start_refusal() {
    let signing_key = DeterministicSigningKey::from_seed(TEST_SIGNING_KEY_SEED);
    let genesis_constitution = default_constitution_0();
    let canonical_genesis = canonicalize(&genesis_constitution);

    let public_key = signing_key
        .verifying_key()
        .await
        .expect("deterministic test signing key exposes its verifying key");
    let signature = signing_key
        .sign(&canonical_genesis)
        .await
        .expect("deterministic test signing key signs canonical constitution bytes");

    let mut tampered_raw_payload = canonical_genesis.as_bytes().to_vec();
    tampered_raw_payload[0] ^= 0x01;

    let tampered_canonical_payload = CanonicalBytes::from_bytes_unchecked(tampered_raw_payload);
    let genesis = ConstitutionGenesis {
        constitution_hash: constitution_version(&genesis_constitution),
        public_key: public_key.0,
        signature: signature.0,
        min_reducer_version: REDUCER_VERSION,
    };

    assert_eq!(
        verify_genesis_event_bytes(&tampered_canonical_payload, &genesis),
        Err(BreakKind::GenesisSignatureInvalid),
        "a one-byte raw payload tamper must refuse genesis start as GenesisSignatureInvalid"
    );
}
