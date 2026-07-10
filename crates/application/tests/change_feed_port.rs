use ideapot_application::ports::change_feed::{ChangeDoorbell, ChangeFeedError, ChangeFeedPort};
use ideapot_application::testkit::change_feed_stub::ScriptedChangeFeed;

#[tokio::test]
async fn scripted_change_feed_carries_only_cursor_doorbells() {
    let mut feed = ScriptedChangeFeed::new(vec![
        Ok(ChangeDoorbell { cursor: 7 }),
        Ok(ChangeDoorbell { cursor: 11 }),
    ]);

    assert_eq!(feed.next_change().await, Ok(ChangeDoorbell { cursor: 7 }));
    assert_eq!(feed.next_change().await, Ok(ChangeDoorbell { cursor: 11 }));
    assert_eq!(feed.next_change().await, Err(ChangeFeedError::Closed));
}

#[tokio::test]
async fn scripted_change_feed_surfaces_failures_without_fake_events() {
    let mut feed = ScriptedChangeFeed::new(vec![Err(ChangeFeedError::Storage(
        "listener disconnected".to_owned(),
    ))]);

    assert_eq!(
        feed.next_change().await,
        Err(ChangeFeedError::Storage("listener disconnected".to_owned()))
    );
    assert_eq!(feed.next_change().await, Err(ChangeFeedError::Closed));
}
