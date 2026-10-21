// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Personal stance records have their own streams and never alter understanding.
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StancePosition {
    Support,
    Oppose,
    Undecided,
}
impl CanonicalEncode for StancePosition {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Support => "Support",
            Self::Oppose => "Oppose",
            Self::Undecided => "Undecided",
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StanceAudience {
    TopicMembers,
    Holder,
}
impl CanonicalEncode for StanceAudience {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::TopicMembers => "TopicMembers",
            Self::Holder => "Holder",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordStance {
    pub stance_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub topic_version: u64,
    pub position: StancePosition,
    pub reason: ContentRef,
    pub audience: StanceAudience,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StanceRecorded {
    pub schema_version: u32,
    pub stance_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub topic_version: u64,
    pub position: StancePosition,
    pub reason: ContentRef,
    pub audience: StanceAudience,
}
impl CanonicalEncode for StanceRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("audience", &self.audience);
        enc.field("member", &self.member);
        enc.field("position", &self.position);
        enc.field("reason", &self.reason);
        enc.field("schema_version", &self.schema_version);
        enc.field("stance_id", &self.stance_id);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StanceState {
    pub stance: Option<StanceRecorded>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StanceError {
    AlreadyRecorded,
    InvalidContentReference,
}
impl core::fmt::Display for StanceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::AlreadyRecorded => "stance already recorded",
            Self::InvalidContentReference => "stance reason requires a positive version",
        })
    }
}
impl std::error::Error for StanceError {}

pub fn decide_record_stance(
    state: &StanceState,
    command: RecordStance,
) -> Result<StanceRecorded, StanceError> {
    if state.stance.is_some() {
        return Err(StanceError::AlreadyRecorded);
    }
    if command.reason.version == 0 {
        return Err(StanceError::InvalidContentReference);
    }
    Ok(StanceRecorded {
        schema_version: 1,
        stance_id: command.stance_id,
        topic_id: command.topic_id,
        member: command.member,
        topic_version: command.topic_version,
        position: command.position,
        reason: command.reason,
        audience: command.audience,
    })
}

pub fn evolve(state: &mut StanceState, event: &crate::DomainEvent) {
    if let crate::DomainEvent::StanceRecorded(stance) = event {
        state.stance = Some(stance.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(position: StancePosition, audience: StanceAudience) -> RecordStance {
        RecordStance {
            stance_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            member: Uuid::from_u128(3),
            topic_version: 5,
            position,
            reason: ContentRef {
                content_id: Uuid::from_u128(4),
                version: 1,
            },
            audience,
        }
    }

    #[test]
    fn each_position_and_explicit_audience_records_without_alignment() -> Result<(), StanceError> {
        for position in [
            StancePosition::Support,
            StancePosition::Oppose,
            StancePosition::Undecided,
        ] {
            for audience in [StanceAudience::TopicMembers, StanceAudience::Holder] {
                let command = command(position, audience);
                let event = decide_record_stance(&StanceState::default(), command.clone())?;
                assert_eq!(event.schema_version, 1);
                assert_eq!(event.position, position);
                assert_eq!(event.audience, audience);
                assert_eq!(event.reason, command.reason);
                assert_eq!(event.topic_version, 5);
                assert_eq!(event.member, command.member);
            }
        }
        Ok(())
    }

    #[test]
    fn fold_preserves_record_and_prevents_reuse_of_its_stream() -> Result<(), StanceError> {
        let command = command(StancePosition::Oppose, StanceAudience::Holder);
        let event = decide_record_stance(&StanceState::default(), command.clone())?;
        let mut state = StanceState::default();
        evolve(
            &mut state,
            &crate::DomainEvent::StanceRecorded(event.clone()),
        );
        assert_eq!(state.stance, Some(event));
        assert_eq!(
            decide_record_stance(&state, command),
            Err(StanceError::AlreadyRecorded)
        );
        Ok(())
    }

    #[test]
    fn rejects_invalid_reason_reference() {
        let mut command = command(StancePosition::Undecided, StanceAudience::TopicMembers);
        command.reason.version = 0;
        assert_eq!(
            decide_record_stance(&StanceState::default(), command),
            Err(StanceError::InvalidContentReference)
        );
    }
}
