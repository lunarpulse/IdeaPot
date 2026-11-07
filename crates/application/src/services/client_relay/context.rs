// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::read::body;
use super::*;

/// One claim of the topic as a client statement may mark it.
pub(super) struct ContextClaim<'s> {
    pub(super) id: Uuid,
    /// The claim's version as S-02 shows it: its recording and every review.
    pub(super) version: u64,
    /// The claim stream's version, which a statement marking the claim
    /// declares.
    stream_version: u64,
    /// Claims keep their body for good, so every version shows it.
    pub(super) body: &'s ContentRef,
    pub(super) state: EpistemicState,
    pub(super) contributor: Uuid,
    pub(super) interprets: &'s [ClientStatementCitation],
}

/// One invariant of the topic with every version's statement.
struct ContextInvariant<'s> {
    id: Uuid,
    version: u64,
    /// Version `n` at index `n - 1`.
    statements: Vec<&'s ContentRef>,
}

impl<'s> ContextInvariant<'s> {
    fn statement(&self, version: u64) -> Option<&'s ContentRef> {
        let index = usize::try_from(version.checked_sub(1)?).ok()?;
        self.statements.get(index).copied()
    }
}

/// What a client statement may mark and what a marked statement shows, from
/// one snapshot in one ledger pass: the topic's claims in record order, its
/// invariants in proposal order, every wording of its decision, the s1
/// versions of the streams a marking statement declares, and the caused
/// context advances of client statements. Materials, the key question, the
/// topic purpose, AI output and other topics' records are never candidates.
pub(super) struct ContextRecords<'s> {
    topic_id: Uuid,
    pub(super) claims: Vec<ContextClaim<'s>>,
    invariants: Vec<ContextInvariant<'s>>,
    /// Every wording version with its wording, in order; the last is current.
    wordings: Vec<(u64, &'s ContentRef)>,
    /// The decision stream's version.
    decision_stream_version: u64,
    /// Every client statement and client review response advance on the
    /// topic stream with the topic version it moved the topic to.
    advances: Vec<(&'s ChangeCause, u64)>,
}

impl<'s> ContextRecords<'s> {
    pub(super) fn of(snapshot: &'s WorkbenchSnapshot) -> Self {
        let topic_id = snapshot.access.facts.topic_id;
        let decision_id = decision_stream_id(topic_id);
        let mut records = Self {
            topic_id,
            claims: Vec::new(),
            invariants: Vec::new(),
            wordings: Vec::new(),
            decision_stream_version: 0,
            advances: Vec::new(),
        };
        let mut claim_index: BTreeMap<Uuid, usize> = BTreeMap::new();
        let mut topic_version = 0u64;
        for recorded in &snapshot.events {
            let stream_id = recorded.header.stream_id;
            if stream_id == topic_id {
                topic_version += 1;
            }
            if stream_id == decision_id {
                records.decision_stream_version += 1;
            }
            match &recorded.event {
                DomainEvent::ClaimRecorded(event)
                    if event.topic_id == topic_id && !claim_index.contains_key(&event.claim_id) =>
                {
                    claim_index.insert(event.claim_id, records.claims.len());
                    records.claims.push(ContextClaim {
                        id: event.claim_id,
                        version: 1,
                        stream_version: 0,
                        body: &event.body,
                        state: event.state,
                        contributor: event.contributor,
                        interprets: event.interprets.as_deref().unwrap_or_default(),
                    });
                }
                DomainEvent::ClaimReviewed(event) => {
                    if let Some(claim) = claim_index
                        .get(&event.claim_id)
                        .and_then(|index| records.claims.get_mut(*index))
                    {
                        claim.version += 1;
                        claim.state = event.state;
                        if let Some(interprets) = &event.interprets {
                            claim.interprets = interprets;
                        }
                    }
                }
                DomainEvent::TopicInvariantProposed(event)
                    if event.topic_id == topic_id
                        && records
                            .invariants
                            .iter()
                            .all(|invariant| invariant.id != event.invariant_id) =>
                {
                    records.invariants.push(ContextInvariant {
                        id: event.invariant_id,
                        version: 1,
                        statements: vec![&event.statement],
                    });
                }
                DomainEvent::TopicInvariantRevised(event) if event.topic_id == topic_id => {
                    if let Some(invariant) = records
                        .invariants
                        .iter_mut()
                        .find(|invariant| invariant.id == event.invariant_id)
                    {
                        invariant.version += 1;
                        invariant.statements.push(&event.statement);
                    }
                }
                DomainEvent::DecisionProposed(event) if event.topic_id == topic_id => {
                    records.wordings.push((1, &event.wording));
                }
                DomainEvent::DecisionRevised(event) if event.topic_id == topic_id => {
                    records
                        .wordings
                        .push((event.wording_version, &event.wording));
                }
                DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                    topic_id: advanced_topic,
                    cause: Some(cause),
                    ..
                }) if stream_id == topic_id
                    && *advanced_topic == topic_id
                    && matches!(
                        cause.kind,
                        ChangeCauseKind::ClientStatementRecorded
                            | ChangeCauseKind::ClientReviewRecorded
                    ) =>
                {
                    records.advances.push((cause, topic_version));
                }
                _ => {}
            }
            if let Some(claim) = claim_index
                .get(&stream_id)
                .and_then(|index| records.claims.get_mut(*index))
            {
                claim.stream_version += 1;
            }
        }
        records
    }

    /// The facts `decide_record_answer` judges marks against.
    pub(super) fn facts(&self) -> ClientContextFacts {
        ClientContextFacts {
            claims: self
                .claims
                .iter()
                .map(|claim| (claim.id, claim.version))
                .collect(),
            invariants: self
                .invariants
                .iter()
                .map(|invariant| (invariant.id, invariant.version))
                .collect(),
            decision: self
                .wordings
                .last()
                .map(|(version, _)| (decision_stream_id(self.topic_id), *version)),
        }
    }

    fn claim(&self, id: Uuid) -> Option<&ContextClaim<'s>> {
        self.claims.iter().find(|claim| claim.id == id)
    }

    fn invariant(&self, id: Uuid) -> Option<&ContextInvariant<'s>> {
        self.invariants.iter().find(|invariant| invariant.id == id)
    }

    fn wording(&self, version: u64) -> Option<&'s ContentRef> {
        self.wordings
            .iter()
            .rev()
            .find(|(wording_version, _)| *wording_version == version)
            .map(|(_, wording)| *wording)
    }

    /// The streams a marking statement read beyond the topic stream, at
    /// their s1 versions, in the normalized order: each marked claim's
    /// stream and, when marked, the decision stream. Invariants live on the
    /// topic stream, which is already declared.
    pub(super) fn declared(
        &self,
        targets: &[ClientContextTarget],
    ) -> Result<Vec<ExpectedStreamVersion>, WorkbenchError> {
        let mut expected = Vec::with_capacity(targets.len());
        for target in targets {
            match *target {
                ClientContextTarget::Claim { id, .. } => expected.push(ExpectedStreamVersion {
                    stream_id: id,
                    version: self
                        .claim(id)
                        .ok_or(WorkbenchError::Unavailable)?
                        .stream_version,
                }),
                ClientContextTarget::Invariant { .. } => {}
                ClientContextTarget::Decision { id, .. } => expected.push(ExpectedStreamVersion {
                    stream_id: id,
                    version: self.decision_stream_version,
                }),
            }
        }
        Ok(expected)
    }

    /// The topic version the caused advance of `cause` moved the topic to.
    pub(super) fn advanced_to(&self, cause: &ChangeCause) -> Option<u64> {
        self.advances
            .iter()
            .find(|(advanced, _)| *advanced == cause)
            .map(|(_, topic_version)| *topic_version)
    }

    /// Whether the statement `statement_id` is related to the context, from
    /// this one snapshot: some client statement advance on the topic stream
    /// names it as its target (a marked recording, an earlier advancing
    /// correction, an advancing later statement), and the claims of this
    /// topic whose current citations name it, in claim record order, each
    /// with its claim stream version.
    pub(super) fn revision_facts(&self, statement_id: Uuid) -> client_relay::ClientRevisionFacts {
        let target = ideapot_domain::cause::ChangeTarget::ClientStatement { id: statement_id };
        client_relay::ClientRevisionFacts {
            advanced: self
                .advances
                .iter()
                .any(|(cause, _)| cause.target == target),
            citing_claims: self
                .claims
                .iter()
                .filter(|claim| {
                    claim
                        .interprets
                        .iter()
                        .any(|citation| citation.statement_id == statement_id)
                })
                .map(|claim| (claim.id, claim.stream_version))
                .collect(),
        }
    }

    /// The marked targets with the text of the version each was marked at
    /// (a claim's body, that invariant version's statement, that decision
    /// wording), as excerpts. A target the snapshot does not hold is a
    /// storage fault.
    pub(super) async fn targets_wire(
        &self,
        content: &dyn ContentStorePort,
        targets: &[ClientContextTarget],
    ) -> Result<Vec<ClientContextTargetWire>, WorkbenchError> {
        let mut wires = Vec::with_capacity(targets.len());
        for target in targets {
            let (kind, version, reference) = match *target {
                ClientContextTarget::Claim { id, version } => (
                    ClientContextTargetKindWire::Claim,
                    version,
                    self.claim(id).map(|claim| claim.body),
                ),
                ClientContextTarget::Invariant { id, version } => (
                    ClientContextTargetKindWire::Invariant,
                    version,
                    self.invariant(id)
                        .and_then(|invariant| invariant.statement(version)),
                ),
                ClientContextTarget::Decision { id, version } => (
                    ClientContextTargetKindWire::Decision,
                    version,
                    if id == decision_stream_id(self.topic_id) {
                        self.wording(version)
                    } else {
                        None
                    },
                ),
            };
            let reference = reference.ok_or(WorkbenchError::Unavailable)?;
            wires.push(ClientContextTargetWire {
                kind,
                version,
                text: excerpt(&body(content, reference).await?),
            });
        }
        Ok(wires)
    }

    /// What a statement may mark now, the same for every current member:
    /// each claim's body and state, each invariant's current statement and
    /// version, the decision's current wording and wording version.
    pub(super) async fn candidates_wire(
        &self,
        content: &dyn ContentStorePort,
    ) -> Result<ClientContextCandidatesWire, WorkbenchError> {
        let mut claims = Vec::with_capacity(self.claims.len());
        for claim in &self.claims {
            claims.push(ClientClaimCandidateWire {
                claim_id: claim.id,
                version: claim.version,
                text: excerpt(&body(content, claim.body).await?),
                state: state_label(claim.state).into(),
            });
        }
        let mut invariants = Vec::with_capacity(self.invariants.len());
        for invariant in &self.invariants {
            let statement = invariant
                .statement(invariant.version)
                .ok_or(WorkbenchError::Unavailable)?;
            invariants.push(ClientInvariantCandidateWire {
                invariant_id: invariant.id,
                version: invariant.version,
                text: excerpt(&body(content, statement).await?),
            });
        }
        let decision = match self.wordings.last() {
            Some(&(wording_version, wording)) => Some(ClientDecisionCandidateWire {
                wording_version,
                text: excerpt(&body(content, wording).await?),
            }),
            None => None,
        };
        Ok(ClientContextCandidatesWire {
            claims,
            invariants,
            decision,
        })
    }
}

/// The same-batch reaction of a statement that changes the context.
pub(super) struct ContextReaction {
    /// The streams the command read to judge the reaction (marked claim
    /// streams, the decision stream when marked, claims citing a revised
    /// statement), then every stream the reconsideration reaction declares.
    pub(super) expected: Vec<ExpectedStreamVersion>,
    /// The caused topic context advance, then every reconsideration event.
    pub(super) events: Vec<Pending>,
    /// The topic version the advance moves the topic to.
    pub(super) topic_version: u64,
}

/// The reacting facts of a marked statement, all caused by the statement
/// event `statement_event_id`: the topic context advances with the
/// `ClientStatementRecorded` cause (topic +1), and the reconsideration
/// reaction adds every stream it declares and every event it returns
/// (opening and execution freeze) unchanged. `None` for an unmarked
/// statement, which writes nothing beyond the relay stream. Judged on the
/// command's one snapshot; the marked claim streams and the decision stream
/// are declared at that snapshot's versions so the marked versions are still
/// current at commit.
pub(super) fn context_reaction(
    ports: &TopicCommandPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    records: &ContextRecords<'_>,
    recorded: &ClientStatementRecorded,
    statement_event_id: Uuid,
    principal_id: Uuid,
) -> Result<Option<ContextReaction>, WorkbenchError> {
    let Some(cause) = context_cause(statement_event_id, recorded) else {
        return Ok(None);
    };
    let declared = records.declared(recorded.changes.as_deref().unwrap_or_default())?;
    caused_reaction(
        ports,
        snapshot,
        cause,
        statement_event_id,
        declared,
        principal_id,
    )
    .map(Some)
}

/// The topic context advance with `cause`, caused by the relay event
/// `source_event_id` (topic +1, no material), and the reconsideration
/// reaction's every declared stream and event unchanged, judged on the
/// command's one snapshot. `declared` are the streams the command judged
/// beyond the topic and relay streams, declared before the reaction's.
pub(super) fn caused_reaction(
    ports: &TopicCommandPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    cause: ChangeCause,
    source_event_id: Uuid,
    declared: Vec<ExpectedStreamVersion>,
    principal_id: Uuid,
) -> Result<ContextReaction, WorkbenchError> {
    let facts = &snapshot.access.facts;
    let topic_id = facts.topic_id;
    let mut topic_state = TopicWorkbenchState::default();
    for event in snapshot
        .events
        .iter()
        .filter(|event| event.header.stream_id == topic_id)
    {
        topic::evolve_workbench(&mut topic_state, &event.event);
    }
    let advanced = topic::decide_advance_context(
        &topic_state,
        AdvanceTopicContext {
            topic_id,
            material_id: None,
            material_version: None,
            cause: Some(cause.clone()),
            advanced_by: principal_id,
        },
    )
    .map_err(|_| WorkbenchError::Unavailable)?;
    let topic_version = facts
        .version
        .checked_add(1)
        .ok_or(WorkbenchError::Conflict)?;
    let reaction = react(ReconsiderationReactionInput {
        snapshot,
        topic_id,
        topic_version,
        causes: vec![cause],
    })?;
    let mut expected = declared;
    expected.extend(reaction.expected);
    let mut events = Vec::with_capacity(1 + reaction.events.len());
    events.push(Pending {
        event_id: ports.ids.next_event_id(),
        stream_id: topic_id,
        causation_id: source_event_id,
        event: DomainEvent::TopicContextAdvanced(advanced),
    });
    for (stream_id, event) in reaction.events {
        events.push(Pending {
            event_id: ports.ids.next_event_id(),
            stream_id,
            causation_id: source_event_id,
            event,
        });
    }
    Ok(ContextReaction {
        expected,
        events,
        topic_version,
    })
}

/// `declared` followed by each claim stream citing the revised statement at
/// its s1 version, in claim record order, a stream already declared once.
pub(super) fn with_citing_claims(
    mut declared: Vec<ExpectedStreamVersion>,
    revision: &client_relay::ClientRevisionFacts,
) -> Vec<ExpectedStreamVersion> {
    for &(claim_id, version) in &revision.citing_claims {
        if declared
            .iter()
            .all(|expected| expected.stream_id != claim_id)
        {
            declared.push(ExpectedStreamVersion {
                stream_id: claim_id,
                version,
            });
        }
    }
    declared
}
