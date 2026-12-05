// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Pure claim decisions and replay. Evidence authorization belongs to AccessService.
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EpistemicState {
    VerifiedFact,
    ConditionalAssumption,
    IfPremise,
    Uncertainty,
}

impl CanonicalEncode for EpistemicState {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::VerifiedFact => "VerifiedFact",
            Self::ConditionalAssumption => "ConditionalAssumption",
            Self::IfPremise => "IfPremise",
            Self::Uncertainty => "Uncertainty",
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContributionForm {
    Claim,
    Opinion,
    Insight,
}

impl CanonicalEncode for ContributionForm {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Claim => "Claim",
            Self::Opinion => "Opinion",
            Self::Insight => "Insight",
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelationKind {
    DependsOn,
    Disputes,
}

impl CanonicalEncode for RelationKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::DependsOn => "DependsOn",
            Self::Disputes => "Disputes",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialCitation {
    pub material_id: Uuid,
    pub version: u64,
}

impl CanonicalEncode for MaterialCitation {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("material_id", &self.material_id);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// One client statement a team-interpretation claim cites: the statement's
/// entity id on its topic's client relay and the wording version the claim
/// interprets. A citation is never evidence: it does not count towards a
/// verified fact's readable evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientStatementCitation {
    pub statement_id: Uuid,
    pub version: u64,
}

impl CanonicalEncode for ClientStatementCitation {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("statement_id", &self.statement_id);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRecorded {
    pub schema_version: u32,
    pub claim_id: Uuid,
    pub topic_id: Uuid,
    pub body: ContentRef,
    pub form: ContributionForm,
    pub state: EpistemicState,
    pub evidence: Vec<MaterialCitation>,
    pub condition: Option<ContentRef>,
    pub scope: Option<ContentRef>,
    pub review_result: Option<ContentRef>,
    pub contributor: Uuid,
    /// `None` = not an interpretation (absent from the canonical bytes);
    /// `Some` = the cited client statements in statement-number order, never
    /// empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interprets: Option<Vec<ClientStatementCitation>>,
    /// The private AI proposal an adopted claim came from. `None` = not an
    /// AI-draft adoption (absent from the canonical bytes and serde).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal_origin: Option<ContentRef>,
}

impl CanonicalEncode for ClaimRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("body", &self.body);
        enc.field("claim_id", &self.claim_id);
        enc.field("condition", &self.condition);
        enc.field("contributor", &self.contributor);
        enc.field("evidence", &self.evidence);
        enc.field("form", &self.form);
        enc.field("interprets", &self.interprets);
        enc.field("proposal_origin", &self.proposal_origin);
        enc.field("review_result", &self.review_result);
        enc.field("schema_version", &self.schema_version);
        enc.field("scope", &self.scope);
        enc.field("state", &self.state);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClaim {
    pub claim_id: Uuid,
    pub topic_id: Uuid,
    pub body: ContentRef,
    pub form: ContributionForm,
    pub state: EpistemicState,
    pub evidence: Vec<MaterialCitation>,
    pub condition: Option<ContentRef>,
    pub scope: Option<ContentRef>,
    pub review_result: Option<ContentRef>,
    pub contributor: Uuid,
    /// The cited client statements; empty when the claim interprets none.
    pub interprets: Vec<ClientStatementCitation>,
    /// Server-internal lineage of an adopted AI claim draft; set only by the
    /// trusted application command, never by a client.
    pub proposal_origin: Option<ContentRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimReviewed {
    pub schema_version: u32,
    pub claim_id: Uuid,
    pub topic_id: Uuid,
    pub state: EpistemicState,
    pub evidence: Vec<MaterialCitation>,
    pub condition: Option<ContentRef>,
    pub result: ContentRef,
    pub reviewer: Uuid,
    /// `None` = the citations stay as they are (absent from the canonical
    /// bytes); `Some` = they are replaced, `Some(empty)` clearing them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interprets: Option<Vec<ClientStatementCitation>>,
}

impl CanonicalEncode for ClaimReviewed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("claim_id", &self.claim_id);
        enc.field("condition", &self.condition);
        enc.field("evidence", &self.evidence);
        enc.field("interprets", &self.interprets);
        enc.field("result", &self.result);
        enc.field("reviewer", &self.reviewer);
        enc.field("schema_version", &self.schema_version);
        enc.field("state", &self.state);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewClaim {
    pub claim_id: Uuid,
    pub topic_id: Uuid,
    pub state: EpistemicState,
    pub evidence: Vec<MaterialCitation>,
    pub condition: Option<ContentRef>,
    pub result: ContentRef,
    pub reviewer: Uuid,
    /// `None` keeps the citations; `Some` replaces them, empty clearing them.
    pub interprets: Option<Vec<ClientStatementCitation>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRelated {
    pub schema_version: u32,
    pub claim_id: Uuid,
    pub topic_id: Uuid,
    pub related_claim_id: Uuid,
    pub kind: RelationKind,
    pub recorded_by: Uuid,
}

impl CanonicalEncode for ClaimRelated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("claim_id", &self.claim_id);
        enc.field("kind", &self.kind);
        enc.field("recorded_by", &self.recorded_by);
        enc.field("related_claim_id", &self.related_claim_id);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelateClaim {
    pub claim_id: Uuid,
    pub topic_id: Uuid,
    pub related_claim_id: Uuid,
    pub kind: RelationKind,
    pub recorded_by: Uuid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaimState {
    pub claim: Option<ClaimRecorded>,
    pub relations: Vec<ClaimRelated>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimError {
    AlreadyRecorded,
    NotFound,
    TopicMismatch,
    EvidenceRequired,
    ReviewResultRequired,
    ConditionRequired,
    IfPremiseCannotBeVerified,
    SelfRelation,
    DuplicateRelation,
    InvalidContentReference,
}

impl core::fmt::Display for ClaimError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::AlreadyRecorded => "claim already recorded",
            Self::NotFound => "claim not found",
            Self::TopicMismatch => "claims must belong to the same topic",
            Self::EvidenceRequired => "verified facts require at least one readable evidence item",
            Self::ReviewResultRequired => "verified facts require a review result",
            Self::ConditionRequired => "conditional assumptions require a confirmation condition",
            Self::IfPremiseCannotBeVerified => {
                "an if-premise cannot become a verified fact directly"
            }
            Self::SelfRelation => "a claim cannot relate to itself",
            Self::DuplicateRelation => "this claim relation already exists",
            Self::InvalidContentReference => {
                "content and evidence references require a positive version"
            }
        })
    }
}
impl std::error::Error for ClaimError {}

fn validate(
    state: EpistemicState,
    evidence: &[MaterialCitation],
    condition: Option<&ContentRef>,
    result: Option<&ContentRef>,
) -> Result<(), ClaimError> {
    if state == EpistemicState::VerifiedFact {
        if evidence.is_empty() {
            return Err(ClaimError::EvidenceRequired);
        }
        if result.is_none() {
            return Err(ClaimError::ReviewResultRequired);
        }
    }
    if state == EpistemicState::ConditionalAssumption && condition.is_none() {
        return Err(ClaimError::ConditionRequired);
    }
    if evidence.iter().any(|r| r.version == 0)
        || condition.is_some_and(|r| r.version == 0)
        || result.is_some_and(|r| r.version == 0)
    {
        return Err(ClaimError::InvalidContentReference);
    }
    Ok(())
}

pub fn decide_record(
    state: &ClaimState,
    command: RecordClaim,
) -> Result<ClaimRecorded, ClaimError> {
    if state.claim.is_some() {
        return Err(ClaimError::AlreadyRecorded);
    }
    validate(
        command.state,
        &command.evidence,
        command.condition.as_ref(),
        command.review_result.as_ref(),
    )?;
    if command.body.version == 0
        || command.scope.as_ref().is_some_and(|r| r.version == 0)
        || command.interprets.iter().any(|c| c.version == 0)
        || command
            .proposal_origin
            .as_ref()
            .is_some_and(|r| r.version == 0)
    {
        return Err(ClaimError::InvalidContentReference);
    }
    Ok(ClaimRecorded {
        schema_version: 1,
        claim_id: command.claim_id,
        topic_id: command.topic_id,
        body: command.body,
        form: command.form,
        state: command.state,
        evidence: command.evidence,
        condition: command.condition,
        scope: command.scope,
        review_result: command.review_result,
        contributor: command.contributor,
        interprets: Some(command.interprets).filter(|cited| !cited.is_empty()),
        proposal_origin: command.proposal_origin,
    })
}

pub fn decide_review(
    state: &ClaimState,
    command: ReviewClaim,
) -> Result<ClaimReviewed, ClaimError> {
    let claim = state.claim.as_ref().ok_or(ClaimError::NotFound)?;
    if command.claim_id != claim.claim_id {
        return Err(ClaimError::NotFound);
    }
    if command.topic_id != claim.topic_id {
        return Err(ClaimError::TopicMismatch);
    }
    if claim.state == EpistemicState::IfPremise && command.state == EpistemicState::VerifiedFact {
        return Err(ClaimError::IfPremiseCannotBeVerified);
    }
    validate(
        command.state,
        &command.evidence,
        command.condition.as_ref().or(claim.condition.as_ref()),
        Some(&command.result),
    )?;
    if command
        .interprets
        .as_ref()
        .is_some_and(|cited| cited.iter().any(|c| c.version == 0))
    {
        return Err(ClaimError::InvalidContentReference);
    }
    Ok(ClaimReviewed {
        schema_version: 1,
        claim_id: command.claim_id,
        topic_id: command.topic_id,
        state: command.state,
        evidence: command.evidence,
        condition: command.condition,
        result: command.result,
        reviewer: command.reviewer,
        interprets: command.interprets,
    })
}

pub fn decide_relate(
    state: &ClaimState,
    target: &ClaimState,
    command: RelateClaim,
) -> Result<ClaimRelated, ClaimError> {
    let claim = state.claim.as_ref().ok_or(ClaimError::NotFound)?;
    let related = target.claim.as_ref().ok_or(ClaimError::NotFound)?;
    if command.claim_id != claim.claim_id || command.related_claim_id != related.claim_id {
        return Err(ClaimError::NotFound);
    }
    if command.topic_id != claim.topic_id || command.topic_id != related.topic_id {
        return Err(ClaimError::TopicMismatch);
    }
    if command.claim_id == command.related_claim_id {
        return Err(ClaimError::SelfRelation);
    }
    if state
        .relations
        .iter()
        .any(|r| r.related_claim_id == command.related_claim_id && r.kind == command.kind)
    {
        return Err(ClaimError::DuplicateRelation);
    }
    Ok(ClaimRelated {
        schema_version: 1,
        claim_id: command.claim_id,
        topic_id: command.topic_id,
        related_claim_id: command.related_claim_id,
        kind: command.kind,
        recorded_by: command.recorded_by,
    })
}

pub fn evolve(state: &mut ClaimState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::ClaimRecorded(claim) => state.claim = Some(claim.clone()),
        crate::DomainEvent::ClaimReviewed(review) => {
            if let Some(claim) = state
                .claim
                .as_mut()
                .filter(|c| c.claim_id == review.claim_id && c.topic_id == review.topic_id)
            {
                claim.state = review.state;
                claim.evidence.clone_from(&review.evidence);
                if let Some(condition) = &review.condition {
                    claim.condition = Some(condition.clone());
                }
                claim.review_result = Some(review.result.clone());
                if let Some(cited) = &review.interprets {
                    claim.interprets = Some(cited.clone()).filter(|cited| !cited.is_empty());
                }
            }
        }
        crate::DomainEvent::ClaimRelated(relation)
            if state.claim.as_ref().is_some_and(|c| {
                c.claim_id == relation.claim_id && c.topic_id == relation.topic_id
            }) =>
        {
            state.relations.push(relation.clone());
        }
        _ => {}
    }
}

/// An objection is independent of the claim stream until an accepted review.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectionStatus {
    #[default]
    Reviewing,
    Accepted,
    Unresolved,
    Rejected,
}

impl CanonicalEncode for ObjectionStatus {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Reviewing => "Reviewing",
            Self::Accepted => "Accepted",
            Self::Unresolved => "Unresolved",
            Self::Rejected => "Rejected",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionRaised {
    pub schema_version: u32,
    pub objection_id: Uuid,
    pub topic_id: Uuid,
    pub claim_id: Uuid,
    pub claim_version: u64,
    pub cited_evidence: Option<MaterialCitation>,
    pub reason: ContentRef,
    pub raised_by: Uuid,
}

impl CanonicalEncode for ObjectionRaised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("cited_evidence", &self.cited_evidence);
        enc.field("claim_id", &self.claim_id);
        enc.field("claim_version", &self.claim_version);
        enc.field("objection_id", &self.objection_id);
        enc.field("raised_by", &self.raised_by);
        enc.field("reason", &self.reason);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionPositionMaintained {
    pub schema_version: u32,
    pub objection_id: Uuid,
    pub topic_id: Uuid,
    pub claim_id: Uuid,
    pub member: Uuid,
    pub known_reason: Option<ContentRef>,
}

impl CanonicalEncode for ObjectionPositionMaintained {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("claim_id", &self.claim_id);
        enc.field("known_reason", &self.known_reason);
        enc.field("member", &self.member);
        enc.field("objection_id", &self.objection_id);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionResolved {
    pub schema_version: u32,
    pub objection_id: Uuid,
    pub topic_id: Uuid,
    pub claim_id: Uuid,
    pub status: ObjectionStatus,
    pub resolved_by: Uuid,
    pub known_reason: Option<ContentRef>,
    pub review_event_id: Option<Uuid>,
}

impl CanonicalEncode for ObjectionResolved {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("claim_id", &self.claim_id);
        enc.field("known_reason", &self.known_reason);
        enc.field("objection_id", &self.objection_id);
        enc.field("resolved_by", &self.resolved_by);
        enc.field("review_event_id", &self.review_event_id);
        enc.field("schema_version", &self.schema_version);
        enc.field("status", &self.status);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectionState {
    pub objection: Option<ObjectionRaised>,
    pub status: ObjectionStatus,
    pub positions: Vec<ObjectionPositionMaintained>,
    pub resolutions: Vec<ObjectionResolved>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectionError {
    NotFound,
    TopicMismatch,
    InvalidReference,
    CitationNotOnClaim,
    DuplicatePosition,
    AlreadyResolved,
    InvalidResolution,
}

impl core::fmt::Display for ObjectionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "objection or target claim not found",
            Self::TopicMismatch => "objection and claim must belong to the same topic",
            Self::InvalidReference => "objection references require a positive version",
            Self::CitationNotOnClaim => "objection evidence must be cited by the target claim",
            Self::DuplicatePosition => "this member already maintained a position",
            Self::AlreadyResolved => "accepted and rejected objections cannot be resolved again",
            Self::InvalidResolution => "invalid objection resolution status or claim review link",
        })
    }
}
impl std::error::Error for ObjectionError {}

pub fn decide_raise_objection(
    state: &ClaimState,
    command: ObjectionRaised,
) -> Result<ObjectionRaised, ObjectionError> {
    let claim = state.claim.as_ref().ok_or(ObjectionError::NotFound)?;
    if command.claim_id != claim.claim_id {
        return Err(ObjectionError::NotFound);
    }
    if command.topic_id != claim.topic_id {
        return Err(ObjectionError::TopicMismatch);
    }
    if command.claim_version == 0
        || command.reason.version == 0
        || command
            .cited_evidence
            .as_ref()
            .is_some_and(|c| c.version == 0)
    {
        return Err(ObjectionError::InvalidReference);
    }
    if command
        .cited_evidence
        .as_ref()
        .is_some_and(|c| !claim.evidence.contains(c))
    {
        return Err(ObjectionError::CitationNotOnClaim);
    }
    Ok(command)
}

fn objection_target(
    state: &ObjectionState,
    objection_id: Uuid,
    topic_id: Uuid,
    claim_id: Uuid,
) -> Result<(), ObjectionError> {
    let objection = state.objection.as_ref().ok_or(ObjectionError::NotFound)?;
    if objection.objection_id != objection_id || objection.claim_id != claim_id {
        return Err(ObjectionError::NotFound);
    }
    if objection.topic_id != topic_id {
        return Err(ObjectionError::TopicMismatch);
    }
    Ok(())
}

pub fn decide_maintain_objection(
    state: &ObjectionState,
    command: ObjectionPositionMaintained,
) -> Result<ObjectionPositionMaintained, ObjectionError> {
    objection_target(
        state,
        command.objection_id,
        command.topic_id,
        command.claim_id,
    )?;
    if command
        .known_reason
        .as_ref()
        .is_some_and(|r| r.version == 0)
    {
        return Err(ObjectionError::InvalidReference);
    }
    if state.positions.iter().any(|p| p.member == command.member) {
        return Err(ObjectionError::DuplicatePosition);
    }
    Ok(command)
}

pub fn decide_resolve_objection(
    state: &ObjectionState,
    command: ObjectionResolved,
) -> Result<ObjectionResolved, ObjectionError> {
    objection_target(
        state,
        command.objection_id,
        command.topic_id,
        command.claim_id,
    )?;
    if matches!(
        state.status,
        ObjectionStatus::Accepted | ObjectionStatus::Rejected
    ) {
        return Err(ObjectionError::AlreadyResolved);
    }
    if command
        .known_reason
        .as_ref()
        .is_some_and(|r| r.version == 0)
    {
        return Err(ObjectionError::InvalidReference);
    }
    if command.status == ObjectionStatus::Reviewing
        || (state.status == ObjectionStatus::Unresolved
            && command.status == ObjectionStatus::Unresolved)
        || (command.status == ObjectionStatus::Accepted) != command.review_event_id.is_some()
    {
        return Err(ObjectionError::InvalidResolution);
    }
    Ok(command)
}

pub fn evolve_objection(state: &mut ObjectionState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::ObjectionRaised(objection) if state.objection.is_none() => {
            state.objection = Some(objection.clone());
            state.status = ObjectionStatus::Reviewing;
        }
        crate::DomainEvent::ObjectionPositionMaintained(position)
            if objection_target(
                state,
                position.objection_id,
                position.topic_id,
                position.claim_id,
            )
            .is_ok() =>
        {
            state.positions.push(position.clone());
        }
        crate::DomainEvent::ObjectionResolved(resolution)
            if objection_target(
                state,
                resolution.objection_id,
                resolution.topic_id,
                resolution.claim_id,
            )
            .is_ok() =>
        {
            state.status = resolution.status;
            state.resolutions.push(resolution.clone());
        }
        _ => {}
    }
}
