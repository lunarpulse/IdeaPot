// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared causation vocabulary for cross-aggregate context changes.
use ideapot_kernel::{
    canonical::{CanonicalEncode, CanonicalEncoder},
    Uuid,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeCauseKind {
    MaterialRevised,
    MaterialWithdrawn,
    MaterialAccessLost,
    ClaimCorrected,
    InvariantRevised,
    PremiseChanged,
    /// A participation objection was accepted by every required party and its
    /// objector became a related member in the same batch.
    ParticipationScopeAccepted,
    /// A topic member recorded a client statement and marked the existing
    /// claims, invariants or decision it changes.
    ClientStatementRecorded,
    /// A topic member recorded a client review response that did not accept
    /// or requested changes and marked the existing claims, invariants or
    /// decision it changes.
    ClientReviewRecorded,
    /// A member corrected a concept meaning that a recorded link ties to the
    /// current decision wording, the current official record or a premise
    /// chain claim.
    ConceptCorrected,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeTarget {
    Material {
        id: Uuid,
    },
    Claim {
        id: Uuid,
    },
    Invariant {
        id: Uuid,
    },
    Decision {
        id: Uuid,
    },
    /// The accepted participation objection's entity id (`objection_id`).
    ScopeObjection {
        id: Uuid,
    },
    /// The client statement that changed the existing context (its
    /// `statement_id`).
    ClientStatement {
        id: Uuid,
    },
    /// The client review response that changed the existing context (its
    /// `review_id`).
    ClientReview {
        id: Uuid,
    },
    /// The corrected concept meaning: its concept number and meaning number
    /// (the `MeaningCorrected` event is the cause's `event_id`).
    ConceptMeaning {
        concept: u64,
        meaning: u64,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeCause {
    pub kind: ChangeCauseKind,
    pub target: ChangeTarget,
    pub event_id: Uuid,
}
impl CanonicalEncode for ChangeCauseKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::MaterialRevised => "MaterialRevised",
            Self::MaterialWithdrawn => "MaterialWithdrawn",
            Self::MaterialAccessLost => "MaterialAccessLost",
            Self::ClaimCorrected => "ClaimCorrected",
            Self::InvariantRevised => "InvariantRevised",
            Self::PremiseChanged => "PremiseChanged",
            Self::ParticipationScopeAccepted => "ParticipationScopeAccepted",
            Self::ClientStatementRecorded => "ClientStatementRecorded",
            Self::ClientReviewRecorded => "ClientReviewRecorded",
            Self::ConceptCorrected => "ConceptCorrected",
        });
    }
}
impl CanonicalEncode for ChangeTarget {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        let (kind, id) = match self {
            Self::Material { id } => ("Material", id),
            Self::Claim { id } => ("Claim", id),
            Self::Invariant { id } => ("Invariant", id),
            Self::Decision { id } => ("Decision", id),
            Self::ScopeObjection { id } => ("ScopeObjection", id),
            Self::ClientStatement { id } => ("ClientStatement", id),
            Self::ClientReview { id } => ("ClientReview", id),
            Self::ConceptMeaning { concept, meaning } => {
                // Map fields in name order: concept, kind, meaning.
                enc.field("concept", concept);
                enc.field("kind", "ConceptMeaning");
                enc.field("meaning", meaning);
                enc.finish_map();
                return;
            }
        };
        enc.field("id", id);
        enc.field("kind", kind);
        enc.finish_map();
    }
}
impl CanonicalEncode for ChangeCause {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_id", &self.event_id);
        enc.field("kind", &self.kind);
        enc.field("target", &self.target);
        enc.finish_map();
    }
}
/// Validate legacy material changes and strictly typed non-material changes.
pub fn valid_context_change(
    id: Option<Uuid>,
    version: Option<u64>,
    cause: Option<&ChangeCause>,
) -> bool {
    match cause {
        None => id.is_some() && version.is_some_and(|v| v >= 2),
        Some(cause) => match cause.target {
            ChangeTarget::Material { id: target }
                if matches!(
                    cause.kind,
                    ChangeCauseKind::MaterialRevised
                        | ChangeCauseKind::MaterialWithdrawn
                        | ChangeCauseKind::MaterialAccessLost
                ) =>
            {
                id == Some(target)
                    && version.is_some_and(|v| {
                        v >= if cause.kind == ChangeCauseKind::MaterialRevised {
                            2
                        } else {
                            1
                        }
                    })
            }
            ChangeTarget::Claim { .. } if cause.kind == ChangeCauseKind::ClaimCorrected => {
                id.is_none() && version.is_none()
            }
            ChangeTarget::Invariant { .. } if cause.kind == ChangeCauseKind::InvariantRevised => {
                id.is_none() && version.is_none()
            }
            ChangeTarget::Decision { .. } if cause.kind == ChangeCauseKind::PremiseChanged => {
                id.is_none() && version.is_none()
            }
            ChangeTarget::ScopeObjection { .. }
                if cause.kind == ChangeCauseKind::ParticipationScopeAccepted =>
            {
                id.is_none() && version.is_none()
            }
            ChangeTarget::ClientStatement { .. }
                if cause.kind == ChangeCauseKind::ClientStatementRecorded =>
            {
                id.is_none() && version.is_none()
            }
            ChangeTarget::ClientReview { .. }
                if cause.kind == ChangeCauseKind::ClientReviewRecorded =>
            {
                id.is_none() && version.is_none()
            }
            ChangeTarget::ConceptMeaning { concept, meaning }
                if cause.kind == ChangeCauseKind::ConceptCorrected =>
            {
                concept != 0 && meaning != 0 && id.is_none() && version.is_none()
            }
            _ => false,
        },
    }
}
