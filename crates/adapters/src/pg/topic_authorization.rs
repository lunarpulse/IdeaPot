// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Owner-only scope for tracer topic events.

use std::collections::BTreeSet;

use async_trait::async_trait;
use ideapot_application::{
    ports::{
        authorization_filter::{AuthorizationFilterError, AuthorizationFilterPort},
        realtime::EventScope,
    },
    Principal, Uuid,
};
use sqlx::PgPool;

pub struct PgTopicAuthorizationFilter {
    pool: PgPool,
}

impl PgTopicAuthorizationFilter {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AuthorizationFilterPort for PgTopicAuthorizationFilter {
    async fn resolve_scope(
        &self,
        principal: &Principal,
    ) -> Result<EventScope, AuthorizationFilterError> {
        let account_id = principal.actor.id.parse::<Uuid>().map_err(|_| {
            AuthorizationFilterError::Resolution("invalid authenticated account id".to_owned())
        })?;
        let streams = sqlx::query_scalar::<_, Uuid>(
            "SELECT topic_id FROM topic_list_projection WHERE owner_id = $1",
        )
        .bind(account_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|_| AuthorizationFilterError::Resolution("topic scope unavailable".to_owned()))?;
        Ok(EventScope::Streams(
            streams.into_iter().collect::<BTreeSet<_>>(),
        ))
    }
}
