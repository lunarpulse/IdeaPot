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
}

impl CanonicalEncode for ClaimReviewed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("claim_id", &self.claim_id);
        enc.field("condition", &self.condition);
        enc.field("evidence", &self.evidence);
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
    if command.body.version == 0 || command.scope.as_ref().is_some_and(|r| r.version == 0) {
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
    Ok(ClaimReviewed {
        schema_version: 1,
        claim_id: command.claim_id,
        topic_id: command.topic_id,
        state: command.state,
        evidence: command.evidence,
        condition: command.condition,
        result: command.result,
        reviewer: command.reviewer,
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
