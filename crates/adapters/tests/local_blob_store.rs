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
    BlobEraserPort, BlobKey, BlobRef, BlobStoreError, BlobStorePort, Uuid,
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

// ── 8.31: the staging links of a key are part of what the store holds ────────

const PDF: &[u8] = b"%PDF-1.4\n%%EOF\n";

fn is_integrity(result: Result<(), BlobStoreError>) -> bool {
    matches!(result, Err(BlobStoreError::Integrity(_)))
}

/// A hard link to the committed file of `key` named the way `put` stages it
/// (`.<key>.<32 hex>.tmp`), as a writer that never got to unlink it leaves it.
fn plant_staging_link(root: &TempRoot, key: BlobKey) -> std::path::PathBuf {
    let link = root
        .0
        .join(format!(".{key}.{}.tmp", Uuid::new_v4().simple()));
    std::fs::hard_link(root.0.join(key.to_string()), &link).expect("plant the staging link");
    link
}

/// A committed file with a surviving staging link is still bytes of the key:
/// the proof refuses, and a delete removes both names before the proof is Ok.
#[tokio::test]
async fn blob_proof_a_surviving_staging_link_keeps_the_key_retained() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);
    let key = BlobKey(Uuid::from_u128(0x3101));
    store.put(key, PDF.to_vec()).await.expect("put");
    let link = plant_staging_link(&root, key);

    assert!(
        is_integrity(store.confirm_key_unretained(&key).await),
        "the committed file and its staging link are held"
    );

    store.delete(&key).await.expect("delete");
    assert!(!root.0.join(key.to_string()).exists(), "the final file");
    assert!(!link.exists(), "the staging link");
    assert_eq!(store.confirm_key_unretained(&key).await, Ok(()));
}

/// Only the staging link is left (the final file is gone): the bytes are
/// still on disk, so the proof refuses until a delete removes the link.
#[tokio::test]
async fn blob_proof_a_staging_link_alone_keeps_the_key_retained() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);
    let key = BlobKey(Uuid::from_u128(0x3102));
    store.put(key, PDF.to_vec()).await.expect("put");
    let link = plant_staging_link(&root, key);
    std::fs::remove_file(root.0.join(key.to_string())).expect("remove the final file");

    assert!(
        is_integrity(store.confirm_key_unretained(&key).await),
        "the staging link alone holds the bytes"
    );

    store.delete(&key).await.expect("delete");
    assert!(!link.exists(), "delete removes the staging link");
    assert_eq!(store.confirm_key_unretained(&key).await, Ok(()));
}

/// Delete removes the staging links of the key and nothing else: another
/// key's file and staging link, and names that are not exactly
/// `.<key>.<32 hex>.tmp`, stay.
#[tokio::test]
async fn blob_proof_delete_removes_only_the_staging_links_of_its_key() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);
    let key = BlobKey(Uuid::from_u128(0x3103));
    let neighbour = BlobKey(Uuid::from_u128(0x3104));
    store.put(key, PDF.to_vec()).await.expect("put the key");
    store
        .put(neighbour, b"%PDF-1.4\nneighbour\n%%EOF\n".to_vec())
        .await
        .expect("put the neighbour");
    let first_link = plant_staging_link(&root, key);
    let second_link = plant_staging_link(&root, key);
    let neighbour_link = plant_staging_link(&root, neighbour);

    let hex = "0".repeat(32);
    let not_hex = "z".repeat(32);
    let decoys = [
        format!(".{key}.abc.tmp"),
        format!(".{key}.{hex}.tmp.bak"),
        format!(".{key}.{}.tmp", &hex[..31]),
        format!("{key}.{hex}.tmp"),
        format!(".{key}.{not_hex}.tmp"),
    ]
    .map(|name| root.0.join(name));
    for decoy in &decoys {
        std::fs::write(decoy, b"not a staging link of the key").expect("plant a decoy");
    }

    store.delete(&key).await.expect("delete");

    assert!(!root.0.join(key.to_string()).exists(), "the final file");
    assert!(!first_link.exists(), "the first staging link");
    assert!(!second_link.exists(), "the second staging link");
    for decoy in &decoys {
        assert!(decoy.exists(), "{decoy:?} is not a staging name of the key");
    }
    assert!(
        root.0.join(neighbour.to_string()).exists() && neighbour_link.exists(),
        "the neighbour's file and staging link are untouched"
    );
    assert_eq!(
        store.confirm_key_unretained(&key).await,
        Ok(()),
        "names of another form hold nothing of the key"
    );
    assert!(
        is_integrity(store.confirm_key_unretained(&neighbour).await),
        "the neighbour is still held"
    );
}

/// A root that does not exist holds nothing; a root that cannot be read
/// proves nothing.
#[tokio::test]
async fn blob_proof_a_missing_root_holds_nothing_and_an_unreadable_root_is_storage() {
    let root = TempRoot::new();
    let key = BlobKey(Uuid::from_u128(0x3105));

    let missing = LocalBlobStore::new(root.0.join("not-created"));
    assert_eq!(missing.confirm_key_unretained(&key).await, Ok(()));

    // A regular file where the directory should be cannot be listed.
    std::fs::create_dir_all(&root.0).expect("create the temporary parent");
    let not_a_directory = root.0.join("blobs");
    std::fs::write(&not_a_directory, b"not a directory").expect("plant a file as the root");
    let unreadable = LocalBlobStore::new(&not_a_directory);
    let result = unreadable.confirm_key_unretained(&key).await;
    assert!(
        matches!(result, Err(BlobStoreError::Storage(_))),
        "{result:?}"
    );
}
