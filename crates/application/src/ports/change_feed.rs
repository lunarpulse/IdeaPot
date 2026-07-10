use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeDoorbell {
    pub cursor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeFeedError {
    Closed,
    InvalidPayload(String),
    Storage(String),
}

impl core::fmt::Display for ChangeFeedError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Closed => write!(f, "change feed closed"),
            Self::InvalidPayload(payload) => {
                write!(f, "change feed payload is not a cursor: {payload}")
            }
            Self::Storage(message) => write!(f, "change feed storage error: {message}"),
        }
    }
}

impl std::error::Error for ChangeFeedError {}

#[async_trait]
pub trait ChangeFeedPort: Send + Sync {
    async fn next_change(&mut self) -> Result<ChangeDoorbell, ChangeFeedError>;
}
