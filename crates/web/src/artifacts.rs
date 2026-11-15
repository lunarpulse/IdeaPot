// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 artifacts: the server functions of the PRD, UX, Architecture, Epic
//! and Story drafts a topic member generates from the topic's current
//! official content, the kinds that wake their read, the field name the
//! server's kind refusals are tied to, and their addresses and anchors. The
//! screen is [`crate::artifact_panel`], its generation, update and
//! official-mark forms [`crate::artifact_forms`]. A draft is identified by
//! its kind and its number: the numbers count per kind, so every id and
//! anchor below carries the kind.
use dioxus::prelude::*;
#[cfg(any(feature = "server", test))]
use ideapot_kernel::Uuid;
use ideapot_wire::artifact::*;
use ideapot_wire::ChangeKind;

pub mod handoff;
#[cfg(feature = "server")]
pub use handoff::read_handoff_candidates;
pub use handoff::{preview_handoff, read_handoff_candidates_reflected};

/// `Topic` renames a removed member, moves the topic version the form
/// declares and carries invariant revisions; `Agreement` changes the
/// official content and its reconsiderations; `Claim` and `Material` change
/// the inputs a draft's sources are judged by; `Share` changes which of them
/// every member can see; `ClientRelay` records the client statement
/// corrections and supersessions a draft's cited statements are judged by;
/// `Concept` records the meaning corrections whose recorded changes mark a
/// draft's parts `Review needed`; `Artifact` changes the drafts.
pub(crate) const WAKE_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Agreement,
    ChangeKind::Claim,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Concept,
    ChangeKind::Artifact,
];

/// The field name `SERVER_FIELD_ERRORS` ties the generation's kind rules to
/// (a key, never drawn: the control's label is the catalog's).
pub(crate) const DRAFT_KIND: &str = "Draft kind";

#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ArtifactService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ArtifactService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.clock_port.clone(),
    ))
}

#[cfg(feature = "server")]
fn ports() -> Result<ideapot_application::ArtifactPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ArtifactPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        content: state
            .topic_content
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn generate_artifact(
    request: GenerateArtifactWire,
) -> Result<GenerateArtifactResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let receipt = ideapot_application::generate_artifact(
        &ports()?,
        &principal,
        ideapot_application::GenerateArtifactRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            kind: request.kind,
            topic_version: request.topic_version,
            official_version: request.official_version,
            generated_version: request.generated_version,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(GenerateArtifactResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    })
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn update_artifact(
    request: UpdateArtifactWire,
) -> Result<UpdateArtifactResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let receipt = ideapot_application::update_artifact(
        &ports()?,
        &principal,
        ideapot_application::UpdateArtifactRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            kind: request.kind,
            base_version: request.base_version,
            topic_version: request.topic_version,
            official_version: request.official_version,
            generated_version: request.generated_version,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(UpdateArtifactResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    })
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn mark_artifact(
    request: MarkArtifactWire,
) -> Result<MarkArtifactResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let receipt = ideapot_application::mark_artifact_official(
        &ports()?,
        &principal,
        ideapot_application::MarkArtifactRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            kind: request.kind,
            version: request.version,
            topic_version: request.topic_version,
            official_version: request.official_version,
            generated_version: request.generated_version,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(MarkArtifactResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    })
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_artifacts(topic_id: String) -> Result<ArtifactsWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_artifacts_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ArtifactsWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

/// The generated artifacts of a topic (S-10); an attention link opens one
/// draft of it.
pub(crate) fn artifacts_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/artifacts")
}

/// The stable fragment of a draft: its number, led by its kind for every kind
/// but the PRD, whose earlier links `#artifact-draft-{n}` keep working.
pub(crate) fn draft_slug(kind: &str, version: u64) -> String {
    if kind == "PRD" {
        version.to_string()
    } else {
        format!("{}-{version}", kind.to_ascii_lowercase())
    }
}

/// The element id and link anchor of a draft.
pub(crate) fn draft_id(kind: &str, version: u64) -> String {
    format!("artifact-draft-{}", draft_slug(kind, version))
}

/// A stable id fragment of a part: its heading in lower-case words, or
/// `undetermined`.
pub(crate) fn part_slug(part: Option<&str>) -> String {
    part.map_or_else(
        || "undetermined".to_owned(),
        |heading| {
            heading
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>()
                .join("-")
        },
    )
}

#[cfg(test)]
pub(crate) mod tests;
