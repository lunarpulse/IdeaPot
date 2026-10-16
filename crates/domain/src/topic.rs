// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Topic aggregate for opening the first durable unit of work.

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
}
