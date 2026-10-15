// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Exercises the CLI seed contract against PostgreSQL.

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{path::PathBuf, process::Command, str::FromStr};
use testcontainers_modules::{postgres::Postgres, testcontainers::runners::AsyncRunner};

const CURSOR_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const OWNER_PASSWORD: &str = "seed-rerun-owner-password";
const OBSERVER_PASSWORD: &str = "seed-rerun-observer-password";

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
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let database_name = format!("ideapot_seed_{}_{}", std::process::id(), nonce);
    sqlx::query(&format!("CREATE DATABASE \"{database_name}\""))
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
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../e2e/fixtures/tracer.json");
    let first = run_seed(&database_url, &fixture);
    let output: serde_json::Value = serde_json::from_slice(&first).expect("seed JSON");
    assert_eq!(output["schema_version"], 2);
    let people = output["people"].as_array().expect("people array");
    let owner_id = people
        .iter()
        .find(|person| person["handle"] == "tracer_owner")
        .and_then(|person| person["account_id"].as_str())
        .expect("owner account ID")
        .parse::<ideapot_kernel::Uuid>()
        .expect("owner UUID");
    let password_hash_before: Vec<u8> =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE account_id = $1")
            .bind(owner_id)
            .fetch_one(&pool)
            .await
            .expect("created owner password hash");

    let second = run_seed(&database_url, &fixture);
    assert_eq!(
        first, second,
        "rerunning the fixture must produce identical JSON"
    );
    let topic_id = output["topics"][0]["topic_id"]
        .as_str()
        .expect("topic ID")
        .parse::<ideapot_kernel::Uuid>()
        .expect("topic UUID");
    let projected_topics: i64 =
        sqlx::query_scalar("SELECT count(*) FROM topic_list_projection WHERE topic_id = $1")
            .bind(topic_id)
            .fetch_one(&pool)
            .await
            .expect("topic projection count");
    assert_eq!(projected_topics, 1);
    assert_eq!(
        output["data_processing"]["approved_topic_ids"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let password_hash_after: Vec<u8> =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE account_id = $1")
            .bind(owner_id)
            .fetch_one(&pool)
            .await
            .expect("owner password hash after rerun");
    assert_eq!(password_hash_before, password_hash_after);

    let mut next_fixture: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&fixture).expect("read fixture"))
            .expect("fixture JSON");
    let next_topic_key = format!("second-topic-{nonce}");
    next_fixture["topics"][0]["key"] = next_topic_key.clone().into();
    next_fixture["topics"][0]["title"] = "Another private topic".into();
    next_fixture["data_processing"]["approved_topics"] = serde_json::json!([next_topic_key]);
    let next_fixture_path = std::env::temp_dir().join(format!("ideapot-seed-{nonce}.json"));
    std::fs::write(
        &next_fixture_path,
        serde_json::to_vec(&next_fixture).expect("serialize next fixture"),
    )
    .expect("write next fixture");
    let next = run_seed(&database_url, &next_fixture_path);
    std::fs::remove_file(&next_fixture_path).expect("remove next fixture");
    let next: serde_json::Value = serde_json::from_slice(&next).expect("next seed JSON");
    let next_topic_id = next["topics"][0]["topic_id"]
        .as_str()
        .expect("next topic ID")
        .parse::<ideapot_kernel::Uuid>()
        .expect("next topic UUID");
    assert_ne!(topic_id, next_topic_id);

    // Repeating an operator decision is new intent, not a retry of an old receipt.
    for approved_topic in [topic_id, next_topic_id, topic_id] {
        run_approval(&database_url, owner_id, approved_topic);
        let effective: Vec<ideapot_kernel::Uuid> = sqlx::query_scalar(
            "SELECT approved_topic_ids FROM data_processing_approval ORDER BY ledger_position DESC LIMIT 1",
        )
        .fetch_one(&pool)
        .await
        .expect("effective processing approval");
        assert_eq!(effective, vec![approved_topic]);
    }
    pool.close().await;
    sqlx::query(&format!("DROP DATABASE \"{database_name}\""))
        .execute(&admin_pool)
        .await
        .expect("drop throwaway database");
    admin_pool.close().await;
}

fn with_database(database_url: &str, database_name: &str) -> String {
    let query_start = database_url.find('?').unwrap_or(database_url.len());
    let (base, query) = database_url.split_at(query_start);
    let database_start = base.rfind('/').expect("DATABASE_URL database path") + 1;
    format!("{}{}{}", &base[..database_start], database_name, query)
}

fn run_seed(database_url: &str, fixture: &std::path::Path) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
        .args([
            "seed",
            "--fixture",
            fixture.to_str().expect("UTF-8 fixture path"),
            "--json",
        ])
        .env("DATABASE_URL", database_url)
        .env("CURSOR_KEY", CURSOR_KEY)
        .env("TRACER_OWNER_PASSWORD", OWNER_PASSWORD)
        .env("TRACER_OBSERVER_PASSWORD", OBSERVER_PASSWORD)
        .output()
        .expect("run ideapot-cli seed");
    assert!(
        output.status.success(),
        "seed failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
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
