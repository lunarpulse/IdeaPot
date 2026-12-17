// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S3 [`BlobStorePort`] over `object_store` (AD-12), run against RustFS.
//!
//! - Writes are conditional creates (`If-None-Match: *`); an existing key is
//!   accepted only when it already holds the same bytes, otherwise `Integrity`.
//! - Reads verify the SHA-256 digest and size of the [`BlobRef`]; the S3 ETag is
//!   never used as a digest.
//! - [`S3BlobStore::connect`] refuses a bucket that keeps object versions or
//!   locks objects (versioning `Enabled`/`Suspended`, an object lock
//!   configuration or default retention), because a delete would then not
//!   remove the bytes. Legal holds and per-object retention need object lock,
//!   so the object lock check covers them. A configuration that cannot be read
//!   refuses startup as well.
//! - The bucket is never created here; [`create_bucket`] is the explicit
//!   development and e2e command.
//! - Credentials come from the environment and never appear in errors.

use std::time::Duration;

use async_trait::async_trait;
use ideapot_application::{BlobEraserPort, BlobKey, BlobRef, BlobStoreError, BlobStorePort};
use object_store::{
    aws::{AmazonS3, AmazonS3Builder, AwsAuthorizer, AwsCredential},
    client::{HttpClient, HttpConnector, HttpRequest, HttpRequestBody, ReqwestConnector},
    path::Path,
    BackoffConfig, ClientOptions, HeaderValue, ObjectStore, ObjectStoreExt, PutMode, PutPayload,
    RetryConfig,
};

pub const S3_ENDPOINT_ENV: &str = "IDEAPOT_S3_ENDPOINT";
pub const S3_BUCKET_ENV: &str = "IDEAPOT_S3_BUCKET";
pub const S3_REGION_ENV: &str = "IDEAPOT_S3_REGION";
pub const S3_ACCESS_KEY_ID_ENV: &str = "IDEAPOT_S3_ACCESS_KEY_ID";
pub const S3_SECRET_ACCESS_KEY_ENV: &str = "IDEAPOT_S3_SECRET_ACCESS_KEY";
pub const S3_ALLOW_HTTP_ENV: &str = "IDEAPOT_S3_ALLOW_HTTP";

const DEFAULT_REGION: &str = "us-east-1";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RETRIES: usize = 2;
const RETRY_TIMEOUT: Duration = Duration::from_secs(20);
const CREATE_COMMAND: &str = "ideapot-cli blob-bucket create";

/// Where and as whom the S3 blob store connects.
#[derive(Clone)]
pub struct S3Settings {
    /// Base URL of the S3 endpoint, e.g. `http://rustfs:9000`; path-style.
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    /// Permit a plain-HTTP endpoint (compose networks, local RustFS).
    pub allow_http: bool,
}

impl std::fmt::Debug for S3Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Settings")
            .field("endpoint", &self.endpoint)
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .field("access_key_id", &"[redacted]")
            .field("secret_access_key", &"[redacted]")
            .field("allow_http", &self.allow_http)
            .finish()
    }
}

fn required_env(name: &str) -> Result<String, String> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(format!("{name} must be set for the s3 blob backend")),
    }
}

impl S3Settings {
    /// Settings from `IDEAPOT_S3_*`: endpoint, bucket, access key id and
    /// secret are required; the region defaults to `us-east-1` and plain HTTP
    /// is refused unless `IDEAPOT_S3_ALLOW_HTTP=true`.
    pub fn from_env() -> Result<Self, String> {
        let allow_http = match std::env::var(S3_ALLOW_HTTP_ENV).as_deref() {
            Ok("true") => true,
            Ok("false") | Ok("") | Err(_) => false,
            Ok(_) => return Err(format!("{S3_ALLOW_HTTP_ENV} must be true or false")),
        };
        let region = std::env::var(S3_REGION_ENV)
            .ok()
            .filter(|region| !region.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_REGION.to_owned());
        Self {
            endpoint: required_env(S3_ENDPOINT_ENV)?,
            bucket: required_env(S3_BUCKET_ENV)?,
            region,
            access_key_id: required_env(S3_ACCESS_KEY_ID_ENV)?,
            secret_access_key: required_env(S3_SECRET_ACCESS_KEY_ENV)?,
            allow_http,
        }
        .validated()
    }

    /// Checks the shape of the settings without contacting the endpoint.
    pub fn validated(self) -> Result<Self, String> {
        if !self.endpoint.starts_with("http://") && !self.endpoint.starts_with("https://") {
            return Err(format!(
                "{S3_ENDPOINT_ENV} must be an http:// or https:// URL"
            ));
        }
        if self.endpoint.starts_with("http://") && !self.allow_http {
            return Err(format!(
                "{S3_ENDPOINT_ENV} is plain HTTP; set {S3_ALLOW_HTTP_ENV}=true to allow it"
            ));
        }
        let valid_bucket = (3..=63).contains(&self.bucket.len())
            && self
                .bucket
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.');
        if !valid_bucket {
            return Err(format!(
                "{S3_BUCKET_ENV} must be 3-63 lowercase letters, digits, '-' or '.'"
            ));
        }
        Ok(self)
    }

    fn bucket_url(&self) -> String {
        format!("{}/{}", self.endpoint.trim_end_matches('/'), self.bucket)
    }

    fn client_options(&self) -> ClientOptions {
        ClientOptions::new()
            .with_allow_http(self.allow_http)
            .with_connect_timeout(CONNECT_TIMEOUT)
            .with_timeout(REQUEST_TIMEOUT)
    }

    /// Replaces any credential text in a library or transport error so errors
    /// never echo them. Only foreign error text is redacted; messages composed
    /// here never contain credentials.
    fn redact(&self, error: impl std::fmt::Display) -> String {
        error
            .to_string()
            .replace(&self.secret_access_key, "[redacted]")
            .replace(&self.access_key_id, "[redacted]")
    }

    fn describe(&self) -> String {
        format!("S3 bucket '{}' at {}", self.bucket, self.endpoint)
    }
}

/// Status and body of a signed bucket-level request.
#[derive(Debug, Clone)]
pub struct BucketResponse {
    pub status: u16,
    pub body: String,
}

impl BucketResponse {
    fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The S3 error `<Code>` of a failed request, when the body carries one.
    pub fn error_code(&self) -> Option<&str> {
        xml_text(&self.body, "Code")
    }

    fn failure(&self) -> String {
        match self.error_code() {
            Some(code) => format!("HTTP {} {code}", self.status),
            None => format!("HTTP {}", self.status),
        }
    }
}

/// The trimmed text of the first `<tag>…</tag>` element; `None` when absent.
/// S3 configuration documents are small and unprefixed, so the handful of
/// elements the bucket check reads need no general XML parser.
fn xml_text<'a>(body: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)? + start;
    Some(body[start..end].trim())
}

fn has_element(body: &str, tag: &str) -> bool {
    body.contains(&format!("<{tag}>")) || body.contains(&format!("<{tag}/>"))
}

/// Sends one SigV4-signed request against the configured bucket
/// (`{endpoint}/{bucket}[?query]`). Bucket configuration has no
/// `object_store` API, so the check and the explicit bucket commands sign
/// their own requests with `object_store`'s authorizer and HTTP client.
/// Transport failures and 5xx responses are retried at most twice.
pub async fn bucket_request(
    settings: &S3Settings,
    method: &str,
    query: Option<&str>,
    headers: &[(&'static str, &str)],
    body: Vec<u8>,
) -> Result<BucketResponse, String> {
    let client: HttpClient = ReqwestConnector::default()
        .connect(&settings.client_options())
        .map_err(|error| format!("S3 HTTP client: {}", settings.redact(error)))?;
    let url = match query {
        Some(query) => format!("{}?{query}", settings.bucket_url()),
        None => settings.bucket_url(),
    };
    let credential = AwsCredential {
        key_id: settings.access_key_id.clone(),
        secret_key: settings.secret_access_key.clone(),
        token: None,
    };
    let authorizer = AwsAuthorizer::new(&credential, "s3", &settings.region);
    let body = bytes_body(body);
    let mut attempt = 0;
    loop {
        let mut request = HttpRequest::new(body.clone());
        *request.method_mut() = method
            .parse()
            .map_err(|_| format!("invalid HTTP method {method}"))?;
        *request.uri_mut() = url
            .parse()
            .map_err(|_| format!("invalid S3 bucket URL for {}", settings.describe()))?;
        for (name, value) in headers {
            let value = HeaderValue::from_str(value)
                .map_err(|_| format!("invalid value for header {name}"))?;
            request.headers_mut().insert(*name, value);
        }
        authorizer
            .try_authorize(&mut request, None)
            .map_err(|error| format!("signing S3 request: {}", settings.redact(error)))?;
        let outcome = match client.execute(request).await {
            Ok(response) => {
                let status = response.status().as_u16();
                match response.into_body().bytes().await {
                    Ok(bytes) => Ok(BucketResponse {
                        status,
                        body: String::from_utf8_lossy(&bytes).into_owned(),
                    }),
                    Err(error) => Err(error.to_string()),
                }
            }
            Err(error) => Err(error.to_string()),
        };
        let retryable = match &outcome {
            Ok(response) => response.status >= 500,
            Err(_) => true,
        };
        if !retryable || attempt >= MAX_RETRIES {
            return outcome.map_err(|error| {
                format!(
                    "{} unreachable: {}",
                    settings.describe(),
                    settings.redact(error)
                )
            });
        }
        attempt += 1;
        tokio::time::sleep(Duration::from_millis(200 * attempt as u64)).await;
    }
}

fn bytes_body(body: Vec<u8>) -> HttpRequestBody {
    if body.is_empty() {
        HttpRequestBody::empty()
    } else {
        HttpRequestBody::from(body)
    }
}

/// AD-12 startup check: reads bucket versioning and object lock with signed
/// requests and refuses a bucket that versions or locks objects, that does
/// not exist, or whose configuration cannot be read. The error names the
/// reason and never the credentials.
pub async fn inspect_bucket(settings: &S3Settings) -> Result<(), String> {
    let refuse = |reason: String| format!("refusing {}: {reason}", settings.describe());

    let versioning = bucket_request(settings, "GET", Some("versioning"), &[], Vec::new())
        .await
        .map_err(refuse)?;
    if versioning.error_code() == Some("NoSuchBucket") {
        return Err(refuse(format!(
            "the bucket does not exist; create it with `{CREATE_COMMAND}`"
        )));
    }
    if !versioning.is_success() {
        return Err(refuse(format!(
            "cannot read bucket versioning ({})",
            versioning.failure()
        )));
    }
    match xml_text(&versioning.body, "Status") {
        None | Some("") => {}
        Some(status @ ("Enabled" | "Suspended")) => {
            return Err(refuse(format!(
                "bucket versioning is {status}; deleted attachments would keep their bytes as object versions"
            )));
        }
        Some(_) => {
            return Err(refuse(
                "bucket versioning status is not recognised".to_owned(),
            ));
        }
    }

    let lock = bucket_request(settings, "GET", Some("object-lock"), &[], Vec::new())
        .await
        .map_err(refuse)?;
    if lock.status == 404 && lock.error_code() == Some("ObjectLockConfigurationNotFoundError") {
        return Ok(());
    }
    if !lock.is_success() {
        return Err(refuse(format!(
            "cannot read the object lock configuration ({})",
            lock.failure()
        )));
    }
    if xml_text(&lock.body, "ObjectLockEnabled") == Some("Enabled") {
        return Err(refuse(
            "object lock is enabled; locked attachments could not be deleted".to_owned(),
        ));
    }
    if has_element(&lock.body, "DefaultRetention") {
        return Err(refuse(
            "the bucket has a default retention; retained attachments could not be deleted"
                .to_owned(),
        ));
    }
    Ok(())
}

/// Development and e2e only: creates the configured bucket without
/// versioning or object lock; an existing bucket owned by the same
/// credentials succeeds. Servers and the daemon never call this.
pub async fn create_bucket(settings: &S3Settings) -> Result<(), String> {
    let response = bucket_request(settings, "PUT", None, &[], Vec::new()).await?;
    if response.is_success() || response.error_code() == Some("BucketAlreadyOwnedByYou") {
        Ok(())
    } else {
        Err(format!(
            "creating {} failed ({})",
            settings.describe(),
            response.failure()
        ))
    }
}

/// [`BlobStorePort`] over an S3 bucket that passed [`inspect_bucket`].
pub struct S3BlobStore {
    store: AmazonS3,
    settings: S3Settings,
}

/// Only non-secret settings; the inner client's `Debug` shows credentials.
impl std::fmt::Debug for S3BlobStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3BlobStore")
            .field("endpoint", &self.settings.endpoint)
            .field("bucket", &self.settings.bucket)
            .field("region", &self.settings.region)
            .finish_non_exhaustive()
    }
}

impl S3BlobStore {
    /// Checks the bucket (see [`inspect_bucket`]) and only then returns the
    /// store.
    pub async fn connect(settings: S3Settings) -> Result<Self, String> {
        inspect_bucket(&settings).await?;
        let store = AmazonS3Builder::new()
            .with_endpoint(&settings.endpoint)
            .with_bucket_name(&settings.bucket)
            .with_region(&settings.region)
            .with_access_key_id(&settings.access_key_id)
            .with_secret_access_key(&settings.secret_access_key)
            .with_allow_http(settings.allow_http)
            .with_client_options(settings.client_options())
            .with_retry(retry_config())
            .build()
            .map_err(|error| {
                format!(
                    "S3 client for {}: {}",
                    settings.describe(),
                    settings.redact(error)
                )
            })?;
        Ok(Self { store, settings })
    }

    /// Store from `IDEAPOT_S3_*` (see [`S3Settings::from_env`]).
    pub async fn from_env() -> Result<Self, String> {
        Self::connect(S3Settings::from_env()?).await
    }

    fn storage(&self, error: object_store::Error) -> BlobStoreError {
        BlobStoreError::Storage(self.settings.redact(error))
    }

    async fn read(&self, key: &BlobKey) -> Result<Option<Vec<u8>>, BlobStoreError> {
        match self.store.get(&location(key)).await {
            Ok(result) => match result.bytes().await {
                Ok(bytes) => Ok(Some(bytes.to_vec())),
                Err(object_store::Error::NotFound { .. }) => Ok(None),
                Err(error) => Err(self.storage(error)),
            },
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(error) => Err(self.storage(error)),
        }
    }
}

/// Request retries for blob operations: few and short, so a dead endpoint
/// surfaces quickly instead of after the 10-retry, 180 s default.
fn retry_config() -> RetryConfig {
    RetryConfig {
        backoff: BackoffConfig {
            init_backoff: Duration::from_millis(100),
            max_backoff: Duration::from_secs(2),
            base: 2.0,
        },
        max_retries: MAX_RETRIES,
        retry_timeout: RETRY_TIMEOUT,
    }
}

fn location(key: &BlobKey) -> Path {
    Path::from(key.to_string())
}

#[async_trait]
impl BlobStorePort for S3BlobStore {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        let reference = BlobRef::of(key, &bytes);
        let created = self
            .store
            .put_opts(
                &location(&key),
                PutPayload::from(bytes),
                PutMode::Create.into(),
            )
            .await;
        match created {
            Ok(_) => Ok(reference),
            Err(object_store::Error::AlreadyExists { .. }) => match self.read(&key).await? {
                Some(existing) if reference.matches(&existing) => Ok(reference),
                Some(_) => Err(BlobStoreError::Integrity(format!(
                    "key {key} already holds different bytes"
                ))),
                // A conflicting create or a delete raced this put; nothing is
                // stored to compare against, so the caller may retry.
                None => Err(BlobStoreError::Storage(format!(
                    "key {key} changed concurrently during put; retry"
                ))),
            },
            Err(error) => Err(self.storage(error)),
        }
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        let bytes = self
            .read(&reference.key)
            .await?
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
        match self.store.delete(&location(key)).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(error) => Err(self.storage(error)),
        }
    }
}

#[async_trait]
impl BlobEraserPort for S3BlobStore {
    /// Runs the connect-time bucket check again: a bucket that has since been
    /// versioned or locked keeps the bytes of a deleted key as object versions.
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        inspect_bucket(&self.settings)
            .await
            .map_err(BlobStoreError::Storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(endpoint: &str, bucket: &str, allow_http: bool) -> S3Settings {
        S3Settings {
            endpoint: endpoint.to_owned(),
            bucket: bucket.to_owned(),
            region: DEFAULT_REGION.to_owned(),
            access_key_id: "AKIDEXAMPLE".to_owned(),
            secret_access_key: "secret-example".to_owned(),
            allow_http,
        }
    }

    #[test]
    fn settings_require_explicit_plain_http_and_a_valid_bucket() {
        assert!(settings("http://rustfs:9000", "ideapot", true)
            .validated()
            .is_ok());
        assert!(settings("https://s3.example", "ideapot", false)
            .validated()
            .is_ok());
        assert!(settings("http://rustfs:9000", "ideapot", false)
            .validated()
            .is_err());
        assert!(settings("rustfs:9000", "ideapot", true)
            .validated()
            .is_err());
        assert!(settings("http://rustfs:9000", "Bad_Bucket", true)
            .validated()
            .is_err());
        assert!(settings("http://rustfs:9000", "ab", true)
            .validated()
            .is_err());
    }

    #[test]
    fn credentials_never_appear_in_debug_or_errors() {
        let settings = settings("http://rustfs:9000", "ideapot", true);
        let debug = format!("{settings:?}");
        assert!(!debug.contains("AKIDEXAMPLE") && !debug.contains("secret-example"));
        let redacted = settings.redact("key AKIDEXAMPLE signed with secret-example failed");
        assert_eq!(redacted, "key [redacted] signed with [redacted] failed");
    }

    #[test]
    fn xml_elements_are_read_without_a_parser() {
        let body = "<?xml version=\"1.0\"?><VersioningConfiguration xmlns=\"x\"><Status>Suspended</Status></VersioningConfiguration>";
        assert_eq!(xml_text(body, "Status"), Some("Suspended"));
        assert_eq!(xml_text("<VersioningConfiguration/>", "Status"), None);
        assert!(has_element(
            "<Rule><DefaultRetention><Mode>GOVERNANCE</Mode></DefaultRetention></Rule>",
            "DefaultRetention"
        ));
        assert!(!has_element(
            "<ObjectLockConfiguration/>",
            "DefaultRetention"
        ));
    }
}
