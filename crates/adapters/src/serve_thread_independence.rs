// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Independence of Turso statements and recovery-record calls from a busy
//! serve-pool thread (ticket 12.41).
//!
//! The Dioxus serve pool runs every request on a single-thread runtime. Two
//! dependencies tie unrelated work to such a thread: the HTTP connection driver
//! of the recovery-record client lives on the thread that first opened the
//! pooled connection, and every Turso `Statement::step` runs synchronously inside
//! the poll of the server function. These tests use only the production API
//! (`S3RecoveryRecord` against an in-process S3 stub, the Turso `commit::query`)
//! on serve-pool-style runtimes, hold a thread with synchronous work, and time
//! an unrelated call. Every assertion message carries T (how long the work held
//! its thread), the bound and the measured wait.
//!
//! The held threads are released by RAII guards, so a failing assertion never
//! leaves a thread held. The clock and the sockets are test instruments here.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::{
    future::Future,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use ideapot_application::{ports::recovery_record::RecoveryRecordPort, Uuid};

use crate::{
    recovery_s3::{RecoveryS3Config, S3RecoveryRecord},
    turso::commit::{execute, query},
};

const BUCKET: &str = "recovery-bucket";
/// T of the connection-owner test: how long the owner thread stays held.
const HOLD: Duration = Duration::from_secs(3);
/// A record call from outside the held thread must finish within this.
const BOUND: Duration = Duration::from_millis(500);
/// The heavy Turso statement is calibrated to run at least this long (the plan
/// requires 300 ms; the margin absorbs run-to-run variance).
const MIN_HEAVY: Duration = Duration::from_millis(600);
/// Upper bound on waiting for a setup step (not a measured quantity).
const SETUP_LIMIT: Duration = Duration::from_secs(10);

fn millis(duration: Duration) -> u128 {
    duration.as_millis()
}

// ---------------------------------------------------------------------------
// In-process S3 stub: HTTP/1.1 keep-alive, std threads only.
// ---------------------------------------------------------------------------

/// Answers the path-style S3 list request (`GET /<bucket>?list-type=2&delimiter=..`)
/// with an empty `ListBucketResult` and keeps every connection open, so the
/// client pools it. Anything else is a 404.
struct S3Stub {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    connections: Arc<AtomicUsize>,
    accept: Option<JoinHandle<()>>,
}

impl S3Stub {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind S3 stub");
        listener
            .set_nonblocking(true)
            .expect("S3 stub listener nonblocking");
        let address = listener.local_addr().expect("S3 stub address");
        let stop = Arc::new(AtomicBool::new(false));
        let connections = Arc::new(AtomicUsize::new(0));
        let accept = {
            let stop = stop.clone();
            let connections = connections.clone();
            std::thread::spawn(move || {
                let mut workers = Vec::new();
                while !stop.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            connections.fetch_add(1, Ordering::SeqCst);
                            let stop = stop.clone();
                            workers.push(std::thread::spawn(move || {
                                serve_connection(stream, &stop);
                            }));
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
                for worker in workers {
                    let _ = worker.join();
                }
            })
        };
        Self {
            address,
            stop,
            connections,
            accept: Some(accept),
        }
    }

    fn accepted_connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }
}

impl Drop for S3Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

/// Byte length of the first complete request (head and body) in `pending`.
fn complete_request_len(pending: &[u8]) -> Option<usize> {
    let head_end = pending
        .windows(4)
        .position(|window| window == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&pending[..head_end]).to_ascii_lowercase();
    let body_len = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let total = head_end + 4 + body_len;
    (pending.len() >= total).then_some(total)
}

fn response_for(request: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(request);
    let line = text.lines().next().unwrap_or_default();
    let mut parts = line.split(' ');
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    let is_list = method == "GET"
        && target.starts_with(&format!("/{BUCKET}"))
        && target.contains("list-type=2")
        && target.contains("delimiter=");
    let (status, body) = if is_list {
        (
            "200 OK",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
                 <ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">\
                 <Name>{BUCKET}</Name><Prefix>recovery/segments/</Prefix><KeyCount>0</KeyCount>\
                 <MaxKeys>1000</MaxKeys><Delimiter>/</Delimiter>\
                 <IsTruncated>false</IsTruncated></ListBucketResult>"
            ),
        )
    } else {
        (
            "404 Not Found",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Error><Code>NoSuchKey</Code>\
             <Message>the stub answers only the list request</Message></Error>"
                .to_owned(),
        )
    };
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\
         Connection: keep-alive\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// One keep-alive connection: answers requests until the peer closes or the
/// stub stops.
fn serve_connection(mut stream: TcpStream, stop: &AtomicBool) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    while !stop.load(Ordering::SeqCst) {
        if let Some(len) = complete_request_len(&pending) {
            let response = response_for(&pending[..len]);
            pending.drain(..len);
            if stream.write_all(&response).is_err() {
                return;
            }
            continue;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(read) => pending.extend_from_slice(&chunk[..read]),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return,
        }
    }
}

fn record_for(stub: &S3Stub) -> Arc<S3RecoveryRecord> {
    Arc::new(
        S3RecoveryRecord::connect(RecoveryS3Config {
            endpoint: format!("http://{}", stub.address),
            bucket: BUCKET.to_owned(),
            region: "us-east-1".to_owned(),
            access_key_id: "AKIATESTKEY".to_owned(),
            secret_access_key: "test-secret-key".to_owned(),
            allow_http: true,
            prefix: "recovery/".to_owned(),
            // Longer than T, so the measured wait is never a timeout artefact.
            timeout: Duration::from_secs(10),
        })
        .expect("connect the recovery record to the stub"),
    )
}

// ---------------------------------------------------------------------------
// The held thread: a serve-pool-style single-thread runtime plus a gate.
// ---------------------------------------------------------------------------

#[derive(Default)]
struct GateState {
    entered: bool,
    released: bool,
    over: bool,
    failure: Option<String>,
}

/// Synchronous hold: the held thread blocks in [`Gate::hold`] until
/// [`Gate::release`] or the limit, whichever comes first.
struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(GateState::default()),
            changed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Called on the held thread: signals entry, then blocks it.
    fn hold(&self, limit: Duration) {
        let mut state = self.lock();
        state.entered = true;
        self.changed.notify_all();
        let (mut state, _) = self
            .changed
            .wait_timeout_while(state, limit, |state| !state.released)
            .unwrap_or_else(PoisonError::into_inner);
        state.over = true;
        self.changed.notify_all();
    }

    /// Called on the held thread when it could not reach the hold.
    fn fail(&self, reason: String) {
        let mut state = self.lock();
        state.failure = Some(reason);
        self.changed.notify_all();
    }

    fn release(&self) {
        let mut state = self.lock();
        state.released = true;
        self.changed.notify_all();
    }

    fn wait_entered(&self, limit: Duration) -> Result<(), String> {
        let state = self.lock();
        let (state, _) = self
            .changed
            .wait_timeout_while(state, limit, |state| {
                !state.entered && state.failure.is_none()
            })
            .unwrap_or_else(PoisonError::into_inner);
        let outcome = match &state.failure {
            Some(reason) => Err(reason.clone()),
            None if state.entered => Ok(()),
            None => Err(format!(
                "the hold was not entered within {} ms",
                millis(limit)
            )),
        };
        outcome
    }

    fn is_over(&self) -> bool {
        self.lock().over
    }
}

/// A thread running a current-thread runtime, as a serve-pool thread does.
/// Dropping the guard releases the gate and joins the thread, so a failing
/// assertion never leaves a thread held.
struct ServeThread<R> {
    gate: Arc<Gate>,
    handle: Option<JoinHandle<R>>,
}

impl<R: Send + 'static> ServeThread<R> {
    fn spawn<F: Future<Output = R>>(
        gate: Arc<Gate>,
        make: impl FnOnce() -> F + Send + 'static,
    ) -> Self {
        let handle = std::thread::Builder::new()
            .name("serve-pool-style".to_owned())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("serve-style runtime");
                runtime.block_on(make())
            })
            .expect("spawn the serve-style thread");
        Self {
            gate,
            handle: Some(handle),
        }
    }

    fn finish(mut self) -> R {
        self.gate.release();
        self.handle
            .take()
            .expect("serve-style thread joined once")
            .join()
            .expect("serve-style thread panicked")
    }
}

impl<R> Drop for ServeThread<R> {
    fn drop(&mut self) {
        self.gate.release();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn caller_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("caller runtime")
}

// ---------------------------------------------------------------------------
// The heavy Turso statement.
// ---------------------------------------------------------------------------

struct TempDatabase(PathBuf);

impl TempDatabase {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("ideapot-serve-independence-{}.db", Uuid::new_v4())))
    }

    fn path(&self) -> &str {
        self.0.to_str().expect("utf-8 temp path")
    }
}

impl Drop for TempDatabase {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let mut name = self.0.clone().into_os_string();
            name.push(suffix);
            let _ = std::fs::remove_file(name);
        }
    }
}

fn heavy_sql(n: i64) -> String {
    format!(
        "WITH RECURSIVE t(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM t WHERE x<{n}) \
         SELECT sum(x) FROM t"
    )
}

fn heavy_sum(n: i64) -> i64 {
    n * (n + 1) / 2
}

/// Which production statement is the heavy one.
#[derive(Clone, Copy)]
enum Heavy {
    /// `commit::query` of a recursive-CTE aggregate.
    Query,
    /// `commit::execute` of an INSERT of the recursive CTE into a scratch table.
    Write,
}

fn insert_sql(table: &str, n: i64) -> String {
    format!(
        "INSERT INTO {table} SELECT x FROM (WITH RECURSIVE t(x) AS \
         (VALUES(1) UNION ALL SELECT x+1 FROM t WHERE x<{n}) SELECT x FROM t)"
    )
}

/// Creates the scratch table of a [`Heavy::Write`] through the production `execute`.
async fn prepare_heavy(connection: &::turso::Connection, heavy: Heavy, table: &str) {
    if let Heavy::Write = heavy {
        execute(
            connection,
            &format!("CREATE TABLE {table} (x INTEGER)"),
            vec![],
        )
        .await
        .expect("create the scratch table");
    }
}

/// Runs the heavy statement; returns when it finished and the sum of `1..=n`
/// it computed (for a write: the sum of the rows it inserted, read back after
/// the finish time was taken, after checking that exactly `n` rows exist).
async fn run_heavy(
    connection: &::turso::Connection,
    heavy: Heavy,
    table: &str,
    n: i64,
) -> (Instant, Result<i64, String>) {
    match heavy {
        Heavy::Query => {
            let outcome = query(connection, &heavy_sql(n), vec![]).await;
            let done = Instant::now();
            let outcome = match outcome {
                Ok(rows) => rows[0].integer(0).map_err(|error| format!("{error:?}")),
                Err(error) => Err(format!("{error:?}")),
            };
            (done, outcome)
        }
        Heavy::Write => {
            let written = execute(connection, &insert_sql(table, n), vec![]).await;
            let done = Instant::now();
            let outcome = match written {
                Ok(()) => inserted_sum(connection, table, n).await,
                Err(error) => Err(format!("{error:?}")),
            };
            (done, outcome)
        }
    }
}

/// The sum of the rows of `table`, provided it holds exactly `n` rows.
async fn inserted_sum(
    connection: &::turso::Connection,
    table: &str,
    n: i64,
) -> Result<i64, String> {
    let rows = query(
        connection,
        &format!("SELECT count(*), sum(x) FROM {table}"),
        vec![],
    )
    .await
    .map_err(|error| format!("{error:?}"))?;
    let count = rows[0].integer(0).map_err(|error| format!("{error:?}"))?;
    if count != n {
        return Err(format!("{table} holds {count} rows, expected {n}"));
    }
    rows[0].integer(1).map_err(|error| format!("{error:?}"))
}

/// Grows `n` until the production statement takes at least [`MIN_HEAVY`];
/// returns `(n, measured duration)`.
async fn calibrated_heavy(connection: &::turso::Connection, heavy: Heavy) -> (i64, Duration) {
    let mut n: i64 = 50_000;
    loop {
        let table = format!("calibration_{n}");
        prepare_heavy(connection, heavy, &table).await;
        let started = Instant::now();
        let (done, outcome) = run_heavy(connection, heavy, &table, n).await;
        let took = done.saturating_duration_since(started);
        assert_eq!(
            outcome,
            Ok(heavy_sum(n)),
            "the heavy statement must compute its sum (n = {n})"
        );
        if took >= MIN_HEAVY {
            return (n, took);
        }
        assert!(
            n < (1 << 31),
            "no statement size reached {} ms (n = {n}, last run {} ms)",
            millis(MIN_HEAVY),
            millis(took)
        );
        n *= 2;
    }
}

struct Overlap {
    start: Instant,
    heavy_done: Instant,
    probe_done: Instant,
    heavy: Result<i64, String>,
    probe: Result<(), String>,
    n: i64,
    calibrated: Duration,
}

/// On the current (serve-style) runtime: spawn the heavy production query as
/// task H, then the probe as task P, and record when each one finished.
async fn run_overlap<Fut>(probe: impl FnOnce() -> Fut) -> Overlap
where
    Fut: Future<Output = Result<(), String>> + Send + 'static,
{
    run_overlap_with(Heavy::Query, probe).await
}

/// [`run_overlap`] with the heavy task chosen.
async fn run_overlap_with<Fut>(heavy: Heavy, probe: impl FnOnce() -> Fut) -> Overlap
where
    Fut: Future<Output = Result<(), String>> + Send + 'static,
{
    const TABLE: &str = "heavy_rows";
    let database = TempDatabase::new();
    let opened = ::turso::Builder::new_local(database.path())
        .build()
        .await
        .expect("open the turso database");
    let connection = crate::turso::connect(&opened).expect("connect to the turso database");
    let (n, calibrated) = calibrated_heavy(&connection, heavy).await;
    prepare_heavy(&connection, heavy, TABLE).await;
    let probe = probe();

    let start = Instant::now();
    // The probe starts only once the heavy task's first poll has begun, so the
    // probe can never run ahead of the work it must not wait for.
    let (began, heavy_began) = tokio::sync::oneshot::channel::<()>();
    let heavy = tokio::spawn(async move {
        let _ = began.send(());
        run_heavy(&connection, heavy, TABLE, n).await
    });
    let probe = tokio::spawn(async move {
        heavy_began.await.expect("the heavy task began");
        let outcome = probe.await;
        (Instant::now(), outcome)
    });
    let (heavy_done, heavy) = heavy.await.expect("heavy task");
    let (probe_done, probe) = probe.await.expect("probe task");
    drop(opened);
    drop(database);
    Overlap {
        start,
        heavy_done,
        probe_done,
        heavy,
        probe,
        n,
        calibrated,
    }
}

/// P must finish before H and within a quarter of H's duration.
fn assert_probe_overlaps_heavy(case: &str, overlap: &Overlap) {
    let heavy = overlap.heavy_done.saturating_duration_since(overlap.start);
    let waited = overlap.probe_done.saturating_duration_since(overlap.start);
    let bound = heavy / 4;
    let context = format!(
        "{case}: T = {} ms (heavy statement on the serve-style thread, n = {}, calibrated {} ms, \
         minimum {} ms), bound = {} ms (a quarter of T), measured wait of the probe = {} ms",
        millis(heavy),
        overlap.n,
        millis(overlap.calibrated),
        millis(MIN_HEAVY),
        millis(bound),
        millis(waited),
    );
    assert_eq!(
        overlap.heavy,
        Ok(heavy_sum(overlap.n)),
        "the heavy statement must succeed; {context}"
    );
    assert_eq!(overlap.probe, Ok(()), "the probe must succeed; {context}");
    assert!(
        heavy >= Duration::from_millis(300),
        "the heavy statement must hold its thread for at least 300 ms; {context}"
    );
    assert!(
        overlap.probe_done < overlap.heavy_done,
        "the probe finished only after the heavy statement; {context}"
    );
    assert!(
        waited <= bound,
        "the probe waited longer than the bound; {context}"
    );
}

// ---------------------------------------------------------------------------
// The tests.
// ---------------------------------------------------------------------------

/// The thread that first opened the pooled connection is held; a record call
/// from another thread must not wait for it.
#[test]
fn a_held_connection_owner_thread_does_not_delay_a_record_call_from_another_thread() {
    let stub = S3Stub::start();
    let record = record_for(&stub);
    let gate = Gate::new();
    let _held = ServeThread::spawn(gate.clone(), {
        let record = record.clone();
        let gate = gate.clone();
        move || async move {
            match record.head().await {
                Ok(_) => {
                    // Synchronous work on the thread that owns the pooled connection.
                    gate.hold(HOLD);
                    // Let the connection task answer a request that arrived meanwhile.
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(error) => gate.fail(format!("the owner's own call failed: {error}")),
            }
        }
    });
    if let Err(reason) = gate.wait_entered(SETUP_LIMIT) {
        panic!(
            "the connection owner was not held (T = {} ms, bound = {} ms): {reason}",
            millis(HOLD),
            millis(BOUND)
        );
    }

    let accepted_before = stub.accepted_connections();
    let caller = caller_runtime();
    let started = Instant::now();
    let result = caller.block_on(record.head());
    let waited = started.elapsed();
    let finished_during_hold = !gate.is_over();
    let context = format!(
        "T = {} ms (owner thread held), bound = {} ms, measured wait of head() from another \
         thread = {} ms, finished before the release = {finished_during_hold}, \
         result = {:?}, connections the stub accepted = {}",
        millis(HOLD),
        millis(BOUND),
        millis(waited),
        result.as_ref().map(|head| head.is_some()),
        stub.accepted_connections(),
    );
    assert!(
        waited < BOUND,
        "a record call from another thread waited for the held connection owner; {context}"
    );
    assert!(
        finished_during_hold,
        "the record call finished only after the owner was released; {context}"
    );
    assert!(
        matches!(result, Ok(None)),
        "the record call must read the empty record; {context}"
    );
    assert_eq!(
        stub.accepted_connections(),
        accepted_before,
        "the record call must reuse the owner's pooled connection, not open its own; {context}"
    );
}

/// One heavy production Turso query and an unrelated task on one serve-style
/// runtime: the task must not wait for the query.
#[test]
fn a_heavy_turso_query_does_not_hold_an_unrelated_task_on_the_same_serve_thread() {
    let serve = ServeThread::spawn(Gate::new(), || run_overlap(|| async { Ok(()) }));
    let overlap = serve.finish();
    assert_probe_overlaps_heavy("unrelated task beside a heavy query", &overlap);
}

/// One heavy production Turso write (`commit::execute`) and an unrelated task
/// on one serve-style runtime: the task must not wait for the write.
#[test]
fn a_heavy_turso_write_does_not_hold_an_unrelated_task_on_the_same_serve_thread() {
    let serve = ServeThread::spawn(Gate::new(), || {
        run_overlap_with(Heavy::Write, || async { Ok(()) })
    });
    let overlap = serve.finish();
    assert_probe_overlaps_heavy("unrelated task beside a heavy write", &overlap);
}

/// A record call and a heavy production Turso query on the same serve-style
/// thread, the connection having been opened elsewhere: the record call must
/// finish before the query ends.
#[test]
fn a_heavy_turso_query_does_not_hold_a_record_call_on_the_same_serve_thread() {
    let stub = S3Stub::start();
    let record = record_for(&stub);
    // The pooled connection is opened (and, on the baseline, owned) by this
    // runtime, which stays free; the serve-style thread only issues a call.
    let owner = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("owner runtime");
    owner
        .block_on(record.head())
        .expect("the owner opens the pooled connection");

    let serve = ServeThread::spawn(Gate::new(), {
        let record = record.clone();
        move || {
            run_overlap(move || async move {
                record
                    .head()
                    .await
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })
        }
    });
    let overlap = serve.finish();
    assert_probe_overlaps_heavy(
        &format!(
            "record call beside a heavy query (stub accepted {} connections)",
            stub.accepted_connections()
        ),
        &overlap,
    );
}
