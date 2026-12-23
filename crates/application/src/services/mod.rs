// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application-layer services — imperative shell around the pure domain core.

pub mod access;
pub mod agreement;
pub mod ai_impact;
pub mod ai_session;
pub mod anchoring;
pub mod answer_receipt;
pub mod artifact_generated;
pub mod artifact_handler;
pub mod attachments;
pub mod attention;
pub mod authorization_filter;
pub mod automatic_questions;
pub mod automation_policy;
pub mod blob_binding;
pub mod blob_erasure;
pub mod breadth_depth;
pub mod claim_drafts;
pub mod client_relay;
pub mod command_handler;
pub mod comment_handler;
pub mod concept;
pub mod connector;
pub mod connector_lineage;
pub mod connector_scope;
pub mod content_erasure;
pub mod context_assembler;
mod context_change;
mod context_reason;
pub mod data_processing;
pub mod deletion_completion;
pub mod deletion_progress;
pub mod deletion_targets;
pub mod delivery;
pub mod execution;
pub(crate) mod existing_evidence;
pub mod expert_exchange;
pub mod expert_request;
pub mod expert_request_delivery;
pub mod expert_suggestion;
pub mod impact;
pub mod key_questions;
mod material_deletion;
pub(crate) mod model_admission;
mod observe;
pub mod official;
pub mod premise;
pub mod presence;
pub mod reconsideration;
pub(crate) mod refusal;
pub mod reuse_candidates;
pub mod round_opening;
pub mod scope_objection;
pub mod sharing;
pub mod sharing_policy;
pub(crate) mod topic_command;
pub mod topic_membership;
pub mod topic_opening;
pub mod understanding;
pub mod wording_clarification;
pub mod workbench;

use crate::{AccessReadPort, AccessService, ContentRef, ContentStorePort, Uuid};
use std::sync::Arc;
use workbench::WorkbenchError;

/// Why a one-line user input was refused.
pub(super) enum LineProblem {
    Empty,
    Control,
    TooLong,
}

/// Trims one line of user input and checks it is non-empty, free of control
/// characters and at most `max_chars` characters, in that order.
pub(super) fn one_line(text: &str, max_chars: usize) -> Result<&str, LineProblem> {
    let text = text.trim();
    if text.is_empty() {
        return Err(LineProblem::Empty);
    }
    if text.chars().any(char::is_control) {
        return Err(LineProblem::Control);
    }
    if text.chars().count() > max_chars {
        return Err(LineProblem::TooLong);
    }
    Ok(text)
}

/// Trims a multi-line block of user input and checks it is non-empty, free of
/// control characters other than `\n` and at most `max_chars` characters, in
/// that order.
pub(super) fn text_block(text: &str, max_chars: usize) -> Result<&str, LineProblem> {
    let text = text.trim();
    if text.is_empty() {
        return Err(LineProblem::Empty);
    }
    if text
        .chars()
        .any(|character| character.is_control() && character != '\n')
    {
        return Err(LineProblem::Control);
    }
    if text.chars().count() > max_chars {
        return Err(LineProblem::TooLong);
    }
    Ok(text)
}

/// Longest proposed question or misunderstanding, in characters.
const MAX_PROPOSAL_CHARS: usize = 300;

/// Single-line, trimmed text of 1..=300 characters. Line breaks and tabs from
/// the model become spaces; any other control character is rejected.
pub(super) fn proposal_text(text: &str) -> Option<String> {
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return None;
    }
    let text: String = text
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let length = text.chars().count();
    (1..=MAX_PROPOSAL_CHARS).contains(&length).then_some(text)
}

/// The body a stored reference names; a missing one is a storage fault and
/// fails the whole read, never an empty text.
pub(super) async fn body(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<String, WorkbenchError> {
    content
        .get(reference)
        .await?
        .ok_or(WorkbenchError::Unavailable)
}

/// [`body`] of a reference a record may not have; no reference is `None`.
pub(super) async fn optional_body(
    content: &dyn ContentStorePort,
    reference: Option<&ContentRef>,
) -> Result<Option<String>, WorkbenchError> {
    match reference {
        Some(reference) => Ok(Some(body(content, reference).await?)),
        None => Ok(None),
    }
}

/// The body a reference names; a missing one is `None` (the caller treats the
/// item as unavailable), a port failure is a failed read.
pub(super) async fn body_if_present(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<Option<String>, WorkbenchError> {
    Ok(content.get(reference).await?)
}

/// Name shown for anyone who is no longer a topic member; never their id.
const FORMER_MEMBER: &str = "a former member";

/// A person's handle while they are a current topic member with a known
/// handle, otherwise `a former member`; never their id.
pub(super) fn member_name(snapshot: &crate::WorkbenchSnapshot, member: crate::Uuid) -> String {
    snapshot
        .handles
        .get(&member)
        .filter(|_| snapshot.access.facts.members.contains(&member))
        .cloned()
        .unwrap_or_else(|| FORMER_MEMBER.into())
}

/// The final access recheck before a read returns, after every body is
/// hydrated: a viewer removed from the topic during the read is `NotFound`,
/// and a topic that advanced past `topic_version` is a `Conflict`.
pub(super) async fn recheck_topic_access(
    access: &Arc<dyn AccessReadPort>,
    viewer: Uuid,
    topic_id: Uuid,
    topic_version: u64,
) -> Result<(), WorkbenchError> {
    let recheck = AccessService::new(access.clone())
        .topic_access(viewer, topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !recheck.allowed {
        return Err(WorkbenchError::NotFound);
    }
    if recheck.topic_version != topic_version {
        return Err(WorkbenchError::Conflict);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::proposal_text;

    #[test]
    fn proposal_text_rejects_disallowed_controls_before_trimming() {
        for control in ['\u{000b}', '\u{000c}', '\u{0085}'] {
            for text in [
                format!("{control}May narrow scope"),
                format!("May narrow scope{control}"),
                format!("{control}May narrow scope{control}"),
            ] {
                assert_eq!(proposal_text(&text), None, "{text:?}");
            }
        }
        assert_eq!(
            proposal_text("\t\r\n May\tnarrow\r\nscope \n\r\t"),
            Some("May narrow  scope".into())
        );
    }
}
