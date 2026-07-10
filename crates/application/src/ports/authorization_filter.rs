use async_trait::async_trait;

use crate::ports::identity::Principal;
use crate::ports::realtime::EventScope;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorizationFilterError {
    Resolution(String),
}

impl core::fmt::Display for AuthorizationFilterError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Resolution(message) => {
                write!(f, "authorization scope resolution failed: {message}")
            }
        }
    }
}

impl std::error::Error for AuthorizationFilterError {}

#[async_trait]
pub trait AuthorizationFilterPort: Send + Sync {
    async fn resolve_scope(
        &self,
        principal: &Principal,
    ) -> Result<EventScope, AuthorizationFilterError>;
}
