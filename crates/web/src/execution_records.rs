// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The executions section of the impact area: work the team records and the
//! joint judgments on it, said apart from agreement and official content.
//!
//! The executions read is the frame's (`TopicFrameState.executions`): it
//! starts with the impact read the first time the impact screen opens and
//! then lives with the frame, so a refusal is the frame's one refusal screen
//! and a failed refresh keeps the last read under the header's "not current"
//! line. Each record is `li#execution-{n}` (`tabindex=-1`), named by its
//! public number only. The four commands' forms ([`crate::impact_forms`])
//! stand in their places on the topic frame's state: the registration after
//! the records, the progress and completion notes and a judgment at the end
//! of their execution.
use std::rc::Rc;

use crate::context_header::TopicContext;
use crate::controls::{ActionControl, ActionKind, DetailDisclosure, FeedbackMessage, Tone};
use crate::form::LandingReads;
use crate::i18n::{use_text, Msg, Text};
use crate::impact_forms::{
    execution_reads, ExecutionJudgmentForm, ProgressForm, RegisterExecutionForm,
};
use crate::topic_frame::{use_hydrated, TopicFrameState};
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::execution::*;

// ── Wording ────────────────────────────────────────────────────────────────

/// A judgment's name.
pub(crate) fn kind(judgment: ExecutionJudgmentWire) -> Msg {
    match judgment {
        ExecutionJudgmentWire::Maintain => Msg::JudgmentMaintain,
        ExecutionJudgmentWire::Restrict => Msg::JudgmentRestrict,
        ExecutionJudgmentWire::Stop => Msg::JudgmentStop,
        ExecutionJudgmentWire::Resume => Msg::JudgmentResume,
    }
}

/// The radio value of a judgment; the same snake_case string as on the wire.
pub(crate) fn judgment_value(judgment: ExecutionJudgmentWire) -> &'static str {
    match judgment {
        ExecutionJudgmentWire::Maintain => "maintain",
        ExecutionJudgmentWire::Restrict => "restrict",
        ExecutionJudgmentWire::Stop => "stop",
        ExecutionJudgmentWire::Resume => "resume",
    }
}

pub(crate) fn state_attr(state: ExecutionStateWire) -> &'static str {
    match state {
        ExecutionStateWire::NotJudged => "not_judged",
        ExecutionStateWire::Maintained => "maintained",
        ExecutionStateWire::Restricted => "restricted",
        ExecutionStateWire::Stopped => "stopped",
        ExecutionStateWire::Resumed => "resumed",
        ExecutionStateWire::Halted => "halted",
    }
}

pub(crate) fn state_text(state: ExecutionStateWire) -> Msg {
    match state {
        ExecutionStateWire::NotJudged => Msg::ExecutionStateNotJudged,
        ExecutionStateWire::Maintained => Msg::ExecutionStateMaintained,
        ExecutionStateWire::Restricted => Msg::ExecutionStateRestricted,
        ExecutionStateWire::Stopped => Msg::ExecutionStateStopped,
        ExecutionStateWire::Resumed => Msg::ExecutionStateResumed,
        ExecutionStateWire::Halted => Msg::ExecutionStateHalted,
    }
}

/// Whether the execution's state refuses progress and completion.
pub(crate) fn refuses_progress(state: ExecutionStateWire) -> bool {
    matches!(
        state,
        ExecutionStateWire::Stopped | ExecutionStateWire::Halted
    )
}

fn request_attr(effect: JudgmentRequestEffectWire) -> &'static str {
    match effect {
        JudgmentRequestEffectWire::Halted => "halted",
        JudgmentRequestEffectWire::JudgmentNeeded => "judgment_needed",
    }
}

/// The open judgment request of an execution that is not completed.
pub(crate) fn open_request(execution: &ExecutionWire) -> Option<ExecutionJudgmentRequestWire> {
    execution.judgment_request.filter(|_| !execution.completed)
}

fn request_text(request: &ExecutionJudgmentRequestWire) -> Msg {
    let ExecutionJudgmentRequestWire {
        reconsideration,
        official_version,
        topic_version,
        ..
    } = *request;
    match (request.effect, request.reconsideration_open) {
        (JudgmentRequestEffectWire::Halted, true) => Msg::ExecutionRequestHaltedOpen {
            topic_version,
            official_version,
            reconsideration,
        },
        (JudgmentRequestEffectWire::Halted, false) => Msg::ExecutionRequestHaltedClosed {
            topic_version,
            official_version,
            reconsideration,
        },
        (JudgmentRequestEffectWire::JudgmentNeeded, true) => Msg::ExecutionRequestNeededOpen {
            topic_version,
            official_version,
            reconsideration,
        },
        (JudgmentRequestEffectWire::JudgmentNeeded, false) => Msg::ExecutionRequestNeededClosed {
            topic_version,
            official_version,
            reconsideration,
        },
    }
}

pub(crate) fn reversibility_text(reversibility: ReversibilityWire) -> Msg {
    match reversibility {
        ReversibilityWire::Reversible => Msg::Reversible,
        ReversibilityWire::Irreversible => Msg::Irreversible,
        ReversibilityWire::Unclassified => Msg::UnclassifiedTreatedIrreversible,
    }
}

fn link_text(linked: u64, current: Option<u64>) -> Msg {
    match current {
        Some(current) if current != linked => Msg::LinkedToOfficialNotCurrent { linked, current },
        _ => Msg::LinkedToOfficial { linked },
    }
}

fn progress_status(execution: &ExecutionWire) -> Msg {
    if execution.completed {
        Msg::ProgressCompleted
    } else if execution.progress.is_empty() {
        Msg::ProgressNotStarted
    } else {
        Msg::ProgressInProgress
    }
}

fn progress_line(progress: &ExecutionProgressWire, t: &crate::i18n::Text) -> Msg {
    let (by, at, note) = (
        progress.recorded_by.clone(),
        utc(progress.recorded_at_micros, t),
        progress.note.clone(),
    );
    if progress.completes {
        Msg::ProgressCompletedLine { by, at, note }
    } else {
        Msg::ProgressLine { by, at, note }
    }
}

fn statement_detail(t: Text, statement: &JudgeStatementWire) -> String {
    let conditions = match &statement.conditions {
        Some(conditions) => conditions.clone(),
        None => t.get(Msg::NoneStated).into_owned(),
    };
    t.get(Msg::JudgeStatementDetail {
        reason: statement.reason.clone(),
        conditions,
        review: statement.review_condition.clone(),
    })
    .into_owned()
}

pub(crate) fn judge_line(t: Text, judge: &RequiredJudgeWire) -> String {
    let role = match (judge.owner, judge.related) {
        (true, true) => format!(
            "{}, {}",
            t.get(Msg::RoleTopicOwner),
            t.get(Msg::RoleRelatedMember)
        ),
        (true, false) => t.get(Msg::RoleTopicOwner).into_owned(),
        (false, _) => t.get(Msg::RoleRelatedMember).into_owned(),
    };
    let handle = judge.handle.clone();
    let line = match &judge.statement {
        Some(statement) => Msg::JudgeLineStated {
            handle,
            role,
            kind: t.get(kind(statement.judgment)).into_owned(),
            detail: statement_detail(t, statement),
        },
        None => Msg::JudgeLineNotStated { handle, role },
    };
    t.get(line).into_owned()
}

/// The current round's line; absent when nobody stated in this round and a
/// judgment already holds (the holding judgment says it all).
fn judgment_line(execution: &ExecutionWire) -> Option<Msg> {
    match execution.round_status {
        RoundStatusWire::NotStated if execution.held.is_empty() => Some(Msg::NoJudgmentRecorded),
        RoundStatusWire::NotStated => None,
        RoundStatusWire::Pending => Some(match execution.pending_reason {
            Some(PendingReasonWire::Differ) => Msg::RoundPendingDiffer,
            Some(PendingReasonWire::OwnerNotMember) => Msg::RoundPendingOwnerNotMember,
            Some(PendingReasonWire::TooFewJudges) => Msg::RoundPendingTooFew,
            Some(PendingReasonWire::JudgesChanged) => Msg::RoundPendingJudgesChanged,
            Some(PendingReasonWire::Missing) | None => Msg::RoundPendingMissing {
                stated: execution
                    .judges
                    .iter()
                    .filter(|judge| judge.statement.is_some())
                    .count(),
                judges: execution.judges.len(),
            },
        }),
    }
}

fn held_line(t: Text, held: &HeldJudgmentWire) -> Msg {
    Msg::HeldLine {
        kind: t.get(kind(held.judgment)).into_owned(),
        round: held.round,
        topic_version: held.topic_version,
    }
}

fn held_statement_line(t: Text, statement: &JudgeStatementWire) -> Msg {
    Msg::HeldStatementLine {
        judge: statement.judge.clone(),
        detail: statement_detail(t, statement),
    }
}

// ── Components ─────────────────────────────────────────────────────────────

/// `section#impact-executions` of the impact area, after the impact review:
/// the frame's executions read, or until it answers a loading line, or a
/// first read that failed with the way to read again (later failures are
/// the header's line, over the last read).
#[component]
pub(crate) fn ExecutionsSection(topic_id: Uuid) -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let snapshot = state.executions.snapshot();
    let failed = state.executions.failed();
    let impact = state.impact.snapshot().map(|impact| impact.data.clone());
    rsx! {
        section {
            id: "impact-executions",
            class: "section stack",
            "data-component": "executions",
            "aria-labelledby": "executions-heading",
            "data-hydrated": "{hydrated}",
            h2 { id: "executions-heading", class: "type-heading", "{t.get(Msg::ExecutionsHeading)}" }
            p { id: "executions-separate", class: "type-body", "{t.get(Msg::ExecutionsSeparate)}" }
            if let Some(snapshot) = snapshot {
                div { class: "stack", "data-reflected-cursor": "{snapshot.cursor}",
                    ExecutionList {
                        topic_id,
                        data: snapshot.data.clone(),
                        reads: execution_reads(impact, snapshot.data.clone()),
                        reload_generation: snapshot.reload,
                    }
                }
            } else if failed {
                div { class: "stack-tight",
                    FeedbackMessage {
                        id: "executions-failed",
                        tone: Tone::Error,
                        text: t.get(Msg::ExecutionsLoadFailed).into_owned(),
                    }
                    ActionControl {
                        id: "executions-read-again-first",
                        stays_in_simple: true,
                        label: t.get(Msg::ReadAgain).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| {
                            let mut read_again = context.read_again;
                            read_again += 1;
                        },
                    }
                }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::ExecutionsLoading)}" }
            }
        }
    }
}

/// The records of one applied read, then the registration, or why the
/// viewer cannot register one. `reads` are what a confirmed command lands in.
#[component]
pub(crate) fn ExecutionList(
    topic_id: Uuid,
    data: Rc<ExecutionsWire>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    rsx! {
        if data.executions.is_empty() {
            p { class: "type-body", "{t.get(Msg::NoExecutions)}" }
        } else {
            ol { id: "execution-list", class: "item-list", "aria-label": "{t.get(Msg::ExecutionsHeading)}",
                for execution in data.executions.iter() {
                    ExecutionRecord { key: "{execution.number}", topic_id, execution: execution.clone(), current_official_version: data.current_official_version, reads: reads.clone(), reload_generation }
                }
            }
        }
        if !data.viewer_may_register {
            p { "{t.get(Msg::RegisterOnlyRelated)}" }
        } else if data.current_official_version.is_none() {
            p { "{t.get(Msg::RegisterAfterOfficial)}" }
        }
        RegisterExecutionForm { topic_id, data: data.clone(), reads, reload_generation }
    }
}

/// One execution: what it is, its link to the official version, its state
/// and request, its progress, its judges and judgments, then the commands in
/// its place. A confirmed command on it lands here.
#[component]
pub(crate) fn ExecutionRecord(
    topic_id: Uuid,
    execution: ExecutionWire,
    current_official_version: Option<u64>,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let n = execution.number;
    let request = open_request(&execution);
    rsx! {
        li { id: "execution-{n}", "data-execution-state": state_attr(execution.state), "data-judgment-request": request.map(|request| request_attr(request.effect)), class: "execution-record", tabindex: "-1",
            h3 { class: "type-heading", {t.get(Msg::ExecutionTitle { number: n, name: execution.name.clone() }).into_owned()} }
            p { class: "pre-wrap", "{execution.description}" }
            p {
                {t.get(Msg::ExecutionRegisteredLine { assignee: execution.assignee.clone(), by: execution.registered_by.clone(), at: utc(execution.registered_at_micros, &t) }).into_owned()}
            }
            p { id: "execution-{n}-link", {t.get(link_text(execution.official_version, current_official_version)).into_owned()} }
            p { id: "execution-{n}-reversibility", "{t.get(reversibility_text(execution.reversibility))}" }
            if let Some(request) = request {
                p { id: "execution-{n}-request", {t.get(request_text(&request)).into_owned()} }
            }
            p { id: "execution-{n}-state", "{t.get(state_text(execution.state))}" }
            p { id: "execution-{n}-progress", "{t.get(progress_status(&execution))}" }
            if !execution.progress.is_empty() {
                ol { for (index, progress) in execution.progress.iter().enumerate() { li { key: "{index}", {t.get(progress_line(progress, &t)).into_owned()} } } }
            }
            h4 { class: "type-label", "{t.get(Msg::RequiredJudgesHeading)}" }
            ul { id: "execution-{n}-judges",
                for judge in execution.judges.iter() { li { key: "{judge.handle}", "{judge_line(t, judge)}" } }
            }
            if let Some(line) = judgment_line(&execution) {
                p { id: "execution-{n}-judgment", {t.get(line).into_owned()} }
            }
            if let Some(held) = execution.held.first() {
                div { id: "execution-{n}-held",
                    p { {t.get(held_line(t, held)).into_owned()} }
                    ul { for (index, statement) in held.statements.iter().enumerate() { li { key: "{index}", {t.get(held_statement_line(t, statement)).into_owned()} } } }
                }
            }
            if execution.held.len() > 1 {
                DetailDisclosure { id: format!("execution-{n}-earlier"), summary: t.get(Msg::EarlierJudgments).into_owned(),
                    ol {
                        for held in execution.held.iter().skip(1) {
                            li { key: "{held.round}",
                                {t.get(Msg::EarlierRound { round: held.round, kind: t.get(kind(held.judgment)).into_owned(), topic_version: held.topic_version }).into_owned()}
                            }
                        }
                    }
                }
            }
            // The forms stay mounted whatever the permissions, completion or
            // state: each is offered while the read allows it or while a
            // request of it is unconfirmed.
            for completes in [false, true] {
                ProgressForm { key: "{completes}", topic_id, execution: execution.clone(), completes, reads: reads.clone(), reload_generation }
            }
            if execution.allowed_judgments.is_empty() && !execution.completed {
                p { "{t.get(Msg::ExecutionJudgesOnly)}" }
            }
            ExecutionJudgmentForm { topic_id, execution: execution.clone(), reads, reload_generation }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests;
