// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned decision wording, explicit statements, and access-filtered consensus reads.
use super::workbench::{content, domain_error, handle, required, Fold, WorkbenchError};
use crate::{
    ports::TopicSnapshotGuard, AccessReadPort, AccessService, ClockPort, CommitBatch, CommitPort,
    ContentRef, ContentStorePort, DomainEvent, ExpectedStreamVersion, IdPort, IdempotencyKey,
    IdempotencyRecord, Principal, RecordedDomainEvent, Uuid, WorkbenchReadPort,
};
use ideapot_domain::{agreement, alignment};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::{
    agreement::*, workbench::WorkbenchResultWire, MessageCodeWire, RefusalFieldWire,
};
use std::{collections::BTreeMap, sync::Arc};

fn optional_content(
    writes: &mut Vec<crate::ContentWrite>,
    ids: &dyn IdPort,
    body: String,
) -> Option<ContentRef> {
    (!body.trim().is_empty()).then(|| content(writes, ids, body))
}
fn agreement_error(error: agreement::AgreementError) -> WorkbenchError {
    match error {
        agreement::AgreementError::Conflict | agreement::AgreementError::DecisionAlreadyExists => {
            WorkbenchError::Conflict
        }
        other => domain_error(other),
    }
}

/// Application-only identity carrier. Never serialized into the shared wire DTO.
pub(crate) struct AgreementRead {
    pub(crate) view: TopicAgreementWire,
    pub(crate) member_ids: Vec<Uuid>,
}

pub struct TopicAgreementService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}
impl TopicAgreementService {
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
    async fn body(&self, reference: &ContentRef) -> Result<String, WorkbenchError> {
        self.content
            .get(reference)
            .await?
            .ok_or(WorkbenchError::Unavailable)
    }
    async fn optional_body(
        &self,
        reference: Option<&ContentRef>,
    ) -> Result<Option<String>, WorkbenchError> {
        match reference {
            Some(reference) => Ok(Some(self.body(reference).await?)),
            None => Ok(None),
        }
    }
    async fn wording(
        &self,
        version: &agreement::DecisionVersion,
        snapshot: &crate::WorkbenchSnapshot,
        recorded_at_micros: i64,
    ) -> Result<EarlierDecisionWordingWire, WorkbenchError> {
        Ok(EarlierDecisionWordingWire {
            wording_version: version.wording_version,
            topic_version: version.topic_version,
            wording: self.body(&version.wording).await?,
            conditions: self.optional_body(version.conditions.as_ref()).await?,
            uncertainty: self.optional_body(version.uncertainty.as_ref()).await?,
            recorded_by: handle(snapshot, version.recorded_by),
            recorded_at_micros,
            revision_reason: self.optional_body(version.revision_reason.as_ref()).await?,
            premises: super::premise::premises_wire(
                snapshot,
                self.content.as_ref(),
                &version.premises,
            )
            .await?,
        })
    }
    async fn statement(
        &self,
        principal: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        event: &agreement::DecisionStatementRecorded,
        recorded_at_micros: i64,
    ) -> Result<DecisionStatementWire, WorkbenchError> {
        let reason = if AccessService::<dyn AccessReadPort>::statement_reason_visible(
            principal,
            snapshot,
            event.member,
            event.audience == agreement::StatementAudience::RelatedMembers,
        ) {
            Some(self.body(&event.reason).await?)
        } else {
            None
        };
        Ok(DecisionStatementWire {
            position: match event.position {
                agreement::DecisionPosition::Agree => "Agree",
                agreement::DecisionPosition::Dissent => "Dissent",
                agreement::DecisionPosition::Hold => "Hold",
            }
            .into(),
            wording_version: event.wording_version,
            topic_version: event.topic_version,
            reason,
            recorded_at_micros,
        })
    }
    /// The S-08 reconsideration: the open one, else the last closed one of
    /// the current official record (closed without change about it, or
    /// closed by officializing it). Only that one's texts are read.
    async fn reconsideration_detail(
        &self,
        principal: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        official: &agreement::OfficialState,
        state: &agreement::reconsideration::ReconsiderationState,
    ) -> Result<Option<ReconsiderationWire>, WorkbenchError> {
        let Some(current) = official
            .records
            .last()
            .map(|record| record.official_version)
        else {
            return Ok(None);
        };
        let chosen = state
            .reconsiderations
            .iter()
            .rev()
            .find(|record| match &record.closure {
                None => true,
                Some(agreement::reconsideration::Closure::NoChangeNeeded { .. }) => {
                    record.opened.official_version == current
                }
                Some(agreement::reconsideration::Closure::Reofficialized {
                    official_version,
                    ..
                }) => *official_version == current,
            });
        let Some(chosen) = chosen else {
            return Ok(None);
        };
        let only = agreement::reconsideration::ReconsiderationState {
            agreed: state.agreed,
            reconsiderations: vec![chosen.clone()],
        };
        let views = super::reconsideration::reconsideration_views(
            principal,
            snapshot,
            self.content.as_ref(),
            &only,
        )
        .await?;
        Ok(views.first().map(super::official::reconsideration_wire))
    }
    pub async fn read(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<TopicAgreementWire, WorkbenchError> {
        self.read_reflected(principal, topic_id)
            .await
            .map(|(view, _)| view)
    }
    pub async fn read_reflected(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(TopicAgreementWire, crate::LedgerPosition), WorkbenchError> {
        self.read_internal::<false, false>(principal, topic_id)
            .await
            .map(|(read, position)| (read.view, position))
    }

    pub async fn read_reflected_with_premise_candidates(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(TopicAgreementWire, crate::LedgerPosition), WorkbenchError> {
        self.read_internal::<false, true>(principal, topic_id)
            .await
            .map(|(read, position)| (read.view, position))
    }

    pub(crate) async fn read_with_member_ids(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(AgreementRead, crate::LedgerPosition), WorkbenchError> {
        self.read_internal::<true, false>(principal, topic_id).await
    }

    async fn read_internal<const INCLUDE_MEMBER_IDS: bool, const INCLUDE_CANDIDATES: bool>(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(AgreementRead, crate::LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(principal, &snapshot.access).allowed
        {
            return Err(WorkbenchError::NotFound);
        }
        let fold = Fold::from_snapshot(&snapshot);
        let (official, reconsideration) = super::reconsideration::fold_reconsiderations(&snapshot)?;
        let mut state = agreement::DecisionState::default();
        let mut wording_times = BTreeMap::new();
        let mut statements = Vec::new();
        let mut latest_statements = BTreeMap::new();
        let mut latest_alignment = None;
        for recorded in &snapshot.events {
            agreement::evolve(&mut state, &recorded.event);
            match &recorded.event {
                DomainEvent::DecisionProposed(_) => {
                    wording_times.insert(1, recorded.header.recorded_at);
                }
                DomainEvent::DecisionRevised(event) => {
                    wording_times.insert(event.wording_version, recorded.header.recorded_at);
                }
                DomainEvent::DecisionStatementRecorded(event) => {
                    statements.push(event.clone());
                    latest_statements.insert(
                        (event.member, event.wording_version),
                        (event, recorded.header.recorded_at),
                    );
                }
                DomainEvent::AlignmentRecorded(event) if event.member == principal => {
                    latest_alignment = Some(event);
                }
                _ => {}
            }
        }
        let mut premise_graph = agreement::premise::PremiseGraph::default();
        for recorded in &snapshot.events {
            premise_graph.evolve(&recorded.event);
        }
        let premise_changes = super::premise::recorded_changes(&snapshot);
        let current_version = state
            .current
            .as_ref()
            .map(|current| current.wording_version);
        let tally = agreement::consensus(
            &snapshot.access.facts.related,
            current_version,
            snapshot.access.facts.version,
            &statements,
        );
        let since_topic_version = snapshot
            .access
            .facts
            .related
            .iter()
            .filter_map(|member| {
                let version = current_version?;
                let (statement, _) = latest_statements.get(&(*member, version))?;
                (statement.topic_version < snapshot.access.facts.version)
                    .then_some(statement.topic_version)
            })
            .min();
        let context_change = if let Some(since_topic_version) = since_topic_version {
            let causes = super::context_reason::causes_since(
                principal,
                &snapshot,
                &premise_changes,
                since_topic_version,
                None,
            );
            let mut reasons = super::context_reason::reasons(
                principal,
                &snapshot,
                self.content.as_ref(),
                &causes,
            )
            .await?;
            let mut unexplained_changes = false;
            let mut changes = Vec::new();
            let mut other_topic_changes = false;
            let mut topic_version = 0;
            for recorded in &snapshot.events {
                if recorded.header.stream_id != topic_id {
                    continue;
                }
                topic_version += 1;
                if topic_version <= since_topic_version
                    || topic_version > snapshot.access.facts.version
                {
                    continue;
                }
                if let DomainEvent::TopicContextAdvanced(event) = &recorded.event {
                    let (Some(material_id), Some(version)) =
                        (event.material_id, event.material_version)
                    else {
                        if event.cause.is_some() {
                            other_topic_changes = true;
                        }
                        continue;
                    };
                    if event.cause.as_ref().is_some_and(|cause| {
                        !super::context_reason::valid_cause(
                            principal,
                            &snapshot,
                            &premise_changes,
                            cause,
                            event.material_id,
                            event.material_version,
                        )
                    }) {
                        continue;
                    }
                    // A material whose deletion was requested is named to
                    // nobody, whatever the carrier (typed cause or none).
                    if super::sharing::deletion_requested(&snapshot, material_id) {
                        continue;
                    }
                    let Some(material) = fold.materials.get(&material_id) else {
                        continue;
                    };
                    if !AccessService::<dyn AccessReadPort>::material_visible(
                        principal,
                        &snapshot,
                        &material.registration,
                    ) {
                        continue;
                    }
                    let reason = super::workbench::source_change_reason(
                        &snapshot,
                        event.cause.as_ref(),
                        material_id,
                        version,
                    )
                    .ok_or(WorkbenchError::Unavailable)?;
                    changes.push(ContextChangeWire {
                        material_id,
                        material_title: self.body(&material.registration.title).await?,
                        previous_version: version.saturating_sub(1),
                        version,
                        topic_version,
                        reason: self.body(reason).await?,
                        cause: event.cause.as_ref().map(super::workbench::cause_wire),
                    });
                } else if let DomainEvent::TopicInvariantRevised(event) = &recorded.event {
                    let cause = crate::ChangeCause {
                        kind: crate::ChangeCauseKind::InvariantRevised,
                        target: crate::ChangeTarget::Invariant {
                            id: event.invariant_id,
                        },
                        event_id: recorded.header.event_id,
                    };
                    if super::ai_impact::authorized_invariant_revision(principal, &snapshot, &cause)
                        .is_some()
                    {
                        other_topic_changes = true;
                    }
                } else {
                    other_topic_changes = true;
                    unexplained_changes = true;
                }
            }
            if !reasons.is_empty() {
                let mut resolved = causes.iter().zip(reasons).peekable();
                let mut merged = Vec::with_capacity(causes.len() + changes.len());
                for legacy in changes.iter().filter(|change| change.cause.is_none()) {
                    while resolved
                        .peek()
                        .is_some_and(|(cause, _)| cause.topic_version < legacy.topic_version)
                    {
                        if let Some((_, reason)) = resolved.next() {
                            merged.push(reason);
                        }
                    }
                    merged.push(format!(
                        "{} v{} → v{} · Topic v{}. Reason: {}",
                        legacy.material_title,
                        legacy.previous_version,
                        legacy.version,
                        legacy.topic_version,
                        legacy.reason,
                    ));
                }
                merged.extend(resolved.map(|(_, reason)| reason));
                reasons = merged;
            }
            if unexplained_changes && !reasons.is_empty() {
                reasons.push(super::context_reason::GENERIC_REASON.into());
            }
            Some(DecisionContextChangeWire {
                since_topic_version,
                changes,
                other_topic_changes,
                reasons,
            })
        } else {
            None
        };
        let (outcome, block_reason) = match tally.outcome {
            agreement::ConsensusOutcome::Consensus => ("Consensus", None),
            agreement::ConsensusOutcome::NotConsensus(reason) => (
                "NotConsensus",
                Some(
                    match reason {
                        agreement::ConsensusBlockReason::NoDecision => "NoDecision",
                        agreement::ConsensusBlockReason::TooFewRelatedMembers => {
                            "TooFewRelatedMembers"
                        }
                        agreement::ConsensusBlockReason::AgreementMissing => "AgreementMissing",
                        agreement::ConsensusBlockReason::StatementsNotCurrent => {
                            "StatementsNotCurrent"
                        }
                    }
                    .into(),
                ),
            ),
        };
        let decision = match &state.current {
            None => None,
            Some(current) => {
                let current_wire = self
                    .wording(
                        current,
                        &snapshot,
                        *wording_times
                            .get(&current.wording_version)
                            .ok_or(WorkbenchError::Unavailable)?,
                    )
                    .await?;
                let mut earlier_versions = Vec::new();
                for earlier in state.earlier_versions.iter().rev() {
                    earlier_versions.push(
                        self.wording(
                            earlier,
                            &snapshot,
                            *wording_times
                                .get(&earlier.wording_version)
                                .ok_or(WorkbenchError::Unavailable)?,
                        )
                        .await?,
                    );
                }
                let changes: Vec<_> = premise_changes
                    .iter()
                    .filter(|change| {
                        change
                            .hit
                            .wording_versions
                            .contains(&current.wording_version)
                    })
                    .cloned()
                    .collect();
                let premise_review = if let Some(last) = changes.last() {
                    Some(PremiseReviewWire {
                        review_needed: snapshot.access.facts.related.iter().any(|member| {
                            latest_statements
                                .get(&(*member, current.wording_version))
                                .is_none_or(|(statement, _)| {
                                    statement.topic_version < last.topic_version
                                })
                        }),
                        changes: super::premise::changes_wire(
                            principal,
                            &snapshot,
                            self.content.as_ref(),
                            &changes,
                        )
                        .await?,
                    })
                } else {
                    None
                };
                Some(DecisionWordingWire {
                    wording_version: current_wire.wording_version,
                    topic_version: current_wire.topic_version,
                    wording: current_wire.wording,
                    conditions: current_wire.conditions,
                    uncertainty: current_wire.uncertainty,
                    recorded_by: current_wire.recorded_by,
                    recorded_at_micros: current_wire.recorded_at_micros,
                    revision_reason: current_wire.revision_reason,
                    earlier_versions,
                    premises: current_wire.premises,
                    premise_review,
                    premise_chain_truncated: premise_graph.chain(&current.premises).truncated,
                })
            }
        };
        let mut related_members = Vec::new();
        let mut member_ids = Vec::new();
        for member in &snapshot.access.facts.related {
            if INCLUDE_MEMBER_IDS {
                member_ids.push(*member);
            }
            let understanding = if *member != principal {
                DecisionUnderstandingWire::NotVisible
            } else {
                match latest_alignment {
                    Some(check) => DecisionUnderstandingWire::Own {
                        outcome: match check.outcome {
                            alignment::AlignmentOutcome::Aligned => "Aligned",
                            alignment::AlignmentOutcome::Held => "Held",
                        }
                        .into(),
                        topic_version: check.topic_version,
                    },
                    None => DecisionUnderstandingWire::NoneYet,
                }
            };
            let statement = match current_version
                .and_then(|version| latest_statements.get(&(*member, version)))
            {
                Some((event, at)) => Some(self.statement(principal, &snapshot, event, *at).await?),
                None => None,
            };
            related_members.push(RelatedDecisionMemberWire {
                handle: handle(&snapshot, *member),
                is_viewer: *member == principal,
                participation_reason: self
                    .body(
                        fold.related
                            .get(member)
                            .ok_or(WorkbenchError::Unavailable)?,
                    )
                    .await?,
                understanding,
                statement,
            });
        }
        let mut history = Vec::new();
        for recorded in snapshot.events.iter().rev() {
            if let DomainEvent::DecisionStatementRecorded(event) = &recorded.event {
                let statement = self
                    .statement(principal, &snapshot, event, recorded.header.recorded_at)
                    .await?;
                history.push(DecisionStatementHistoryWire {
                    handle: handle(&snapshot, event.member),
                    position: statement.position,
                    wording_version: statement.wording_version,
                    topic_version: statement.topic_version,
                    reason: statement.reason,
                    recorded_at_micros: statement.recorded_at_micros,
                });
            }
        }
        // Only the S-08 server read carries the reconsideration texts; every
        // other agreement read (attention included) reads no extra body.
        let reconsideration_detail = if INCLUDE_CANDIDATES {
            self.reconsideration_detail(principal, &snapshot, &official, &reconsideration)
                .await?
        } else {
            None
        };
        let view = TopicAgreementWire {
            schema_version: 1,
            topic_id,
            topic_version: snapshot.access.facts.version,
            read_at_micros: self.clock.now_micros(),
            viewer_related: snapshot.access.facts.related.contains(&principal),
            decision,
            related_members,
            consensus: ConsensusWire {
                outcome: outcome.into(),
                block_reason,
                related: tally.related,
                agree: tally.agree,
                dissent: tally.dissent,
                hold: tally.hold,
                not_stated: tally.not_stated,
            },
            history,
            context_change,
            official: official.records.last().map(|record| OfficialStatusWire {
                official_version: record.official_version,
                wording_version: record.wording_version,
                topic_version: record.topic_version,
                agreement: super::official::agreement_wire(
                    &super::reconsideration::official_agreement_state(
                        &snapshot.access.facts,
                        &reconsideration,
                    ),
                ),
            }),
            premise_candidates: if INCLUDE_CANDIDATES
                && snapshot.access.facts.related.contains(&principal)
            {
                super::premise::premises_wire(
                    &snapshot,
                    self.content.as_ref(),
                    &premise_graph.topic_claims(),
                )
                .await?
                .into_iter()
                .map(|premise| PremiseCandidateWire {
                    claim_id: premise.claim_id,
                    claim: premise.claim,
                    state: premise.state,
                })
                .collect()
            } else {
                Vec::new()
            },
            reconsideration: reconsideration_detail,
        };
        let decision = AccessService::new(self.access.clone())
            .topic_access(principal, topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !decision.allowed {
            return Err(WorkbenchError::NotFound);
        }
        if decision.topic_version != snapshot.access.facts.version {
            return Err(WorkbenchError::Conflict);
        }
        Ok((
            AgreementRead { view, member_ids },
            snapshot.access.authorization_position,
        ))
    }
}

pub async fn handle_agreement(
    commit: &dyn CommitPort,
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    request: AgreementCommandWire,
) -> Result<WorkbenchResultWire, WorkbenchError> {
    let command_type = match &request.action {
        AgreementActionWire::ProposeDecision { .. } => "ProposeDecision",
        AgreementActionWire::ReviseDecision { .. } => "ReviseDecision",
        AgreementActionWire::RecordDecisionStatement { .. } => "RecordDecisionStatement",
    };
    let topic_id = request.topic_id;
    super::observe::command(
        "agreement",
        command_type,
        topic_id,
        handle_agreement_inner(
            AgreementCommandPorts {
                commit,
                reads,
                access,
                ids,
                clock,
            },
            principal,
            request,
            command_type,
        ),
    )
    .await
}

struct AgreementCommandPorts<'a> {
    commit: &'a dyn CommitPort,
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    ids: &'a dyn IdPort,
    clock: &'a dyn ClockPort,
}

async fn handle_agreement_inner(
    ports: AgreementCommandPorts<'_>,
    principal: &Principal,
    request: AgreementCommandWire,
    command_type: &'static str,
) -> Result<(WorkbenchResultWire, bool), WorkbenchError> {
    let AgreementCommandPorts {
        commit,
        reads,
        access,
        ids,
        clock,
    } = ports;
    if principal.actor.kind != crate::ActorKind::Human
        && matches!(&request.action,
            AgreementActionWire::ProposeDecision { premises, .. }
            | AgreementActionWire::ReviseDecision { premises, .. } if !premises.is_empty())
    {
        return Err(WorkbenchError::Invalid(MessageCodeWire::PersonRequired));
    }
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    let digest: [u8; 32] =
        Sha256::digest(serde_json::to_vec(&request).map_err(|_| WorkbenchError::Unavailable)?)
            .into();
    let key = IdempotencyKey {
        principal_id,
        command_type: command_type.into(),
        scope_marker: request.topic_id.to_string(),
        key: request.command_id,
    };
    let _guard = commit.acquire_command_guard(&key).await?;
    let decision = AccessService::new(access)
        .topic_access(principal_id, request.topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !decision.allowed {
        return Err(WorkbenchError::NotFound);
    }
    if let Some(receipt) = commit.lookup_idempotent(&key, digest).await? {
        let mut result: WorkbenchResultWire = serde_json::from_slice(&receipt.result_bytes)
            .map_err(|_| WorkbenchError::Unavailable)?;
        result.cursor = receipt
            .cursor_tokens
            .into_iter()
            .next()
            .ok_or(WorkbenchError::Unavailable)?;
        return Ok((result, true));
    }
    let snapshot = reads
        .workbench_snapshot(request.topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot.access).allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    let mut state = agreement::DecisionState::default();
    for recorded in &snapshot.events {
        agreement::evolve(&mut state, &recorded.event);
    }
    let mut premise_graph = agreement::premise::PremiseGraph::default();
    for recorded in &snapshot.events {
        premise_graph.evolve(&recorded.event);
    }
    let topic_claims = premise_graph.topic_claims();
    let decision_id = agreement::decision_stream_id(request.topic_id);
    let mut expected = vec![ExpectedStreamVersion {
        stream_id: request.topic_id,
        version: snapshot.access.facts.version,
    }];
    let mut writes = Vec::new();
    let (stream_id, target_id, event) = match request.action {
        AgreementActionWire::ProposeDecision {
            topic_version,
            wording,
            conditions,
            uncertainty,
            premises,
        } => {
            if topic_version != snapshot.access.facts.version {
                return Err(WorkbenchError::Conflict);
            }
            required(&wording, RefusalFieldWire::DecisionWording)?;
            let event = agreement::decide_propose_decision(
                &snapshot.access.facts,
                &state,
                &topic_claims,
                agreement::ProposeDecision {
                    decision_id,
                    topic_id: request.topic_id,
                    topic_version,
                    wording: content(&mut writes, ids, wording),
                    conditions: optional_content(&mut writes, ids, conditions),
                    uncertainty: optional_content(&mut writes, ids, uncertainty),
                    proposed_by: principal_id,
                    premises,
                },
            )
            .map_err(agreement_error)?;
            expected.push(ExpectedStreamVersion {
                stream_id: decision_id,
                version: 0,
            });
            (
                decision_id,
                decision_id,
                DomainEvent::DecisionProposed(event),
            )
        }
        AgreementActionWire::ReviseDecision {
            topic_version,
            wording_version,
            wording,
            conditions,
            uncertainty,
            reason,
            premises,
        } => {
            if topic_version != snapshot.access.facts.version {
                return Err(WorkbenchError::Conflict);
            }
            required(&wording, RefusalFieldWire::DecisionWording)?;
            required(&reason, RefusalFieldWire::RevisionReason)?;
            let event = agreement::decide_revise_decision(
                &snapshot.access.facts,
                &state,
                &topic_claims,
                agreement::ReviseDecision {
                    decision_id,
                    topic_id: request.topic_id,
                    topic_version,
                    wording_version,
                    wording: content(&mut writes, ids, wording),
                    conditions: optional_content(&mut writes, ids, conditions),
                    uncertainty: optional_content(&mut writes, ids, uncertainty),
                    reason: content(&mut writes, ids, reason),
                    revised_by: principal_id,
                    premises,
                },
            )
            .map_err(agreement_error)?;
            expected.push(ExpectedStreamVersion {
                stream_id: decision_id,
                version: wording_version,
            });
            (
                decision_id,
                decision_id,
                DomainEvent::DecisionRevised(event),
            )
        }
        AgreementActionWire::RecordDecisionStatement {
            topic_version,
            wording_version,
            position,
            reason,
            audience,
        } => {
            if topic_version != snapshot.access.facts.version {
                return Err(WorkbenchError::Conflict);
            }
            required(&reason, RefusalFieldWire::AlignmentReason)?;
            let position = match position.as_str() {
                "Agree" => agreement::DecisionPosition::Agree,
                "Dissent" => agreement::DecisionPosition::Dissent,
                "Hold" => agreement::DecisionPosition::Hold,
                _ => {
                    return Err(WorkbenchError::Invalid(MessageCodeWire::Choose {
                        field: RefusalFieldWire::StatementPosition,
                    }))
                }
            };
            let audience = match audience.as_str() {
                "Holder" => agreement::StatementAudience::Holder,
                "RelatedMembers" => agreement::StatementAudience::RelatedMembers,
                _ => {
                    return Err(WorkbenchError::Invalid(MessageCodeWire::Choose {
                        field: RefusalFieldWire::ReasonVisibility,
                    }))
                }
            };
            let latest_alignment =
                snapshot
                    .events
                    .iter()
                    .rev()
                    .find_map(|recorded| match &recorded.event {
                        DomainEvent::AlignmentRecorded(event) if event.member == principal_id => {
                            Some(event)
                        }
                        _ => None,
                    });
            let statement_id = ids.next_uuid();
            let event = agreement::decide_record_decision_statement(
                &snapshot.access.facts,
                &state,
                &agreement::StatementState::default(),
                latest_alignment,
                agreement::RecordDecisionStatement {
                    statement_id,
                    decision_id,
                    topic_id: request.topic_id,
                    member: principal_id,
                    wording_version,
                    topic_version,
                    position,
                    reason: content(&mut writes, ids, reason),
                    audience,
                },
            )
            .map_err(agreement_error)?;
            expected.push(ExpectedStreamVersion {
                stream_id: decision_id,
                version: wording_version,
            });
            expected.push(ExpectedStreamVersion {
                stream_id: statement_id,
                version: 0,
            });
            (
                statement_id,
                statement_id,
                DomainEvent::DecisionStatementRecorded(event),
            )
        }
    };
    let result = WorkbenchResultWire {
        target_id,
        cursor: String::new(),
    };
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ids.next_event_id(),
            causation_id: key.key,
            correlation_id: key.key,
            actor: principal.actor.clone(),
            recorded_at: clock.now_micros(),
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    };
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: Some(TopicSnapshotGuard::for_topic(
                request.topic_id,
                snapshot.access.authorization_position,
            )),
            expected_versions: expected,
            events: vec![recorded],
            content_writes: writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: serde_json::to_vec(&result)
                    .map_err(|_| WorkbenchError::Unavailable)?,
            },
        })
        .await?;
    let mut result: WorkbenchResultWire =
        serde_json::from_slice(&receipt.result_bytes).map_err(|_| WorkbenchError::Unavailable)?;
    result.cursor = receipt
        .cursor_tokens
        .into_iter()
        .next()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok((result, false))
}
