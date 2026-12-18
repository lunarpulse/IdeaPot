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

use std::{path::PathBuf, process::Command};

use ideapot_adapters::turso::{migrate, open_dev_database, TursoCommit};
use ideapot_application::{
    canonicalize,
    ports::{CommitPort, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord},
    recovery::{effects_of, RecoveryEffect},
    Actor, ActorKind, CommitBatch, ContentRef, ContentStorePort, ContentWrite, DomainEvent,
    EventHeader, LedgerReaderPort, MaterialAudience, MaterialDeletionRequested, MaterialRegistered,
    RecordedDomainEvent,
};
use ideapot_kernel::Uuid;

mod support;
use support::{make_record, recovery_env, Stub};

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

// ── The binary ───────────────────────────────────────────────────────────────

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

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
        .env("IDEAPOT_BLOB_DIR", sandbox.text("blobs"));
    recovery_env(&mut command, stub);
    let output = command.output().expect("run ideapot-cli");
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
