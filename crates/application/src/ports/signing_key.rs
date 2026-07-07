// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Signing-key port for edge-owned genesis signatures.
// TODO(4-2): key custody / OS-keyring / KMS backing for SigningKeyPort

use async_trait::async_trait;
use ideapot_kernel::canonical::CanonicalBytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifyingKeyBytes(pub [u8; 32]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignatureBytes(pub [u8; 64]);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigningError {
    KeyUnavailable(String),
    SigningFailed(String),
    VerificationFailed(String),
}

impl core::fmt::Display for SigningError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::KeyUnavailable(msg) => write!(f, "signing key unavailable: {msg}"),
            Self::SigningFailed(msg) => write!(f, "signing failed: {msg}"),
            Self::VerificationFailed(msg) => write!(f, "signature verification failed: {msg}"),
        }
    }
}

impl std::error::Error for SigningError {}

#[async_trait]
pub trait SigningKeyPort: Send + Sync {
    async fn verifying_key(&self) -> Result<VerifyingKeyBytes, SigningError>;

    async fn sign(&self, bytes: &CanonicalBytes) -> Result<SignatureBytes, SigningError>;
}
