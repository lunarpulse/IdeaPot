use async_trait::async_trait;

use crate::ports::authorization_filter::{AuthorizationFilterError, AuthorizationFilterPort};
use crate::ports::identity::Principal;
use crate::ports::realtime::EventScope;

#[derive(Debug, Clone, Copy, Default)]
pub struct AllowAllAuthorizationFilter;

#[async_trait]
impl AuthorizationFilterPort for AllowAllAuthorizationFilter {
    async fn resolve_scope(
        &self,
        _principal: &Principal,
    ) -> Result<EventScope, AuthorizationFilterError> {
        Ok(EventScope::All)
    }
}
