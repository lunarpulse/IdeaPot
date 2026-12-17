// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use ideapot_application::{
    testkit::{
        blob_memory::MemoryBlobStore,
        conformance::blob_store::{blob_eraser_conformance_suite, blob_store_conformance_suite},
    },
    BlobKey, BlobRef, BlobStoreError, BlobStorePort, Uuid,
};
use parking_lot::Mutex;

#[tokio::test]
async fn memory_blob_store_satisfies_blob_store_contract() {
    let store = MemoryBlobStore::new();

    blob_store_conformance_suite(&store, 1).await;
    // Keys derive from the seed, so the same instance can run the suite again.
    blob_store_conformance_suite(&store, 2).await;
}

#[tokio::test]
async fn memory_blob_store_satisfies_blob_eraser_contract() {
    let store = MemoryBlobStore::new();

    blob_eraser_conformance_suite(&store, 1).await;
    blob_eraser_conformance_suite(&store, 2).await;
}

#[tokio::test]
async fn conformance_suite_rejects_unverified_get_mutant() {
    let store = UnverifiedGetBlobStore::default();

    let result = tokio::spawn(async move {
        blob_store_conformance_suite(&store, 1).await;
    })
    .await;

    assert!(
        result.is_err(),
        "blob store conformance suite must fail a mutant whose get ignores the reference digest and size"
    );
}

#[tokio::test]
async fn conformance_suite_rejects_no_op_delete_mutant() {
    let store = NoOpDeleteBlobStore::default();

    let result = tokio::spawn(async move {
        blob_store_conformance_suite(&store, 1).await;
    })
    .await;

    assert!(
        result.is_err(),
        "blob store conformance suite must fail a mutant whose delete keeps the bytes"
    );
}

#[tokio::test]
async fn faulting_blob_store_surfaces_storage_error_without_misclassifying() {
    let store = FaultingBlobStore;
    let key = BlobKey(Uuid::from_u128(7));
    let reference = BlobRef::of(key, b"%PDF-1.4\n%%EOF\n");

    match store.get(&reference).await {
        Err(BlobStoreError::Storage(message)) => assert_eq!(
            message, "injected blob-store read failure",
            "infrastructure failures must surface as Storage, not Missing"
        ),
        Err(BlobStoreError::Missing(missing)) => {
            panic!("storage failure for {missing} was misclassified as typed Missing")
        }
        Err(BlobStoreError::Integrity(message)) => {
            panic!("storage failure was misclassified as integrity failure: {message}")
        }
        Ok(bytes) => panic!("faulting store unexpectedly returned {} bytes", bytes.len()),
    }

    match store.put(key, b"%PDF-1.4\n%%EOF\n".to_vec()).await {
        Err(BlobStoreError::Storage(message)) => assert_eq!(
            message, "injected blob-store write failure",
            "write-path infrastructure failures must surface as Storage"
        ),
        Err(BlobStoreError::Missing(missing)) => {
            panic!("write failure was misclassified as Missing for {missing}")
        }
        Err(BlobStoreError::Integrity(message)) => {
            panic!("write failure was misclassified as integrity failure: {message}")
        }
        Ok(reference) => panic!("faulting store unexpectedly stored {reference:?}"),
    }

    match store.delete(&key).await {
        Err(BlobStoreError::Storage(message)) => {
            assert_eq!(message, "injected blob-store delete failure")
        }
        other => panic!("delete failure must surface as Storage, got {other:?}"),
    }
}

/// Mutant: `get` returns whatever bytes live under the key without checking
/// the reference digest or size.
#[derive(Clone, Default)]
struct UnverifiedGetBlobStore {
    entries: Arc<Mutex<HashMap<BlobKey, Vec<u8>>>>,
}

#[async_trait]
impl BlobStorePort for UnverifiedGetBlobStore {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        let reference = BlobRef::of(key, &bytes);
        let mut entries = self.entries.lock();
        match entries.get(&key) {
            Some(existing) if existing != &bytes => Err(BlobStoreError::Integrity(
                "key holds different bytes".into(),
            )),
            _ => {
                entries.insert(key, bytes);
                Ok(reference)
            }
        }
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.entries
            .lock()
            .get(&reference.key)
            .cloned()
            .ok_or(BlobStoreError::Missing(reference.key))
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.entries.lock().remove(key);
        Ok(())
    }
}

/// Mutant: `delete` reports success but keeps the bytes readable.
#[derive(Clone, Default)]
struct NoOpDeleteBlobStore {
    inner: MemoryBlobStore,
}

#[async_trait]
impl BlobStorePort for NoOpDeleteBlobStore {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.inner.put(key, bytes).await
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.inner.get(reference).await
    }

    async fn delete(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
        Ok(())
    }
}

struct FaultingBlobStore;

#[async_trait]
impl BlobStorePort for FaultingBlobStore {
    async fn put(&self, _key: BlobKey, _bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        Err(BlobStoreError::Storage(
            "injected blob-store write failure".into(),
        ))
    }

    async fn get(&self, _reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        Err(BlobStoreError::Storage(
            "injected blob-store read failure".into(),
        ))
    }

    async fn delete(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
        Err(BlobStoreError::Storage(
            "injected blob-store delete failure".into(),
        ))
    }
}
