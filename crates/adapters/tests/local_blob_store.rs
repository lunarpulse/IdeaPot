// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]
// The tests own a temporary directory and tamper with stored files directly.
#![allow(clippy::disallowed_methods)]

use ideapot_adapters::local_blob::LocalBlobStore;
use ideapot_application::{
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryPersistenceHarness,
        conformance::{
            attachment_lifecycle,
            blob_store::{blob_eraser_conformance_suite, blob_store_conformance_suite},
        },
    },
    BlobKey, BlobRef, BlobStoreError, BlobStorePort, Uuid,
};

struct TempRoot(std::path::PathBuf);

impl TempRoot {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("ideapot-blob-{}", Uuid::new_v4().simple())))
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn local_blob_store_satisfies_blob_store_contract() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);

    blob_store_conformance_suite(&store, 1).await;
    // A second store over the same directory sees the same bytes.
    blob_store_conformance_suite(&LocalBlobStore::new(&root.0), 2).await;
}

#[tokio::test]
async fn local_blob_store_satisfies_blob_eraser_contract() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);

    blob_eraser_conformance_suite(&store, 1).await;
    // A second store over the same directory sees the same bytes.
    blob_eraser_conformance_suite(&LocalBlobStore::new(&root.0), 2).await;
}

/// AD-12: the attachment lifecycle suite over local files yields the same
/// transcript as over the memory blob store.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_blob_store_satisfies_attachment_lifecycle() {
    let root = TempRoot::new();
    let local = attachment_lifecycle::run(
        &MemoryPersistenceHarness::default(),
        &LocalBlobStore::new(&root.0),
    )
    .await;
    let memory = attachment_lifecycle::run(
        &MemoryPersistenceHarness::default(),
        &MemoryBlobStore::new(),
    )
    .await;
    assert_eq!(local, memory);
}

#[tokio::test]
async fn local_blob_store_detects_bytes_changed_on_disk() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);
    let key = BlobKey(Uuid::from_u128(77));
    let reference = store
        .put(key, b"%PDF-1.4\n%%EOF\n".to_vec())
        .await
        .expect("put");
    std::fs::write(root.0.join(key.to_string()), b"%PDF-1.4\ntampered\n").expect("tamper");
    match store.get(&reference).await {
        Err(BlobStoreError::Integrity(_)) => {}
        other => panic!("tampered bytes must be Integrity, got {other:?}"),
    }
    let leftovers: Vec<_> = std::fs::read_dir(&root.0)
        .expect("root exists")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temporary files must not remain");
    assert_eq!(
        BlobRef::of(key, b"%PDF-1.4\n%%EOF\n"),
        reference,
        "put returns the reference of the stored bytes"
    );
}
