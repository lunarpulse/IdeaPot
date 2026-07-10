use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;

use crate::ports::authorization_filter::{AuthorizationFilterError, AuthorizationFilterPort};
use crate::ports::identity::Principal;
use crate::ports::realtime::EventScope;

#[derive(Debug, Clone)]
pub struct ScriptedAuthorizationFilter {
    result: Result<EventScope, AuthorizationFilterError>,
    calls: Arc<AtomicUsize>,
}

impl ScriptedAuthorizationFilter {
    pub fn allow(scope: EventScope) -> Self {
        Self {
            result: Ok(scope),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn fail(message: impl Into<String>) -> Self {
        Self {
            result: Err(AuthorizationFilterError::Resolution(message.into())),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::Acquire)
    }
}

#[async_trait]
impl AuthorizationFilterPort for ScriptedAuthorizationFilter {
    async fn resolve_scope(
        &self,
        _principal: &Principal,
    ) -> Result<EventScope, AuthorizationFilterError> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        self.result.clone()
    }
}
