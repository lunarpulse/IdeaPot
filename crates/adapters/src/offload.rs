// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Process-wide runtimes that keep store I/O off the serve-pool threads.
//!
//! The serve pool runs each request on a single-thread runtime, so anything
//! that holds such a thread (synchronous work in a server function) also holds
//! every task that shares it. Two kinds of work are moved off those threads,
//! each on a runtime of its own:
//!
//! - [`Offload::spawn_async`]: a future runs on a multi-thread runtime with two
//!   async workers and the default blocking pool (the recovery record client,
//!   its pooled connections, and the DNS lookups and other blocking work of its
//!   HTTP stack).
//! - [`Offload::poll_blocking`]: a future whose polls do synchronous work (a
//!   whole Turso port call, see `turso::Offloaded`, or a single statement
//!   outside one) is polled on the bounded blocking pool of a second,
//!   never-driven current-thread runtime; [`in_job`] tells the statements of a
//!   port call that they already run there. The two runtimes share no blocking
//!   pool, so DNS and other blocking work of the record client no longer
//!   queues behind statement jobs, and statement jobs no longer queue behind it.
//!
//! Both are bounded by a semaphore: past the bound a caller waits cooperatively
//! (an await, no thread held, nothing queued) for a slot, in arrival order.

// With only one of the two features on, the other entry point is unused.
#![cfg_attr(not(all(feature = "turso", feature = "s3")), allow(dead_code))]

use std::{
    cell::Cell,
    future::Future,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock,
    },
    task::{Context, Poll, Wake, Waker},
};

use tokio::{
    runtime::{Builder, Handle, Runtime},
    sync::{Notify, Semaphore},
    task::{JoinError, JoinHandle},
};

/// Async workers of the runtime: enough for the record's few calls in flight.
const ASYNC_WORKERS: usize = 2;
/// In-flight `spawn_async` futures of the process-wide instance.
const ASYNC_IN_FLIGHT: usize = 64;
/// In-flight `poll_blocking` jobs per blocking thread of the process-wide
/// instance (queued or running; a Pending statement holds none).
const BLOCKING_JOBS_PER_THREAD: usize = 8;

thread_local! {
    /// `true` while this thread polls a [`Offload::poll_blocking`] future.
    static IN_JOB: Cell<bool> = const { Cell::new(false) };
    /// The counter of the measured call, if one is running on this thread
    /// (test instrument: a port call is one hop, not one per statement). A
    /// job inherits its submitter's counter, so a submission made from a pool
    /// thread is counted too.
    #[cfg(test)]
    static MEASURE: std::cell::RefCell<Option<Arc<std::sync::atomic::AtomicUsize>>> =
        const { std::cell::RefCell::new(None) };
}

/// Whether the caller is already running inside a [`Offload::poll_blocking`]
/// poll, on a pool thread: further statements of the same port call step right
/// there instead of hopping again.
pub(crate) fn in_job() -> bool {
    IN_JOB.with(Cell::get)
}

/// Counts the `poll_blocking` submissions made while it lives, by the calling
/// thread and by the jobs they started.
#[cfg(test)]
pub(crate) struct HopCount(Arc<std::sync::atomic::AtomicUsize>);

#[cfg(test)]
impl HopCount {
    pub(crate) fn start() -> Self {
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        MEASURE.with(|measure| *measure.borrow_mut() = Some(counter.clone()));
        Self(counter)
    }

    pub(crate) fn hops(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
impl Drop for HopCount {
    fn drop(&mut self) {
        MEASURE.with(|measure| *measure.borrow_mut() = None);
    }
}

/// Makes a job's thread count into its submitter's counter for the job's poll.
#[cfg(test)]
struct MeasureScope(Option<Arc<std::sync::atomic::AtomicUsize>>);

#[cfg(test)]
impl MeasureScope {
    fn enter(counter: Option<Arc<std::sync::atomic::AtomicUsize>>) -> Self {
        Self(MEASURE.with(|measure| measure.replace(counter)))
    }
}

#[cfg(test)]
impl Drop for MeasureScope {
    fn drop(&mut self) {
        MEASURE.with(|measure| *measure.borrow_mut() = self.0.take());
    }
}

/// Marks the thread as inside a poll for the duration of the scope.
struct JobScope(bool);

impl JobScope {
    fn enter() -> Self {
        Self(IN_JOB.with(|flag| flag.replace(true)))
    }
}

impl Drop for JobScope {
    fn drop(&mut self) {
        IN_JOB.with(|flag| flag.set(self.0));
    }
}

/// The offloaded work could not run or did not finish.
#[derive(Debug)]
pub(crate) enum OffloadError {
    /// The runtime could not start, or the task failed or panicked.
    Unavailable(String),
}

impl std::fmt::Display for OffloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(f, "offload unavailable: {reason}"),
        }
    }
}

fn failed(error: impl std::fmt::Display) -> OffloadError {
    OffloadError::Unavailable(error.to_string())
}

/// A task that panicked or was aborted. Only the class is kept: a Tokio
/// `JoinError` prints the panic payload, which can carry a credential or a
/// statement, and this message reaches the port error callers log and map.
fn task_failed(error: &JoinError) -> OffloadError {
    OffloadError::Unavailable(
        if error.is_panic() {
            "the task panicked"
        } else {
            "the task was cancelled"
        }
        .to_owned(),
    )
}

/// Aborts the task when the caller that awaits it is dropped. A finished task
/// ignores the abort.
struct AbortOnDrop<T>(JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Tells a queued blocking job that its caller is gone.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// A waker that remembers a wake-up, so one that arrives while the job is
/// still running is not lost.
struct NotifyWaker(Notify);

impl Wake for NotifyWaker {
    fn wake(self: Arc<Self>) {
        self.0.notify_one();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.notify_one();
    }
}

/// Two runtimes and two in-flight bounds: an async runtime for
/// `spawn_async` and a blocking-only runtime for `poll_blocking`.
pub(crate) struct Offload {
    /// The async runtime; `None` only while dropping.
    runtime: Option<Runtime>,
    /// Current-thread runtime that is never driven: only its blocking pool is
    /// used. `None` only while dropping.
    blocking_runtime: Option<Runtime>,
    handle: Handle,
    blocking_handle: Handle,
    blocking: Arc<Semaphore>,
    asynchronous: Arc<Semaphore>,
}

impl Offload {
    /// An async runtime with [`ASYNC_WORKERS`] workers and the default blocking
    /// limit (serves `spawn_async`), and a separate blocking-only runtime with
    /// at most `blocking_threads` blocking threads (serves `poll_blocking`);
    /// `blocking_in_flight` and `async_in_flight` bound the jobs of each kind
    /// that are queued or running.
    pub(crate) fn new(
        blocking_threads: usize,
        blocking_in_flight: usize,
        async_in_flight: usize,
    ) -> Result<Self, String> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(ASYNC_WORKERS)
            .thread_name("ideapot-record-io")
            .enable_all()
            .build()
            .map_err(|error| format!("runtime could not start: {error}"))?;
        let blocking_runtime = Builder::new_current_thread()
            .max_blocking_threads(blocking_threads)
            .thread_name("ideapot-store-step")
            .build()
            .map_err(|error| format!("blocking runtime could not start: {error}"))?;
        Ok(Self {
            handle: runtime.handle().clone(),
            blocking_handle: blocking_runtime.handle().clone(),
            runtime: Some(runtime),
            blocking_runtime: Some(blocking_runtime),
            blocking: Arc::new(Semaphore::new(blocking_in_flight)),
            asynchronous: Arc::new(Semaphore::new(async_in_flight)),
        })
    }

    /// The process-wide instance, started on first use: `clamp(parallelism, 2,
    /// 16)` threads in the blocking-only runtime (statement jobs; the async
    /// runtime keeps its own default blocking pool for DNS and other blocking
    /// work of the record client), [`BLOCKING_JOBS_PER_THREAD`] in-flight jobs
    /// per thread and [`ASYNC_IN_FLIGHT`] in-flight async futures.
    pub(crate) fn shared() -> Result<&'static Self, OffloadError> {
        static SHARED: LazyLock<Result<Offload, String>> = LazyLock::new(|| {
            let threads = std::thread::available_parallelism()
                .map_or(2, std::num::NonZeroUsize::get)
                .clamp(2, 16);
            Offload::new(threads, threads * BLOCKING_JOBS_PER_THREAD, ASYNC_IN_FLIGHT)
        });
        SHARED.as_ref().map_err(failed)
    }

    /// Runs `fut` on the async runtime's workers. At the in-flight bound the caller
    /// waits for a slot (an await; waiters are served in arrival order). If the
    /// caller is dropped, `fut` is aborted at its next await point and its slot
    /// is released. A panic or abort of `fut` is `Unavailable`.
    pub(crate) async fn spawn_async<F>(&self, fut: F) -> Result<F::Output, OffloadError>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let permit = self
            .asynchronous
            .clone()
            .acquire_owned()
            .await
            .map_err(failed)?;
        let mut task = AbortOnDrop(self.handle.spawn(async move {
            let _permit = permit;
            fut.await
        }));
        (&mut task.0).await.map_err(|error| task_failed(&error))
    }

    /// Polls `fut` on the blocking-only runtime's pool, once per job: a job holds a slot and
    /// a thread only while one poll runs. A future that returns Pending gives
    /// its thread back and is polled again by a new job after it was woken, so
    /// waiting for a lock holder never occupies a pool thread. At the in-flight
    /// bound the caller waits for a slot (an await; arrival order). If the
    /// caller is dropped, a job still queued does not poll, and no later job is
    /// started; a poll already running finishes. A panic in a poll is
    /// `Unavailable`. The polled future must not need a Tokio driver (timer,
    /// I/O, spawn): the blocking runtime is never driven; Turso statements do
    /// not (busy waits are yielded, not timed).
    pub(crate) async fn poll_blocking<F>(&self, fut: F) -> Result<F::Output, OffloadError>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        #[cfg(test)]
        let measure = MEASURE.with(|measure| measure.borrow().clone());
        #[cfg(test)]
        if let Some(counter) = &measure {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let _cancel = CancelOnDrop(cancelled.clone());
        let woken = Arc::new(NotifyWaker(Notify::new()));
        let waker = Waker::from(woken.clone());
        let mut fut = Box::pin(fut);
        loop {
            let permit = self
                .blocking
                .clone()
                .acquire_owned()
                .await
                .map_err(failed)?;
            let (job_waker, job_cancelled) = (waker.clone(), cancelled.clone());
            #[cfg(test)]
            let job_measure = measure.clone();
            let job = self.blocking_handle.spawn_blocking(move || {
                let _permit = permit;
                #[cfg(test)]
                let _measure = MeasureScope::enter(job_measure);
                if job_cancelled.load(Ordering::Acquire) {
                    return (fut, Poll::Pending);
                }
                let poll = {
                    let _scope = JobScope::enter();
                    fut.as_mut().poll(&mut Context::from_waker(&job_waker))
                };
                (fut, poll)
            });
            let (returned, poll): (Pin<Box<F>>, Poll<F::Output>) =
                job.await.map_err(|error| task_failed(&error))?;
            match poll {
                Poll::Ready(output) => return Ok(output),
                Poll::Pending => {
                    fut = returned;
                    woken.0.notified().await;
                }
            }
        }
    }
}

impl Drop for Offload {
    /// Does not wait for running jobs, so it may be dropped inside async code.
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
        if let Some(runtime) = self.blocking_runtime.take() {
            runtime.shutdown_background();
        }
    }
}

// The clock is a test instrument here (deadlines and timings).
#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;
    use std::{
        sync::{atomic::AtomicUsize, mpsc, Mutex},
        time::{Duration, Instant},
    };

    const DEADLINE: Duration = Duration::from_secs(20);

    /// Runs `test` on a current-thread runtime of its own thread (as a serve
    /// thread would) and fails, instead of hanging, when it does not finish.
    fn run<F: Future<Output = ()>>(test: impl FnOnce() -> F + Send + 'static) {
        let worker = std::thread::spawn(move || {
            Builder::new_current_thread()
                .build()
                .unwrap()
                .block_on(test());
        });
        let start = Instant::now();
        while !worker.is_finished() {
            assert!(start.elapsed() < DEADLINE, "the test did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        worker.join().unwrap();
    }

    /// A future whose single poll sleeps, as a statement's synchronous step does.
    struct Step {
        running: Arc<AtomicUsize>,
        most: Arc<AtomicUsize>,
        started: Arc<Mutex<Vec<usize>>>,
        index: usize,
    }

    impl Future for Step {
        type Output = usize;

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<usize> {
            let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(now, Ordering::SeqCst);
            self.started.lock().unwrap().push(self.index);
            std::thread::sleep(Duration::from_millis(10));
            self.running.fetch_sub(1, Ordering::SeqCst);
            Poll::Ready(self.index)
        }
    }

    #[test]
    fn blocking_jobs_beyond_the_bound_wait_and_all_finish() {
        run(|| async {
            let offload = Arc::new(Offload::new(4, 2, 2).unwrap());
            let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            let started = Arc::new(Mutex::new(Vec::new()));
            let jobs: Vec<_> = (0..8)
                .map(|index| {
                    let offload = offload.clone();
                    let step = Step {
                        running: running.clone(),
                        most: most.clone(),
                        started: started.clone(),
                        index,
                    };
                    tokio::spawn(async move { offload.poll_blocking(step).await.unwrap() })
                })
                .collect();
            for (index, job) in jobs.into_iter().enumerate() {
                assert_eq!(job.await.unwrap(), index);
            }
            assert!(
                most.load(Ordering::SeqCst) <= 2,
                "more jobs ran than the bound"
            );
            assert_eq!(started.lock().unwrap().len(), 8);
        });
    }

    #[test]
    fn a_bound_of_one_runs_blocking_jobs_one_at_a_time_in_arrival_order() {
        run(|| async {
            let offload = Arc::new(Offload::new(4, 1, 1).unwrap());
            let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            let started = Arc::new(Mutex::new(Vec::new()));
            let jobs: Vec<_> = (0..6)
                .map(|index| {
                    let offload = offload.clone();
                    let step = Step {
                        running: running.clone(),
                        most: most.clone(),
                        started: started.clone(),
                        index,
                    };
                    tokio::spawn(async move { offload.poll_blocking(step).await.unwrap() })
                })
                .collect();
            for job in jobs {
                job.await.unwrap();
            }
            assert_eq!(most.load(Ordering::SeqCst), 1);
            assert_eq!(*started.lock().unwrap(), (0..6).collect::<Vec<_>>());
        });
    }

    #[test]
    fn async_futures_beyond_the_bound_wait_and_start_in_arrival_order() {
        run(|| async {
            let offload = Arc::new(Offload::new(2, 2, 1).unwrap());
            let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            let started = Arc::new(Mutex::new(Vec::new()));
            let jobs: Vec<_> = (0..6)
                .map(|index| {
                    let offload = offload.clone();
                    let (running, most, started) = (running.clone(), most.clone(), started.clone());
                    tokio::spawn(async move {
                        offload
                            .spawn_async(async move {
                                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                                most.fetch_max(now, Ordering::SeqCst);
                                started.lock().unwrap().push(index);
                                tokio::task::yield_now().await;
                                running.fetch_sub(1, Ordering::SeqCst);
                                index
                            })
                            .await
                            .unwrap()
                    })
                })
                .collect();
            for (index, job) in jobs.into_iter().enumerate() {
                assert_eq!(job.await.unwrap(), index);
            }
            assert_eq!(most.load(Ordering::SeqCst), 1);
            assert_eq!(*started.lock().unwrap(), (0..6).collect::<Vec<_>>());
        });
    }

    /// Records that it was polled.
    struct Probe(Arc<AtomicBool>);

    impl Future for Probe {
        type Output = ();

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
            self.0.store(true, Ordering::SeqCst);
            Poll::Ready(())
        }
    }

    /// One poll that blocks its thread until released.
    struct Hold {
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
    }

    impl Future for Hold {
        type Output = ();

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
            self.entered.send(()).unwrap();
            self.release.recv_timeout(DEADLINE).unwrap();
            Poll::Ready(())
        }
    }

    #[test]
    fn a_queued_blocking_job_of_a_dropped_caller_never_runs() {
        run(|| async {
            let offload = Arc::new(Offload::new(1, 4, 1).unwrap());
            let (entered, entered_rx) = mpsc::channel();
            let (release_tx, release) = mpsc::channel();
            let holder = {
                let offload = offload.clone();
                tokio::spawn(async move { offload.poll_blocking(Hold { entered, release }).await })
            };
            let ran = Arc::new(AtomicBool::new(false));
            let queued = {
                let (offload, probe) = (offload.clone(), Probe(ran.clone()));
                tokio::spawn(async move { offload.poll_blocking(probe).await })
            };
            // Both callers submit their first job; the only thread is held.
            tokio::task::yield_now().await;
            entered_rx.recv_timeout(DEADLINE).unwrap();
            queued.abort();
            assert!(queued.await.unwrap_err().is_cancelled());
            release_tx.send(()).unwrap();
            holder.await.unwrap().unwrap();
            // Jobs run in order on the one thread: the pool is idle again after this.
            offload
                .poll_blocking(Probe(Arc::new(AtomicBool::new(false))))
                .await
                .unwrap();
            assert!(!ran.load(Ordering::SeqCst), "a dropped caller's job ran");
        });
    }

    /// Pending forever; tells when it starts and when it is dropped.
    struct Dropped(mpsc::Sender<()>);

    impl Drop for Dropped {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }

    #[test]
    fn a_dropped_caller_aborts_its_async_task_and_frees_the_slot() {
        run(|| async {
            let offload = Arc::new(Offload::new(1, 1, 1).unwrap());
            let (started, started_rx) = mpsc::channel();
            let (dropped, dropped_rx) = mpsc::channel();
            let caller = {
                let offload = offload.clone();
                tokio::spawn(async move {
                    offload
                        .spawn_async(async move {
                            let _guard = Dropped(dropped);
                            started.send(()).unwrap();
                            std::future::pending::<()>().await;
                        })
                        .await
                })
            };
            tokio::task::yield_now().await;
            started_rx.recv_timeout(DEADLINE).unwrap();
            caller.abort();
            assert!(caller.await.unwrap_err().is_cancelled());
            assert_eq!(dropped_rx.recv_timeout(DEADLINE), Ok(()));
            // The bound is one: this only finishes if the slot came back.
            assert_eq!(offload.spawn_async(async { 7 }).await.unwrap(), 7);
        });
    }

    /// Pending until `open` is set; its waker is handed to the setter.
    struct Gate {
        open: Arc<AtomicBool>,
        waker: Arc<Mutex<Option<Waker>>>,
    }

    impl Future for Gate {
        type Output = &'static str;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            if self.open.load(Ordering::SeqCst) {
                return Poll::Ready("waiter");
            }
            *self.waker.lock().unwrap() = Some(cx.waker().clone());
            if self.open.load(Ordering::SeqCst) {
                return Poll::Ready("waiter");
            }
            Poll::Pending
        }
    }

    /// Opens the gate and wakes its waiter, in one poll.
    struct Open {
        open: Arc<AtomicBool>,
        waker: Arc<Mutex<Option<Waker>>>,
    }

    impl Future for Open {
        type Output = &'static str;

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
            self.open.store(true, Ordering::SeqCst);
            if let Some(waker) = self.waker.lock().unwrap().take() {
                waker.wake();
            }
            Poll::Ready("holder")
        }
    }

    #[test]
    fn a_pending_job_gives_its_thread_back() {
        run(|| async {
            // One blocking thread: the waiter must not keep it while Pending,
            // or the holder's queued job could never run.
            let offload = Arc::new(Offload::new(1, 4, 1).unwrap());
            let open = Arc::new(AtomicBool::new(false));
            let waker = Arc::new(Mutex::new(None));
            let waiter = {
                let (offload, gate) = (
                    offload.clone(),
                    Gate {
                        open: open.clone(),
                        waker: waker.clone(),
                    },
                );
                tokio::spawn(async move { offload.poll_blocking(gate).await.unwrap() })
            };
            // The waiter's first job is polled before the holder's is queued.
            tokio::task::yield_now().await;
            let holder = {
                let offload = offload.clone();
                tokio::spawn(
                    async move { offload.poll_blocking(Open { open, waker }).await.unwrap() },
                )
            };
            assert_eq!(holder.await.unwrap(), "holder");
            assert_eq!(waiter.await.unwrap(), "waiter");
        });
    }

    /// Reports the thread that polls it.
    struct Where;

    impl Future for Where {
        type Output = std::thread::ThreadId;

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
            Poll::Ready(std::thread::current().id())
        }
    }

    #[test]
    fn jobs_run_off_the_calling_thread() {
        run(|| async {
            let offload = Offload::new(1, 1, 1).unwrap();
            let caller = std::thread::current().id();
            assert_ne!(offload.poll_blocking(Where).await.unwrap(), caller);
            assert_ne!(offload.spawn_async(Where).await.unwrap(), caller);
        });
    }

    #[test]
    fn the_job_flag_is_set_while_a_job_polls_and_restored_after_every_scope() {
        assert!(!in_job(), "not inside a job on a plain thread");
        {
            let _outer = JobScope::enter();
            assert!(in_job());
            drop(JobScope::enter());
            assert!(in_job(), "a nested scope restores the outer one");
        }
        assert!(!in_job());
        let panicked = std::panic::catch_unwind(|| {
            let _scope = JobScope::enter();
            panic!("poll");
        });
        assert!(panicked.is_err());
        assert!(!in_job(), "a panic in a poll restores the flag");
        run(|| async {
            let offload = Offload::new(1, 1, 1).unwrap();
            let seen = offload
                .poll_blocking(std::future::poll_fn(|_| Poll::Ready(in_job())))
                .await
                .unwrap();
            assert!(seen, "a job's poll runs inside the job scope");
            assert!(!in_job(), "the caller's thread is not inside a job");
        });
    }

    #[test]
    fn a_panicking_job_is_unavailable() {
        run(|| async {
            let offload = Offload::new(1, 1, 1).unwrap();
            let blocking = offload
                .poll_blocking(std::future::poll_fn(|_| -> Poll<()> { panic!("poll") }))
                .await;
            assert!(matches!(blocking, Err(OffloadError::Unavailable(_))));
            assert_eq!(
                blocking.unwrap_err().to_string(),
                "offload unavailable: the task panicked",
                "the panic payload is not echoed"
            );
            let asynchronous = offload
                .spawn_async(async {
                    panic!("task");
                })
                .await;
            assert!(matches!(asynchronous, Err(OffloadError::Unavailable(_))));
            assert_eq!(
                asynchronous.unwrap_err().to_string(),
                "offload unavailable: the task panicked"
            );
            // Both slots came back.
            assert!(offload.poll_blocking(Where).await.is_ok());
            assert!(offload.spawn_async(Where).await.is_ok());
        });
    }
}
