// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::*;

/// Keeps a question for the client on the topic's relay stream.
///
/// Order: person check, input validation (no port call), command guard, one
/// snapshot, membership (`not found` otherwise), and only then an idempotent
/// replay; one clock read, the body reference, the event id. The batch
/// declares the topic and relay streams and no topic-wide guard; the topic
/// version is unchanged.
pub async fn pose_client_question(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: PoseClientQuestionRequest,
) -> Result<ClientRelayReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        POSE,
        topic_id,
        pose_inner(ports, principal, request),
    )
    .await
}

async fn pose_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: PoseClientQuestionRequest,
) -> Result<(ClientRelayReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let question = raw_block(
        &request.question,
        QUESTION_MAX,
        RefusalFieldWire::ClientQuestion,
    )?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, POSE, topic_id, request.command_id);
    let digest = pose_digest(topic_id, question);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Any current member may record (D4), so the membership check above is
    // the permission check: a removed member gets no replay.
    if let Some(replay) = replayed(ports.commit, &key, digest).await? {
        return Ok((replay, true));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(1);
    let body = new_content(ports.ids, question, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let posed = client_relay::decide_pose(
        facts,
        &state,
        PoseClientQuestion {
            topic_id,
            author: principal_id,
            body,
        },
    )
    .map_err(relay_error)?;
    let judged = Judged {
        recorded_at,
        stored: StoredReceipt {
            question: posed.question,
            statement: None,
            context_topic_version: None,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionPosed(posed)),
        }],
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes,
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records that the recording member relayed a kept question to the client,
/// how and on which day. Any current member may (D4), for any question, more
/// than once, and after an answer too; nothing is sent to the client.
///
/// Order: person check, input validation (the date is a UTC midnight; no
/// port call), command guard, one snapshot, membership (`not found`
/// otherwise; the permission), the relay state, and only then an idempotent
/// replay; one clock read (the header time and the recording time the date
/// is judged against), the event id; then the question exists and the date
/// is not after the recording. The batch declares the topic and relay
/// streams, no topic-wide guard, writes one event on the relay stream and no
/// body; no topic version changes.
pub async fn record_client_question_relayed(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientQuestionRelayedRequest,
) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_RELAY,
        request.topic_id,
        relay_inner(ports, principal, request),
    )
    .await
}

fn relay_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
    let (stored, cursor): (StoredRelayReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientQuestionRelayedReceipt {
        question: stored.question,
        relay: stored.relay,
        cursor,
    })
}

async fn relay_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientQuestionRelayedRequest,
) -> Result<(ClientQuestionRelayedReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    if request.relayed_on_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientRelayedOn,
        }));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_RELAY, topic_id, request.command_id);
    let digest = relay_digest(&request);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Membership is the permission (D4); questions and relays are never
    // removed, so judging them after the replay gives the same result.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            relay_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let event_id = ports.ids.next_event_id();
    let relayed = client_relay::decide_record_relay(
        facts,
        &state,
        RecordClientQuestionRelayed {
            topic_id,
            relayer: principal_id,
            question: request.question,
            channel: request.channel,
            relayed_on_micros: request.relayed_on_micros,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    let judged = Judged {
        recorded_at,
        stored: StoredRelayReceipt {
            question: relayed.question,
            relay: relayed.relay,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionRelayed(relayed)),
        }],
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes: Vec::new(),
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        relay_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records that the client did not respond to the latest relay of an
/// unanswered question, with the day the recorder checked and why. Any
/// current member may (D4). A no response is not an answer, an agreement or
/// an acceptance, and a later client answer can still be recorded.
///
/// Order: person check, input validation (the reason with raw control
/// characters refused before trimming, the date is a UTC midnight, relay 0;
/// no port call), command guard, one snapshot, membership (`not found`
/// otherwise; the permission), the relay state, and only then an idempotent
/// replay, so a retry of a no response that succeeded is never refused by
/// the record it wrote itself; one clock read, the reason reference, the
/// event id; then the question exists, the date, no answer yet, the relay is
/// the question's latest (`Conflict` for a stale one) without a no response
/// yet, and the date is not before that relay's. The batch declares the
/// topic and relay streams, no topic-wide guard, writes one event on the
/// relay stream and the trimmed reason; no topic version changes.
pub async fn record_client_no_response(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientNoResponseRequest,
) -> Result<ClientNoResponseReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_NO_RESPONSE,
        request.topic_id,
        no_response_inner(ports, principal, request),
    )
    .await
}

fn no_response_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientNoResponseReceipt, WorkbenchError> {
    let (stored, cursor): (StoredNoResponseReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientNoResponseReceipt {
        question: stored.question,
        no_response: stored.no_response,
        cursor,
    })
}

async fn no_response_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientNoResponseRequest,
) -> Result<(ClientNoResponseReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let reason = raw_block(
        &request.reason,
        REASON_MAX,
        RefusalFieldWire::ClientNoResponseReason,
    )?;
    if request.checked_on_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientCheckedOn,
        }));
    }
    if request.relay == 0 {
        return Err(relay_error(ClientRelayError::NoSuchRelay));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        RECORD_NO_RESPONSE,
        topic_id,
        request.command_id,
    );
    let digest = no_response_digest(&request, reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Membership is the permission (D4); whether the question is answered
    // or the relay is still the latest is judged after the replay.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            no_response_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(1);
    let reason = new_content(ports.ids, reason, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_no_response(
        facts,
        &state,
        RecordClientNoResponse {
            topic_id,
            recorder: principal_id,
            question: request.question,
            relay: request.relay,
            checked_on_micros: request.checked_on_micros,
            reason,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    let judged = Judged {
        recorded_at,
        stored: StoredNoResponseReceipt {
            question: recorded.question,
            no_response: recorded.no_response,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ClientNoResponseRecorded(recorded)),
        }],
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes,
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        no_response_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}
