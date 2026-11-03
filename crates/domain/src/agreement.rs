// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned decision wording and explicit statements, independent of personal stance.
use crate::access::TopicAccessFacts;
use crate::alignment::{AlignmentOutcome, AlignmentRecorded};
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub mod premise;
pub mod reconsideration;

/// Stable namespace for the one decision stream owned by each topic.
const DECISION_NAMESPACE: Uuid = Uuid::from_bytes([
    0x26, 0x96, 0x99, 0xd6, 0xc2, 0xc2, 0x51, 0x36, 0x8d, 0x41, 0x69, 0x64, 0x65, 0x61, 0x70, 0x6f,
]);

pub fn decision_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&DECISION_NAMESPACE, topic_id.as_bytes())
}

/// Stable namespace for the one official-record stream owned by each topic.
/// Kept apart from the decision stream, whose version is the wording version.
const OFFICIAL_NAMESPACE: Uuid = Uuid::from_bytes([
    0x7b, 0x3c, 0x0e, 0x51, 0xa4, 0x19, 0x5d, 0x02, 0x9c, 0x6f, 0x66, 0x66, 0x69, 0x63, 0x69, 0x61,
]);

pub fn official_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&OFFICIAL_NAMESPACE, topic_id.as_bytes())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecisionPosition {
    Agree,
    Dissent,
    Hold,
}
impl CanonicalEncode for DecisionPosition {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Agree => "Agree",
            Self::Dissent => "Dissent",
            Self::Hold => "Hold",
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatementAudience {
    Holder,
    RelatedMembers,
}
impl CanonicalEncode for StatementAudience {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Holder => "Holder",
            Self::RelatedMembers => "RelatedMembers",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposeDecision {
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub wording: ContentRef,
    pub conditions: Option<ContentRef>,
    pub uncertainty: Option<ContentRef>,
    pub proposed_by: Uuid,
    /// Claims of this topic the wording depends on, in any order; normalized
    /// to topic claim record order.
    pub premises: Vec<Uuid>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviseDecision {
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    /// The wording version observed by the caller, not the new version.
    pub wording_version: u64,
    pub wording: ContentRef,
    pub conditions: Option<ContentRef>,
    pub uncertainty: Option<ContentRef>,
    pub reason: ContentRef,
    pub revised_by: Uuid,
    /// The complete premise set of the new wording version; nothing is
    /// inherited from the observed version.
    pub premises: Vec<Uuid>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordDecisionStatement {
    pub statement_id: Uuid,
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub wording_version: u64,
    pub topic_version: u64,
    pub position: DecisionPosition,
    pub reason: ContentRef,
    pub audience: StatementAudience,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficializeDecision {
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version observed by the caller.
    pub topic_version: u64,
    /// The wording version observed by the caller.
    pub wording_version: u64,
    pub officialized_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionProposed {
    pub schema_version: u32,
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub wording: ContentRef,
    pub conditions: Option<ContentRef>,
    pub uncertainty: Option<ContentRef>,
    pub proposed_by: Uuid,
    /// `None` = no linked premises (including every event recorded before
    /// premises existed); `Some` = 1..=8 distinct topic claims in record order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premises: Option<Vec<Uuid>>,
}
impl CanonicalEncode for DecisionProposed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("conditions", &self.conditions);
        enc.field("decision_id", &self.decision_id);
        enc.field("premises", &self.premises);
        enc.field("proposed_by", &self.proposed_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("uncertainty", &self.uncertainty);
        enc.field("wording", &self.wording);
        enc.finish_map();
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRevised {
    pub schema_version: u32,
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub wording_version: u64,
    pub wording: ContentRef,
    pub conditions: Option<ContentRef>,
    pub uncertainty: Option<ContentRef>,
    pub reason: ContentRef,
    pub revised_by: Uuid,
    /// Same meaning as `DecisionProposed::premises`, for the new wording version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premises: Option<Vec<Uuid>>,
}
impl CanonicalEncode for DecisionRevised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("conditions", &self.conditions);
        enc.field("decision_id", &self.decision_id);
        enc.field("premises", &self.premises);
        enc.field("reason", &self.reason);
        enc.field("revised_by", &self.revised_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("uncertainty", &self.uncertainty);
        enc.field("wording", &self.wording);
        enc.field("wording_version", &self.wording_version);
        enc.finish_map();
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionStatementRecorded {
    pub schema_version: u32,
    pub statement_id: Uuid,
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub wording_version: u64,
    pub topic_version: u64,
    pub position: DecisionPosition,
    pub reason: ContentRef,
    pub audience: StatementAudience,
}
impl CanonicalEncode for DecisionStatementRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("audience", &self.audience);
        enc.field("decision_id", &self.decision_id);
        enc.field("member", &self.member);
        enc.field("position", &self.position);
        enc.field("reason", &self.reason);
        enc.field("schema_version", &self.schema_version);
        enc.field("statement_id", &self.statement_id);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("wording_version", &self.wording_version);
        enc.finish_map();
    }
}
/// One related member and the explicit Agree statement that counted for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialAgreement {
    pub member: Uuid,
    pub statement_id: Uuid,
}
impl CanonicalEncode for OfficialAgreement {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("member", &self.member);
        enc.field("statement_id", &self.statement_id);
        enc.finish_map();
    }
}
/// Official record of the agreed wording, on the topic's official stream.
/// The content references are the agreed ones, never copies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionOfficialized {
    pub schema_version: u32,
    pub official_version: u64,
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub wording_version: u64,
    pub topic_version: u64,
    pub wording: ContentRef,
    pub conditions: Option<ContentRef>,
    pub uncertainty: Option<ContentRef>,
    /// Every related member at officialization, in related-set order.
    pub agreements: Vec<OfficialAgreement>,
    pub officialized_by: Uuid,
}
impl CanonicalEncode for DecisionOfficialized {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("agreements", &self.agreements);
        enc.field("conditions", &self.conditions);
        enc.field("decision_id", &self.decision_id);
        enc.field("official_version", &self.official_version);
        enc.field("officialized_by", &self.officialized_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("uncertainty", &self.uncertainty);
        enc.field("wording", &self.wording);
        enc.field("wording_version", &self.wording_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionVersion {
    pub decision_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub wording_version: u64,
    pub wording: ContentRef,
    pub conditions: Option<ContentRef>,
    pub uncertainty: Option<ContentRef>,
    pub recorded_by: Uuid,
    pub revision_reason: Option<ContentRef>,
    /// Linked premises of this wording version in topic claim record order.
    pub premises: Vec<Uuid>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecisionState {
    pub current: Option<DecisionVersion>,
    pub earlier_versions: Vec<DecisionVersion>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatementState {
    pub statement: Option<DecisionStatementRecorded>,
}
/// Official records in ledger order; the last one is the current official version.
/// `version` is the official stream version (every event folded from that
/// stream), the expected version for any write to it; it is not the official
/// record count once other official-stream events exist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfficialState {
    pub records: Vec<DecisionOfficialized>,
    pub version: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgreementError {
    NotRelated,
    NoDecision,
    DecisionAlreadyExists,
    AlreadyRecorded,
    InvalidContentReference,
    InvalidDecisionId,
    Conflict,
    AlignRequired { topic_version: u64 },
    NotConsensus,
    AlreadyOfficial,
    InvalidPremise,
    TooManyPremises,
    DuplicatePremise,
}
impl core::fmt::Display for AgreementError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotRelated => {
                f.write_str("Only related members can propose wording or state on this decision.")
            }
            Self::NoDecision => {
                f.write_str("Propose decision wording before revising or recording a statement.")
            }
            Self::DecisionAlreadyExists => {
                f.write_str("Decision wording already exists; revise the current wording instead.")
            }
            Self::AlreadyRecorded => {
                f.write_str("This statement stream has already been recorded.")
            }
            Self::InvalidContentReference => {
                f.write_str("Decision content references require a positive version.")
            }
            Self::InvalidDecisionId => f.write_str("The decision does not belong to this topic."),
            Self::Conflict => f.write_str("Conflict: the topic or decision wording has changed."),
            Self::AlignRequired { topic_version } => write!(
                f,
                "Agreeing requires your aligned understanding check at Topic v{topic_version}."
            ),
            Self::NotConsensus => f.write_str(
                "Officializing requires explicit agreement from every related member on the current wording at the current topic version.",
            ),
            Self::AlreadyOfficial => {
                f.write_str("This wording is already official at the current topic version.")
            }
            Self::InvalidPremise => f.write_str("Choose premises from this topic's claims."),
            Self::TooManyPremises => {
                f.write_str("Link at most 8 premises to a decision wording.")
            }
            Self::DuplicatePremise => f.write_str("Link each premise only once."),
        }
    }
}
impl std::error::Error for AgreementError {}

fn require_related(
    topic: &TopicAccessFacts,
    topic_id: Uuid,
    decision_id: Uuid,
    member: Uuid,
    topic_version: u64,
) -> Result<(), AgreementError> {
    if topic.topic_id != topic_id || decision_stream_id(topic_id) != decision_id {
        return Err(AgreementError::InvalidDecisionId);
    }
    if !topic.members.contains(&member) || !topic.related.contains(&member) {
        return Err(AgreementError::NotRelated);
    }
    if topic.version != topic_version {
        return Err(AgreementError::Conflict);
    }
    Ok(())
}
fn require_content(
    wording: &ContentRef,
    conditions: Option<&ContentRef>,
    uncertainty: Option<&ContentRef>,
) -> Result<(), AgreementError> {
    if wording.version == 0
        || conditions.is_some_and(|r| r.version == 0)
        || uncertainty.is_some_and(|r| r.version == 0)
    {
        Err(AgreementError::InvalidContentReference)
    } else {
        Ok(())
    }
}
fn require_decision(
    state: &DecisionState,
    decision_id: Uuid,
    topic_id: Uuid,
    wording_version: u64,
) -> Result<(), AgreementError> {
    let current = state.current.as_ref().ok_or(AgreementError::NoDecision)?;
    if current.decision_id != decision_id || current.topic_id != topic_id {
        return Err(AgreementError::InvalidDecisionId);
    }
    if current.wording_version != wording_version {
        return Err(AgreementError::Conflict);
    }
    Ok(())
}

pub fn decide_propose_decision(
    topic: &TopicAccessFacts,
    state: &DecisionState,
    topic_claims: &[Uuid],
    command: ProposeDecision,
) -> Result<DecisionProposed, AgreementError> {
    require_related(
        topic,
        command.topic_id,
        command.decision_id,
        command.proposed_by,
        command.topic_version,
    )?;
    if state.current.is_some() {
        return Err(AgreementError::DecisionAlreadyExists);
    }
    require_content(
        &command.wording,
        command.conditions.as_ref(),
        command.uncertainty.as_ref(),
    )?;
    let premises = premise::normalize_premises(&command.premises, topic_claims)?;
    Ok(DecisionProposed {
        schema_version: 1,
        decision_id: command.decision_id,
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        wording: command.wording,
        conditions: command.conditions,
        uncertainty: command.uncertainty,
        proposed_by: command.proposed_by,
        premises,
    })
}

pub fn decide_revise_decision(
    topic: &TopicAccessFacts,
    state: &DecisionState,
    topic_claims: &[Uuid],
    command: ReviseDecision,
) -> Result<DecisionRevised, AgreementError> {
    require_related(
        topic,
        command.topic_id,
        command.decision_id,
        command.revised_by,
        command.topic_version,
    )?;
    require_decision(
        state,
        command.decision_id,
        command.topic_id,
        command.wording_version,
    )?;
    require_content(
        &command.wording,
        command.conditions.as_ref(),
        command.uncertainty.as_ref(),
    )?;
    if command.reason.version == 0 {
        return Err(AgreementError::InvalidContentReference);
    }
    let premises = premise::normalize_premises(&command.premises, topic_claims)?;
    let wording_version = command
        .wording_version
        .checked_add(1)
        .ok_or(AgreementError::Conflict)?;
    Ok(DecisionRevised {
        schema_version: 1,
        decision_id: command.decision_id,
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        wording_version,
        wording: command.wording,
        conditions: command.conditions,
        uncertainty: command.uncertainty,
        reason: command.reason,
        revised_by: command.revised_by,
        premises,
    })
}

pub fn decide_record_decision_statement(
    topic: &TopicAccessFacts,
    decision: &DecisionState,
    state: &StatementState,
    latest_alignment: Option<&AlignmentRecorded>,
    command: RecordDecisionStatement,
) -> Result<DecisionStatementRecorded, AgreementError> {
    require_related(
        topic,
        command.topic_id,
        command.decision_id,
        command.member,
        command.topic_version,
    )?;
    require_decision(
        decision,
        command.decision_id,
        command.topic_id,
        command.wording_version,
    )?;
    if state.statement.is_some() {
        return Err(AgreementError::AlreadyRecorded);
    }
    if command.reason.version == 0 {
        return Err(AgreementError::InvalidContentReference);
    }
    if command.position == DecisionPosition::Agree
        && !latest_alignment.is_some_and(|alignment| {
            alignment.topic_id == command.topic_id
                && alignment.member == command.member
                && alignment.topic_version == topic.version
                && alignment.outcome == AlignmentOutcome::Aligned
        })
    {
        return Err(AgreementError::AlignRequired {
            topic_version: topic.version,
        });
    }
    Ok(DecisionStatementRecorded {
        schema_version: 1,
        statement_id: command.statement_id,
        decision_id: command.decision_id,
        topic_id: command.topic_id,
        member: command.member,
        wording_version: command.wording_version,
        topic_version: command.topic_version,
        position: command.position,
        reason: command.reason,
        audience: command.audience,
    })
}

/// Records the current wording as official only at domain consensus. Ownership
/// grants nothing extra: any current related member may officialize.
pub fn decide_officialize_decision(
    topic: &TopicAccessFacts,
    decision: &DecisionState,
    official: &OfficialState,
    statements_in_ledger_order: &[DecisionStatementRecorded],
    command: OfficializeDecision,
) -> Result<DecisionOfficialized, AgreementError> {
    require_related(
        topic,
        command.topic_id,
        command.decision_id,
        command.officialized_by,
        command.topic_version,
    )?;
    require_decision(
        decision,
        command.decision_id,
        command.topic_id,
        command.wording_version,
    )?;
    let current = decision
        .current
        .as_ref()
        .ok_or(AgreementError::NoDecision)?;
    if official.records.last().is_some_and(|record| {
        record.wording_version == command.wording_version
            && record.topic_version == command.topic_version
    }) {
        return Err(AgreementError::AlreadyOfficial);
    }
    let tally = consensus(
        &topic.related,
        Some(command.wording_version),
        topic.version,
        statements_in_ledger_order,
    );
    if tally.outcome != ConsensusOutcome::Consensus {
        return Err(AgreementError::NotConsensus);
    }
    let latest = latest_statements_on_wording(
        &topic.related,
        Some(command.wording_version),
        statements_in_ledger_order,
    );
    let agreements = topic
        .related
        .iter()
        .map(|member| {
            latest
                .get(member)
                .map(|statement| OfficialAgreement {
                    member: *member,
                    statement_id: statement.statement_id,
                })
                .ok_or(AgreementError::NotConsensus)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let official_version = u64::try_from(official.records.len())
        .ok()
        .and_then(|count| count.checked_add(1))
        .ok_or(AgreementError::Conflict)?;
    Ok(DecisionOfficialized {
        schema_version: 1,
        official_version,
        decision_id: command.decision_id,
        topic_id: command.topic_id,
        wording_version: command.wording_version,
        topic_version: command.topic_version,
        wording: current.wording.clone(),
        conditions: current.conditions.clone(),
        uncertainty: current.uncertainty.clone(),
        agreements,
        officialized_by: command.officialized_by,
    })
}

pub fn evolve(state: &mut DecisionState, event: &crate::DomainEvent) {
    let next = match event {
        crate::DomainEvent::DecisionProposed(e) => DecisionVersion {
            decision_id: e.decision_id,
            topic_id: e.topic_id,
            topic_version: e.topic_version,
            wording_version: 1,
            wording: e.wording.clone(),
            conditions: e.conditions.clone(),
            uncertainty: e.uncertainty.clone(),
            recorded_by: e.proposed_by,
            revision_reason: None,
            premises: e.premises.clone().unwrap_or_default(),
        },
        crate::DomainEvent::DecisionRevised(e) => DecisionVersion {
            decision_id: e.decision_id,
            topic_id: e.topic_id,
            topic_version: e.topic_version,
            wording_version: e.wording_version,
            wording: e.wording.clone(),
            conditions: e.conditions.clone(),
            uncertainty: e.uncertainty.clone(),
            recorded_by: e.revised_by,
            revision_reason: Some(e.reason.clone()),
            premises: e.premises.clone().unwrap_or_default(),
        },
        _ => return,
    };
    if let Some(previous) = state.current.replace(next) {
        state.earlier_versions.push(previous);
    }
}
pub fn evolve_statement(state: &mut StatementState, event: &crate::DomainEvent) {
    if let crate::DomainEvent::DecisionStatementRecorded(statement) = event {
        state.statement = Some(statement.clone());
    }
}
/// Fold one official-stream event; callers pass only events from that stream.
/// Every official-stream event moves `version`; only official records are kept.
pub fn evolve_official(state: &mut OfficialState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::DecisionOfficialized(record) => {
            state.records.push(record.clone());
            state.version = state.version.saturating_add(1);
        }
        crate::DomainEvent::Reconsideration(_) => {
            state.version = state.version.saturating_add(1);
        }
        _ => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsensusBlockReason {
    NoDecision,
    TooFewRelatedMembers,
    StatementsNotCurrent,
    AgreementMissing,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsensusOutcome {
    Consensus,
    NotConsensus(ConsensusBlockReason),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsensusTally {
    pub related: usize,
    pub agree: usize,
    pub dissent: usize,
    pub hold: usize,
    pub not_stated: usize,
    pub outcome: ConsensusOutcome,
}

/// Each related member's latest statement on the given wording, in ledger order.
fn latest_statements_on_wording<'a>(
    related: &BTreeSet<Uuid>,
    current_wording_version: Option<u64>,
    statements_in_ledger_order: &'a [DecisionStatementRecorded],
) -> BTreeMap<Uuid, &'a DecisionStatementRecorded> {
    let mut latest = BTreeMap::new();
    for statement in statements_in_ledger_order {
        if related.contains(&statement.member)
            && Some(statement.wording_version) == current_wording_version
        {
            latest.insert(statement.member, statement);
        }
    }
    latest
}

/// Inputs are the topic's statements in ledger order, never timestamp order.
/// Only the latest explicit statement on the current wording counts per member.
pub fn consensus(
    related: &BTreeSet<Uuid>,
    current_wording_version: Option<u64>,
    current_topic_version: u64,
    statements_in_ledger_order: &[DecisionStatementRecorded],
) -> ConsensusTally {
    let latest =
        latest_statements_on_wording(related, current_wording_version, statements_in_ledger_order);
    let mut tally = ConsensusTally {
        related: related.len(),
        agree: 0,
        dissent: 0,
        hold: 0,
        not_stated: related.len()
            - latest
                .values()
                .filter(|s| s.topic_version == current_topic_version)
                .count(),
        outcome: ConsensusOutcome::NotConsensus(ConsensusBlockReason::AgreementMissing),
    };
    for statement in latest
        .values()
        .filter(|s| s.topic_version == current_topic_version)
    {
        match statement.position {
            DecisionPosition::Agree => tally.agree += 1,
            DecisionPosition::Dissent => tally.dissent += 1,
            DecisionPosition::Hold => tally.hold += 1,
        }
    }
    tally.outcome = if current_wording_version.is_none() {
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::NoDecision)
    } else if related.len() < 2 {
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::TooFewRelatedMembers)
    } else if latest
        .values()
        .any(|s| s.topic_version < current_topic_version)
    {
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::StatementsNotCurrent)
    } else if tally.agree == related.len() {
        ConsensusOutcome::Consensus
    } else {
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::AgreementMissing)
    };
    tally
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DomainEvent;

    fn facts() -> TopicAccessFacts {
        TopicAccessFacts {
            topic_id: Uuid::from_u128(1),
            members: [Uuid::from_u128(2), Uuid::from_u128(3)].into(),
            related: [Uuid::from_u128(2), Uuid::from_u128(3)].into(),
            version: 7,
        }
    }
    fn content() -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(4),
            version: 1,
        }
    }
    fn proposal() -> ProposeDecision {
        ProposeDecision {
            decision_id: decision_stream_id(facts().topic_id),
            topic_id: facts().topic_id,
            topic_version: facts().version,
            wording: content(),
            conditions: None,
            uncertainty: None,
            proposed_by: Uuid::from_u128(2),
            premises: Vec::new(),
        }
    }
    fn revision() -> ReviseDecision {
        let proposal = proposal();
        ReviseDecision {
            decision_id: proposal.decision_id,
            topic_id: proposal.topic_id,
            topic_version: proposal.topic_version,
            wording_version: 1,
            wording: content(),
            conditions: Some(content()),
            uncertainty: Some(content()),
            reason: content(),
            revised_by: proposal.proposed_by,
            premises: Vec::new(),
        }
    }
    fn statement(position: DecisionPosition) -> RecordDecisionStatement {
        RecordDecisionStatement {
            statement_id: Uuid::from_u128(5),
            decision_id: proposal().decision_id,
            topic_id: facts().topic_id,
            member: proposal().proposed_by,
            wording_version: 1,
            topic_version: facts().version,
            position,
            reason: content(),
            audience: StatementAudience::Holder,
        }
    }
    fn alignment() -> AlignmentRecorded {
        AlignmentRecorded {
            schema_version: 1,
            alignment_id: Uuid::from_u128(6),
            topic_id: facts().topic_id,
            member: proposal().proposed_by,
            topic_version: facts().version,
            answers: vec![],
            reason: content(),
            outcome: AlignmentOutcome::Aligned,
            personal: None,
        }
    }
    fn proposed() -> Result<DecisionState, AgreementError> {
        let mut state = DecisionState::default();
        let event = decide_propose_decision(&facts(), &state, &[], proposal())?;
        evolve(&mut state, &DomainEvent::DecisionProposed(event));
        Ok(state)
    }
    fn recorded(
        member: u128,
        wording_version: u64,
        position: DecisionPosition,
    ) -> DecisionStatementRecorded {
        DecisionStatementRecorded {
            schema_version: 1,
            statement_id: Uuid::from_u128(5),
            decision_id: proposal().decision_id,
            topic_id: facts().topic_id,
            member: Uuid::from_u128(member),
            wording_version,
            topic_version: facts().version,
            position,
            reason: content(),
            audience: StatementAudience::Holder,
        }
    }

    #[test]
    fn decision_stream_is_deterministic_and_topic_specific() {
        let first = decision_stream_id(Uuid::from_u128(1));
        assert_eq!(first, decision_stream_id(Uuid::from_u128(1)));
        assert_ne!(first, decision_stream_id(Uuid::from_u128(2)));
        assert_eq!(first.get_version_num(), 5);
    }

    #[test]
    fn wording_proposal_and_revision_fold_preserve_history() -> Result<(), AgreementError> {
        let mut state = proposed()?;
        assert_eq!(state.current.as_ref().map(|v| v.wording_version), Some(1));
        assert_eq!(
            decide_propose_decision(&facts(), &state, &[], proposal()),
            Err(AgreementError::DecisionAlreadyExists)
        );
        let event = decide_revise_decision(&facts(), &state, &[], revision())?;
        assert_eq!(event.wording_version, 2);
        assert_eq!(event.schema_version, 1);
        evolve(&mut state, &DomainEvent::DecisionRevised(event));
        assert_eq!(state.current.as_ref().map(|v| v.wording_version), Some(2));
        assert_eq!(state.earlier_versions.len(), 1);
        assert_eq!(state.earlier_versions[0].wording_version, 1);
        assert_eq!(state.earlier_versions[0].revision_reason, None);
        assert_eq!(
            state
                .current
                .as_ref()
                .and_then(|v| v.revision_reason.as_ref()),
            Some(&content())
        );
        Ok(())
    }

    #[test]
    fn revision_and_statement_require_a_decision() {
        let state = DecisionState::default();
        assert_eq!(
            decide_revise_decision(&facts(), &state, &[], revision()),
            Err(AgreementError::NoDecision)
        );
        assert_eq!(
            decide_record_decision_statement(
                &facts(),
                &state,
                &StatementState::default(),
                None,
                statement(DecisionPosition::Hold)
            ),
            Err(AgreementError::NoDecision)
        );
    }

    #[test]
    fn every_command_requires_current_related_membership() -> Result<(), AgreementError> {
        let state = proposed()?;
        for nonmember in [false, true] {
            let mut topic = facts();
            if nonmember {
                // Relatedness never grants membership.
                topic.members.remove(&proposal().proposed_by);
            } else {
                topic.related.remove(&proposal().proposed_by);
            }
            assert_eq!(
                decide_propose_decision(&topic, &DecisionState::default(), &[], proposal()),
                Err(AgreementError::NotRelated)
            );
            assert_eq!(
                decide_revise_decision(&topic, &state, &[], revision()),
                Err(AgreementError::NotRelated)
            );
            assert_eq!(
                decide_record_decision_statement(
                    &topic,
                    &state,
                    &StatementState::default(),
                    None,
                    statement(DecisionPosition::Hold)
                ),
                Err(AgreementError::NotRelated)
            );
        }
        Ok(())
    }

    #[test]
    fn observed_topic_and_wording_versions_are_mandatory() -> Result<(), AgreementError> {
        let state = proposed()?;
        let mut topic = facts();
        topic.version += 1;
        assert_eq!(
            decide_propose_decision(&topic, &DecisionState::default(), &[], proposal()),
            Err(AgreementError::Conflict)
        );
        assert_eq!(
            decide_revise_decision(&topic, &state, &[], revision()),
            Err(AgreementError::Conflict)
        );
        assert_eq!(
            decide_record_decision_statement(
                &topic,
                &state,
                &StatementState::default(),
                None,
                statement(DecisionPosition::Hold)
            ),
            Err(AgreementError::Conflict)
        );
        for version in [0, 2] {
            let mut command = revision();
            command.wording_version = version;
            assert_eq!(
                decide_revise_decision(&facts(), &state, &[], command),
                Err(AgreementError::Conflict)
            );
            let mut command = statement(DecisionPosition::Dissent);
            command.wording_version = version;
            assert_eq!(
                decide_record_decision_statement(
                    &facts(),
                    &state,
                    &StatementState::default(),
                    None,
                    command
                ),
                Err(AgreementError::Conflict)
            );
        }
        Ok(())
    }

    #[test]
    fn agree_requires_own_current_aligned_understanding() -> Result<(), AgreementError> {
        let state = proposed()?;
        let empty = StatementState::default();
        let required = Err(AgreementError::AlignRequired {
            topic_version: facts().version,
        });
        assert_eq!(
            decide_record_decision_statement(
                &facts(),
                &state,
                &empty,
                None,
                statement(DecisionPosition::Agree)
            ),
            required
        );
        let own = alignment();
        let mut held = own.clone();
        held.outcome = AlignmentOutcome::Held;
        let mut stale = own.clone();
        stale.topic_version -= 1;
        let mut other_member = own.clone();
        other_member.member = Uuid::from_u128(3);
        let mut other_topic = own.clone();
        other_topic.topic_id = Uuid::from_u128(99);
        for invalid in [held, stale, other_member, other_topic] {
            assert_eq!(
                decide_record_decision_statement(
                    &facts(),
                    &state,
                    &empty,
                    Some(&invalid),
                    statement(DecisionPosition::Agree)
                ),
                required
            );
        }
        for audience in [StatementAudience::Holder, StatementAudience::RelatedMembers] {
            let mut command = statement(DecisionPosition::Agree);
            command.audience = audience;
            let event =
                decide_record_decision_statement(&facts(), &state, &empty, Some(&own), command)?;
            assert_eq!(event.position, DecisionPosition::Agree);
            assert_eq!(event.audience, audience);
        }
        assert_eq!(own, alignment());
        Ok(())
    }

    #[test]
    fn dissent_hold_and_new_statement_streams_do_not_require_alignment(
    ) -> Result<(), AgreementError> {
        let decision = proposed()?;
        for position in [DecisionPosition::Dissent, DecisionPosition::Hold] {
            let event = decide_record_decision_statement(
                &facts(),
                &decision,
                &StatementState::default(),
                None,
                statement(position),
            )?;
            assert_eq!(event.position, position);
            let mut state = StatementState::default();
            evolve_statement(
                &mut state,
                &DomainEvent::DecisionStatementRecorded(event.clone()),
            );
            assert_eq!(state.statement, Some(event));
            assert_eq!(
                decide_record_decision_statement(
                    &facts(),
                    &decision,
                    &state,
                    None,
                    statement(position)
                ),
                Err(AgreementError::AlreadyRecorded)
            );
            let mut replacement = statement(position);
            replacement.statement_id = Uuid::from_u128(50);
            assert!(decide_record_decision_statement(
                &facts(),
                &decision,
                &StatementState::default(),
                None,
                replacement
            )
            .is_ok());
        }
        Ok(())
    }

    #[test]
    fn invalid_content_and_decision_targets_are_rejected() -> Result<(), AgreementError> {
        let state = proposed()?;
        for field in 0..3 {
            let mut command = proposal();
            let invalid = ContentRef {
                version: 0,
                ..content()
            };
            match field {
                0 => command.wording = invalid,
                1 => command.conditions = Some(invalid),
                _ => command.uncertainty = Some(invalid),
            }
            assert_eq!(
                decide_propose_decision(&facts(), &DecisionState::default(), &[], command),
                Err(AgreementError::InvalidContentReference)
            );
        }
        for field in 0..4 {
            let mut command = revision();
            let invalid = ContentRef {
                version: 0,
                ..content()
            };
            match field {
                0 => command.wording = invalid,
                1 => command.conditions = Some(invalid),
                2 => command.uncertainty = Some(invalid),
                _ => command.reason = invalid,
            }
            assert_eq!(
                decide_revise_decision(&facts(), &state, &[], command),
                Err(AgreementError::InvalidContentReference)
            );
        }
        let mut command = statement(DecisionPosition::Hold);
        command.reason.version = 0;
        assert_eq!(
            decide_record_decision_statement(
                &facts(),
                &state,
                &StatementState::default(),
                None,
                command
            ),
            Err(AgreementError::InvalidContentReference)
        );
        let mut command = proposal();
        command.decision_id = Uuid::from_u128(99);
        assert_eq!(
            decide_propose_decision(&facts(), &DecisionState::default(), &[], command),
            Err(AgreementError::InvalidDecisionId)
        );
        let mut command = revision();
        command.topic_id = Uuid::from_u128(99);
        assert_eq!(
            decide_revise_decision(&facts(), &state, &[], command),
            Err(AgreementError::InvalidDecisionId)
        );
        let mut command = statement(DecisionPosition::Hold);
        command.decision_id = Uuid::from_u128(99);
        assert_eq!(
            decide_record_decision_statement(
                &facts(),
                &state,
                &StatementState::default(),
                None,
                command
            ),
            Err(AgreementError::InvalidDecisionId)
        );
        Ok(())
    }

    #[test]
    fn consensus_needs_a_decision_two_members_and_every_explicit_agreement() {
        let related = facts().related;
        let none = consensus(&related, None, facts().version, &[]);
        assert_eq!(
            none.outcome,
            ConsensusOutcome::NotConsensus(ConsensusBlockReason::NoDecision)
        );
        assert_eq!(none.not_stated, 2);
        for members in [BTreeSet::new(), [Uuid::from_u128(2)].into()] {
            let tally = consensus(
                &members,
                Some(1),
                facts().version,
                &[recorded(2, 1, DecisionPosition::Agree)],
            );
            assert_eq!(
                tally.outcome,
                ConsensusOutcome::NotConsensus(ConsensusBlockReason::TooFewRelatedMembers)
            );
        }
        let only_owner = consensus(
            &related,
            Some(1),
            facts().version,
            &[recorded(2, 1, DecisionPosition::Agree)],
        );
        assert_eq!(only_owner.agree, 1);
        assert_eq!(only_owner.not_stated, 1);
        assert_eq!(
            only_owner.outcome,
            ConsensusOutcome::NotConsensus(ConsensusBlockReason::AgreementMissing)
        );
        let all = consensus(
            &related,
            Some(1),
            facts().version,
            &[
                recorded(2, 1, DecisionPosition::Agree),
                recorded(3, 1, DecisionPosition::Agree),
            ],
        );
        assert_eq!(all.agree, 2);
        assert_eq!(all.not_stated, 0);
        assert_eq!(all.outcome, ConsensusOutcome::Consensus);
    }

    #[test]
    fn consensus_uses_latest_current_wording_statements_and_current_related_members() {
        let related = [Uuid::from_u128(2), Uuid::from_u128(3), Uuid::from_u128(4)].into();
        let statements = [
            recorded(2, 1, DecisionPosition::Agree),
            recorded(3, 1, DecisionPosition::Dissent),
            recorded(3, 1, DecisionPosition::Hold),
            recorded(4, 2, DecisionPosition::Agree),
            recorded(99, 1, DecisionPosition::Agree),
        ];
        let tally = consensus(&related, Some(1), facts().version, &statements);
        assert_eq!(
            (
                tally.related,
                tally.agree,
                tally.dissent,
                tally.hold,
                tally.not_stated
            ),
            (3, 1, 0, 1, 1)
        );
        assert_eq!(
            tally.outcome,
            ConsensusOutcome::NotConsensus(ConsensusBlockReason::AgreementMissing)
        );
        let revised = consensus(&related, Some(2), facts().version, &statements[..3]);
        assert_eq!(
            (
                revised.agree,
                revised.dissent,
                revised.hold,
                revised.not_stated
            ),
            (0, 0, 0, 3)
        );
        let dissent = consensus(&related, Some(1), facts().version, &statements[..2]);
        assert_eq!(dissent.dissent, 1);
        let removed = consensus(
            &[Uuid::from_u128(2), Uuid::from_u128(4)].into(),
            Some(1),
            facts().version,
            &statements,
        );
        assert_eq!(
            (
                removed.related,
                removed.agree,
                removed.hold,
                removed.not_stated
            ),
            (2, 1, 0, 1)
        );
    }
}
