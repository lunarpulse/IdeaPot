// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Participation-scope objections: the two commands' server functions, where
//! the impact area's participation scope section is, and the names of the
//! fields the server's sentences are tied to. The section that shows the
//! scope is [`crate::participation_scope`]; the two forms, on the shared form
//! behaviour and the topic frame's state, are [`crate::impact_forms`].
//!
//! An objection is accepted or rejected only when the topic owner, the
//! objector and every related member state the same judgment; otherwise the
//! participation scope does not change.
use dioxus::prelude::*;
use ideapot_wire::scope_objection::*;

#[cfg(feature = "server")]
async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn result_wire(receipt: ideapot_application::ScopeObjectionReceipt) -> ScopeObjectionResultWire {
    ScopeObjectionResultWire {
        objection: receipt.objection,
        version: receipt.version,
        outcome: receipt.outcome.map(|outcome| match outcome {
            ideapot_application::ScopeOutcome::Accepted => ScopeOutcomeWire::Accepted,
            ideapot_application::ScopeOutcome::Rejected => ScopeOutcomeWire::Rejected,
        }),
        cursor: receipt.cursor,
    }
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn raise_scope_objection(
    request: RaiseScopeObjectionWire,
) -> Result<ScopeObjectionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::raise_scope_objection(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RaiseScopeObjectionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            impact: request.impact,
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn judge_scope_objection(
    request: JudgeScopeObjectionWire,
) -> Result<ScopeObjectionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::judge_scope_objection(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::JudgeScopeObjectionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            objection: request.objection,
            version: request.version,
            judgment: match request.judgment {
                ScopeJudgmentWire::Accept => ideapot_application::ScopeJudgment::Accept,
                ScopeJudgmentWire::Reject => ideapot_application::ScopeJudgment::Reject,
            },
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

// ── Wording ────────────────────────────────────────────────────────────────

/// Where the S-02 link goes.
pub(crate) fn scope_href(topic_id: impl std::fmt::Display) -> String {
    format!("{}#impact-scope", crate::impact::impact_href(topic_id))
}

/// The field names `SERVER_FIELD_ERRORS` ties the objection rules to (the
/// controls' labels are the catalog's, the same English words). The radio
/// group of a judgment has a name of its own, so a sentence about another
/// form's judgment is never tied to it.
pub(crate) const IMPACT: &str = "How the decision affects you";
pub(crate) const REASON: &str = "Why you should take part";
pub(crate) const JUDGMENT: &str = "Judgment on a participation objection";
pub(crate) const JUDGE_REASON: &str = "Reason for your judgment";
