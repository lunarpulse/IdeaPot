// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Topic membership command handler; all writes use the atomic commit port.

use std::sync::Arc;

use ideapot_kernel::{
    hashchain::{EventHeader, EventId},
    sha2::{Digest, Sha256},
    Uuid,
};

use crate::{
    canonicalize,
    ports::{
        AccessReadPort, CommitBatch, CommitPort, ContentWrite, ExpectedStreamVersion,
        IdempotencyKey, IdempotencyRecord, PortError,
    },
    ClockPort, ContentRef, IdPort, Principal, RecordedDomainEvent,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MembershipAction {
    Admit,
    Remove,
    Relate { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MembershipRequest {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub member_id: Uuid,
    pub action: MembershipAction,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MembershipResult {
    pub topic_id: Uuid,
    pub member_id: Uuid,
    pub event_id: EventId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MembershipError {
    Unauthenticated,
    Unavailable,
    NotFound,
    Conflict,
}

impl core::fmt::Display for MembershipError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Unauthenticated | Self::NotFound => "not found",
            Self::Unavailable => "topic membership unavailable",
            Self::Conflict => "topic membership changed; retry",
        })
    }
}
impl std::error::Error for MembershipError {}

pub async fn handle_membership(
    commit: &dyn CommitPort,
    reads: Arc<dyn AccessReadPort>,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    request: MembershipRequest,
) -> Result<MembershipResult, MembershipError> {
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| MembershipError::Unauthenticated)?;
    let digest: [u8; 32] =
        Sha256::digest(serde_json::to_vec(&request).map_err(|_| MembershipError::Unavailable)?)
            .into();
    let key = IdempotencyKey {
        principal_id,
        command_type: "TopicMember".to_owned(),
        scope_marker: request.topic_id.to_string(),
        key: request.command_id,
    };
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit_error)?
    {
        return serde_json::from_slice(&receipt.result_bytes)
            .map_err(|_| MembershipError::Unavailable);
    }

    let snapshot = reads
        .topic_access_snapshot(request.topic_id)
        .await
        .map_err(map_commit_error)?
        .ok_or(MembershipError::NotFound)?;
    let mut content_writes = Vec::new();
    let command = match request.action {
        MembershipAction::Admit => ideapot_domain::topic::TopicMemberCommand::Admit {
            topic_id: request.topic_id,
            member_id: request.member_id,
        },
        MembershipAction::Remove => ideapot_domain::topic::TopicMemberCommand::Remove {
            topic_id: request.topic_id,
            member_id: request.member_id,
        },
        MembershipAction::Relate { reason } => {
            let reference = ContentRef {
                content_id: ids.next_uuid(),
                version: 1,
            };
            content_writes.push(ContentWrite {
                reference: reference.clone(),
                body: reason,
            });
            ideapot_domain::topic::TopicMemberCommand::Relate {
                topic_id: request.topic_id,
                member_id: request.member_id,
                reason: reference,
            }
        }
    };
    let event = ideapot_domain::topic::decide_member(&snapshot.facts, command).map_err(
        |error| match error {
            ideapot_domain::topic::MembershipDecisionError::RelatedNonMember => {
                MembershipError::NotFound
            }
            _ => MembershipError::Conflict,
        },
    )?;
    let event_id = ids.next_event_id();
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id,
            causation_id: key.key,
            correlation_id: key.key,
            actor: principal.actor.clone(),
            recorded_at: clock.now_micros(),
            stream_id: request.topic_id,
            payload: canonicalize(&event),
        },
        event,
    };
    let result = MembershipResult {
        topic_id: request.topic_id,
        member_id: request.member_id,
        event_id,
    };
    let result_bytes = serde_json::to_vec(&result).map_err(|_| MembershipError::Unavailable)?;
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: request.topic_id,
                version: snapshot.facts.version,
            }],
            events: vec![recorded],
            content_writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit_error)?;
    serde_json::from_slice(&receipt.result_bytes).map_err(|_| MembershipError::Unavailable)
}

fn map_commit_error(error: PortError) -> MembershipError {
    match error {
        PortError::Conflict => MembershipError::Conflict,
        PortError::NotFound => MembershipError::NotFound,
        PortError::Denied => MembershipError::NotFound,
        PortError::Unavailable(_) => MembershipError::Unavailable,
    }
}
