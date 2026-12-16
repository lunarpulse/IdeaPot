// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ed25519 signing-key adapters.

use async_trait::async_trait;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use ideapot_application::{
    checkpoint::{CheckpointError, CheckpointSummary, KeyId, SignedStreamCheckpoint},
    ports::signing_key::{SignatureBytes, SigningError, SigningKeyPort, VerifyingKeyBytes},
    BreakKind, ConstitutionGenesis, Uuid, VerifiedGenesis,
};
use ideapot_kernel::canonical::CanonicalBytes;

#[derive(Clone)]
pub struct DeterministicSigningKey {
    key: SigningKey,
}

impl DeterministicSigningKey {
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self {
            key: SigningKey::from_bytes(&seed),
        }
    }
}

#[async_trait]
impl SigningKeyPort for DeterministicSigningKey {
    async fn verifying_key(&self) -> Result<VerifyingKeyBytes, SigningError> {
        Ok(VerifyingKeyBytes(self.key.verifying_key().to_bytes()))
    }

    async fn sign(&self, bytes: &CanonicalBytes) -> Result<SignatureBytes, SigningError> {
        Ok(SignatureBytes(self.key.sign(bytes.as_bytes()).to_bytes()))
    }
}

/// Strict Ed25519 verification over raw canonical bytes; shared by every signed artifact.
pub fn verify_ed25519_signature_bytes(
    bytes: &CanonicalBytes,
    public_key: VerifyingKeyBytes,
    signature: SignatureBytes,
) -> Result<(), SigningError> {
    let verifying_key = VerifyingKey::from_bytes(&public_key.0)
        .map_err(|e| SigningError::VerificationFailed(format!("invalid public key: {e}")))?;
    let signature = Signature::from_bytes(&signature.0);
    verifying_key
        .verify_strict(bytes.as_bytes(), &signature)
        .map_err(|e| SigningError::VerificationFailed(format!("invalid signature: {e}")))
}

pub fn verify_genesis_signature_bytes(
    bytes: &CanonicalBytes,
    public_key: VerifyingKeyBytes,
    signature: SignatureBytes,
) -> Result<(), SigningError> {
    verify_ed25519_signature_bytes(bytes, public_key, signature)
}

/// Checks a checkpoint against the operator's trusted keys, never a key the file
/// supplies: the key is picked by recomputed fingerprint from `trusted_keys`.
/// A valid signature by a trusted key is all this proves; the key's active day
/// window and any database comparison belong to the caller.
pub fn verify_stream_checkpoint(
    signed: &SignedStreamCheckpoint,
    expected_ledger_id: Uuid,
    trusted_keys: &[VerifyingKeyBytes],
) -> Result<CheckpointSummary, CheckpointError> {
    if signed.checkpoint().ledger_id() != expected_ledger_id {
        return Err(CheckpointError::LedgerMismatch);
    }
    let key = trusted_keys
        .iter()
        .find(|key| KeyId::of(key) == signed.key_id())
        .ok_or(CheckpointError::UntrustedKey)?;
    verify_ed25519_signature_bytes(&signed.signing_bytes(), *key, signed.signature())
        .map_err(|_| CheckpointError::SignatureRejected)?;
    Ok(CheckpointSummary::of(signed))
}

pub fn verify_genesis_event_bytes(
    bytes: &CanonicalBytes,
    genesis: &ConstitutionGenesis,
) -> Result<VerifiedGenesis, BreakKind> {
    verify_genesis_signature_bytes(
        bytes,
        VerifyingKeyBytes(genesis.public_key),
        SignatureBytes(genesis.signature),
    )
    .map_err(|_| BreakKind::GenesisSignatureInvalid)?;

    Ok(VerifiedGenesis::from_verified(genesis.clone()))
}
