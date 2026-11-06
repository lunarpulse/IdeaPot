// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Officialization: a related member records the wording every related member
//! explicitly agreed to as the decision's official content, and current topic
//! members read the official record history. Officializing never changes a
//! claim's review state, an alignment or the topic context. The current
//! official version is defined once here (`current_official`) and shared with
//! the client relay's result review, whose latest relay and the client review
//! status of the current official version the official view shows from the
//! same snapshot.
use super::client_relay::{
    currency_wire, current_official_facts, fold_client_relay, latest_client_review, standing_wire,
};
use super::reconsideration::{
    fold_reconsiderations, official_agreement_state, reconsideration_views, OfficialAgreementState,
    ReconsiderationStatus, ReconsiderationView,
};
use super::topic_command::{member_snapshot, person, topic_command_key, TopicCommandPorts};
use super::workbench::{domain_error, WorkbenchError};
use super::{member_name, recheck_topic_access};
use crate::{
    AccessReadPort, AccessService, ClockPort, CommitBatch, ContentRef, ContentStorePort,
    DomainEvent, ExpectedStreamVersion, IdempotencyRecord, LedgerPosition, Principal,
    RecordedDomainEvent, TopicSnapshotGuard, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::agreement::{self, reconsideration::Closure, DecisionOfficialized};
use ideapot_domain::client_relay::result_relay_currency;
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::agreement::{
    NoChangeConfirmationWire, OfficialAgreementStateWire, OfficialClientRelayWire,
    OfficialContentWire, OfficialRecordWire, ReconsiderationCauseWire, ReconsiderationStatusWire,
    ReconsiderationWire,
};
use ideapot_wire::client_relay::LatestClientReviewWire;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const COMMAND_TYPE: &str = "OfficializeDecision";
const NOT_HUMAN: &str = "Only a person can officialize a decision.";
const NOT_RELATED: &str = "Only related members can officialize this decision.";
const NO_DECISION: &str = "There is no decision wording to officialize.";

/// One officialization command: the topic and decision wording versions the
/// member previewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficializeDecisionRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub topic_version: u64,
    pub wording_version: u64,
}

/// Receipt of an officialization; the cursor is filled from the commit receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficializationReceipt {
    pub official_version: u64,
    pub cursor: String,
}

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    official_version: u64,
}

fn request_digest(request: &OfficializeDecisionRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"decision-officialize-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.topic_version.to_be_bytes());
    hasher.update(request.wording_version.to_be_bytes());
    hasher.finalize().into()
}

fn officialization_error(error: agreement::AgreementError) -> WorkbenchError {
    match error {
        agreement::AgreementError::Conflict => WorkbenchError::Conflict,
        agreement::AgreementError::NotRelated => WorkbenchError::Invalid(NOT_RELATED.into()),
        agreement::AgreementError::NoDecision | agreement::AgreementError::InvalidDecisionId => {
            WorkbenchError::Invalid(NO_DECISION.into())
        }
        other => domain_error(other),
    }
}

fn receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<OfficializationReceipt, WorkbenchError> {
    let stored: StoredReceipt =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    Ok(OfficializationReceipt {
        official_version: stored.official_version,
        cursor: cursor_tokens
            .into_iter()
            .next()
            .ok_or(WorkbenchError::Unavailable)?,
    })
}

/// Records the current decision wording as the topic's next official version.
///
/// Order: person check before any read or guard, command guard, one snapshot,
/// membership (`not found` for non-members, like a missing topic) and related
/// checks, and only then an idempotent replay, so a retry by someone who lost
/// access or relatedness is refused. The batch declares the topic, decision,
/// official and agreeing-statement streams and a topic-wide snapshot guard at
/// the judged position, so any topic-attributed commit after the judgement
/// (a new statement stream included) makes it a `Conflict`.
pub async fn officialize_decision(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: OfficializeDecisionRequest,
) -> Result<OfficializationReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        "agreement",
        COMMAND_TYPE,
        topic_id,
        officialize_decision_inner(ports, principal, request),
    )
    .await
}

async fn officialize_decision_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: OfficializeDecisionRequest,
) -> Result<(OfficializationReceipt, bool), WorkbenchError> {
    let TopicCommandPorts {
        commit,
        reads,
        ids,
        clock,
    } = *ports;
    let principal_id = person(principal, NOT_HUMAN)?;
    let digest = request_digest(&request);
    let key = topic_command_key(
        principal_id,
        COMMAND_TYPE,
        request.topic_id,
        request.command_id,
    );
    let (_guard, snapshot) =
        member_snapshot(commit, reads, &key, request.topic_id, principal_id).await?;
    if !snapshot.access.facts.related.contains(&principal_id) {
        return Err(WorkbenchError::Invalid(NOT_RELATED.into()));
    }
    // Authorized above, so a replay is served only to a current related member.
    if let Some(stored) = commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let mut decision = agreement::DecisionState::default();
    let mut official = agreement::OfficialState::default();
    let mut statements = Vec::new();
    for recorded in &snapshot.events {
        agreement::evolve(&mut decision, &recorded.event);
        agreement::evolve_official(&mut official, &recorded.event);
        if let DomainEvent::DecisionStatementRecorded(statement) = &recorded.event {
            statements.push(statement.clone());
        }
    }
    let official_stream = agreement::official_stream_id(request.topic_id);
    let event = agreement::decide_officialize_decision(
        &snapshot.access.facts,
        &decision,
        &official,
        &statements,
        agreement::OfficializeDecision {
            decision_id: agreement::decision_stream_id(request.topic_id),
            topic_id: request.topic_id,
            topic_version: request.topic_version,
            wording_version: request.wording_version,
            officialized_by: principal_id,
        },
    )
    .map_err(officialization_error)?;
    let mut expected = vec![
        // Related set, membership and context version.
        ExpectedStreamVersion {
            stream_id: request.topic_id,
            version: snapshot.access.facts.version,
        },
        // Wording, conditions and uncertainty refs.
        ExpectedStreamVersion {
            stream_id: event.decision_id,
            version: event.wording_version,
        },
        // Official history, the stream written.
        ExpectedStreamVersion {
            stream_id: official_stream,
            version: official.version,
        },
    ];
    // Each included statement stream holds its one immutable statement.
    expected.extend(
        event
            .agreements
            .iter()
            .map(|agreement| ExpectedStreamVersion {
                stream_id: agreement.statement_id,
                version: 1,
            }),
    );
    let result_bytes = serde_json::to_vec(&StoredReceipt {
        official_version: event.official_version,
    })
    .map_err(|_| WorkbenchError::Unavailable)?;
    let event = DomainEvent::DecisionOfficialized(event);
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ids.next_event_id(),
            causation_id: key.key,
            correlation_id: key.key,
            actor: principal.actor.clone(),
            recorded_at: clock.now_micros(),
            stream_id: official_stream,
            payload: crate::canonicalize(&event),
        },
        event,
    };
    let committed = commit
        .commit(CommitBatch {
            topic_guard: Some(TopicSnapshotGuard::for_topic(
                request.topic_id,
                snapshot.access.authorization_position,
            )),
            expected_versions: expected,
            events: vec![recorded],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// A person named on an official record: the member id and agreeing
/// statement id stay in the application (lineage for later epics); viewers
/// only ever receive `handle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficialMemberRecord {
    pub member_id: Uuid,
    /// The agreeing statement; `None` for the person who officialized.
    pub statement_id: Option<Uuid>,
    /// The handle while the person is a current topic member, otherwise
    /// `a former member`.
    pub handle: String,
}

/// One official version with its bodies, as authorized for one viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficialRecord {
    pub official_version: u64,
    pub event_id: Uuid,
    pub decision_id: Uuid,
    pub wording_version: u64,
    pub topic_version: u64,
    pub wording_ref: ContentRef,
    pub wording: String,
    pub conditions_ref: Option<ContentRef>,
    pub conditions: Option<String>,
    pub uncertainty_ref: Option<ContentRef>,
    pub uncertainty: Option<String>,
    pub premises: Vec<Uuid>,
    pub premise_changes: Vec<super::premise::RecordedPremiseChange>,
    /// Ascending by handle.
    pub agreements: Vec<OfficialMemberRecord>,
    pub officialized_by: OfficialMemberRecord,
    pub officialized_at_micros: i64,
    /// The reconsideration this officialization closed, if any.
    pub closed_reconsideration: Option<u64>,
}

/// A topic's official content at one topic version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficialContent {
    pub topic_id: Uuid,
    pub topic_version: u64,
    /// The decision wording version currently discussed, if any.
    pub current_wording_version: Option<u64>,
    /// Newest first; `records[0]` is the current official version.
    pub records: Vec<OfficialRecord>,
    /// Where the current official record stands; `Current` without one.
    pub agreement: OfficialAgreementState,
    /// Every reconsideration of the topic's official versions, newest first.
    pub reconsiderations: Vec<ReconsiderationView>,
}

/// The topic's current official version and where it stands, judged on one
/// snapshot by the 5.1 definition: the newest official record (the official
/// read's `records[0]`) with its own header, and the 5.8 agreement state the
/// official read shows. The result relay command and the S-11 and S-02 reads
/// share it with the snapshot they already took, so no second snapshot is
/// read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CurrentOfficial {
    pub record: DecisionOfficialized,
    /// The record's header event id.
    pub event_id: Uuid,
    /// The record's header `recorded_at`.
    pub officialized_at_micros: i64,
    pub agreement: OfficialAgreementState,
    /// The official stream's event count (`OfficialState.version`), the
    /// version a command that read the official stream declares.
    pub official_stream_version: u64,
}

/// The current official version of the snapshot's topic; `None` while the
/// decision has no official record.
pub(crate) fn current_official(
    snapshot: &WorkbenchSnapshot,
) -> Result<Option<CurrentOfficial>, WorkbenchError> {
    let (official, reconsideration) = fold_reconsiderations(snapshot)?;
    let Some(record) = official.records.last() else {
        return Ok(None);
    };
    // Every `DecisionOfficialized` of the snapshot is an official record in
    // ledger order, so the newest one carries the newest record's header.
    let header = snapshot
        .events
        .iter()
        .rev()
        .find(|recorded| matches!(recorded.event, DomainEvent::DecisionOfficialized(_)))
        .map(|recorded| &recorded.header)
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(Some(CurrentOfficial {
        record: record.clone(),
        event_id: header.event_id,
        officialized_at_micros: header.recorded_at,
        agreement: official_agreement_state(&snapshot.access.facts, &reconsideration),
        official_stream_version: official.version,
    }))
}

/// The official record whose header event id is `event_id` on the snapshot
/// topic's official stream; `None` when no such record exists.
pub(crate) fn official_record(
    snapshot: &WorkbenchSnapshot,
    event_id: Uuid,
) -> Option<&DecisionOfficialized> {
    let stream_id = agreement::official_stream_id(snapshot.access.facts.topic_id);
    snapshot
        .events
        .iter()
        .find(|recorded| {
            recorded.header.event_id == event_id && recorded.header.stream_id == stream_id
        })
        .and_then(|recorded| match &recorded.event {
            DomainEvent::DecisionOfficialized(record) => Some(record),
            _ => None,
        })
}

/// The topic's latest result relay and the client review status of the
/// current official version as the S-02 official view shows them: the
/// relayed official version, the day, the standing it was relayed with and
/// its currency against the current official version; and the response
/// `client_review_for` the current official version names, with the
/// currency of its relay. Both `None` without any result relay, and the
/// review `None` without a recorded response, so the official read keeps its
/// earlier bytes. Folded from the read's own snapshot; no body is read.
fn client_relay_lines(
    snapshot: &WorkbenchSnapshot,
) -> Result<
    (
        Option<OfficialClientRelayWire>,
        Option<LatestClientReviewWire>,
    ),
    WorkbenchError,
> {
    let state = fold_client_relay(snapshot)?;
    let Some(latest) = state.latest_result_relay() else {
        return Ok((None, None));
    };
    // A result relay is only ever recorded against an official record, and
    // official records are never removed.
    let current = current_official(snapshot)?.ok_or(WorkbenchError::Unavailable)?;
    let current = current_official_facts(&current)?;
    let relayed = &latest.relayed;
    Ok((
        Some(OfficialClientRelayWire {
            result_relay: relayed.result_relay,
            official_version: relayed.official_version,
            relayed_on_micros: relayed.relayed_on_micros,
            agreement: standing_wire(relayed.standing),
            currency: currency_wire(result_relay_currency(relayed, &current)),
        }),
        latest_client_review(&state, &current)?,
    ))
}

/// The wire form of an official record's agreement state; `Current` is
/// absent so a current record keeps its earlier bytes.
pub(crate) fn agreement_wire(state: &OfficialAgreementState) -> Option<OfficialAgreementStateWire> {
    match *state {
        OfficialAgreementState::Current => None,
        OfficialAgreementState::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }),
        OfficialAgreementState::NotCurrent {
            agreed_topic_version,
        } => Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }),
    }
}

/// The wire form of one reconsideration: numbers, versions, times and
/// authorized texts only; member, event and confirmation ids stay here.
pub(crate) fn reconsideration_wire(view: &ReconsiderationView) -> ReconsiderationWire {
    let (status, closed_topic_version, closed_at_micros, reofficialized_as) = match view.status {
        ReconsiderationStatus::Open => (ReconsiderationStatusWire::Open, None, None, None),
        ReconsiderationStatus::NoChangeNeeded {
            topic_version,
            at_micros,
        } => (
            ReconsiderationStatusWire::NoChangeNeeded,
            Some(topic_version),
            Some(at_micros),
            None,
        ),
        ReconsiderationStatus::Reofficialized {
            official_version,
            topic_version,
            at_micros,
        } => (
            ReconsiderationStatusWire::Reofficialized,
            Some(topic_version),
            Some(at_micros),
            Some(official_version),
        ),
    };
    ReconsiderationWire {
        reconsideration: view.number,
        official_version: view.official_version,
        agreed_topic_version: view.agreed_topic_version,
        opened_topic_version: view.opened_topic_version,
        opened_at_micros: view.opened_at_micros,
        status,
        closed_topic_version,
        closed_at_micros,
        reofficialized_as,
        causes: view
            .causes
            .iter()
            .map(|cause| ReconsiderationCauseWire {
                topic_version: cause.topic_version,
                text: cause.text.clone(),
                opened: cause.opened,
            })
            .collect(),
        confirmations: view
            .confirmations
            .iter()
            .map(|confirmation| NoChangeConfirmationWire {
                member: confirmation.name.clone(),
                reason: confirmation.reason.clone(),
                topic_version: confirmation.topic_version,
                confirmed_at_micros: confirmation.confirmed_at_micros,
                counts: confirmation.counts,
            })
            .collect(),
        confirmed: view.tally.confirmed,
        required: view.tally.required,
        too_few: view.tally.too_few,
        viewer_may_confirm: view.viewer_may_confirm,
        viewer_confirmed: view.viewer_confirmed,
    }
}

async fn record_wire(
    record: OfficialRecord,
    snapshot: &crate::WorkbenchSnapshot,
    content: &dyn ContentStorePort,
) -> Result<OfficialRecordWire, WorkbenchError> {
    Ok(OfficialRecordWire {
        official_version: record.official_version,
        wording_version: record.wording_version,
        topic_version: record.topic_version,
        wording: record.wording,
        conditions: record.conditions,
        uncertainty: record.uncertainty,
        agreed_by: record
            .agreements
            .into_iter()
            .map(|member| member.handle)
            .collect(),
        officialized_by: record.officialized_by.handle,
        officialized_at_micros: record.officialized_at_micros,
        premises: super::premise::premises_wire(snapshot, content, &record.premises).await?,
        closed_reconsideration: record.closed_reconsideration,
    })
}

/// Official content reads for current topic members, related or not.
/// Statement reasons, alignments and AI sessions are never read here.
pub struct OfficialContentService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}

impl OfficialContentService {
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

    /// The official records of one topic for `viewer`, newest first, with the
    /// position the read reflects. Non-members, missing topics and topics the
    /// viewer was removed from during the read are all `NotFound`; a topic
    /// that advanced during the read is a `Conflict`.
    pub async fn official_content(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(OfficialContent, LedgerPosition), WorkbenchError> {
        let (content, snapshot) = self.official_content_snapshot(viewer, topic_id).await?;
        recheck_topic_access(
            &self.access,
            viewer,
            snapshot.access.facts.topic_id,
            snapshot.access.facts.version,
        )
        .await?;
        Ok((content, snapshot.access.authorization_position))
    }

    async fn official_content_snapshot(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(OfficialContent, crate::WorkbenchSnapshot), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let mut decision = agreement::DecisionState::default();
        let mut official = agreement::OfficialState::default();
        let mut headers = Vec::new();
        for recorded in &snapshot.events {
            agreement::evolve(&mut decision, &recorded.event);
            let before = official.records.len();
            agreement::evolve_official(&mut official, &recorded.event);
            if official.records.len() > before {
                headers.push((recorded.header.event_id, recorded.header.recorded_at));
            }
        }
        // Explained by the official wording at each source; only changes
        // after the newest record are its own, so that wording is this record's.
        let premise_changes = super::premise::official_changes(&snapshot);
        let (_, reconsideration) = fold_reconsiderations(&snapshot)?;
        let mut records = Vec::with_capacity(official.records.len());
        for (event, (event_id, recorded_at)) in official.records.iter().zip(headers).rev() {
            let mut agreements: Vec<OfficialMemberRecord> = event
                .agreements
                .iter()
                .map(|agreement| OfficialMemberRecord {
                    member_id: agreement.member,
                    statement_id: Some(agreement.statement_id),
                    handle: member_name(&snapshot, agreement.member),
                })
                .collect();
            agreements.sort_by(|left, right| left.handle.cmp(&right.handle));
            records.push(OfficialRecord {
                official_version: event.official_version,
                event_id,
                decision_id: event.decision_id,
                wording_version: event.wording_version,
                topic_version: event.topic_version,
                wording_ref: event.wording.clone(),
                wording: self.body(&event.wording).await?,
                conditions_ref: event.conditions.clone(),
                conditions: self.optional_body(event.conditions.as_ref()).await?,
                uncertainty_ref: event.uncertainty.clone(),
                uncertainty: self.optional_body(event.uncertainty.as_ref()).await?,
                premises: decision
                    .current
                    .iter()
                    .chain(decision.earlier_versions.iter())
                    .find(|wording| wording.wording_version == event.wording_version)
                    .map(|wording| wording.premises.clone())
                    .unwrap_or_default(),
                premise_changes: if records.is_empty() {
                    premise_changes
                        .iter()
                        .filter(|change| {
                            change.topic_version > event.topic_version
                                && change.hit.wording_versions.contains(&event.wording_version)
                        })
                        .cloned()
                        .collect()
                } else {
                    Vec::new()
                },
                agreements,
                officialized_by: OfficialMemberRecord {
                    member_id: event.officialized_by,
                    statement_id: None,
                    handle: member_name(&snapshot, event.officialized_by),
                },
                officialized_at_micros: recorded_at,
                closed_reconsideration: reconsideration
                    .reconsiderations
                    .iter()
                    .find(|record| {
                        matches!(
                            record.closure,
                            Some(Closure::Reofficialized { official_version, .. })
                                if official_version == event.official_version
                        )
                    })
                    .map(|record| record.opened.reconsideration),
            });
        }
        let content = OfficialContent {
            topic_id,
            topic_version: snapshot.access.facts.version,
            current_wording_version: decision
                .current
                .as_ref()
                .map(|current| current.wording_version),
            records,
            agreement: official_agreement_state(&snapshot.access.facts, &reconsideration),
            reconsiderations: reconsideration_views(
                viewer,
                &snapshot,
                self.content.as_ref(),
                &reconsideration,
            )
            .await?,
        };
        Ok((content, snapshot))
    }

    /// The S-02 official view: current and past official versions by handle,
    /// with no member, statement, decision, event or content ids, and the
    /// latest result relay to the client and the client review status of
    /// the current official version folded from the same snapshot.
    pub async fn read_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(OfficialContentWire, LedgerPosition), WorkbenchError> {
        let (content, snapshot) = self.official_content_snapshot(viewer, topic_id).await?;
        let mut records = Vec::with_capacity(content.records.len());
        for record in content.records {
            records.push(record_wire(record, &snapshot, self.content.as_ref()).await?);
        }
        let (latest_client_relay, latest_client_review) = client_relay_lines(&snapshot)?;
        recheck_topic_access(
            &self.access,
            viewer,
            snapshot.access.facts.topic_id,
            snapshot.access.facts.version,
        )
        .await?;
        let mut records = records.into_iter();
        let current = records.next();
        Ok((
            OfficialContentWire {
                schema_version: 1,
                topic_version: content.topic_version,
                read_at_micros: self.clock.now_micros(),
                current_wording_version: content.current_wording_version,
                current,
                past: records.collect(),
                agreement: agreement_wire(&content.agreement),
                reconsiderations: content
                    .reconsiderations
                    .iter()
                    .map(reconsideration_wire)
                    .collect(),
                latest_client_relay,
                latest_client_review,
            },
            snapshot.access.authorization_position,
        ))
    }
}
