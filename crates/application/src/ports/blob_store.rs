// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Binary-original store port (AD-1, AD-12).
//!
//! Bytes are stored before the ledger commit; batches carry only the returned
//! [`BlobRef`]. Reads verify the stored bytes against the reference's digest and
//! size, so a reference can never yield bytes it does not name.

use async_trait::async_trait;
use ideapot_kernel::blob::{BlobKey, BlobRef};
use ideapot_kernel::Uuid;

/// The reserved name of the store's identity marker: an object (a file) at the
/// store root. An attachment key is a hyphenated UUID, so no attachment can
/// name, list or delete it.
pub const STORE_ID_NAME: &str = ".ideapot-store-id";

/// The marker text of `id`: the hyphenated UUID and a line feed.
pub fn encode_store_id(id: Uuid) -> Vec<u8> {
    format!("{}\n", id.hyphenated()).into_bytes()
}

/// The id a marker holds. Anything but exactly what [`encode_store_id`]
/// writes is `Integrity`: a marker nobody can vouch for is never an identity.
pub fn decode_store_id(bytes: &[u8]) -> Result<Uuid, BlobStoreError> {
    let invalid = || BlobStoreError::Integrity("the store identity marker is not valid".into());
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let id =
        Uuid::parse_str(text.strip_suffix('\n').ok_or_else(invalid)?).map_err(|_| invalid())?;
    if encode_store_id(id) == bytes {
        Ok(id)
    } else {
        Err(invalid())
    }
}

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

/// The deleting role of a blob store: [`BlobStorePort`] plus two checks that a
/// deleted key left no bytes behind as an object version or a retained copy:
/// one over the store's settings and one over the key's own history. Kept
/// apart so only the erasure pass needs them and other implementations of the
/// read/write port stay unchanged.
#[async_trait]
pub trait BlobEraserPort: BlobStorePort {
    /// Reads the store's retention settings again and succeeds only when a
    /// deleted key no longer holds its bytes anywhere: no version history, no
    /// lock, no default retention. Fails when the settings cannot be read.
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError>;

    /// Proves that nothing is held under `key` anywhere: no object version,
    /// no delete marker, nothing kept by a retention or a legal hold. There is
    /// no default body: a default `Ok` would claim a proof nobody made.
    ///
    /// - `Ok`: the key's whole history was read and holds nothing.
    /// - `Integrity`: a version or delete marker (one under retention or hold
    ///   included) still exists under the key.
    /// - `Storage`: the history could not be read to the end, so nothing is
    ///   proven.
    ///
    /// Only meaningful after the key read as `Missing`: a store without
    /// history (memory, local files) answers `Ok` for any key, a stored one
    /// included, while the S3 store refuses a stored key. The shared
    /// conformance suite therefore asks it of deleted keys only.
    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError>;
}

/// A blob store that keeps one opaque identity next to its bytes (8.30): the
/// marker named [`STORE_ID_NAME`] at the store root. The ledger records the id
/// of the store it is bound to; an absence read counts only from a store whose
/// marker equals it (`services::blob_binding`). Only the operator's explicit
/// bind writes a marker; no read creates or changes one.
#[async_trait]
pub trait BlobStoreIdentityPort: BlobEraserPort {
    /// The id in the store's marker; `None` when there is no marker.
    /// `Integrity` for a marker that is not exactly the hyphenated UUID and a
    /// line feed, `Storage` when the marker could not be read.
    async fn read_identity(&self) -> Result<Option<Uuid>, BlobStoreError>;

    /// Writes the marker, create-only: `Integrity` when a marker exists
    /// already (whatever it holds); it is never replaced.
    async fn write_identity(&self, id: Uuid) -> Result<(), BlobStoreError>;

    /// Whether the store holds any object other than its marker and the
    /// temporary files of a write in progress. An absent root holds none.
    async fn holds_objects(&self) -> Result<bool, BlobStoreError>;
}
