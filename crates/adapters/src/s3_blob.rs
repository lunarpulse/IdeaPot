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
//!   remove the bytes. A configuration that cannot be read refuses startup as
//!   well. This is a bucket-level check: it says nothing about one key.
//! - [`inspect_key`] is the per-key proof of the erasure pass: it lists every
//!   page of the object versions and delete markers under the key and
//!   succeeds only when none exists. A version under retention or a legal hold
//!   cannot be removed, so it stays in the listing and is caught; a listing
//!   that cannot be read to the end proves nothing and is `Storage`. A page is
//!   read as a whole XML document (names by local element name), so a cut-off
//!   or altered answer is never taken for an empty listing.
//! - The bucket is never created here; [`create_bucket`] is the explicit
//!   development and e2e command.
//! - Credentials come from the environment and never appear in errors.

use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use ideapot_application::ports::blob_store::{decode_store_id, encode_store_id};
use ideapot_application::{
    BlobEraserPort, BlobKey, BlobRef, BlobStoreError, BlobStoreIdentityPort, BlobStorePort, Uuid,
    STORE_ID_NAME,
};
use object_store::{
    aws::{AmazonS3, AmazonS3Builder, AwsAuthorizer, AwsCredential},
    client::{HttpClient, HttpConnector, HttpRequest, HttpRequestBody, ReqwestConnector},
    path::Path,
    BackoffConfig, ClientOptions, HeaderValue, ObjectStore, ObjectStoreExt, PutMode, PutPayload,
    RetryConfig,
};
use quick_xml::events::{BytesRef, Event};
use quick_xml::Reader;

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
    signed_request(settings, method, None, query, headers, body).await
}

/// [`bucket_request`] against one object of the bucket
/// (`{endpoint}/{bucket}/{key}[?query]`): versions, retention and legal holds
/// have no `object_store` API either.
pub async fn object_request(
    settings: &S3Settings,
    method: &str,
    key: &str,
    query: Option<&str>,
    headers: &[(&'static str, &str)],
    body: Vec<u8>,
) -> Result<BucketResponse, String> {
    signed_request(settings, method, Some(key), query, headers, body).await
}

/// Percent-encodes everything outside the RFC 3986 unreserved set (and `/`
/// when `keep_slash`), for object paths and for marker values echoed from a
/// listing.
fn percent_encode(text: &str, keep_slash: bool) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~')
            || (keep_slash && byte == b'/')
        {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

async fn signed_request(
    settings: &S3Settings,
    method: &str,
    key: Option<&str>,
    query: Option<&str>,
    headers: &[(&'static str, &str)],
    body: Vec<u8>,
) -> Result<BucketResponse, String> {
    let client: HttpClient = ReqwestConnector::default()
        .connect(&settings.client_options())
        .map_err(|error| format!("S3 HTTP client: {}", settings.redact(error)))?;
    let mut url = settings.bucket_url();
    if let Some(key) = key {
        url.push('/');
        url.push_str(&percent_encode(key, true));
    }
    if let Some(query) = query {
        url.push('?');
        url.push_str(query);
    }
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

/// The position a version listing continues from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Markers {
    key: String,
    version_id: String,
}

/// What one page of a version listing says about a key.
#[derive(Debug, PartialEq, Eq)]
struct VersionPage {
    /// A `<Version>` or `<DeleteMarker>` whose `<Key>` is exactly the key.
    names_key: bool,
    truncated: bool,
    next: Option<Markers>,
}

/// XML whitespace (the only characters allowed around the root element).
fn is_xml_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\r' | '\n')
}

/// The child of the listing (or of an entry) whose text is being collected.
#[derive(Debug, Clone, Copy)]
enum Slot {
    Key,
    IsTruncated,
    NextKeyMarker,
    NextVersionIdMarker,
}

/// State of the walk over one `?versions` document. `depth` counts the open
/// elements, the root included: the root is depth 1, its children (entries and
/// page fields) depth 2, an entry's fields depth 3.
#[derive(Default)]
struct PageWalk {
    depth: usize,
    root_seen: bool,
    root_closed: bool,
    in_entry: bool,
    entry_key: Option<String>,
    names_key: bool,
    capture: Option<(Slot, String)>,
    truncated: Option<String>,
    next_key: Option<String>,
    next_version_id: Option<String>,
}

impl PageWalk {
    /// An element opens. Names are local names: a prefix or a default
    /// namespace does not change what the element is.
    fn start(&mut self, name: &[u8]) -> Result<(), &'static str> {
        if self.root_closed {
            return Err("content follows the end of the listing");
        }
        if self.capture.is_some() {
            return Err("a listing value holds markup");
        }
        self.depth += 1;
        match self.depth {
            1 => {
                if name != b"ListVersionsResult" {
                    return Err("the response is not a version listing");
                }
                self.root_seen = true;
            }
            2 => {
                let slot = match name {
                    b"Version" | b"DeleteMarker" => {
                        self.in_entry = true;
                        None
                    }
                    b"IsTruncated" => Some(Slot::IsTruncated),
                    b"NextKeyMarker" => Some(Slot::NextKeyMarker),
                    b"NextVersionIdMarker" => Some(Slot::NextVersionIdMarker),
                    _ => None,
                };
                if let Some(slot) = slot {
                    self.capture = Some((slot, String::new()));
                }
            }
            3 if self.in_entry && name == b"Key" => {
                self.capture = Some((Slot::Key, String::new()));
            }
            _ => {}
        }
        Ok(())
    }

    /// The innermost open element closes.
    fn end(&mut self, key: &str) -> Result<(), &'static str> {
        // A capturing element has no children, so this end closes it.
        if let Some((slot, text)) = self.capture.take() {
            let target = match slot {
                Slot::Key => &mut self.entry_key,
                Slot::IsTruncated => &mut self.truncated,
                Slot::NextKeyMarker => &mut self.next_key,
                Slot::NextVersionIdMarker => &mut self.next_version_id,
            };
            if target.replace(text).is_some() {
                return Err("a listing element is repeated");
            }
        }
        if self.depth == 2 && self.in_entry {
            let entry = self
                .entry_key
                .take()
                .ok_or("a listing entry names no key")?;
            if entry == key {
                self.names_key = true;
            }
            self.in_entry = false;
        }
        self.depth = self
            .depth
            .checked_sub(1)
            .ok_or("the listing closes an element it did not open")?;
        self.root_closed = self.root_seen && self.depth == 0;
        Ok(())
    }

    /// Character data (`cdata` when it came from a CDATA section).
    fn text(&mut self, text: &str, cdata: bool) -> Result<(), &'static str> {
        match &mut self.capture {
            Some((_, collected)) => collected.push_str(text),
            None if self.depth == 0 && (cdata || !text.chars().all(is_xml_space)) => {
                return Err("content outside the listing");
            }
            None => {}
        }
        Ok(())
    }

    /// An entity or character reference. Only the five predefined entities
    /// are read, and only inside a collected value; a character reference
    /// there is refused rather than guessed at.
    fn reference(&mut self, reference: &BytesRef<'_>) -> Result<(), &'static str> {
        if self.depth == 0 {
            return Err("content outside the listing");
        }
        let Some((_, collected)) = &mut self.capture else {
            return Ok(());
        };
        let character = reference
            .resolve_char_ref()
            .map_err(|_| "a listing value has an unreadable reference")?;
        if character.is_some() {
            return Err("a listing value uses a character reference");
        }
        let name = reference
            .decode()
            .map_err(|_| "a listing value has an unreadable reference")?;
        let resolved = quick_xml::escape::resolve_predefined_entity(&name)
            .ok_or("a listing value uses an unknown entity")?;
        collected.push_str(resolved);
        Ok(())
    }

    /// The document ended: it is a page only when the root was read to its
    /// closing tag and says whether the listing is complete.
    fn finish(self) -> Result<VersionPage, &'static str> {
        if !self.root_seen {
            return Err("the response is not a version listing");
        }
        if !self.root_closed {
            return Err("the listing is cut off before its end");
        }
        let truncated = match self
            .truncated
            .as_deref()
            .map(|flag| flag.trim_matches(is_xml_space))
        {
            Some("true") => true,
            Some("false") => false,
            _ => return Err("the listing does not say whether it is complete"),
        };
        let next = if truncated {
            let key = self
                .next_key
                .filter(|marker| !marker.is_empty())
                .ok_or("a truncated listing names no next key marker")?;
            Some(Markers {
                key,
                version_id: self.next_version_id.unwrap_or_default(),
            })
        } else {
            None
        };
        Ok(VersionPage {
            names_key: self.names_key,
            truncated,
            next,
        })
    }
}

/// Reads one page of a `?versions` listing as an XML document. The page is
/// usable only when the root `ListVersionsResult` is read to its closing tag
/// with nothing but whitespace, comments and processing instructions after
/// it, says whether it is complete, and every `Version`/`DeleteMarker` child
/// of the root has a `Key`. Anything else (cut off, not XML, another root, a
/// document type declaration, an entry without a key, a character reference,
/// a truncated page without a next key marker) is an error: nothing may be
/// concluded from it.
fn parse_version_page(body: &str, key: &str) -> Result<VersionPage, &'static str> {
    let mut reader = Reader::from_str(body);
    reader.config_mut().check_end_names = true;
    let mut walk = PageWalk::default();
    loop {
        let event = reader
            .read_event()
            .map_err(|_| "the listing is not well-formed XML")?;
        match event {
            Event::Start(element) => {
                check_attributes(&element)?;
                walk.start(element.local_name().as_ref())?;
            }
            Event::Empty(element) => {
                check_attributes(&element)?;
                walk.start(element.local_name().as_ref())?;
                walk.end(key)?;
            }
            Event::End(_) => walk.end(key)?,
            Event::Text(text) => {
                let text = text
                    .xml10_content()
                    .map_err(|_| "the listing text is unreadable")?;
                walk.text(&text, false)?;
            }
            Event::CData(text) => {
                let text = text
                    .decode()
                    .map_err(|_| "the listing text is unreadable")?;
                walk.text(&text, true)?;
            }
            Event::GeneralRef(reference) => walk.reference(&reference)?,
            Event::DocType(_) => return Err("the listing has a document type declaration"),
            // The declaration is part of the prolog only.
            Event::Decl(_) if walk.root_seen || walk.depth > 0 => {
                return Err("the listing has a declaration after its start");
            }
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) => {}
            Event::Eof => break,
        }
    }
    walk.finish()
}

/// An element's attributes must be well-formed too: a page that is not valid
/// XML proves nothing, whatever its element names say.
fn check_attributes(element: &quick_xml::events::BytesStart<'_>) -> Result<(), &'static str> {
    for attribute in element.attributes() {
        attribute.map_err(|_| "a listing element has a malformed attribute")?;
    }
    Ok(())
}

/// Walks the version listing under `key` page by page. `fetch` returns the
/// body of the page at the given position (`None` = first page) or the reason
/// it could not be read. A page that names the key ends the walk with
/// `Integrity`; other keys of the prefix are ignored but do not end it. The
/// walk is `Ok` only after the last page, and a page that does not advance is
/// `Storage`, never success.
async fn walk_versions<F, Fut>(key: &str, mut fetch: F) -> Result<(), BlobStoreError>
where
    F: FnMut(Option<Markers>) -> Fut,
    Fut: Future<Output = Result<String, String>>,
{
    let mut position: Option<Markers> = None;
    let mut visited: HashSet<Markers> = HashSet::new();
    loop {
        let body = fetch(position.clone())
            .await
            .map_err(BlobStoreError::Storage)?;
        let page = parse_version_page(&body, key).map_err(|reason| {
            BlobStoreError::Storage(format!("version history of {key}: {reason}"))
        })?;
        if page.names_key {
            return Err(BlobStoreError::Integrity(format!(
                "an object version or delete marker still exists under key {key}"
            )));
        }
        // `next` is present exactly when the page is truncated.
        let Some(next) = page.next else {
            return Ok(());
        };
        if !visited.insert(next.clone()) {
            return Err(BlobStoreError::Storage(format!(
                "version history of {key}: the listing does not advance"
            )));
        }
        position = Some(next);
    }
}

async fn fetch_version_page(
    settings: &S3Settings,
    key: &str,
    max_keys: usize,
    position: Option<Markers>,
) -> Result<String, String> {
    let mut query = format!(
        "versions&prefix={}&max-keys={max_keys}",
        percent_encode(key, false)
    );
    if let Some(position) = position {
        query.push_str("&key-marker=");
        query.push_str(&percent_encode(&position.key, false));
        if !position.version_id.is_empty() {
            query.push_str("&version-id-marker=");
            query.push_str(&percent_encode(&position.version_id, false));
        }
    }
    let response = bucket_request(settings, "GET", Some(&query), &[], Vec::new()).await?;
    if !response.is_success() {
        return Err(format!(
            "reading the version history of {key} failed ({})",
            response.failure()
        ));
    }
    Ok(response.body)
}

/// Per-key proof that nothing is held under `key`: every page of the bucket's
/// object versions and delete markers under it is read, and the proof is `Ok`
/// only when none names the key. A version or marker under the key (one kept
/// by retention or a legal hold included) is `Integrity`; a history that
/// cannot be read to the end is `Storage`.
pub async fn inspect_key(settings: &S3Settings, key: &BlobKey) -> Result<(), BlobStoreError> {
    inspect_key_paged(settings, key, 1000).await
}

/// [`inspect_key`] with a chosen page size (at least 1), so a test can force
/// many pages.
pub async fn inspect_key_paged(
    settings: &S3Settings,
    key: &BlobKey,
    max_keys: usize,
) -> Result<(), BlobStoreError> {
    let name = key.to_string();
    let max_keys = max_keys.max(1);
    walk_versions(&name, |position| {
        fetch_version_page(settings, &name, max_keys, position)
    })
    .await
    .map_err(|error| match error {
        BlobStoreError::Storage(message) => BlobStoreError::Storage(settings.redact(message)),
        other => other,
    })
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

/// The identity marker at the bucket root. A key is a hyphenated UUID, so no
/// attachment names it.
fn marker_location() -> Path {
    Path::from(STORE_ID_NAME)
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

    /// Lists every page of the versions and delete markers under the key; see
    /// [`inspect_key`].
    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        inspect_key(&self.settings, key).await
    }
}

/// The marker is the object `.ideapot-store-id` at the bucket root.
#[async_trait]
impl BlobStoreIdentityPort for S3BlobStore {
    async fn read_identity(&self) -> Result<Option<Uuid>, BlobStoreError> {
        match self.store.get(&marker_location()).await {
            Ok(result) => match result.bytes().await {
                Ok(bytes) => decode_store_id(&bytes).map(Some),
                Err(object_store::Error::NotFound { .. }) => Ok(None),
                Err(error) => Err(self.storage(error)),
            },
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(error) => Err(self.storage(error)),
        }
    }

    /// A conditional create (`If-None-Match: *`): an existing marker is never
    /// replaced.
    async fn write_identity(&self, id: Uuid) -> Result<(), BlobStoreError> {
        let created = self
            .store
            .put_opts(
                &marker_location(),
                PutPayload::from(encode_store_id(id)),
                PutMode::Create.into(),
            )
            .await;
        match created {
            Ok(_) => Ok(()),
            Err(object_store::Error::AlreadyExists { .. }) => Err(BlobStoreError::Integrity(
                "the store identity marker exists already".into(),
            )),
            Err(error) => Err(self.storage(error)),
        }
    }

    /// Lists the bucket until the first entry that is not the marker.
    async fn holds_objects(&self) -> Result<bool, BlobStoreError> {
        let mut listing = self.store.list(None);
        while let Some(entry) = listing.next().await {
            let meta = entry.map_err(|error| self.storage(error))?;
            if meta.location.as_ref() != STORE_ID_NAME {
                return Ok(true);
            }
        }
        Ok(false)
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

    const NS: &str = "xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"";

    /// A `?versions` page: `entries` are `(Version | DeleteMarker, key)`,
    /// `next` is the `(key, version id)` markers of a truncated page.
    fn page(entries: &[(&str, &str)], next: Option<(&str, &str)>) -> String {
        let mut body = format!("<?xml version=\"1.0\"?><ListVersionsResult {NS}><Name>b</Name>");
        match next {
            Some((key, version_id)) => body.push_str(&format!(
                "<NextKeyMarker>{key}</NextKeyMarker><NextVersionIdMarker>{version_id}</NextVersionIdMarker><IsTruncated>true</IsTruncated>"
            )),
            None => body.push_str("<IsTruncated>false</IsTruncated>"),
        }
        for (tag, key) in entries {
            body.push_str(&format!(
                "<{tag}><Key>{key}</Key><VersionId>v-{key}</VersionId><IsLatest>true</IsLatest></{tag}>"
            ));
        }
        body.push_str("</ListVersionsResult>");
        body
    }

    /// Drives the walk with canned bodies in order; returns the result and the
    /// positions asked for.
    async fn walk(
        key: &str,
        pages: Vec<Result<String, String>>,
    ) -> (Result<(), BlobStoreError>, Vec<Option<Markers>>) {
        let asked = std::cell::RefCell::new(Vec::new());
        let mut pages = pages.into_iter();
        let result = walk_versions(key, |position| {
            asked.borrow_mut().push(position);
            let answer = pages
                .next()
                .unwrap_or_else(|| Err("walked past the last canned page".to_owned()));
            async move { answer }
        })
        .await;
        (result, asked.into_inner())
    }

    const KEY: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

    #[tokio::test]
    async fn a_key_listed_only_on_a_later_page_is_found_after_reading_every_page() {
        let sibling = format!("{KEY}/a");
        let first = page(
            &[("Version", sibling.as_str())],
            Some((sibling.as_str(), "v1")),
        );
        let second = page(&[("Version", KEY)], None);
        let (result, asked) = walk(KEY, vec![Ok(first), Ok(second)]).await;
        assert!(matches!(result, Err(BlobStoreError::Integrity(_))));
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0], None);
        assert_eq!(
            asked[1],
            Some(Markers {
                key: format!("{KEY}/a"),
                version_id: "v1".to_owned()
            })
        );
    }

    #[tokio::test]
    async fn a_delete_marker_under_the_key_is_retained() {
        let (result, _) = walk(KEY, vec![Ok(page(&[("DeleteMarker", KEY)], None))]).await;
        assert!(matches!(result, Err(BlobStoreError::Integrity(_))));
    }

    #[tokio::test]
    async fn other_keys_of_the_prefix_are_ignored_and_the_walk_ends_after_the_last_page() {
        let one = format!("{KEY}/a");
        let two = format!("{KEY}/b");
        let three = format!("{KEY}0");
        let pages = vec![
            Ok(page(
                &[("Version", one.as_str())],
                Some((one.as_str(), "v1")),
            )),
            Ok(page(
                &[("DeleteMarker", two.as_str())],
                Some((two.as_str(), "v2")),
            )),
            Ok(page(&[("Version", three.as_str())], None)),
        ];
        let (result, asked) = walk(KEY, pages).await;
        assert_eq!(result, Ok(()));
        assert_eq!(asked.len(), 3);
    }

    #[tokio::test]
    async fn an_empty_listing_proves_the_key_clear() {
        let (result, asked) = walk(KEY, vec![Ok(page(&[], None))]).await;
        assert_eq!(result, Ok(()));
        assert_eq!(asked.len(), 1);
    }

    #[tokio::test]
    async fn a_page_that_cannot_be_read_is_storage_never_success() {
        let (result, _) = walk(KEY, vec![Err("HTTP 503".to_owned())]).await;
        assert!(matches!(result, Err(BlobStoreError::Storage(_))));
        // A later page failing after clean earlier pages is still unproven.
        let sibling = format!("{KEY}/a");
        let first = page(&[], Some((sibling.as_str(), "v1")));
        let (result, _) = walk(KEY, vec![Ok(first), Err("HTTP 500".to_owned())]).await;
        assert!(matches!(result, Err(BlobStoreError::Storage(_))));
    }

    #[tokio::test]
    async fn a_body_that_is_not_a_version_listing_is_storage() {
        for body in [
            "",
            "<html>ok</html>",
            "<ListBucketResult><IsTruncated>false</IsTruncated></ListBucketResult>",
            "<Error><Code>AccessDenied</Code></Error>",
        ] {
            let (result, _) = walk(KEY, vec![Ok(body.to_owned())]).await;
            assert!(
                matches!(result, Err(BlobStoreError::Storage(_))),
                "{body:?} must not prove anything"
            );
        }
    }

    #[tokio::test]
    async fn a_listing_that_does_not_say_it_is_complete_or_is_cut_off_is_storage() {
        let no_flag = format!("<ListVersionsResult {NS}><Name>b</Name></ListVersionsResult>");
        let cut_off =
            format!("<ListVersionsResult {NS}><IsTruncated>false</IsTruncated><Version><Key>{KEY}");
        let no_key = format!(
            "<ListVersionsResult {NS}><IsTruncated>false</IsTruncated><Version></Version></ListVersionsResult>"
        );
        for body in [no_flag, cut_off, no_key] {
            let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
            assert!(
                matches!(result, Err(BlobStoreError::Storage(_))),
                "{body:?} must not prove anything"
            );
        }
    }

    #[tokio::test]
    async fn a_truncated_page_without_a_next_marker_is_storage() {
        let body = format!(
            "<ListVersionsResult {NS}><IsTruncated>true</IsTruncated></ListVersionsResult>"
        );
        let (result, asked) = walk(KEY, vec![Ok(body)]).await;
        assert!(matches!(result, Err(BlobStoreError::Storage(_))));
        assert_eq!(asked.len(), 1);
    }

    #[tokio::test]
    async fn markers_that_do_not_advance_end_the_walk_as_storage() {
        let sibling = format!("{KEY}/a");
        let stuck = || Ok(page(&[], Some((sibling.as_str(), "v1"))));
        let (result, asked) = walk(KEY, vec![stuck(), stuck(), stuck()]).await;
        assert!(matches!(result, Err(BlobStoreError::Storage(_))));
        assert_eq!(
            asked.len(),
            2,
            "the repeated position is refused, not asked again"
        );
    }

    #[test]
    fn markers_are_unescaped_and_percent_encoded_for_the_next_request() {
        let body = page(&[], Some(("a&amp;b/c", "v 1")));
        let parsed = parse_version_page(&body, KEY);
        assert_eq!(
            parsed.map(|parsed| parsed.next),
            Ok(Some(Markers {
                key: "a&b/c".to_owned(),
                version_id: "v 1".to_owned()
            }))
        );
        assert_eq!(percent_encode("a&b/c d", false), "a%26b%2Fc%20d");
        assert_eq!(percent_encode("a/b-c_d.e~", true), "a/b-c_d.e~");
    }

    #[test]
    fn an_entry_in_an_unexpected_form_or_a_character_reference_proves_nothing() {
        for body in [
            format!("<ListVersionsResult {NS}><IsTruncated>false</IsTruncated><DeleteMarker/></ListVersionsResult>"),
            format!("<ListVersionsResult {NS}><IsTruncated>false</IsTruncated><Version><Key>&#48;f8fad5b</Key></Version></ListVersionsResult>"),
        ] {
            assert!(parse_version_page(&body, KEY).is_err(), "{body}");
        }
    }

    // ── 8.31: a listing is proof only when the whole document was read ───────

    /// A complete one-page listing whose entries are the raw XML `entries`.
    fn listing_of(entries: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?><ListVersionsResult {NS}><Name>b</Name><IsTruncated>false</IsTruncated>{entries}</ListVersionsResult>"
        )
    }

    fn proof_is_storage(result: &Result<(), BlobStoreError>) -> bool {
        matches!(result, Err(BlobStoreError::Storage(_)))
    }

    fn proof_is_integrity(result: &Result<(), BlobStoreError>) -> bool {
        matches!(result, Err(BlobStoreError::Integrity(_)))
    }

    /// Entries that name `KEY`, each in a form that is valid XML but not the
    /// bare `<Version><Key>` the old substring scan understood.
    fn entries_naming_the_key() -> Vec<String> {
        vec![
            format!("<Version\n><Key>{KEY}</Key></Version>"),
            format!("<Version ><Key>{KEY}</Key></Version>"),
            format!("<Version\t\r\n  ><Key>{KEY}</Key></Version\n>"),
            format!("<Version xmlns=\"x\"><Key>{KEY}</Key></Version>"),
            format!("<Version a=\"1\" b='2'><Key>{KEY}</Key></Version>"),
            format!("<Version><Key >{KEY}</Key ></Version>"),
            format!("<Version><VersionId>v</VersionId><Key\n>{KEY}</Key></Version>"),
            format!("<DeleteMarker\n><Key>{KEY}</Key></DeleteMarker>"),
            format!("<DeleteMarker x=\"y\"><Key>{KEY}</Key></DeleteMarker>"),
            format!(
                "<s3:Version xmlns:s3=\"http://s3.amazonaws.com/doc/2006-03-01/\"><s3:Key>{KEY}</s3:Key></s3:Version>"
            ),
            format!(
                "<s3:DeleteMarker xmlns:s3=\"http://s3.amazonaws.com/doc/2006-03-01/\"><s3:Key>{KEY}</s3:Key></s3:DeleteMarker>"
            ),
        ]
    }

    #[tokio::test]
    async fn blob_proof_a_last_page_without_the_closing_root_is_storage() {
        let sibling = format!("{KEY}/a");
        let cut_off = format!(
            "<?xml version=\"1.0\"?><ListVersionsResult {NS}><Name>b</Name><IsTruncated>false</IsTruncated>"
        );
        let entries_then_cut =
            page(&[("Version", sibling.as_str())], None).replace("</ListVersionsResult>", "");
        assert!(!entries_then_cut.contains("</ListVersionsResult>"));
        for body in [cut_off.clone(), entries_then_cut] {
            let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
            assert!(proof_is_storage(&result), "{body}: {result:?}");
        }
        // The same cut-off on the last page after a clean first page.
        let first = page(&[], Some((sibling.as_str(), "v1")));
        let (result, asked) = walk(KEY, vec![Ok(first), Ok(cut_off)]).await;
        assert!(proof_is_storage(&result), "{result:?}");
        assert_eq!(asked.len(), 2);
    }

    #[tokio::test]
    async fn blob_proof_content_after_a_closed_root_is_storage() {
        for tail in [
            "garbage",
            "<Unclosed>",
            "<Version><Key>x</Key></Version>",
            "</ListVersionsResult>",
        ] {
            let body = format!("{}{tail}", page(&[], None));
            let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
            assert!(proof_is_storage(&result), "{body}: {result:?}");
        }
    }

    #[tokio::test]
    async fn blob_proof_a_doctype_is_storage() {
        let body = format!(
            "<?xml version=\"1.0\"?><!DOCTYPE ListVersionsResult [<!ENTITY k \"{KEY}\">]><ListVersionsResult {NS}><IsTruncated>false</IsTruncated></ListVersionsResult>"
        );
        let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
        assert!(proof_is_storage(&result), "{body}: {result:?}");
    }

    #[tokio::test]
    async fn blob_proof_an_entry_naming_the_key_is_found_in_any_xml_form() {
        for entry in entries_naming_the_key() {
            let body = listing_of(&entry);
            let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
            assert!(proof_is_integrity(&result), "{body}: {result:?}");
        }
    }

    #[tokio::test]
    async fn blob_proof_an_entry_in_any_xml_form_is_found_on_a_later_page() {
        let sibling = format!("{KEY}/a");
        for entry in entries_naming_the_key() {
            let first = page(
                &[("Version", sibling.as_str())],
                Some((sibling.as_str(), "v1")),
            );
            let second = listing_of(&entry);
            let (result, asked) = walk(KEY, vec![Ok(first), Ok(second.clone())]).await;
            assert!(proof_is_integrity(&result), "{second}: {result:?}");
            assert_eq!(asked.len(), 2, "{second}");
        }
    }

    #[tokio::test]
    async fn blob_proof_a_prefixed_document_is_read_by_local_element_names() {
        let ns = "http://s3.amazonaws.com/doc/2006-03-01/";
        let sibling = format!("{KEY}/a");
        let first = format!(
            "<s3:ListVersionsResult xmlns:s3=\"{ns}\"><s3:Name>b</s3:Name><s3:NextKeyMarker>{sibling}</s3:NextKeyMarker><s3:NextVersionIdMarker>v1</s3:NextVersionIdMarker><s3:IsTruncated>true</s3:IsTruncated><s3:Version><s3:Key>{sibling}</s3:Key></s3:Version></s3:ListVersionsResult>"
        );
        let second = format!(
            "<s3:ListVersionsResult xmlns:s3=\"{ns}\"><s3:IsTruncated>false</s3:IsTruncated><s3:DeleteMarker><s3:Key>{KEY}</s3:Key></s3:DeleteMarker></s3:ListVersionsResult>"
        );
        let (result, asked) = walk(KEY, vec![Ok(first), Ok(second)]).await;
        assert!(proof_is_integrity(&result), "{result:?}");
        assert_eq!(
            asked.get(1),
            Some(&Some(Markers {
                key: sibling,
                version_id: "v1".to_owned()
            }))
        );
    }

    #[tokio::test]
    async fn blob_proof_an_entry_without_a_key_is_storage_in_any_xml_form() {
        for entry in [
            "<Version\n></Version>".to_owned(),
            "<Version ><VersionId>v</VersionId></Version>".to_owned(),
            "<s3:Version xmlns:s3=\"x\"><s3:VersionId>v</s3:VersionId></s3:Version>".to_owned(),
            "<DeleteMarker\n><IsLatest>true</IsLatest></DeleteMarker>".to_owned(),
        ] {
            let body = listing_of(&entry);
            let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
            assert!(proof_is_storage(&result), "{body}: {result:?}");
        }
    }

    #[tokio::test]
    async fn blob_proof_complete_pages_of_other_keys_prove_absence() {
        let longer = format!("{KEY}0");
        let child = format!("{KEY}/a");
        let first = format!(
            "<?xml version=\"1.0\"?><ListVersionsResult {NS}><NextKeyMarker>{longer}</NextKeyMarker><NextVersionIdMarker>v1</NextVersionIdMarker><IsTruncated>true</IsTruncated><Version\n><Key>{longer}</Key></Version\n></ListVersionsResult>"
        );
        let second = listing_of(&format!(
            "<s3:DeleteMarker xmlns:s3=\"x\"><s3:Key>{child}</s3:Key></s3:DeleteMarker><Version a=\"1\"><Key>{child}</Key></Version>"
        ));
        let (result, asked) = walk(KEY, vec![Ok(first), Ok(second)]).await;
        assert_eq!(result, Ok(()));
        assert_eq!(asked.len(), 2);
    }

    #[tokio::test]
    async fn blob_proof_repeated_cdata_nested_and_misplaced_values_are_read_exactly() {
        // A repeated Key or IsTruncated is a page nothing may be concluded from.
        for body in [
            listing_of(&format!(
                "<Version><Key>{KEY}0</Key><Key>{KEY}</Key></Version>"
            )),
            listing_of(&format!(
                "<Version><Key>{KEY}</Key><Key>{KEY}0</Key></Version>"
            )),
            format!(
                "<ListVersionsResult {NS}><IsTruncated>false</IsTruncated><IsTruncated>false</IsTruncated></ListVersionsResult>"
            ),
            // Markup inside a collected value, text before the root, a
            // malformed attribute and a declaration after the root.
            listing_of(&format!("<Version><Key>{KEY}<b/></Key></Version>")),
            format!("text{}", listing_of("")),
            listing_of(&format!("<Version a=b><Key>{KEY}</Key></Version>")),
            listing_of(&format!("<Version a=\"1\" a=\"2\"><Key>{KEY}</Key></Version>")),
            format!("{}<?xml version=\"1.0\"?>", listing_of("")),
        ] {
            let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
            assert!(proof_is_storage(&result), "{body}: {result:?}");
        }
        // A CDATA key and the predefined entities are the key's own text.
        let (result, _) = walk(
            KEY,
            vec![Ok(listing_of(&format!(
                "<Version><Key><![CDATA[{KEY}]]></Key></Version>"
            )))],
        )
        .await;
        assert!(proof_is_integrity(&result), "{result:?}");
        let (result, _) = walk(
            "a&b<c",
            vec![Ok(listing_of("<Version><Key>a&amp;b&lt;c</Key></Version>"))],
        )
        .await;
        assert!(proof_is_integrity(&result), "{result:?}");
        let (result, _) = walk(
            "a&b<c",
            vec![Ok(listing_of(
                "<Version><Key>a&amp;b&lt;cd</Key></Version>",
            ))],
        )
        .await;
        assert_eq!(result, Ok(()));
        // An unknown entity and a reference in a next marker are Storage.
        for body in [
            listing_of("<Version><Key>&nope;</Key></Version>"),
            format!(
                "<ListVersionsResult {NS}><NextKeyMarker>a&#98;</NextKeyMarker><IsTruncated>true</IsTruncated></ListVersionsResult>"
            ),
        ] {
            let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
            assert!(proof_is_storage(&result), "{body}: {result:?}");
        }
        // A Key that is not the entry's own child does not name the entry,
        // and comments, processing instructions and whitespace around the
        // root are fine.
        let body = format!(
            "<?xml version=\"1.0\"?>\n<!-- c --><ListVersionsResult {NS}><IsTruncated>false</IsTruncated><Version><Owner><Key>{KEY}</Key></Owner><Key>{KEY}0</Key></Version></ListVersionsResult>\n<!-- end --><?pi x?>\n"
        );
        let (result, _) = walk(KEY, vec![Ok(body.clone())]).await;
        assert_eq!(result, Ok(()), "{body}");
    }

    #[test]
    fn a_key_matches_only_exactly() {
        // A longer key, a shorter key and a key that merely contains it.
        let others = [format!("{KEY}0"), format!("x{KEY}"), KEY[..8].to_owned()];
        for other in &others {
            let body = page(&[("Version", other.as_str())], None);
            assert_eq!(
                parse_version_page(&body, KEY).map(|parsed| parsed.names_key),
                Ok(false),
                "{other}"
            );
        }
        let body = page(&[("Version", KEY)], None);
        assert_eq!(
            parse_version_page(&body, KEY).map(|parsed| parsed.names_key),
            Ok(true)
        );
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
