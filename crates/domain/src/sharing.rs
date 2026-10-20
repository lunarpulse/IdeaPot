// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Explicit, revocable grants. Content and lineage are copied from authoritative streams.
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DerivativeInput {
    Turn { answer: ContentRef },
    Material { material_id: Uuid, version: u64 },
}

impl CanonicalEncode for DerivativeInput {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Turn { answer } => {
                enc.field("kind", "Turn");
                enc.field("answer", answer);
            }
            Self::Material {
                material_id,
                version,
            } => {
                enc.field("kind", "Material");
                enc.field("material_id", material_id);
                enc.field("version", version);
            }
        }
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SharedItem {
    Material {
        material_id: Uuid,
    },
    Insight {
        session_id: Uuid,
        insight_id: Uuid,
        body: ContentRef,
    },
    Turn {
        session_id: Uuid,
        question: ContentRef,
        answer: ContentRef,
    },
    Summary {
        session_id: Uuid,
        summary_id: Uuid,
        output: ContentRef,
        inputs: Vec<DerivativeInput>,
    },
}

impl CanonicalEncode for SharedItem {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Material { material_id } => {
                enc.field("kind", "Material");
                enc.field("material_id", material_id);
            }
            Self::Insight {
                session_id,
                insight_id,
                body,
            } => {
                enc.field("kind", "Insight");
                enc.field("session_id", session_id);
                enc.field("insight_id", insight_id);
                enc.field("body", body);
            }
            Self::Turn {
                session_id,
                question,
                answer,
            } => {
                enc.field("kind", "Turn");
                enc.field("session_id", session_id);
                enc.field("question", question);
                enc.field("answer", answer);
            }
            Self::Summary {
                session_id,
                summary_id,
                output,
                inputs,
            } => {
                enc.field("kind", "Summary");
                enc.field("session_id", session_id);
                enc.field("summary_id", summary_id);
                enc.field("output", output);
                enc.field("inputs", inputs);
            }
        }
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemShared {
    pub schema_version: u32,
    pub share_id: Uuid,
    pub topic_id: Uuid,
    pub sharer: Uuid,
    pub recipients: Vec<Uuid>,
    pub item: SharedItem,
}
impl CanonicalEncode for ItemShared {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("item", &self.item);
        enc.field("recipients", &self.recipients);
        enc.field("schema_version", &self.schema_version);
        enc.field("share_id", &self.share_id);
        enc.field("sharer", &self.sharer);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareStopped {
    pub schema_version: u32,
    pub share_id: Uuid,
    pub topic_id: Uuid,
    pub stopped_by: Uuid,
}
impl CanonicalEncode for ShareStopped {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("schema_version", &self.schema_version);
        enc.field("share_id", &self.share_id);
        enc.field("stopped_by", &self.stopped_by);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareItems {
    pub share_id: Uuid,
    pub topic_id: Uuid,
    pub sharer: Uuid,
    pub recipients: Vec<Uuid>,
    pub item: SharedItem,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopSharing {
    pub share_id: Uuid,
    pub topic_id: Uuid,
    pub stopped_by: Uuid,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShareState {
    pub share: Option<ItemShared>,
    pub stopped: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharingError {
    AlreadyShared,
    NotShared,
    AlreadyStopped,
    NotSharer,
    InvalidRecipients,
    InvalidContentReference,
}
impl core::fmt::Display for SharingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::AlreadyShared => "share already exists",
            Self::NotShared => "share does not exist",
            Self::AlreadyStopped => "sharing already stopped",
            Self::NotSharer => "only the sharer can stop sharing",
            Self::InvalidRecipients => "sharing requires recipients other than the sharer",
            Self::InvalidContentReference => "sharing requires positive content versions",
        })
    }
}
impl std::error::Error for SharingError {}

pub fn decide_share(
    state: &ShareState,
    mut command: ShareItems,
) -> Result<ItemShared, SharingError> {
    if state.share.is_some() {
        return Err(SharingError::AlreadyShared);
    }
    command.recipients.sort_unstable();
    command.recipients.dedup();
    if command.recipients.is_empty() || command.recipients.contains(&command.sharer) {
        return Err(SharingError::InvalidRecipients);
    }
    let valid = match &command.item {
        SharedItem::Material { .. } => true,
        SharedItem::Insight { body, .. } => body.version > 0,
        SharedItem::Turn {
            question, answer, ..
        } => question.version > 0 && answer.version > 0,
        SharedItem::Summary { output, inputs, .. } => {
            output.version > 0
                && !inputs.is_empty()
                && inputs.iter().all(|input| match input {
                    DerivativeInput::Turn { answer } => answer.version > 0,
                    DerivativeInput::Material { version, .. } => *version > 0,
                })
        }
    };
    if !valid {
        return Err(SharingError::InvalidContentReference);
    }
    Ok(ItemShared {
        schema_version: 1,
        share_id: command.share_id,
        topic_id: command.topic_id,
        sharer: command.sharer,
        recipients: command.recipients,
        item: command.item,
    })
}

pub fn decide_stop(state: &ShareState, command: StopSharing) -> Result<ShareStopped, SharingError> {
    let share = state
        .share
        .as_ref()
        .filter(|share| share.share_id == command.share_id && share.topic_id == command.topic_id)
        .ok_or(SharingError::NotShared)?;
    if share.sharer != command.stopped_by {
        return Err(SharingError::NotSharer);
    }
    if state.stopped {
        return Err(SharingError::AlreadyStopped);
    }
    Ok(ShareStopped {
        schema_version: 1,
        share_id: command.share_id,
        topic_id: command.topic_id,
        stopped_by: command.stopped_by,
    })
}

pub fn evolve(state: &mut ShareState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::ItemShared(share) => {
            state.share = Some(share.clone());
            state.stopped = false;
        }
        crate::DomainEvent::ShareStopped(stopped)
            if state.share.as_ref().is_some_and(|share| {
                share.share_id == stopped.share_id && share.topic_id == stopped.topic_id
            }) =>
        {
            state.stopped = true;
        }
        _ => {}
    }
}
