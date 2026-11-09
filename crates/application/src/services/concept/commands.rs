// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::digest::{add_digest, correct_digest, create_digest};
use super::sources::{check_choices, resolve, Candidates, Resolved};
use super::{
    block, fold_concepts, line, AddMeaningRequest, ConceptReceipt, CorrectMeaningRequest,
    CreateConceptRequest, StoredReceipt, ADD, CANNOT_RECORD, CORRECT, CREATE, DUPLICATE_LINK,
    DUPLICATE_RELATION, MEANING_MESSAGES, NOT_HUMAN, NO_RELATION, NO_TARGET, REASON_MESSAGES,
    RETRACTED, SELF_RELATION, SERVICE, TERM_MESSAGES,
};
use crate::services::client_relay::fold_client_relay;
use crate::services::observe;
use crate::services::topic_command::{
    member_snapshot, person, topic_command_key, TopicCommandPorts,
};
use crate::services::workbench::{Fold, WorkbenchError};
use crate::{
    CommitBatch, CommitReceipt, ContentRef, ContentWrite, DomainEvent, ExpectedStreamVersion,
    IdempotencyKey, IdempotencyRecord, Principal, RecordedDomainEvent, TopicSnapshotGuard, Uuid,
    WorkbenchSnapshot,
};
use ideapot_domain::concept::{
    self, concept_stream_id, AddMeaning, ConceptError, ConceptEvent, ConceptState, CorrectMeaning,
    CreateConcept,
};
use ideapot_kernel::hashchain::EventHeader;
use ideapot_wire::{
    ConceptSourceChoiceWire, CONCEPT_MEANING_MAX_CHARS, CONCEPT_REASON_MAX_CHARS,
    CONCEPT_TERM_MAX_CHARS,
};
use std::collections::BTreeMap;

/// The domain refusal of a command, in fixed sentences that carry no detail
/// of the topic's state. A stale meaning version is a `Conflict`; the rest
/// the same input always fails the same way (a definite refusal, not an
/// unknown outcome a retry could confirm).
pub(super) fn concept_error(error: ConceptError) -> WorkbenchError {
    match error {
        ConceptError::NotMember => WorkbenchError::NotFound,
        ConceptError::NoSuchConcept | ConceptError::NoSuchMeaning => {
            WorkbenchError::Invalid(NO_TARGET.into())
        }
        ConceptError::StaleVersion => WorkbenchError::Conflict,
        ConceptError::SelfRelation => WorkbenchError::Invalid(SELF_RELATION.into()),
        ConceptError::DuplicateRelation => WorkbenchError::Invalid(DUPLICATE_RELATION.into()),
        ConceptError::DuplicateLink => WorkbenchError::Invalid(DUPLICATE_LINK.into()),
        ConceptError::Retracted => WorkbenchError::Invalid(RETRACTED.into()),
        ConceptError::NoSuchRelation | ConceptError::NoSuchLink => {
            WorkbenchError::Invalid(NO_RELATION.into())
        }
        ConceptError::InvalidSources
        | ConceptError::OutOfOrder
        | ConceptError::InvalidReference => WorkbenchError::Invalid(CANNOT_RECORD.into()),
    }
}

fn receipt(bytes: &[u8], cursor_tokens: Vec<String>) -> Result<ConceptReceipt, WorkbenchError> {
    let stored: StoredReceipt =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    let cursor = cursor_tokens
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(ConceptReceipt {
        concept: stored.concept,
        meaning: stored.meaning,
        version: stored.version,
        cursor,
    })
}

pub(super) fn new_content(
    ports: &TopicCommandPorts<'_>,
    body: &str,
    writes: &mut Vec<ContentWrite>,
) -> ContentRef {
    let reference = ContentRef {
        content_id: ports.ids.next_uuid(),
        version: 1,
    };
    writes.push(ContentWrite {
        reference: reference.clone(),
        body: body.to_owned(),
    });
    reference
}

/// The sources a command chose, judged on the command's snapshot: nothing for
/// no choice (no relay or material is read), otherwise the viewer's candidate
/// set of this snapshot against which the choices are resolved.
pub(super) fn resolved(
    snapshot: &WorkbenchSnapshot,
    viewer: Uuid,
    candidate_snapshot: u64,
    choices: &[ConceptSourceChoiceWire],
) -> Result<Resolved, WorkbenchError> {
    if choices.is_empty() {
        return Ok(Resolved {
            sources: Vec::new(),
            streams: BTreeMap::new(),
        });
    }
    let fold = Fold::from_snapshot(snapshot);
    let relay = fold_client_relay(snapshot)?;
    resolved_with(snapshot, &fold, &relay, viewer, candidate_snapshot, choices)
}

/// [`resolved`] on a fold and relay the caller already built from the same
/// snapshot.
pub(super) fn resolved_with(
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    relay: &ideapot_domain::client_relay::ClientRelayState,
    viewer: Uuid,
    candidate_snapshot: u64,
    choices: &[ConceptSourceChoiceWire],
) -> Result<Resolved, WorkbenchError> {
    if choices.is_empty() {
        return Ok(Resolved {
            sources: Vec::new(),
            streams: BTreeMap::new(),
        });
    }
    let candidates = Candidates::of(viewer, snapshot, fold, relay);
    resolve(snapshot, fold, &candidates, candidate_snapshot, choices)
}

/// One judged command ready to commit: the event, its bodies and the receipt.
pub(super) struct Judged {
    pub event: ConceptEvent,
    pub content_writes: Vec<ContentWrite>,
    /// The receipt the idempotency record stores, serialized.
    pub result: Vec<u8>,
    /// The cited streams at their judged versions; a command that chose
    /// sources or a target also holds the topic-wide snapshot guard.
    pub cited: BTreeMap<Uuid, u64>,
    pub guarded: bool,
}

/// The serialized receipt a command stores.
pub(super) fn stored_bytes<T: serde::Serialize>(stored: &T) -> Result<Vec<u8>, WorkbenchError> {
    serde_json::to_vec(stored).map_err(|_| WorkbenchError::Unavailable)
}

pub(super) async fn commit_judged(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    snapshot: &WorkbenchSnapshot,
    state: &ConceptState,
    judged: Judged,
) -> Result<CommitReceipt, WorkbenchError> {
    let facts = &snapshot.access.facts;
    let topic_id = facts.topic_id;
    let stream_id = concept_stream_id(topic_id);
    let mut expected = BTreeMap::new();
    expected.insert(topic_id, facts.version);
    expected.insert(stream_id, state.version);
    for (stream, version) in judged.cited {
        expected.entry(stream).or_insert(version);
    }
    let event = DomainEvent::Concept(judged.event);
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ports.ids.next_event_id(),
            causation_id: key.key,
            correlation_id: key.key,
            actor: principal.actor.clone(),
            recorded_at: ports.clock.now_micros(),
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    };
    ports
        .commit
        .commit(CommitBatch {
            topic_guard: judged.guarded.then(|| {
                TopicSnapshotGuard::for_topic(topic_id, snapshot.access.authorization_position)
            }),
            expected_versions: expected
                .into_iter()
                .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
                .collect(),
            events: vec![recorded],
            content_writes: judged.content_writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: judged.result,
            },
        })
        .await
        .map_err(WorkbenchError::from)
}

/// Creates a concept and its first meaning.
///
/// Order: person check, the raw term, meaning (control characters before
/// trimming, then trimmed length) and the source list shape (no port call),
/// `topic_command_key` and the request digest, command guard with one member
/// snapshot (`not found` for a non-member or a missing topic), and only then an
/// idempotent replay, so a removed member's retry is refused and a current
/// member's identical retry gets the original receipt whatever changed since
/// (another digest for the key is a `Conflict`). Then, on the same snapshot,
/// the concept stream fold, the chosen sources against the viewer's
/// candidates, and the decision. The batch holds the term and meaning bodies,
/// one `ConceptCreated` event and the receipt; it declares the topic and
/// concept streams, and, only with sources, the cited streams and the
/// topic-wide snapshot guard.
pub async fn create_concept(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CreateConceptRequest,
) -> Result<ConceptReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        CREATE,
        topic_id,
        create_inner(ports, principal, request),
    )
    .await
}

async fn create_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CreateConceptRequest,
) -> Result<(ConceptReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let term = line(&request.term, CONCEPT_TERM_MAX_CHARS, TERM_MESSAGES)?;
    let text = block(&request.text, CONCEPT_MEANING_MAX_CHARS, MEANING_MESSAGES)?;
    check_choices(&request.sources)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, CREATE, topic_id, request.command_id);
    let digest = create_digest(&request, &term, &text);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let chosen = resolved(
        &snapshot,
        principal_id,
        request.candidate_snapshot,
        &request.sources,
    )?;
    let mut writes = Vec::with_capacity(2);
    let term_ref = new_content(ports, &term, &mut writes);
    let text_ref = new_content(ports, &text, &mut writes);
    let created = concept::decide_create(
        &state,
        facts,
        CreateConcept {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            term: term_ref,
            text: text_ref,
            sources: chosen.sources,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredReceipt {
        concept: created.concept,
        meaning: created.meaning,
        version: 1,
    };
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        &snapshot,
        &state,
        Judged {
            event: ConceptEvent::ConceptCreated(created),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: !chosen.streams.is_empty(),
            cited: chosen.streams,
        },
    )
    .await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Adds a new, independent meaning under the chosen concept; the same order,
/// declarations and guard as a creation, with one body. Spelling is never
/// compared: the concept is the one the member named.
pub async fn add_meaning(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: AddMeaningRequest,
) -> Result<ConceptReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(SERVICE, ADD, topic_id, add_inner(ports, principal, request)).await
}

async fn add_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: AddMeaningRequest,
) -> Result<(ConceptReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let text = block(&request.text, CONCEPT_MEANING_MAX_CHARS, MEANING_MESSAGES)?;
    check_choices(&request.sources)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, ADD, topic_id, request.command_id);
    let digest = add_digest(&request, &text);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let chosen = resolved(
        &snapshot,
        principal_id,
        request.candidate_snapshot,
        &request.sources,
    )?;
    let mut writes = Vec::with_capacity(1);
    let text_ref = new_content(ports, &text, &mut writes);
    let added = concept::decide_add_meaning(
        &state,
        facts,
        AddMeaning {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            concept: request.concept,
            text: text_ref,
            sources: chosen.sources,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredReceipt {
        concept: added.concept,
        meaning: added.meaning,
        version: 1,
    };
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        &snapshot,
        &state,
        Judged {
            event: ConceptEvent::MeaningAdded(added),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: !chosen.streams.is_empty(),
            cited: chosen.streams,
        },
    )
    .await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Corrects one meaning as its next version, with a reason and the whole new
/// source list. Any current member may, whoever wrote the earlier version;
/// the earlier versions, their authors and sources stay. A `version` that is
/// not the meaning's current one is a `Conflict`.
pub async fn correct_meaning(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectMeaningRequest,
) -> Result<ConceptReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        CORRECT,
        topic_id,
        correct_inner(ports, principal, request),
    )
    .await
}

async fn correct_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectMeaningRequest,
) -> Result<(ConceptReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let text = block(&request.text, CONCEPT_MEANING_MAX_CHARS, MEANING_MESSAGES)?;
    let reason = block(&request.reason, CONCEPT_REASON_MAX_CHARS, REASON_MESSAGES)?;
    check_choices(&request.sources)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, CORRECT, topic_id, request.command_id);
    let digest = correct_digest(&request, &text, &reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let state = fold_concepts(&snapshot)?;
    let chosen = resolved(
        &snapshot,
        principal_id,
        request.candidate_snapshot,
        &request.sources,
    )?;
    let mut writes = Vec::with_capacity(2);
    let text_ref = new_content(ports, &text, &mut writes);
    let reason_ref = new_content(ports, &reason, &mut writes);
    let corrected = concept::decide_correct_meaning(
        &state,
        facts,
        CorrectMeaning {
            topic_id,
            author: principal_id,
            topic_version: facts.version,
            concept: request.concept,
            meaning: request.meaning,
            previous_version: request.version,
            text: text_ref,
            reason: reason_ref,
            sources: chosen.sources,
        },
    )
    .map_err(concept_error)?;
    let stored = StoredReceipt {
        concept: corrected.concept,
        meaning: corrected.meaning,
        version: corrected.version,
    };
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        &snapshot,
        &state,
        Judged {
            event: ConceptEvent::MeaningCorrected(corrected),
            content_writes: writes,
            result: stored_bytes(&stored)?,
            guarded: !chosen.streams.is_empty(),
            cited: chosen.streams,
        },
    )
    .await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_domain_refusals_are_fixed_sentences_without_detail() {
        for error in [
            ConceptError::OutOfOrder,
            ConceptError::InvalidReference,
            ConceptError::InvalidSources,
        ] {
            assert_eq!(
                concept_error(error),
                WorkbenchError::Invalid(CANNOT_RECORD.into())
            );
        }
        for error in [ConceptError::NoSuchConcept, ConceptError::NoSuchMeaning] {
            assert_eq!(
                concept_error(error),
                WorkbenchError::Invalid(NO_TARGET.into())
            );
        }
        assert_eq!(
            concept_error(ConceptError::NotMember),
            WorkbenchError::NotFound
        );
        assert_eq!(
            concept_error(ConceptError::StaleVersion),
            WorkbenchError::Conflict
        );
    }
}
