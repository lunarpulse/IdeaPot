// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! PostgreSQL integration coverage for tracer authentication and topic persistence.
//! These scenarios use the repository's disposable testcontainer convention.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use ideapot_adapters::auth::SessionStore;
use ideapot_adapters::pg::{
    accounts::PgAccounts, ledger::make_pg_ledger, sessions::PgSessions, topic_store::PgTopicStore,
};
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::{ClockPort, ContentStorePort, LedgerReaderPort, TopicListPort},
    Actor, ActorKind, MembershipAction, MembershipRequest, OpenTopicRequest, Principal, Uuid,
};
use std::str::FromStr;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use testcontainers_modules::{
    postgres::Postgres,
    testcontainers::{runners::AsyncRunner, ContainerAsync},
};

async fn list_visible(
    store: &PgTopicStore,
    principal_id: Uuid,
) -> Vec<ideapot_application::TopicListItem> {
    store
        .list_topics(principal_id)
        .await
        .unwrap()
        .0
        .into_iter()
        .filter(|(_, facts)| {
            ideapot_application::AccessService::<PgTopicStore>::topic_decision(principal_id, facts)
                .allowed
        })
        .map(|(topic, _)| topic)
        .collect()
}
struct PgHarness {
    _container: Option<ContainerAsync<Postgres>>,
    admin_pool: sqlx::PgPool,
    pool: sqlx::PgPool,
    database_name: String,
}

impl PgHarness {
    async fn finish(self) {
        self.pool.close().await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE \"{}\"",
            self.database_name
        )))
        .execute(&self.admin_pool)
        .await
        .expect("drop throwaway database");
        self.admin_pool.close().await;
    }
}

async fn start_pg_and_migrate() -> PgHarness {
    let mut container = None;
    let database_url = if let Ok(url) = std::env::var("DATABASE_URL") {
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
        let url = format!("postgres://postgres:postgres@localhost:{port}/postgres");
        container = Some(started);
        url
    };
    let options = PgConnectOptions::from_str(&database_url).expect("valid DATABASE_URL");
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .expect("PostgreSQL admin connection");
    let database_name = format!("ideapot_tracer_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{database_name}\""
    )))
    .execute(&admin_pool)
    .await
    .expect("create throwaway database");
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options.database(&database_name))
        .await
        .expect("throwaway database pool");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations failed");
    PgHarness {
        _container: container,
        admin_pool,
        pool,
        database_name,
    }
}

struct TestIds(std::sync::atomic::AtomicU64);
impl ideapot_application::IdPort for TestIds {
    fn next_event_id(&self) -> ideapot_application::EventId {
        Uuid::from_u128(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as u128)
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as u128 + 100)
    }
}
struct TestClock;
impl ClockPort for TestClock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_000
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _: i64, _: i64) -> bool {
        false
    }
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_password_failures_do_not_disclose_account_existence_and_topic_commit_is_atomic_and_catchup_is_owner_scoped(
) {
    let harness = start_pg_and_migrate().await;
    let pool = harness.pool.clone();
    let accounts = PgAccounts::new(pool.clone());
    let account = accounts
        .create("tracer-owner", "correct horse battery staple")
        .await
        .unwrap();
    let other_account = accounts
        .create("tracer-other", "other account password")
        .await
        .unwrap();

    assert_eq!(
        accounts
            .verify_password("tracer-owner", "wrong password")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        accounts
            .verify_password("missing-account", "wrong password")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        accounts
            .verify_password("tracer-owner", "correct horse battery staple")
            .await
            .unwrap(),
        Some(account.account_id)
    );
    assert_eq!(
        accounts.handle(account.account_id).await.unwrap(),
        Some("tracer-owner".to_owned())
    );
    assert_eq!(accounts.handle(Uuid::new_v4()).await.unwrap(), None);
    let sessions = PgSessions::new(pool.clone());
    let expired = sessions.issue(account.account_id, 10).await.unwrap();
    assert_eq!(sessions.resolve(&expired, 10).await.unwrap(), None);
    let revoked = sessions.issue(account.account_id, 100).await.unwrap();
    assert_eq!(
        sessions.resolve(&revoked, 10).await.unwrap(),
        Some(account.account_id)
    );
    assert!(sessions.revoke(&revoked).await.unwrap());
    assert_eq!(sessions.resolve(&revoked, 10).await.unwrap(), None);
    assert!(!sessions.revoke(&revoked).await.unwrap());

    let cursor_key = [7; 32];

    let store = PgTopicStore::new(pool.clone(), cursor_key);
    let ids = TestIds(std::sync::atomic::AtomicU64::new(1));
    let clock = TestClock;
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: account.account_id.to_string(),
        },
    };
    assert!(list_visible(&store, account.account_id).await.is_empty());
    assert!(list_visible(&store, other_account.account_id)
        .await
        .is_empty());
    let request = OpenTopicRequest {
        command_id: Uuid::from_u128(9),
        title: "private title body".into(),
        purpose: "private purpose body".into(),
    };
    let opened = handle_open_topic(&store, &ids, &clock, &principal, request.clone())
        .await
        .unwrap();
    let (_, ledger_reader) = make_pg_ledger(pool.clone());
    let recorded = ledger_reader.load_events(opened.topic_id).await.unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].header.recorded_at, clock.now_micros());
    let position: i64 =
        sqlx::query_scalar("SELECT sequence_number FROM events WHERE stream_id = $1")
            .bind(opened.topic_id.to_string())
            .fetch_one(&pool)
            .await
            .unwrap();
    let cipher = ChaCha20Poly1305::new((&cursor_key).into());
    let authenticate_cursor = |token: &str| {
        let bytes = URL_SAFE_NO_PAD.decode(token).unwrap();
        let (nonce, ciphertext) = bytes.split_at(12);
        let plaintext = cipher
            .decrypt(Nonce::from_slice(nonce), ciphertext)
            .unwrap();
        i64::from_be_bytes(plaintext.try_into().unwrap())
    };
    let assert_cursor = |token: &str| {
        assert_eq!(authenticate_cursor(token), position);
        let mut bytes = URL_SAFE_NO_PAD.decode(token).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        let tampered = URL_SAFE_NO_PAD.encode(bytes);
        let bytes = URL_SAFE_NO_PAD.decode(tampered).unwrap();
        let (nonce, ciphertext) = bytes.split_at(12);
        assert!(cipher
            .decrypt(Nonce::from_slice(nonce), ciphertext)
            .is_err());
    };
    assert_cursor(&opened.cursor);

    let retry = handle_open_topic(&store, &ids, &clock, &principal, request)
        .await
        .unwrap();
    assert_eq!(retry, opened);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM events WHERE event_type = 'TopicOpened'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    let payload: Vec<u8> =
        sqlx::query_scalar("SELECT payload FROM events WHERE event_type = 'TopicOpened'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let mut title_encoder = CanonicalEncoder::new();
    opened.title.encode(&mut title_encoder);
    let title_reference = title_encoder.finish();
    let mut purpose_encoder = CanonicalEncoder::new();
    opened.purpose.encode(&mut purpose_encoder);
    let purpose_reference = purpose_encoder.finish();
    let contains = |needle: &[u8]| payload.windows(needle.len()).any(|window| window == needle);
    assert!(contains(title_reference.as_bytes()));
    assert!(contains(purpose_reference.as_bytes()));
    assert!(!payload
        .windows(b"private title body".len())
        .any(|window| window == b"private title body"));
    assert!(!payload
        .windows(b"private purpose body".len())
        .any(|window| window == b"private purpose body"));
    handle_membership(
        &store,
        std::sync::Arc::new(store.clone()),
        &ids,
        &clock,
        &principal,
        MembershipRequest {
            command_id: Uuid::from_u128(101),
            topic_id: opened.topic_id,
            member_id: account.account_id,
            action: MembershipAction::Remove,
        },
    )
    .await
    .unwrap();
    handle_membership(
        &store,
        std::sync::Arc::new(store.clone()),
        &ids,
        &clock,
        &principal,
        MembershipRequest {
            command_id: Uuid::from_u128(102),
            topic_id: opened.topic_id,
            member_id: other_account.account_id,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let authorization_position: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
            .fetch_one(&pool)
            .await
            .unwrap();
    for detail_first in [false, true] {
        // Exercise both first-read paths without a known-topic list warm-up.
        sqlx::query("DELETE FROM topic_related_projection")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM topic_member_projection")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM topic_access_version_projection")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM topic_list_projection")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO projection_state_versions (projection_name, generation, checkpoint) \
             VALUES ('topic_projection', 0, 0) \
             ON CONFLICT (projection_name) DO UPDATE SET checkpoint = 0",
        )
        .execute(&pool)
        .await
        .unwrap();
        if detail_first {
            let access =
                ideapot_application::AccessService::new(std::sync::Arc::new(store.clone()));
            let admitted_access = access
                .topic_access(other_account.account_id, opened.topic_id)
                .await
                .unwrap()
                .expect("first detail read rebuilds the topic snapshot");
            assert!(admitted_access.allowed);
            assert_eq!(admitted_access.topic_version, 3);
            assert_eq!(
                admitted_access.authorization_position,
                ideapot_application::LedgerPosition::try_from(authorization_position)
                    .expect("nonnegative position")
            );
            let removed_access = access
                .topic_access(account.account_id, opened.topic_id)
                .await
                .unwrap()
                .unwrap();
            assert!(!removed_access.allowed, "removed opener stays denied");
            assert_eq!(removed_access.topic_version, 3);
            assert_eq!(
                removed_access.authorization_position,
                ideapot_application::LedgerPosition::try_from(authorization_position)
                    .expect("nonnegative position")
            );
        }
        let admitted_topics = list_visible(&store, other_account.account_id).await;
        assert_eq!(admitted_topics.len(), 1, "admitted member survives rebuild");
        assert_cursor(&admitted_topics[0].cursor);
        assert_eq!(admitted_topics[0].topic_id, opened.topic_id);
        assert_eq!(admitted_topics[0].title, "private title body");
        let owner_topics = list_visible(&store, account.account_id).await;
        assert!(owner_topics.is_empty(), "removed opener stays removed");
    }
    assert_eq!(
        store.get(&opened.title).await.unwrap().as_deref(),
        Some("private title body")
    );
    assert_eq!(
        store.get(&opened.purpose).await.unwrap().as_deref(),
        Some("private purpose body")
    );

    let changed = OpenTopicRequest {
        command_id: Uuid::from_u128(9),
        title: "changed title".into(),
        purpose: "private purpose body".into(),
    };
    assert!(matches!(
        handle_open_topic(&store, &ids, &clock, &principal, changed).await,
        Err(ideapot_application::OpenTopicError::Conflict)
    ));
    let concurrent_command = OpenTopicRequest {
        command_id: Uuid::from_u128(10),
        title: "concurrent title".into(),
        purpose: "concurrent purpose".into(),
    };
    let (first, second) = tokio::join!(
        handle_open_topic(&store, &ids, &clock, &principal, concurrent_command.clone(),),
        handle_open_topic(&store, &ids, &clock, &principal, concurrent_command),
    );
    assert_eq!(first.unwrap(), second.unwrap());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM events WHERE event_type = 'TopicOpened'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
    harness.finish().await;
}
