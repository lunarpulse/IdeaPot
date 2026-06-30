// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Dev-stub IdentityPort that always returns a fixed human principal.
//!
//! Used in tests and the dev composition root until OIDC lands (E4).

use ideapot_kernel::hashchain::{Actor, ActorKind};

use crate::ports::identity::{IdentityPort, Principal};

/// Dev-stub IdentityPort — returns the fixed principal it was constructed with,
/// or `None` when built in unauthenticated mode. No interior mutability needed.
pub struct DevStubIdentity {
    pub principal: Option<Principal>,
}

impl DevStubIdentity {
    /// Authenticated dev-stub principal.
    pub fn new(actor_id: &str) -> Self {
        Self {
            principal: Some(Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: actor_id.to_owned(),
                },
            }),
        }
    }

    /// Unauthenticated dev-stub principal — exercises the `None` branch.
    pub fn unauthenticated() -> Self {
        Self { principal: None }
    }
}

#[async_trait::async_trait]
impl IdentityPort for DevStubIdentity {
    async fn current_principal(&self) -> Option<Principal> {
        self.principal.clone()
    }
}
