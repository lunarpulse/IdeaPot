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
    AttachmentReservation, BlobKey, BlobStorePort, ContentRef, ContentStorePort, DomainEvent,
    LedgerReaderPort, ReservationState,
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
    let mut command = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"));
    command
        .args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &sandbox.0)
        .env("IDEAPOT_BACKEND", "turso")
        .env("IDEAPOT_TURSO_DB_PATH", sandbox.text("ledger.db"))
        .env("CURSOR_KEY", "11".repeat(32))
        .env("IDEAPOT_BLOB_DIR", sandbox.text("blobs"))
        .env("REMOVAL_OWNER_PASSWORD", "removal-owner-password")
        .env("REMOVAL_SECOND_PASSWORD", "removal-second-password");
    recovery_env(&mut command, stub);
    if let Some(blobs) = blobs {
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
    cli_with(
        sandbox,
        stub,
        blobs,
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
/// Returns the topic and the material.
async fn file_material(sandbox: &Sandbox, record: &Stub, blobs: &Stub) -> (Uuid, Uuid) {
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
    (topic_id, result.target_id)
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
    let command = serde_json::json!({
        "command_id": Uuid::now_v7(),
        "topic_id": topic_id,
        "action": { "RequestMaterialDeletion": { "material_id": material_id } }
    });
    let command_path = command_file(sandbox, "request-file.json", &command);
    workbench_with(sandbox, record, Some(blobs), &command_path)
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
