// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-only automation limit policy: the deployment's question limit as the
//! server applies it when it opens a private AI session. The value is the
//! deployment configuration's, passed in by the composition root; it is never a
//! session's own limit, so no member's session is read here.

use crate::{AccessReadPort, ActorKind, PortError, Principal, Uuid};
use ideapot_wire::AutomationLimitPolicyWire;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomationPolicyError {
    Unauthenticated,
    NotFound,
    Denied,
    Storage,
}

impl core::fmt::Display for AutomationPolicyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unauthenticated => f.write_str("unauthenticated"),
            Self::NotFound => f.write_str("not found"),
            Self::Denied => f.write_str("request denied"),
            Self::Storage => f.write_str("storage unavailable"),
        }
    }
}
impl std::error::Error for AutomationPolicyError {}

impl From<PortError> for AutomationPolicyError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::NotFound => Self::NotFound,
            PortError::Denied => Self::Denied,
            PortError::Conflict | PortError::Unavailable(_) => Self::Storage,
        }
    }
}

/// A topic member reads the deployment's automation limit. A missing topic and
/// a topic the person cannot decide on are the same `NotFound`; a non-human
/// principal is `Denied`.
pub async fn read_automation_limit_policy(
    access: &dyn AccessReadPort,
    principal: &Principal,
    topic_id: Uuid,
    question_limit: Option<u32>,
) -> Result<AutomationLimitPolicyWire, AutomationPolicyError> {
    if principal.actor.kind != ActorKind::Human {
        return Err(AutomationPolicyError::Denied);
    }
    let actor: Uuid = principal
        .actor
        .id
        .parse()
        .map_err(|_| AutomationPolicyError::Unauthenticated)?;
    let snapshot = access
        .topic_access_snapshot(topic_id)
        .await?
        .ok_or(AutomationPolicyError::NotFound)?;
    if !super::access::AccessService::<dyn AccessReadPort>::topic_decision(actor, &snapshot).allowed
    {
        return Err(AutomationPolicyError::NotFound);
    }
    Ok(AutomationLimitPolicyWire { question_limit })
}
