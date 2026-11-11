// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The prelude shared by the topic-scoped commands (officialization,
//! executions, reconsideration, participation-scope objections and the client
//! relay): the person check, input refusals, length-prefixed digest fields,
//! the idempotency key and the command guard with the one member snapshot the
//! command is judged on, and the one ports bundle they share.
use super::workbench::WorkbenchError;
use super::{one_line, text_block, LineProblem};
use crate::{
    AccessReadPort, AccessService, ActorKind, ClockPort, CommandExecutionGuard, CommitPort, IdPort,
    IdempotencyKey, Principal, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};

/// The ports a topic-scoped command (officialization, executions,
/// reconsideration, participation-scope objections, the client relay)
/// reads and commits through.
#[derive(Clone, Copy)]
pub struct TopicCommandPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

pub(super) fn invalid(message: &str) -> WorkbenchError {
    WorkbenchError::Invalid(message.into())
}

pub(super) fn line_problem_error(found: LineProblem, messages: [&str; 3]) -> WorkbenchError {
    invalid(match found {
        LineProblem::Empty => messages[0],
        LineProblem::Control => messages[1],
        LineProblem::TooLong => messages[2],
    })
}

/// A one-line input checked for control characters in what was typed, before
/// it is trimmed, then trimmed and bounded to 1 to `max` characters; each
/// refusal has its own sentence in `messages`.
pub(super) fn raw_line<'t>(
    text: &'t str,
    max: usize,
    messages: [&str; 3],
) -> Result<&'t str, WorkbenchError> {
    if ideapot_wire::client_text_has_controls(text, false) {
        return Err(line_problem_error(LineProblem::Control, messages));
    }
    one_line(text, max).map_err(|found| line_problem_error(found, messages))
}

/// A multi-line input (line feeds are allowed) checked like [`raw_line`].
pub(super) fn raw_block<'t>(
    text: &'t str,
    max: usize,
    messages: [&str; 3],
) -> Result<&'t str, WorkbenchError> {
    if ideapot_wire::client_text_has_controls(text, true) {
        return Err(line_problem_error(LineProblem::Control, messages));
    }
    text_block(text, max).map_err(|found| line_problem_error(found, messages))
}

/// Byte length (u64 big-endian) followed by the UTF-8 bytes.
pub(super) fn length_prefixed(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

/// The person behind a command: an unparsable id is `not found`, and anyone
/// but a person is refused before any read or guard.
pub(super) fn person(principal: &Principal, not_human: &str) -> Result<Uuid, WorkbenchError> {
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    if principal.actor.kind != ActorKind::Human {
        return Err(invalid(not_human));
    }
    Ok(principal_id)
}

pub(super) fn topic_command_key(
    principal_id: Uuid,
    command_type: &str,
    topic_id: Uuid,
    command_id: Uuid,
) -> IdempotencyKey {
    IdempotencyKey {
        principal_id,
        command_type: command_type.into(),
        scope_marker: topic_id.to_string(),
        key: command_id,
    }
}

/// The command guard and the one snapshot the command is judged on. A
/// non-member and a missing topic are both `not found`.
pub(super) async fn member_snapshot(
    commit: &dyn CommitPort,
    reads: &dyn WorkbenchReadPort,
    key: &IdempotencyKey,
    topic_id: Uuid,
    principal_id: Uuid,
) -> Result<(Box<dyn CommandExecutionGuard>, WorkbenchSnapshot), WorkbenchError> {
    let guard = commit.acquire_command_guard(key).await?;
    let snapshot = reads
        .workbench_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot.access).allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    Ok((guard, snapshot))
}
