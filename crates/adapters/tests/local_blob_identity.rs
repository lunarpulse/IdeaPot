// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The identity marker of the local blob store (8.30): `<root>/.ideapot-store-id`
//! holds the hyphenated UUID and a line feed, is written create-only, is not an
//! object of the store and cannot be reached through an attachment key.
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]
// The tests own a temporary directory and plant files in it directly.
#![allow(clippy::disallowed_methods)]

use ideapot_adapters::local_blob::LocalBlobStore;
use ideapot_application::{
    ports::blob_store::encode_store_id, BlobKey, BlobRef, BlobStoreError, BlobStoreIdentityPort,
    BlobStorePort, Uuid, STORE_ID_NAME,
};

struct TempRoot(std::path::PathBuf);

impl TempRoot {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("ideapot-blob-id-{}", Uuid::new_v4().simple())))
    }

    fn marker(&self) -> std::path::PathBuf {
        self.0.join(STORE_ID_NAME)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn is_integrity<T: std::fmt::Debug>(result: Result<T, BlobStoreError>) -> bool {
    matches!(result, Err(BlobStoreError::Integrity(_)))
}

#[tokio::test]
async fn local_marker_is_written_create_only_and_read_back() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);
    assert_eq!(store.read_identity().await, Ok(None));

    let first = Uuid::from_u128(0x30);
    store.write_identity(first).await.expect("write the marker");
    assert_eq!(store.read_identity().await, Ok(Some(first)));
    assert_eq!(
        std::fs::read(root.marker()).expect("marker file"),
        format!("{first}\n").into_bytes(),
        "the marker is the hyphenated UUID and a line feed"
    );

    // Neither another id nor the same id replaces an existing marker.
    for id in [Uuid::from_u128(0x31), first] {
        assert!(is_integrity(store.write_identity(id).await), "{id}");
        assert_eq!(store.read_identity().await, Ok(Some(first)));
        assert_eq!(
            std::fs::read(root.marker()).expect("marker file"),
            encode_store_id(first),
            "the marker bytes are untouched"
        );
    }
    let leftovers: Vec<_> = std::fs::read_dir(&root.0)
        .expect("root exists")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "no staging file remains");
    // A second store over the same directory reads the same marker.
    assert_eq!(
        LocalBlobStore::new(&root.0).read_identity().await,
        Ok(Some(first))
    );
}

#[tokio::test]
async fn local_marker_that_is_not_exactly_a_uuid_and_a_line_feed_is_integrity() {
    // Hex letters in the id, so the upper-case spelling differs from the canonical one.
    let id = Uuid::from_u128(0xabcd_ef32);
    let hyphenated = id.hyphenated().to_string();
    let invalid: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("no line feed", hyphenated.clone().into_bytes()),
        ("carriage return", format!("{hyphenated}\r\n").into_bytes()),
        ("two line feeds", format!("{hyphenated}\n\n").into_bytes()),
        ("leading space", format!(" {hyphenated}\n").into_bytes()),
        (
            "upper case",
            format!("{}\n", hyphenated.to_uppercase()).into_bytes(),
        ),
        ("simple form", format!("{}\n", id.simple()).into_bytes()),
        ("not a uuid", b"not-a-uuid\n".to_vec()),
        ("not utf-8", vec![0xff, 0xfe, b'\n']),
    ];
    for (name, bytes) in invalid {
        let root = TempRoot::new();
        std::fs::create_dir_all(&root.0).expect("create the root");
        std::fs::write(root.marker(), &bytes).expect("plant the marker");
        let store = LocalBlobStore::new(&root.0);
        assert!(is_integrity(store.read_identity().await), "{name}");
        // An invalid marker still exists: it is never replaced.
        assert!(is_integrity(store.write_identity(id).await), "{name}");
        assert_eq!(
            std::fs::read(root.marker()).expect("marker file"),
            bytes,
            "{name}: the planted marker is untouched"
        );
    }
}

#[tokio::test]
async fn local_holds_objects_ignores_the_marker_and_staging_files() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);
    // A root that does not exist holds nothing.
    assert_eq!(store.holds_objects().await, Ok(false));

    store
        .write_identity(Uuid::from_u128(0x33))
        .await
        .expect("write the marker");
    assert_eq!(store.holds_objects().await, Ok(false), "the marker only");

    // Staging files of a write in progress, of an object and of the marker.
    let key = Uuid::from_u128(0x34);
    std::fs::write(root.0.join(format!(".{key}.abc.tmp")), b"partial").expect("staging file");
    std::fs::write(root.0.join(format!(".{STORE_ID_NAME}.abc.tmp")), b"partial")
        .expect("marker staging file");
    assert_eq!(
        store.holds_objects().await,
        Ok(false),
        "marker and staging files only"
    );

    // A hidden file that is not a staging file, and a visible `.tmp`, count.
    for name in [".hidden", "visible.tmp", "notes.txt"] {
        let other = TempRoot::new();
        std::fs::create_dir_all(&other.0).expect("create the root");
        let other_store = LocalBlobStore::new(&other.0);
        other_store
            .write_identity(Uuid::from_u128(0x35))
            .await
            .expect("write the marker");
        std::fs::write(other.0.join(name), b"x").expect("plant a file");
        assert_eq!(other_store.holds_objects().await, Ok(true), "{name}");
    }

    store
        .put(BlobKey(key), b"%PDF-1.4\n%%EOF\n".to_vec())
        .await
        .expect("put an object");
    assert_eq!(store.holds_objects().await, Ok(true), "a stored object");

    store.delete(&BlobKey(key)).await.expect("delete it again");
    assert_eq!(
        store.holds_objects().await,
        Ok(false),
        "after the object is deleted only the marker and staging files remain"
    );
}

#[tokio::test]
async fn local_marker_is_not_reachable_through_an_attachment_key() {
    let root = TempRoot::new();
    let store = LocalBlobStore::new(&root.0);
    let id = Uuid::from_u128(0x36);
    store.write_identity(id).await.expect("write the marker");
    let marker = encode_store_id(id);

    // No attachment key reads as the marker, and deleting any key (present or
    // absent) leaves the marker where it is.
    let keys = [
        Uuid::nil(),
        Uuid::from_u128(u128::MAX),
        id,
        Uuid::from_u128(0x37),
        Uuid::new_v4(),
    ]
    .map(BlobKey);
    for key in keys {
        let reference = BlobRef::of(key, &marker);
        assert_eq!(
            store.get(&reference).await,
            Err(BlobStoreError::Missing(key)),
            "{key}"
        );
        store.delete(&key).await.expect("delete an absent key");
    }
    for (index, key) in keys.into_iter().enumerate() {
        let bytes = format!("%PDF-1.4\nobject {index}\n%%EOF\n").into_bytes();
        let reference = store.put(key, bytes.clone()).await.expect("put");
        assert_eq!(store.get(&reference).await, Ok(bytes));
        store.delete(&key).await.expect("delete");
        assert_eq!(
            store.get(&reference).await,
            Err(BlobStoreError::Missing(key))
        );
    }
    assert_eq!(
        std::fs::read(root.marker()).expect("marker file"),
        marker,
        "the marker is byte-identical after every put, get and delete"
    );
    assert_eq!(store.read_identity().await, Ok(Some(id)));
}
