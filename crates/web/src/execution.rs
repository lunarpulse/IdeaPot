// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Executions: the server functions of the executions read and its three
//! commands, and the names of the fields the server's sentences are tied to.
//! The impact area's executions section is [`crate::execution_records`]; the
//! four forms, on the shared form behaviour and the topic frame's state, are
//! [`crate::impact_forms`].
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::execution::*;
use ideapot_wire::ChangeKind;

/// Only these change the judges, the current official version or the executions.
pub(crate) const EXECUTION_KINDS: &[ChangeKind] = &[
    ChangeKind::Execution,
    ChangeKind::Topic,
    ChangeKind::Agreement,
];

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ExecutionService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ExecutionService::new(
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
async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = principal().await?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn reversibility(value: ReversibilityWire) -> ideapot_application::Reversibility {
    match value {
        ReversibilityWire::Reversible => ideapot_application::Reversibility::Reversible,
        ReversibilityWire::Irreversible => ideapot_application::Reversibility::Irreversible,
        ReversibilityWire::Unclassified => ideapot_application::Reversibility::Unclassified,
    }
}

#[cfg(feature = "server")]
fn judgment(value: ExecutionJudgmentWire) -> ideapot_application::ExecutionJudgment {
    match value {
        ExecutionJudgmentWire::Maintain => ideapot_application::ExecutionJudgment::Maintain,
        ExecutionJudgmentWire::Restrict => ideapot_application::ExecutionJudgment::Restrict,
        ExecutionJudgmentWire::Stop => ideapot_application::ExecutionJudgment::Stop,
        ExecutionJudgmentWire::Resume => ideapot_application::ExecutionJudgment::Resume,
    }
}

#[cfg(feature = "server")]
fn judgment_wire(value: ideapot_application::ExecutionJudgment) -> ExecutionJudgmentWire {
    match value {
        ideapot_application::ExecutionJudgment::Maintain => ExecutionJudgmentWire::Maintain,
        ideapot_application::ExecutionJudgment::Restrict => ExecutionJudgmentWire::Restrict,
        ideapot_application::ExecutionJudgment::Stop => ExecutionJudgmentWire::Stop,
        ideapot_application::ExecutionJudgment::Resume => ExecutionJudgmentWire::Resume,
    }
}

#[cfg(feature = "server")]
fn result_wire(receipt: ideapot_application::ExecutionReceipt) -> ExecutionResultWire {
    ExecutionResultWire {
        number: receipt.number,
        version: receipt.version,
        held: receipt.held.map(judgment_wire),
        cursor: receipt.cursor,
    }
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_executions(topic_id: String) -> Result<ExecutionsWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

#[server]
pub async fn read_executions_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ExecutionsWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn register_execution(
    request: RegisterExecutionWire,
) -> Result<ExecutionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::register_execution(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RegisterExecutionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            official_version: request.official_version,
            name: request.name,
            description: request.description,
            assignee: request.assignee,
            reversibility: reversibility(request.reversibility),
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

#[server]
pub async fn record_execution_progress(
    request: RecordExecutionProgressWire,
) -> Result<ExecutionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::record_execution_progress(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordExecutionProgressRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            number: request.number,
            version: request.version,
            note: request.note,
            completes: request.completes,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

#[server]
pub async fn state_execution_judgment(
    request: StateExecutionJudgmentWire,
) -> Result<ExecutionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::state_execution_judgment(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::StateExecutionJudgmentRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            number: request.number,
            version: request.version,
            judgment: judgment(request.judgment),
            reason: request.reason,
            conditions: request.conditions,
            review_condition: request.review_condition,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

/// The field names `SERVER_FIELD_ERRORS` ties the execution rules to (the
/// controls' labels are the catalog's). The reason of a judgment and its
/// radio group have names of their own, so a sentence about another form's
/// reason or judgment is never tied to them.
pub(crate) const NAME: &str = "Execution name";
pub(crate) const DESCRIPTION: &str = "Description";
pub(crate) const ASSIGNEE: &str = "Assignee";
pub(crate) const REVERSIBILITY: &str = "Reversibility";
pub(crate) const PROGRESS_NOTE: &str = "Progress note";
pub(crate) const COMPLETION_NOTE: &str = "Completion note";
pub(crate) const JUDGMENT: &str = "Judgment";
pub(crate) const REASON: &str = "Reason for an execution judgment";
pub(crate) const CONDITIONS: &str = "Risk and conditions";
pub(crate) const REVIEW_CONDITION: &str = "Review condition";
