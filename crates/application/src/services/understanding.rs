// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Version-pinned private understanding checks, authorized invalidation causes, and personal stances.
use super::workbench::{content, domain_error, handle, required, WorkbenchError};
use crate::{
    ports::TopicSnapshotGuard, AccessReadPort, AccessService, ClockPort, CommitBatch, CommitPort,
    ContentRef, ContentStorePort, DomainEvent, ExpectedStreamVersion, IdPort, IdempotencyKey,
    IdempotencyRecord, Principal, RecordedDomainEvent, Uuid, WorkbenchReadPort,
};
use ideapot_domain::{alignment, stance, topic};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::{understanding::*, workbench::WorkbenchResultWire};
use std::{collections::BTreeMap, sync::Arc};

pub struct TopicUnderstandingService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}
impl TopicUnderstandingService {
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
    pub async fn read(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<TopicUnderstandingWire, WorkbenchError> {
        self.read_reflected(principal, topic_id)
            .await
            .map(|(view, _)| view)
    }
    pub async fn read_reflected(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(TopicUnderstandingWire, crate::LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(principal, &snapshot.access).allowed
        {
            return Err(WorkbenchError::NotFound);
        }
        let mut view = TopicUnderstandingWire {
            schema_version: 1,
            topic_id,
            topic_version: snapshot.access.facts.version,
            read_at_micros: self.clock.now_micros(),
            key_questions: Vec::new(),
            my_checks: Vec::new(),
            my_stances: Vec::new(),
            shared_stances: Vec::new(),
        };
        let mut questions = BTreeMap::new();
        let mut materials = BTreeMap::new();
        let mut invalidations = BTreeMap::new();
        for recorded in &snapshot.events {
            match &recorded.event {
                DomainEvent::TopicKeyQuestionPosed(event) if event.topic_id == topic_id => {
                    let question = self.body(&event.question).await?;
                    questions.insert(event.question_id, question.clone());
                    view.key_questions.push(KeyQuestionWire {
                        question_id: event.question_id,
                        question,
                        posed_by: handle(&snapshot, event.posed_by),
                        posed_at_micros: recorded.header.recorded_at,
                    });
                }
                DomainEvent::MaterialRegistered(event) if event.topic_id == topic_id => {
                    materials.insert(event.material_id, event);
                }
                DomainEvent::AlignmentInvalidated(event)
                    if event.topic_id == topic_id
                        && AccessService::<dyn AccessReadPort>::personal_record_visible(
                            principal,
                            &snapshot,
                            event.member,
                            false,
                        ) =>
                {
                    invalidations.insert(event.alignment_id, event);
                }
                _ => {}
            }
        }
        for recorded in snapshot.events.iter().rev() {
            match &recorded.event {
                DomainEvent::AlignmentRecorded(event)
                    if event.topic_id == topic_id
                        && AccessService::<dyn AccessReadPort>::personal_record_visible(
                            principal,
                            &snapshot,
                            event.member,
                            false,
                        ) =>
                {
                    let mut answers = Vec::with_capacity(event.answers.len());
                    for answer in &event.answers {
                        answers.push(KeyQuestionAnswerWire {
                            question_id: answer.question_id,
                            question: questions
                                .get(&answer.question_id)
                                .cloned()
                                .ok_or(WorkbenchError::Unavailable)?,
                            answer: match &answer.answer {
                                Some(reference) => Some(self.body(reference).await?),
                                None => None,
                            },
                            meaning_unclear: answer.meaning_unclear,
                        });
                    }
                    let invalidation = if let Some(invalidated) =
                        invalidations.get(&event.alignment_id)
                    {
                        if invalidated.cause.as_ref().is_some_and(|cause| {
                            !super::context_reason::valid_cause(
                                principal,
                                &snapshot,
                                cause,
                                invalidated.material_id,
                                invalidated.material_version,
                            )
                        }) {
                            None
                        } else if let (Some(material_id), Some(version)) =
                            (invalidated.material_id, invalidated.material_version)
                        {
                            if let Some(material) = materials.get(&material_id).filter(|material| {
                                AccessService::<dyn AccessReadPort>::material_visible(
                                    principal, &snapshot, material,
                                )
                            }) {
                                let reason = super::workbench::source_change_reason(
                                    &snapshot,
                                    invalidated.cause.as_ref(),
                                    material_id,
                                    version,
                                )
                                .ok_or(WorkbenchError::Unavailable)?;
                                Some(AlignmentInvalidationWire {
                                    topic_version: invalidated.topic_version,
                                    material_id,
                                    material_title: self.body(&material.title).await?,
                                    previous_version: version.saturating_sub(1),
                                    version,
                                    reason: self.body(reason).await?,
                                    cause: invalidated
                                        .cause
                                        .as_ref()
                                        .map(super::workbench::cause_wire),
                                })
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let causes = super::context_reason::causes_since(
                        principal,
                        &snapshot,
                        event.topic_version,
                        Some(event.alignment_id),
                    );
                    let invalidation_reasons = super::context_reason::reasons(
                        principal,
                        &snapshot,
                        self.content.as_ref(),
                        &causes,
                    )
                    .await?;
                    let context_changed = !invalidation_reasons.is_empty();
                    view.my_checks.push(AlignmentCheckWire {
                        alignment_id: event.alignment_id,
                        topic_version: event.topic_version,
                        answers,
                        reason: self.body(&event.reason).await?,
                        outcome: match event.outcome {
                            alignment::AlignmentOutcome::Aligned => "Aligned",
                            alignment::AlignmentOutcome::Held => "Held",
                        }
                        .into(),
                        recorded_at_micros: recorded.header.recorded_at,
                        invalidation,
                        context_changed,
                        invalidation_reasons,
                    });
                }
                DomainEvent::StanceRecorded(event)
                    if event.topic_id == topic_id
                        && AccessService::<dyn AccessReadPort>::personal_record_visible(
                            principal,
                            &snapshot,
                            event.member,
                            event.audience == stance::StanceAudience::TopicMembers,
                        ) =>
                {
                    let stance = StanceWire {
                        stance_id: event.stance_id,
                        member: handle(&snapshot, event.member),
                        topic_version: event.topic_version,
                        position: match event.position {
                            stance::StancePosition::Support => "Support",
                            stance::StancePosition::Oppose => "Oppose",
                            stance::StancePosition::Undecided => "Undecided",
                        }
                        .into(),
                        reason: self.body(&event.reason).await?,
                        audience: match event.audience {
                            stance::StanceAudience::TopicMembers => "TopicMembers",
                            stance::StanceAudience::Holder => "Holder",
                        }
                        .into(),
                        recorded_at_micros: recorded.header.recorded_at,
                    };
                    if event.member == principal {
                        view.my_stances.push(stance);
                    } else {
                        view.shared_stances.push(stance);
                    }
                }
                _ => {}
            }
        }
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
        Ok((view, snapshot.access.authorization_position))
    }
}

pub async fn handle_understanding(
    commit: &dyn CommitPort,
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    request: UnderstandingCommandWire,
) -> Result<WorkbenchResultWire, WorkbenchError> {
    let command_type = match &request.action {
        UnderstandingActionWire::PoseKeyQuestion { .. } => "PoseKeyQuestion",
        UnderstandingActionWire::RecordAlignment { .. } => "RecordAlignment",
        UnderstandingActionWire::RecordStance { .. } => "RecordStance",
    };
    let topic_id = request.topic_id;
    super::observe::command(
        "understanding",
        command_type,
        topic_id,
        handle_understanding_inner(
            commit,
            reads,
            access,
            ids,
            clock,
            principal,
            request,
            command_type,
        ),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn handle_understanding_inner(
    commit: &dyn CommitPort,
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    request: UnderstandingCommandWire,
    command_type: &'static str,
) -> Result<(WorkbenchResultWire, bool), WorkbenchError> {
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
    let mut state = topic::TopicWorkbenchState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == request.topic_id)
    {
        topic::evolve_workbench(&mut state, &recorded.event);
    }
    let mut expected = vec![ExpectedStreamVersion {
        stream_id: request.topic_id,
        version: snapshot.access.facts.version,
    }];
    let mut writes = Vec::new();
    let (stream_id, target_id, event) = match request.action {
        UnderstandingActionWire::PoseKeyQuestion { question } => {
            required(&question, "Key question is required")?;
            let question_id = ids.next_uuid();
            let event = topic::decide_pose_key_question(
                &state,
                topic::PoseKeyQuestion {
                    topic_id: request.topic_id,
                    question_id,
                    question: content(&mut writes, ids, question),
                    posed_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            (
                request.topic_id,
                question_id,
                DomainEvent::TopicKeyQuestionPosed(event),
            )
        }
        UnderstandingActionWire::RecordAlignment {
            topic_version,
            answers,
            reason,
        } => {
            if topic_version != snapshot.access.facts.version {
                return Err(WorkbenchError::Conflict);
            }
            required(&reason, "Reason is required")?;
            let answers = answers
                .into_iter()
                .map(|answer| alignment::KeyQuestionAnswer {
                    question_id: answer.question_id,
                    answer: if answer.answer.trim().is_empty() {
                        None
                    } else {
                        Some(content(&mut writes, ids, answer.answer))
                    },
                    meaning_unclear: answer.meaning_unclear,
                })
                .collect();
            let alignment_id = ids.next_uuid();
            let event = alignment::decide_record_alignment(
                &state.key_questions,
                &alignment::AlignmentState::default(),
                alignment::RecordAlignment {
                    alignment_id,
                    topic_id: request.topic_id,
                    member: principal_id,
                    topic_version,
                    answers,
                    reason: content(&mut writes, ids, reason),
                },
            )
            .map_err(|error| match error {
                alignment::AlignmentError::UnknownQuestion
                | alignment::AlignmentError::DuplicateAnswer => {
                    WorkbenchError::Invalid("Invalid key question answers".into())
                }
                other => domain_error(other),
            })?;
            expected.push(ExpectedStreamVersion {
                stream_id: alignment_id,
                version: 0,
            });
            (
                alignment_id,
                alignment_id,
                DomainEvent::AlignmentRecorded(event),
            )
        }
        UnderstandingActionWire::RecordStance {
            topic_version,
            position,
            reason,
            audience,
        } => {
            if topic_version != snapshot.access.facts.version {
                return Err(WorkbenchError::Conflict);
            }
            required(&reason, "Reason is required")?;
            let position = match position.as_str() {
                "Support" => stance::StancePosition::Support,
                "Oppose" => stance::StancePosition::Oppose,
                "Undecided" => stance::StancePosition::Undecided,
                _ => return Err(WorkbenchError::Invalid("Choose a position".into())),
            };
            let audience = match audience.as_str() {
                "TopicMembers" => stance::StanceAudience::TopicMembers,
                "Holder" => stance::StanceAudience::Holder,
                _ => {
                    return Err(WorkbenchError::Invalid(
                        "Choose who can see your stance".into(),
                    ))
                }
            };
            let stance_id = ids.next_uuid();
            let event = stance::decide_record_stance(
                &stance::StanceState::default(),
                stance::RecordStance {
                    stance_id,
                    topic_id: request.topic_id,
                    member: principal_id,
                    topic_version,
                    position,
                    reason: content(&mut writes, ids, reason),
                    audience,
                },
            )
            .map_err(domain_error)?;
            expected.push(ExpectedStreamVersion {
                stream_id: stance_id,
                version: 0,
            });
            (stance_id, stance_id, DomainEvent::StanceRecorded(event))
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
