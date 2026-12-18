// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Drives the `ideapot-cli recovery-*` commands as processes against a record
//! that holds a deletion request nobody proved was accepted (8.14, 8.15): a
//! Turso dev ledger file, and a recovery record in an object store that is a
//! loopback stub started by the test. No Docker, PostgreSQL or network beyond
//! 127.0.0.1 is involved; the record is written through `S3RecoveryRecord`.
// The stub is a real loopback listener and the sandbox a real temporary
// directory managed with std::fs.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(clippy::expect_used)]

use std::{
    collections::{hash_map::DefaultHasher, BTreeMap, BTreeSet},
    hash::{Hash, Hasher},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

use ideapot_adapters::{
    recovery_s3::{
        RecoveryS3Config, S3RecoveryRecord, RECOVERY_S3_ACCESS_KEY_ID_ENV,
        RECOVERY_S3_ALLOW_HTTP_ENV, RECOVERY_S3_BUCKET_ENV, RECOVERY_S3_ENDPOINT_ENV,
        RECOVERY_S3_PREFIX_ENV, RECOVERY_S3_SECRET_ACCESS_KEY_ENV,
    },
    turso::{migrate, open_dev_database, TursoCommit},
};
use ideapot_application::{
    canonicalize,
    ports::{CommitPort, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord},
    recovery::{effects_of, RecoveryEffect},
    Actor, ActorKind, CommitBatch, ContentRef, ContentStorePort, ContentWrite, DomainEvent,
    EventHeader, LedgerReaderPort, MaterialAudience, MaterialDeletionRequested, MaterialRegistered,
    RecordedDomainEvent, RecoveryRecordPort,
};
use ideapot_kernel::Uuid;

const BUCKET: &str = "recovery-test";
const PREFIX: &str = "recovery/";
const ACCESS_KEY: &str = "stub-access-key";
const SECRET_KEY: &str = "stub-secret-key";
const OWNER: u128 = 0xa11ce;
const TOPIC: u128 = 0x7001;
const MATERIAL: u128 = 0x7101;
const BODY: &str = "Memo body";

// ── Sandbox ──────────────────────────────────────────────────────────────────

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("ideapot-cli-recovery-unproven-{}", Uuid::new_v4()));
        std::fs::create_dir_all(path.join("blobs")).expect("sandbox");
        Self(path)
    }
    fn text(&self, name: &str) -> String {
        self.0.join(name).to_str().expect("utf-8 path").to_owned()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ── Loopback S3 stub ─────────────────────────────────────────────────────────

/// key -> (bytes, etag)
type Objects = Arc<Mutex<BTreeMap<String, (Vec<u8>, String)>>>;

/// Just enough path-style S3 for `object_store` as `S3RecoveryRecord` uses it:
/// create-only PUT, GET and a delimited ListObjectsV2. Requests are not
/// authenticated. Every response closes its connection.
struct Stub {
    port: u16,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Stub {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local address").port();
        let stop = Arc::new(AtomicBool::new(false));
        let objects: Objects = Arc::default();
        let stopped = stop.clone();
        let accept = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let objects = objects.clone();
                std::thread::spawn(move || serve(stream, &objects));
            }
        });
        Self {
            port,
            stop,
            accept: Some(accept),
        }
    }

    fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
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

fn listing(request: &Request, objects: &Objects) -> Vec<u8> {
    let prefix = request.param("prefix").unwrap_or("");
    let delimiter = request.param("delimiter");
    let mut contents = String::new();
    let mut prefixes = BTreeSet::new();
    let mut count = 0;
    for (key, (bytes, etag)) in objects.lock().expect("objects").iter() {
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
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>{BUCKET}</Name><Prefix>{prefix}</Prefix><KeyCount>{count}</KeyCount><MaxKeys>1000</MaxKeys><IsTruncated>false</IsTruncated>{contents}{common}</ListBucketResult>"
    );
    response(
        "200 OK",
        &[("Content-Type", "application/xml")],
        xml.as_bytes(),
    )
}

fn answer(request: &Request, objects: &Objects) -> Vec<u8> {
    let rest = request
        .path
        .strip_prefix('/')
        .and_then(|path| path.strip_prefix(BUCKET))
        .filter(|rest| rest.is_empty() || rest.starts_with('/'));
    let Some(rest) = rest else {
        return response("404 Not Found", &[], &error_xml("NoSuchBucket"));
    };
    let key = rest.strip_prefix('/').unwrap_or("");
    match request.method.as_str() {
        "GET" if key.is_empty() && request.param("list-type") == Some("2") => {
            listing(request, objects)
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
        _ => response("501 Not Implemented", &[], &error_xml("NotImplemented")),
    }
}

fn serve(mut stream: TcpStream, objects: &Objects) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let _ = stream.write_all(&answer(&request, objects));
    let _ = stream.flush();
}

// ── The ledger and the record ────────────────────────────────────────────────

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn reference(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn recorded(event: DomainEvent, stream: Uuid, event_id: u128) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: id(event_id),
            causation_id: id(0xdead),
            correlation_id: id(0xdead),
            actor: Actor {
                kind: ActorKind::Human,
                id: id(OWNER).to_string(),
            },
            recorded_at: 1,
            stream_id: stream,
            payload: canonicalize(&event),
        },
        event,
    }
}

/// A migrated Turso ledger file; with `registered` it holds one material.
/// The database is closed again when this returns.
async fn prepare_ledger(sandbox: &Sandbox, registered: bool) {
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    migrate(&database).await.expect("migrate ledger");
    if !registered {
        return;
    }
    let commit = TursoCommit::new(database);
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: id(MATERIAL),
        topic_id: id(TOPIC),
        title: reference(0x7111),
        body: reference(0x7112),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(OWNER),
        attachment: None,
        offline: None,
        connector: None,
    });
    commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: id(MATERIAL),
                version: 0,
            }],
            events: vec![recorded(event, id(MATERIAL), 0xe0)],
            content_writes: vec![
                ContentWrite {
                    reference: reference(0x7111),
                    body: "Memo title".into(),
                },
                ContentWrite {
                    reference: reference(0x7112),
                    body: BODY.into(),
                },
            ],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "Fixture".into(),
                    scope_marker: id(MATERIAL).to_string(),
                    key: id(0xf0),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("register the material");
}

/// How many events the material's stream holds and its stored body text.
async fn material_state(sandbox: &Sandbox) -> (usize, Option<String>) {
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    let commit = TursoCommit::new(database);
    let events = commit
        .ledger()
        .load_events(id(MATERIAL))
        .await
        .expect("read the material stream");
    let body = commit
        .get(&reference(0x7112))
        .await
        .expect("read the stored body");
    (events.len(), body)
}

/// The effect of a deletion request whose event never reached the ledger.
fn unproven_deletion_effect() -> Vec<RecoveryEffect> {
    let request = DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
        schema_version: 1,
        topic_id: id(TOPIC),
        material_id: id(MATERIAL),
        material_version: 1,
        requested_by: id(OWNER),
    });
    let effects = effects_of(&[recorded(request, id(MATERIAL), 0xe1)]);
    assert_eq!(effects.len(), 1, "one deletion effect");
    effects
}

async fn make_record(stub: &Stub, effects: &[RecoveryEffect]) {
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
        .init(id(0x1815))
        .await
        .expect("initialise the record");
    if !effects.is_empty() {
        record.append(effects).await.expect("append the effects");
    }
}

// ── The binary ───────────────────────────────────────────────────────────────

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

fn cli(sandbox: &Sandbox, stub: &Stub, args: &[&str]) -> Outcome {
    let output = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
        .args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &sandbox.0)
        .env("IDEAPOT_BACKEND", "turso")
        .env("IDEAPOT_TURSO_DB_PATH", sandbox.text("ledger.db"))
        .env("CURSOR_KEY", "11".repeat(32))
        .env("IDEAPOT_BLOB_DIR", sandbox.text("blobs"))
        .env(RECOVERY_S3_ENDPOINT_ENV, stub.endpoint())
        .env(RECOVERY_S3_BUCKET_ENV, BUCKET)
        .env(RECOVERY_S3_ACCESS_KEY_ID_ENV, ACCESS_KEY)
        .env(RECOVERY_S3_SECRET_ACCESS_KEY_ENV, SECRET_KEY)
        .env(RECOVERY_S3_ALLOW_HTTP_ENV, "true")
        .env(RECOVERY_S3_PREFIX_ENV, PREFIX)
        .output()
        .expect("run ideapot-cli");
    Outcome {
        code: output.status.code().expect("exit code"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Exit 0 and the `<command>: ok ...` line of stdout.
fn ok_line(outcome: &Outcome, command: &str) -> String {
    assert_eq!(outcome.code, 0, "{command} stderr: {}", outcome.stderr);
    let prefix = format!("{command}: ok ");
    outcome
        .stdout
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` line in stdout: {}", outcome.stdout))
        .to_owned()
}

/// The exit code and the `<command>: FAIL <class>: ...` line of stderr.
fn fail_line(outcome: &Outcome, command: &str, code: i32, class: &str) -> String {
    assert_eq!(
        outcome.code, code,
        "{command} stdout: {} stderr: {}",
        outcome.stdout, outcome.stderr
    );
    let prefix = format!("{command}: FAIL {class}: ");
    outcome
        .stderr
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` line in stderr: {}", outcome.stderr))
        .to_owned()
}

fn field(line: &str, key: &str) -> String {
    let prefix = format!("{key}=");
    line.split_whitespace()
        .find_map(|token| token.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("no `{key}` in: {line}"))
        .to_owned()
}

#[tokio::test]
async fn an_unproven_deletion_request_is_counted_refused_and_settled_through_the_binary() {
    let sandbox = Sandbox::new();
    let stub = Stub::start();
    prepare_ledger(&sandbox, true).await;
    make_record(&stub, &unproven_deletion_effect()).await;
    let (events_before, body_before) = material_state(&sandbox).await;
    assert_eq!(
        (events_before, body_before.as_deref()),
        (1, Some(BODY)),
        "the material is registered and readable"
    );

    // The check against the database counts the request as pending and unproven.
    let line = ok_line(
        &cli(&sandbox, &stub, &["recovery-check", "--with-db"]),
        "recovery-check",
    );
    assert!(
        line.contains("pending=1 unproven=1"),
        "unexpected check line: {line}"
    );
    let head = field(&line, "head");

    // `--require-applied` refuses and names the unproven request.
    let detail = fail_line(
        &cli(
            &sandbox,
            &stub,
            &["recovery-check", "--with-db", "--require-applied"],
        ),
        "recovery-check",
        16,
        "unapplied",
    );
    assert!(
        detail.contains("1 deletion request(s) are unproven"),
        "unexpected detail: {detail}"
    );

    // The replay refuses before it writes or erases anything.
    let detail = fail_line(
        &cli(
            &sandbox,
            &stub,
            &["recovery-apply", "--expected-head", &head],
        ),
        "recovery-apply",
        17,
        "replay-failed",
    );
    assert!(
        detail.contains("1 deletion request(s)") && detail.contains("recovery-resolve"),
        "unexpected detail: {detail}"
    );
    assert_eq!(
        material_state(&sandbox).await,
        (events_before, body_before.clone()),
        "nothing was written and nothing was erased"
    );

    // Without a statement that the writers are stopped the request stays open.
    let detail = fail_line(
        &cli(&sandbox, &stub, &["recovery-resolve"]),
        "recovery-resolve",
        16,
        "unapplied",
    );
    assert!(
        detail.contains("accepted=0 rejected=0 unresolved=1"),
        "unexpected detail: {detail}"
    );

    // With it, the request absent from the live ledger is settled as refused.
    let line = ok_line(
        &cli(&sandbox, &stub, &["recovery-resolve", "--writers-stopped"]),
        "recovery-resolve",
    );
    assert!(
        line.ends_with("accepted=0 rejected=1 unresolved=0"),
        "unexpected resolve line: {line}"
    );

    // Now nothing is pending or unproven, and the replay leaves the text alone.
    let line = ok_line(
        &cli(
            &sandbox,
            &stub,
            &["recovery-check", "--with-db", "--require-applied"],
        ),
        "recovery-check",
    );
    assert!(
        line.contains("pending=0 unproven=0"),
        "unexpected check line: {line}"
    );
    let head = field(&line, "head");
    let line = ok_line(
        &cli(
            &sandbox,
            &stub,
            &["recovery-apply", "--expected-head", &head],
        ),
        "recovery-apply",
    );
    assert!(
        line.contains("applied=0 skipped=0 noop=1"),
        "the refused request is a noop: {line}"
    );
    assert_eq!(
        material_state(&sandbox).await,
        (events_before, body_before),
        "the refused request was not written and the text was not erased"
    );
}

#[tokio::test]
async fn a_record_without_a_deletion_request_has_nothing_unproven() {
    let sandbox = Sandbox::new();
    let stub = Stub::start();
    prepare_ledger(&sandbox, false).await;
    make_record(&stub, &[]).await;

    let line = ok_line(
        &cli(&sandbox, &stub, &["recovery-check", "--with-db"]),
        "recovery-check",
    );
    assert!(
        line.contains("pending=0 unproven=0"),
        "unexpected check line: {line}"
    );
}
