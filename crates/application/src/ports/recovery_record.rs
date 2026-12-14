// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery record port (13.18): the append-only, hash-chained record of
//! restriction effects kept outside the database, so a restored database can
//! be checked against what was restricted before the backup.

use ideapot_domain::recovery::{RecordHead, RecoveryEffect, Segment};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryRecordError {
    /// The store could not be reached or did not confirm the write; retryable.
    Unavailable(String),
    /// The request is not valid for the record's state (no genesis yet, or the
    /// record already exists).
    Rejected(String),
    /// Stored bytes failed decoding or digest checks.
    Corrupt(String),
}

impl core::fmt::Display for RecoveryRecordError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unavailable(detail) => write!(f, "recovery record unavailable: {detail}"),
            Self::Rejected(detail) => write!(f, "recovery record rejected: {detail}"),
            Self::Corrupt(detail) => write!(f, "recovery record corrupt: {detail}"),
        }
    }
}

impl std::error::Error for RecoveryRecordError {}

#[async_trait::async_trait]
pub trait RecoveryRecordPort: Send + Sync {
    /// Writes the genesis segment for a new installation; `Rejected` if the record already exists.
    async fn init(
        &self,
        installation_id: ideapot_kernel::Uuid,
    ) -> Result<RecordHead, RecoveryRecordError>;

    /// Appends one segment holding `effects` after the current head and returns the head READ BACK
    /// from the store (durable position = verified read-back, not "put returned"). `Unavailable`
    /// on any store failure; `Rejected` when not initialised.
    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError>;

    /// The verified current head, or `None` when the record has no genesis yet.
    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError>;

    /// Every segment in order (decoded and digest-checked individually; the chain is verified by
    /// the caller with `verify_chain`).
    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError>;
}
