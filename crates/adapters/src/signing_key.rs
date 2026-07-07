// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ed25519 signing-key adapters.

use async_trait::async_trait;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use ideapot_application::{
    ports::signing_key::{SignatureBytes, SigningError, SigningKeyPort, VerifyingKeyBytes},
    BreakKind, ConstitutionGenesis, VerifiedGenesis,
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

pub fn verify_genesis_signature_bytes(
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
