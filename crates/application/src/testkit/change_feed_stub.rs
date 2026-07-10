use std::collections::VecDeque;

use async_trait::async_trait;

use crate::ports::change_feed::{ChangeDoorbell, ChangeFeedError, ChangeFeedPort};

#[derive(Debug, Clone)]
pub struct ScriptedChangeFeed {
    changes: VecDeque<Result<ChangeDoorbell, ChangeFeedError>>,
}

impl ScriptedChangeFeed {
    pub fn new(changes: Vec<Result<ChangeDoorbell, ChangeFeedError>>) -> Self {
        Self {
            changes: changes.into(),
        }
    }
}

#[async_trait]
impl ChangeFeedPort for ScriptedChangeFeed {
    async fn next_change(&mut self) -> Result<ChangeDoorbell, ChangeFeedError> {
        self.changes
            .pop_front()
            .unwrap_or(Err(ChangeFeedError::Closed))
    }
}
