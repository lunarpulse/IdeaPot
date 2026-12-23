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

use std::{
    future::Future,
    sync::{Arc, Mutex},
};

use ideapot_adapters::s3_blob::{
    bucket_request, create_bucket, inspect_key, inspect_key_paged, object_request, BucketResponse,
    S3BlobStore, S3Settings,
};
use ideapot_application::{
    erase_blobs,
    ports::blob_store::encode_store_id,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryPersistenceHarness,
        conformance::{
            attachment_lifecycle,
            blob_store::{blob_eraser_conformance_suite, blob_store_conformance_suite},
        },
    },
    BlobEraserPort, BlobKey, BlobRef, BlobState, BlobStoreError, BlobStoreIdentityPort,
    BlobStorePort, BlobUnconfirmed, Uuid, STORE_ID_NAME,
};
use object_store::{aws::AmazonS3Builder, path::Path, ObjectStore, ObjectStoreExt, PutPayload};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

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

const LEGAL_HOLD_OFF: &str = r#"<LegalHold xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Status>OFF</Status></LegalHold>"#;

/// The text of the first `<tag>…</tag>` of `text`.
fn element<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&format!("</{tag}>"))? + start;
    Some(&text[start..end])
}

/// `(key, version id)` of every `<tag>` entry (`Version` or `DeleteMarker`) of
/// a `?versions` listing.
fn entries_of(body: &str, tag: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for rest in body.split(format!("<{tag}>").as_str()).skip(1) {
        let Some(end) = rest.find(&format!("</{tag}>")) else {
            continue;
        };
        let entry = &rest[..end];
        if let (Some(entry_key), Some(version)) =
            (element(entry, "Key"), element(entry, "VersionId"))
        {
            found.push((entry_key.to_owned(), version.to_owned()));
        }
    }
    found
}

/// A signed object-level request that must succeed; reports the exact status
/// and S3 error code otherwise.
async fn expect_object(
    settings: &S3Settings,
    method: &str,
    key: &str,
    query: Option<&str>,
    headers: &[(&'static str, &str)],
    body: &str,
) -> BucketResponse {
    let response = object_request(
        settings,
        method,
        key,
        query,
        headers,
        body.as_bytes().to_vec(),
    )
    .await
    .expect("object request reaches RustFS");
    assert!(
        (200..300).contains(&response.status),
        "{method} {key} {query:?} failed: HTTP {} {:?}",
        response.status,
        response.error_code()
    );
    response
}

/// Releases the legal hold of, and removes with the governance bypass, every
/// object version and delete marker of the bucket (or of `only_key`). Returns
/// what could not be removed, with the exact status.
async fn purge_versions(settings: &S3Settings, only_key: Option<&str>) -> Vec<String> {
    let mut failures = Vec::new();
    for _ in 0..20 {
        failures.clear();
        let listing = match bucket_request(settings, "GET", Some("versions"), &[], Vec::new()).await
        {
            Ok(listing) if (200..300).contains(&listing.status) => listing,
            Ok(listing) => {
                failures.push(format!("GET ?versions: HTTP {}", listing.status));
                return failures;
            }
            Err(error) => {
                failures.push(error);
                return failures;
            }
        };
        let entries: Vec<(String, String)> = [
            entries_of(&listing.body, "Version"),
            entries_of(&listing.body, "DeleteMarker"),
        ]
        .concat()
        .into_iter()
        .filter(|(entry_key, _)| only_key.is_none() || only_key == Some(entry_key.as_str()))
        .collect();
        if entries.is_empty() {
            return Vec::new();
        }
        for (entry_key, version) in entries {
            let version_query = format!("versionId={version}");
            let _ = object_request(
                settings,
                "PUT",
                &entry_key,
                Some(&format!("legal-hold&{version_query}")),
                &[],
                LEGAL_HOLD_OFF.as_bytes().to_vec(),
            )
            .await;
            match object_request(
                settings,
                "DELETE",
                &entry_key,
                Some(&version_query),
                &[("x-amz-bypass-governance-retention", "true")],
                Vec::new(),
            )
            .await
            {
                Ok(response) if (200..300).contains(&response.status) => {}
                Ok(response) => failures.push(format!(
                    "DELETE {entry_key} {version}: HTTP {} {:?}",
                    response.status,
                    response.error_code()
                )),
                Err(error) => failures.push(error),
            }
        }
    }
    failures
}

/// Removes every object version, delete marker and hold, then every object,
/// then the bucket itself: a versioned or locked test bucket is removed too.
async fn remove_bucket(settings: &S3Settings) {
    let _ = purge_versions(settings, None).await;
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

const PDF_BYTES: &[u8] = b"%PDF-1.4\n%%EOF\n";

/// The key proof must say the key still holds something.
async fn assert_retained(settings: &S3Settings, key: &BlobKey) {
    match inspect_key(settings, key).await {
        Err(BlobStoreError::Integrity(_)) => {}
        outcome => panic!("key {key} must be retained (Integrity), got {outcome:?}"),
    }
}

/// The key proof must say nothing is held under the key.
async fn assert_clear(settings: &S3Settings, key: &BlobKey) {
    let outcome = inspect_key(settings, key).await;
    assert_eq!(outcome, Ok(()), "key {key} must hold nothing");
}

/// 8.16 positive control: a stored key is refused by the per-key proof, a
/// deleted one in a plain bucket is not, and an unrelated stored key is not
/// touched by either.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_key_proof_refuses_a_stored_key_and_confirms_a_deleted_one() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        let subject = BlobKey(Uuid::from_u128(0x1601));
        let neighbour = BlobKey(Uuid::from_u128(0x1602));
        store
            .put(subject, PDF_BYTES.to_vec())
            .await
            .expect("put the subject");
        let neighbour_ref = store
            .put(neighbour, PDF_BYTES.to_vec())
            .await
            .expect("put the neighbour");

        match store.confirm_key_unretained(&subject).await {
            Err(BlobStoreError::Integrity(_)) => {}
            outcome => panic!("a stored key must be Integrity, got {outcome:?}"),
        }

        store.delete(&subject).await.expect("delete the subject");
        store
            .confirm_key_unretained(&subject)
            .await
            .expect("a deleted key of a plain bucket holds nothing");
        // A key that was never stored holds nothing either.
        store
            .confirm_key_unretained(&BlobKey(Uuid::from_u128(0x1603)))
            .await
            .expect("an empty key holds nothing");

        // The neighbour is untouched: still stored, still refused by the proof.
        store.get(&neighbour_ref).await.expect("neighbour survives");
        match store.confirm_key_unretained(&neighbour).await {
            Err(BlobStoreError::Integrity(_)) => {}
            outcome => panic!("a stored neighbour must be Integrity, got {outcome:?}"),
        }
    })
    .await;
}

/// 8.16: versioning enabled after connect (the bucket check at connect time
/// no longer holds): a deleted key leaves versions and a delete marker, and
/// an untouched empty key is still clear.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_key_proof_sees_the_versions_a_bucket_versioned_after_connect_keeps() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        let deleted = BlobKey(Uuid::from_u128(0x1611));
        let empty = BlobKey(Uuid::from_u128(0x1612));
        store
            .put(deleted, PDF_BYTES.to_vec())
            .await
            .expect("put before versioning");
        expect_ok(
            &settings,
            "PUT",
            Some("versioning"),
            &[],
            &VERSIONING.replace("STATUS", "Enabled"),
        )
        .await;
        store
            .delete(&deleted)
            .await
            .expect("delete after versioning");

        match store.confirm_key_unretained(&deleted).await {
            Err(BlobStoreError::Integrity(_)) => {}
            outcome => panic!("a key kept as versions must be Integrity, got {outcome:?}"),
        }
        store
            .confirm_key_unretained(&empty)
            .await
            .expect("an untouched key stays clear");
        assert!(
            store.confirm_unretained().await.is_err(),
            "the bucket check agrees that the bucket now keeps versions"
        );
    })
    .await;
}

async fn lock_bucket(settings: S3Settings) {
    expect_ok(
        &settings,
        "PUT",
        None,
        &[("x-amz-bucket-object-lock-enabled", "true")],
        "",
    )
    .await;
}

/// 8.16: an object under a legal hold or under retention stays in the version
/// listing after a delete, cannot be removed, and is refused by the proof; it
/// is clear only after the hold is released and the versions are removed.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_key_proof_sees_a_legal_hold_and_a_retention_until_they_are_released() {
    with_bucket(lock_bucket, |settings| async move {
        let held = BlobKey(Uuid::from_u128(0x1631));
        let retained = BlobKey(Uuid::from_u128(0x1632));
        let names = [held.to_string(), retained.to_string()];
        expect_object(
            &settings,
            "PUT",
            &names[0],
            None,
            &[("x-amz-object-lock-legal-hold", "ON")],
            "%PDF-1.4\n%%EOF\n",
        )
        .await;
        expect_object(
            &settings,
            "PUT",
            &names[1],
            None,
            &[
                ("x-amz-object-lock-mode", "GOVERNANCE"),
                (
                    "x-amz-object-lock-retain-until-date",
                    "2099-01-01T00:00:00Z",
                ),
            ],
            "%PDF-1.4\n%%EOF\n",
        )
        .await;
        // Positive control: both stored keys are refused.
        assert_retained(&settings, &held).await;
        assert_retained(&settings, &retained).await;

        // The key's own delete only adds a delete marker.
        for name in &names {
            expect_object(&settings, "DELETE", name, None, &[], "").await;
        }
        assert_retained(&settings, &held).await;
        assert_retained(&settings, &retained).await;

        // The held and retained versions themselves cannot be removed.
        let listing = bucket_request(&settings, "GET", Some("versions"), &[], Vec::new())
            .await
            .expect("version listing reaches RustFS");
        assert!(
            (200..300).contains(&listing.status),
            "GET ?versions failed: HTTP {} {:?}",
            listing.status,
            listing.error_code()
        );
        let versions = entries_of(&listing.body, "Version");
        for name in &names {
            let version = versions
                .iter()
                .find(|(version_key, _)| version_key == name)
                .map(|(_, version)| version.clone())
                .unwrap_or_else(|| panic!("the listing must keep a version of {name}"));
            let attempt = object_request(
                &settings,
                "DELETE",
                name,
                Some(&format!("versionId={version}")),
                &[],
                Vec::new(),
            )
            .await
            .expect("version delete reaches RustFS");
            assert!(
                !(200..300).contains(&attempt.status),
                "RustFS removed a version of {name} that is held or retained: HTTP {}",
                attempt.status
            );
        }
        assert_retained(&settings, &held).await;
        assert_retained(&settings, &retained).await;

        // Release the hold, then remove the versions with the bypass header.
        let held_version = versions
            .iter()
            .find(|(version_key, _)| version_key == &names[0])
            .map(|(_, version)| version.clone())
            .expect("the held version is listed");
        expect_object(
            &settings,
            "PUT",
            &names[0],
            Some(&format!("legal-hold&versionId={held_version}")),
            &[],
            LEGAL_HOLD_OFF,
        )
        .await;
        for name in &names {
            let failures = purge_versions(&settings, Some(name)).await;
            assert!(failures.is_empty(), "removing {name}: {failures:?}");
        }
        assert_clear(&settings, &held).await;
        assert_clear(&settings, &retained).await;
    })
    .await;
}

/// 8.16 every page: with a page size of one, a key with three versions is
/// found, and a key whose prefix is shared by three other objects but which
/// has no entry of its own is walked to the last page and is clear.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_key_proof_reads_every_page_of_the_listing() {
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
        |settings| async move {
            let raw = raw_store(&settings);
            let versioned = BlobKey(Uuid::from_u128(0x1641));
            for round in 0..3 {
                raw.put(
                    &Path::from(versioned.to_string()),
                    PutPayload::from(format!("%PDF-1.4\nversion {round}\n").into_bytes()),
                )
                .await
                .expect("raw put of one more version");
            }
            assert!(
                matches!(
                    inspect_key_paged(&settings, &versioned, 1).await,
                    Err(BlobStoreError::Integrity(_))
                ),
                "a key with three versions is found with a page size of one"
            );

            let shared = BlobKey(Uuid::from_u128(0x1642));
            for suffix in ["a", "b", "c"] {
                raw.put(
                    &Path::from(format!("{shared}/{suffix}")),
                    PutPayload::from(PDF_BYTES.to_vec()),
                )
                .await
                .expect("raw put of a prefix sibling");
            }
            // Positive control: the listing under the shared prefix really is
            // paged with a page size of one.
            let first_page = bucket_request(
                &settings,
                "GET",
                Some(&format!("versions&prefix={shared}&max-keys=1")),
                &[],
                Vec::new(),
            )
            .await
            .expect("version listing reaches RustFS");
            assert!(
                first_page.body.contains("<IsTruncated>true</IsTruncated>"),
                "three siblings must not fit one page of size one: {}",
                first_page.body
            );
            assert_eq!(
                inspect_key_paged(&settings, &shared, 1).await,
                Ok(()),
                "siblings of the prefix are ignored once every page is read"
            );
            assert_eq!(inspect_key(&settings, &shared).await, Ok(()));
        },
    )
    .await;
}

/// 8.16 closed on failure: a listing that cannot be read is `Storage`, never
/// success, and its message never carries the secret.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_key_proof_is_unproven_when_the_listing_cannot_be_read() {
    with_bucket(plain_bucket, |settings| async move {
        let key = BlobKey(Uuid::from_u128(0x1651));
        let secret = format!("wrong-{}", Uuid::new_v4().simple());
        let wrong = S3Settings {
            secret_access_key: secret.clone(),
            ..settings
        };
        match inspect_key(&wrong, &key).await {
            Err(BlobStoreError::Storage(message)) => {
                assert!(
                    !message.contains(&secret),
                    "the message must not echo the secret: {message}"
                );
            }
            outcome => panic!("a refused listing must be Storage, got {outcome:?}"),
        }
    })
    .await;

    let missing = fresh_settings();
    let secret = missing.secret_access_key.clone();
    match inspect_key(&missing, &BlobKey(Uuid::from_u128(0x1652))).await {
        Err(BlobStoreError::Storage(message)) => {
            assert!(
                !message.contains(&secret),
                "the message must not echo the secret: {message}"
            );
        }
        outcome => panic!("a missing bucket must be Storage, got {outcome:?}"),
    }
}

// ── 8.31: the per-key proof against canned `?versions` answers ───────────────
//
// An in-process responder stands in for the store: it reads one request head
// per connection and answers HTTP 200 with the next canned body, then closes
// the connection. No RustFS is involved.

struct Responder {
    settings: S3Settings,
    heads: Arc<Mutex<Vec<String>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Responder {
    /// The request heads read so far, in order.
    fn heads(&self) -> Vec<String> {
        let heads = self.heads.lock().expect("request heads");
        heads.clone()
    }
}

impl Drop for Responder {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn respond_with(bodies: Vec<String>) -> Responder {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind the responder");
    let port = listener.local_addr().expect("responder address").port();
    let heads = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&heads);
    let task = tokio::spawn(async move {
        for body in bodies {
            let (mut stream, _) = listener.accept().await.expect("accept a request");
            let mut head = Vec::new();
            let mut chunk = [0_u8; 2048];
            while !head.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = stream
                    .read(&mut chunk)
                    .await
                    .expect("read the request head");
                if read == 0 {
                    break;
                }
                head.extend_from_slice(&chunk[..read]);
            }
            seen.lock()
                .expect("request heads")
                .push(String::from_utf8_lossy(&head).into_owned());
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(answer.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    Responder {
        settings: S3Settings {
            endpoint: format!("http://127.0.0.1:{port}"),
            bucket: "blob-proof".to_owned(),
            region: "us-east-1".to_owned(),
            access_key_id: "AKIDEXAMPLE".to_owned(),
            secret_access_key: "secret-example".to_owned(),
            allow_http: true,
        },
        heads,
        task,
    }
}

const LISTING_NS: &str = "http://s3.amazonaws.com/doc/2006-03-01/";

/// A `?versions` answer: `entries` is raw XML, `next` the markers of a
/// truncated page, `closed` whether the root element is closed.
fn listing_body(entries: &str, next: Option<(&str, &str)>, closed: bool) -> String {
    let mut body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ListVersionsResult xmlns=\"{LISTING_NS}\"><Name>blob-proof</Name>"
    );
    match next {
        Some((marker_key, version_id)) => body.push_str(&format!(
            "<NextKeyMarker>{marker_key}</NextKeyMarker><NextVersionIdMarker>{version_id}</NextVersionIdMarker><IsTruncated>true</IsTruncated>"
        )),
        None => body.push_str("<IsTruncated>false</IsTruncated>"),
    }
    body.push_str(entries);
    if closed {
        body.push_str("</ListVersionsResult>");
    }
    body
}

fn version_entry(entry_key: &str) -> String {
    format!(
        "<Version><Key>{entry_key}</Key><VersionId>null</VersionId><IsLatest>true</IsLatest></Version>"
    )
}

#[tokio::test]
async fn blob_proof_a_listing_cut_off_before_the_closing_root_is_storage_over_http() {
    let key = BlobKey(Uuid::from_u128(0x3101));
    let name = key.to_string();
    for body in [
        listing_body("", None, false),
        listing_body(&version_entry(&format!("{name}0")), None, false),
    ] {
        let responder = respond_with(vec![body.clone()]).await;
        let result = inspect_key(&responder.settings, &key).await;
        assert!(
            matches!(result, Err(BlobStoreError::Storage(_))),
            "{body}: {result:?}"
        );
        assert_eq!(responder.heads().len(), 1);
    }
}

#[tokio::test]
async fn blob_proof_a_cut_off_last_page_after_a_clean_first_page_is_storage_over_http() {
    let key = BlobKey(Uuid::from_u128(0x3102));
    let sibling = format!("{key}/a");
    let responder = respond_with(vec![
        listing_body(
            &version_entry(&sibling),
            Some((sibling.as_str(), "null")),
            true,
        ),
        listing_body("", None, false),
    ])
    .await;
    let result = inspect_key_paged(&responder.settings, &key, 1).await;
    assert!(
        matches!(result, Err(BlobStoreError::Storage(_))),
        "{result:?}"
    );
    assert_eq!(responder.heads().len(), 2);
}

#[tokio::test]
async fn blob_proof_a_version_opened_across_a_line_break_on_a_later_page_is_integrity_over_http() {
    let key = BlobKey(Uuid::from_u128(0x3103));
    let name = key.to_string();
    let sibling = format!("{name}/a");
    let responder = respond_with(vec![
        listing_body(
            &version_entry(&sibling),
            Some((sibling.as_str(), "null")),
            true,
        ),
        listing_body(
            &format!("<Version\n><Key>{name}</Key><VersionId>null</VersionId></Version>"),
            None,
            true,
        ),
    ])
    .await;
    let result = inspect_key_paged(&responder.settings, &key, 1).await;
    assert!(
        matches!(result, Err(BlobStoreError::Integrity(_))),
        "{result:?}"
    );
    let heads = responder.heads();
    assert_eq!(heads.len(), 2);
    assert!(heads[1].contains("key-marker="), "{}", heads[1]);
}

#[tokio::test]
async fn blob_proof_a_prefixed_attributed_entry_naming_the_key_is_integrity_over_http() {
    let key = BlobKey(Uuid::from_u128(0x3104));
    let name = key.to_string();
    let entry = format!(
        "<s3:DeleteMarker xmlns:s3=\"{LISTING_NS}\" flag=\"1\"><s3:Key>{name}</s3:Key></s3:DeleteMarker>"
    );
    let responder = respond_with(vec![listing_body(&entry, None, true)]).await;
    let result = inspect_key(&responder.settings, &key).await;
    assert!(
        matches!(result, Err(BlobStoreError::Integrity(_))),
        "{result:?}"
    );
}

#[tokio::test]
async fn blob_proof_complete_pages_of_other_keys_prove_absence_over_http() {
    let key = BlobKey(Uuid::from_u128(0x3105));
    let name = key.to_string();
    let longer = format!("{name}0");
    let child = format!("{name}/a");
    let responder = respond_with(vec![
        listing_body(
            &version_entry(&longer),
            Some((longer.as_str(), "null")),
            true,
        ),
        listing_body(&version_entry(&child), None, true),
    ])
    .await;
    let result = inspect_key_paged(&responder.settings, &key, 1).await;
    assert_eq!(result, Ok(()));
    assert_eq!(responder.heads().len(), 2);
}

/// A removal list the way a deletion request derives it, for one file
/// original stored as `blob`.
mod deletion_world {
    use std::sync::Arc;

    use ideapot_application::testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        recovery_memory::MemoryRecoveryRecord,
    };
    use ideapot_application::*;
    use ideapot_wire::workbench::*;

    const OWNER: u128 = 1;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn owner() -> Principal {
        Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id(OWNER).to_string(),
            },
        }
    }

    fn reference(content: u128) -> ContentRef {
        ContentRef {
            content_id: id(content),
            version: 1,
        }
    }

    pub async fn targets_for(blob: BlobRef) -> RemovalTargets {
        build(blob, None).await
    }

    /// The same list with one upload reserved for the material before the
    /// request (`expires_at_micros`), judged at `now_micros`.
    pub async fn targets_with_upload(
        blob: BlobRef,
        upload: BlobKey,
        expires_at_micros: i64,
        now_micros: i64,
    ) -> RemovalTargets {
        build(blob, Some((upload, expires_at_micros, now_micros))).await
    }

    async fn build(blob: BlobRef, upload: Option<(BlobKey, i64, i64)>) -> RemovalTargets {
        let store = Arc::new(MemoryCommitPort::default());
        let recorder = Arc::new(MemoryRecoveryRecord::default());
        recorder
            .init(id(0x5001))
            .await
            .expect("init the recovery record");
        let ids = FakeId::new(1, 1);
        let clock = FakeClock::new(1_000);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &owner(),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .expect("open a topic")
        .topic_id;
        let material = id(0xA001);
        let event = DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            title: reference(0xA101),
            body: reference(0xA102),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: MaterialAudience::TopicMembers,
            registered_by: id(OWNER),
            attachment: Some(MaterialAttachment {
                channel: InputChannel::Pdf,
                blob,
                media_type: PDF_MEDIA_TYPE.into(),
                extraction: ExtractionState::Extracted,
                extraction_issue: None,
            }),
            offline: None,
            connector: None,
        });
        store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: material,
                    version: 0,
                }],
                events: vec![RecordedDomainEvent {
                    header: ideapot_kernel::hashchain::EventHeader {
                        schema_version: 1,
                        event_id: id(0xE000_0000),
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: owner().actor,
                        recorded_at: 1,
                        stream_id: material,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: vec![
                    ContentWrite {
                        reference: reference(0xA101),
                        body: "Title".into(),
                    },
                    ContentWrite {
                        reference: reference(0xA102),
                        body: "Text".into(),
                    },
                ],
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Fixture".into(),
                        scope_marker: material.to_string(),
                        key: id(0xF000_0000),
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .expect("commit the registration");
        if let Some((key, expires_at_micros, _)) = upload {
            store
                .reserve_attachment(&AttachmentReservation {
                    key,
                    principal_id: id(OWNER),
                    topic_id: topic,
                    state: ReservationState::Reserved,
                    reserved_at_micros: 1,
                    expires_at_micros,
                    target_material_id: Some(material),
                })
                .await
                .expect("reserve the upload");
        }
        let recording = RecordingCommitPort::new(store.clone(), recorder.clone());
        handle_workbench(
            WorkbenchCommandPorts {
                commit: &recording,
                reads: store.clone(),
                access: store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &ids,
                clock: &clock,
            },
            &owner(),
            WorkbenchCommandWire {
                command_id: id(0x7001),
                topic_id: topic,
                action: WorkbenchActionWire::RequestMaterialDeletion {
                    material_id: material,
                },
            },
        )
        .await
        .expect("the registrant's request is accepted");
        let cause = store
            .events()
            .into_iter()
            .find(|recorded| {
                recorded.header.stream_id == material
                    && matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))
            })
            .expect("the request event is recorded")
            .header
            .event_id;
        let snapshot = store
            .workbench_snapshot(topic)
            .await
            .expect("read the snapshot")
            .expect("the topic exists");
        let targets = RemovalTargets::trace(&snapshot, store.as_ref(), cause)
            .await
            .expect("trace the request")
            .expect("the request lists its targets");
        match upload {
            Some((_, _, now_micros)) => targets
                .with_reserved_uploads(store.as_ref(), store.as_ref(), now_micros)
                .await
                .expect("list the reserved uploads"),
            None => targets,
        }
    }
}

/// 8.17 end to end: an upload reserved for the requested material, whose bytes
/// a late write left in the store, is deleted and proven absent by key; it is
/// `Removed` only once its reservation expired, and a version left under its
/// key (a bucket versioned after connect) is `StillStored`.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn erase_blobs_over_s3_removes_an_uploaded_revision_only_after_its_reservation_expired() {
    const EXPIRES: i64 = 5_000_000;
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings).await;
        let committed = store
            .put(BlobKey(Uuid::from_u128(0x1671)), PDF_BYTES.to_vec())
            .await
            .expect("put the committed original");
        let upload = BlobKey(Uuid::from_u128(0x1672));
        let unrelated = store
            .put(BlobKey(Uuid::from_u128(0x1673)), PDF_BYTES.to_vec())
            .await
            .expect("put an unrelated object");
        store
            .put(upload, PDF_BYTES.to_vec())
            .await
            .expect("put the upload");

        // Before the expiry: deleted and proven absent, not yet removed.
        let early =
            deletion_world::targets_with_upload(committed, upload, EXPIRES, EXPIRES - 1).await;
        assert_eq!(early.uploads().len(), 1);
        let report = erase_blobs(&store, &early).await;
        assert_eq!(
            report
                .uploads
                .iter()
                .map(|erased| (erased.key, erased.state))
                .collect::<Vec<_>>(),
            vec![(
                upload,
                BlobState::Unconfirmed(BlobUnconfirmed::RetentionUnverified)
            )]
        );
        assert!(!report.blobs_removed());
        assert!(matches!(
            store
                .get(&ideapot_application::BlobRef::of(upload, &[]))
                .await,
            Err(BlobStoreError::Missing(_))
        ));
        store
            .get(&unrelated)
            .await
            .expect("an unrelated object is not touched");

        // The late write lands, the reservation has expired: removed.
        store
            .put(upload, PDF_BYTES.to_vec())
            .await
            .expect("the late write");
        let ended = deletion_world::targets_with_upload(committed, upload, EXPIRES, EXPIRES).await;
        let report = erase_blobs(&store, &ended).await;
        assert!(report.blobs_removed(), "{report:?}");
        assert!(matches!(
            store
                .get(&ideapot_application::BlobRef::of(upload, &[]))
                .await,
            Err(BlobStoreError::Missing(_))
        ));
        store
            .get(&unrelated)
            .await
            .expect("an unrelated object is not touched");
    })
    .await;

    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        let committed = store
            .put(BlobKey(Uuid::from_u128(0x1674)), PDF_BYTES.to_vec())
            .await
            .expect("put the committed original");
        let upload = BlobKey(Uuid::from_u128(0x1675));
        store
            .put(upload, PDF_BYTES.to_vec())
            .await
            .expect("put the upload");
        expect_ok(
            &settings,
            "PUT",
            Some("versioning"),
            &[],
            &VERSIONING.replace("STATUS", "Enabled"),
        )
        .await;
        let targets =
            deletion_world::targets_with_upload(committed, upload, EXPIRES, EXPIRES).await;
        let report = erase_blobs(&store, &targets).await;
        assert_eq!(
            report
                .uploads
                .iter()
                .map(|erased| (erased.key, erased.state))
                .collect::<Vec<_>>(),
            vec![(upload, BlobState::Unconfirmed(BlobUnconfirmed::StillStored))],
            "the key reads as missing but its version history still holds the upload"
        );
        assert!(!report.blobs_removed());
    })
    .await;
}

/// 8.16 end to end: `erase_blobs` over the live store reports `Removed` for a
/// plain bucket, and `Unconfirmed` (never `Removed`) for a bucket whose
/// versioning was enabled after connect.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn erase_blobs_over_s3_is_removed_in_a_plain_bucket_and_unconfirmed_in_a_versioned_one() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings).await;
        let blob = store
            .put(BlobKey(Uuid::from_u128(0x1661)), PDF_BYTES.to_vec())
            .await
            .expect("put");
        let targets = deletion_world::targets_for(blob).await;
        let report = erase_blobs(&store, &targets).await;
        assert_eq!(
            report
                .blobs
                .iter()
                .map(|erased| (erased.blob, erased.state))
                .collect::<Vec<_>>(),
            vec![(blob, BlobState::Removed)]
        );
        assert!(report.blobs_removed());
    })
    .await;

    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        let blob = store
            .put(BlobKey(Uuid::from_u128(0x1662)), PDF_BYTES.to_vec())
            .await
            .expect("put");
        expect_ok(
            &settings,
            "PUT",
            Some("versioning"),
            &[],
            &VERSIONING.replace("STATUS", "Enabled"),
        )
        .await;
        let targets = deletion_world::targets_for(blob).await;
        let report = erase_blobs(&store, &targets).await;
        assert_eq!(
            report
                .blobs
                .iter()
                .map(|erased| (erased.blob, erased.state))
                .collect::<Vec<_>>(),
            vec![(blob, BlobState::Unconfirmed(BlobUnconfirmed::StillStored))],
            "the key reads as missing but its version history still holds it"
        );
        assert!(!report.blobs_removed());
    })
    .await;
}

// ── 8.30: the identity marker at the bucket root ─────────────────────────────

fn is_integrity<T: std::fmt::Debug>(result: Result<T, BlobStoreError>) -> bool {
    matches!(result, Err(BlobStoreError::Integrity(_)))
}

/// Create-only write: a second write, of the same or another id, is refused
/// and the stored marker stays what the first one wrote.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_marker_is_written_create_only_and_read_back() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        assert_eq!(store.read_identity().await, Ok(None));

        let first = Uuid::from_u128(0x30);
        store.write_identity(first).await.expect("write the marker");
        assert_eq!(store.read_identity().await, Ok(Some(first)));
        let raw = raw_store(&settings)
            .get(&Path::from(STORE_ID_NAME))
            .await
            .expect("raw read of the marker")
            .bytes()
            .await
            .expect("marker bytes");
        assert_eq!(
            raw.as_ref(),
            encode_store_id(first).as_slice(),
            "the marker is the hyphenated UUID and a line feed"
        );

        for id in [Uuid::from_u128(0x31), first] {
            assert!(is_integrity(store.write_identity(id).await), "{id}");
            assert_eq!(store.read_identity().await, Ok(Some(first)));
        }
        // A second store over the same bucket reads the same marker.
        assert_eq!(
            connect(settings).await.read_identity().await,
            Ok(Some(first))
        );
    })
    .await;
}

/// A marker that is not exactly the hyphenated UUID and a line feed is
/// `Integrity`, and is never replaced.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_marker_that_is_not_exactly_a_uuid_and_a_line_feed_is_integrity() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings.clone()).await;
        // Hex letters, so the upper-case spelling differs from the written one.
        let id = Uuid::from_u128(0xabcd_ef32);
        let hyphenated = id.hyphenated().to_string();
        let invalid: Vec<(&str, Vec<u8>)> = vec![
            ("empty", Vec::new()),
            ("no line feed", hyphenated.clone().into_bytes()),
            ("carriage return", format!("{hyphenated}\r\n").into_bytes()),
            (
                "upper case",
                format!("{}\n", hyphenated.to_uppercase()).into_bytes(),
            ),
            ("not a uuid", b"not-a-uuid\n".to_vec()),
            ("not utf-8", vec![0xff, 0xfe, b'\n']),
        ];
        let raw = raw_store(&settings);
        for (name, bytes) in invalid {
            raw.put(&Path::from(STORE_ID_NAME), PutPayload::from(bytes.clone()))
                .await
                .expect("plant the marker");
            assert!(is_integrity(store.read_identity().await), "{name}");
            assert!(is_integrity(store.write_identity(id).await), "{name}");
            let kept = raw
                .get(&Path::from(STORE_ID_NAME))
                .await
                .expect("raw read of the marker")
                .bytes()
                .await
                .expect("marker bytes");
            assert_eq!(kept.as_ref(), bytes.as_slice(), "{name}: untouched");
        }
    })
    .await;
}

/// `holds_objects` ignores the marker and sees any other object.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_holds_objects_ignores_the_marker() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings).await;
        assert_eq!(store.holds_objects().await, Ok(false), "an empty bucket");
        store
            .write_identity(Uuid::from_u128(0x33))
            .await
            .expect("write the marker");
        assert_eq!(store.holds_objects().await, Ok(false), "the marker only");

        let key = BlobKey(Uuid::from_u128(0x34));
        store.put(key, PDF_BYTES.to_vec()).await.expect("put");
        assert_eq!(store.holds_objects().await, Ok(true), "a stored object");

        store.delete(&key).await.expect("delete it again");
        assert_eq!(
            store.holds_objects().await,
            Ok(false),
            "only the marker remains"
        );
    })
    .await;
}

/// No attachment key reads as the marker, and no put, get or delete of a key
/// changes it.
#[tokio::test]
#[ignore = "needs a RustFS endpoint (IDEAPOT_S3_TEST_ENDPOINT)"]
async fn s3_marker_is_not_reachable_through_an_attachment_key() {
    with_bucket(plain_bucket, |settings| async move {
        let store = connect(settings).await;
        let id = Uuid::from_u128(0x36);
        store.write_identity(id).await.expect("write the marker");
        let marker = encode_store_id(id);

        let keys = [
            Uuid::nil(),
            Uuid::from_u128(u128::MAX),
            id,
            Uuid::from_u128(0x37),
            Uuid::new_v4(),
        ]
        .map(BlobKey);
        for key in keys {
            assert_eq!(
                store.get(&BlobRef::of(key, &marker)).await,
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
        assert_eq!(store.read_identity().await, Ok(Some(id)));
    })
    .await;
}
