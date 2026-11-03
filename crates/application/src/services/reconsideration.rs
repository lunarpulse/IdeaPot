// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Atomic reactions and joint confirmation of a recorded agreement's context.
use super::workbench::WorkbenchError;
use super::{context_reason, member_name, text_block, LineProblem};
use crate::{
    AccessReadPort, AccessService, ActorKind, ChangeCause, ClockPort, CommitBatch, CommitPort,
    ContentRef, ContentStorePort, ContentWrite, DomainEvent, ExpectedStreamVersion, IdPort,
    IdempotencyKey, IdempotencyRecord, Principal, RecordedDomainEvent, TopicAccessFacts, Uuid,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::agreement::{
    self,
    reconsideration::{
        self, Closure, ConfirmNoChange, NoChangeTally, OpenReconsideration, ReconsiderationError,
        ReconsiderationEvent, ReconsiderationOpened, ReconsiderationState,
    },
    OfficialState,
};
use ideapot_domain::execution::{self, RequestJudgments};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use serde::{Deserialize, Serialize};

/// Fold both facts in ledger order without taking another snapshot.
pub fn fold_reconsiderations(
    snapshot: &WorkbenchSnapshot,
) -> Result<(OfficialState, ReconsiderationState), WorkbenchError> {
    let mut official = OfficialState::default();
    let mut state = ReconsiderationState::default();
    for recorded in &snapshot.events {
        agreement::evolve_official(&mut official, &recorded.event);
        reconsideration::evolve(&mut state, recorded.header.event_id, &recorded.event)
            .map_err(reconsideration_error)?;
    }
    Ok((official, state))
}

pub(crate) struct ReconsiderationReactionInput<'a> {
    pub snapshot: &'a WorkbenchSnapshot,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub causes: Vec<ChangeCause>,
}

pub(crate) struct ReconsiderationReaction {
    pub expected: Vec<ExpectedStreamVersion>,
    pub opened: Option<ReconsiderationOpened>,
    pub events: Vec<(Uuid, DomainEvent)>,
}

/// All cause writers share this boundary; later reactions can append stream
/// expectations and events without changing any caller.
pub(crate) fn react(
    input: ReconsiderationReactionInput<'_>,
) -> Result<ReconsiderationReaction, WorkbenchError> {
    let (official, state) = fold_reconsiderations(input.snapshot)?;
    let stream_id = agreement::official_stream_id(input.topic_id);
    let opened = reconsideration::decide_open_reconsideration(
        &state,
        OpenReconsideration {
            topic_id: input.topic_id,
            topic_version: input.topic_version,
            causes: input.causes,
        },
    )
    .map_err(reconsideration_error)?;
    let mut events: Vec<_> = opened
        .iter()
        .map(|event| {
            (
                stream_id,
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                    event.clone(),
                )),
            )
        })
        .collect();
    let mut expected = vec![ExpectedStreamVersion {
        stream_id,
        version: official.version,
    }];
    if let Some(opened) = &opened {
        let executions = super::execution::fold_executions(input.snapshot)?;
        let execution_stream = execution::execution_stream_id(input.topic_id);
        // Even an empty execution stream is a dependency: a registration
        // between this snapshot and commit must cause a conflict.
        expected.push(ExpectedStreamVersion {
            stream_id: execution_stream,
            version: executions.version,
        });
        events.extend(
            execution::decide_request_judgments(
                &executions,
                &RequestJudgments {
                    topic_id: input.topic_id,
                    topic_version: opened.topic_version,
                    reconsideration: opened.reconsideration,
                    official_version: opened.official_version,
                },
            )
            .into_iter()
            .map(|event| (execution_stream, DomainEvent::Execution(event))),
        );
    }
    Ok(ReconsiderationReaction {
        expected,
        opened,
        events,
    })
}

#[derive(Clone, Copy)]
pub struct ReconsiderationPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmNoChangeRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub reconsideration: u64,
    pub topic_version: u64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoChangeReceipt {
    pub reconsideration: u64,
    pub closed: bool,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    reconsideration: u64,
    closed: bool,
}

fn reconsideration_error(error: ReconsiderationError) -> WorkbenchError {
    match error {
        ReconsiderationError::Conflict => WorkbenchError::Conflict,
        ReconsiderationError::InvalidContentReference | ReconsiderationError::OutOfOrder => {
            WorkbenchError::Unavailable
        }
        other => WorkbenchError::Invalid(other.to_string()),
    }
}

fn receipt(bytes: &[u8], cursor_tokens: Vec<String>) -> Result<NoChangeReceipt, WorkbenchError> {
    let stored: StoredReceipt =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    Ok(NoChangeReceipt {
        reconsideration: stored.reconsideration,
        closed: stored.closed,
        cursor: cursor_tokens
            .into_iter()
            .last()
            .ok_or(WorkbenchError::Unavailable)?,
    })
}

pub async fn confirm_no_change_needed(
    ports: &ReconsiderationPorts<'_>,
    principal: &Principal,
    request: ConfirmNoChangeRequest,
) -> Result<NoChangeReceipt, WorkbenchError> {
    super::observe::command(
        "agreement",
        "ConfirmNoChangeNeeded",
        request.topic_id,
        confirm_inner(ports, principal, request),
    )
    .await
}

async fn confirm_inner(
    ports: &ReconsiderationPorts<'_>,
    principal: &Principal,
    request: ConfirmNoChangeRequest,
) -> Result<(NoChangeReceipt, bool), WorkbenchError> {
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    if principal.actor.kind != ActorKind::Human {
        return Err(WorkbenchError::Invalid(
            "Only a person can confirm that no change is needed.".into(),
        ));
    }
    let reason = text_block(&request.reason, 1000).map_err(|problem| {
        WorkbenchError::Invalid(
            match problem {
                LineProblem::Empty => "Give a reason why no change is needed.",
                LineProblem::Control => "Remove control characters from the reason.",
                LineProblem::TooLong => "Keep the reason to 1000 characters or fewer.",
            }
            .into(),
        )
    })?;
    let mut hasher = Sha256::new();
    hasher.update(b"reconsideration-no-change-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.reconsideration.to_be_bytes());
    hasher.update(request.topic_version.to_be_bytes());
    hasher.update((reason.len() as u64).to_be_bytes());
    hasher.update(reason.as_bytes());
    let digest = hasher.finalize().into();
    let key = IdempotencyKey {
        principal_id,
        command_type: "ConfirmNoChangeNeeded".into(),
        scope_marker: request.topic_id.to_string(),
        key: request.command_id,
    };
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    let snapshot = ports
        .reads
        .workbench_snapshot(request.topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot.access).allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    if !snapshot.access.facts.related.contains(&principal_id) {
        return Err(reconsideration_error(ReconsiderationError::NotRelated));
    }
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let (official, state) = fold_reconsiderations(&snapshot)?;
    let confirmation_id = ports.ids.next_event_id();
    let reference = ContentRef {
        content_id: ports.ids.next_uuid(),
        version: 1,
    };
    let judged = reconsideration::decide_confirm_no_change(
        &snapshot.access.facts,
        &state,
        ConfirmNoChange {
            topic_id: request.topic_id,
            reconsideration: request.reconsideration,
            topic_version: request.topic_version,
            member: principal_id,
            confirmation_id,
            reason: reference.clone(),
        },
    )
    .map_err(reconsideration_error)?;
    let closed = judged
        .iter()
        .any(|event| matches!(event, ReconsiderationEvent::ReconsiderationClosed(_)));
    let stream_id = agreement::official_stream_id(request.topic_id);
    let recorded_at = ports.clock.now_micros();
    let events = judged
        .into_iter()
        .enumerate()
        .map(|(index, event)| {
            let event = DomainEvent::Reconsideration(event);
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: if index == 0 {
                        confirmation_id
                    } else {
                        ports.ids.next_event_id()
                    },
                    causation_id: request.command_id,
                    correlation_id: request.command_id,
                    actor: principal.actor.clone(),
                    recorded_at,
                    stream_id,
                    payload: crate::canonicalize(&event),
                },
                event,
            }
        })
        .collect();
    let committed = ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: request.topic_id,
                    version: snapshot.access.facts.version,
                },
                ExpectedStreamVersion {
                    stream_id,
                    version: official.version,
                },
            ],
            topic_guard: None,
            events,
            content_writes: vec![ContentWrite {
                reference,
                body: reason.to_owned(),
            }],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: serde_json::to_vec(&StoredReceipt {
                    reconsideration: request.reconsideration,
                    closed,
                })
                .map_err(|_| WorkbenchError::Unavailable)?,
            },
        })
        .await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfficialAgreementState {
    Current,
    UnderReconsideration {
        reconsideration: u64,
        since_topic_version: u64,
    },
    NotCurrent {
        agreed_topic_version: u64,
    },
}

pub fn official_agreement_state(
    facts: &TopicAccessFacts,
    state: &ReconsiderationState,
) -> OfficialAgreementState {
    if let Some(open) = state.open() {
        return OfficialAgreementState::UnderReconsideration {
            reconsideration: open.opened.reconsideration,
            since_topic_version: open.opened.topic_version,
        };
    }
    if let Some(agreed) = &state.agreed {
        if facts.version > agreed.agreed_topic_version {
            return OfficialAgreementState::NotCurrent {
                agreed_topic_version: agreed.agreed_topic_version,
            };
        }
    }
    OfficialAgreementState::Current
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconsiderationStatus {
    Open,
    NoChangeNeeded {
        topic_version: u64,
        at_micros: i64,
    },
    Reofficialized {
        official_version: u64,
        topic_version: u64,
        at_micros: i64,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconsiderationCauseView {
    pub event_id: Uuid,
    pub topic_version: u64,
    pub text: String,
    pub opened: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoChangeConfirmationView {
    pub member_id: Uuid,
    pub confirmation_id: Uuid,
    pub name: String,
    pub reason: String,
    pub topic_version: u64,
    pub confirmed_at_micros: i64,
    pub counts: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconsiderationView {
    pub number: u64,
    pub official_version: u64,
    pub official_event_id: Uuid,
    pub opened_event_id: Uuid,
    pub agreed_topic_version: u64,
    pub opened_topic_version: u64,
    pub opened_at_micros: i64,
    pub status: ReconsiderationStatus,
    pub causes: Vec<ReconsiderationCauseView>,
    pub confirmations: Vec<NoChangeConfirmationView>,
    pub tally: NoChangeTally,
    pub viewer_may_confirm: bool,
    pub viewer_confirmed: bool,
}

pub(crate) async fn reconsideration_views(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    state: &ReconsiderationState,
) -> Result<Vec<ReconsiderationView>, WorkbenchError> {
    let facts = &snapshot.access.facts;
    if state.reconsiderations.is_empty() {
        return Ok(Vec::new());
    }
    let recorded: std::collections::BTreeMap<_, _> = snapshot
        .events
        .iter()
        .map(|event| (event.header.event_id, event))
        .collect();
    let timestamp = |id| {
        recorded
            .get(&id)
            .map(|event| event.header.recorded_at)
            .ok_or(WorkbenchError::Unavailable)
    };
    let premise_changes = super::premise::recorded_changes(snapshot);
    let mut views = Vec::with_capacity(state.reconsiderations.len());
    for record in state.reconsiderations.iter().rev() {
        let (status, end_version) = match &record.closure {
            None => (ReconsiderationStatus::Open, facts.version),
            Some(Closure::NoChangeNeeded { event_id, closed }) => (
                ReconsiderationStatus::NoChangeNeeded {
                    topic_version: closed.topic_version,
                    at_micros: timestamp(*event_id)?,
                },
                closed.topic_version,
            ),
            Some(Closure::Reofficialized {
                official_version,
                event_id,
            }) => {
                let event = recorded.get(event_id).ok_or(WorkbenchError::Unavailable)?;
                let DomainEvent::DecisionOfficialized(official) = &event.event else {
                    return Err(WorkbenchError::Unavailable);
                };
                (
                    ReconsiderationStatus::Reofficialized {
                        official_version: *official_version,
                        topic_version: official.topic_version,
                        at_micros: event.header.recorded_at,
                    },
                    official.topic_version,
                )
            }
        };
        let causes: Vec<_> = context_reason::causes_since(
            viewer,
            snapshot,
            &premise_changes,
            record.opened.agreed_topic_version,
            None,
        )
        .into_iter()
        .filter(|cause| cause.topic_version <= end_version)
        .collect();
        let texts = context_reason::reasons(viewer, snapshot, content, &causes).await?;
        let causes = causes
            .iter()
            .zip(texts)
            .map(|(cause, text)| ReconsiderationCauseView {
                event_id: cause.event_id(),
                topic_version: cause.topic_version,
                text,
                opened: record
                    .opened
                    .causes
                    .iter()
                    .any(|opened| opened == cause.cause()),
            })
            .collect();
        let mut confirmations = Vec::new();
        for (event_id, confirmed) in &record.confirmations {
            let counts = match &record.closure {
                None => {
                    facts.related.contains(&confirmed.member)
                        && confirmed.topic_version == facts.version
                }
                Some(Closure::NoChangeNeeded { closed, .. }) => closed
                    .confirmations
                    .iter()
                    .any(|item| item.confirmation_id == *event_id),
                Some(Closure::Reofficialized { .. }) => false,
            };
            if record.closure.is_some() && !counts {
                continue;
            }
            confirmations.push(NoChangeConfirmationView {
                member_id: confirmed.member,
                confirmation_id: *event_id,
                name: member_name(snapshot, confirmed.member),
                reason: content
                    .get(&confirmed.reason)
                    .await?
                    .ok_or(WorkbenchError::Unavailable)?,
                topic_version: confirmed.topic_version,
                confirmed_at_micros: timestamp(*event_id)?,
                counts,
            });
        }
        let viewer_confirmed = record.confirmation_at(viewer, facts.version).is_some();
        views.push(ReconsiderationView {
            number: record.opened.reconsideration,
            official_version: record.opened.official_version,
            official_event_id: record.opened.official_event_id,
            opened_event_id: record.opened_event_id,
            agreed_topic_version: record.opened.agreed_topic_version,
            opened_topic_version: record.opened.topic_version,
            opened_at_micros: timestamp(record.opened_event_id)?,
            status,
            causes,
            confirmations,
            tally: reconsideration::no_change_tally(facts, record),
            viewer_may_confirm: record.closure.is_none()
                && facts.members.contains(&viewer)
                && facts.related.contains(&viewer)
                && !viewer_confirmed,
            viewer_confirmed,
        });
    }
    Ok(views)
}
