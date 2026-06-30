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
