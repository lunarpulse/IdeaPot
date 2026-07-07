// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Content-addressed constitution store port.

use async_trait::async_trait;
use ideapot_kernel::canonical::Hash;

use crate::Constitution;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstitutionStoreError {
    Missing(Hash),
    IntegrityError(String),
    StorageError(String),
}

impl core::fmt::Display for ConstitutionStoreError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Missing(hash) => write!(f, "constitution missing from content store: {hash}"),
            Self::IntegrityError(msg) => {
                write!(f, "constitution store integrity violation: {msg}")
            }
            Self::StorageError(msg) => write!(f, "constitution store error: {msg}"),
        }
    }
}

impl std::error::Error for ConstitutionStoreError {}

#[async_trait]
pub trait ConstitutionStorePort: Send + Sync {
    async fn get(&self, hash: Hash) -> Result<Constitution, ConstitutionStoreError>;

    async fn put(&self, constitution: &Constitution) -> Result<Hash, ConstitutionStoreError>;
}
