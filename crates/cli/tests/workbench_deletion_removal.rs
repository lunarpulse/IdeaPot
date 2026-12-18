// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Drives `ideapot-cli admin workbench` as a process against a Turso dev
//! ledger file (8.19): a `RequestMaterialDeletion` is committed, its result is
//! the same JSON on stdout as before, and the removal then runs once and
//! prints one closed-code `deletion-removal: stage=...` line on stderr. Every
//! other action prints no such line. No Docker, PostgreSQL or network beyond
//! 127.0.0.1 is involved; the recovery record is a loopback S3 stub started by
//! the test and initialised empty, so the request's `RequestAccepted` outcome
//! makes it durable and the judgment carries only `inventory-unattested`.
//!
//! The `removing` and `unreadable` stages (8.23) are driven over a file
//! material whose attachment lives in a second loopback S3 stub, the blob
//! store of the process (`IDEAPOT_BLOB_BACKEND=s3`). `ideapot-cli seed` only
//! registers Markdown, so the test writes the object into the stub, reserves
//! its key for the owner in the ledger and registers the file through
//! `admin workbench`. A stub that answers the removal of the key with a server
//! error leaves it readable (`removing`); a stub that never answers makes the
//! pass outlive the shared 20 s limit (`unreadable`, the test waits the real
//! limit out). Either way the command exits 0 with the same JSON and the
//! request stands.
//!
//! The `blob_binding_*` tests (8.30) point the same binary at a blob store that
//! is not the one the file original lives in (an empty directory, a directory
//! of unrelated files, a directory marked by another installation) and expect
//! that no absence read there confirms anything: no removal, no attestation,
//! no applied restore. The control runs the same calls against the real store
//! after `deletion-store bind`.
// The sandbox is a real temporary directory managed with std::fs.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(clippy::expect_used)]

use std::{
    path::PathBuf,
    process::Command,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use ideapot_adapters::{
    blob_backend::BLOB_BACKEND_ENV,
    s3_blob::{
        S3BlobStore, S3Settings, S3_ACCESS_KEY_ID_ENV, S3_ALLOW_HTTP_ENV, S3_BUCKET_ENV,
        S3_ENDPOINT_ENV, S3_SECRET_ACCESS_KEY_ENV,
    },
    turso::{migrate, open_dev_database, TursoCommit},
};
use ideapot_application::{
    AttachmentReservation, BlobEraserPort, BlobKey, BlobRef, BlobStoreError, BlobStoreIdentityPort,
    BlobStorePort, ContentRef, ContentStorePort, DomainEvent, LedgerReaderPort, ReservationState,
    RetentionTrackerPort,
};
use ideapot_kernel::Uuid;

mod support;
use support::{make_record, recovery_env, DeleteBehavior, Stub, ACCESS_KEY, SECRET_KEY};

const OWNER_HANDLE: &str = "removal_owner";
const BODY: &str = "# Removal body\nThe stored text of the material";
const REMOVAL_LINE: &str = "deletion-removal: stage=remaining reasons=inventory-unattested";
const BLOB_BUCKET: &str = "blob-test";
/// The `removing` line of a file whose key the blob store keeps: only its
/// removal is open besides the operator's inventory statements.
const REMOVING_LINE: &str =
    "deletion-removal: stage=removing reasons=blobs-not-removed,inventory-unattested";
/// The most the unreadable run may take beyond the shared limit: the blob
/// store's own request timeout is 30 s, so a pass that ended there and not at
/// the limit would take longer than this.
const LIMIT_MARGIN: Duration = Duration::from_secs(8);

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("ideapot-cli-workbench-removal-{}", Uuid::new_v4()));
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

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

/// The binary with the recovery record of `stub` configured and the local blob
/// directory of the sandbox.
fn cli(sandbox: &Sandbox, stub: &Stub, args: &[&str]) -> Outcome {
    cli_with(sandbox, stub, None, args)
}

/// Points `command` at the S3 blob store in `blobs`.
fn blob_env(command: &mut Command, blobs: &Stub) {
    command
        .env(BLOB_BACKEND_ENV, "s3")
        .env(S3_ENDPOINT_ENV, blobs.endpoint())
        .env(S3_BUCKET_ENV, blobs.bucket())
        .env(S3_ACCESS_KEY_ID_ENV, ACCESS_KEY)
        .env(S3_SECRET_ACCESS_KEY_ENV, SECRET_KEY)
        .env(S3_ALLOW_HTTP_ENV, "true");
}

/// The settings of a client of the S3 blob store in `blobs`.
fn blob_settings(blobs: &Stub) -> S3Settings {
    S3Settings {
        endpoint: blobs.endpoint(),
        bucket: blobs.bucket().to_owned(),
        region: "us-east-1".to_owned(),
        access_key_id: ACCESS_KEY.to_owned(),
        secret_access_key: SECRET_KEY.to_owned(),
        allow_http: true,
    }
}

/// [`cli`] with the blob store of `blobs` (S3) instead of the local directory
/// when given.
fn cli_with(sandbox: &Sandbox, stub: &Stub, blobs: Option<&Stub>, args: &[&str]) -> Outcome {
    cli_on(sandbox, stub, blobs.map_or(Store::Default, Store::S3), args)
}

/// The blob store a process of the binary is pointed at.
#[derive(Clone, Copy)]
enum Store<'a> {
    /// The local directory `blobs` of the sandbox.
    Default,
    /// The S3 blob store of a stub.
    S3(&'a Stub),
    /// Another local directory.
    Dir(&'a str),
}

/// [`cli`] on the blob store `store`.
fn cli_on(sandbox: &Sandbox, stub: &Stub, store: Store<'_>, args: &[&str]) -> Outcome {
    let blob_dir = match store {
        Store::Dir(dir) => dir.to_owned(),
        Store::Default | Store::S3(_) => sandbox.text("blobs"),
    };
    let mut command = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"));
    command
        .args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &sandbox.0)
        .env("IDEAPOT_BACKEND", "turso")
        .env("IDEAPOT_TURSO_DB_PATH", sandbox.text("ledger.db"))
        .env("CURSOR_KEY", "11".repeat(32))
        .env("IDEAPOT_BLOB_DIR", blob_dir)
        .env("REMOVAL_OWNER_PASSWORD", "removal-owner-password")
        .env("REMOVAL_SECOND_PASSWORD", "removal-second-password");
    recovery_env(&mut command, stub);
    if let Store::S3(blobs) = store {
        blob_env(&mut command, blobs);
    }
    let output = command.output().expect("run ideapot-cli");
    Outcome {
        code: output.status.code().expect("exit code"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Seeds one topic with one text material and a second, empty topic of the
/// same owner. Returns the seed command's JSON output.
fn seed_output(sandbox: &Sandbox, stub: &Stub) -> serde_json::Value {
    std::fs::write(sandbox.0.join("body.md"), BODY).expect("write body");
    let fixture = serde_json::json!({
        "schema_version": 4,
        "accounts": [
            { "handle": OWNER_HANDLE, "password_env": "REMOVAL_OWNER_PASSWORD" },
            // `seed` requires two accounts; this one is not a member of the topic.
            { "handle": "removal_second", "password_env": "REMOVAL_SECOND_PASSWORD" }
        ],
        "topics": [{
            "key": "removal-topic",
            "owner": OWNER_HANDLE,
            "title": "Removal topic",
            "purpose": "Check the removal after a request",
            "members": [],
            "related": [],
            "materials": [{
                "key": "removal-material",
                "registrant": OWNER_HANDLE,
                "title": "Removal material",
                "audience": "Topic members",
                "body_file": "body.md"
            }]
        }, {
            "key": "other-topic",
            "owner": OWNER_HANDLE,
            "title": "Other topic",
            "purpose": "A second topic that really exists",
            "members": [],
            "related": []
        }],
        "data_processing": {
            "provider": "openai",
            "model_id": "gpt-6-luna",
            "purpose": "demo",
            "store_responses": false,
            "hosted_tools": [],
            "approver": OWNER_HANDLE,
            "approved_topics": ["removal-topic"]
        }
    });
    std::fs::write(
        sandbox.0.join("fixture.json"),
        serde_json::to_vec(&fixture).expect("fixture JSON"),
    )
    .expect("write fixture");
    let seeded = cli(
        sandbox,
        stub,
        &["seed", "--fixture", &sandbox.text("fixture.json"), "--json"],
    );
    assert_eq!(seeded.code, 0, "seed stderr: {}", seeded.stderr);
    serde_json::from_str(&seeded.stdout).expect("seed JSON")
}

fn uuid_of(value: &serde_json::Value) -> Uuid {
    value
        .as_str()
        .and_then(|text| text.parse::<Uuid>().ok())
        .expect("a UUID in the seed output")
}

/// Seeds one topic with one text material and a second, empty topic of the
/// same owner. Returns the first topic, its material and the second topic.
fn seed(sandbox: &Sandbox, stub: &Stub) -> (Uuid, Uuid, Uuid) {
    let output = seed_output(sandbox, stub);
    let topic = &output["topics"][0];
    (
        uuid_of(&topic["topic_id"]),
        uuid_of(&topic["materials"][0]["material_id"]),
        uuid_of(&output["topics"][1]["topic_id"]),
    )
}

/// Writes one workbench command file and returns its path.
fn command_file(sandbox: &Sandbox, name: &str, command: &serde_json::Value) -> String {
    std::fs::write(
        sandbox.0.join(name),
        serde_json::to_vec(command).expect("command JSON"),
    )
    .expect("write command");
    sandbox.text(name)
}

fn workbench(sandbox: &Sandbox, stub: &Stub, command_path: &str) -> Outcome {
    workbench_with(sandbox, stub, None, command_path)
}

/// [`workbench`] with the S3 blob store of `blobs` when given.
fn workbench_with(
    sandbox: &Sandbox,
    stub: &Stub,
    blobs: Option<&Stub>,
    command_path: &str,
) -> Outcome {
    workbench_on(
        sandbox,
        stub,
        blobs.map_or(Store::Default, Store::S3),
        command_path,
    )
}

/// [`workbench`] on the blob store `store`.
fn workbench_on(sandbox: &Sandbox, stub: &Stub, store: Store<'_>, command_path: &str) -> Outcome {
    cli_on(
        sandbox,
        stub,
        store,
        &[
            "admin",
            "workbench",
            "--as",
            OWNER_HANDLE,
            "--command",
            command_path,
        ],
    )
}

/// The registered body reference and the id of the deletion request event
/// (if any) of the material's stream, and the stored body text.
async fn material_state(
    sandbox: &Sandbox,
    material_id: Uuid,
) -> (ContentRef, Option<Uuid>, Option<String>) {
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    let commit = TursoCommit::new(database);
    let events = commit
        .ledger()
        .load_events(material_id)
        .await
        .expect("read the material stream");
    let body = events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::MaterialRegistered(registered) => Some(registered.body.clone()),
            _ => None,
        })
        .expect("the material is registered");
    let request = events.iter().find_map(|record| match &record.event {
        DomainEvent::MaterialDeletionRequested(_) => Some(record.header.event_id),
        _ => None,
    });
    let stored = commit.get(&body).await.expect("read the stored body");
    (body, request, stored)
}

/// The stderr lines that start with `deletion-removal:`.
fn removal_lines(outcome: &Outcome) -> Vec<&str> {
    outcome
        .stderr
        .lines()
        .filter(|line| line.starts_with("deletion-removal:"))
        .collect()
}

/// A topic whose one material is a file: the object is written into `blobs`,
/// its key is reserved for the owner in the ledger (no target material) and
/// the material is registered through `admin workbench` on the S3 blob store.
/// The installation is then connected to its original store the way an
/// operator does it (`deletion-store bind --confirm-original-store`, 8.30), so
/// the removal and the status that follow read absence from a bound store.
/// Returns the topic and the material.
async fn file_material(sandbox: &Sandbox, record: &Stub, blobs: &Stub) -> (Uuid, Uuid) {
    let (topic_id, material_id, _) = file_material_blob(sandbox, record, blobs).await;
    let bound = bind_store(sandbox, record, blobs);
    assert_eq!(
        bound.code, 0,
        "bind stdout: {} stderr: {}",
        bound.stdout, bound.stderr
    );
    (topic_id, material_id)
}

/// [`file_material`] that also returns the reference of the original written
/// into `blobs`.
async fn file_material_blob(
    sandbox: &Sandbox,
    record: &Stub,
    blobs: &Stub,
) -> (Uuid, Uuid, BlobRef) {
    let output = seed_output(sandbox, record);
    let topic_id = uuid_of(&output["topics"][0]["topic_id"]);
    let owner_id = output["people"]
        .as_array()
        .expect("the people of the seed output")
        .iter()
        .find(|person| person["handle"] == OWNER_HANDLE)
        .map(|person| uuid_of(&person["account_id"]))
        .expect("the owner in the seed output");

    let mut bytes = b"%PDF-1.4\n".to_vec();
    bytes.extend_from_slice(b"the bytes of an original that need not be a readable PDF\n");
    let key = BlobKey(Uuid::new_v4());
    let store = S3BlobStore::connect(blob_settings(blobs))
        .await
        .expect("connect the blob store");
    let blob = store.put(key, bytes).await.expect("write the object");

    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    let now = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("after the epoch")
            .as_micros(),
    )
    .expect("micros fit");
    TursoCommit::new(database)
        .reserve_attachment(&AttachmentReservation {
            key,
            principal_id: owner_id,
            topic_id,
            state: ReservationState::Reserved,
            reserved_at_micros: now,
            expires_at_micros: now + 3_600_000_000,
            target_material_id: None,
        })
        .await
        .expect("reserve the key");

    let command = serde_json::json!({
        "command_id": Uuid::now_v7(),
        "topic_id": topic_id,
        "action": { "RegisterMaterial": {
            "filename": "original.pdf", "title": "File material",
            "body": "", "audience": "Topic members",
            "original_location": null, "source_revision": null,
            "authored_at_micros": null,
            "attachment": { "blob": blob, "media_type": "application/pdf" }
        }}
    });
    let command_path = command_file(sandbox, "register-file.json", &command);
    let registered = workbench_with(sandbox, record, Some(blobs), &command_path);
    assert_eq!(registered.code, 0, "stderr: {}", registered.stderr);
    let result: ideapot_wire::WorkbenchResultWire =
        serde_json::from_str(&registered.stdout).expect("stdout is the result JSON");
    (topic_id, result.target_id, blob)
}

/// The `deletion-status` process for the request of `material_id`, read after
/// the blob store of `blobs` answers normally again.
async fn status_after(
    sandbox: &Sandbox,
    record: &Stub,
    blobs: &Stub,
    topic_id: Uuid,
    material_id: Uuid,
) -> Outcome {
    let (_, request_event, _) = material_state(sandbox, material_id).await;
    let request_event = request_event.expect("the request stands in the ledger");
    blobs.set_delete(DeleteBehavior::Normal);
    cli_with(
        sandbox,
        record,
        Some(blobs),
        &[
            "deletion-status",
            "--topic",
            &topic_id.to_string(),
            "--request",
            &request_event.to_string(),
        ],
    )
}

/// Runs the checks the two stage tests share on the process that requested
/// the deletion of `material_id` and returns its one removal line: exit 0,
/// one JSON value on stdout for the material, one removal line without an id,
/// the request in the ledger, and a `deletion-status` (read after the stub is
/// set back to answering normally, see [`status_after`]) that says incomplete
/// with the texts removed and the blobs present.
async fn check_request_stands<'a>(
    sandbox: &Sandbox,
    record: &Stub,
    blobs: &Stub,
    topic_id: Uuid,
    material_id: Uuid,
    requested: &'a Outcome,
) -> &'a str {
    assert_eq!(requested.code, 0, "stderr: {}", requested.stderr);
    assert_eq!(
        requested.stdout.lines().count(),
        1,
        "stdout stays one JSON value: {}",
        requested.stdout
    );
    let result: ideapot_wire::WorkbenchResultWire =
        serde_json::from_str(&requested.stdout).expect("stdout is the result JSON");
    assert_eq!(result.target_id, material_id);
    let lines = removal_lines(requested);
    assert_eq!(lines.len(), 1, "one removal line: {}", requested.stderr);
    assert!(
        !lines[0].contains(&material_id.to_string()) && !lines[0].contains(&topic_id.to_string()),
        "the line carries closed codes only: {}",
        lines[0]
    );

    let status = status_after(sandbox, record, blobs, topic_id, material_id).await;
    assert_eq!(
        status.code, 19,
        "stdout: {} stderr: {}",
        status.stdout, status.stderr
    );
    assert!(
        status.stdout.contains("complete=false")
            && status.stdout.contains("texts=removed")
            && status.stdout.contains("blobs=present"),
        "{}",
        status.stdout
    );
    lines[0]
}

/// The deletion request of `material_id` as a process run on the S3 blob store
/// of `blobs`.
fn request_deletion(
    sandbox: &Sandbox,
    record: &Stub,
    blobs: &Stub,
    topic_id: Uuid,
    material_id: Uuid,
) -> Outcome {
    request_deletion_on(sandbox, record, Store::S3(blobs), topic_id, material_id)
}

/// The deletion request of `material_id` as a process run on the blob store
/// `store`.
fn request_deletion_on(
    sandbox: &Sandbox,
    record: &Stub,
    store: Store<'_>,
    topic_id: Uuid,
    material_id: Uuid,
) -> Outcome {
    let command = serde_json::json!({
        "command_id": Uuid::now_v7(),
        "topic_id": topic_id,
        "action": { "RequestMaterialDeletion": { "material_id": material_id } }
    });
    let command_path = command_file(sandbox, "request-file.json", &command);
    workbench_on(sandbox, record, store, &command_path)
}

async fn migrated_sandbox() -> Sandbox {
    let sandbox = Sandbox::new();
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    migrate(&database).await.expect("migrate ledger");
    drop(database);
    sandbox
}

#[tokio::test]
async fn a_removal_the_store_refuses_is_named_removing_and_the_request_stands() {
    let sandbox = migrated_sandbox().await;
    let record = Stub::start();
    make_record(&record, &[]).await;
    let blobs = Stub::start_in(BLOB_BUCKET);
    let (topic_id, material_id) = file_material(&sandbox, &record, &blobs).await;

    blobs.set_delete(DeleteBehavior::Refuse);
    let requested = request_deletion(&sandbox, &record, &blobs, topic_id, material_id);
    let line =
        check_request_stands(&sandbox, &record, &blobs, topic_id, material_id, &requested).await;
    assert_eq!(line, REMOVING_LINE);
}

/// The control of the test above: the same file material and request against
/// a blob store that removes the key is `remaining`, not `removing`, so the
/// stage there comes from the refused removal and not from the stub or the
/// fixture.
#[tokio::test]
async fn a_removal_the_store_carries_out_is_remaining_and_the_key_is_gone() {
    let sandbox = migrated_sandbox().await;
    let record = Stub::start();
    make_record(&record, &[]).await;
    let blobs = Stub::start_in(BLOB_BUCKET);
    let (topic_id, material_id) = file_material(&sandbox, &record, &blobs).await;

    let requested = request_deletion(&sandbox, &record, &blobs, topic_id, material_id);
    assert_eq!(requested.code, 0, "stderr: {}", requested.stderr);
    assert_eq!(
        removal_lines(&requested),
        [REMOVAL_LINE],
        "{}",
        requested.stderr
    );
    let status = status_after(&sandbox, &record, &blobs, topic_id, material_id).await;
    assert_eq!(
        status.code, 19,
        "stdout: {} stderr: {}",
        status.stdout, status.stderr
    );
    assert!(
        status.stdout.contains("texts=removed") && status.stdout.contains("blobs=removed"),
        "{}",
        status.stdout
    );
}

#[tokio::test]
async fn a_removal_that_never_answers_is_unreadable_after_the_limit() {
    let sandbox = migrated_sandbox().await;
    let record = Stub::start();
    make_record(&record, &[]).await;
    let blobs = Stub::start_in(BLOB_BUCKET);
    let (topic_id, material_id) = file_material(&sandbox, &record, &blobs).await;

    blobs.set_delete(DeleteBehavior::Hang);
    let started = Instant::now();
    let requested = request_deletion(&sandbox, &record, &blobs, topic_id, material_id);
    let elapsed = started.elapsed();
    assert!(
        elapsed >= ideapot_application::REMOVAL_PASS_LIMIT,
        "the pass ended by the shared limit, not early: {elapsed:?}"
    );
    assert!(
        elapsed < ideapot_application::REMOVAL_PASS_LIMIT + LIMIT_MARGIN,
        "the shared limit ended the pass, not the blob store's own timeout: {elapsed:?}"
    );
    let line =
        check_request_stands(&sandbox, &record, &blobs, topic_id, material_id, &requested).await;
    assert_eq!(line, "deletion-removal: stage=unreadable");
}

#[tokio::test]
async fn an_accepted_deletion_request_is_removed_once_and_the_stage_is_named_on_stderr() {
    let sandbox = Sandbox::new();
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    migrate(&database).await.expect("migrate ledger");
    drop(database);
    let stub = Stub::start();
    make_record(&stub, &[]).await;
    let (topic_id, material_id, _) = seed(&sandbox, &stub);
    let (_, request_before, stored_before) = material_state(&sandbox, material_id).await;
    assert_eq!(request_before, None);
    assert_eq!(stored_before.as_deref(), Some(BODY), "the text is stored");

    let command = serde_json::json!({
        "command_id": Uuid::now_v7(),
        "topic_id": topic_id,
        "action": { "RequestMaterialDeletion": { "material_id": material_id } }
    });
    let command_path = command_file(&sandbox, "request.json", &command);
    let requested = workbench(&sandbox, &stub, &command_path);
    assert_eq!(requested.code, 0, "stderr: {}", requested.stderr);
    let result: ideapot_wire::WorkbenchResultWire =
        serde_json::from_str(&requested.stdout).expect("stdout is the result JSON");
    assert_eq!(result.target_id, material_id);
    assert_eq!(
        requested.stdout.lines().count(),
        1,
        "stdout stays one JSON value: {}",
        requested.stdout
    );
    assert_eq!(
        removal_lines(&requested),
        [REMOVAL_LINE],
        "{}",
        requested.stderr
    );
    assert!(
        !requested.stderr.contains(&material_id.to_string())
            && !requested.stderr.contains(&topic_id.to_string()),
        "the line carries closed codes only: {}",
        requested.stderr
    );

    let (_, request_event, stored_after) = material_state(&sandbox, material_id).await;
    assert_eq!(stored_after, None, "the stored text is gone");
    let request_event = request_event.expect("the request stands in the ledger");

    let status = cli(
        &sandbox,
        &stub,
        &[
            "deletion-status",
            "--topic",
            &topic_id.to_string(),
            "--request",
            &request_event.to_string(),
        ],
    );
    assert_eq!(
        status.code, 19,
        "stdout: {} stderr: {}",
        status.stdout, status.stderr
    );
    assert!(
        status.stdout.contains("complete=false") && status.stdout.contains("texts=removed"),
        "{}",
        status.stdout
    );
    // The recovery record is configured and holds the request's outcome.
    assert!(
        status.stdout.contains("record=durable") && !status.stdout.contains("record-not-durable"),
        "the request's record is durable: {}",
        status.stdout
    );

    // The same command again is a replay: same JSON, and the idempotent
    // removal runs again with the same line.
    let replayed = workbench(&sandbox, &stub, &command_path);
    assert_eq!(replayed.code, 0, "stderr: {}", replayed.stderr);
    assert_eq!(replayed.stdout, requested.stdout);
    assert_eq!(
        removal_lines(&replayed),
        [REMOVAL_LINE],
        "{}",
        replayed.stderr
    );
}

#[tokio::test]
async fn another_action_prints_no_removal_line_and_removes_nothing() {
    let sandbox = Sandbox::new();
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    migrate(&database).await.expect("migrate ledger");
    drop(database);
    let stub = Stub::start();
    make_record(&stub, &[]).await;
    let (topic_id, material_id, _) = seed(&sandbox, &stub);

    let command = serde_json::json!({
        "command_id": Uuid::now_v7(),
        "topic_id": topic_id,
        "action": { "RegisterMaterial": {
            "filename": "operator.md", "title": "Operator source",
            "body": "# Operator content", "audience": "Topic members",
            "original_location": null, "source_revision": null,
            "authored_at_micros": null
        }}
    });
    let command_path = command_file(&sandbox, "register.json", &command);
    let registered = workbench(&sandbox, &stub, &command_path);
    assert_eq!(registered.code, 0, "stderr: {}", registered.stderr);
    let _: ideapot_wire::WorkbenchResultWire =
        serde_json::from_str(&registered.stdout).expect("stdout is the result JSON");
    assert!(
        !registered.stderr.contains("deletion-removal"),
        "{}",
        registered.stderr
    );
    let (_, _, stored) = material_state(&sandbox, material_id).await;
    assert_eq!(stored.as_deref(), Some(BODY), "no removal ran");
}

#[tokio::test]
async fn a_copy_command_needs_the_topic_that_holds_the_request_and_registers_nothing_otherwise() {
    let sandbox = Sandbox::new();
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    migrate(&database).await.expect("migrate ledger");
    drop(database);
    let stub = Stub::start();
    make_record(&stub, &[]).await;
    let (topic_id, material_id, other_topic_id) = seed(&sandbox, &stub);
    assert_ne!(topic_id, other_topic_id);

    let command = serde_json::json!({
        "command_id": Uuid::now_v7(),
        "topic_id": topic_id,
        "action": { "RequestMaterialDeletion": { "material_id": material_id } }
    });
    let command_path = command_file(&sandbox, "request.json", &command);
    let requested = workbench(&sandbox, &stub, &command_path);
    assert_eq!(requested.code, 0, "stderr: {}", requested.stderr);
    let (_, request_event, _) = material_state(&sandbox, material_id).await;
    let request = request_event.expect("the request stands in the ledger");

    let topic = topic_id.to_string();
    let other_topic = other_topic_id.to_string();
    let request_id = request.to_string();
    let unknown_request = Uuid::new_v4().to_string();
    let copy = |action: &str, topic: &str, request: &str| {
        let mut args = vec![
            "deletion-copy",
            action,
            "--topic",
            topic,
            "--request",
            request,
            "--kind",
            "backup",
            "--label",
            "nightly-1",
        ];
        if action == "gone" {
            args.extend(["--evidence", "operator-removed"]);
        }
        cli(&sandbox, &stub, &args)
    };

    // The request exists, but not in the other topic; and the right topic holds
    // no such request id: each is refused before anything is written.
    for action in ["register", "gone"] {
        for (topic, request, what) in [
            (&other_topic, &request_id, "another topic's id"),
            (&topic, &unknown_request, "an unknown request id"),
        ] {
            let refused = copy(action, topic, request);
            assert_eq!(
                refused.code, 11,
                "{action} with {what}: stdout: {} stderr: {}",
                refused.stdout, refused.stderr
            );
            assert!(
                refused.stderr.contains("FAIL no-such-request"),
                "{action} with {what}: {}",
                refused.stderr
            );
            assert!(refused.stdout.is_empty(), "{action} with {what}");
        }
    }

    // Nothing was registered by the refused attempts: the same label is still
    // unknown to the request.
    let none = copy("gone", &topic, &request_id);
    assert_eq!(none.code, 11, "stderr: {}", none.stderr);
    assert!(
        none.stderr.contains("FAIL no-such-copy"),
        "no copy exists yet: {}",
        none.stderr
    );

    // The topic that holds the request registers the copy.
    let registered = copy("register", &topic, &request_id);
    assert_eq!(
        registered.code, 0,
        "stdout: {} stderr: {}",
        registered.stdout, registered.stderr
    );
    assert!(
        registered
            .stdout
            .starts_with("deletion-copy: ok register request="),
        "{}",
        registered.stdout
    );
    let known = copy("gone", &topic, &request_id);
    assert_eq!(
        known.code, 0,
        "the registered copy is found: stdout: {} stderr: {}",
        known.stdout, known.stderr
    );
    assert!(
        known.stdout.starts_with("deletion-copy: ok gone request="),
        "{}",
        known.stdout
    );
}

// ── 8.30: absence is evidence only from the store the ledger is bound to ─────

/// Exit 0 and the `<command>: ok ...` line of stdout.
fn ok_line(outcome: &Outcome, command: &str) -> String {
    assert_eq!(
        outcome.code, 0,
        "{command} stdout: {} stderr: {}",
        outcome.stdout, outcome.stderr
    );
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

/// Every file of a local store directory with its bytes.
fn snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .expect("read the store directory")
        .map(|entry| {
            let entry = entry.expect("a directory entry");
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).expect("read a store file"),
            )
        })
        .collect()
}

/// `deletion-store bind --confirm-original-store` for the S3 store of `blobs`:
/// the operator states that this is the store the installation has always used.
fn bind_store(sandbox: &Sandbox, record: &Stub, blobs: &Stub) -> Outcome {
    cli_on(
        sandbox,
        record,
        Store::S3(blobs),
        &["deletion-store", "bind", "--confirm-original-store"],
    )
}

/// What the operator's commands answer for one deletion request on one store.
struct BindingCalls {
    status: Outcome,
    backup: Outcome,
    provider: Outcome,
    check: Outcome,
    apply: Outcome,
}

/// `deletion-status`, both kinds of `attest`, `recovery-check --with-db
/// --require-applied` and `recovery-apply` (at the head of a plain
/// `recovery-check`), each as a process on `store`.
fn binding_calls(
    sandbox: &Sandbox,
    record: &Stub,
    store: Store<'_>,
    topic_id: Uuid,
    request_event: Uuid,
) -> BindingCalls {
    let topic = topic_id.to_string();
    let request = request_event.to_string();
    let run = |args: &[&str]| cli_on(sandbox, record, store, args);
    let attest = |kind: &str| {
        run(&[
            "deletion-copy",
            "attest",
            "--topic",
            &topic,
            "--request",
            &request,
            "--kind",
            kind,
        ])
    };
    let status = run(&["deletion-status", "--topic", &topic, "--request", &request]);
    let backup = attest("backup");
    let provider = attest("provider");
    let head = field(
        &ok_line(&run(&["recovery-check"]), "recovery-check"),
        "head",
    );
    let check = run(&["recovery-check", "--with-db", "--require-applied"]);
    let apply = run(&["recovery-apply", "--expected-head", &head]);
    BindingCalls {
        status,
        backup,
        provider,
        check,
        apply,
    }
}

/// The deletion request of the file material is requested through a CLI that
/// is pointed at a store that is not the original's, with `prepare` putting
/// that store's directory into its state. Afterwards nothing may read as
/// removed: status names the blobs as present, both attestations are refused,
/// the restore is not applied, the real original is still readable and the
/// other directory is byte for byte what `prepare` left. The ledger stays
/// unbound.
async fn assert_wrong_store_confirms_nothing(prepare: fn(&std::path::Path)) {
    assert_wrong_store(prepare, false).await;
}

/// [`assert_wrong_store_confirms_nothing`] for an installation the operator
/// connected to its real store (`bound`) or not: the other directory is no
/// better evidence in either case, and the ledger's binding and the real
/// store's marker are what they were.
async fn assert_wrong_store(prepare: fn(&std::path::Path), bound: bool) {
    let sandbox = migrated_sandbox().await;
    let record = Stub::start();
    make_record(&record, &[]).await;
    let real = Stub::start_in(BLOB_BUCKET);
    let (topic_id, material_id, blob) = file_material_blob(&sandbox, &record, &real).await;
    if bound {
        let connected = bind_store(&sandbox, &record, &real);
        assert_eq!(
            connected.code, 0,
            "bind stdout: {} stderr: {}",
            connected.stdout, connected.stderr
        );
    }
    let binding = ledger_binding(&sandbox).await;
    assert_eq!(
        binding.is_some(),
        bound,
        "the ledger is bound only if bound"
    );
    let reader = S3BlobStore::connect(blob_settings(&real))
        .await
        .expect("connect the real store");
    let real_marker = reader.read_identity().await.expect("read the real marker");
    assert_eq!(real_marker, binding, "the real store is marked as bound");

    let other = sandbox.0.join("other-store");
    std::fs::create_dir_all(&other).expect("create the other store");
    prepare(&other);
    let before = snapshot(&other);
    let other_text = sandbox.text("other-store");
    let store = Store::Dir(&other_text);

    let requested = request_deletion_on(&sandbox, &record, store, topic_id, material_id);
    assert_eq!(
        requested.code, 0,
        "the request stands: stdout: {} stderr: {}",
        requested.stdout, requested.stderr
    );
    // The removal pass deleted the key in the other store, could not read it as
    // absent there, and says that the file is still open.
    assert_eq!(
        removal_lines(&requested),
        [REMOVING_LINE],
        "{}",
        requested.stderr
    );
    let (_, request_event, _) = material_state(&sandbox, material_id).await;
    let request_event = request_event.expect("the request stands in the ledger");

    let calls = binding_calls(&sandbox, &record, store, topic_id, request_event);
    assert_eq!(
        calls.status.code, 19,
        "stdout: {} stderr: {}",
        calls.status.stdout, calls.status.stderr
    );
    assert!(
        calls.status.stdout.contains("complete=false")
            && calls.status.stdout.contains("blobs=present")
            && calls.status.stdout.contains("blobs-not-removed")
            && !calls.status.stdout.contains("blobs=removed"),
        "{}",
        calls.status.stdout
    );
    // The restore refuses and its message points at the binding.
    let check = fail_line(&calls.check, "recovery-check", 16, "unapplied");
    assert!(check.contains("deletion-store check"), "{check}");
    let apply = fail_line(&calls.apply, "recovery-apply", 17, "replay-failed");
    assert!(apply.contains("deletion-store check"), "{apply}");
    for attest in [&calls.backup, &calls.provider] {
        let line = fail_line(attest, "deletion-copy", 21, "not-removed");
        assert!(line.contains("deletion-store check"), "{line}");
    }

    reader
        .get(&blob)
        .await
        .expect("the original is still in the real store");
    assert_eq!(
        snapshot(&other),
        before,
        "no marker or object was written, changed or removed in the other store"
    );
    assert_eq!(
        ledger_binding(&sandbox).await,
        binding,
        "no command registered, changed or dropped the ledger's binding"
    );
    assert_eq!(
        reader.read_identity().await.expect("read the real marker"),
        real_marker,
        "the real store's marker is untouched"
    );
}

#[tokio::test]
async fn blob_binding_an_empty_directory_confirms_no_removal() {
    assert_wrong_store_confirms_nothing(|_| {}).await;
}

#[tokio::test]
async fn blob_binding_an_unconnected_store_confirms_no_removal() {
    assert_wrong_store_confirms_nothing(|dir| {
        std::fs::write(
            dir.join(Uuid::new_v4().to_string()),
            b"an original of another installation",
        )
        .expect("write an unrelated object");
        std::fs::write(dir.join("notes.txt"), b"not an attachment").expect("write a stray file");
    })
    .await;
}

#[tokio::test]
async fn blob_binding_another_installations_marker_confirms_no_removal() {
    assert_wrong_store_confirms_nothing(|dir| {
        std::fs::write(
            dir.join(".ideapot-store-id"),
            format!("{}\n", Uuid::new_v4()),
        )
        .expect("write the marker of another installation");
    })
    .await;
}

/// The control of the three tests above: the same calls against the real
/// store, after the operator bound it (`deletion-store bind`, the only step
/// that does not exist before 8.30), confirm the removal: the file original is
/// gone, status names the blobs as removed, both attestations succeed and the
/// restore applies.
#[tokio::test]
async fn blob_binding_the_real_store_confirms_the_removal_after_binding() {
    let sandbox = migrated_sandbox().await;
    let record = Stub::start();
    make_record(&record, &[]).await;
    let real = Stub::start_in(BLOB_BUCKET);
    let (topic_id, material_id, blob) = file_material_blob(&sandbox, &record, &real).await;

    let bound = bind_store(&sandbox, &record, &real);
    assert_eq!(
        bound.code, 0,
        "bind stdout: {} stderr: {}",
        bound.stdout, bound.stderr
    );

    let requested = request_deletion(&sandbox, &record, &real, topic_id, material_id);
    assert_eq!(requested.code, 0, "stderr: {}", requested.stderr);
    assert_eq!(
        removal_lines(&requested),
        [REMOVAL_LINE],
        "{}",
        requested.stderr
    );
    let (_, request_event, _) = material_state(&sandbox, material_id).await;
    let request_event = request_event.expect("the request stands in the ledger");

    let calls = binding_calls(&sandbox, &record, Store::S3(&real), topic_id, request_event);
    assert_eq!(
        calls.status.code, 19,
        "stdout: {} stderr: {}",
        calls.status.stdout, calls.status.stderr
    );
    assert!(
        calls.status.stdout.contains("texts=removed")
            && calls.status.stdout.contains("blobs=removed")
            && !calls.status.stdout.contains("blobs-not-removed"),
        "{}",
        calls.status.stdout
    );
    ok_line(&calls.backup, "deletion-copy");
    ok_line(&calls.provider, "deletion-copy");
    ok_line(&calls.check, "recovery-check");
    ok_line(&calls.apply, "recovery-apply");

    let reader = S3BlobStore::connect(blob_settings(&real))
        .await
        .expect("connect the real store");
    assert!(
        matches!(reader.get(&blob).await, Err(BlobStoreError::Missing(_))),
        "the original was removed from the real store"
    );
}

/// 8.31 (S8): the loopback store lists what it holds in its version listing,
/// so the per-key proof the live plain-bucket store gives (`Integrity` while
/// the key is stored) is the one the stub gives too, and an unrelated key stays
/// clear.
#[tokio::test]
async fn blob_proof_the_loopback_store_vouches_for_a_key_only_after_its_delete() {
    let blobs = Stub::start_in(BLOB_BUCKET);
    let store = S3BlobStore::connect(blob_settings(&blobs))
        .await
        .expect("connect the loopback store");
    let key = BlobKey(Uuid::new_v4());
    let unrelated = BlobKey(Uuid::new_v4());
    assert_eq!(
        store.confirm_key_unretained(&key).await,
        Ok(()),
        "nothing stored yet"
    );

    store
        .put(key, b"%PDF-1.4\nthe stored original\n%%EOF\n".to_vec())
        .await
        .expect("put");
    assert!(
        matches!(
            store.confirm_key_unretained(&key).await,
            Err(BlobStoreError::Integrity(_))
        ),
        "the stub holds the key, so it must not prove it absent"
    );
    assert_eq!(
        store.confirm_key_unretained(&unrelated).await,
        Ok(()),
        "a key the stub does not hold stays clear"
    );

    store.delete(&key).await.expect("delete");
    assert_eq!(
        store.confirm_key_unretained(&key).await,
        Ok(()),
        "after the delete the same proof is Ok"
    );
}

// ── 8.30 part B: the bound path through the binary ───────────────────────────

const MARKER_FILE: &str = ".ideapot-store-id";

/// A directory marker that holds an id that is not any ledger's.
fn plant_foreign_marker(dir: &std::path::Path) {
    std::fs::write(dir.join(MARKER_FILE), format!("{}\n", Uuid::new_v4()))
        .expect("write the marker of another installation");
}

/// Objects of another installation and a stray file, no marker.
fn plant_unrelated_objects(dir: &std::path::Path) {
    std::fs::write(
        dir.join(Uuid::new_v4().to_string()),
        b"an original of another installation",
    )
    .expect("write an unrelated object");
    std::fs::write(dir.join("notes.txt"), b"not an attachment").expect("write a stray file");
}

/// A marker that is not a UUID and a line feed.
fn plant_unreadable_marker(dir: &std::path::Path) {
    std::fs::write(dir.join(MARKER_FILE), b"not an identity").expect("write a broken marker");
}

/// The id the ledger file is bound to.
async fn ledger_binding(sandbox: &Sandbox) -> Option<Uuid> {
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    TursoCommit::new(database)
        .blob_store_binding()
        .await
        .expect("read the binding")
}

/// A new local store directory of the sandbox, `prepare`d, as the text a
/// [`Store::Dir`] takes.
fn local_store(sandbox: &Sandbox, name: &str, prepare: fn(&std::path::Path)) -> String {
    std::fs::create_dir_all(sandbox.0.join(name)).expect("create the store directory");
    prepare(&sandbox.0.join(name));
    sandbox.text(name)
}

/// What a local store directory holds.
fn files_of(dir: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    snapshot(std::path::Path::new(dir))
}

/// The text of the marker of a local store directory.
fn marker_of(dir: &str) -> Option<String> {
    std::fs::read_to_string(std::path::Path::new(dir).join(MARKER_FILE)).ok()
}

/// `deletion-store bind` on the local directory `dir`.
fn bind_on(sandbox: &Sandbox, record: &Stub, dir: &str, confirm: bool) -> Outcome {
    let mut args = vec!["deletion-store", "bind"];
    if confirm {
        args.push("--confirm-original-store");
    }
    cli_on(sandbox, record, Store::Dir(dir), &args)
}

/// `deletion-store check` on `store`.
fn check_on(sandbox: &Sandbox, record: &Stub, store: Store<'_>) -> Outcome {
    cli_on(sandbox, record, store, &["deletion-store", "check"])
}

/// A migrated ledger and a recovery record, nothing else.
async fn bare_installation() -> (Sandbox, Stub) {
    let sandbox = migrated_sandbox().await;
    let record = Stub::start();
    make_record(&record, &[]).await;
    (sandbox, record)
}

/// A `deletion-store bind` that is refused with exit `code` and `class`, and
/// leaves the store directory and the ledger's binding exactly as they were.
async fn assert_bind_refused(
    sandbox: &Sandbox,
    record: &Stub,
    dir: &str,
    confirm: bool,
    code: i32,
    class: &str,
) {
    let files = files_of(dir);
    let binding = ledger_binding(sandbox).await;
    let refused = bind_on(sandbox, record, dir, confirm);
    fail_line(&refused, "deletion-store", code, class);
    assert!(refused.stdout.is_empty(), "{}", refused.stdout);
    assert_eq!(files_of(dir), files, "{class}: the store was written");
    assert_eq!(
        ledger_binding(sandbox).await,
        binding,
        "{class}: the ledger's binding changed"
    );
}

/// An installation bound to a fresh empty local store; returns its id and the
/// store directory.
async fn bound_to_a_local_store(sandbox: &Sandbox, record: &Stub, name: &str) -> (String, String) {
    let dir = local_store(sandbox, name, |_| {});
    let bound = ok_line(&bind_on(sandbox, record, &dir, false), "deletion-store");
    let id = field(&bound, "store");
    assert_eq!(
        ledger_binding(sandbox).await.map(|bound| bound.to_string()),
        Some(id.clone()),
        "the ledger took the id the command printed"
    );
    assert_eq!(
        marker_of(&dir),
        Some(format!("{id}\n")),
        "the marker holds it"
    );
    (id, dir)
}

/// An installation that was bound to its real store is not satisfied by a
/// directory with no marker, whatever it holds, nor by another id's marker:
/// nothing reads as removed, the real object stays, and neither the ledger's
/// binding nor either store's marker changes.
#[tokio::test]
async fn blob_binding_a_bound_ledger_refuses_an_empty_store_without_a_marker() {
    assert_wrong_store(|_| {}, true).await;
}

#[tokio::test]
async fn blob_binding_a_bound_ledger_refuses_a_store_without_a_marker_that_holds_files() {
    assert_wrong_store(plant_unrelated_objects, true).await;
}

#[tokio::test]
async fn blob_binding_a_bound_ledger_refuses_a_store_marked_by_another_id() {
    assert_wrong_store(plant_foreign_marker, true).await;
}

/// The binding is the ledger's and the marker the store's: a second process
/// sees both, the removal and every statement proceed against the right store,
/// and the restore (`recovery-apply`) leaves the binding valid.
#[tokio::test]
async fn blob_binding_stays_valid_in_a_second_process_and_after_recovery_apply() {
    let sandbox = migrated_sandbox().await;
    let record = Stub::start();
    make_record(&record, &[]).await;
    let real = Stub::start_in(BLOB_BUCKET);
    let (topic_id, material_id) = file_material(&sandbox, &record, &real).await;
    let id = ledger_binding(&sandbox)
        .await
        .expect("the harness bound the ledger");
    let reader = S3BlobStore::connect(blob_settings(&real))
        .await
        .expect("connect the real store");
    assert_eq!(reader.read_identity().await, Ok(Some(id)));

    let probed = ok_line(
        &check_on(&sandbox, &record, Store::S3(&real)),
        "deletion-store",
    );
    assert_eq!(field(&probed, "state"), "bound", "{probed}");

    let requested = request_deletion(&sandbox, &record, &real, topic_id, material_id);
    assert_eq!(requested.code, 0, "stderr: {}", requested.stderr);
    assert_eq!(
        removal_lines(&requested),
        [REMOVAL_LINE],
        "{}",
        requested.stderr
    );
    let (_, request_event, _) = material_state(&sandbox, material_id).await;
    let request_event = request_event.expect("the request stands in the ledger");
    let calls = binding_calls(&sandbox, &record, Store::S3(&real), topic_id, request_event);
    assert!(
        calls.status.stdout.contains("blobs=removed"),
        "{}",
        calls.status.stdout
    );
    ok_line(&calls.backup, "deletion-copy");
    ok_line(&calls.provider, "deletion-copy");
    ok_line(&calls.check, "recovery-check");
    ok_line(&calls.apply, "recovery-apply");

    // After the restore: the same binding, the same marker, the same verdict.
    let probed = ok_line(
        &check_on(&sandbox, &record, Store::S3(&real)),
        "deletion-store",
    );
    assert_eq!(field(&probed, "state"), "bound", "{probed}");
    assert_eq!(ledger_binding(&sandbox).await, Some(id));
    assert_eq!(reader.read_identity().await, Ok(Some(id)));
    let status = cli_on(
        &sandbox,
        &record,
        Store::S3(&real),
        &[
            "deletion-status",
            "--topic",
            &topic_id.to_string(),
            "--request",
            &request_event.to_string(),
        ],
    );
    assert!(
        status.stdout.contains("texts=removed")
            && status.stdout.contains("blobs=removed")
            && !status.stdout.contains("blobs-not-removed"),
        "stdout: {} stderr: {}",
        status.stdout,
        status.stderr
    );
}

/// A fresh ledger and an empty store are bound with one id on both sides; the
/// second bind, with or without the confirmation, is idempotent.
#[tokio::test]
async fn blob_binding_bind_writes_both_sides_and_a_second_bind_changes_nothing() {
    let (sandbox, record) = bare_installation().await;
    assert_eq!(ledger_binding(&sandbox).await, None);
    let (id, dir) = bound_to_a_local_store(&sandbox, &record, "store-a").await;

    let files = files_of(&dir);
    assert_eq!(files.len(), 1, "the marker is the only file: {files:?}");
    for confirm in [false, true] {
        let again = ok_line(&bind_on(&sandbox, &record, &dir, confirm), "deletion-store");
        assert_eq!(field(&again, "store"), id, "confirm={confirm}");
        assert_eq!(files_of(&dir), files, "confirm={confirm}");
        assert_eq!(
            ledger_binding(&sandbox)
                .await
                .map(|bound| bound.to_string()),
            Some(id.clone()),
            "confirm={confirm}"
        );
    }
    let probed = ok_line(
        &check_on(&sandbox, &record, Store::Dir(&dir)),
        "deletion-store",
    );
    assert_eq!(field(&probed, "state"), "bound", "{probed}");
}

/// Objects without a marker are the operator's to vouch for: refused without
/// `--confirm-original-store`, bound with it, the objects untouched.
#[tokio::test]
async fn blob_binding_bind_needs_the_confirmation_for_a_store_that_holds_objects() {
    let (sandbox, record) = bare_installation().await;
    let dir = local_store(&sandbox, "store-a", plant_unrelated_objects);
    assert_bind_refused(&sandbox, &record, &dir, false, 22, "needs-confirmation").await;
    assert_eq!(marker_of(&dir), None);

    let objects = files_of(&dir);
    let bound = ok_line(&bind_on(&sandbox, &record, &dir, true), "deletion-store");
    let id = field(&bound, "store");
    assert_eq!(marker_of(&dir), Some(format!("{id}\n")));
    let mut expected = objects;
    expected.insert(MARKER_FILE.to_owned(), format!("{id}\n").into_bytes());
    assert_eq!(files_of(&dir), expected, "only the marker was added");
    assert_eq!(
        ledger_binding(&sandbox)
            .await
            .map(|bound| bound.to_string()),
        Some(id)
    );
}

/// A store marked by another installation is refused for an unbound ledger,
/// unless the operator confirms, which adopts that id (marker bytes untouched).
#[tokio::test]
async fn blob_binding_bind_refuses_a_foreign_marker_unless_the_operator_adopts_it() {
    let (sandbox, record) = bare_installation().await;
    let dir = local_store(&sandbox, "store-a", plant_foreign_marker);
    assert_bind_refused(&sandbox, &record, &dir, false, 22, "foreign-marker").await;

    let marker = marker_of(&dir).expect("the foreign marker");
    let files = files_of(&dir);
    let bound = ok_line(&bind_on(&sandbox, &record, &dir, true), "deletion-store");
    assert_eq!(format!("{}\n", field(&bound, "store")), marker);
    assert_eq!(files_of(&dir), files, "the store was not written");
    assert_eq!(
        ledger_binding(&sandbox)
            .await
            .map(|bound| format!("{bound}\n")),
        Some(marker),
        "the ledger adopted the id of the marker"
    );
}

/// A bound ledger never takes a different id: a store marked by another id is
/// refused with or without the confirmation, and neither side changes.
#[tokio::test]
async fn blob_binding_bind_never_gives_a_bound_ledger_another_id() {
    let (sandbox, record) = bare_installation().await;
    let (id, first) = bound_to_a_local_store(&sandbox, &record, "store-a").await;
    let second = local_store(&sandbox, "store-b", plant_foreign_marker);
    for confirm in [false, true] {
        assert_bind_refused(&sandbox, &record, &second, confirm, 22, "ledger-bound").await;
    }
    assert_eq!(marker_of(&first), Some(format!("{id}\n")));
    assert_eq!(
        ledger_binding(&sandbox)
            .await
            .map(|bound| bound.to_string()),
        Some(id)
    );
}

/// An empty store is never the original store of a bound ledger, whatever the
/// operator states; it gains no marker.
#[tokio::test]
async fn blob_binding_bind_refuses_an_empty_store_for_a_bound_ledger() {
    let (sandbox, record) = bare_installation().await;
    bound_to_a_local_store(&sandbox, &record, "store-a").await;
    let empty = local_store(&sandbox, "store-b", |_| {});
    for confirm in [false, true] {
        assert_bind_refused(&sandbox, &record, &empty, confirm, 22, "empty-store").await;
    }
    assert!(files_of(&empty).is_empty(), "the empty store stays empty");
}

/// A bound ledger and a store that holds objects without a marker (a restored
/// bucket copy that lost it): re-marked with the ledger's id, and only with
/// the confirmation.
#[tokio::test]
async fn blob_binding_bind_re_marks_the_original_store_of_a_bound_ledger_only_when_confirmed() {
    let (sandbox, record) = bare_installation().await;
    let (id, _) = bound_to_a_local_store(&sandbox, &record, "store-a").await;
    let copy = local_store(&sandbox, "store-b", plant_unrelated_objects);
    assert_bind_refused(&sandbox, &record, &copy, false, 22, "needs-confirmation").await;

    let objects = files_of(&copy);
    let bound = ok_line(&bind_on(&sandbox, &record, &copy, true), "deletion-store");
    assert_eq!(field(&bound, "store"), id, "the ledger's id, not a new one");
    assert_eq!(marker_of(&copy), Some(format!("{id}\n")));
    let mut expected = objects;
    expected.insert(MARKER_FILE.to_owned(), format!("{id}\n").into_bytes());
    assert_eq!(files_of(&copy), expected);
}

/// A marker nobody can vouch for is not an identity: the bind cannot tell the
/// store's state, so it is `unavailable` (exit 15), not one of the exit 22
/// classes, and writes nothing.
#[tokio::test]
async fn blob_binding_bind_with_a_broken_marker_writes_nothing() {
    let (sandbox, record) = bare_installation().await;
    let dir = local_store(&sandbox, "store-a", plant_unreadable_marker);
    for confirm in [false, true] {
        assert_bind_refused(&sandbox, &record, &dir, confirm, 15, "unavailable").await;
    }
}

/// `deletion-store check` is the read-only probe: `ok` only for the store the
/// ledger is bound to, a closed class and exit 22 for the others, and no
/// state of any of them creates or changes a marker or the binding.
#[tokio::test]
async fn blob_binding_check_names_each_state_and_writes_nothing() {
    let (sandbox, record) = bare_installation().await;
    let marked = local_store(&sandbox, "marked", plant_foreign_marker);
    let empty = local_store(&sandbox, "empty", |_| {});
    let broken = local_store(&sandbox, "broken", plant_unreadable_marker);
    let others = [&marked, &empty, &broken];
    let before: Vec<_> = others.iter().map(|dir| files_of(dir)).collect();

    // An unbound ledger vouches for no store, one marked by another id included.
    for dir in [&marked, &empty] {
        let outcome = check_on(&sandbox, &record, Store::Dir(dir));
        fail_line(&outcome, "deletion-store", 22, "unbound");
    }
    assert_eq!(ledger_binding(&sandbox).await, None, "check binds nothing");

    let (_, bound) = bound_to_a_local_store(&sandbox, &record, "bound").await;
    let probed = ok_line(
        &check_on(&sandbox, &record, Store::Dir(&bound)),
        "deletion-store",
    );
    assert_eq!(field(&probed, "state"), "bound", "{probed}");

    fail_line(
        &check_on(&sandbox, &record, Store::Dir(&marked)),
        "deletion-store",
        22,
        "mismatch",
    );
    fail_line(
        &check_on(&sandbox, &record, Store::Dir(&empty)),
        "deletion-store",
        22,
        "unbound",
    );
    fail_line(
        &check_on(&sandbox, &record, Store::Dir(&broken)),
        "deletion-store",
        22,
        "unreadable",
    );
    let after: Vec<_> = others.iter().map(|dir| files_of(dir)).collect();
    assert_eq!(after, before, "check wrote nothing into any store");
}
