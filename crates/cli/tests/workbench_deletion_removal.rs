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
//! The `removing` stage for a file whose key stays in the store the operator's
//! blob settings point away from is not driven here: `ideapot-cli seed` only
//! registers Markdown, and registering a file needs an upload reservation made
//! by the server. That stage is covered by the `removal_line` unit tests, the
//! application tests of `retry_removal` and `e2e/deletion-audit-flow.spec.ts`.
// The sandbox is a real temporary directory managed with std::fs.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(clippy::expect_used)]

use std::{path::PathBuf, process::Command};

use ideapot_adapters::turso::{migrate, open_dev_database, TursoCommit};
use ideapot_application::{ContentRef, ContentStorePort, DomainEvent, LedgerReaderPort};
use ideapot_kernel::Uuid;

mod support;
use support::{make_record, recovery_env, Stub};

const OWNER_HANDLE: &str = "removal_owner";
const BODY: &str = "# Removal body\nThe stored text of the material";
const REMOVAL_LINE: &str = "deletion-removal: stage=remaining reasons=inventory-unattested";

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

/// The binary with the recovery record of `stub` configured.
fn cli(sandbox: &Sandbox, stub: &Stub, args: &[&str]) -> Outcome {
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
    let output = command.output().expect("run ideapot-cli");
    Outcome {
        code: output.status.code().expect("exit code"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Seeds one topic with one text material and a second, empty topic of the
/// same owner. Returns the first topic, its material and the second topic.
fn seed(sandbox: &Sandbox, stub: &Stub) -> (Uuid, Uuid, Uuid) {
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
    let output: serde_json::Value = serde_json::from_str(&seeded.stdout).expect("seed JSON");
    let uuid = |value: &serde_json::Value| {
        value
            .as_str()
            .and_then(|text| text.parse::<Uuid>().ok())
            .expect("a UUID in the seed output")
    };
    let topic = &output["topics"][0];
    (
        uuid(&topic["topic_id"]),
        uuid(&topic["materials"][0]["material_id"]),
        uuid(&output["topics"][1]["topic_id"]),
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
    cli(
        sandbox,
        stub,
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
