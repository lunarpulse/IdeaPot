// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application-layer services — imperative shell around the pure domain core.

pub mod access;
pub mod agreement;
pub mod ai_impact;
pub mod ai_session;
pub mod anchoring;
pub mod artifact_handler;
pub mod attachments;
pub mod attention;
pub mod authorization_filter;
pub mod breadth_depth;
pub mod command_handler;
pub mod comment_handler;
pub mod context_assembler;
mod context_reason;
pub mod execution;
pub mod expert_exchange;
pub mod expert_request;
pub mod expert_request_delivery;
pub mod impact;
pub mod key_questions;
mod observe;
pub mod official;
pub mod premise;
pub mod presence;
pub mod reconsideration;
pub mod reuse_candidates;
pub mod round_opening;
pub mod scope_objection;
pub mod sharing;
pub mod sharing_policy;
pub mod topic_membership;
pub mod topic_opening;
pub mod understanding;
pub mod wording_clarification;
pub mod workbench;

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
