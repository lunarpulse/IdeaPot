// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S3 [`RecoveryRecordPort`]: the append-only recovery record kept outside the
//! database (ticket 13.18), on its own bucket and credentials.
//!
//! Layout: one object per segment, `<prefix>segments/<sequence as 20-digit
//! zero-padded decimal>.seg`, holding exactly [`Segment::encode`] bytes. No
//! other objects exist under the prefix; an unknown key under `segments/`
//! or a gap in the sequence is reported as [`RecoveryRecordError::Corrupt`].
//!
//! - Segments are written create-only (`If-None-Match: *`); a lost race is
//!   retried from the re-read head, never overwritten.
//! - A position is durable only after a read-back that decodes, digest-checks
//!   and byte-compares the object just written.
//! - Every store call is bounded by a timeout so a hung store fails the
//!   command instead of hanging it.
//! - Credentials come from the environment and never appear in errors.

use std::{future::Future, sync::Arc, time::Duration};

use async_trait::async_trait;
use ideapot_application::{
    ports::recovery_record::{RecoveryRecordError, RecoveryRecordPort},
    recovery::{RecordHead, RecoveryEffect, Segment},
    Uuid,
};
use object_store::{
    aws::AmazonS3Builder, path::Path, BackoffConfig, ClientOptions, GetOptions, ObjectStore,
    PutMode, PutPayload, RetryConfig,
};

use crate::offload::Offload;

pub const RECOVERY_S3_ENDPOINT_ENV: &str = "IDEAPOT_RECOVERY_S3_ENDPOINT";
pub const RECOVERY_S3_BUCKET_ENV: &str = "IDEAPOT_RECOVERY_S3_BUCKET";
pub const RECOVERY_S3_ACCESS_KEY_ID_ENV: &str = "IDEAPOT_RECOVERY_S3_ACCESS_KEY_ID";
pub const RECOVERY_S3_SECRET_ACCESS_KEY_ENV: &str = "IDEAPOT_RECOVERY_S3_SECRET_ACCESS_KEY";
pub const RECOVERY_S3_REGION_ENV: &str = "IDEAPOT_RECOVERY_S3_REGION";
pub const RECOVERY_S3_ALLOW_HTTP_ENV: &str = "IDEAPOT_RECOVERY_S3_ALLOW_HTTP";
pub const RECOVERY_S3_PREFIX_ENV: &str = "IDEAPOT_RECOVERY_S3_PREFIX";
pub const RECOVERY_S3_TIMEOUT_MS_ENV: &str = "IDEAPOT_RECOVERY_S3_TIMEOUT_MS";

const DEFAULT_REGION: &str = "us-east-1";
const DEFAULT_PREFIX: &str = "recovery/";
const DEFAULT_TIMEOUT_MS: u64 = 5000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_APPEND_ATTEMPTS: usize = 5;
const SEGMENT_SUFFIX: &str = ".seg";
const SEQUENCE_DIGITS: usize = 20;

/// Where and as whom the recovery record connects.
#[derive(Clone)]
pub struct RecoveryS3Config {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub allow_http: bool,
    /// Key prefix; normalised to end in `/` (or be empty).
    pub prefix: String,
    /// Bound on every single store call.
    pub timeout: Duration,
}

impl std::fmt::Debug for RecoveryS3Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecoveryS3Config")
            .field("endpoint", &self.endpoint)
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .field("access_key_id", &"[redacted]")
            .field("secret_access_key", &"[redacted]")
            .field("allow_http", &self.allow_http)
            .field("prefix", &self.prefix)
            .field("timeout", &self.timeout)
            .finish()
    }
}

fn required_value(lookup: &dyn Fn(&str) -> Option<String>, name: &str) -> Result<String, String> {
    match lookup(name) {
        Some(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(format!(
            "{name} must be set when {RECOVERY_S3_ENDPOINT_ENV} configures the recovery record"
        )),
    }
}

fn optional_value(lookup: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    lookup(name).filter(|value| !value.trim().is_empty())
}

/// Trims, lowercases scheme and host and strips trailing slashes, so two
/// spellings of one endpoint compare equal.
fn normalise_endpoint(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    match trimmed.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = match rest.find('/') {
                Some(index) => rest.split_at(index),
                None => (rest, ""),
            };
            format!(
                "{}://{}{}",
                scheme.to_ascii_lowercase(),
                authority.to_ascii_lowercase(),
                path.trim_end_matches('/')
            )
        }
        None => trimmed.to_ascii_lowercase(),
    }
}

impl RecoveryS3Config {
    /// `Ok(None)` when `IDEAPOT_RECOVERY_S3_ENDPOINT` is unset or the empty
    /// string (the recovery record is not configured). A set value of only
    /// whitespace is an error, not "unconfigured". When it is set, the bucket,
    /// access key id and secret are required and every value must be valid;
    /// the error names the variable and never a secret.
    pub fn from_env() -> Result<Option<Self>, String> {
        Self::from_lookup(&|name| std::env::var(name).ok())
    }

    /// [`Self::from_env`] over any variable source (tests pass a map).
    pub fn from_lookup(lookup: &dyn Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let endpoint = match lookup(RECOVERY_S3_ENDPOINT_ENV) {
            None => return Ok(None),
            Some(value) if value.is_empty() => return Ok(None),
            Some(value) if value.trim().is_empty() => {
                return Err(format!(
                    "{RECOVERY_S3_ENDPOINT_ENV} is set but blank; unset it to disable the recovery record or give it a URL"
                ));
            }
            Some(value) => value,
        };
        let allow_http = match optional_value(lookup, RECOVERY_S3_ALLOW_HTTP_ENV).as_deref() {
            None | Some("false") => false,
            Some("true") => true,
            Some(_) => {
                return Err(format!(
                    "{RECOVERY_S3_ALLOW_HTTP_ENV} must be true or false"
                ));
            }
        };
        let timeout_ms = match optional_value(lookup, RECOVERY_S3_TIMEOUT_MS_ENV) {
            None => DEFAULT_TIMEOUT_MS,
            Some(value) => value
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|ms| *ms > 0)
                .ok_or_else(|| {
                    format!(
                        "{RECOVERY_S3_TIMEOUT_MS_ENV} must be a positive number of milliseconds"
                    )
                })?,
        };
        let config = Self {
            endpoint,
            bucket: required_value(lookup, RECOVERY_S3_BUCKET_ENV)?,
            region: optional_value(lookup, RECOVERY_S3_REGION_ENV)
                .unwrap_or_else(|| DEFAULT_REGION.to_owned()),
            access_key_id: required_value(lookup, RECOVERY_S3_ACCESS_KEY_ID_ENV)?,
            secret_access_key: required_value(lookup, RECOVERY_S3_SECRET_ACCESS_KEY_ENV)?,
            allow_http,
            prefix: optional_value(lookup, RECOVERY_S3_PREFIX_ENV)
                .unwrap_or_else(|| DEFAULT_PREFIX.to_owned()),
            timeout: Duration::from_millis(timeout_ms),
        };
        // The record must not live in the attachment store: it has its own
        // bucket, credentials and retention (D3).
        if let (Some(endpoint), Some(bucket)) = (
            optional_value(lookup, crate::s3_blob::S3_ENDPOINT_ENV),
            optional_value(lookup, crate::s3_blob::S3_BUCKET_ENV),
        ) {
            if normalise_endpoint(&endpoint) == normalise_endpoint(&config.endpoint)
                && bucket.trim().eq_ignore_ascii_case(config.bucket.trim())
            {
                return Err(format!(
                    "the recovery record ({RECOVERY_S3_ENDPOINT_ENV}, {RECOVERY_S3_BUCKET_ENV}) must not use the attachment store ({}, {}): give it its own bucket",
                    crate::s3_blob::S3_ENDPOINT_ENV,
                    crate::s3_blob::S3_BUCKET_ENV
                ));
            }
        }
        config.validated().map(Some)
    }

    /// Checks the shape of the settings without contacting the endpoint.
    pub fn validated(mut self) -> Result<Self, String> {
        if !self.endpoint.starts_with("http://") && !self.endpoint.starts_with("https://") {
            return Err(format!(
                "{RECOVERY_S3_ENDPOINT_ENV} must be an http:// or https:// URL"
            ));
        }
        if self.endpoint.starts_with("http://") && !self.allow_http {
            return Err(format!(
                "{RECOVERY_S3_ENDPOINT_ENV} is plain HTTP; set {RECOVERY_S3_ALLOW_HTTP_ENV}=true to allow it"
            ));
        }
        let valid_bucket = (3..=63).contains(&self.bucket.len())
            && self
                .bucket
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.');
        if !valid_bucket {
            return Err(format!(
                "{RECOVERY_S3_BUCKET_ENV} must be 3-63 lowercase letters, digits, '-' or '.'"
            ));
        }
        if self.prefix.starts_with('/')
            || self.prefix.contains("//")
            || self
                .prefix
                .split('/')
                .any(|part| part == "." || part == "..")
        {
            return Err(format!(
                "{RECOVERY_S3_PREFIX_ENV} must be a relative key prefix without empty or dot segments"
            ));
        }
        if !self.prefix.is_empty() && !self.prefix.ends_with('/') {
            self.prefix.push('/');
        }
        Ok(self)
    }
}

/// [`RecoveryRecordPort`] over an object store (S3 in operation). A handle to
/// a client whose every call runs on the offload runtime's async workers, so
/// the store's pooled connections do not belong to the thread of the caller
/// that opened them and a busy caller thread does not delay a call. At most 64
/// calls are in flight process-wide; more callers wait for a slot, and a
/// dropped caller aborts its call.
pub struct S3RecoveryRecord {
    client: Arc<Client>,
}

/// The record's settings and object store; shared by every call in flight.
#[derive(Clone)]
struct Client {
    store: Arc<dyn ObjectStore>,
    prefix: String,
    timeout: Duration,
    /// Credential texts replaced in any foreign error text.
    secrets: Vec<String>,
}

/// Only non-secret settings; the inner client's `Debug` shows credentials.
impl std::fmt::Debug for S3RecoveryRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3RecoveryRecord")
            .field("prefix", &self.client.prefix)
            .field("timeout", &self.client.timeout)
            .finish_non_exhaustive()
    }
}

fn retry_config() -> RetryConfig {
    RetryConfig {
        backoff: BackoffConfig {
            init_backoff: Duration::from_millis(100),
            max_backoff: Duration::from_secs(1),
            base: 2.0,
        },
        max_retries: 2,
        retry_timeout: Duration::from_secs(10),
    }
}

impl S3RecoveryRecord {
    /// Builds the client for `config`; contacts nothing.
    pub fn connect(config: RecoveryS3Config) -> Result<Self, String> {
        let store = AmazonS3Builder::new()
            .with_endpoint(&config.endpoint)
            .with_bucket_name(&config.bucket)
            .with_region(&config.region)
            .with_access_key_id(&config.access_key_id)
            .with_secret_access_key(&config.secret_access_key)
            .with_allow_http(config.allow_http)
            .with_client_options(
                ClientOptions::new()
                    .with_allow_http(config.allow_http)
                    .with_connect_timeout(CONNECT_TIMEOUT)
                    .with_timeout(config.timeout),
            )
            .with_retry(retry_config())
            .build()
            .map_err(|error| {
                format!(
                    "recovery record S3 client for bucket '{}' at {}: {}",
                    config.bucket,
                    config.endpoint,
                    redact(&[&config.secret_access_key, &config.access_key_id], error)
                )
            })?;
        Ok(
            Self::with_store(Arc::new(store), &config.prefix, config.timeout)
                .with_secrets([config.secret_access_key, config.access_key_id]),
        )
    }

    /// Record over any object store; `prefix` is normalised to end in `/`.
    pub fn with_store(store: Arc<dyn ObjectStore>, prefix: &str, timeout: Duration) -> Self {
        let mut prefix = prefix.to_owned();
        if !prefix.is_empty() && !prefix.ends_with('/') {
            prefix.push('/');
        }
        Self {
            client: Arc::new(Client {
                store,
                prefix,
                timeout,
                secrets: Vec::new(),
            }),
        }
    }

    /// Texts replaced by `[redacted]` in every error message.
    pub fn with_secrets(mut self, secrets: impl IntoIterator<Item = String>) -> Self {
        Arc::make_mut(&mut self.client).secrets =
            secrets.into_iter().filter(|s| !s.is_empty()).collect();
        self
    }
}

/// Runs one record call on the offload runtime. A runtime that cannot run it
/// is `Unavailable`, like an unreachable store.
async fn offloaded<T, F>(call: F) -> Result<T, RecoveryRecordError>
where
    F: Future<Output = Result<T, RecoveryRecordError>> + Send + 'static,
    T: Send + 'static,
{
    Offload::shared()
        .map_err(|error| RecoveryRecordError::Unavailable(format!("recovery record {error}")))?
        .spawn_async(call)
        .await
        .map_err(|error| RecoveryRecordError::Unavailable(format!("recovery record {error}")))?
}

impl Client {
    fn segments_dir(&self) -> Path {
        Path::from(format!("{}segments", self.prefix))
    }

    fn segment_path(&self, sequence: u64) -> Path {
        Path::from(format!(
            "{}segments/{sequence:0width$}{SEGMENT_SUFFIX}",
            self.prefix,
            width = SEQUENCE_DIGITS
        ))
    }

    fn unavailable(&self, what: &str, error: impl std::fmt::Display) -> RecoveryRecordError {
        let secrets: Vec<&str> = self.secrets.iter().map(String::as_str).collect();
        RecoveryRecordError::Unavailable(format!(
            "recovery record {what}: {}",
            redact(&secrets, error)
        ))
    }

    /// One store call bounded by the configured timeout.
    async fn call<T>(
        &self,
        fut: impl Future<Output = object_store::Result<T>>,
    ) -> object_store::Result<T> {
        match tokio::time::timeout(self.timeout, fut).await {
            Ok(result) => result,
            Err(_) => Err(object_store::Error::Generic {
                store: "recovery record",
                source: format!("store call timed out after {} ms", self.timeout.as_millis())
                    .into(),
            }),
        }
    }

    async fn get_bytes(&self, path: &Path) -> object_store::Result<Vec<u8>> {
        self.call(async {
            let result = self.store.get_opts(path, GetOptions::default()).await?;
            Ok(result.bytes().await?.to_vec())
        })
        .await
    }

    async fn put_create(&self, path: &Path, bytes: Vec<u8>) -> object_store::Result<()> {
        self.call(async {
            self.store
                .put_opts(path, PutPayload::from(bytes), PutMode::Create.into())
                .await
                .map(|_| ())
        })
        .await
    }

    /// Sequences stored under `segments/`, sorted, gaps allowed. Corrupt on an
    /// unknown, non-numeric or nested key.
    async fn listed_sequences(&self) -> Result<Vec<u64>, RecoveryRecordError> {
        let dir = self.segments_dir();
        let listing = self
            .call(self.store.list_with_delimiter(Some(&dir)))
            .await
            .map_err(|error| self.unavailable("listing", error))?;
        if !listing.common_prefixes.is_empty() {
            return Err(RecoveryRecordError::Corrupt(
                "unexpected nested key under segments/".into(),
            ));
        }
        let mut sequences = Vec::with_capacity(listing.objects.len());
        for meta in &listing.objects {
            let sequence = meta
                .location
                .filename()
                .and_then(parse_segment_name)
                .ok_or_else(|| {
                    RecoveryRecordError::Corrupt(format!(
                        "unexpected key under segments/: {}",
                        meta.location
                    ))
                })?;
            sequences.push(sequence);
        }
        sequences.sort_unstable();
        Ok(sequences)
    }

    /// Like [`Self::listed_sequences`], but Corrupt on a gap (the sequences
    /// must be exactly `0..n`). Used by `head` and `append`, which must never
    /// build on a record with a hole.
    async fn sequences(&self) -> Result<Vec<u64>, RecoveryRecordError> {
        let sequences = self.listed_sequences().await?;
        for (expected, found) in sequences.iter().enumerate() {
            if *found != expected as u64 {
                return Err(RecoveryRecordError::Corrupt(format!(
                    "segment sequence gap: expected {expected}, found {found}"
                )));
            }
        }
        Ok(sequences)
    }

    /// GET, decode and check one segment; Corrupt when the stored object is not
    /// the digest-valid segment of that sequence.
    async fn segment(&self, sequence: u64) -> Result<Segment, RecoveryRecordError> {
        let bytes =
            self.get_bytes(&self.segment_path(sequence))
                .await
                .map_err(|error| match error {
                    object_store::Error::NotFound { .. } => RecoveryRecordError::Corrupt(format!(
                        "segment {sequence} listed but missing"
                    )),
                    other => self.unavailable("read", other),
                })?;
        let segment = Segment::decode(&bytes).map_err(|error| {
            RecoveryRecordError::Corrupt(format!("segment {sequence} does not decode: {error:?}"))
        })?;
        if segment.sequence != sequence || !segment.digest_is_valid() {
            return Err(RecoveryRecordError::Corrupt(format!(
                "segment {sequence} holds a different or invalid segment"
            )));
        }
        Ok(segment)
    }

    /// The current head segment; `None` when the record has no genesis yet.
    async fn head_segment(&self) -> Result<Option<Segment>, RecoveryRecordError> {
        match self.sequences().await?.last() {
            Some(last) => self.segment(*last).await.map(Some),
            None => Ok(None),
        }
    }

    /// Create-only put of `segment`, then a verified read-back.
    /// `Ok(None)` when the key already exists.
    async fn write(&self, segment: &Segment) -> Result<Option<RecordHead>, RecoveryRecordError> {
        let bytes = segment.encode();
        match self
            .put_create(&self.segment_path(segment.sequence), bytes.clone())
            .await
        {
            Ok(()) => {}
            Err(object_store::Error::AlreadyExists { .. }) => return Ok(None),
            Err(error) => return Err(self.unavailable("write", error)),
        }
        let stored = self
            .get_bytes(&self.segment_path(segment.sequence))
            .await
            .map_err(|error| self.unavailable("read-back", error))?;
        if stored != bytes {
            return Err(RecoveryRecordError::Corrupt(format!(
                "segment {} read back different bytes than were written",
                segment.sequence
            )));
        }
        let read_back = self.segment(segment.sequence).await?;
        if read_back.digest != segment.digest {
            return Err(RecoveryRecordError::Corrupt(format!(
                "segment {} read back a different digest",
                segment.sequence
            )));
        }
        Ok(Some(read_back.head()))
    }
}

fn redact(secrets: &[&str], error: impl std::fmt::Display) -> String {
    let mut text = error.to_string();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        text = text.replace(secret, "[redacted]");
    }
    text
}

fn parse_segment_name(name: &str) -> Option<u64> {
    let digits = name.strip_suffix(SEGMENT_SUFFIX)?;
    if digits.len() != SEQUENCE_DIGITS || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

impl Client {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        let exists = |what: &str| {
            RecoveryRecordError::Rejected(format!("recovery record already exists ({what})"))
        };
        if !self.sequences().await?.is_empty() {
            return Err(exists("segments present"));
        }
        match self.write(&Segment::genesis(installation_id)).await? {
            Some(head) => Ok(head),
            None => Err(exists("genesis written concurrently")),
        }
    }

    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        for _ in 0..MAX_APPEND_ATTEMPTS {
            let head = self
                .head_segment()
                .await?
                .ok_or_else(|| RecoveryRecordError::Rejected("not initialised".into()))?;
            if let Some(written) = self.write(&head.next(effects.to_vec())).await? {
                return Ok(written);
            }
            // A concurrent appender took this sequence; re-read and retry.
        }
        Err(RecoveryRecordError::Unavailable(format!(
            "recovery record append lost {MAX_APPEND_ATTEMPTS} races to concurrent appenders"
        )))
    }

    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        Ok(self.head_segment().await?.map(|segment| segment.head()))
    }

    /// Every segment that exists, in sequence order. An unknown or nested key
    /// is `Corrupt`. A missing middle segment is NOT judged here: the chain
    /// proof (`verify_chain`) reports it as a sequence gap.
    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        // Gaps are not judged here: the segments that exist are returned in
        // order and the chain proof reports a missing one as a sequence gap.
        let sequences = self.listed_sequences().await?;
        let mut segments = Vec::with_capacity(sequences.len());
        for sequence in sequences {
            segments.push(self.segment(sequence).await?);
        }
        Ok(segments)
    }
}

#[async_trait]
impl RecoveryRecordPort for S3RecoveryRecord {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        let client = self.client.clone();
        offloaded(async move { client.init(installation_id).await }).await
    }

    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        let (client, effects) = (self.client.clone(), effects.to_vec());
        offloaded(async move { client.append(&effects).await }).await
    }

    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        let client = self.client.clone();
        offloaded(async move { client.head().await }).await
    }

    /// Every segment that exists, in sequence order. An unknown or nested key
    /// is `Corrupt`. A missing middle segment is NOT judged here: the chain
    /// proof (`verify_chain`) reports it as a sequence gap.
    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        let client = self.client.clone();
        offloaded(async move { client.read_all().await }).await
    }
}

/// Ticket 13.18: wraps `commit` so every restricting batch is appended to the
/// recovery record first, when `IDEAPOT_RECOVERY_S3_ENDPOINT` configures one.
/// Fail closed: a configured record that is unreadable, not initialised or
/// whose WHOLE chain does not verify is an error (the caller refuses to start
/// or to run the command). With the endpoint unset `commit` is returned
/// unchanged. The error text names the failure class and never a credential.
///
/// For a short lived command (the CLI): the outcome of a deletion request is
/// written before `commit` returns, see [`recording_commit_inline_over`].
pub async fn recording_commit(
    commit: Arc<dyn ideapot_application::ports::CommitPort>,
) -> Result<Arc<dyn ideapot_application::ports::CommitPort>, String> {
    let Some(record) = record_from_env()? else {
        return Ok(commit);
    };
    recording_commit_inline_over(commit, record).await
}

/// [`recording_commit`] over an already connected record, with the outcome of
/// a deletion request written INLINE: `commit` returns only after the outcome
/// append finished (or failed). The counterpart of [`recording_commit_over`],
/// which hands the outcome to a task of its own.
pub async fn recording_commit_inline_over(
    commit: Arc<dyn ideapot_application::ports::CommitPort>,
    record: Arc<dyn RecoveryRecordPort>,
) -> Result<Arc<dyn ideapot_application::ports::CommitPort>, String> {
    gated_recording_commit(commit, record, false).await
}

/// The recovery record `IDEAPOT_RECOVERY_S3_*` configures, connected but not
/// yet proven; `None` when the endpoint is unset. The server keeps this handle
/// for reading too: a deletion's durability is judged against the record on
/// every read (8.9).
pub fn record_from_env() -> Result<Option<Arc<dyn RecoveryRecordPort>>, String> {
    let Some(config) = RecoveryS3Config::from_env()? else {
        return Ok(None);
    };
    let record: Arc<dyn RecoveryRecordPort> = Arc::new(S3RecoveryRecord::connect(config)?);
    Ok(Some(record))
}

/// [`recording_commit`] over an already connected record: reads every segment
/// and proves the chain from genesis before the first restricting command may
/// run, so a broken record refuses at startup rather than at a restore.
///
/// For a long running server: the outcome of a deletion request is written by
/// a task of its own after the ledger commit (see
/// `ideapot_application::recovery_commit`), so the record store's round trips
/// do not stand between the commit and the answer. A short lived command uses
/// [`recording_commit`], which writes the outcome before it returns.
pub async fn recording_commit_over(
    commit: Arc<dyn ideapot_application::ports::CommitPort>,
    record: Arc<dyn RecoveryRecordPort>,
) -> Result<Arc<dyn ideapot_application::ports::CommitPort>, String> {
    gated_recording_commit(commit, record, true).await
}

async fn gated_recording_commit(
    commit: Arc<dyn ideapot_application::ports::CommitPort>,
    record: Arc<dyn RecoveryRecordPort>,
    detached_outcomes: bool,
) -> Result<Arc<dyn ideapot_application::ports::CommitPort>, String> {
    ideapot_application::recovery_replay::gate(record.as_ref(), None)
        .await
        .map_err(|error| format!("the recovery record cannot be proven: {error}"))?;
    let hook = ideapot_application::recovery_commit::RecordingCommitPort::new(commit, record);
    Ok(if detached_outcomes {
        Arc::new(hook.with_detached_outcomes())
    } else {
        Arc::new(hook)
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use futures_util::stream::BoxStream;
    use ideapot_application::recovery::{verify_chain, EffectKind};
    use object_store::{
        memory::InMemory, CopyOptions, GetResult, ListResult, MultipartUpload, ObjectMeta,
        ObjectStoreExt, PutMultipartOptions, PutOptions, PutResult,
    };

    use super::*;

    const SECRET: &str = "s3cr3t-key-material";

    /// An in-memory store whose puts can be made to fail with an error text
    /// that echoes a credential.
    #[derive(Debug)]
    struct FlakyStore {
        inner: InMemory,
        fail_puts: AtomicBool,
        panic_puts: AtomicBool,
    }

    impl std::fmt::Display for FlakyStore {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "FlakyStore")
        }
    }

    #[async_trait]
    impl ObjectStore for FlakyStore {
        async fn put_opts(
            &self,
            location: &Path,
            payload: PutPayload,
            opts: PutOptions,
        ) -> object_store::Result<PutResult> {
            assert!(
                !self.panic_puts.load(Ordering::SeqCst),
                "put failed for key {SECRET}"
            );
            if self.fail_puts.load(Ordering::SeqCst) {
                return Err(object_store::Error::Generic {
                    store: "flaky",
                    source: format!("connection refused for key {SECRET}").into(),
                });
            }
            self.inner.put_opts(location, payload, opts).await
        }

        async fn put_multipart_opts(
            &self,
            location: &Path,
            opts: PutMultipartOptions,
        ) -> object_store::Result<Box<dyn MultipartUpload>> {
            self.inner.put_multipart_opts(location, opts).await
        }

        async fn get_opts(
            &self,
            location: &Path,
            options: GetOptions,
        ) -> object_store::Result<GetResult> {
            self.inner.get_opts(location, options).await
        }

        fn delete_stream(
            &self,
            locations: BoxStream<'static, object_store::Result<Path>>,
        ) -> BoxStream<'static, object_store::Result<Path>> {
            self.inner.delete_stream(locations)
        }

        fn list(
            &self,
            prefix: Option<&Path>,
        ) -> BoxStream<'static, object_store::Result<ObjectMeta>> {
            self.inner.list(prefix)
        }

        async fn list_with_delimiter(
            &self,
            prefix: Option<&Path>,
        ) -> object_store::Result<ListResult> {
            self.inner.list_with_delimiter(prefix).await
        }

        async fn copy_opts(
            &self,
            from: &Path,
            to: &Path,
            options: CopyOptions,
        ) -> object_store::Result<()> {
            self.inner.copy_opts(from, to, options).await
        }
    }

    fn flaky() -> Arc<FlakyStore> {
        Arc::new(FlakyStore {
            inner: InMemory::new(),
            fail_puts: AtomicBool::new(false),
            panic_puts: AtomicBool::new(false),
        })
    }

    fn record(store: Arc<FlakyStore>) -> S3RecoveryRecord {
        S3RecoveryRecord::with_store(store, "recovery/", Duration::from_secs(5))
            .with_secrets([SECRET.to_owned()])
    }

    fn uuid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    fn effect(n: u8) -> RecoveryEffect {
        RecoveryEffect {
            kind: EffectKind::ShareStopped,
            topic_id: Some(uuid(1)),
            share_id: Some(uuid(2)),
            member_id: None,
            material_id: None,
            account_id: None,
            grant_id: None,
            provider: None,
            purpose: None,
            actor_id: Some(uuid(3)),
            cause_event_id: uuid(n),
            cause_position: Some(u64::from(n)),
            recorded_at: 1_700_000_000 + i64::from(n),
        }
    }

    /// An in-memory store that records the thread of every `get_opts`,
    /// `put_opts` and `list_with_delimiter` call.
    #[allow(clippy::disallowed_methods, clippy::disallowed_types)]
    #[derive(Debug)]
    struct ThreadStore {
        inner: InMemory,
        threads: std::sync::Mutex<Vec<std::thread::ThreadId>>,
    }

    #[allow(clippy::disallowed_methods, clippy::disallowed_types)]
    impl ThreadStore {
        fn note(&self) {
            self.threads
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(std::thread::current().id());
        }
    }

    impl std::fmt::Display for ThreadStore {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "ThreadStore")
        }
    }

    #[async_trait]
    impl ObjectStore for ThreadStore {
        async fn put_opts(
            &self,
            location: &Path,
            payload: PutPayload,
            opts: PutOptions,
        ) -> object_store::Result<PutResult> {
            self.note();
            self.inner.put_opts(location, payload, opts).await
        }

        async fn put_multipart_opts(
            &self,
            location: &Path,
            opts: PutMultipartOptions,
        ) -> object_store::Result<Box<dyn MultipartUpload>> {
            self.inner.put_multipart_opts(location, opts).await
        }

        async fn get_opts(
            &self,
            location: &Path,
            options: GetOptions,
        ) -> object_store::Result<GetResult> {
            self.note();
            self.inner.get_opts(location, options).await
        }

        fn delete_stream(
            &self,
            locations: BoxStream<'static, object_store::Result<Path>>,
        ) -> BoxStream<'static, object_store::Result<Path>> {
            self.inner.delete_stream(locations)
        }

        fn list(
            &self,
            prefix: Option<&Path>,
        ) -> BoxStream<'static, object_store::Result<ObjectMeta>> {
            self.inner.list(prefix)
        }

        async fn list_with_delimiter(
            &self,
            prefix: Option<&Path>,
        ) -> object_store::Result<ListResult> {
            self.note();
            self.inner.list_with_delimiter(prefix).await
        }

        async fn copy_opts(
            &self,
            from: &Path,
            to: &Path,
            options: CopyOptions,
        ) -> object_store::Result<()> {
            self.inner.copy_opts(from, to, options).await
        }
    }

    /// A caller on a current-thread runtime (a serve-pool thread) never runs a
    /// store call itself: the record's calls run on the offload runtime.
    #[allow(clippy::disallowed_methods, clippy::disallowed_types)]
    #[test]
    fn store_calls_do_not_run_on_the_calling_thread() {
        let store = Arc::new(ThreadStore {
            inner: InMemory::new(),
            threads: std::sync::Mutex::new(Vec::new()),
        });
        let record = Arc::new(S3RecoveryRecord::with_store(
            store.clone(),
            "recovery/",
            Duration::from_secs(5),
        ));
        let (caller, outcome) = std::thread::spawn(move || {
            let caller = std::thread::current().id();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("caller runtime");
            let outcome = runtime.block_on(async {
                let genesis = record.init(uuid(9)).await.unwrap();
                let one = record.append(&[effect(1)]).await.unwrap();
                let head = record.head().await.unwrap();
                let segments = record.read_all().await.unwrap();
                (genesis, one, head, segments)
            });
            (caller, outcome)
        })
        .join()
        .expect("caller thread");

        let (genesis, one, head, segments) = outcome;
        assert_eq!((genesis.sequence, one.sequence), (0, 1));
        assert_eq!(head, Some(one));
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[1].effects, vec![effect(1)]);
        assert_eq!(verify_chain(&segments).unwrap(), one);

        let threads = store
            .threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(!threads.is_empty(), "the store was never called");
        assert!(
            !threads.contains(&caller),
            "a store call ran on the calling thread {caller:?}; store call threads: {threads:?}"
        );
    }

    async fn keys(store: &FlakyStore) -> Vec<String> {
        let listing = store
            .list_with_delimiter(Some(&Path::from("recovery/segments")))
            .await
            .unwrap();
        let mut keys: Vec<String> = listing
            .objects
            .iter()
            .map(|meta| meta.location.to_string())
            .collect();
        keys.sort();
        keys
    }

    #[tokio::test]
    async fn init_append_append_read_all_verifies_and_head_matches() {
        let store = flaky();
        let record = record(store.clone());
        assert_eq!(record.head().await.unwrap(), None);
        let genesis = record.init(uuid(9)).await.unwrap();
        assert_eq!(genesis.sequence, 0);
        let one = record.append(&[effect(1)]).await.unwrap();
        let two = record.append(&[effect(2), effect(3)]).await.unwrap();
        assert_eq!((one.sequence, two.sequence), (1, 2));

        let segments = record.read_all().await.unwrap();
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[2].effects, vec![effect(2), effect(3)]);
        assert_eq!(verify_chain(&segments).unwrap(), two);
        assert_eq!(record.head().await.unwrap(), Some(two));
        assert_eq!(
            keys(&store).await,
            vec![
                "recovery/segments/00000000000000000000.seg",
                "recovery/segments/00000000000000000001.seg",
                "recovery/segments/00000000000000000002.seg",
            ]
        );
    }

    #[tokio::test]
    async fn init_twice_is_rejected_and_append_before_init_is_rejected() {
        let record = record(flaky());
        assert!(matches!(
            record.append(&[effect(1)]).await,
            Err(RecoveryRecordError::Rejected(_))
        ));
        record.init(uuid(9)).await.unwrap();
        assert!(matches!(
            record.init(uuid(9)).await,
            Err(RecoveryRecordError::Rejected(_))
        ));
        assert_eq!(record.read_all().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn concurrent_appends_both_succeed_with_consecutive_sequences() {
        let record = Arc::new(record(flaky()));
        record.init(uuid(9)).await.unwrap();
        let tasks: Vec<_> = (1..=2u8)
            .map(|n| {
                let record = Arc::clone(&record);
                tokio::spawn(async move { record.append(&[effect(n)]).await })
            })
            .collect();
        let mut sequences = Vec::new();
        for task in tasks {
            sequences.push(task.await.unwrap().unwrap().sequence);
        }
        sequences.sort_unstable();
        assert_eq!(sequences, vec![1, 2]);
        let segments = record.read_all().await.unwrap();
        assert_eq!(verify_chain(&segments).unwrap().sequence, 2);
    }

    #[tokio::test]
    async fn corrupted_object_is_corrupt_on_head_and_read_all() {
        let store = flaky();
        let record = record(store.clone());
        record.init(uuid(9)).await.unwrap();
        record.append(&[effect(1)]).await.unwrap();
        let path = Path::from("recovery/segments/00000000000000000001.seg");
        let mut bytes = store
            .inner
            .get(&path)
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .to_vec();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        store
            .inner
            .put(&path, PutPayload::from(bytes))
            .await
            .unwrap();
        assert!(matches!(
            record.head().await,
            Err(RecoveryRecordError::Corrupt(_))
        ));
        assert!(matches!(
            record.read_all().await,
            Err(RecoveryRecordError::Corrupt(_))
        ));
        assert!(matches!(
            record.append(&[effect(2)]).await,
            Err(RecoveryRecordError::Corrupt(_))
        ));
    }

    #[tokio::test]
    async fn gap_and_unknown_keys_are_corrupt() {
        let store = flaky();
        let record = record(store.clone());
        record.init(uuid(9)).await.unwrap();
        record.append(&[effect(1)]).await.unwrap();
        record.append(&[effect(2)]).await.unwrap();
        store
            .inner
            .delete(&Path::from("recovery/segments/00000000000000000001.seg"))
            .await
            .unwrap();
        // `read_all` returns what exists; the chain proof names the gap.
        let segments = record.read_all().await.unwrap();
        assert_eq!(segments.len(), 2);
        assert!(matches!(
            verify_chain(&segments),
            Err(ideapot_application::recovery::ChainError::SequenceGap {
                expected: 1,
                found: 2
            })
        ));
        assert!(matches!(
            record.head().await,
            Err(RecoveryRecordError::Corrupt(_))
        ));

        let other = flaky();
        let record = self::record(other.clone());
        record.init(uuid(9)).await.unwrap();
        other
            .inner
            .put(
                &Path::from("recovery/segments/notes.txt"),
                PutPayload::from(vec![1u8]),
            )
            .await
            .unwrap();
        assert!(matches!(
            record.read_all().await,
            Err(RecoveryRecordError::Corrupt(_))
        ));
    }

    #[tokio::test]
    async fn a_panicking_store_is_unavailable_and_its_panic_text_is_not_echoed() {
        let store = flaky();
        let record = record(store.clone());
        record.init(uuid(9)).await.unwrap();
        store.panic_puts.store(true, Ordering::SeqCst);
        let error = record.append(&[effect(1)]).await.unwrap_err();
        assert!(matches!(error, RecoveryRecordError::Unavailable(_)));
        let shown = format!("{error:?} {error}");
        assert!(!shown.contains(SECRET), "{shown}");
        assert!(!shown.contains("put failed"), "{shown}");
        store.panic_puts.store(false, Ordering::SeqCst);
        record.append(&[effect(1)]).await.unwrap();
    }

    #[tokio::test]
    async fn failing_put_is_unavailable_leaves_nothing_and_hides_secrets() {
        let store = flaky();
        let record = record(store.clone());
        record.init(uuid(9)).await.unwrap();
        store.fail_puts.store(true, Ordering::SeqCst);
        let error = record.append(&[effect(1)]).await.unwrap_err();
        assert!(matches!(error, RecoveryRecordError::Unavailable(_)));
        let shown = format!("{error:?} {error}");
        assert!(!shown.contains(SECRET), "{shown}");
        assert!(shown.contains("[redacted]"), "{shown}");
        assert_eq!(keys(&store).await.len(), 1);

        store.fail_puts.store(false, Ordering::SeqCst);
        assert_eq!(record.append(&[effect(1)]).await.unwrap().sequence, 1);
    }

    #[tokio::test]
    async fn pagination_is_not_assumed_head_reads_beyond_one_page() {
        let record = record(flaky());
        record.init(uuid(9)).await.unwrap();
        for n in 1..=12u8 {
            record.append(&[effect(n)]).await.unwrap();
        }
        assert_eq!(record.head().await.unwrap().unwrap().sequence, 12);
        assert_eq!(record.read_all().await.unwrap().len(), 13);
    }

    #[test]
    fn config_debug_hides_credentials() {
        let config = RecoveryS3Config {
            endpoint: "https://s3.example".into(),
            bucket: "recovery-bucket".into(),
            region: "us-east-1".into(),
            access_key_id: "AKIDEXAMPLE".into(),
            secret_access_key: SECRET.into(),
            allow_http: false,
            prefix: "recovery".into(),
            timeout: Duration::from_millis(5000),
        }
        .validated()
        .unwrap();
        assert_eq!(config.prefix, "recovery/");
        let shown = format!("{config:?}");
        assert!(!shown.contains(SECRET) && !shown.contains("AKIDEXAMPLE"));
        assert_eq!(redact(&[SECRET], format!("bad {SECRET}")), "bad [redacted]");
    }

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    const BASE: [(&str, &str); 4] = [
        (RECOVERY_S3_ENDPOINT_ENV, "https://s3.example"),
        (RECOVERY_S3_BUCKET_ENV, "recovery-bucket"),
        (RECOVERY_S3_ACCESS_KEY_ID_ENV, "AKIDEXAMPLE"),
        (RECOVERY_S3_SECRET_ACCESS_KEY_ENV, "s3cr3t-key-material"),
    ];

    #[test]
    fn unset_or_empty_endpoint_is_unconfigured_but_blank_is_an_error() {
        assert!(RecoveryS3Config::from_lookup(&lookup(&[]))
            .unwrap()
            .is_none());
        let empty = [(RECOVERY_S3_ENDPOINT_ENV, "")];
        assert!(RecoveryS3Config::from_lookup(&lookup(&empty))
            .unwrap()
            .is_none());
        for blank in [" ", "\t", "  \n"] {
            let pairs = [(RECOVERY_S3_ENDPOINT_ENV, blank)];
            let error = RecoveryS3Config::from_lookup(&lookup(&pairs)).unwrap_err();
            assert!(error.contains(RECOVERY_S3_ENDPOINT_ENV), "{error}");
        }
        assert!(RecoveryS3Config::from_lookup(&lookup(&BASE))
            .unwrap()
            .is_some());
    }

    #[test]
    fn a_configured_record_requires_every_credential_and_never_prints_them() {
        for missing in [
            RECOVERY_S3_BUCKET_ENV,
            RECOVERY_S3_ACCESS_KEY_ID_ENV,
            RECOVERY_S3_SECRET_ACCESS_KEY_ENV,
        ] {
            let pairs: Vec<_> = BASE
                .iter()
                .filter(|(k, _)| *k != missing)
                .copied()
                .collect();
            let error = RecoveryS3Config::from_lookup(&lookup(&pairs)).unwrap_err();
            assert!(
                error.contains(missing) && !error.contains(SECRET),
                "{error}"
            );
            let mut blank = pairs.clone();
            blank.push((missing, "   "));
            let error = RecoveryS3Config::from_lookup(&lookup(&blank)).unwrap_err();
            assert!(
                error.contains(missing) && !error.contains(SECRET),
                "{error}"
            );
        }
    }

    #[test]
    fn the_record_may_not_share_the_attachment_bucket_after_normalisation() {
        let with = |endpoint: &'static str, bucket: &'static str| {
            let mut pairs = BASE.to_vec();
            pairs.push((crate::s3_blob::S3_ENDPOINT_ENV, endpoint));
            pairs.push((crate::s3_blob::S3_BUCKET_ENV, bucket));
            let result = RecoveryS3Config::from_lookup(&lookup(&pairs));
            result
        };
        for (endpoint, bucket) in [
            ("https://s3.example", "recovery-bucket"),
            (" HTTPS://S3.Example// ", "Recovery-Bucket "),
        ] {
            let error = with(endpoint, bucket).unwrap_err();
            for name in [
                RECOVERY_S3_ENDPOINT_ENV,
                RECOVERY_S3_BUCKET_ENV,
                crate::s3_blob::S3_ENDPOINT_ENV,
                crate::s3_blob::S3_BUCKET_ENV,
            ] {
                assert!(error.contains(name), "{error}");
            }
            assert!(!error.contains(SECRET) && !error.contains("AKIDEXAMPLE"));
        }
        // Another bucket, or another endpoint, is a different store.
        assert!(with("https://s3.example", "attachments").is_ok());
        assert!(with("https://other.example", "recovery-bucket").is_ok());
    }

    #[tokio::test]
    async fn recording_commit_proves_the_whole_chain_not_just_the_head() {
        use ideapot_application::ports::CommitPort;
        use ideapot_application::testkit::commit_memory::MemoryCommitPort;

        let store = flaky();
        let record = Arc::new(record(store.clone()));
        record.init(uuid(9)).await.unwrap();
        for n in 1..=3 {
            record.append(&[effect(n)]).await.unwrap();
        }
        let commit: Arc<dyn CommitPort> = Arc::new(MemoryCommitPort::default());
        assert!(recording_commit_over(commit.clone(), record.clone())
            .await
            .is_ok());
        // Damage a middle segment: the head (segment 3) still reads fine.
        store
            .inner
            .put(
                &Path::from("recovery/segments/00000000000000000001.seg"),
                PutPayload::from(vec![1u8]),
            )
            .await
            .unwrap();
        assert!(record.head().await.unwrap().is_some());
        let error = recording_commit_over(commit, record)
            .await
            .err()
            .expect("a damaged chain refuses");
        assert!(error.contains("corrupt"), "{error}");
    }
}
