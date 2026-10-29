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
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeTarget {
    Material { id: Uuid },
    Claim { id: Uuid },
    Invariant { id: Uuid },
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
/// Legacy context changes describe a revision; new causes can start at version one.
pub fn valid_material_change(
    id: Option<Uuid>,
    version: Option<u64>,
    cause: Option<&ChangeCause>,
) -> bool {
    match cause {
        None => id.is_some() && version.is_some_and(|v| v >= 2),
        Some(cause) => match cause.target {
            ChangeTarget::Material { id: target } => {
                id == Some(target)
                    && version.is_some_and(|v| {
                        v >= if cause.kind == ChangeCauseKind::MaterialRevised {
                            2
                        } else {
                            1
                        }
                    })
            }
            _ => false,
        },
    }
}
