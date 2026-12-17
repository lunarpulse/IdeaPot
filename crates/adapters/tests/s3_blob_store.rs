// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S3 [`BlobStorePort`] against a version-pinned RustFS (AD-12).
//!
//! Ignored by default; run against a live endpoint with
//! `IDEAPOT_S3_TEST_ENDPOINT`, `IDEAPOT_S3_TEST_ACCESS_KEY_ID` and
//! `IDEAPOT_S3_TEST_SECRET_ACCESS_KEY` set:
//! `cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored`.
//! Every test creates its own uniquely named bucket and removes it afterwards.
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::future::Future;

use ideapot_adapters::s3_blob::{bucket_request, create_bucket, S3BlobStore, S3Settings};
use ideapot_application::{
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryPersistenceHarness,
        conformance::{
            attachment_lifecycle,
            blob_store::{blob_eraser_conformance_suite, blob_store_conformance_suite},
        },
    },
    BlobEraserPort, BlobKey, BlobStoreError, BlobStorePort, Uuid,
};
use object_store::{aws::AmazonS3Builder, path::Path, ObjectStore, ObjectStoreExt, PutPayload};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} must be set to run the RustFS tests"))
}

/// Settings for a fresh, uniquely named bucket on the test endpoint.
fn fresh_settings() -> S3Settings {
    let endpoint = env("IDEAPOT_S3_TEST_ENDPOINT");
    S3Settings {
        allow_http: endpoint.starts_with("http://"),
        endpoint,
        bucket: format!("ideapot-test-{}", Uuid::new_v4().simple()),
        region: "us-east-1".to_owned(),
        access_key_id: env("IDEAPOT_S3_TEST_ACCESS_KEY_ID"),
        secret_access_key: env("IDEAPOT_S3_TEST_SECRET_ACCESS_KEY"),
    }
}

/// A raw `object_store` client on the same bucket, bypassing the adapter.
fn raw_store(settings: &S3Settings) -> object_store::aws::AmazonS3 {
    AmazonS3Builder::new()
        .with_endpoint(&settings.endpoint)
        .with_bucket_name(&settings.bucket)
        .with_region(&settings.region)
        .with_access_key_id(&settings.access_key_id)
        .with_secret_access_key(&settings.secret_access_key)
        .with_allow_http(settings.allow_http)
        .build()
        .expect("raw S3 client")
}

async fn expect_ok(
    settings: &S3Settings,
    method: &str,
    query: Option<&str>,
    headers: &[(&'static str, &str)],
    body: &str,
) {
    let response = bucket_request(settings, method, query, headers, body.as_bytes().to_vec())
        .await
        .expect("bucket request reaches RustFS");
    assert!(
        (200..300).contains(&response.status),
        "{method} {query:?} failed: HTTP {} {:?}",
        response.status,
        response.error_code()
    );
}

/// Removes every object, then the bucket itself.
async fn remove_bucket(settings: &S3Settings) {
    let raw = raw_store(settings);
    if let Ok(listing) = raw.list_with_delimiter(None).await {
        for object in listing.objects {
            let _ = raw.delete(&object.location).await;
        }
    }
    let _ = bucket_request(settings, "DELETE", None, &[], Vec::new()).await;
}

/// Runs `body` with a bucket prepared by `prepare`, then removes the bucket
/// whether or not `prepare` or `body` panicked.
async fn with_bucket<P, PF, B, BF>(prepare: P, body: B)
where
    P: FnOnce(S3Settings) -> PF,
    PF: Future<Output = ()> + Send + 'static,
    B: FnOnce(S3Settings) -> BF,
    BF: Future<Output = ()> + Send + 'static,
{
    let settings = fresh_settings();
    let prepared = prepare(settings.clone());
    let run = body(settings.clone());
    let outcome = tokio::spawn(async move {
        prepared.await;
        run.await;
    })
    .await;
    remove_bucket(&settings).await;
    if let Err(error) = outcome {
        std::panic::resume_unwind(error.into_panic());
    }
}

async fn plain_bucket(settings: S3Settings) {
    create_bucket(&settings).await.expect("create test bucket");
}

async fn connect(settings: S3Settings) -> S3BlobStore {
    S3BlobStore::connect(settings)
        .await
        .expect("bucket passes the AD-12 check")
}

/// Asserts `connect` refuses with `reason` and never echoes the secret (the
/// access key id may legitimately be part of the bucket name in tests).
async fn refused(settings: S3Settings, reason: &str) {
    let secret = settings.secret_access_key.clone();
    match S3BlobStore::connect(settings).await {
        Ok(_) => panic!("connect must refuse the bucket ({reason})"),
        Err(error) => {
            assert!(
                error.contains(reason),
                "refusal must name '{reason}': {error}"
            );
            assert!(
                !error.contains(&secret),
                "refusal must not echo the secret: {error}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_satisfies_blob_store_contract() {
    with_bucket(plain_bucket, |settings| async move {
        blob_store_conformance_suite(&connect(settings.clone()).await, 1).await;
        // A second store over the same bucket sees the same bytes.
        blob_store_conformance_suite(&connect(settings).await, 2).await;
    })
    .await;
}

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_satisfies_blob_eraser_contract() {
    with_bucket(plain_bucket, |settings| async move {
        blob_eraser_conformance_suite(&connect(settings.clone()).await, 1).await;
        blob_eraser_conformance_suite(&connect(settings).await, 2).await;
    })
    .await;
}

/// AD-8.6: after two keys are deleted, neither is listed in the bucket's
/// object versions, and turning versioning on afterwards makes the store stop
/// confirming that deleted keys keep no bytes.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_erases_keys_without_versions_and_notices_versioning() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        let keys = [
            BlobKey(Uuid::from_u128(0x86)),
            BlobKey(Uuid::from_u128(0x87)),
        ];
        for key in keys {
            store
                .put(key, b"%PDF-1.4\n%%EOF\n".to_vec())
                .await
                .expect("put");
        }
        // Positive control: the listing names a stored key, so its absence
        // after the delete is a statement about the delete.
        let before = bucket_request(&settings, "GET", Some("versions"), &[], Vec::new())
            .await
            .expect("version listing reaches RustFS");
        for key in keys {
            assert!(
                before.body.contains(&key.to_string()),
                "the version listing must name a stored key: {}",
                before.body
            );
        }
        for key in keys {
            store.delete(&key).await.expect("delete");
        }
        store
            .confirm_unretained()
            .await
            .expect("an unversioned, unlocked bucket confirms");
        // `?versions` is the listing that would show a key kept as an object version.
        let listing = bucket_request(&settings, "GET", Some("versions"), &[], Vec::new())
            .await
            .expect("version listing reaches RustFS");
        assert!(
            (200..300).contains(&listing.status),
            "GET ?versions failed: HTTP {} {:?}",
            listing.status,
            listing.error_code()
        );
        for key in keys {
            assert!(
                !listing.body.contains(&key.to_string()),
                "a deleted key must not remain as an object version"
            );
        }
        expect_ok(
            &settings,
            "PUT",
            Some("versioning"),
            &[],
            &VERSIONING.replace("STATUS", "Enabled"),
        )
        .await;
        assert!(
            store.confirm_unretained().await.is_err(),
            "a bucket versioned after connect must no longer confirm"
        );
    })
    .await;
}

/// AD-12: the attachment lifecycle suite over S3 yields the same transcript
/// as over the memory blob store.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_satisfies_attachment_lifecycle() {
    with_bucket(plain_bucket, |settings| async move {
        let s3 = attachment_lifecycle::run(
            &MemoryPersistenceHarness::default(),
            &connect(settings).await,
        )
        .await;
        let memory = attachment_lifecycle::run(
            &MemoryPersistenceHarness::default(),
            &MemoryBlobStore::new(),
        )
        .await;
        assert_eq!(s3, memory);
    })
    .await;
}

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_detects_overwritten_objects() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        let key = BlobKey(Uuid::from_u128(77));
        let original = b"%PDF-1.4\n%%EOF\n".to_vec();
        let reference = store.put(key, original.clone()).await.expect("put");
        raw_store(&settings)
            .put(
                &Path::from(key.to_string()),
                PutPayload::from(b"%PDF-1.4\ntampered\n".to_vec()),
            )
            .await
            .expect("raw overwrite");
        match store.get(&reference).await {
            Err(BlobStoreError::Integrity(_)) => {}
            other => panic!("tampered bytes must be Integrity, got {other:?}"),
        }
        // Putting the original bytes again is refused: the key holds others.
        match store.put(key, original).await {
            Err(BlobStoreError::Integrity(_)) => {}
            other => panic!("different stored bytes must be Integrity, got {other:?}"),
        }
    })
    .await;
}

const VERSIONING: &str = r#"<VersioningConfiguration xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Status>STATUS</Status></VersioningConfiguration>"#;

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_refuses_a_versioned_bucket() {
    with_bucket(
        |settings| async move {
            plain_bucket(settings.clone()).await;
            expect_ok(
                &settings,
                "PUT",
                Some("versioning"),
                &[],
                &VERSIONING.replace("STATUS", "Enabled"),
            )
            .await;
        },
        |settings| refused(settings, "versioning is Enabled"),
    )
    .await;
}

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_refuses_a_suspended_versioning_bucket() {
    with_bucket(
        |settings| async move {
            plain_bucket(settings.clone()).await;
            expect_ok(
                &settings,
                "PUT",
                Some("versioning"),
                &[],
                &VERSIONING.replace("STATUS", "Enabled"),
            )
            .await;
            expect_ok(
                &settings,
                "PUT",
                Some("versioning"),
                &[],
                &VERSIONING.replace("STATUS", "Suspended"),
            )
            .await;
        },
        |settings| refused(settings, "versioning is Suspended"),
    )
    .await;
}

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_refuses_an_object_lock_bucket() {
    with_bucket(
        |settings| async move {
            expect_ok(
                &settings,
                "PUT",
                None,
                &[("x-amz-bucket-object-lock-enabled", "true")],
                "",
            )
            .await;
        },
        // Object lock implies versioning, which the check reports first;
        // either reason refuses the bucket.
        |settings| async move {
            let reason = match S3BlobStore::connect(settings).await {
                Ok(_) => panic!("connect must refuse an object lock bucket"),
                Err(error) => error,
            };
            assert!(
                reason.contains("object lock is enabled")
                    || reason.contains("versioning is Enabled"),
                "refusal must name object lock or versioning: {reason}"
            );
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_refuses_wrong_credentials() {
    with_bucket(plain_bucket, |settings| async move {
        let wrong = S3Settings {
            secret_access_key: format!("wrong-{}", Uuid::new_v4().simple()),
            ..settings
        };
        refused(wrong, "cannot read bucket versioning").await;
    })
    .await;
}

#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_blob_store_refuses_a_missing_bucket_and_names_the_create_command() {
    refused(fresh_settings(), "ideapot-cli blob-bucket create").await;
}
