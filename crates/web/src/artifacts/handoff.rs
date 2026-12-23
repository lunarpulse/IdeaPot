// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 external handoff: the server functions, the change kinds its read
//! follows, the field names its refusals are tied to and its address. The
//! screen is the topic frame's (`handoff_area`, the artifacts area's second
//! screen), its state is the frame's (`handoff_forms`); the modules below
//! hold the requests' retained state and the pure judgments it words:
//! `attempt` (one recording command until the server settles it, and the
//! app layout's [`attempt::HandoffCommands`] that outlive a move to another topic),
//! `export`, `records`, `compare` and `redelivery`.
//!
//! A preview is a read: nothing is recorded, and a lost response is answered
//! by previewing again. Exporting the shown preview and stating a delivery
//! are the two recording commands; each keeps its exact retained request
//! until the server settles it. Items are named by their public handles and
//! versions only.
pub(crate) mod attempt;
pub(crate) mod compare;
pub(crate) mod export;
pub(crate) mod records;
pub(crate) mod redelivery;

pub(crate) use attempt::use_handoff_commands_provider;
use dioxus::prelude::*;
#[cfg(any(feature = "server", test))]
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;
use ideapot_wire::{ChangeKind, ChangeNotificationWire};

/// `Topic` moves the topic version and removes members; `Agreement` changes
/// the official record and its reconsiderations; `Claim`, `Material`,
/// `Share` and `ClientRelay` change the inputs and what every member can
/// see; `Artifact` changes the drafts; `Concept` changes concepts, meanings
/// and relations. A change of one of them marks a shown preview stale.
pub(crate) const HANDOFF_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Agreement,
    ChangeKind::Claim,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
    ChangeKind::Concept,
];

/// What the candidate and record read is read again for: everything that
/// can change a candidate (`HANDOFF_KINDS`) and `Delivery`, which changes
/// only the records. A delivery never marks a preview stale.
pub(crate) const REFRESH_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Agreement,
    ChangeKind::Claim,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
    ChangeKind::Concept,
    ChangeKind::Delivery,
];

/// The handoff records of a topic; an attention link opens one record
/// (`handoff-record-{n}`) of it.
pub(crate) fn handoff_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/handoff")
}

/// A notification of this topic of one of `kinds`.
pub(crate) fn relevant(
    notification: &ChangeNotificationWire,
    topic_id: &str,
    kinds: &[ChangeKind],
) -> bool {
    notification
        .topic_id
        .is_some_and(|id| id.to_string() == topic_id)
        && kinds.contains(&notification.kind)
}

/// Whether `code` is one of the refusals the choice of a handoff ties to its
/// target, purpose or items: an export refused for them is refused in the same
/// words.
pub(crate) fn preview_refusal(code: ideapot_wire::MessageCodeWire) -> bool {
    use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
    matches!(code, C::HandoffSelectionChanged | C::HandoffTooLarge)
        || matches!(
            code.field(),
            Some(F::HandoffTarget | F::HandoffPurpose | F::HandoffItems)
        )
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::HandoffService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::HandoffService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(crate::refusal::unavailable)?,
        state
            .topic_access
            .clone()
            .ok_or_else(crate::refusal::unavailable)?,
        state
            .topic_content
            .clone()
            .ok_or_else(crate::refusal::unavailable)?,
        state.clock_port.clone(),
    ))
}

/// Unreflected candidate read for server tests.
#[cfg(feature = "server")]
pub async fn read_handoff_candidates(
    topic_id: String,
) -> Result<HandoffCandidatesWire, ServerFnError> {
    let viewer = crate::artifacts::viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    service()?
        .candidates_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(crate::refusal::failed)
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_handoff_candidates_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<HandoffCandidatesWire>, ServerFnError> {
    let viewer = crate::artifacts::viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    let (value, position) = service()?
        .candidates_reflected(viewer, topic)
        .await
        .map_err(crate::refusal::failed)?;
    crate::live_updates::reflected(value, position, minimum)
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording. Records nothing.
#[server]
pub async fn preview_handoff(
    request: HandoffPreviewRequestWire,
) -> Result<HandoffPreviewWire, ServerFnError> {
    let viewer = crate::artifacts::viewer().await?;
    service()?
        .preview(viewer, request)
        .await
        .map_err(crate::refusal::failed)
}

#[cfg(feature = "server")]
fn handoff_ports() -> Result<ideapot_application::HandoffPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::HandoffPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        access: state
            .topic_access
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        content: state
            .topic_content
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// Records an export of the previewed bundle and returns its bytes. A
/// missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn export_handoff(
    request: HandoffExportRequestWire,
) -> Result<HandoffExportReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let receipt = ideapot_application::export_handoff(
        &handoff_ports()?,
        &principal,
        ideapot_application::ExportHandoffRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            target: request.target,
            purpose: request.purpose,
            items: request.items,
            bundle_sha256: request.bundle_sha256,
            redelivers: request.redelivers,
        },
    )
    .await
    .map_err(crate::refusal::failed)?;
    Ok(HandoffExportReceiptWire {
        export: receipt.export,
        bundle_sha256: receipt.bundle_sha256,
        bundle_json: receipt.bundle_json,
        cursor: receipt.cursor,
    })
}

/// Records a member's statement that an exported file was delivered. A
/// missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn confirm_handoff_delivery(
    request: HandoffDeliveryRequestWire,
) -> Result<HandoffDeliveryReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let receipt = ideapot_application::confirm_handoff_delivery(
        &handoff_ports()?,
        &principal,
        ideapot_application::ConfirmHandoffDeliveryRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            export: request.export,
            delivered_on_micros: request.delivered_on_micros,
            acknowledged: request.acknowledged,
        },
    )
    .await
    .map_err(crate::refusal::failed)?;
    Ok(HandoffDeliveryReceiptWire {
        delivery: receipt.delivery,
        cursor: receipt.cursor,
    })
}

#[cfg(test)]
mod delivery_tests;
#[cfg(test)]
mod redelivery_tests;
#[cfg(test)]
mod tests;
