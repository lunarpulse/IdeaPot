use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ideapot_application::ports::change_feed::{ChangeDoorbell, ChangeFeedError};
use ideapot_application::testkit::change_feed_stub::ScriptedChangeFeed;
use ideapot_server::changefeed::{forward_changefeed, run_reconnecting_forwarder};
use ideapot_server::sse::{SseHub, SseSignal};

#[test]
fn changefeed_notifications_forward_only_cursor_doorbells() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let hub = Arc::new(SseHub::new(4));
        let mut receiver = hub.subscribe();
        let feed = ScriptedChangeFeed::new(vec![
            Ok(ChangeDoorbell { cursor: 7 }),
            Ok(ChangeDoorbell { cursor: 11 }),
        ]);

        assert_eq!(
            forward_changefeed(feed, Arc::clone(&hub)).await,
            Err(ChangeFeedError::Closed)
        );
        assert_eq!(
            receiver.recv().await.expect("first doorbell"),
            SseSignal::DurableDoorbell(7)
        );
        assert_eq!(
            receiver.recv().await.expect("second doorbell"),
            SseSignal::DurableDoorbell(11)
        );
    });
}

/// A transient connect failure (attempt 0) and a stream failure (attempt 1)
/// must not permanently stop the supervisor: the third attempt's doorbell still
/// reaches the hub after the recoveries. This guards the "a forwarder error
/// cannot permanently stop future reconnect attempts" contract.
#[test]
fn reconnecting_forwarder_recovers_after_transient_errors() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let hub = Arc::new(SseHub::new(4));
        let mut receiver = hub.subscribe();

        let attempt = Arc::new(AtomicUsize::new(0));
        let attempt_for_factory = Arc::clone(&attempt);
        let connect = move || {
            let n = attempt_for_factory.fetch_add(1, Ordering::SeqCst);
            let result: Result<ScriptedChangeFeed, ChangeFeedError> = match n {
                // 1st attempt: the LISTEN/NOTIFY connection itself fails.
                0 => Err(ChangeFeedError::Storage("transient connect failure".into())),
                // 2nd attempt: the stream ends immediately (e.g. server restarted).
                1 => Ok(ScriptedChangeFeed::new(vec![Err(ChangeFeedError::Closed)])),
                // 3rd+ attempt: a real doorbell arrives, then the stream ends.
                _ => Ok(ScriptedChangeFeed::new(vec![
                    Ok(ChangeDoorbell { cursor: 99 }),
                    Err(ChangeFeedError::Closed),
                ])),
            };
            Box::pin(async move { result })
                as Pin<Box<dyn Future<Output = Result<ScriptedChangeFeed, ChangeFeedError>> + Send>>
        };

        // Zero backoff keeps the recovery path deterministic and instant.
        let _supervisor = tokio::spawn(run_reconnecting_forwarder(
            connect,
            || Duration::ZERO,
            Arc::clone(&hub),
        ));

        let signal = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
            .await
            .expect("recovery doorbell should arrive within timeout")
            .expect("receiver channel should remain open");

        assert_eq!(signal, SseSignal::DurableDoorbell(99));
        // The doorbell only arrives on the 3rd connect, proving the supervisor
        // advanced past the connect failure (attempt 0) and stream failure
        // (attempt 1) rather than giving up.
        assert!(attempt.load(Ordering::SeqCst) >= 3);
    });
}
