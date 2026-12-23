// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::*;

/// Records the client's answer to a question on the topic's relay stream.
///
/// Order: person check, input validation including the marks' count,
/// duplicates and version 0 (no port call), command guard, one snapshot,
/// membership (`not found` otherwise), the relay state and the markable
/// records folded from that snapshot, and only then an idempotent replay;
/// one clock read (the header time and the recording time the said date is
/// judged against), the statement id, the quote and speaker references, the
/// event id; then the question exists, the date is not after the recording,
/// and every mark is one of this topic's claims, invariants or decision at
/// its current version. The batch declares the topic and relay streams and no
/// topic-wide guard; an unmarked answer changes no topic version. A marked
/// answer also writes its context reaction in the same batch.
pub async fn record_client_answer(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientAnswerRequest,
) -> Result<ClientRelayReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        RECORD,
        topic_id,
        record_inner(ports, principal, request),
    )
    .await
}

async fn record_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientAnswerRequest,
) -> Result<(ClientRelayReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let quote = raw_block(&request.quote, QUOTE_MAX, RefusalFieldWire::ClientQuote)?;
    let speaker = raw_line(
        &request.speaker,
        SPEAKER_MAX,
        RefusalFieldWire::ClientSpeaker,
    )?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientSaidOn,
        }));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD, topic_id, request.command_id);
    let digest = record_digest(&request, quote, speaker);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    // Membership is the permission (D4); questions, claims, invariants and
    // the decision are never removed, so judging them after the replay gives
    // the same result.
    if let Some(replay) = replayed(ports.commit, &key, digest).await? {
        return Ok((replay, true));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(2);
    let statement_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_answer(
        facts,
        &state,
        &context,
        RecordClientAnswer {
            topic_id,
            statement_id,
            recorder: principal_id,
            question: request.question,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            recorded_at_micros: recorded_at,
            changes: request.changes,
        },
    )
    .map_err(relay_error)?;
    let reaction = context_reaction(
        ports,
        &snapshot,
        &records,
        &recorded,
        event_id,
        principal_id,
    )?;
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredReceipt {
        question: request.question,
        statement: Some(recorded.statement),
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let judged = Judged {
        recorded_at,
        stored,
        events,
        expected_versions,
        content_writes,
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records an unprompted client opinion, sharing answer validation and the
/// same-batch context reaction while retaining its own digest and receipt.
pub async fn record_client_opinion(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientOpinionRequest,
) -> Result<ClientOpinionReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_OPINION,
        request.topic_id,
        opinion_inner(ports, principal, request),
    )
    .await
}

fn opinion_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientOpinionReceipt, WorkbenchError> {
    let (stored, cursor): (StoredOpinionReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientOpinionReceipt {
        statement: stored.statement,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn opinion_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientOpinionRequest,
) -> Result<(ClientOpinionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let quote = raw_block(&request.quote, QUOTE_MAX, RefusalFieldWire::ClientQuote)?;
    let speaker = raw_line(
        &request.speaker,
        SPEAKER_MAX,
        RefusalFieldWire::ClientSpeaker,
    )?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientSaidOn,
        }));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_OPINION, topic_id, request.command_id);
    let digest = opinion_digest(&request, quote, speaker);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            opinion_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(2);
    let statement_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_opinion(
        facts,
        &state,
        &context,
        RecordClientOpinion {
            topic_id,
            statement_id,
            recorder: principal_id,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            recorded_at_micros: recorded_at,
            changes: request.changes,
        },
    )
    .map_err(relay_error)?;
    let reaction = context_reaction(
        ports,
        &snapshot,
        &records,
        &recorded,
        event_id,
        principal_id,
    )?;
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredOpinionReceipt {
        statement: recorded.statement,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        Judged {
            recorded_at,
            stored,
            events,
            expected_versions,
            content_writes,
        },
    )
    .await?;
    Ok((
        opinion_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Corrects a transcription error in a client statement: a new wording
/// version of the same statement, with the reason, by the member who
/// recorded it.
///
/// Order: person check, input validation (the words, the speaker, the
/// reason, the date, statement and version 0; no port call), command guard,
/// one snapshot, membership (`not found` otherwise), the relay state, the
/// statement exists in this topic and the principal recorded it (the
/// permission, a fact that never changes), and only then an idempotent
/// replay, so a retry of a correction that succeeded is never refused by the
/// version it wrote itself; one clock read, the quote, speaker and reason
/// references, the event id; then the date, the wording version seen and the
/// references. A statement related to the context (one the topic advanced
/// for, or one a current interpretation cites) also advances the topic
/// context with the correction as the cause and adds the reconsideration
/// reaction, all in the same batch judged on the same snapshot; the citing
/// claims' streams are declared. An unrelated correction declares the topic
/// and relay streams only and writes the relay stream only.
pub async fn correct_client_statement(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectClientStatementRequest,
) -> Result<ClientCorrectionReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        CORRECT,
        request.topic_id,
        correct_inner(ports, principal, request),
    )
    .await
}

fn correction_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientCorrectionReceipt, WorkbenchError> {
    let (stored, cursor): (StoredCorrectionReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientCorrectionReceipt {
        statement: stored.statement,
        version: stored.version,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn correct_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectClientStatementRequest,
) -> Result<(ClientCorrectionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let quote = raw_block(&request.quote, QUOTE_MAX, RefusalFieldWire::ClientQuote)?;
    let speaker = raw_line(
        &request.speaker,
        SPEAKER_MAX,
        RefusalFieldWire::ClientSpeaker,
    )?;
    let reason = raw_block(
        &request.reason,
        REASON_MAX,
        RefusalFieldWire::ClientCorrectionReason,
    )?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientSaidOn,
        }));
    }
    if request.statement == 0 || request.version == 0 {
        return Err(relay_error(ClientRelayError::NoSuchStatement));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, CORRECT, topic_id, request.command_id);
    let digest = correct_digest(&request, quote, speaker, reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Only the recorder corrects, and who recorded a statement never
    // changes, so the permission is judged before the replay; a removed
    // recorder already got `not found` above.
    let statement_id = client_relay::authorize_correction(
        facts,
        &state,
        topic_id,
        request.statement,
        principal_id,
    )
    .map_err(relay_error)?
    .recorded
    .statement_id;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            correction_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(3);
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let reason = new_content(ports.ids, reason, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let corrected = client_relay::decide_correct(
        facts,
        &state,
        client_relay::CorrectClientStatement {
            topic_id,
            statement: request.statement,
            version: request.version,
            corrected_by: principal_id,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            reason,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    let revision = ContextRecords::of(&snapshot).revision_facts(statement_id);
    let reaction = if client_relay::revision_advances(&revision) {
        Some(caused_advance(
            ports,
            &snapshot,
            client_relay::revision_cause(event_id, statement_id),
            event_id,
            with_citing_claims(Vec::new(), &revision),
            principal_id,
        )?)
    } else {
        None
    };
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredCorrectionReceipt {
        statement: corrected.statement,
        version: corrected.version,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(corrected)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let committed = commit_fenced(
        ports,
        principal,
        key,
        digest,
        Judged {
            recorded_at,
            stored,
            events,
            expected_versions,
            content_writes,
        },
        &snapshot,
        statement_id,
    )
    .await?;
    Ok((
        correction_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records what the client said later, differing from an earlier statement:
/// a new statement of the earlier one's kind that supersedes it. Any current
/// member may (D4).
///
/// Order: person check, input validation (the words, the speaker, the date,
/// number 0, the marks' count, duplicates and version 0; no port call),
/// command guard, one snapshot, membership (`not found` otherwise; the
/// permission), the relay state and the markable records folded from that
/// snapshot, and only then an idempotent replay, so a retry of a later
/// statement that succeeded is never refused as already superseded; one
/// clock read, the statement id, the quote and speaker references, the event
/// id; then the superseded statement exists and is not superseded yet, the
/// date, the marks and the references. The batch advances the topic context
/// with the new statement as the cause when the new statement is marked or
/// the superseded one is related to the context, declaring the marked
/// streams and the claims citing the superseded statement.
pub async fn supersede_client_statement(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: SupersedeClientStatementRequest,
) -> Result<ClientSupersessionReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        SUPERSEDE,
        request.topic_id,
        supersede_inner(ports, principal, request),
    )
    .await
}

fn supersession_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientSupersessionReceipt, WorkbenchError> {
    let (stored, cursor): (StoredSupersessionReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientSupersessionReceipt {
        statement: stored.statement,
        supersedes: stored.supersedes,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn supersede_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: SupersedeClientStatementRequest,
) -> Result<(ClientSupersessionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let quote = raw_block(&request.quote, QUOTE_MAX, RefusalFieldWire::ClientQuote)?;
    let speaker = raw_line(
        &request.speaker,
        SPEAKER_MAX,
        RefusalFieldWire::ClientSpeaker,
    )?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientSaidOn,
        }));
    }
    if request.supersedes == 0 {
        return Err(relay_error(ClientRelayError::NoSuchStatement));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, SUPERSEDE, topic_id, request.command_id);
    let digest = supersede_digest(&request, quote, speaker);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    // Membership is the permission (D4); whether the statement is already
    // superseded is judged after the replay.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            supersession_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(2);
    let statement_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_supersede(
        facts,
        &state,
        &context,
        client_relay::SupersedeClientStatement {
            topic_id,
            statement_id,
            recorder: principal_id,
            supersedes: request.supersedes,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            recorded_at_micros: recorded_at,
            changes: request.changes,
        },
    )
    .map_err(relay_error)?;
    let superseded_id = state
        .statement(request.supersedes)
        .ok_or(WorkbenchError::Unavailable)?
        .recorded
        .statement_id;
    let revision = records.revision_facts(superseded_id);
    // The new statement is the cause's target either way, so its own marks
    // and the superseded statement's relation give one carrier.
    let reaction = if recorded.changes.is_some() || client_relay::revision_advances(&revision) {
        let marked = records.declared(recorded.changes.as_deref().unwrap_or_default())?;
        Some(caused_advance(
            ports,
            &snapshot,
            client_relay::revision_cause(event_id, recorded.statement_id),
            event_id,
            with_citing_claims(marked, &revision),
            principal_id,
        )?)
    } else {
        None
    };
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredSupersessionReceipt {
        statement: recorded.statement,
        supersedes: request.supersedes,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let committed = commit_fenced(
        ports,
        principal,
        key,
        digest,
        Judged {
            recorded_at,
            stored,
            events,
            expected_versions,
            content_writes,
        },
        &snapshot,
        superseded_id,
    )
    .await?;
    Ok((
        supersession_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}
