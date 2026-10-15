// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! IdentityPort — resolves the current principal from request context.
//!
//! Seam reserved in E1 (1.5a); dev-stub returns a fixed principal.
//! Real OIDC adapter swaps in at E4 (Story 4.1).
//! Story 3.4 consumes this port for source-inherited access boundaries.
//!
//! NounPort shorthand per CONVENTIONS.md Pattern-6.

use async_trait::async_trait;
use ideapot_kernel::hashchain::Actor;
use std::future::Future;

tokio::task_local! {
    static REQUEST_PRINCIPAL: Option<Principal>;
}

/// Run one request's future with the principal resolved by server session
/// middleware. Missing, invalid, and expired sessions use `None`.
pub async fn with_request_principal<F, T>(principal: Option<Principal>, future: F) -> T
where
    F: Future<Output = T>,
{
    REQUEST_PRINCIPAL.scope(principal, future).await
}

/// Identity adapter reading the request-scoped principal set by middleware.
#[derive(Debug, Default)]
pub struct RequestIdentity;

#[async_trait]
impl IdentityPort for RequestIdentity {
    async fn current_principal(&self) -> Option<Principal> {
        REQUEST_PRINCIPAL.try_with(Clone::clone).ok().flatten()
    }
}

/// Port for resolving the current principal (authenticated actor).
///
/// Adapters implement this trait; the application layer calls it.
/// Made async from the start so that future OIDC/token-refresh checks do not
/// force a breaking change on every consumer. Implementations that simply read
/// a pre-resolved claim return `std::future::ready(...)`.
#[async_trait]
pub trait IdentityPort: Send + Sync {
    /// Resolve the current principal from the request context.
    /// Returns `None` if unauthenticated (the port never fabricates an identity).
    async fn current_principal(&self) -> Option<Principal>;
}

/// Authenticated principal — the actor behind the current request.
///
/// `actor` is the core; additional fields (claims, scopes, session ID)
/// arrive additively when OIDC lands (E4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    pub actor: Actor,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_kernel::hashchain::ActorKind;

    #[tokio::test]
    async fn request_identity_is_scoped_to_one_request() {
        let identity = RequestIdentity;
        let principal = Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: "account-123".to_owned(),
            },
        };
        assert!(identity.current_principal().await.is_none());
        with_request_principal(Some(principal.clone()), async {
            assert_eq!(identity.current_principal().await, Some(principal));
        })
        .await;
        assert!(identity.current_principal().await.is_none());
    }
}
