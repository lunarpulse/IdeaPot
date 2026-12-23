// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The command-guard connection bound: the guard slots cap the backends the
//! server sees (also across cancelled lock waits, whose backend outlives the
//! client's close), and a full store refuses with the existing storage error.

mod support;

use std::{
    future::Future,
    num::NonZeroU32,
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::time::Instant;

use ideapot_adapters::pg::{
    ledger::PgLedgerReader,
    topic_store::{PgTopicStore, PG_COMMAND_GUARD_APPLICATION_NAME},
};
use ideapot_application::{
    notification_preferences_stream_id,
    ports::{CommandExecutionGuard, CommitBatch, CommitPort, LedgerReaderPort, PortError},
    services::attention::{
        read_notification_settings, set_notification_settings, AttentionCommandPorts,
        AttentionError,
    },
    testkit::determinism_fakes::{FakeClock, FakeId},
    Actor, ActorKind, CommitReceipt, IdempotencyKey, Principal, Uuid,
};
use ideapot_wire::{NotificationDeliveryWire, NotificationSettingsWire};
use sqlx::{postgres::PgPoolOptions, PgPool};

const CURSOR_KEY: [u8; 32] = [7; 32];

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn principal(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn limit(value: u32) -> Result<NonZeroU32, &'static str> {
    NonZeroU32::new(value).ok_or("limit must be positive")
}

async fn seed_account(pool: &PgPool, id: Uuid, index: usize) -> Result<(), sqlx::Error> {
    // A disabled, synthetic account only satisfies projection foreign keys.
    sqlx::query(
        "INSERT INTO accounts (account_id, handle, password_salt, password_hash) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(id.to_string())
    .bind(format!("guard-{index}"))
    .bind(b"guard-only".as_slice())
    .bind(b"disabled-guard-account".as_slice())
    .execute(pool)
    .await
    .map(|_| ())
}

/// Sessions of the guard pool as the server sees them in this database.
async fn server_guard_sessions(observer: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity \
         WHERE datname = current_database() AND application_name = $1",
    )
    .bind(PG_COMMAND_GUARD_APPLICATION_NAME)
    .fetch_one(observer)
    .await
}

/// Advisory-lock waiters (ungranted) in this database.
async fn server_lock_waiters(observer: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks l \
         JOIN pg_stat_activity a ON a.pid = l.pid AND a.datname = current_database() \
         WHERE l.locktype = 'advisory' AND NOT l.granted",
    )
    .fetch_one(observer)
    .await
}

async fn eventually<F, Fut>(what: &str, mut check: F) -> TestResult
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<bool, sqlx::Error>>,
{
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check().await? {
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {what}").into());
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    Ok(())
}

/// Waits until every guard slot is back and no guard backend remains, so no
/// confirmation task is still running (or connecting) when a test ends.
async fn settled(store: &PgTopicStore, observer: &PgPool) -> TestResult {
    let slots = store.command_guard_limit_value() as usize;
    let deadline = Instant::now() + Duration::from_secs(10);
    while store.command_guard_slots_available() != slots
        || server_guard_sessions(observer).await? != 0
    {
        if Instant::now() >= deadline {
            return Err("timed out waiting for the guard slots to return".into());
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    Ok(())
}

/// A pool on the test database with its own options, so a test can pick the
/// acquire timeout and keep observers off the pools under test.
async fn pool_like(
    pool: &PgPool,
    max: u32,
    acquire_timeout: Duration,
) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max)
        .acquire_timeout(acquire_timeout)
        .connect_with((*pool.connect_options()).clone())
        .await
}

/// Samples the server-side guard backends continuously on its own connection
/// and keeps the highest count seen.
struct Sampler {
    stop: Arc<AtomicBool>,
    highest: Arc<AtomicI64>,
    task: tokio::task::JoinHandle<()>,
}

impl Sampler {
    fn start(observer: PgPool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let highest = Arc::new(AtomicI64::new(0));
        let task = tokio::spawn({
            let (stop, highest) = (Arc::clone(&stop), Arc::clone(&highest));
            async move {
                while !stop.load(Ordering::SeqCst) {
                    if let Ok(count) = server_guard_sessions(&observer).await {
                        highest.fetch_max(count, Ordering::SeqCst);
                    }
                    tokio::time::sleep(Duration::from_millis(3)).await;
                }
            }
        });
        Self {
            stop,
            highest,
            task,
        }
    }

    async fn finish(self) -> Result<i64, tokio::task::JoinError> {
        self.stop.store(true, Ordering::SeqCst);
        self.task.await?;
        Ok(self.highest.load(Ordering::SeqCst))
    }
}

/// Passes everything to the real store, but each acquired guard counts as
/// entered and waits for `gate` before it is handed to the caller.
struct GatedCommit {
    inner: Arc<PgTopicStore>,
    entered: Arc<AtomicUsize>,
    max_entered: Arc<AtomicUsize>,
    gate: Arc<AtomicBool>,
}

struct GatedGuard {
    _inner: Box<dyn CommandExecutionGuard>,
    entered: Arc<AtomicUsize>,
}

impl CommandExecutionGuard for GatedGuard {}

impl Drop for GatedGuard {
    fn drop(&mut self) {
        self.entered.fetch_sub(1, Ordering::SeqCst);
    }
}

#[async_trait::async_trait]
impl CommitPort for GatedCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        let inner = self.inner.acquire_command_guard(key).await?;
        let now = self.entered.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_entered.fetch_max(now, Ordering::SeqCst);
        while !self.gate.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok(Box::new(GatedGuard {
            _inner: inner,
            entered: Arc::clone(&self.entered),
        }))
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.inner.commit(batch).await
    }
}

fn settings(
    expert_requests: NotificationDeliveryWire,
    changes_affecting_me: NotificationDeliveryWire,
) -> NotificationSettingsWire {
    NotificationSettingsWire {
        expert_requests,
        changes_affecting_me,
    }
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_command_guard_connections_stay_within_limit() -> TestResult {
    use NotificationDeliveryWire::{DailySummary, Immediate};
    const LIMIT: u32 = 3;
    const COMMANDS: usize = 12;

    let (_database, pool) = support::start_pg_and_migrate().await;
    let observer = pool_like(&pool, 1, Duration::from_secs(5)).await?;
    let store = Arc::new(PgTopicStore::with_command_guard_limit(
        pool.clone(),
        CURSOR_KEY,
        limit(LIMIT)?,
    ));
    assert_eq!(store.command_guard_limit_value(), LIMIT);
    let reader = Arc::new(PgLedgerReader::new(pool.clone()));
    let ids = Arc::new(FakeId::new(0x6000, 0x6000));
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let entered = Arc::new(AtomicUsize::new(0));
    let max_entered = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(AtomicBool::new(false));
    let gated = Arc::new(GatedCommit {
        inner: Arc::clone(&store),
        entered: Arc::clone(&entered),
        max_entered: Arc::clone(&max_entered),
        gate: Arc::clone(&gate),
    });

    let people: Vec<Uuid> = (0..=COMMANDS)
        .map(|index| Uuid::from_u128(0x6100 + index as u128))
        .collect();
    for (index, person) in people.iter().enumerate() {
        seed_account(&pool, *person, index).await?;
    }

    let mut tasks = Vec::new();
    for (index, person) in people.iter().take(COMMANDS).enumerate() {
        let (gated, reader, ids, clock) = (
            Arc::clone(&gated),
            Arc::clone(&reader),
            Arc::clone(&ids),
            Arc::clone(&clock),
        );
        let person = *person;
        tasks.push(tokio::spawn(async move {
            set_notification_settings(
                AttentionCommandPorts {
                    commit: gated.as_ref(),
                    ledger: reader.as_ref(),
                    ids: ids.as_ref(),
                    clock: clock.as_ref(),
                },
                &principal(person),
                DailySummary,
                Immediate,
                Uuid::from_u128(0x6200 + index as u128),
            )
            .await
        }));
    }

    // Saturated: exactly LIMIT guards are out and the rest wait for a slot.
    let started = Instant::now();
    while entered.load(Ordering::SeqCst) < LIMIT as usize {
        if started.elapsed() >= Duration::from_secs(10) {
            return Err("guards never filled the slots".into());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    for sample in 0..10 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            entered.load(Ordering::SeqCst),
            LIMIT as usize,
            "sample {sample}: more guards than the limit are out"
        );
        assert_eq!(
            server_guard_sessions(&observer).await?,
            i64::from(LIMIT),
            "sample {sample}: server guard sessions"
        );
    }

    gate.store(true, Ordering::SeqCst);
    for task in tasks {
        assert_eq!(
            task.await?,
            Ok(settings(DailySummary, Immediate)),
            "every command completes"
        );
    }
    assert!(
        max_entered.load(Ordering::SeqCst) <= LIMIT as usize,
        "most guards out at once: {}",
        max_entered.load(Ordering::SeqCst)
    );
    for person in people.iter().take(COMMANDS) {
        let events = reader
            .load_events(notification_preferences_stream_id(*person))
            .await
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(events.len(), 1, "one event per principal");
        assert_eq!(
            read_notification_settings(reader.as_ref(), &principal(*person)).await,
            Ok(settings(DailySummary, Immediate))
        );
    }
    eventually("guard sessions to close", || async {
        Ok(server_guard_sessions(&observer).await? == 0)
    })
    .await?;

    // The same command sent four times at once is serialized: one event and
    // the same result for every caller.
    let person = people[COMMANDS];
    let command = Uuid::from_u128(0x6300);
    let mut same = Vec::new();
    for _ in 0..4 {
        let (gated, reader, ids, clock) = (
            Arc::clone(&gated),
            Arc::clone(&reader),
            Arc::clone(&ids),
            Arc::clone(&clock),
        );
        same.push(tokio::spawn(async move {
            set_notification_settings(
                AttentionCommandPorts {
                    commit: gated.as_ref(),
                    ledger: reader.as_ref(),
                    ids: ids.as_ref(),
                    clock: clock.as_ref(),
                },
                &principal(person),
                Immediate,
                DailySummary,
                command,
            )
            .await
        }));
    }
    for task in same {
        assert_eq!(task.await?, Ok(settings(Immediate, DailySummary)));
    }
    let events = reader
        .load_events(notification_preferences_stream_id(person))
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(events.len(), 1, "the repeated command wrote one event");
    assert!(max_entered.load(Ordering::SeqCst) <= LIMIT as usize);
    settled(&store, &observer).await
}

fn key(person: Uuid, command: u128) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: person,
        command_type: "GuardTest".into(),
        scope_marker: "guard-test".into(),
        key: Uuid::from_u128(command),
    }
}

async fn acquire(
    store: &PgTopicStore,
    key: &IdempotencyKey,
    within: Duration,
) -> Result<Box<dyn CommandExecutionGuard>, Box<dyn std::error::Error>> {
    Ok(
        tokio::time::timeout(within, store.acquire_command_guard(key))
            .await
            .map_err(|_| "acquire timed out")?
            .map_err(|error| format!("{error:?}"))?,
    )
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_cancelled_guard_wait_leaves_no_server_session() -> TestResult {
    let (_database, pool) = support::start_pg_and_migrate().await;
    let observer = pool_like(&pool, 1, Duration::from_secs(5)).await?;
    let store = Arc::new(PgTopicStore::with_command_guard_limit(
        pool.clone(),
        CURSOR_KEY,
        limit(2)?,
    ));
    let person = Uuid::from_u128(0x6400);
    let key_a = key(person, 1);
    let key_b = key(person, 2);

    let held = acquire(&store, &key_a, Duration::from_secs(5)).await?;
    assert_eq!(server_guard_sessions(&observer).await?, 1);

    // A second command on the same key waits on the server for the lock.
    let waiter = {
        let (store, key_a) = (Arc::clone(&store), key_a.clone());
        tokio::spawn(async move { store.acquire_command_guard(&key_a).await.map(|_| ()) })
    };
    eventually("the waiter to park on the lock", || async {
        Ok(server_guard_sessions(&observer).await? == 2
            && server_lock_waiters(&observer).await? == 1)
    })
    .await?;

    waiter.abort();
    assert!(waiter.await.err().is_some_and(|error| error.is_cancelled()));
    eventually("the cancelled waiter's session to end", || async {
        Ok(server_guard_sessions(&observer).await? == 1
            && server_lock_waiters(&observer).await? == 0)
    })
    .await?;

    // The slot is back and an independent key is granted at once.
    let other = acquire(&store, &key_b, Duration::from_secs(2)).await?;
    drop(other);
    drop(held);
    settled(&store, &observer).await
}

/// Parks a waiter on `key_a` behind an already held guard and returns it.
async fn park_waiter(
    store: &Arc<PgTopicStore>,
    observer: &PgPool,
    key_a: &IdempotencyKey,
) -> Result<tokio::task::JoinHandle<Result<(), PortError>>, Box<dyn std::error::Error>> {
    let waiter = {
        let (store, key_a) = (Arc::clone(store), key_a.clone());
        tokio::spawn(async move { store.acquire_command_guard(&key_a).await.map(|_| ()) })
    };
    eventually("the waiter to park on the lock", || async {
        Ok(
            server_guard_sessions(observer).await? == 2
                && server_lock_waiters(observer).await? == 1,
        )
    })
    .await?;
    Ok(waiter)
}

/// The client's close of a cancelled waiter ends before its backend does (the
/// backend notices the closed socket on the next connection check). A slot must
/// not be reusable until the backend is gone, so a replacement connecting at
/// once never makes the server count exceed the limit.
#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_replacement_after_cancelled_wait_never_exceeds_limit() -> TestResult {
    const LIMIT: u32 = 2;
    let (_database, pool) = support::start_pg_and_migrate().await;
    let observer = pool_like(&pool, 1, Duration::from_secs(5)).await?;
    let sampler_pool = pool_like(&pool, 1, Duration::from_secs(5)).await?;
    let store = Arc::new(PgTopicStore::with_command_guard_limit(
        pool.clone(),
        CURSOR_KEY,
        limit(LIMIT)?,
    ));
    let person = Uuid::from_u128(0x6a00);
    let (key_a, key_b) = (key(person, 1), key(person, 2));

    let held = acquire(&store, &key_a, Duration::from_secs(5)).await?;
    let waiter = park_waiter(&store, &observer, &key_a).await?;
    let sampler = Sampler::start(sampler_pool);

    waiter.abort();
    assert!(waiter.await.err().is_some_and(|error| error.is_cancelled()));
    // Immediately: do not wait for the cancelled backend to disappear.
    let replacement = acquire(&store, &key_b, Duration::from_secs(10)).await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(replacement);
    drop(held);
    settled(&store, &observer).await?;

    let highest = sampler.finish().await?;
    assert_eq!(highest, i64::from(LIMIT), "the sampler saw the full slots");
    Ok(())
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_repeated_cancelled_waits_never_exceed_limit() -> TestResult {
    const LIMIT: u32 = 2;
    const CYCLES: u128 = 20;
    let (_database, pool) = support::start_pg_and_migrate().await;
    let observer = pool_like(&pool, 1, Duration::from_secs(5)).await?;
    let sampler_pool = pool_like(&pool, 1, Duration::from_secs(5)).await?;
    let store = Arc::new(PgTopicStore::with_command_guard_limit(
        pool.clone(),
        CURSOR_KEY,
        limit(LIMIT)?,
    ));
    let person = Uuid::from_u128(0x6b00);
    let key_a = key(person, 1);

    let held = acquire(&store, &key_a, Duration::from_secs(5)).await?;
    let sampler = Sampler::start(sampler_pool);
    for cycle in 0..CYCLES {
        let waiter = park_waiter(&store, &observer, &key_a).await?;
        waiter.abort();
        assert!(waiter.await.err().is_some_and(|error| error.is_cancelled()));
        let replacement =
            acquire(&store, &key(person, 100 + cycle), Duration::from_secs(10)).await?;
        drop(replacement);
    }
    drop(held);
    settled(&store, &observer).await?;

    let highest = sampler.finish().await?;
    assert!(
        (1..=i64::from(LIMIT)).contains(&highest),
        "highest guard backend count {highest}, limit {LIMIT}"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_exhausted_guard_pool_refuses_closed() -> TestResult {
    use NotificationDeliveryWire::{DailySummary, Immediate};

    let (_database, pool) = support::start_pg_and_migrate().await;
    let observer = pool_like(&pool, 1, Duration::from_secs(5)).await?;
    let main = pool_like(&pool, 5, Duration::from_millis(500)).await?;
    let store = PgTopicStore::with_command_guard_limit(main.clone(), CURSOR_KEY, limit(1)?);
    let reader = PgLedgerReader::new(main.clone());
    let ids = FakeId::new(0x6500, 0x6500);
    let clock = FakeClock::new(1_700_000_000_000);
    let person = Uuid::from_u128(0x6600);
    seed_account(&pool, person, 0).await?;

    let held = acquire(
        &store,
        &key(Uuid::from_u128(0x6700), 1),
        Duration::from_secs(5),
    )
    .await?;
    assert_eq!(server_guard_sessions(&observer).await?, 1);

    let started = Instant::now();
    match store
        .acquire_command_guard(&key(Uuid::from_u128(0x6701), 2))
        .await
    {
        Err(PortError::Unavailable(_)) => {}
        Err(other) => return Err(format!("expected Unavailable, got {other:?}").into()),
        Ok(_) => return Err("a full guard pool must not hand out a guard".into()),
    }
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(400) && waited < Duration::from_secs(5),
        "refused after {waited:?}, expected about the 500ms acquire timeout"
    );

    let command = Uuid::from_u128(0x6800);
    let ports = || AttentionCommandPorts {
        commit: &store,
        ledger: &reader,
        ids: &ids,
        clock: &clock,
    };
    assert_eq!(
        set_notification_settings(
            ports(),
            &principal(person),
            DailySummary,
            Immediate,
            command
        )
        .await,
        Err(AttentionError::Storage)
    );
    let stream = notification_preferences_stream_id(person);
    let events = reader
        .load_events(stream)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert!(events.is_empty(), "a refused command writes nothing");

    // Released: the same command id now goes through, once.
    drop(held);
    assert_eq!(
        set_notification_settings(
            ports(),
            &principal(person),
            DailySummary,
            Immediate,
            command
        )
        .await,
        Ok(settings(DailySummary, Immediate))
    );
    let events = reader
        .load_events(stream)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(events.len(), 1);
    settled(&store, &observer).await
}
