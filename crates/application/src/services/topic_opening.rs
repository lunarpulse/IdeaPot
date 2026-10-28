// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! OpenTopic command handler: idempotency lookup precedes all identifier minting.

use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
    Uuid,
};

use crate::{
    canonicalize, decide_open_topic,
    ports::{
        CommitBatch, CommitPort, ContentWrite, ExpectedStreamVersion, IdempotencyKey,
        IdempotencyRecord, PortError, TopicOpenResult,
    },
    ClockPort, ContentRef, DomainEvent, IdPort, OpenTopic, Principal, RecordedDomainEvent,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTopicRequest {
    pub command_id: Uuid,
    pub title: String,
    pub purpose: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTopicError {
    Unauthenticated,
    Conflict,
    Storage,
}

impl core::fmt::Display for OpenTopicError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unauthenticated => f.write_str("unauthenticated"),
            Self::Conflict => f.write_str("topic command conflicts with prior state"),
            Self::Storage => f.write_str("topic storage unavailable"),
        }
    }
}

impl std::error::Error for OpenTopicError {}

/// Handle an OpenTopic request, preserving deduplication before ID generation.
pub async fn handle_open_topic(
    commit: &dyn CommitPort,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    request: OpenTopicRequest,
) -> Result<TopicOpenResult, OpenTopicError> {
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| OpenTopicError::Unauthenticated)?;
    let digest = request_digest(&request);
    let key = IdempotencyKey {
        principal_id,
        command_type: "OpenTopic".to_owned(),
        scope_marker: "new-stream".to_owned(),
        key: request.command_id,
    };
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit_error)?
    {
        return decode_result(receipt);
    }

    let topic_id = ids.next_uuid();
    let title_ref = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let purpose_ref = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let opened = decide_open_topic(OpenTopic {
        topic_id,
        owner_id: principal_id,
        title: title_ref.clone(),
        purpose: purpose_ref.clone(),
    });
    let event = DomainEvent::TopicOpened(opened);
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ids.next_event_id(),
            causation_id: key.key,
            correlation_id: key.key,
            actor: principal.actor.clone(),
            recorded_at: clock.now_micros(),
            stream_id: topic_id,
            payload: canonicalize(&event),
        },
        event,
    };
    let result = TopicOpenResult {
        topic_id,
        title: title_ref.clone(),
        purpose: purpose_ref.clone(),
        version: 1,
        cursor: String::new(),
    };
    let result_bytes = serde_json::to_vec(&result).map_err(|_| OpenTopicError::Storage)?;
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: topic_id,
                version: 0,
            }],
            events: vec![recorded],
            content_writes: vec![
                ContentWrite {
                    reference: title_ref,
                    body: request.title,
                },
                ContentWrite {
                    reference: purpose_ref,
                    body: request.purpose,
                },
            ],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit_error)?;
    decode_result(receipt)
}

fn decode_result(mut receipt: crate::CommitReceipt) -> Result<TopicOpenResult, OpenTopicError> {
    let mut result: TopicOpenResult =
        serde_json::from_slice(&receipt.result_bytes).map_err(|_| OpenTopicError::Storage)?;
    result.cursor = receipt.cursor_tokens.drain(..).next().unwrap_or_default();
    Ok(result)
}

fn request_digest(request: &OpenTopicRequest) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update((request.title.len() as u64).to_be_bytes());
    digest.update(request.title.as_bytes());
    digest.update((request.purpose.len() as u64).to_be_bytes());
    digest.update(request.purpose.as_bytes());
    digest.finalize().into()
}

fn map_commit_error(error: PortError) -> OpenTopicError {
    match error {
        PortError::Conflict => OpenTopicError::Conflict,
        PortError::NotFound => OpenTopicError::Storage,
        PortError::Denied => OpenTopicError::Storage,
        PortError::Unavailable(_) => OpenTopicError::Storage,
    }
}
