// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Explicit external anchoring port.
// TODO(post-2.3 / Epic 4): real Rekor v2 client

use async_trait::async_trait;
use ideapot_kernel::canonical::Hash;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorRequest {
    pub target_hash: Hash,
    pub anchor_kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorReceipt {
    pub target_hash: Hash,
    pub anchor_kind: String,
    pub receipt: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchoringError {
    Unavailable(String),
    Refused(String),
}

impl core::fmt::Display for AnchoringError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unavailable(msg) => write!(f, "anchoring unavailable: {msg}"),
            Self::Refused(msg) => write!(f, "anchoring refused: {msg}"),
        }
    }
}

impl std::error::Error for AnchoringError {}

#[async_trait]
pub trait AnchoringPort: Send + Sync {
    async fn anchor(&self, request: AnchorRequest) -> Result<AnchorReceipt, AnchoringError>;
}
