// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Exercises the CLI seed contract against PostgreSQL.

use serde::{Deserialize, Serialize};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{path::PathBuf, process::Command, str::FromStr};
use testcontainers_modules::{postgres::Postgres, testcontainers::runners::AsyncRunner};

const CURSOR_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const OWNER_PASSWORD: &str = "seed-rerun-owner-password";
const OBSERVER_PASSWORD: &str = "seed-rerun-observer-password";

#[derive(Deserialize, Serialize)]
struct SeedFixture {
    schema_version: u32,
    accounts: Vec<SeedAccount>,
    topics: Vec<SeedTopic>,
    data_processing: SeedDataProcessing,
}

#[derive(Deserialize, Serialize)]
struct SeedAccount {
    handle: String,
    password_env: String,
}

#[derive(Deserialize, Serialize)]
struct SeedTopic {
    key: String,
    owner: String,
    title: String,
    purpose: String,
    members: Vec<String>,
    related: Vec<SeedRelatedMember>,
    #[serde(default)]
    materials: Vec<SeedMaterial>,
}

#[derive(Deserialize, Serialize)]
struct SeedMaterial {
    key: String,
    registrant: String,
    title: String,
    audience: String,
    body_file: String,
}

#[derive(Deserialize, Serialize)]
struct SeedRelatedMember {
    handle: String,
    reason: String,
}

#[derive(Deserialize, Serialize)]
struct SeedDataProcessing {
    provider: String,
    model_id: String,
    purpose: String,
    store_responses: bool,
    hosted_tools: Vec<String>,
    approver: String,
    approved_topics: Vec<String>,
}

#[derive(Deserialize)]
struct SeedOutput {
    schema_version: u32,
    people: Vec<SeedPersonResult>,
    topics: Vec<SeedTopicResult>,
    data_processing: SeedApprovalResult,
}

#[derive(Deserialize)]
struct SeedPersonResult {
    handle: String,
    account_id: ideapot_kernel::Uuid,
}

#[derive(Deserialize)]
struct SeedTopicResult {
    topic_id: ideapot_kernel::Uuid,
    members: Vec<ideapot_kernel::Uuid>,
    related: Vec<ideapot_kernel::Uuid>,
    materials: Vec<SeedMaterialResult>,
}

#[derive(Deserialize)]
struct SeedMaterialResult {
    key: String,
    material_id: ideapot_kernel::Uuid,
    cursor: String,
}

#[derive(Deserialize)]
struct SeedApprovalResult {
    approved_topic_ids: Vec<ideapot_kernel::Uuid>,
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn seed_rerun_emits_identical_json_and_preserves_existing_accounts() {
    let mut _container = None;
    let base_url = if let Ok(url) = std::env::var("DATABASE_URL") {
        url
    } else {
        let started = Postgres::default()
            .start()
            .await
            .expect("postgres container failed to start");
        let port = started
            .get_host_port_ipv4(5432)
            .await
            .expect("postgres port not exposed");
        _container = Some(started);
        format!("postgres://postgres:postgres@localhost:{port}/postgres")
    };
    let options = PgConnectOptions::from_str(&base_url).expect("valid PostgreSQL URL");
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .expect("PostgreSQL admin connection");
    let nonce = ideapot_kernel::Uuid::now_v7().simple().to_string();
    let database_name = format!("ideapot_seed_{}_{}", std::process::id(), nonce);
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{database_name}\""
    )))
    .execute(&admin_pool)
    .await
    .expect("create throwaway database");
    let database_url = with_database(&base_url, &database_name);
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.database(&database_name))
        .await
        .expect("throwaway database pool");
    ideapot_adapters::pg::migrate::migrate(&pool)
        .await
        .expect("migrations");
    let fixture_source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../e2e/fixtures/tracer.json");
    let mut fixture_json: SeedFixture = serde_json::from_slice(
        &tokio::fs::read(&fixture_source)
            .await
            .expect("read fixture"),
    )
    .expect("fixture JSON");
    let reason = "Observer contributes direct experience of this topic";
    fixture_json.topics[0].members = vec!["tracer_observer".to_owned()];
    fixture_json.topics[0].related = vec![SeedRelatedMember {
        handle: "tracer_observer".to_owned(),
        reason: reason.to_owned(),
    }];
    let body_name = format!("ideapot-seed-material-{nonce}.md");
    let body_path = std::env::temp_dir().join(&body_name);
    tokio::fs::write(&body_path, b"# Seed material\nOriginal body")
        .await
        .expect("write material body");
    fixture_json.topics[0].materials = vec![SeedMaterial {
        key: "seed-plan".to_owned(),
        registrant: "tracer_observer".to_owned(),
        title: "Seed plan".to_owned(),
        audience: "Topic members".to_owned(),
        body_file: body_name,
    }];
    let fixture = std::env::temp_dir().join(format!("ideapot-seed-populated-{nonce}.json"));
    tokio::fs::write(
        &fixture,
        serde_json::to_vec(&fixture_json).expect("serialize populated fixture"),
    )
    .await
    .expect("write populated fixture");
    let invalid_body_name = format!("ideapot-seed-invalid-{nonce}.md");
    let invalid_body_path = std::env::temp_dir().join(&invalid_body_name);
    tokio::fs::write(&invalid_body_path, [0xff, 0xfe])
        .await
        .expect("write non-UTF-8 body");
    for case in [
        "v3",
        "missing",
        "non-utf8",
        "duplicate",
        "unknown",
        "nonmember",
    ] {
        let mut invalid = serde_json::to_value(&fixture_json).unwrap();
        match case {
            "v3" => invalid["schema_version"] = serde_json::json!(3),
            "missing" => {
                invalid["topics"][0]["materials"][0]["body_file"] =
                    serde_json::json!(format!("missing-{nonce}.md"));
            }
            "non-utf8" => {
                invalid["topics"][0]["materials"][0]["body_file"] =
                    serde_json::json!(invalid_body_name);
            }
            "duplicate" => {
                let duplicate = invalid["topics"][0]["materials"][0].clone();
                invalid["topics"][0]["materials"]
                    .as_array_mut()
                    .unwrap()
                    .push(duplicate);
            }
            "unknown" => {
                invalid["topics"][0]["materials"][0]["registrant"] =
                    serde_json::json!("unknown-registrant");
            }
            "nonmember" => {
                invalid["accounts"]
                    .as_array_mut()
                    .unwrap()
                    .push(serde_json::json!({
                        "handle": "outside-registrant",
                        "password_env": "TRACER_OBSERVER_PASSWORD"
                    }));
                invalid["topics"][0]["materials"][0]["registrant"] =
                    serde_json::json!("outside-registrant");
            }
            _ => unreachable!(),
        }
        tokio::fs::write(&fixture, serde_json::to_vec(&invalid).unwrap())
            .await
            .unwrap();
        let failure = seed_command(&database_url, &fixture);
        assert!(!failure.status.success(), "{case} must fail");
        assert!(
            failure.stdout.is_empty(),
            "{case} must not emit success JSON"
        );
        let message = String::from_utf8_lossy(&failure.stderr);
        if case == "v3" {
            assert!(
                message.contains("unsupported fixture schema_version 3 (expected 4)"),
                "{message}"
            );
        } else {
            assert!(
                message.contains(&fixture_json.topics[0].key),
                "{case}: {message}"
            );
            assert!(message.contains("seed-plan"), "{case}: {message}");
            let expected = match case {
                "missing" | "non-utf8" => "cannot read body_file",
                "duplicate" => "duplicate material key",
                "unknown" => "unknown registrant",
                "nonmember" => "must be the topic owner or a listed member",
                _ => unreachable!(),
            };
            assert!(message.contains(expected), "{case}: {message}");
        }
        for table in ["accounts", "events"] {
            let count: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(count, 0, "{case} must not write {table}");
        }
    }
    tokio::fs::remove_file(&invalid_body_path).await.unwrap();
    tokio::fs::write(&fixture, serde_json::to_vec(&fixture_json).unwrap())
        .await
        .unwrap();
    let first = run_seed(&database_url, &fixture);
    let output: SeedOutput = serde_json::from_slice(&first).expect("seed JSON");
    assert_eq!(output.schema_version, 4);
    let owner_id = output
        .people
        .iter()
        .find(|person| person.handle == "tracer_owner")
        .expect("owner account")
        .account_id;
    let observer_id = output
        .people
        .iter()
        .find(|person| person.handle == "tracer_observer")
        .expect("observer account")
        .account_id;
    let password_hash_before: Vec<u8> =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE account_id = $1")
            .bind(owner_id.to_string())
            .fetch_one(&pool)
            .await
            .expect("created owner password hash");

    let second = run_seed(&database_url, &fixture);
    assert_eq!(
        first, second,
        "rerunning the fixture must produce identical JSON"
    );
    let replay: SeedOutput = serde_json::from_slice(&second).unwrap();
    assert_eq!(output.topics[0].materials.len(), 1);
    let material = &output.topics[0].materials[0];
    assert_eq!(material.key, "seed-plan");
    assert!(!material.cursor.is_empty());
    assert_eq!(
        material.material_id,
        replay.topics[0].materials[0].material_id
    );
    tokio::fs::write(&body_path, b"# Seed material\nEdited body")
        .await
        .unwrap();
    let conflict = seed_command(&database_url, &fixture);
    assert!(!conflict.status.success());
    assert!(conflict.stdout.is_empty());
    let message = String::from_utf8_lossy(&conflict.stderr);
    assert!(message.contains("seed-plan"), "{message}");
    let registered: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE event_type = 'MaterialRegistered'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        registered, 1,
        "replay and conflict must not register another material"
    );
    let material_events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE stream_id = $1")
            .bind(material.material_id.to_string())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(material_events, 1, "edited replay must not add a version");
    tokio::fs::write(&body_path, b"# Seed material\nOriginal body")
        .await
        .unwrap();
    let topic_id = output.topics[0].topic_id;
    assert_eq!(output.topics[0].members, vec![owner_id, observer_id]);
    assert_eq!(output.topics[0].related, vec![observer_id]);
    for event_type in ["TopicMemberAdmitted", "TopicMemberRelated"] {
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE stream_id = $1 AND event_type = $2",
        )
        .bind(topic_id.to_string())
        .bind(event_type)
        .fetch_one(&pool)
        .await
        .expect("membership event count after rerun");
        assert_eq!(events, 1, "{event_type} must not be duplicated on rerun");
    }
    let members: Vec<String> =
        sqlx::query_scalar("SELECT member_id FROM topic_member_projection WHERE topic_id = $1")
            .bind(topic_id.to_string())
            .fetch_all(&pool)
            .await
            .expect("persisted topic members");
    let mut members: Vec<ideapot_kernel::Uuid> = members
        .iter()
        .map(|raw| raw.parse().expect("canonical member_id text"))
        .collect();
    members.sort();
    let mut expected_members = vec![owner_id, observer_id];
    expected_members.sort();
    assert_eq!(members, expected_members);
    let related: Vec<(String, String)> = sqlx::query_as(
        "SELECT r.member_id, c.body FROM topic_related_projection r \
         JOIN topic_content c ON c.content_id = r.reason_content_id \
         AND c.version = r.reason_version WHERE r.topic_id = $1",
    )
    .bind(topic_id.to_string())
    .fetch_all(&pool)
    .await
    .expect("persisted related member and reason");
    let related: Vec<(ideapot_kernel::Uuid, String)> = related
        .into_iter()
        .map(|(raw, body)| (raw.parse().expect("canonical member_id text"), body))
        .collect();
    assert_eq!(related, vec![(observer_id, reason.to_owned())]);
    let projected_topics: i64 =
        sqlx::query_scalar("SELECT count(*) FROM topic_list_projection WHERE topic_id = $1")
            .bind(topic_id.to_string())
            .fetch_one(&pool)
            .await
            .expect("topic projection count");
    assert_eq!(projected_topics, 1);
    assert_eq!(output.data_processing.approved_topic_ids.len(), 1);

    let password_hash_after: Vec<u8> =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE account_id = $1")
            .bind(owner_id.to_string())
            .fetch_one(&pool)
            .await
            .expect("owner password hash after rerun");
    assert_eq!(password_hash_before, password_hash_after);

    let mut next_fixture = fixture_json;
    let next_topic_key = format!("second-topic-{nonce}");
    next_fixture.topics[0].key = next_topic_key.clone();
    next_fixture.topics[0].title = "Another private topic".to_owned();
    next_fixture.data_processing.approved_topics = vec![next_topic_key];
    let next_fixture_path = std::env::temp_dir().join(format!("ideapot-seed-{nonce}.json"));
    tokio::fs::write(
        &next_fixture_path,
        serde_json::to_vec(&next_fixture).expect("serialize next fixture"),
    )
    .await
    .expect("write next fixture");
    let next = run_seed(&database_url, &next_fixture_path);
    tokio::fs::remove_file(&next_fixture_path)
        .await
        .expect("remove next fixture");
    tokio::fs::remove_file(&fixture)
        .await
        .expect("remove populated fixture");
    tokio::fs::remove_file(&body_path).await.unwrap();
    let next: SeedOutput = serde_json::from_slice(&next).expect("next seed JSON");
    let next_topic_id = next.topics[0].topic_id;
    assert_ne!(topic_id, next_topic_id);

    // Repeating an operator decision is new intent, not a retry of an old
    // receipt, and it replaces only its own key: the other topic's approval
    // keeps its version and settings.
    let key_state = |topic: ideapot_kernel::Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_as::<_, (i64, Option<String>)>(
                "SELECT version, revoked_by FROM data_processing_key_approval \
                 WHERE topic_id = $1 AND provider = 'openai' AND purpose = 'demo'",
            )
            .bind(topic.to_string())
            .fetch_one(&pool)
            .await
            .expect("keyed processing approval")
        }
    };
    let mut versions = [(topic_id, 1_i64), (next_topic_id, 1_i64)];
    for approved_topic in [topic_id, next_topic_id, topic_id] {
        run_approval(&database_url, owner_id, approved_topic);
        for (topic, version) in &mut versions {
            if *topic == approved_topic {
                *version += 1;
            }
        }
        for (topic, version) in versions {
            assert_eq!(key_state(topic).await, (version, None));
        }
    }
    // A withdrawal is its own explicit command and touches only its key.
    run_revocation(&database_url, owner_id, topic_id);
    assert_eq!(
        key_state(topic_id).await,
        (versions[0].1 + 1, Some(owner_id.to_string()))
    );
    assert_eq!(key_state(next_topic_id).await, (versions[1].1, None));
    // Running it again records nothing more.
    run_revocation(&database_url, owner_id, topic_id);
    assert_eq!(
        key_state(topic_id).await,
        (versions[0].1 + 1, Some(owner_id.to_string()))
    );

    // Workbench CLI uses the same application command, receipt and opaque
    // cursor as the browser rather than writing projection rows itself.
    use ideapot_application::ports::CursorTokenPort;
    let command_path = std::env::temp_dir().join(format!("ideapot-workbench-{nonce}.json"));
    let command_id = ideapot_kernel::Uuid::now_v7();
    let mut command = serde_json::json!({
        "command_id": command_id, "topic_id": topic_id,
        "action": { "RegisterMaterial": {
            "filename": "operator.md", "title": "Operator source", "body": "# Operator content",
            "audience": "Topic members", "original_location": null,
            "source_revision": null, "authored_at_micros": null
        }}
    });
    tokio::fs::write(&command_path, serde_json::to_vec(&command).unwrap())
        .await
        .unwrap();
    let invoke = |handle: &str| {
        Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
            .args([
                "admin",
                "workbench",
                "--as",
                handle,
                "--command",
                command_path.to_str().unwrap(),
            ])
            .env("DATABASE_URL", &database_url)
            .env("CURSOR_KEY", CURSOR_KEY)
            .env("IDEAPOT_BLOB_DIR", blob_dir())
            .output()
            .expect("run workbench command")
    };
    let committed = invoke("tracer_owner");
    assert!(
        committed.status.success(),
        "{}",
        String::from_utf8_lossy(&committed.stderr)
    );
    let result: ideapot_wire::WorkbenchResultWire =
        serde_json::from_slice(&committed.stdout).unwrap();
    let position: i64 =
        sqlx::query_scalar("SELECT MAX(sequence_number) FROM events WHERE stream_id = $1")
            .bind(result.target_id.to_string())
            .fetch_one(&pool)
            .await
            .unwrap();
    let codec =
        ideapot_adapters::cursor::ChaChaCursorToken::new(std::array::from_fn(|index| index as u8));
    assert_eq!(
        codec.decode(&result.cursor).unwrap(),
        ideapot_kernel::LedgerPosition(position as u64)
    );
    assert!(result.cursor.parse::<u64>().is_err());
    assert_eq!(
        invoke("tracer_owner").stdout,
        committed.stdout,
        "retry returns the original receipt"
    );
    let missing_account = invoke("missing-workbench-account");
    assert!(!missing_account.status.success());
    assert!(missing_account.stdout.is_empty());
    let removal = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
        .args([
            "admin",
            "topic-member",
            "remove",
            "--topic",
            &topic_id.to_string(),
            "--actor-id",
            &owner_id.to_string(),
            "--member-handle",
            "tracer_observer",
        ])
        .env("DATABASE_URL", &database_url)
        .env("CURSOR_KEY", CURSOR_KEY)
        .output()
        .unwrap();
    assert!(
        removal.status.success(),
        "{}",
        String::from_utf8_lossy(&removal.stderr)
    );
    command["command_id"] = serde_json::json!(ideapot_kernel::Uuid::now_v7());
    tokio::fs::write(&command_path, serde_json::to_vec(&command).unwrap())
        .await
        .unwrap();
    let denied = invoke("tracer_observer");
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    assert_eq!(denied.stderr, missing_account.stderr);
    command["topic_id"] = serde_json::json!(ideapot_kernel::Uuid::now_v7());
    tokio::fs::write(&command_path, serde_json::to_vec(&command).unwrap())
        .await
        .unwrap();
    let absent_topic = invoke("tracer_observer");
    assert_eq!(absent_topic.stderr, denied.stderr);
    tokio::fs::write(&command_path, b"{\"invalid\":")
        .await
        .unwrap();
    let malformed = invoke("tracer_owner");
    assert!(!malformed.status.success());
    assert!(malformed.stdout.is_empty());
    tokio::fs::remove_file(&command_path).await.unwrap();
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE \"{database_name}\""
    )))
    .execute(&admin_pool)
    .await
    .expect("drop throwaway database");
    admin_pool.close().await;
}

/// Points `database_url` at `database_name`. The URL may carry a database path
/// (`postgres://user:pass@host:5432/db`) or be credential-free without one
/// (`postgres://host:5432`, with PGUSER/PGPASSWORD/PGDATABASE in the environment).
fn with_database(database_url: &str, database_name: &str) -> String {
    let query_start = database_url.find('?').unwrap_or(database_url.len());
    let (base, query) = database_url.split_at(query_start);
    let authority_start = base.find("://").expect("DATABASE_URL scheme") + 3;
    let authority_end = base[authority_start..]
        .find('/')
        .map_or(base.len(), |offset| authority_start + offset);
    format!("{}/{}{}", &base[..authority_end], database_name, query)
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn committed_demo_seed_reruns_with_materials_and_topic_scoped_approval() {
    let mut _container = None;
    let base_url = if let Ok(url) = std::env::var("DATABASE_URL") {
        url
    } else {
        let started = Postgres::default().start().await.expect("start PostgreSQL");
        let port = started
            .get_host_port_ipv4(5432)
            .await
            .expect("PostgreSQL port");
        _container = Some(started);
        format!("postgres://postgres:postgres@localhost:{port}/postgres")
    };
    let options = PgConnectOptions::from_str(&base_url).expect("valid PostgreSQL URL");
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .expect("PostgreSQL admin connection");
    let database_name = format!(
        "ideapot_demo_{}_{}",
        std::process::id(),
        ideapot_kernel::Uuid::now_v7().simple()
    );
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{database_name}\""
    )))
    .execute(&admin_pool)
    .await
    .expect("create demo scratch database");
    let database_url = with_database(&base_url, &database_name);
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.database(&database_name))
        .await
        .expect("demo scratch pool");
    ideapot_adapters::pg::migrate::migrate(&pool)
        .await
        .expect("migrate");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo/fixture.json");
    let source: SeedFixture = serde_json::from_slice(
        &tokio::fs::read(&fixture)
            .await
            .expect("read committed demo"),
    )
    .expect("committed demo JSON");
    assert_eq!(source.schema_version, 4);
    assert_eq!(source.topics.len(), 1);
    assert_eq!(source.topics[0].key, "demo-pilot-onboarding-v1");
    assert_eq!(source.topics[0].title, "Pilot onboarding scope");
    let first = run_seed(&database_url, &fixture);
    let second = run_seed(&database_url, &fixture);
    assert_eq!(first, second, "committed demo rerun must be byte-identical");
    let output: SeedOutput = serde_json::from_slice(&first).expect("demo seed output");
    assert_eq!(output.schema_version, 4);
    let mut handles: Vec<_> = output
        .people
        .iter()
        .map(|person| person.handle.as_str())
        .collect();
    handles.sort();
    assert_eq!(handles, vec!["jimin", "junho", "minseo"]);
    assert_eq!(output.topics.len(), 1);
    let topic = &output.topics[0];
    let mut people: Vec<_> = output
        .people
        .iter()
        .map(|person| person.account_id)
        .collect();
    people.sort();
    let mut members = topic.members.clone();
    members.sort();
    assert_eq!(members, people);
    let mut related = topic.related.clone();
    related.sort();
    assert_eq!(related, people);
    assert_eq!(topic.materials.len(), 2);
    assert_ne!(
        topic.materials[0].material_id,
        topic.materials[1].material_id
    );
    assert!(topic
        .materials
        .iter()
        .all(|material| !material.cursor.is_empty()));
    assert_eq!(
        output.data_processing.approved_topic_ids,
        vec![topic.topic_id]
    );
    for (table, expected) in [
        ("accounts", 3),
        ("topic_list_projection", 1),
        ("topic_member_projection", 3),
        ("topic_related_projection", 3),
    ] {
        let count: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, expected, "{table}");
    }
    let registered: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE event_type = 'MaterialRegistered'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(registered, 2);
    let approved: Vec<ideapot_kernel::Uuid> = sqlx::query_scalar::<_, String>(
        "SELECT topic_id FROM data_processing_key_approval \
         WHERE revoked_by IS NULL ORDER BY topic_id",
    )
    .fetch_all(&pool)
    .await
    .expect("persisted demo approval")
    .into_iter()
    .map(|raw| raw.parse().expect("canonical topic_id text"))
    .collect();
    assert_eq!(approved, vec![topic.topic_id]);
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE \"{database_name}\""
    )))
    .execute(&admin_pool)
    .await
    .expect("drop demo scratch database");
    admin_pool.close().await;
}

fn run_seed(database_url: &str, fixture: &std::path::Path) -> Vec<u8> {
    let output = seed_command(database_url, fixture);
    assert!(
        output.status.success(),
        "seed failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn seed_command(database_url: &str, fixture: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
        .args([
            "seed",
            "--fixture",
            fixture.to_str().expect("UTF-8 fixture path"),
            "--json",
        ])
        .env("DATABASE_URL", database_url)
        .env("CURSOR_KEY", CURSOR_KEY)
        .env("IDEAPOT_BLOB_DIR", blob_dir())
        .env("TRACER_OWNER_PASSWORD", OWNER_PASSWORD)
        .env("TRACER_OBSERVER_PASSWORD", OBSERVER_PASSWORD)
        .env("DEMO_JIMIN_PASSWORD", "seed-demo-jimin-password")
        .env("DEMO_JUNHO_PASSWORD", "seed-demo-junho-password")
        .env("DEMO_MINSEO_PASSWORD", "seed-demo-minseo-password")
        .output()
        .expect("run ideapot-cli seed")
}

/// Blob root for CLI runs; the CLI only registers Markdown, so it stays empty.
fn blob_dir() -> PathBuf {
    std::env::temp_dir().join("ideapot-cli-blobs")
}

fn run_revocation(
    database_url: &str,
    revoker_id: ideapot_kernel::Uuid,
    topic_id: ideapot_kernel::Uuid,
) {
    let output = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
        .args([
            "admin",
            "data-processing",
            "revoke",
            "--revoker-id",
            &revoker_id.to_string(),
            "--provider",
            "openai",
            "--purpose",
            "demo",
            "--topic-id",
            &topic_id.to_string(),
        ])
        .env("DATABASE_URL", database_url)
        .env("CURSOR_KEY", CURSOR_KEY)
        .output()
        .expect("run revocation command");
    assert!(
        output.status.success(),
        "revocation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn run_approval(
    database_url: &str,
    approver_id: ideapot_kernel::Uuid,
    topic_id: ideapot_kernel::Uuid,
) {
    let output = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
        .args([
            "admin",
            "data-processing",
            "approve",
            "--approver-id",
            &approver_id.to_string(),
            "--provider",
            "openai",
            "--model",
            "gpt-6-luna",
            "--purpose",
            "demo",
            "--topic-id",
            &topic_id.to_string(),
        ])
        .env("DATABASE_URL", database_url)
        .env("CURSOR_KEY", CURSOR_KEY)
        .output()
        .expect("run approval command");
    assert!(
        output.status.success(),
        "approval failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
