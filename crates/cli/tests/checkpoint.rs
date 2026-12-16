// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Drives the `ideapot-cli checkpoint` commands as processes against a real
//! Turso ledger file, isolated directories and a temporary bare Git remote.
//! No credential is involved: the signing key is a synthetic seed file.
// Sandboxes are real temporary directories managed with std::fs.
#![allow(clippy::disallowed_methods)]
#![allow(clippy::expect_used)]

use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use ideapot_adapters::turso::{migrate, open_dev_database, TursoCommit};
use ideapot_application::{
    canonicalize,
    checkpoint::{SignedStreamCheckpoint, StreamCheckpoint},
    ports::{CommitPort, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord},
    CommentAdded, CommentVisibility, CommitBatch, DomainEvent, RecordedDomainEvent,
};
use ideapot_kernel::{
    canonical::Hash,
    hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader},
    Decimal, Uuid,
};

const LEDGER: &str = "00000000-0000-0000-0000-00000000a001";
const DAY: &str = "2026-12-16";

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("ideapot-cli-checkpoint-{}", Uuid::new_v4()));
        std::fs::create_dir_all(path.join("records")).expect("sandbox");
        Self(path)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn text(&self, name: &str) -> String {
        self.path(name).to_str().expect("utf-8 path").to_owned()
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

fn cli(sandbox: &Sandbox, args: &[&str], envs: &[(&str, String)]) -> Outcome {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"));
    command
        .arg("checkpoint")
        .args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &sandbox.0);
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().expect("run ideapot-cli");
    Outcome {
        code: output.status.code().expect("exit code"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn db_env(sandbox: &Sandbox) -> Vec<(&'static str, String)> {
    vec![
        ("IDEAPOT_BACKEND", "turso".to_owned()),
        ("IDEAPOT_TURSO_DB_PATH", sandbox.text("ledger.db")),
    ]
}

fn event(stream: Uuid, identity: u128) -> RecordedDomainEvent {
    let domain = DomainEvent::CommentAdded(CommentAdded {
        comment_id: identity as u64,
        author_id: "synthetic".into(),
        body: "synthetic body".into(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(identity),
            causation_id: Uuid::from_u128(0xca),
            correlation_id: Uuid::from_u128(0xca),
            actor: Actor {
                kind: ActorKind::Human,
                id: "synthetic".into(),
            },
            recorded_at: 1,
            stream_id: stream,
            payload: canonicalize(&domain),
        },
        event: domain,
    }
}

fn batch(stream: Uuid, expected: u64, identity: u128) -> (CommitBatch, Hash) {
    let recorded = event(stream, identity);
    let hash = event_hash(&genesis_prev_hash(), &recorded.header);
    let batch = CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: stream,
            version: expected,
        }],
        events: vec![recorded],
        content_writes: vec![],
        attachment_writes: vec![],
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: Uuid::from_u128(1),
                command_type: "CheckpointCli".into(),
                scope_marker: stream.to_string(),
                key: Uuid::from_u128(identity + 0x1000),
            },
            request_digest: [3; 32],
            result_bytes: vec![1],
        },
    };
    (batch, hash)
}

/// A migrated ledger holding one event on each of two streams (positions 1, 2).
/// Returns the first stream's id and its chain-end hash.
async fn ledger(sandbox: &Sandbox) -> (Uuid, Hash) {
    let database = open_dev_database(&sandbox.text("ledger.db"))
        .await
        .expect("open ledger");
    migrate(&database).await.expect("migrate ledger");
    let commit = TursoCommit::new(database);
    let (a, b) = (Uuid::from_u128(0xa), Uuid::from_u128(0xb));
    let (first, first_hash) = batch(a, 0, 1);
    let (second, _) = batch(b, 0, 2);
    commit.commit(first).await.expect("first commit");
    commit.commit(second).await.expect("second commit");
    (a, first_hash)
}

fn write_key(sandbox: &Sandbox, name: &str, seed: u8, mode: u32) -> String {
    let path = sandbox.path(name);
    std::fs::write(&path, [seed; 32]).expect("key file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).expect("key mode");
    sandbox.text(name)
}

fn expect_ok(outcome: &Outcome) {
    assert_eq!(outcome.code, 0, "stderr: {}", outcome.stderr);
}

/// Key, trust directory and a signed checkpoint cut at `cutoff`.
async fn signed(sandbox: &Sandbox, cutoff: &str, out: &str) {
    signed_on(sandbox, cutoff, out, DAY).await;
}

async fn signed_on(sandbox: &Sandbox, cutoff: &str, out: &str, day: &str) {
    let key = write_key(sandbox, "operator.key", 0x51, 0o600);
    if !sandbox.path("trust").exists() {
        std::fs::create_dir_all(sandbox.path("trust")).expect("trust dir");
        let public = cli(
            sandbox,
            &[
                "public-key",
                "--key-file",
                &key,
                "--out",
                &sandbox.text("operator.pub"),
            ],
            &[],
        );
        expect_ok(&public);
        let key_id = public
            .stdout
            .split("key_id=")
            .nth(1)
            .expect("key id")
            .trim();
        std::fs::rename(
            sandbox.path("operator.pub"),
            sandbox.path("trust").join(format!("{key_id}.pub")),
        )
        .expect("install public key");
    }
    if !sandbox.path("ledger.db").exists() {
        ledger(sandbox).await;
    }
    let unsigned = format!("{out}.unsigned");
    expect_ok(&cli(
        sandbox,
        &[
            "prepare",
            "--ledger-id",
            LEDGER,
            "--day",
            day,
            "--cutoff",
            cutoff,
            "--out",
            &sandbox.text(&unsigned),
        ],
        &db_env(sandbox),
    ));
    expect_ok(&cli(
        sandbox,
        &[
            "sign",
            "--input",
            &sandbox.text(&unsigned),
            "--key-file",
            &key,
            "--out",
            &sandbox.text(out),
        ],
        &[],
    ));
}

fn verify(sandbox: &Sandbox, file: &str, ledger_id: &str) -> Outcome {
    cli(
        sandbox,
        &[
            "verify",
            "--input",
            file,
            "--ledger-id",
            ledger_id,
            "--trust-dir",
            &sandbox.text("trust"),
        ],
        &[],
    )
}

fn store_config(sandbox: &Sandbox, root: &str) -> String {
    std::fs::write(
        sandbox.path("store.conf"),
        format!("kind=directory\nledger_id={LEDGER}\npath={root}\n"),
    )
    .expect("store config");
    sandbox.text("store.conf")
}

/// A directory store whose root exists: stores are provisioned, never implied.
fn directory_store(sandbox: &Sandbox, root: &str) -> String {
    if !Path::new(root).exists() {
        std::fs::create_dir_all(root).expect("store root");
    }
    store_config(sandbox, root)
}

/// The UTC day a signed file is for.
fn day_of(file: &str) -> String {
    let text = std::fs::read_to_string(file).expect("signed file");
    let at = text.find("\"day\":\"").expect("day field") + "\"day\":\"".len();
    text[at..at + 10].to_owned()
}

/// Publishes on the file's own day (noon UTC), the normal daily case.
fn publish(sandbox: &Sandbox, file: &str, store: &str) -> Outcome {
    publish_at(sandbox, file, store, &format!("{}T12:00:00Z", day_of(file)))
}

/// Publishes with the debug-build clock placed at `now`.
fn publish_at(sandbox: &Sandbox, file: &str, store: &str, now: &str) -> Outcome {
    publish_into(sandbox, file, store, &sandbox.text("records"), now)
}

fn publish_into(sandbox: &Sandbox, file: &str, store: &str, records: &str, now: &str) -> Outcome {
    cli(
        sandbox,
        &[
            "publish",
            "--input",
            file,
            "--ledger-id",
            LEDGER,
            "--trust-dir",
            &sandbox.text("trust"),
            "--store-config",
            store,
            "--record-dir",
            records,
        ],
        &[("IDEAPOT_CHECKPOINT_TEST_NOW", now.to_owned())],
    )
}

fn record(sandbox: &Sandbox) -> PathBuf {
    sandbox
        .path("records")
        .join(LEDGER)
        .join(format!("{DAY}.json"))
}

#[tokio::test]
async fn export_sign_verify_and_publish_agree_with_the_stored_tail() {
    let sandbox = Sandbox::new();
    let (stream, tail) = ledger(&sandbox).await;
    signed(&sandbox, "1", "signed.json").await;

    let unsigned = std::fs::read(sandbox.path("signed.json.unsigned")).expect("unsigned file");
    let checkpoint = StreamCheckpoint::decode(&unsigned).expect("unsigned decodes");
    assert_eq!(checkpoint.cutoff(), 1);
    assert_eq!(
        checkpoint.streams().len(),
        1,
        "the later stream is not in the past boundary"
    );
    assert_eq!(checkpoint.streams()[0].stream_id, stream);
    assert_eq!(checkpoint.streams()[0].version, 1);
    assert_eq!(checkpoint.streams()[0].tail, *tail.as_bytes());

    // Verification needs no database and no server: only the file and trust.
    let ok = verify(&sandbox, &sandbox.text("signed.json"), LEDGER);
    expect_ok(&ok);
    assert!(ok.stdout.contains("cutoff=1") && ok.stdout.contains("streams=1"));

    let store_root = sandbox.text("store");
    let store = directory_store(&sandbox, &store_root);
    let first = publish(&sandbox, &sandbox.text("signed.json"), &store);
    expect_ok(&first);
    assert!(first.stdout.contains("published refs/tags/checkpoint-v1/"));
    let receipt = std::fs::read(record(&sandbox)).expect("publication record");
    let stored = std::fs::read(
        sandbox
            .path("store")
            .join(LEDGER)
            .join(DAY)
            .join("checkpoint.json"),
    )
    .expect("stored copy");
    assert_eq!(
        stored,
        std::fs::read(sandbox.path("signed.json")).expect("signed")
    );
    // The stored copy verifies from the store itself, as a second system would.
    expect_ok(&verify(
        &sandbox,
        sandbox
            .path("store")
            .join(LEDGER)
            .join(DAY)
            .join("checkpoint.json")
            .to_str()
            .expect("path"),
        LEDGER,
    ));

    // The same publication again confirms the slot but never rewrites the record.
    let again = publish(&sandbox, &sandbox.text("signed.json"), &store);
    expect_ok(&again);
    assert_eq!(std::fs::read(record(&sandbox)).expect("record"), receipt);
}

#[tokio::test]
async fn export_refuses_bad_boundaries_and_missing_databases_without_leaving_files() {
    let sandbox = Sandbox::new();
    ledger(&sandbox).await;
    for cutoff in ["99", "0x1", "-1"] {
        let out = sandbox.text(&format!("bad-{}.json", cutoff.trim_start_matches('-')));
        let outcome = cli(
            &sandbox,
            &[
                "prepare",
                "--ledger-id",
                LEDGER,
                "--day",
                DAY,
                "--cutoff",
                cutoff,
                "--out",
                &out,
            ],
            &db_env(&sandbox),
        );
        assert_ne!(outcome.code, 0, "cutoff {cutoff}");
        assert!(!Path::new(&out).exists(), "no output for cutoff {cutoff}");
    }
    let empty = sandbox.text("empty.json");
    expect_ok(&cli(
        &sandbox,
        &[
            "prepare",
            "--ledger-id",
            LEDGER,
            "--day",
            DAY,
            "--cutoff",
            "0",
            "--out",
            &empty,
        ],
        &db_env(&sandbox),
    ));
    let list =
        StreamCheckpoint::decode(&std::fs::read(&empty).expect("empty file")).expect("decode");
    assert!(
        list.streams().is_empty(),
        "cutoff 0 is an empty, verifiable list"
    );

    let env = vec![
        ("IDEAPOT_BACKEND", "turso".to_owned()),
        ("IDEAPOT_TURSO_DB_PATH", sandbox.text("missing.db")),
    ];
    let out = sandbox.text("missing.json");
    let outcome = cli(
        &sandbox,
        &[
            "prepare",
            "--ledger-id",
            LEDGER,
            "--day",
            DAY,
            "--out",
            &out,
        ],
        &env,
    );
    assert_ne!(outcome.code, 0);
    assert!(
        !sandbox.path("missing.db").exists(),
        "prepare must not create a database"
    );
    assert!(!Path::new(&out).exists());

    let unknown = cli(
        &sandbox,
        &[
            "prepare",
            "--ledger-id",
            LEDGER,
            "--day",
            DAY,
            "--out",
            &out,
        ],
        &[("IDEAPOT_BACKEND", "sqlite".to_owned())],
    );
    assert_eq!(unknown.code, 2, "an unknown backend value is a usage error");
}

#[tokio::test]
async fn verify_rejects_changed_files_other_ledgers_and_untrusted_keys() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    let file = std::fs::read_to_string(sandbox.path("signed.json")).expect("signed");
    expect_ok(&verify(&sandbox, &sandbox.text("signed.json"), LEDGER));

    let tail_start = file.find("\"tail\":\"").expect("tail") + "\"tail\":\"".len();
    let mut bit = file.clone();
    let flipped = if &file[tail_start..=tail_start] == "0" {
        "1"
    } else {
        "0"
    };
    bit.replace_range(tail_start..=tail_start, flipped);
    let changed = [
        ("tail bit", bit),
        ("day", file.replace(DAY, "2026-12-17")),
        (
            "format",
            file.replace("stream-checkpoint.v1", "stream-checkpoint.v2"),
        ),
        (
            "extra field",
            file.replacen("\"cutoff\"", "\"payload\":\"x\",\"cutoff\"", 1),
        ),
    ];
    for (name, content) in changed {
        std::fs::write(sandbox.path("changed.json"), &content).expect("changed file");
        let outcome = verify(&sandbox, &sandbox.text("changed.json"), LEDGER);
        assert_ne!(outcome.code, 0, "{name}");
        assert!(
            !outcome.stdout.contains("ok") && !outcome.stderr.contains("payload"),
            "{name}: nothing from the file is echoed"
        );
    }
    let other_ledger = "00000000-0000-0000-0000-00000000a002";
    assert_ne!(
        verify(&sandbox, &sandbox.text("signed.json"), other_ledger).code,
        0
    );

    // A trust directory without the signing key proves nothing, whatever the file says.
    std::fs::create_dir_all(sandbox.path("empty-trust")).expect("empty trust");
    let untrusted = cli(
        &sandbox,
        &[
            "verify",
            "--input",
            &sandbox.text("signed.json"),
            "--ledger-id",
            LEDGER,
            "--trust-dir",
            &sandbox.text("empty-trust"),
        ],
        &[],
    );
    assert_ne!(untrusted.code, 0);
}

#[tokio::test]
async fn signing_key_must_be_a_private_regular_file_and_never_appears_in_output() {
    let sandbox = Sandbox::new();
    ledger(&sandbox).await;
    let unsigned = sandbox.text("unsigned.json");
    expect_ok(&cli(
        &sandbox,
        &[
            "prepare",
            "--ledger-id",
            LEDGER,
            "--day",
            DAY,
            "--out",
            &unsigned,
        ],
        &db_env(&sandbox),
    ));
    let open_key = write_key(&sandbox, "open.key", 0x61, 0o644);
    let refused = cli(
        &sandbox,
        &[
            "sign",
            "--input",
            &unsigned,
            "--key-file",
            &open_key,
            "--out",
            &sandbox.text("o.json"),
        ],
        &[],
    );
    assert_ne!(refused.code, 0);
    assert!(!sandbox.path("o.json").exists());

    let private = write_key(&sandbox, "private.key", 0x62, 0o600);
    std::os::unix::fs::symlink(&private, sandbox.path("link.key")).expect("symlink");
    let linked = cli(
        &sandbox,
        &[
            "sign",
            "--input",
            &unsigned,
            "--key-file",
            &sandbox.text("link.key"),
            "--out",
            &sandbox.text("l.json"),
        ],
        &[],
    );
    assert_ne!(linked.code, 0, "a link to the key is refused");

    let signed = cli(
        &sandbox,
        &[
            "sign",
            "--input",
            &unsigned,
            "--key-file",
            &private,
            "--out",
            &sandbox.text("s.json"),
        ],
        &[],
    );
    expect_ok(&signed);
    let seed_hex = "62".repeat(32);
    assert!(!signed.stdout.contains(&seed_hex) && !signed.stderr.contains(&seed_hex));
    // Output is create-only: a different result for the same path is refused.
    let other = write_key(&sandbox, "other.key", 0x63, 0o600);
    let clash = cli(
        &sandbox,
        &[
            "sign",
            "--input",
            &unsigned,
            "--key-file",
            &other,
            "--out",
            &sandbox.text("s.json"),
        ],
        &[],
    );
    assert_ne!(clash.code, 0);
    let kept = std::fs::read_to_string(sandbox.path("s.json")).expect("kept");
    SignedStreamCheckpoint::decode(kept.as_bytes()).expect("still the first signature");
}

#[tokio::test]
async fn an_unreachable_store_records_nothing_and_the_same_file_resumes() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    // A regular file where the store root should be: the store cannot answer.
    std::fs::write(sandbox.path("blocked"), b"x").expect("blocker");
    let broken = directory_store(&sandbox, &sandbox.text("blocked"));
    let failed = publish(&sandbox, &sandbox.text("signed.json"), &broken);
    assert_eq!(failed.code, 3, "stderr: {}", failed.stderr);
    assert!(failed.stderr.contains("unverified") && !failed.stdout.contains("published"));
    assert!(
        !record(&sandbox).exists(),
        "a failure is never recorded as success"
    );

    let working = directory_store(&sandbox, &sandbox.text("store"));
    expect_ok(&publish(&sandbox, &sandbox.text("signed.json"), &working));
    assert!(record(&sandbox).exists());
}

#[tokio::test]
async fn a_different_file_for_a_taken_slot_never_replaces_it() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "first.json").await;
    signed(&sandbox, "1", "second.json").await;
    let store = directory_store(&sandbox, &sandbox.text("store"));
    expect_ok(&publish(&sandbox, &sandbox.text("first.json"), &store));
    let record_before = std::fs::read(record(&sandbox)).expect("record");

    let clash = publish(&sandbox, &sandbox.text("second.json"), &store);
    assert_eq!(clash.code, 4, "stderr: {}", clash.stderr);
    let slot = sandbox
        .path("store")
        .join(LEDGER)
        .join(DAY)
        .join("checkpoint.json");
    assert_eq!(
        std::fs::read(slot).expect("slot"),
        std::fs::read(sandbox.path("first.json")).expect("first")
    );
    assert_eq!(
        std::fs::read(record(&sandbox)).expect("record"),
        record_before
    );
}

fn git(dir: &Path, args: &[&str]) -> Outcome {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run git");
    Outcome {
        code: output.status.code().expect("git exit"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

#[tokio::test]
async fn git_remote_publication_is_create_only_and_confirmed_by_a_fresh_fetch() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "first.json").await;
    signed(&sandbox, "1", "second.json").await;
    let remote = sandbox.path("remote.git");
    std::fs::create_dir_all(&remote).expect("remote dir");
    assert_eq!(git(&remote, &["init", "--bare", "-q"]).code, 0);
    std::fs::write(
        sandbox.path("git.conf"),
        format!(
            "kind=git\nledger_id={LEDGER}\nremote={}\n",
            remote.display()
        ),
    )
    .expect("store config");
    let store = sandbox.text("git.conf");

    // A remote that rejects the push: nothing is recorded, then the same file resumes.
    let hook = remote.join("hooks").join("pre-receive");
    std::fs::create_dir_all(remote.join("hooks")).expect("hooks dir");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").expect("hook");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("hook mode");
    let rejected = publish(&sandbox, &sandbox.text("first.json"), &store);
    assert_eq!(rejected.code, 3, "stderr: {}", rejected.stderr);
    assert!(!record(&sandbox).exists());
    std::fs::remove_file(&hook).expect("remove hook");

    expect_ok(&publish(&sandbox, &sandbox.text("first.json"), &store));
    let reference = format!("refs/tags/checkpoint-v1/{LEDGER}/{DAY}");
    let shown = git(&remote, &["show", &format!("{reference}:checkpoint.json")]);
    assert_eq!(shown.code, 0);
    assert_eq!(
        shown.stdout,
        std::fs::read_to_string(sandbox.path("first.json")).expect("first")
    );
    let oid = git(&remote, &["rev-parse", &reference]).stdout;
    assert_eq!(
        git(&remote, &["rev-list", "--count", &reference])
            .stdout
            .trim(),
        "1"
    );

    let receipt = std::fs::read_to_string(record(&sandbox)).expect("record");
    assert!(
        receipt.contains(oid.trim()),
        "the record names the fetched commit"
    );
    expect_ok(&publish(&sandbox, &sandbox.text("first.json"), &store));
    assert_eq!(
        std::fs::read_to_string(record(&sandbox)).expect("record"),
        receipt
    );

    // Another file for the same slot cannot move the ref.
    let clash = publish(&sandbox, &sandbox.text("second.json"), &store);
    assert_eq!(clash.code, 4, "stderr: {}", clash.stderr);
    assert_eq!(git(&remote, &["rev-parse", &reference]).stdout, oid);
}

#[tokio::test]
async fn store_config_refuses_token_urls_and_unknown_keys() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    for config in [
        format!("kind=git\nledger_id={LEDGER}\nremote=https://user:token@example.invalid/r.git\n"),
        format!("kind=git\nledger_id={LEDGER}\nremote=git@example.invalid:o/r.git\nrefspec=+x:y\n"),
        "kind=git\nledger_id=00000000-0000-0000-0000-00000000a002\nremote=git@example.invalid:o/r.git\n".to_owned(),
    ] {
        std::fs::write(sandbox.path("bad.conf"), config).expect("config");
        let outcome = publish(&sandbox, &sandbox.text("signed.json"), &sandbox.text("bad.conf"));
        assert_eq!(outcome.code, 1, "stderr: {}", outcome.stderr);
        assert!(!record(&sandbox).exists());
        assert!(!outcome.stderr.contains("token"), "credentials are never echoed");
    }
}

fn record_for(sandbox: &Sandbox, day: &str) -> PathBuf {
    sandbox
        .path("records")
        .join(LEDGER)
        .join(format!("{day}.json"))
}

fn marker_for(sandbox: &Sandbox, day: &str) -> PathBuf {
    sandbox
        .path("records")
        .join(LEDGER)
        .join(format!("{day}.expired.json"))
}

fn slot_file(sandbox: &Sandbox, day: &str) -> PathBuf {
    sandbox
        .path("store")
        .join(LEDGER)
        .join(day)
        .join("checkpoint.json")
}

/// Dry-run places the clock with `--as-of`; apply can only use the clock, which
/// the debug build lets the test place through its environment.
fn prune(sandbox: &Sandbox, store: &str, now: &str, apply: bool) -> Outcome {
    let records = sandbox.text("records");
    let mut args = vec![
        "prune",
        "--ledger-id",
        LEDGER,
        "--store-config",
        store,
        "--record-dir",
        &records,
    ];
    let mut envs = Vec::new();
    if apply {
        args.push("--apply");
        envs.push(("IDEAPOT_CHECKPOINT_TEST_NOW", now.to_owned()));
    } else {
        args.extend(["--as-of", now]);
    }
    cli(sandbox, &args, &envs)
}

/// Publishes each day on its own day, so a receipt's verified time is that day at noon.
async fn publish_days(sandbox: &Sandbox, store: &str, days: &[&str]) {
    for day in days {
        let out = format!("{day}.json");
        signed_on(sandbox, "2", &out, day).await;
        expect_ok(&publish(sandbox, &sandbox.text(&out), store));
    }
}

#[tokio::test]
async fn expiry_removes_only_slots_a_year_after_their_verified_publication() {
    let sandbox = Sandbox::new();
    let store = directory_store(&sandbox, &sandbox.text("store"));
    publish_days(
        &sandbox,
        &store,
        &["2026-12-14", "2026-12-15", "2026-12-16"],
    )
    .await;

    let early = prune(&sandbox, &store, "2027-12-14T11:59:59Z", true);
    expect_ok(&early);
    assert!(
        early
            .stdout
            .contains("expired=0 removed=0 absent=0 already=0 kept=3"),
        "{}",
        early.stdout
    );

    // Dry-run names the slot and the key's keep-until, and changes nothing.
    let dry = prune(&sandbox, &store, "2027-12-15T11:59:59Z", false);
    expect_ok(&dry);
    assert!(dry.stdout.contains("dry-run expired=1"), "{}", dry.stdout);
    assert!(
        dry.stdout.contains("keep-until 2027-12-16T12:00:00Z"),
        "{}",
        dry.stdout
    );
    assert!(slot_file(&sandbox, "2026-12-14").exists());
    assert!(!marker_for(&sandbox, "2026-12-14").exists());

    let applied = prune(&sandbox, &store, "2027-12-15T11:59:59Z", true);
    expect_ok(&applied);
    assert!(
        applied
            .stdout
            .contains("apply expired=1 removed=1 absent=0 already=0 kept=2"),
        "{}",
        applied.stdout
    );
    assert!(!slot_file(&sandbox, "2026-12-14").exists());
    assert!(
        slot_file(&sandbox, "2026-12-15").exists() && slot_file(&sandbox, "2026-12-16").exists()
    );
    assert!(
        record_for(&sandbox, "2026-12-14").exists(),
        "the receipt outlives its slot"
    );
    assert!(marker_for(&sandbox, "2026-12-14").exists());

    // The exact moment of expiry counts. The first slot is reported as already
    // done, not as a removal of this run; the remaining file still verifies.
    let second = prune(&sandbox, &store, "2027-12-15T12:00:00Z", true);
    expect_ok(&second);
    assert!(
        second
            .stdout
            .contains("apply expired=2 removed=1 absent=0 already=1 kept=1"),
        "{}",
        second.stdout
    );
    assert!(!slot_file(&sandbox, "2026-12-15").exists());
    expect_ok(&verify(
        &sandbox,
        slot_file(&sandbox, "2026-12-16").to_str().expect("path"),
        LEDGER,
    ));
    let again = prune(&sandbox, &store, "2027-12-15T12:00:00Z", true);
    expect_ok(&again);
    assert!(
        again
            .stdout
            .contains("expired=2 removed=0 absent=0 already=2 kept=1"),
        "{}",
        again.stdout
    );
    assert!(slot_file(&sandbox, "2026-12-16").exists());
}

#[tokio::test]
async fn a_slot_already_gone_is_reported_as_absent_not_as_a_removal() {
    let sandbox = Sandbox::new();
    let store = directory_store(&sandbox, &sandbox.text("store"));
    publish_days(&sandbox, &store, &["2026-12-14"]).await;
    std::fs::remove_file(slot_file(&sandbox, "2026-12-14")).expect("slot gone elsewhere");
    let outcome = prune(&sandbox, &store, "2027-12-14T12:00:00Z", true);
    expect_ok(&outcome);
    assert!(
        outcome.stdout.contains("removed=0 absent=1 already=0"),
        "{}",
        outcome.stdout
    );
    assert!(marker_for(&sandbox, "2026-12-14").exists());
}

#[tokio::test]
async fn the_clock_cannot_be_placed_for_an_apply_run() {
    let sandbox = Sandbox::new();
    let store = directory_store(&sandbox, &sandbox.text("store"));
    publish_days(&sandbox, &store, &["2026-12-14"]).await;
    let records = sandbox.text("records");
    let outcome = cli(
        &sandbox,
        &[
            "prune",
            "--ledger-id",
            LEDGER,
            "--store-config",
            &store,
            "--record-dir",
            &records,
            "--as-of",
            "2099-01-01T00:00:00Z",
            "--apply",
        ],
        &[],
    );
    assert_eq!(outcome.code, 2, "stderr: {}", outcome.stderr);
    assert!(slot_file(&sandbox, "2026-12-14").exists());
}

#[tokio::test]
async fn expiry_never_removes_on_unreachable_store_mismatch_or_damaged_record() {
    let sandbox = Sandbox::new();
    let store = directory_store(&sandbox, &sandbox.text("store"));
    publish_days(&sandbox, &store, &["2026-12-14"]).await;
    let marker = marker_for(&sandbox, "2026-12-14");
    let far = "2030-01-01T00:00:00Z";

    std::fs::write(sandbox.path("blocked"), b"x").expect("blocker");
    let broken = directory_store(&sandbox, &sandbox.text("blocked"));
    assert_eq!(prune(&sandbox, &broken, far, true).code, 3);
    assert!(!marker.exists());

    // A store root that is not there is unreachable, never "the slot is gone".
    let missing = store_config(&sandbox, &sandbox.text("no-such-store"));
    assert_eq!(prune(&sandbox, &missing, far, true).code, 3);
    assert!(!sandbox.path("no-such-store").exists() && !marker.exists());

    let working = directory_store(&sandbox, &sandbox.text("store"));
    let original = std::fs::read(slot_file(&sandbox, "2026-12-14")).expect("slot");
    std::fs::write(slot_file(&sandbox, "2026-12-14"), b"replaced").expect("tamper");
    assert_eq!(prune(&sandbox, &working, far, true).code, 4);
    assert_eq!(
        std::fs::read(slot_file(&sandbox, "2026-12-14")).expect("slot"),
        b"replaced"
    );
    assert!(!marker.exists());
    std::fs::write(slot_file(&sandbox, "2026-12-14"), &original).expect("restore");

    // A receipt that is valid on its own but describes another checkpoint than
    // the one in the store removes nothing.
    let receipt = std::fs::read_to_string(record_for(&sandbox, "2026-12-14")).expect("record");
    std::fs::write(
        record_for(&sandbox, "2026-12-14"),
        receipt.replace("\"cutoff\":2", "\"cutoff\":1"),
    )
    .expect("edit cutoff");
    assert_eq!(prune(&sandbox, &working, far, true).code, 4);
    assert!(slot_file(&sandbox, "2026-12-14").exists() && !marker.exists());
    std::fs::write(record_for(&sandbox, "2026-12-14"), &receipt).expect("restore record");

    std::fs::write(record_for(&sandbox, "2026-12-15"), b"not json").expect("damage");
    assert_eq!(prune(&sandbox, &working, far, true).code, 4);
    assert!(slot_file(&sandbox, "2026-12-14").exists() && !marker.exists());
    std::fs::remove_file(record_for(&sandbox, "2026-12-15")).expect("remove damage");

    // A damaged expiry observation is an incident, not something to skip.
    std::fs::write(&marker, b"{}").expect("damaged marker");
    assert_eq!(prune(&sandbox, &working, far, true).code, 4);

    // A wrong timestamp is a usage problem, not a removal; so is a missing record root.
    std::fs::remove_file(&marker).expect("remove marker");
    assert_eq!(prune(&sandbox, &working, "tomorrow", false).code, 2);
    let outcome = cli(
        &sandbox,
        &[
            "prune",
            "--ledger-id",
            LEDGER,
            "--store-config",
            &working,
            "--record-dir",
            &sandbox.text("no-records"),
        ],
        &[],
    );
    assert_eq!(outcome.code, 1, "stderr: {}", outcome.stderr);
}

#[tokio::test]
async fn git_expiry_deletes_only_the_expired_slot_ref() {
    let sandbox = Sandbox::new();
    let remote = sandbox.path("remote.git");
    std::fs::create_dir_all(&remote).expect("remote dir");
    assert_eq!(git(&remote, &["init", "--bare", "-q"]).code, 0);
    std::fs::write(
        sandbox.path("git.conf"),
        format!(
            "kind=git\nledger_id={LEDGER}\nremote={}\n",
            remote.display()
        ),
    )
    .expect("store config");
    let store = sandbox.text("git.conf");
    publish_days(&sandbox, &store, &["2026-12-14", "2026-12-15"]).await;
    let first = format!("refs/tags/checkpoint-v1/{LEDGER}/2026-12-14");
    let second = format!("refs/tags/checkpoint-v1/{LEDGER}/2026-12-15");
    let second_oid = git(&remote, &["rev-parse", &second])
        .stdout
        .trim()
        .to_owned();
    assert_eq!(git(&remote, &["tag", "unrelated", &second_oid]).code, 0);

    expect_ok(&prune(&sandbox, &store, "2027-12-14T12:00:00Z", false));
    assert_eq!(
        git(&remote, &["rev-parse", "--verify", &first]).code,
        0,
        "dry-run keeps the ref"
    );

    let applied = prune(&sandbox, &store, "2027-12-14T12:00:00Z", true);
    expect_ok(&applied);
    assert_ne!(git(&remote, &["rev-parse", "--verify", &first]).code, 0);
    assert_eq!(
        git(&remote, &["rev-parse", &second]).stdout.trim(),
        second_oid
    );
    assert_eq!(
        git(&remote, &["rev-parse", "unrelated"]).stdout.trim(),
        second_oid
    );
}

#[tokio::test]
async fn only_todays_slot_is_created_and_a_past_slot_is_only_reconciled() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    let file = sandbox.text("signed.json");
    let store = directory_store(&sandbox, &sandbox.text("store"));
    let slot_dir = sandbox.path("store").join(LEDGER);

    let future = publish_at(&sandbox, &file, &store, "2026-12-15T12:00:00Z");
    assert_eq!(future.code, 1, "stderr: {}", future.stderr);
    let missed = publish_at(&sandbox, &file, &store, "2026-12-17T12:00:00Z");
    assert_eq!(missed.code, 1, "stderr: {}", missed.stderr);
    assert!(
        !slot_dir.exists() && !record(&sandbox).exists(),
        "neither a future nor a missed day creates a slot or a record"
    );

    expect_ok(&publish(&sandbox, &file, &store));
    // The record is lost; a later run finds the exact file in the slot and
    // records the verification at its real, later time.
    std::fs::remove_file(record(&sandbox)).expect("lose the record");
    let late = publish_at(&sandbox, &file, &store, "2026-12-18T12:00:00Z");
    expect_ok(&late);
    assert!(
        late.stdout.contains("verified_at_utc=2026-12-18T12:00:00Z"),
        "{}",
        late.stdout
    );
    // The persisted record is what is reported afterwards, not a new timestamp.
    let again = publish_at(&sandbox, &file, &store, "2026-12-19T12:00:00Z");
    expect_ok(&again);
    assert!(
        again
            .stdout
            .contains("verified_at_utc=2026-12-18T12:00:00Z")
            && again.stdout.contains("already recorded"),
        "{}",
        again.stdout
    );
}

#[tokio::test]
async fn a_recorded_slot_missing_from_the_store_is_a_conflict_not_an_outage() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    let file = sandbox.text("signed.json");
    let store = directory_store(&sandbox, &sandbox.text("store"));
    expect_ok(&publish(&sandbox, &file, &store));
    let slot = slot_file(&sandbox, DAY);
    let original = std::fs::read(&slot).expect("slot");

    std::fs::remove_file(&slot).expect("slot removed");
    let gone = publish(&sandbox, &file, &store);
    assert_eq!(gone.code, 4, "stderr: {}", gone.stderr);
    assert!(!slot.exists(), "a recorded slot is never published again");

    std::fs::write(&slot, original).expect("restore slot");
    std::fs::write(sandbox.path("blocked"), b"x").expect("blocker");
    let broken = directory_store(&sandbox, &sandbox.text("blocked"));
    assert_eq!(publish(&sandbox, &file, &broken).code, 3);
}

#[tokio::test]
async fn a_publication_record_is_trusted_only_as_a_whole() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    let file = sandbox.text("signed.json");
    let store = directory_store(&sandbox, &sandbox.text("store"));
    expect_ok(&publish(&sandbox, &file, &store));
    let original = std::fs::read_to_string(record(&sandbox)).expect("record");

    // (change, whether the record is invalid on its own so prune refuses it too)
    let changes = [
        ("\"cutoff\":2", "\"cutoff\":3", false),
        ("/2026-12-16\"", "/2026-12-15\"", true),
        ("T12:00:00Z", "T00:00:00Z", false),
        ("2026-12-16T12:00:00Z", "2026-12-15T12:00:00Z", true),
        ("\"remote_oid\":\"", "\"remote_oid\":\"x", true),
        ("\"cutoff\"", "\"extra\":1,\"cutoff\"", true),
        (LEDGER, "00000000-0000-0000-0000-00000000a002", true),
    ];
    for (from, to, invalid_alone) in changes {
        assert!(original.contains(from), "fixture lacks {from}");
        std::fs::write(record(&sandbox), original.replacen(from, to, 1)).expect("edit record");
        let outcome = publish(&sandbox, &file, &store);
        // An earlier time on the same day is a valid, merely different,
        // verification time; every other edit disagrees with the file, the
        // ledger or the record itself.
        if from == "T12:00:00Z" {
            expect_ok(&outcome);
            continue;
        }
        assert_eq!(outcome.code, 4, "{from} -> {to}: {}", outcome.stderr);
        if invalid_alone {
            assert_eq!(
                prune(&sandbox, &store, "2026-12-16T12:00:00Z", false).code,
                4,
                "{from} -> {to}"
            );
        }
    }
    std::fs::write(record(&sandbox), &original).expect("restore record");
    expect_ok(&publish(&sandbox, &file, &store));
}

#[tokio::test]
async fn record_and_store_roots_must_be_provisioned_before_anything_is_published() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    let file = sandbox.text("signed.json");
    let store = directory_store(&sandbox, &sandbox.text("store"));

    let outcome = publish_into(
        &sandbox,
        &file,
        &store,
        &sandbox.text("no-records"),
        "2026-12-16T12:00:00Z",
    );
    assert_eq!(outcome.code, 1, "stderr: {}", outcome.stderr);
    assert!(
        !sandbox.path("no-records").exists() && !sandbox.path("store").join(LEDGER).exists(),
        "nothing is pushed when the record could not be kept"
    );

    let unprovisioned = store_config(&sandbox, &sandbox.text("no-store"));
    assert_eq!(publish(&sandbox, &file, &unprovisioned).code, 3);
    assert!(
        !sandbox.path("no-store").exists(),
        "no store root is created"
    );
    assert!(!record(&sandbox).exists());
}

fn trusted_key_id(sandbox: &Sandbox) -> String {
    std::fs::read_dir(sandbox.path("trust"))
        .expect("trust dir")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .find_map(|name| name.strip_suffix(".pub").map(str::to_owned))
        .expect("an installed key")
}

#[tokio::test]
async fn window_files_must_belong_to_an_installed_key_and_not_be_inverted() {
    let sandbox = Sandbox::new();
    signed(&sandbox, "2", "signed.json").await;
    let file = sandbox.text("signed.json");
    let id = trusted_key_id(&sandbox);
    let window = |name: &str, text: &str| {
        std::fs::write(sandbox.path("trust").join(name), text).expect("window file");
    };
    expect_ok(&verify(&sandbox, &file, LEDGER));

    let stranger = format!("{}.window", "ff".repeat(32));
    window(&stranger, "from=2026-01-01\n");
    assert_eq!(
        verify(&sandbox, &file, LEDGER).code,
        1,
        "no such key installed"
    );
    std::fs::remove_file(sandbox.path("trust").join(&stranger)).expect("remove");

    window("NOT-A-FINGERPRINT.window", "from=2026-01-01\n");
    assert_eq!(verify(&sandbox, &file, LEDGER).code, 1);
    std::fs::remove_file(sandbox.path("trust").join("NOT-A-FINGERPRINT.window")).expect("remove");

    window(&format!("{id}.window"), "from=2026-12-31\nto=2026-01-01\n");
    assert_eq!(verify(&sandbox, &file, LEDGER).code, 1, "inverted range");
    window(&format!("{id}.window"), "from=2026-01-01\nto=2026-12-31\n");
    expect_ok(&verify(&sandbox, &file, LEDGER));
}

#[tokio::test]
async fn rotated_keys_verify_only_inside_their_window_and_only_while_trusted() {
    let sandbox = Sandbox::new();
    ledger(&sandbox).await;
    std::fs::create_dir_all(sandbox.path("trust")).expect("trust dir");
    let old_key = write_key(&sandbox, "old.key", 0x51, 0o600);
    let new_key = write_key(&sandbox, "new.key", 0x52, 0o600);
    let mut ids = Vec::new();
    for (key, name) in [(&old_key, "old.pub"), (&new_key, "new.pub")] {
        let public = cli(
            &sandbox,
            &[
                "public-key",
                "--key-file",
                key,
                "--out",
                &sandbox.text(name),
            ],
            &[],
        );
        expect_ok(&public);
        let id = public
            .stdout
            .split("key_id=")
            .nth(1)
            .expect("id")
            .trim()
            .to_owned();
        std::fs::rename(
            sandbox.path(name),
            sandbox.path("trust").join(format!("{id}.pub")),
        )
        .expect("install key");
        ids.push(id);
    }
    let window = |id: &str, text: &str| {
        std::fs::write(sandbox.path("trust").join(format!("{id}.window")), text)
            .expect("window file");
    };
    window(&ids[0], "from=2026-01-01\nto=2026-12-16\n");
    window(&ids[1], "from=2026-12-17\n");

    let sign_day = |day: &str, key: &str, out: &str| {
        let unsigned = sandbox.text(&format!("{out}.unsigned"));
        expect_ok(&cli(
            &sandbox,
            &[
                "prepare",
                "--ledger-id",
                LEDGER,
                "--day",
                day,
                "--out",
                &unsigned,
            ],
            &db_env(&sandbox),
        ));
        expect_ok(&cli(
            &sandbox,
            &[
                "sign",
                "--input",
                &unsigned,
                "--key-file",
                key,
                "--out",
                &sandbox.text(out),
            ],
            &[],
        ));
        sandbox.text(out)
    };
    let old_last = sign_day("2026-12-16", &old_key, "old-last.json");
    let new_first = sign_day("2026-12-17", &new_key, "new-first.json");
    let old_late = sign_day("2026-12-17", &old_key, "old-late.json");
    let new_early = sign_day("2026-12-16", &new_key, "new-early.json");

    expect_ok(&verify(&sandbox, &old_last, LEDGER));
    expect_ok(&verify(&sandbox, &new_first, LEDGER));
    assert_ne!(
        verify(&sandbox, &old_late, LEDGER).code,
        0,
        "a retired key cannot sign new days"
    );
    assert_ne!(
        verify(&sandbox, &new_early, LEDGER).code,
        0,
        "a new key cannot back-date"
    );

    // Dropping the old public key too early would orphan its still-retained files.
    std::fs::remove_file(sandbox.path("trust").join(format!("{}.pub", ids[0]))).expect("drop");
    assert_ne!(verify(&sandbox, &old_last, LEDGER).code, 0);
}
