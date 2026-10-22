// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Material registration owns its own stream; authorization precedes this decision.
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialAudience {
    TopicMembers,
    Registrant,
}

impl CanonicalEncode for MaterialAudience {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::TopicMembers => "TopicMembers",
            Self::Registrant => "Registrant",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialRegistered {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub title: ContentRef,
    pub body: ContentRef,
    pub original_location: Option<ContentRef>,
    pub source_revision: Option<ContentRef>,
    pub authored_at_micros: Option<i64>,
    pub audience: MaterialAudience,
    pub registered_by: Uuid,
}

impl CanonicalEncode for MaterialRegistered {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("audience", &self.audience);
        enc.field("authored_at_micros", &self.authored_at_micros);
        enc.field("body", &self.body);
        enc.field("material_id", &self.material_id);
        enc.field("original_location", &self.original_location);
        enc.field("registered_by", &self.registered_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("source_revision", &self.source_revision);
        enc.field("title", &self.title);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterMaterial {
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub title: ContentRef,
    pub body: ContentRef,
    pub original_location: Option<ContentRef>,
    pub source_revision: Option<ContentRef>,
    pub authored_at_micros: Option<i64>,
    pub audience: MaterialAudience,
    pub registered_by: Uuid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialState {
    pub material: Option<MaterialRegistered>,
    pub version: u64,
    pub body: Option<ContentRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceError {
    AlreadyRegistered,
    InvalidContentReference,
    NotRegistered,
    RevisionDenied,
    VersionMismatch,
}
impl core::fmt::Display for SourceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::AlreadyRegistered => "material already registered",
            Self::NotRegistered => "material not registered",
            Self::RevisionDenied => "only the registrant may revise a Topic members material",
            Self::VersionMismatch => "material version does not match",
            Self::InvalidContentReference => {
                "material content references require a positive version"
            }
        })
    }
}
impl std::error::Error for SourceError {}

pub fn decide(
    state: &MaterialState,
    command: RegisterMaterial,
) -> Result<MaterialRegistered, SourceError> {
    if state.material.is_some() {
        return Err(SourceError::AlreadyRegistered);
    }
    if command.title.version == 0
        || command.body.version == 0
        || command
            .original_location
            .as_ref()
            .is_some_and(|r| r.version == 0)
        || command
            .source_revision
            .as_ref()
            .is_some_and(|r| r.version == 0)
    {
        return Err(SourceError::InvalidContentReference);
    }
    Ok(MaterialRegistered {
        schema_version: 1,
        material_id: command.material_id,
        topic_id: command.topic_id,
        title: command.title,
        body: command.body,
        original_location: command.original_location,
        source_revision: command.source_revision,
        authored_at_micros: command.authored_at_micros,
        audience: command.audience,
        registered_by: command.registered_by,
    })
}

pub fn evolve(state: &mut MaterialState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::MaterialRegistered(material) => {
            state.material = Some(material.clone());
            state.version = 1;
            state.body = Some(material.body.clone());
        }
        crate::DomainEvent::MaterialRevised(revision)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == revision.material_id && m.topic_id == revision.topic_id
            }) =>
        {
            state.version = revision.version;
            state.body = Some(revision.body.clone());
        }
        _ => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialRevised {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub version: u64,
    pub body: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}

impl CanonicalEncode for MaterialRevised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("body", &self.body);
        enc.field("material_id", &self.material_id);
        enc.field("reason", &self.reason);
        enc.field("revised_by", &self.revised_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviseMaterial {
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub version: u64,
    pub body: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
}

pub fn decide_revise_material(
    state: &MaterialState,
    command: ReviseMaterial,
) -> Result<MaterialRevised, SourceError> {
    let material = state.material.as_ref().ok_or(SourceError::NotRegistered)?;
    if material.material_id != command.material_id || material.topic_id != command.topic_id {
        return Err(SourceError::NotRegistered);
    }
    if material.registered_by != command.revised_by
        || material.audience != MaterialAudience::TopicMembers
    {
        return Err(SourceError::RevisionDenied);
    }
    let version = state
        .version
        .checked_add(1)
        .ok_or(SourceError::VersionMismatch)?;
    if command.version != state.version || command.version == 0 {
        return Err(SourceError::VersionMismatch);
    }
    if command.body.version == 0 || command.reason.version == 0 {
        return Err(SourceError::InvalidContentReference);
    }
    Ok(MaterialRevised {
        schema_version: 1,
        material_id: command.material_id,
        topic_id: command.topic_id,
        version,
        body: command.body,
        reason: command.reason,
        revised_by: command.revised_by,
    })
}
