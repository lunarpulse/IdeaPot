// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::*;

/// Records that the recording member relayed the current official result to
/// the client, as previewed, how and on which day. Any current member may
/// (D4); the same official version may be relayed more than once; nothing is
/// sent to the client and nothing but the relay stream is written.
///
/// Order: person check, input validation (the date is a UTC midnight, a
/// previewed official version and reconsideration number are not 0; no port
/// call), command guard, one snapshot, membership (`not found` otherwise; the
/// permission), the relay state and the current official version folded from
/// that snapshot, and only then an idempotent replay, so a retry of a relay
/// that succeeded gets its receipt even after the official version moved on;
/// one clock read (the header time and the recording time the date is
/// judged against), the event id; then official content exists, the preview
/// is still the current official version and standing (`Conflict`
/// otherwise), and the date lies between the officialization day and the
/// recording. The batch declares the topic, relay and official streams at
/// their judged versions, no topic-wide guard, writes one event on the relay
/// stream and no body.
pub async fn record_result_review_relay(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordResultReviewRelayRequest,
) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_RESULT_RELAY,
        request.topic_id,
        result_relay_inner(ports, principal, request),
    )
    .await
}

fn result_relay_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
    let (stored, cursor): (StoredResultRelayReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ResultReviewRelayReceipt {
        result_relay: stored.result_relay,
        official_version: stored.official_version,
        cursor,
    })
}

async fn result_relay_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordResultReviewRelayRequest,
) -> Result<(ResultReviewRelayReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    if request.relayed_on_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientRelayedOn,
        }));
    }
    let unpreviewed_reconsideration = matches!(
        request.standing,
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration: 0,
            ..
        }
    );
    if request.official_version == 0 || unpreviewed_reconsideration {
        return Err(WorkbenchError::Invalid(MessageCodeWire::PreviewFirst));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        RECORD_RESULT_RELAY,
        topic_id,
        request.command_id,
    );
    let digest = result_relay_digest(&request);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let current = current_official(&snapshot)?;
    let official = current.as_ref().map(current_official_facts).transpose()?;
    // Membership is the permission (D4); the current official version is
    // judged after the replay, so a relay that committed keeps its receipt
    // whatever was officialized or reconsidered since.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            result_relay_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let event_id = ports.ids.next_event_id();
    let relayed = client_relay::decide_record_result_relay(
        facts,
        &state,
        official.as_ref(),
        RecordResultReviewRelay {
            topic_id,
            relayer: principal_id,
            official_version: request.official_version,
            standing: request.standing,
            channel: request.channel,
            relayed_on_micros: request.relayed_on_micros,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    // The decision refuses a topic without official content, so the official
    // stream read here always exists.
    let official_stream_version = current
        .map(|current| current.official_stream_version)
        .ok_or(WorkbenchError::Unavailable)?;
    let judged = Judged {
        recorded_at,
        stored: StoredResultRelayReceipt {
            result_relay: relayed.result_relay,
            official_version: relayed.official_version,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ResultReviewRelayed(relayed)),
        }],
        // The official stream at `OfficialState.version`: the official
        // record, its reconsideration standing and its officialization day.
        expected_versions: vec![
            topic_expected(facts),
            relay_expected(topic_id, &state),
            ExpectedStreamVersion {
                stream_id: official_stream_id(topic_id),
                version: official_stream_version,
            },
        ],
        content_writes: Vec::new(),
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        result_relay_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records the client's explicit review response to one result relay. Any
/// current member may (D4), also for a relay of a past official version;
/// only the recorder of the replaced response may correct it.
///
/// Order: person check, input validation (raw control characters in the
/// words, the speaker, the conditions and a correction's reason refused
/// before trimming; the conditions only and always for an acceptance with
/// conditions; the date is a UTC midnight; relay, replaced response and
/// evidence version 0; marks only for a non-acceptance or change request,
/// their count, duplicates and version 0; no port call), command guard, one
/// snapshot, membership (`not found` otherwise; the permission to record),
/// the relay state, the markable records and the citable materials folded
/// from that snapshot, and only then an idempotent replay; one clock read,
/// the review id, the words, speaker, conditions and reason references, the
/// event id; then `decide_record_review` (the relay, the replacement chain,
/// the correction's recorder, the dates, the marks, the evidence). The batch
/// declares the topic and relay streams and the cited material's stream at
/// their judged versions, never the official stream, no topic-wide guard,
/// and writes one event on the relay stream; a marked response also writes
/// its context reaction in the same batch, like a marked statement.
pub async fn record_client_review(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientReviewRequest,
) -> Result<ClientReviewReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_REVIEW,
        request.topic_id,
        review_inner(ports, principal, request),
    )
    .await
}

fn review_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientReviewReceipt, WorkbenchError> {
    let (stored, cursor): (StoredReviewReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientReviewReceipt {
        review: stored.review,
        result_relay: stored.result_relay,
        official_version: stored.official_version,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn review_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientReviewRequest,
) -> Result<(ClientReviewReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let quote = raw_block(&request.quote, QUOTE_MAX, RefusalFieldWire::ClientQuote)?;
    let speaker = raw_line(
        &request.speaker,
        SPEAKER_MAX,
        RefusalFieldWire::ClientSpeaker,
    )?;
    let outcome = checked_outcome(request.outcome, request.conditions.as_deref())?;
    let replaces = checked_replaces(request.replaces.as_ref())?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(MessageCodeWire::DateFormat {
            field: RefusalFieldWire::ClientSaidOn,
        }));
    }
    if request.result_relay == 0 {
        return Err(relay_error(ClientRelayError::NoSuchResultRelay));
    }
    if request
        .replaces
        .as_ref()
        .is_some_and(|replaces| replaces.review() == 0)
    {
        return Err(relay_error(ClientRelayError::NoSuchReview));
    }
    if request
        .evidence
        .as_ref()
        .is_some_and(|evidence| evidence.version == 0)
    {
        return Err(relay_error(ClientRelayError::NoSuchEvidence));
    }
    if !request.changes.is_empty() && outcome.is_acceptance() {
        return Err(relay_error(ClientRelayError::ContextMarksNotAllowed));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_REVIEW, topic_id, request.command_id);
    let digest = review_digest(&request, outcome, quote, speaker, replaces);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    let fold = Fold::from_snapshot(&snapshot);
    let evidence = review_evidence_facts(&fold, facts);
    // Membership is the permission to record (D4). The correction's
    // permission (the replaced response's recorder) is judged after the
    // replay: the key holds the principal and a recorder never changes, so a
    // stored receipt replays only a correction its recorder committed.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            review_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(4);
    let review_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let outcome = match outcome {
        CheckedOutcome::Accepted => ClientReviewOutcome::Accepted,
        CheckedOutcome::ConditionallyAccepted(conditions) => {
            ClientReviewOutcome::ConditionallyAccepted {
                conditions: new_content(ports.ids, conditions, &mut content_writes),
            }
        }
        CheckedOutcome::NotAccepted => ClientReviewOutcome::NotAccepted,
        CheckedOutcome::ChangeRequested => ClientReviewOutcome::ChangeRequested,
    };
    let replaces = match replaces {
        None => None,
        Some(CheckedReplaces::LaterResponse(review)) => {
            Some(ClientReviewReplaces::LaterResponse { review })
        }
        Some(CheckedReplaces::Correction(review, reason)) => {
            Some(ClientReviewReplaces::Correction {
                review,
                reason: new_content(ports.ids, reason, &mut content_writes),
            })
        }
    };
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_review(
        facts,
        &state,
        &context,
        &evidence,
        RecordClientReview {
            topic_id,
            review_id,
            recorder: principal_id,
            result_relay: request.result_relay,
            outcome,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            evidence: request.evidence,
            replaces,
            changes: request.changes,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    // The cited material's stream at its judged version: its current
    // version, withdrawal and access.
    let evidence_expected = match &recorded.evidence {
        Some(cited) => Some(ExpectedStreamVersion {
            stream_id: cited.material_id,
            version: fold
                .versions
                .get(&cited.material_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)?,
        }),
        None => None,
    };
    let reaction = match review_context_cause(event_id, &recorded) {
        Some(cause) => {
            let declared = records.declared(recorded.changes.as_deref().unwrap_or_default())?;
            Some(caused_advance(
                ports,
                &snapshot,
                cause,
                event_id,
                declared,
                principal_id,
            )?)
        }
        None => None,
    };
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    expected_versions.extend(evidence_expected);
    let mut stored = StoredReviewReceipt {
        review: recorded.review,
        result_relay: recorded.result_relay,
        official_version: recorded.official_version,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(recorded)),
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
        review_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}
