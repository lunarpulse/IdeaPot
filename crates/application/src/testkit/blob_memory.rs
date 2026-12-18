// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-memory [`BlobStorePort`] for tests and the conformance suite.

use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use ideapot_kernel::blob::{BlobKey, BlobRef};
use ideapot_kernel::Uuid;
use parking_lot::Mutex;

use crate::ports::blob_store::{
    BlobEraserPort, BlobStoreError, BlobStoreIdentityPort, BlobStorePort,
};

#[derive(Clone, Default)]
pub struct MemoryBlobStore {
    entries: Arc<Mutex<HashMap<BlobKey, Vec<u8>>>>,
    /// The identity marker, kept apart from the objects: no key names it.
    identity: Arc<Mutex<Option<Uuid>>>,
}

impl MemoryBlobStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl BlobStorePort for MemoryBlobStore {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        let reference = BlobRef::of(key, &bytes);
        let mut entries = self.entries.lock();
        match entries.get(&key) {
            Some(existing) if existing != &bytes => Err(BlobStoreError::Integrity(format!(
                "key {key} already holds different bytes"
            ))),
            Some(_) => Ok(reference),
            None => {
                entries.insert(key, bytes);
                Ok(reference)
            }
        }
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        let bytes = self
            .entries
            .lock()
            .get(&reference.key)
            .cloned()
            .ok_or(BlobStoreError::Missing(reference.key))?;
        if reference.matches(&bytes) {
            Ok(bytes)
        } else {
            Err(BlobStoreError::Integrity(format!(
                "stored bytes for {} do not match the reference",
                reference.key
            )))
        }
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.entries.lock().remove(key);
        Ok(())
    }
}

#[async_trait]
impl BlobEraserPort for MemoryBlobStore {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        Ok(())
    }

    /// A removed map entry keeps no history.
    async fn confirm_key_unretained(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
        Ok(())
    }
}

#[async_trait]
impl BlobStoreIdentityPort for MemoryBlobStore {
    async fn read_identity(&self) -> Result<Option<Uuid>, BlobStoreError> {
        Ok(*self.identity.lock())
    }

    async fn write_identity(&self, id: Uuid) -> Result<(), BlobStoreError> {
        let mut identity = self.identity.lock();
        if identity.is_some() {
            return Err(BlobStoreError::Integrity(
                "the store identity marker exists already".into(),
            ));
        }
        *identity = Some(id);
        Ok(())
    }

    async fn holds_objects(&self) -> Result<bool, BlobStoreError> {
        Ok(!self.entries.lock().is_empty())
    }
}
