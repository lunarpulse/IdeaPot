// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared by the CLI process tests that need a configured recovery record: a
//! loopback S3 stub started by the test, the record initialised in it through
//! `S3RecoveryRecord`, and the `IDEAPOT_RECOVERY_S3_*` environment that points
//! the binary at both. No Docker or network beyond 127.0.0.1 is involved. A
//! second instance (`Stub::start_in`) serves as an S3 blob store: it answers
//! the bucket checks of `S3BlobStore` and the removal of an object, whose
//! answer a test controls (`Stub::set_delete`). Its `?versions` listing names
//! the objects it holds (as unversioned, `null`-version entries), so the
//! per-key proof of erasure sees a stored object and is satisfied only after
//! its removal.
// Each test binary uses a part of this module.
#![allow(dead_code)]
// The stub is a real loopback listener.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(clippy::expect_used)]

use std::{
    collections::{hash_map::DefaultHasher, BTreeMap, BTreeSet},
    hash::{Hash, Hasher},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

use ideapot_adapters::recovery_s3::{
    RecoveryS3Config, S3RecoveryRecord, RECOVERY_S3_ACCESS_KEY_ID_ENV, RECOVERY_S3_ALLOW_HTTP_ENV,
    RECOVERY_S3_BUCKET_ENV, RECOVERY_S3_ENDPOINT_ENV, RECOVERY_S3_PREFIX_ENV,
    RECOVERY_S3_SECRET_ACCESS_KEY_ENV,
};
use ideapot_application::{recovery::RecoveryEffect, RecoveryRecordPort};
use ideapot_kernel::Uuid;

pub const BUCKET: &str = "recovery-test";
pub const PREFIX: &str = "recovery/";
pub const ACCESS_KEY: &str = "stub-access-key";
pub const SECRET_KEY: &str = "stub-secret-key";

// ── Loopback S3 stub ─────────────────────────────────────────────────────────

/// key -> (bytes, etag)
type Objects = Mutex<BTreeMap<String, (Vec<u8>, String)>>;

/// What the stub answers to the DELETE of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteBehavior {
    /// Removes the object (an absent one too) and answers 204.
    Normal,
    /// Answers 500 `InternalError` and keeps the object.
    Refuse,
    /// Reads the request and never answers, until the stub is dropped.
    Hang,
}

struct State {
    bucket: String,
    objects: Objects,
    delete: Mutex<DeleteBehavior>,
    stop: AtomicBool,
}

impl State {
    fn delete_behavior(&self) -> DeleteBehavior {
        *self.delete.lock().expect("delete behavior")
    }
}

/// Just enough path-style S3 for `object_store` as `S3RecoveryRecord` and
/// `S3BlobStore` use it: create-only PUT, GET, DELETE, a delimited
/// ListObjectsV2 and the bucket checks (`?versioning`, `?object-lock`,
/// `?versions`: an unversioned, unlocked bucket whose version listing shows
/// each stored object as its one current `null` version, nothing else).
/// Requests are not authenticated. Every response closes its connection.
pub struct Stub {
    port: u16,
    state: Arc<State>,
    accept: Option<JoinHandle<()>>,
}

impl Stub {
    /// A stub serving the recovery bucket ([`BUCKET`]).
    pub fn start() -> Self {
        Self::start_in(BUCKET)
    }

    /// A stub serving the bucket `bucket`.
    pub fn start_in(bucket: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local address").port();
        let state = Arc::new(State {
            bucket: bucket.to_owned(),
            objects: Objects::default(),
            delete: Mutex::new(DeleteBehavior::Normal),
            stop: AtomicBool::new(false),
        });
        let shared = state.clone();
        let accept = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if shared.stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let state = shared.clone();
                std::thread::spawn(move || serve(stream, &state));
            }
        });
        Self {
            port,
            state,
            accept: Some(accept),
        }
    }

    pub fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn bucket(&self) -> &str {
        &self.state.bucket
    }

    /// Chooses the answer to the DELETE requests that arrive from now on.
    pub fn set_delete(&self, behavior: DeleteBehavior) {
        *self.state.delete.lock().expect("delete behavior") = behavior;
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop so it sees the flag.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = if bytes[index] == b'%' && index + 2 < bytes.len() {
            std::str::from_utf8(&bytes[index + 1..index + 3])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        } else {
            None
        };
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut data = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        if let Some(position) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            break position + 4;
        }
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        data.extend_from_slice(&chunk[..read]);
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next()?.split(' ');
    let method = request_line.next()?.to_owned();
    let target = request_line.next()?.to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    while data.len() < head_end + length {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        data.extend_from_slice(&chunk[..read]);
    }
    let body = data[head_end..head_end + length].to_vec();
    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let query = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(name), percent_decode(value))
        })
        .collect();
    Some(Request {
        method,
        path: percent_decode(path),
        query,
        headers,
        body,
    })
}

fn response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn error_xml(code: &str) -> Vec<u8> {
    format!("<Error><Code>{code}</Code><Message>{code}</Message></Error>").into_bytes()
}

fn etag_of(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("\"{:016x}\"", hasher.finish())
}

fn listing(request: &Request, state: &State) -> Vec<u8> {
    let bucket = &state.bucket;
    let prefix = request.param("prefix").unwrap_or("");
    let delimiter = request.param("delimiter");
    let mut contents = String::new();
    let mut prefixes = BTreeSet::new();
    let mut count = 0;
    for (key, (bytes, etag)) in state.objects.lock().expect("objects").iter() {
        let Some(rest) = key.strip_prefix(prefix) else {
            continue;
        };
        match delimiter.and_then(|delimiter| rest.find(delimiter).map(|at| (delimiter, at))) {
            Some((delimiter, at)) => {
                prefixes.insert(format!("{prefix}{}", &rest[..at + delimiter.len()]));
            }
            None => {
                count += 1;
                contents.push_str(&format!(
                    "<Contents><Key>{key}</Key><LastModified>2026-01-01T00:00:00.000Z</LastModified><ETag>{etag}</ETag><Size>{}</Size><StorageClass>STANDARD</StorageClass></Contents>",
                    bytes.len()
                ));
            }
        }
    }
    let common: String = prefixes
        .iter()
        .map(|prefix| format!("<CommonPrefixes><Prefix>{prefix}</Prefix></CommonPrefixes>"))
        .collect();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>{bucket}</Name><Prefix>{prefix}</Prefix><KeyCount>{count}</KeyCount><MaxKeys>1000</MaxKeys><IsTruncated>false</IsTruncated>{contents}{common}</ListBucketResult>"
    );
    response(
        "200 OK",
        &[("Content-Type", "application/xml")],
        xml.as_bytes(),
    )
}

fn answer(request: &Request, state: &State) -> Vec<u8> {
    let objects = &state.objects;
    let rest = request
        .path
        .strip_prefix('/')
        .and_then(|path| path.strip_prefix(state.bucket.as_str()))
        .filter(|rest| rest.is_empty() || rest.starts_with('/'));
    let Some(rest) = rest else {
        return response("404 Not Found", &[], &error_xml("NoSuchBucket"));
    };
    let key = rest.strip_prefix('/').unwrap_or("");
    match request.method.as_str() {
        "GET" if key.is_empty() && request.param("list-type") == Some("2") => {
            listing(request, state)
        }
        "GET" if key.is_empty() && request.param("versioning").is_some() => response(
            "200 OK",
            &[("Content-Type", "application/xml")],
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><VersioningConfiguration xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"></VersioningConfiguration>",
        ),
        "GET" if key.is_empty() && request.param("object-lock").is_some() => response(
            "404 Not Found",
            &[],
            &error_xml("ObjectLockConfigurationNotFoundError"),
        ),
        "GET" if key.is_empty() && request.param("versions").is_some() => {
            let prefix = request.param("prefix").unwrap_or("");
            let entries: String = objects
                .lock()
                .expect("objects")
                .iter()
                .filter(|(key, _)| key.starts_with(prefix))
                .map(|(key, (bytes, etag))| {
                    format!(
                        "<Version><Key>{key}</Key><VersionId>null</VersionId><IsLatest>true</IsLatest><LastModified>2026-01-01T00:00:00.000Z</LastModified><ETag>{etag}</ETag><Size>{}</Size><StorageClass>STANDARD</StorageClass></Version>",
                        bytes.len()
                    )
                })
                .collect();
            let xml = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ListVersionsResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>{}</Name><Prefix>{prefix}</Prefix><MaxKeys>1000</MaxKeys><IsTruncated>false</IsTruncated>{entries}</ListVersionsResult>",
                state.bucket
            );
            response(
                "200 OK",
                &[("Content-Type", "application/xml")],
                xml.as_bytes(),
            )
        }
        "GET" => {
            let found = objects.lock().expect("objects").get(key).cloned();
            match found {
                Some((bytes, etag)) => response(
                    "200 OK",
                    &[
                        ("ETag", etag.as_str()),
                        ("Last-Modified", "Thu, 01 Jan 2026 00:00:00 GMT"),
                        ("Content-Type", "application/octet-stream"),
                    ],
                    &bytes,
                ),
                None => response("404 Not Found", &[], &error_xml("NoSuchKey")),
            }
        }
        "PUT" if !key.is_empty() => {
            let create_only = request.header("if-none-match") == Some("*");
            let etag = etag_of(&request.body);
            let mut stored = objects.lock().expect("objects");
            if create_only && stored.contains_key(key) {
                return response(
                    "412 Precondition Failed",
                    &[],
                    &error_xml("PreconditionFailed"),
                );
            }
            stored.insert(key.to_owned(), (request.body.clone(), etag.clone()));
            response("200 OK", &[("ETag", etag.as_str())], &[])
        }
        // `object_store` removes an object with the multi-object delete
        // (`POST /<bucket>?delete`), a plain `DELETE /<key>` is the fallback.
        "POST" if key.is_empty() && request.param("delete").is_some() => {
            let body = String::from_utf8_lossy(&request.body);
            let keys: Vec<&str> = body
                .split("<Key>")
                .skip(1)
                .filter_map(|rest| rest.split_once("</Key>").map(|(key, _)| key))
                .collect();
            deleted(state, &keys, |keys| {
                let deleted: String = keys
                    .iter()
                    .map(|key| format!("<Deleted><Key>{key}</Key></Deleted>"))
                    .collect();
                response(
                    "200 OK",
                    &[("Content-Type", "application/xml")],
                    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><DeleteResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">{deleted}</DeleteResult>").as_bytes(),
                )
            })
        }
        "DELETE" if !key.is_empty() => deleted(state, &[key], |_| response("204 No Content", &[], &[])),
        _ => response("501 Not Implemented", &[], &error_xml("NotImplemented")),
    }
}

/// Applies the stub's delete behavior to the removal of `keys`: removes them
/// and answers with `done`, refuses with a server error, or never answers.
fn deleted(state: &State, keys: &[&str], done: impl Fn(&[&str]) -> Vec<u8>) -> Vec<u8> {
    match state.delete_behavior() {
        DeleteBehavior::Normal => {
            let mut objects = state.objects.lock().expect("objects");
            for key in keys {
                objects.remove(*key);
            }
            done(keys)
        }
        DeleteBehavior::Refuse => response(
            "500 Internal Server Error",
            &[],
            &error_xml("InternalError"),
        ),
        DeleteBehavior::Hang => {
            while !state.stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
            }
            Vec::new()
        }
    }
}

fn serve(mut stream: TcpStream, state: &State) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let _ = stream.write_all(&answer(&request, state));
    let _ = stream.flush();
}

// ── The record and the binary's environment ──────────────────────────────────

/// Initialises the record in `stub` and appends `effects` (none: an empty
/// record).
pub async fn make_record(stub: &Stub, effects: &[RecoveryEffect]) {
    let config = RecoveryS3Config {
        endpoint: stub.endpoint(),
        bucket: BUCKET.to_owned(),
        region: "us-east-1".to_owned(),
        access_key_id: ACCESS_KEY.to_owned(),
        secret_access_key: SECRET_KEY.to_owned(),
        allow_http: true,
        prefix: PREFIX.to_owned(),
        timeout: Duration::from_secs(5),
    }
    .validated()
    .expect("record settings");
    let record = S3RecoveryRecord::connect(config).expect("connect the record");
    record
        .init(Uuid::from_u128(0x1815))
        .await
        .expect("initialise the record");
    if !effects.is_empty() {
        record.append(effects).await.expect("append the effects");
    }
}

/// Points `command` at the record in `stub`.
pub fn recovery_env(command: &mut Command, stub: &Stub) {
    command
        .env(RECOVERY_S3_ENDPOINT_ENV, stub.endpoint())
        .env(RECOVERY_S3_BUCKET_ENV, BUCKET)
        .env(RECOVERY_S3_ACCESS_KEY_ID_ENV, ACCESS_KEY)
        .env(RECOVERY_S3_SECRET_ACCESS_KEY_ENV, SECRET_KEY)
        .env(RECOVERY_S3_ALLOW_HTTP_ENV, "true")
        .env(RECOVERY_S3_PREFIX_ENV, PREFIX);
}
