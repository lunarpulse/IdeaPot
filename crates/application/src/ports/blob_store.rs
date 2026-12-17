// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Binary-original store port (AD-1, AD-12).
//!
//! Bytes are stored before the ledger commit; batches carry only the returned
//! [`BlobRef`]. Reads verify the stored bytes against the reference's digest and
//! size, so a reference can never yield bytes it does not name.

use async_trait::async_trait;
use ideapot_kernel::blob::{BlobKey, BlobRef};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobStoreError {
    Missing(BlobKey),
    Integrity(String),
    Storage(String),
}

impl core::fmt::Display for BlobStoreError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Missing(key) => write!(f, "blob missing from store: {key}"),
            Self::Integrity(msg) => write!(f, "blob store integrity violation: {msg}"),
            Self::Storage(msg) => write!(f, "blob store error: {msg}"),
        }
    }
}

impl std::error::Error for BlobStoreError {}

#[async_trait]
pub trait BlobStorePort: Send + Sync {
    /// Stores `bytes` under `key` and returns their reference. Re-putting the
    /// same bytes under the same key is idempotent; different bytes under an
    /// existing key are an integrity error.
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError>;

    /// Returns the bytes for `reference`; `Integrity` when the stored bytes do
    /// not match its digest and size, `Missing` when nothing is stored.
    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError>;

    /// Removes the bytes under `key`; removing an absent key succeeds.
    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError>;
}

/// The deleting role of a blob store: [`BlobStorePort`] plus a check that a
/// deleted key left no bytes behind as an object version or a retained copy.
/// Kept apart so only the erasure pass needs it and other implementations of
/// the read/write port stay unchanged.
#[async_trait]
pub trait BlobEraserPort: BlobStorePort {
    /// Reads the store's retention settings again and succeeds only when a
    /// deleted key no longer holds its bytes anywhere: no version history, no
    /// lock, no default retention. Fails when the settings cannot be read.
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError>;
}
