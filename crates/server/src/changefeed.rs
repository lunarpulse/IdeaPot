use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ideapot_adapters::changefeed::PgChangeFeed;
use ideapot_application::ports::change_feed::{ChangeFeedError, ChangeFeedPort};
use sqlx::postgres::PgPool;

use crate::sse::SseHub;

/// Forward every cursor doorbell from a single feed to the SSE hub until the
/// feed ends with an error.
///
/// This is the per-connection primitive; it returns as soon as the underlying
/// feed fails. The reconnecting supervisor ([`spawn_reconnecting_forwarder`])
/// wraps it so a single failure never halts delivery permanently.
pub async fn forward_changefeed<F>(mut feed: F, hub: Arc<SseHub>) -> Result<(), ChangeFeedError>
where
    F: ChangeFeedPort,
{
    loop {
        let doorbell = feed.next_change().await?;
        hub.ring(doorbell.cursor);
    }
}

/// A boxed, reconnectable feed factory: each call produces one fresh connect
/// attempt. Boxing erases the concrete future type so the supervisor can stay
/// generic over any [`ChangeFeedPort`].
type ConnectFactory<F> = Pin<Box<dyn Future<Output = Result<F, ChangeFeedError>> + Send>>;

/// Initial delay before the first reconnect attempt.
pub const INITIAL_RECONNECT_BACKOFF: Duration = Duration::from_millis(250);
/// Upper bound on the reconnect delay; exponential backoff doubles until here.
pub const MAX_RECONNECT_BACKOFF: Duration = Duration::from_secs(30);

/// Reconnecting supervisor loop for the Postgres `LISTEN/NOTIFY` change feed.
///
/// On every iteration it (re)connects a feed via `connect`, forwards its cursor
/// doorbells to the SSE hub, and — when the connect or the stream errors — backs
/// off for the duration returned by `next_backoff` and reconnects again. The loop
/// never exits, so no single transient error can permanently stop future
/// reconnect attempts.
pub async fn run_reconnecting_forwarder<F, B>(
    mut connect: impl FnMut() -> ConnectFactory<F>,
    mut next_backoff: B,
    hub: Arc<SseHub>,
) where
    F: ChangeFeedPort,
    B: FnMut() -> Duration,
{
    loop {
        match connect().await {
            Ok(feed) => {
                if let Err(error) = forward_changefeed(feed, Arc::clone(&hub)).await {
                    eprintln!(
                        "changefeed forwarder: stream lost ({error}); reconnecting after backoff"
                    );
                }
            }
            Err(error) => {
                eprintln!("changefeed forwarder: connect failed ({error}); retrying after backoff");
            }
        }
        tokio::time::sleep(next_backoff()).await;
    }
}

/// Process-wide guard ensuring exactly one supervised forwarder is started, even
/// if the Dioxus router-factory closure runs more than once. The forwarder is
/// spawned at runtime (inside the serving tokio runtime), so this is a
/// runtime-initialized flag rather than a value known at declaration — hence a
/// plain `OnceLock` rather than `LazyLock`.
static SUPERVISOR_STARTED: OnceLock<()> = OnceLock::new();

/// Start the production Postgres `LISTEN/NOTIFY` → [`SseHub`] forwarder exactly
/// once per process, on the current tokio runtime.
///
/// Must be called from within a tokio runtime context (the server binary invokes
/// it from inside the Dioxus serving closure). Transient connect/stream errors
/// back off exponentially up to [`MAX_RECONNECT_BACKOFF`] and reconnect forever,
/// so a forwarder error can never permanently stop future reconnect attempts.
/// Subsequent calls are no-ops (see [`SUPERVISOR_STARTED`]).
pub fn spawn_reconnecting_forwarder(pool: PgPool, hub: Arc<SseHub>) {
    if SUPERVISOR_STARTED.set(()).is_err() {
        return;
    }
    let connect = move || {
        let pool = pool.clone();
        Box::pin(async move { PgChangeFeed::connect(&pool).await }) as ConnectFactory<PgChangeFeed>
    };
    let mut delay = INITIAL_RECONNECT_BACKOFF;
    let backoff = move || {
        let current = delay;
        delay = (delay * 2).min(MAX_RECONNECT_BACKOFF);
        current
    };
    tokio::spawn(run_reconnecting_forwarder(connect, backoff, hub));
}
