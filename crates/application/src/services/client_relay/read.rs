// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

impl ClientRelayService {
    pub fn new(
        reads: Arc<dyn WorkbenchReadPort>,
        access: Arc<dyn AccessReadPort>,
        content: Arc<dyn ContentStorePort>,
        clock: Arc<dyn ClockPort>,
    ) -> Self {
        Self {
            reads,
            access,
            content,
            clock,
        }
    }

    /// One snapshot, authorized (`not found` for a non-member or a missing
    /// topic alike), folded; each body reference read once per request;
    /// names are current handles or `a former member`; a marked statement
    /// shows the topic version its caused advance moved the topic to and its
    /// targets at the marked versions; and a final light access recheck at
    /// the snapshot's topic version. A question's status comes from its
    /// answers, relays and no responses only; the clock is read once, for
    /// `read_at_micros` alone, so no status, field or order depends on time.
    /// The current official version (the 5.1 definition, with its standing)
    /// and each result relay with the body of the official record it names
    /// come from the same snapshot; a relay whose official record is missing
    /// or differs in its versions is a storage fault. No execution fact is
    /// read. Each result relay carries its client review responses with
    /// their evidence's current state, and the client review status of the
    /// current official version comes from the relay records alone. Carries
    /// no member, account, event, statement, review or content id; the only
    /// ids are the candidates' claim and invariant ids and the evidence
    /// candidates' material ids (topic-members materials only) every member
    /// already reads on S-02.
    pub async fn read_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ClientRelayWire, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let state = fold_client_relay(&snapshot)?;
        let records = ContextRecords::of(&snapshot);
        let stream_id = client_relay_stream_id(snapshot.access.facts.topic_id);
        let recorded_at: BTreeMap<Uuid, i64> = snapshot
            .events
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream_id)
            .map(|recorded| (recorded.header.event_id, recorded.header.recorded_at))
            .collect();
        let at = |event_id: Uuid| {
            recorded_at
                .get(&event_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)
        };
        let cache = CachedContent::new(self.content.as_ref());
        let content: &dyn ContentStorePort = &cache;
        let mut questions = Vec::with_capacity(state.questions.len());
        for record in state.questions.iter().rev() {
            let posed = &record.posed;
            let mut answers = Vec::new();
            for statement in state.answers_to(posed.question) {
                answers.push(
                    statement_wire(
                        content,
                        &snapshot,
                        &records,
                        statement,
                        at(statement.event_id)?,
                        &recorded_at,
                    )
                    .await?,
                );
            }
            let mut relays = Vec::new();
            for relay in state.relays_of(posed.question) {
                let relayed = &relay.relayed;
                relays.push(ClientQuestionRelayWire {
                    relay: relayed.relay,
                    channel: channel_wire(relayed.channel),
                    relayed_on_micros: relayed.relayed_on_micros,
                    relayer: member_name(&snapshot, relayed.relayer),
                    topic_version: relayed.topic_version,
                    recorded_at_micros: at(relay.event_id)?,
                });
            }
            let mut no_responses = Vec::new();
            for no_response in state.no_responses_of(posed.question) {
                let recorded = &no_response.recorded;
                no_responses.push(ClientNoResponseWire {
                    no_response: recorded.no_response,
                    relay: recorded.relay,
                    checked_on_micros: recorded.checked_on_micros,
                    reason: body(content, &recorded.reason).await?,
                    recorder: member_name(&snapshot, recorded.recorder),
                    topic_version: recorded.topic_version,
                    recorded_at_micros: at(no_response.event_id)?,
                });
            }
            let status = state
                .question_status(posed.question)
                .map(status_wire)
                .ok_or(WorkbenchError::Unavailable)?;
            questions.push(ClientQuestionWire {
                question: posed.question,
                text: body(content, &posed.body).await?,
                author: member_name(&snapshot, posed.author),
                topic_version: posed.topic_version,
                posed_at_micros: at(record.event_id)?,
                status,
                answers,
                relays,
                no_responses,
            });
        }
        let mut opinions = Vec::new();
        for statement in state.statements.iter().rev().filter(|statement| {
            statement.recorded.kind == client_relay::ClientStatementKind::Opinion
        }) {
            let wire = statement_wire(
                content,
                &snapshot,
                &records,
                statement,
                at(statement.event_id)?,
                &recorded_at,
            )
            .await?;
            opinions.push(ClientOpinionWire {
                statement: wire.statement,
                quote: wire.quote,
                speaker: wire.speaker,
                channel: wire.channel,
                source_time_micros: wire.source_time_micros,
                recorder: wire.recorder,
                topic_version: wire.topic_version,
                recorded_at_micros: wire.recorded_at_micros,
                context_change: wire.context_change,
                interpretations: wire.interpretations,
                corrections: wire.corrections,
                superseded_by: wire.superseded_by,
                supersedes: wire.supersedes,
            });
        }
        let context_targets = records.candidates_wire(content).await?;
        let review = result_review_wire(content, &snapshot, &state, &records, &recorded_at).await?;
        let topic_version = snapshot.access.facts.version;
        recheck_topic_access(&self.access, viewer, topic_id, topic_version).await?;
        Ok((
            ClientRelayWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                questions,
                opinions,
                context_targets,
                official: review.official,
                result_relays: review.result_relays,
                latest_client_review: review.latest_client_review,
                review_evidence_candidates: review.review_evidence_candidates,
            },
            snapshot.access.authorization_position,
        ))
    }

    /// The S-02 client relay summary, the same for every current member:
    /// how many questions are kept, how many the client has not confirmed
    /// (`client_unconfirmed`) and how many have a recorded no response (a
    /// subset), how many statements are not superseded (answers and
    /// opinions; a correction is the same statement), and, with official
    /// content, the client review lines of the current official version by
    /// the official view's own definition (`official_client_review`).
    ///
    /// Order: one snapshot, authorized (`not found` for a non-member or a
    /// missing topic alike); the relay state and the current official
    /// version folded from it; the counts, from the relay records alone (no
    /// body is read); one light access recheck at the snapshot's topic
    /// version; the clock read once, for `read_at_micros` alone, so no count
    /// or line depends on time, a deadline or whether anything was read.
    /// Carries no name, body or id.
    pub async fn summary_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ClientRelaySummaryWire, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let state = fold_client_relay(&snapshot)?;
        let official = match current_official(&snapshot)? {
            Some(current) => {
                let (latest_client_relay, latest_client_review) =
                    official_client_review(&state, &current)?;
                Some(ClientRelaySummaryOfficialWire {
                    official_version: current.record.official_version,
                    latest_client_relay,
                    latest_client_review,
                })
            }
            // A result relay is only ever recorded against an official
            // record, and official records are never removed.
            None if !state.result_relays.is_empty() => return Err(WorkbenchError::Unavailable),
            None => None,
        };
        let (mut questions, mut unconfirmed_questions, mut no_response_questions) = (0, 0, 0);
        for record in &state.questions {
            let status = state
                .question_status(record.posed.question)
                .ok_or(WorkbenchError::Unavailable)?;
            questions += 1;
            if status.client_unconfirmed() {
                unconfirmed_questions += 1;
            }
            if status == ClientQuestionStatus::NoResponseRecorded {
                no_response_questions += 1;
            }
        }
        let statements = state
            .statements
            .iter()
            .filter(|statement| statement.superseded_by.is_none())
            .count() as u64;
        let topic_version = snapshot.access.facts.version;
        recheck_topic_access(&self.access, viewer, topic_id, topic_version).await?;
        Ok((
            ClientRelaySummaryWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                questions,
                unconfirmed_questions,
                no_response_questions,
                statements,
                official,
            },
            snapshot.access.authorization_position,
        ))
    }
}

/// The S-11 result review, from the read's one snapshot.
struct ResultReview {
    official: Option<ClientRelayOfficialWire>,
    result_relays: Vec<ResultRelayWire>,
    latest_client_review: Option<LatestClientReviewWire>,
    review_evidence_candidates: Vec<ClientReviewEvidenceCandidateWire>,
}

/// The S-11 result review: the current official version a relay would
/// relay, with its bodies and standing, and every result relay newest first
/// with the bodies of the official record it names, the standing it was
/// relayed with, its currency against the current official version and its
/// client review responses; with a result relay, also the client review
/// status of the current official version and the materials a response may
/// cite.
async fn result_review_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    state: &ClientRelayState,
    records: &ContextRecords<'_>,
    recorded_at: &BTreeMap<Uuid, i64>,
) -> Result<ResultReview, WorkbenchError> {
    let current = current_official(snapshot)?;
    let official = match &current {
        Some(current) => {
            let record = &current.record;
            Some(ClientRelayOfficialWire {
                official_version: record.official_version,
                wording_version: record.wording_version,
                topic_version: record.topic_version,
                wording: body(content, &record.wording).await?,
                conditions: optional_body(content, record.conditions.as_ref()).await?,
                uncertainty: optional_body(content, record.uncertainty.as_ref()).await?,
                agreement: agreement_wire(&current.agreement),
                officialized_at_micros: current.officialized_at_micros,
            })
        }
        None => None,
    };
    if state.result_relays.is_empty() {
        return Ok(ResultReview {
            official,
            result_relays: Vec::new(),
            latest_client_review: None,
            review_evidence_candidates: Vec::new(),
        });
    }
    // A result relay is only ever recorded against an official record, and
    // official records are never removed.
    let current = current.as_ref().ok_or(WorkbenchError::Unavailable)?;
    let (_, latest_client_review) = official_client_review(state, current)?;
    let current = current_official_facts(current)?;
    let fold = Fold::from_snapshot(snapshot);
    let mut result_relays = Vec::with_capacity(state.result_relays.len());
    for record in state.result_relays.iter().rev() {
        let relayed = &record.relayed;
        let source = official_record(snapshot, relayed.official_event_id)
            .filter(|source| {
                source.official_version == relayed.official_version
                    && source.wording_version == relayed.wording_version
                    && source.topic_version == relayed.official_topic_version
            })
            .ok_or(WorkbenchError::Unavailable)?;
        let mut reviews = Vec::new();
        for review in state.reviews_of(relayed.result_relay) {
            reviews.push(
                review_wire(
                    content,
                    ReviewSources {
                        snapshot,
                        records,
                        state,
                        fold: &fold,
                        recorded_at,
                    },
                    review,
                )
                .await?,
            );
        }
        result_relays.push(ResultRelayWire {
            result_relay: relayed.result_relay,
            official_version: relayed.official_version,
            wording_version: relayed.wording_version,
            official_topic_version: relayed.official_topic_version,
            agreement: standing_wire(relayed.standing),
            currency: currency_wire(result_relay_currency(relayed, &current)),
            wording: body(content, &source.wording).await?,
            conditions: optional_body(content, source.conditions.as_ref()).await?,
            uncertainty: optional_body(content, source.uncertainty.as_ref()).await?,
            channel: channel_wire(relayed.channel),
            relayed_on_micros: relayed.relayed_on_micros,
            relayer: member_name(snapshot, relayed.relayer),
            topic_version: relayed.topic_version,
            recorded_at_micros: recorded_at
                .get(&record.event_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)?,
            reviews,
        });
    }
    let mut review_evidence_candidates = Vec::new();
    for (material_id, material) in citable_materials(&fold, snapshot.access.facts.topic_id) {
        review_evidence_candidates.push(ClientReviewEvidenceCandidateWire {
            material_id,
            version: material.version,
            title: body(content, &material.registration.title).await?,
        });
    }
    Ok(ResultReview {
        official,
        result_relays,
        latest_client_review,
        review_evidence_candidates,
    })
}

/// What a client review response's wire form is read from, all of the
/// read's one snapshot.
#[derive(Clone, Copy)]
struct ReviewSources<'r, 's> {
    snapshot: &'r WorkbenchSnapshot,
    records: &'r ContextRecords<'s>,
    state: &'r ClientRelayState,
    fold: &'r Fold,
    recorded_at: &'r BTreeMap<Uuid, i64>,
}

/// One client review response as S-11 shows it: its bodies, the recorder's
/// handle, its evidence with the material's current version and
/// availability, what it replaces and what replaced it, and for a marked
/// response the topic version its caused advance moved the topic to with
/// its targets at the marked versions.
async fn review_wire(
    content: &dyn ContentStorePort,
    sources: ReviewSources<'_, '_>,
    review: &ReviewRecord,
) -> Result<ClientReviewWire, WorkbenchError> {
    let recorded = &review.recorded;
    let conditions = match &recorded.outcome {
        ClientReviewOutcome::ConditionallyAccepted { conditions } => {
            Some(body(content, conditions).await?)
        }
        ClientReviewOutcome::Accepted
        | ClientReviewOutcome::NotAccepted
        | ClientReviewOutcome::ChangeRequested => None,
    };
    let evidence = match &recorded.evidence {
        Some(cited) => {
            let material = sources
                .fold
                .materials
                .get(&cited.material_id)
                .ok_or(WorkbenchError::Unavailable)?;
            Some(ClientReviewEvidenceWire {
                title: body(content, &material.registration.title).await?,
                version: cited.version,
                current_version: material.version,
                available: !material.unavailable(),
            })
        }
        None => None,
    };
    let replaces = match &recorded.replaces {
        Some(ClientReviewReplaces::LaterResponse { review }) => Some(ClientReviewReplacesWire {
            review: *review,
            kind: ClientReviewReplacementKindWire::LaterResponse,
            reason: None,
        }),
        Some(ClientReviewReplaces::Correction { review, reason }) => {
            Some(ClientReviewReplacesWire {
                review: *review,
                kind: ClientReviewReplacementKindWire::Correction,
                reason: Some(body(content, reason).await?),
            })
        }
        None => None,
    };
    let replaced_by = sources
        .state
        .replacement_of(recorded.review)
        .and_then(|later| {
            later
                .recorded
                .replaces
                .as_ref()
                .map(|replaces| ClientReviewReplacedByWire {
                    review: later.recorded.review,
                    kind: replacement_kind(replaces),
                })
        });
    let context_change = match (
        review_context_cause(review.event_id, recorded),
        recorded.changes.as_deref(),
    ) {
        (Some(cause), Some(targets)) => Some(ClientContextChangeWire {
            topic_version: sources
                .records
                .advanced_to(&cause)
                .ok_or(WorkbenchError::Unavailable)?,
            targets: sources.records.targets_wire(content, targets).await?,
        }),
        _ => None,
    };
    Ok(ClientReviewWire {
        review: recorded.review,
        outcome: outcome_wire(&recorded.outcome),
        conditions,
        quote: body(content, &recorded.quote).await?,
        speaker: body(content, &recorded.speaker).await?,
        channel: channel_wire(recorded.channel),
        source_time_micros: recorded.source_time_micros,
        recorder: member_name(sources.snapshot, recorded.recorder),
        topic_version: recorded.topic_version,
        recorded_at_micros: sources
            .recorded_at
            .get(&review.event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)?,
        evidence,
        replaces,
        replaced_by,
        context_change,
    })
}

async fn statement_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    records: &ContextRecords<'_>,
    statement: &client_relay::StatementRecord,
    recorded_at_micros: i64,
    recorded_at: &BTreeMap<Uuid, i64>,
) -> Result<ClientAnswerWire, WorkbenchError> {
    let recorded = &statement.recorded;
    let context_change = match (
        context_cause(statement.event_id, recorded),
        recorded.changes.as_deref(),
    ) {
        (Some(cause), Some(targets)) => Some(ClientContextChangeWire {
            topic_version: records
                .advanced_to(&cause)
                .ok_or(WorkbenchError::Unavailable)?,
            targets: records.targets_wire(content, targets).await?,
        }),
        _ => None,
    };
    let mut interpretations = Vec::new();
    for claim in &records.claims {
        if let Some(citation) = claim
            .interprets
            .iter()
            .find(|citation| citation.statement_id == recorded.statement_id)
        {
            interpretations.push(ClientInterpretationWire {
                claim_id: claim.id,
                version: claim.version,
                text: body(content, claim.body).await?,
                state: state_label(claim.state).into(),
                author: member_name(snapshot, claim.contributor),
                cited_version: (citation.version != statement.version).then_some(citation.version),
            });
        }
    }
    Ok(ClientAnswerWire {
        statement: recorded.statement,
        quote: body(content, &statement.current.quote).await?,
        speaker: body(content, &statement.current.speaker).await?,
        channel: channel_wire(statement.current.channel),
        source_time_micros: statement.current.source_time_micros,
        recorder: member_name(snapshot, recorded.recorder),
        topic_version: recorded.topic_version,
        recorded_at_micros,
        context_change,
        interpretations,
        corrections: corrections_wire(content, snapshot, records, statement, recorded_at).await?,
        superseded_by: statement.superseded_by,
        supersedes: recorded.supersedes.map(|supersedes| {
            ideapot_wire::client_relay::ClientSupersedesWire {
                statement: supersedes,
                context_topic_version: records.advanced_to(&client_relay::revision_cause(
                    statement.event_id,
                    recorded.statement_id,
                )),
            }
        }),
    })
}

async fn wording_wire(
    content: &dyn ContentStorePort,
    version: u64,
    quote: &ContentRef,
    speaker: &ContentRef,
    channel: ClientChannel,
    source_time_micros: i64,
) -> Result<ideapot_wire::client_relay::ClientWordingWire, WorkbenchError> {
    Ok(ideapot_wire::client_relay::ClientWordingWire {
        version,
        quote: body(content, quote).await?,
        speaker: body(content, speaker).await?,
        channel: channel_wire(channel),
        source_time_micros,
    })
}

async fn corrections_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    records: &ContextRecords<'_>,
    statement: &client_relay::StatementRecord,
    recorded_at: &BTreeMap<Uuid, i64>,
) -> Result<Vec<ideapot_wire::client_relay::ClientCorrectionWire>, WorkbenchError> {
    let original = &statement.recorded;
    let mut previous = (
        &original.quote,
        &original.speaker,
        original.channel,
        original.source_time_micros,
    );
    let mut corrections = Vec::with_capacity(statement.corrections.len());
    for correction in &statement.corrections {
        let corrected = &correction.corrected;
        let corrected_at_micros = recorded_at
            .get(&correction.event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)?;
        corrections.push(ideapot_wire::client_relay::ClientCorrectionWire {
            version: corrected.version,
            reason: body(content, &corrected.reason).await?,
            corrected_by: member_name(snapshot, corrected.corrected_by),
            corrected_at_micros,
            context_topic_version: records.advanced_to(&client_relay::revision_cause(
                correction.event_id,
                corrected.statement_id,
            )),
            previous: wording_wire(
                content,
                corrected.version - 1,
                previous.0,
                previous.1,
                previous.2,
                previous.3,
            )
            .await?,
        });
        previous = (
            &corrected.quote,
            &corrected.speaker,
            corrected.channel,
            corrected.source_time_micros,
        );
    }
    Ok(corrections)
}

pub(super) async fn body(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<String, WorkbenchError> {
    content
        .get(reference)
        .await?
        .ok_or(WorkbenchError::Unavailable)
}

async fn optional_body(
    content: &dyn ContentStorePort,
    reference: Option<&ContentRef>,
) -> Result<Option<String>, WorkbenchError> {
    match reference {
        Some(reference) => Ok(Some(body(content, reference).await?)),
        None => Ok(None),
    }
}
