use async_trait::async_trait;
use ideapot_application::ports::change_feed::{ChangeDoorbell, ChangeFeedError, ChangeFeedPort};
use sqlx::postgres::{PgListener, PgPool};

pub const CHANGEFEED_CHANNEL: &str = "ideapot_events";

pub struct PgChangeFeed {
    listener: PgListener,
}

impl PgChangeFeed {
    pub async fn connect(pool: &PgPool) -> Result<Self, ChangeFeedError> {
        let mut listener = PgListener::connect_with(pool)
            .await
            .map_err(|error| ChangeFeedError::Storage(format!("connect listener: {error}")))?;
        listener
            .listen(CHANGEFEED_CHANNEL)
            .await
            .map_err(|error| ChangeFeedError::Storage(format!("LISTEN: {error}")))?;
        Ok(Self { listener })
    }
}

pub fn parse_doorbell_payload(payload: &str) -> Result<ChangeDoorbell, ChangeFeedError> {
    let cursor = payload
        .parse::<u64>()
        .ok()
        .filter(|cursor| i64::try_from(*cursor).is_ok())
        .ok_or_else(|| ChangeFeedError::InvalidPayload(payload.to_owned()))?;
    Ok(ChangeDoorbell { cursor })
}

#[async_trait]
impl ChangeFeedPort for PgChangeFeed {
    async fn next_change(&mut self) -> Result<ChangeDoorbell, ChangeFeedError> {
        let notification = self
            .listener
            .recv()
            .await
            .map_err(|error| ChangeFeedError::Storage(format!("receive NOTIFY: {error}")))?;
        parse_doorbell_payload(notification.payload())
    }
}
