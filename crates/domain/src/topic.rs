// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Topic aggregate for opening the first durable unit of work.

pub mod scope_objection;

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// A versioned pointer into the content store. Bodies never enter the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentRef {
    pub content_id: Uuid,
    pub version: u64,
}

impl CanonicalEncode for ContentRef {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("content_id", &self.content_id);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// Command to open a topic with separate title and purpose bodies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTopic {
    pub topic_id: Uuid,
    pub owner_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
}

/// Ledger fact recording content references only (AD-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicOpened {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub owner_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
}

impl CanonicalEncode for TopicOpened {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("owner_id", &self.owner_id);
        enc.field("purpose", &self.purpose);
        enc.field("schema_version", &self.schema_version);
        enc.field("title", &self.title);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// Pure decision for opening a topic.
pub fn decide(command: OpenTopic) -> TopicOpened {
    TopicOpened {
        schema_version: 1,
        topic_id: command.topic_id,
        owner_id: command.owner_id,
        title: command.title,
        purpose: command.purpose,
    }
}

/// Ledger fact admitting a principal to a topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicMemberAdmitted {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub member_id: Uuid,
}

/// Ledger fact removing a principal from a topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicMemberRemoved {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub member_id: Uuid,
}

/// Ledger fact marking participation relevance without granting access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicMemberRelated {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub member_id: Uuid,
    pub reason: ContentRef,
}

impl CanonicalEncode for TopicMemberAdmitted {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("member_id", &self.member_id);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

impl CanonicalEncode for TopicMemberRemoved {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("member_id", &self.member_id);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

impl CanonicalEncode for TopicMemberRelated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("member_id", &self.member_id);
        enc.field("reason", &self.reason);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// Domain commands for managing topic membership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopicMemberCommand {
    Admit {
        topic_id: Uuid,
        member_id: Uuid,
    },
    Remove {
        topic_id: Uuid,
        member_id: Uuid,
    },
    Relate {
        topic_id: Uuid,
        member_id: Uuid,
        reason: ContentRef,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipDecisionError {
    TopicMismatch,
    AlreadyMember,
    NotMember,
    RelatedNonMember,
    AlreadyRelated,
}

pub fn decide_member(
    facts: &crate::access::TopicAccessFacts,
    command: TopicMemberCommand,
) -> Result<crate::DomainEvent, MembershipDecisionError> {
    let (topic_id, member_id) = match &command {
        TopicMemberCommand::Admit {
            topic_id,
            member_id,
        }
        | TopicMemberCommand::Remove {
            topic_id,
            member_id,
        }
        | TopicMemberCommand::Relate {
            topic_id,
            member_id,
            ..
        } => (*topic_id, *member_id),
    };
    if topic_id != facts.topic_id {
        return Err(MembershipDecisionError::TopicMismatch);
    }
    match &command {
        TopicMemberCommand::Admit { .. } if facts.members.contains(&member_id) => {
            return Err(MembershipDecisionError::AlreadyMember);
        }
        TopicMemberCommand::Remove { .. } if !facts.members.contains(&member_id) => {
            return Err(MembershipDecisionError::NotMember);
        }
        TopicMemberCommand::Relate { .. } if !facts.members.contains(&member_id) => {
            return Err(MembershipDecisionError::RelatedNonMember);
        }
        TopicMemberCommand::Relate { .. } if facts.related.contains(&member_id) => {
            return Err(MembershipDecisionError::AlreadyRelated);
        }
        _ => {}
    }
    Ok(match command {
        TopicMemberCommand::Admit {
            topic_id,
            member_id,
        } => crate::DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
            schema_version: 1,
            topic_id,
            member_id,
        }),
        TopicMemberCommand::Remove {
            topic_id,
            member_id,
        } => crate::DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
            schema_version: 1,
            topic_id,
            member_id,
        }),
        TopicMemberCommand::Relate {
            topic_id,
            member_id,
            reason,
        } => crate::DomainEvent::TopicMemberRelated(TopicMemberRelated {
            schema_version: 1,
            topic_id,
            member_id,
            reason,
        }),
    })
}

/// Topic workbench state, separate from access facts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TopicWorkbenchState {
    pub topic_id: Option<Uuid>,
    pub purpose: Option<ContentRef>,
    /// The current product owner: the opening owner until a revision names another.
    pub product_owner: Option<Uuid>,
    /// The latest requirements, constraints and desired outputs; none until first revised.
    pub profile: Option<TopicProfile>,
    pub invariants: std::collections::BTreeMap<Uuid, TopicInvariant>,
    /// Required understanding questions in ledger (posed) order.
    pub key_questions: Vec<Uuid>,
}

/// The three profile texts, written together so they share one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicProfile {
    pub requirements: ContentRef,
    pub constraints: ContentRef,
    pub desired_outputs: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviseProfile {
    pub topic_id: Uuid,
    pub requirements: ContentRef,
    pub constraints: ContentRef,
    pub desired_outputs: ContentRef,
    pub product_owner: Uuid,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}
/// A versioned update of requirements, constraints, desired outputs and the
/// product owner. Always carries all four so the latest event is the current profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicProfileRevised {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub requirements: ContentRef,
    pub constraints: ContentRef,
    pub desired_outputs: ContentRef,
    pub product_owner: Uuid,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicInvariant {
    pub invariant_id: Uuid,
    pub statement: ContentRef,
    pub source: ContentRef,
    pub applicability: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisePurpose {
    pub topic_id: Uuid,
    pub purpose: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicPurposeRevised {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub purpose: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposeInvariant {
    pub topic_id: Uuid,
    pub invariant_id: Uuid,
    pub statement: ContentRef,
    pub source: ContentRef,
    pub applicability: ContentRef,
    pub proposed_by: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicInvariantProposed {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub invariant_id: Uuid,
    pub statement: ContentRef,
    pub source: ContentRef,
    pub applicability: ContentRef,
    pub proposed_by: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviseInvariant {
    pub topic_id: Uuid,
    pub invariant_id: Uuid,
    pub statement: ContentRef,
    pub source: ContentRef,
    pub applicability: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicInvariantRevised {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub invariant_id: Uuid,
    pub statement: ContentRef,
    pub source: ContentRef,
    pub applicability: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseKeyQuestion {
    pub topic_id: Uuid,
    pub question_id: Uuid,
    pub question: ContentRef,
    pub posed_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicKeyQuestionPosed {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub question_id: Uuid,
    pub question: ContentRef,
    pub posed_by: Uuid,
}

impl CanonicalEncode for TopicKeyQuestionPosed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("posed_by", &self.posed_by);
        enc.field("question", &self.question);
        enc.field("question_id", &self.question_id);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicContextAdvanced {
    pub schema_version: u32,
    pub topic_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_version: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<crate::cause::ChangeCause>,
    pub advanced_by: Uuid,
}

impl CanonicalEncode for TopicContextAdvanced {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("advanced_by", &self.advanced_by);
        enc.field("cause", &self.cause);
        enc.field("material_id", &self.material_id);
        enc.field("material_version", &self.material_version);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceTopicContext {
    pub topic_id: Uuid,
    pub material_id: Option<Uuid>,
    pub material_version: Option<u64>,
    pub cause: Option<crate::cause::ChangeCause>,
    pub advanced_by: Uuid,
}

pub fn decide_advance_context(
    state: &TopicWorkbenchState,
    command: AdvanceTopicContext,
) -> Result<TopicContextAdvanced, TopicWorkbenchError> {
    if state.topic_id != Some(command.topic_id) {
        return Err(TopicWorkbenchError::TopicMismatch);
    }
    if !crate::cause::valid_context_change(
        command.material_id,
        command.material_version,
        command.cause.as_ref(),
    ) {
        return Err(TopicWorkbenchError::InvalidContentReference);
    }
    Ok(TopicContextAdvanced {
        schema_version: 1,
        topic_id: command.topic_id,
        material_id: command.material_id,
        material_version: command.material_version,
        cause: command.cause,
        advanced_by: command.advanced_by,
    })
}

impl CanonicalEncode for TopicPurposeRevised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("purpose", &self.purpose);
        enc.field("reason", &self.reason);
        enc.field("revised_by", &self.revised_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}
impl CanonicalEncode for TopicProfileRevised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("constraints", &self.constraints);
        enc.field("desired_outputs", &self.desired_outputs);
        enc.field("product_owner", &self.product_owner);
        enc.field("reason", &self.reason);
        enc.field("requirements", &self.requirements);
        enc.field("revised_by", &self.revised_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}
impl CanonicalEncode for TopicInvariantProposed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("applicability", &self.applicability);
        enc.field("invariant_id", &self.invariant_id);
        enc.field("proposed_by", &self.proposed_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("source", &self.source);
        enc.field("statement", &self.statement);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}
impl CanonicalEncode for TopicInvariantRevised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("applicability", &self.applicability);
        enc.field("invariant_id", &self.invariant_id);
        enc.field("reason", &self.reason);
        enc.field("revised_by", &self.revised_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("source", &self.source);
        enc.field("statement", &self.statement);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopicWorkbenchError {
    TopicMismatch,
    PurposeVersion,
    InvariantExists,
    InvariantMissing,
    KeyQuestionExists,
    InvalidContentReference,
    ProfileVersion,
    OwnerChangeNotByOwner,
    OwnerNotMember,
}
impl core::fmt::Display for TopicWorkbenchError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::TopicMismatch => "topic not found",
            Self::PurposeVersion => {
                "purpose must retain its content ID and advance exactly one version"
            }
            Self::InvariantExists => "invariant already proposed",
            Self::InvariantMissing => "invariant not found",
            Self::KeyQuestionExists => "key question already posed",
            Self::ProfileVersion => {
                "requirements, constraints and desired outputs must retain their content IDs and advance exactly one version"
            }
            Self::OwnerChangeNotByOwner => {
                "Only the current product owner can reassign the product owner"
            }
            Self::OwnerNotMember => "The product owner must be a current topic member",
            Self::InvalidContentReference => {
                "content and reason references require a positive version"
            }
        })
    }
}
impl std::error::Error for TopicWorkbenchError {}

pub fn decide_purpose(
    state: &TopicWorkbenchState,
    command: RevisePurpose,
) -> Result<TopicPurposeRevised, TopicWorkbenchError> {
    if state.topic_id != Some(command.topic_id) {
        return Err(TopicWorkbenchError::TopicMismatch);
    }
    let purpose = state
        .purpose
        .as_ref()
        .ok_or(TopicWorkbenchError::PurposeVersion)?;
    if command.purpose.content_id != purpose.content_id
        || purpose.version.checked_add(1) != Some(command.purpose.version)
    {
        return Err(TopicWorkbenchError::PurposeVersion);
    }
    if command.reason.version == 0 {
        return Err(TopicWorkbenchError::InvalidContentReference);
    }
    Ok(TopicPurposeRevised {
        schema_version: 1,
        topic_id: command.topic_id,
        purpose: command.purpose,
        reason: command.reason,
        revised_by: command.revised_by,
    })
}

/// Revises the topic profile. Reassigning the product owner is the current
/// owner's decision and only to a current member; it grants no access.
pub fn decide_profile(
    state: &TopicWorkbenchState,
    members: &std::collections::BTreeSet<Uuid>,
    command: ReviseProfile,
) -> Result<TopicProfileRevised, TopicWorkbenchError> {
    if state.topic_id != Some(command.topic_id) {
        return Err(TopicWorkbenchError::TopicMismatch);
    }
    let next = |current: Option<&ContentRef>, proposed: &ContentRef| match current {
        Some(current) => {
            proposed.content_id == current.content_id
                && current.version.checked_add(1) == Some(proposed.version)
        }
        None => proposed.version == 1,
    };
    let profile = state.profile.as_ref();
    if !next(profile.map(|p| &p.requirements), &command.requirements)
        || !next(profile.map(|p| &p.constraints), &command.constraints)
        || !next(
            profile.map(|p| &p.desired_outputs),
            &command.desired_outputs,
        )
    {
        return Err(TopicWorkbenchError::ProfileVersion);
    }
    if command.reason.version == 0 {
        return Err(TopicWorkbenchError::InvalidContentReference);
    }
    let current_owner = state
        .product_owner
        .ok_or(TopicWorkbenchError::TopicMismatch)?;
    if command.product_owner != current_owner {
        if command.revised_by != current_owner {
            return Err(TopicWorkbenchError::OwnerChangeNotByOwner);
        }
        if !members.contains(&command.product_owner) {
            return Err(TopicWorkbenchError::OwnerNotMember);
        }
    }
    Ok(TopicProfileRevised {
        schema_version: 1,
        topic_id: command.topic_id,
        requirements: command.requirements,
        constraints: command.constraints,
        desired_outputs: command.desired_outputs,
        product_owner: command.product_owner,
        reason: command.reason,
        revised_by: command.revised_by,
    })
}

pub fn decide_propose_invariant(
    state: &TopicWorkbenchState,
    command: ProposeInvariant,
) -> Result<TopicInvariantProposed, TopicWorkbenchError> {
    if state.topic_id != Some(command.topic_id) {
        return Err(TopicWorkbenchError::TopicMismatch);
    }
    if state.invariants.contains_key(&command.invariant_id) {
        return Err(TopicWorkbenchError::InvariantExists);
    }
    if [&command.statement, &command.source, &command.applicability]
        .iter()
        .any(|r| r.version == 0)
    {
        return Err(TopicWorkbenchError::InvalidContentReference);
    }
    Ok(TopicInvariantProposed {
        schema_version: 1,
        topic_id: command.topic_id,
        invariant_id: command.invariant_id,
        statement: command.statement,
        source: command.source,
        applicability: command.applicability,
        proposed_by: command.proposed_by,
    })
}

pub fn decide_revise_invariant(
    state: &TopicWorkbenchState,
    command: ReviseInvariant,
) -> Result<TopicInvariantRevised, TopicWorkbenchError> {
    if state.topic_id != Some(command.topic_id) {
        return Err(TopicWorkbenchError::TopicMismatch);
    }
    if !state.invariants.contains_key(&command.invariant_id) {
        return Err(TopicWorkbenchError::InvariantMissing);
    }
    if [
        &command.statement,
        &command.source,
        &command.applicability,
        &command.reason,
    ]
    .iter()
    .any(|r| r.version == 0)
    {
        return Err(TopicWorkbenchError::InvalidContentReference);
    }
    Ok(TopicInvariantRevised {
        schema_version: 1,
        topic_id: command.topic_id,
        invariant_id: command.invariant_id,
        statement: command.statement,
        source: command.source,
        applicability: command.applicability,
        reason: command.reason,
        revised_by: command.revised_by,
    })
}

/// Key questions are append-only topic facts; their order is alignment's scope.
pub fn decide_pose_key_question(
    state: &TopicWorkbenchState,
    command: PoseKeyQuestion,
) -> Result<TopicKeyQuestionPosed, TopicWorkbenchError> {
    if state.topic_id != Some(command.topic_id) {
        return Err(TopicWorkbenchError::TopicMismatch);
    }
    if state.key_questions.contains(&command.question_id) {
        return Err(TopicWorkbenchError::KeyQuestionExists);
    }
    if command.question.version == 0 {
        return Err(TopicWorkbenchError::InvalidContentReference);
    }
    Ok(TopicKeyQuestionPosed {
        schema_version: 1,
        topic_id: command.topic_id,
        question_id: command.question_id,
        question: command.question,
        posed_by: command.posed_by,
    })
}

pub fn evolve_workbench(state: &mut TopicWorkbenchState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::TopicOpened(e) => {
            state.topic_id = Some(e.topic_id);
            state.purpose = Some(e.purpose.clone());
            state.product_owner = Some(e.owner_id);
        }
        crate::DomainEvent::TopicProfileRevised(e) if state.topic_id == Some(e.topic_id) => {
            state.product_owner = Some(e.product_owner);
            state.profile = Some(TopicProfile {
                requirements: e.requirements.clone(),
                constraints: e.constraints.clone(),
                desired_outputs: e.desired_outputs.clone(),
            });
        }
        crate::DomainEvent::TopicPurposeRevised(e) if state.topic_id == Some(e.topic_id) => {
            state.purpose = Some(e.purpose.clone());
        }
        crate::DomainEvent::TopicInvariantProposed(e) if state.topic_id == Some(e.topic_id) => {
            state.invariants.insert(
                e.invariant_id,
                TopicInvariant {
                    invariant_id: e.invariant_id,
                    statement: e.statement.clone(),
                    source: e.source.clone(),
                    applicability: e.applicability.clone(),
                },
            );
        }
        crate::DomainEvent::TopicInvariantRevised(e) if state.topic_id == Some(e.topic_id) => {
            state.invariants.insert(
                e.invariant_id,
                TopicInvariant {
                    invariant_id: e.invariant_id,
                    statement: e.statement.clone(),
                    source: e.source.clone(),
                    applicability: e.applicability.clone(),
                },
            );
        }
        crate::DomainEvent::TopicKeyQuestionPosed(e) if state.topic_id == Some(e.topic_id) => {
            state.key_questions.push(e.question_id);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};

    #[test]
    fn event_encoding_contains_references_not_content_bodies() {
        let title = ContentRef {
            content_id: Uuid::from_u128(3),
            version: 2,
        };
        let purpose = ContentRef {
            content_id: Uuid::from_u128(4),
            version: 7,
        };
        let opened = decide(OpenTopic {
            topic_id: Uuid::from_u128(1),
            owner_id: Uuid::from_u128(2),
            title: title.clone(),
            purpose: purpose.clone(),
        });
        let mut encoder = CanonicalEncoder::new();
        opened.encode(&mut encoder);
        let payload = encoder.finish();
        let payload = payload.as_bytes();
        let mut title_encoder = CanonicalEncoder::new();
        title.encode(&mut title_encoder);
        let title_reference = title_encoder.finish();
        let mut purpose_encoder = CanonicalEncoder::new();
        purpose.encode(&mut purpose_encoder);
        let purpose_reference = purpose_encoder.finish();
        let contains = |needle: &[u8]| payload.windows(needle.len()).any(|window| window == needle);
        assert!(contains(title_reference.as_bytes()));
        assert!(contains(purpose_reference.as_bytes()));
        assert!(!contains(b"private title body"));
        assert!(!contains(b"private purpose body"));
    }
    #[test]
    fn membership_decisions_reject_noops_and_related_nonmembers() {
        let topic_id = Uuid::from_u128(1);
        let member_id = Uuid::from_u128(2);
        let outsider_id = Uuid::from_u128(3);
        let facts = crate::access::TopicAccessFacts {
            topic_id,
            members: [member_id].into_iter().collect(),
            related: Default::default(),
            version: 1,
        };
        assert_eq!(
            decide_member(
                &facts,
                TopicMemberCommand::Admit {
                    topic_id,
                    member_id,
                },
            ),
            Err(MembershipDecisionError::AlreadyMember)
        );
        assert_eq!(
            decide_member(
                &facts,
                TopicMemberCommand::Remove {
                    topic_id,
                    member_id: outsider_id,
                },
            ),
            Err(MembershipDecisionError::NotMember)
        );
        assert_eq!(
            decide_member(
                &facts,
                TopicMemberCommand::Relate {
                    topic_id,
                    member_id: outsider_id,
                    reason: ContentRef {
                        content_id: Uuid::from_u128(4),
                        version: 1,
                    },
                },
            ),
            Err(MembershipDecisionError::RelatedNonMember)
        );
    }

    #[test]
    fn key_questions_require_topic_unique_id_and_valid_reference() -> Result<(), TopicWorkbenchError>
    {
        let topic_id = Uuid::from_u128(1);
        let mut state = TopicWorkbenchState {
            topic_id: Some(topic_id),
            ..Default::default()
        };
        let command = PoseKeyQuestion {
            topic_id,
            question_id: Uuid::from_u128(8),
            question: ContentRef {
                content_id: Uuid::from_u128(9),
                version: 1,
            },
            posed_by: Uuid::from_u128(2),
        };
        assert_eq!(
            decide_pose_key_question(&TopicWorkbenchState::default(), command.clone()),
            Err(TopicWorkbenchError::TopicMismatch)
        );
        let mut invalid = command.clone();
        invalid.question.version = 0;
        assert_eq!(
            decide_pose_key_question(&state, invalid),
            Err(TopicWorkbenchError::InvalidContentReference)
        );
        let first = decide_pose_key_question(&state, command.clone())?;
        assert_eq!(first.schema_version, 1);
        assert_eq!(first.question, command.question);
        assert_eq!(first.posed_by, command.posed_by);
        evolve_workbench(
            &mut state,
            &crate::DomainEvent::TopicKeyQuestionPosed(first),
        );
        assert_eq!(
            decide_pose_key_question(&state, command.clone()),
            Err(TopicWorkbenchError::KeyQuestionExists)
        );
        let second = decide_pose_key_question(
            &state,
            PoseKeyQuestion {
                question_id: Uuid::from_u128(6),
                ..command.clone()
            },
        )?;
        evolve_workbench(
            &mut state,
            &crate::DomainEvent::TopicKeyQuestionPosed(second),
        );
        assert_eq!(
            state.key_questions,
            vec![command.question_id, Uuid::from_u128(6)]
        );
        let foreign = TopicKeyQuestionPosed {
            schema_version: 1,
            topic_id: Uuid::from_u128(99),
            question_id: Uuid::from_u128(100),
            question: command.question,
            posed_by: command.posed_by,
        };
        evolve_workbench(
            &mut state,
            &crate::DomainEvent::TopicKeyQuestionPosed(foreign),
        );
        assert_eq!(state.key_questions.len(), 2);
        Ok(())
    }
}
