// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! BlobStorePort conformance suite (epic 3 entry 2; entry 4 adds S3).
//!
//! Portable scenarios every binary-original store must satisfy:
//! - `put` returns the key, SHA-256 digest and byte size; `get` returns the bytes.
//! - re-putting identical bytes under a key is idempotent; different bytes are `Integrity`.
//! - an absent key is typed `Missing`.
//! - after `delete`, `get` is `Missing`; deleting an absent key succeeds.
//! - a reference whose digest or size differs from the stored bytes is `Integrity`.

use ideapot_kernel::blob::{BlobKey, BlobRef, ContentDigest};
use ideapot_kernel::Uuid;

use crate::ports::blob_store::{BlobStoreError, BlobStorePort};

/// Run the reusable BlobStorePort conformance scenarios. Keys are derived from
/// `seed` so one store instance can run the suite more than once.
pub async fn blob_store_conformance_suite<S>(store: &S, seed: u128)
where
    S: BlobStorePort + ?Sized,
{
    scenario_put_then_get_round_trips(store, seed).await;
    scenario_put_is_idempotent_and_rejects_different_bytes(store, seed).await;
    scenario_missing_key_is_typed(store, seed).await;
    scenario_delete_then_get_is_missing(store, seed).await;
    scenario_mismatched_reference_is_integrity(store, seed).await;
}

fn key(seed: u128, n: u128) -> BlobKey {
    BlobKey(Uuid::from_u128(seed.wrapping_mul(16).wrapping_add(n)))
}

fn pdf(marker: &str) -> Vec<u8> {
    format!("%PDF-1.4\n% {marker}\n%%EOF\n").into_bytes()
}

async fn scenario_put_then_get_round_trips<S>(store: &S, seed: u128)
where
    S: BlobStorePort + ?Sized,
{
    let key = key(seed, 1);
    let bytes = pdf("round trip");
    let reference = store
        .put(key, bytes.clone())
        .await
        .expect("put must store new bytes");
    assert_eq!(
        reference,
        BlobRef {
            key,
            digest: ContentDigest::of(&bytes),
            size_bytes: bytes.len() as u64,
        },
        "put must return the key, SHA-256 digest and byte size of the stored bytes"
    );
    assert_eq!(
        store
            .get(&reference)
            .await
            .expect("stored bytes are readable"),
        bytes,
        "get must return exactly the stored bytes"
    );
}

async fn scenario_put_is_idempotent_and_rejects_different_bytes<S>(store: &S, seed: u128)
where
    S: BlobStorePort + ?Sized,
{
    let key = key(seed, 2);
    let bytes = pdf("idempotent");
    let first = store.put(key, bytes.clone()).await.expect("first put");
    let second = store
        .put(key, bytes.clone())
        .await
        .expect("re-putting identical bytes must succeed");
    assert_eq!(
        first, second,
        "identical re-put must return the same reference"
    );
    match store.put(key, pdf("other")).await {
        Err(BlobStoreError::Integrity(_)) => {}
        other => panic!("different bytes under an existing key must be Integrity, got {other:?}"),
    }
    assert_eq!(
        store.get(&first).await.expect("original bytes survive"),
        bytes,
        "a rejected overwrite must leave the original bytes"
    );
}

async fn scenario_missing_key_is_typed<S>(store: &S, seed: u128)
where
    S: BlobStorePort + ?Sized,
{
    let reference = BlobRef::of(key(seed, 3), &pdf("never stored"));
    match store.get(&reference).await {
        Err(BlobStoreError::Missing(missing)) => assert_eq!(missing, reference.key),
        other => panic!("absent key must be typed Missing, got {other:?}"),
    }
}

async fn scenario_delete_then_get_is_missing<S>(store: &S, seed: u128)
where
    S: BlobStorePort + ?Sized,
{
    let key = key(seed, 4);
    let reference = store.put(key, pdf("deleted")).await.expect("put");
    store.delete(&key).await.expect("delete stored key");
    match store.get(&reference).await {
        Err(BlobStoreError::Missing(missing)) => assert_eq!(missing, key),
        other => panic!("deleted key must be Missing, got {other:?}"),
    }
    store
        .delete(&key)
        .await
        .expect("deleting an absent key must succeed");
}

async fn scenario_mismatched_reference_is_integrity<S>(store: &S, seed: u128)
where
    S: BlobStorePort + ?Sized,
{
    let key = key(seed, 5);
    let stored = store.put(key, pdf("stored")).await.expect("put");
    let other = pdf("different");
    for reference in [
        BlobRef {
            digest: ContentDigest::of(&other),
            ..stored
        },
        BlobRef {
            size_bytes: stored.size_bytes + 1,
            ..stored
        },
    ] {
        match store.get(&reference).await {
            Err(BlobStoreError::Integrity(_)) => {}
            other => panic!(
                "a reference whose digest or size differs from the stored bytes must be Integrity, got {other:?}"
            ),
        }
    }
}
