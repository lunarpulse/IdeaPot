// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Automatic-question run lifecycle: pure events, fold and decisions.
//!
//! A run is started explicitly by its owner and then asks one question at a
//! time. Contents are references only. Nothing here restarts a run: every end
//! status is terminal and no question is proposed after one. An exhausted run
//! keeps its already proposed open question answerable by the owner.

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::topic::ContentRef;

/// Why a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomaticRunEnd {
    Exhausted,
    Stopped,
    Interrupted,
    Completed,
}

impl CanonicalEncode for AutomaticRunEnd {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Exhausted => "Exhausted",
            Self::Stopped => "Stopped",
            Self::Interrupted => "Interrupted",
            Self::Completed => "Completed",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomaticRunEvent {
    Started {
        session_id: Uuid,
        run_id: Uuid,
        owner_id: Uuid,
        topic_id: Uuid,
        topic_version: u64,
    },
    QuestionProposed {
        session_id: Uuid,
        run_id: Uuid,
        question_id: Uuid,
        call_id: Uuid,
        question: ContentRef,
        reason: ContentRef,
    },
    AnswerRecorded {
        session_id: Uuid,
        run_id: Uuid,
        question_id: Uuid,
        answer: ContentRef,
    },
    /// The owner's existing answer row is reused; `source` is that row's content.
    AnswerReused {
        session_id: Uuid,
        run_id: Uuid,
        question_id: Uuid,
        source: ContentRef,
    },
    Ended {
        session_id: Uuid,
        run_id: Uuid,
        status: AutomaticRunEnd,
    },
}

impl AutomaticRunEvent {
    pub fn session_id(&self) -> Uuid {
        match self {
            Self::Started { session_id, .. }
            | Self::QuestionProposed { session_id, .. }
            | Self::AnswerRecorded { session_id, .. }
            | Self::AnswerReused { session_id, .. }
            | Self::Ended { session_id, .. } => *session_id,
        }
    }

    pub fn run_id(&self) -> Uuid {
        match self {
            Self::Started { run_id, .. }
            | Self::QuestionProposed { run_id, .. }
            | Self::AnswerRecorded { run_id, .. }
            | Self::AnswerReused { run_id, .. }
            | Self::Ended { run_id, .. } => *run_id,
        }
    }
}

impl CanonicalEncode for AutomaticRunEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Started {
                session_id,
                run_id,
                owner_id,
                topic_id,
                topic_version,
            } => {
                enc.field("event_type", "AutomaticRunStarted");
                enc.field("owner_id", owner_id);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
                enc.field("topic_id", topic_id);
                enc.field("topic_version", topic_version);
            }
            Self::QuestionProposed {
                session_id,
                run_id,
                question_id,
                call_id,
                question,
                reason,
            } => {
                enc.field("call_id", call_id);
                enc.field("event_type", "AutomaticQuestionProposed");
                enc.field("question", question);
                enc.field("question_id", question_id);
                enc.field("reason", reason);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
            }
            Self::AnswerRecorded {
                session_id,
                run_id,
                question_id,
                answer,
            } => {
                enc.field("answer", answer);
                enc.field("event_type", "AutomaticAnswerRecorded");
                enc.field("question_id", question_id);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
            }
            Self::AnswerReused {
                session_id,
                run_id,
                question_id,
                source,
            } => {
                enc.field("event_type", "AutomaticAnswerReused");
                enc.field("question_id", question_id);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
                enc.field("source", source);
            }
            Self::Ended {
                session_id,
                run_id,
                status,
            } => {
                enc.field("event_type", "AutomaticRunEnded");
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
                enc.field("status", status);
            }
        }
        enc.finish_map();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomaticRunStatus {
    /// Started or an answer was recorded; the next question may be proposed.
    Generating,
    WaitingForAnswer,
    Exhausted,
    Stopped,
    Interrupted,
    Completed,
}

impl AutomaticRunStatus {
    /// Whether the run can still take new questions.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Generating | Self::WaitingForAnswer)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomaticAnswer {
    Recorded(ContentRef),
    /// Reused from the owner's existing answer row (content copied by reference).
    Reused(ContentRef),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticQuestionState {
    pub question_id: Uuid,
    pub call_id: Uuid,
    pub question: ContentRef,
    pub reason: ContentRef,
    pub answer: Option<AutomaticAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticRunState {
    pub session_id: Uuid,
    pub run_id: Uuid,
    pub owner_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub status: AutomaticRunStatus,
    pub questions: Vec<AutomaticQuestionState>,
}

impl AutomaticRunState {
    /// The one question still waiting for its answer, if any.
    pub fn pending(&self) -> Option<&AutomaticQuestionState> {
        self.questions.iter().find(|q| q.answer.is_none())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomaticRunError {
    RunMissing,
    OwnerMismatch,
    SessionMismatch,
    VersionMismatch,
    /// A run with this id exists, or another run of the session is still active.
    RunAlreadyStarted,
    /// The run's status does not allow this event.
    RunNotActive,
    /// A question is still waiting for its answer.
    QuestionPending,
    QuestionMissing,
    QuestionAlreadyAnswered,
    DuplicateQuestion,
}

/// All automatic runs of one session, keyed by run id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutomaticRunsState {
    pub runs: BTreeMap<Uuid, AutomaticRunState>,
}

impl AutomaticRunsState {
    pub fn fold<'a>(
        events: impl IntoIterator<Item = &'a AutomaticRunEvent>,
    ) -> Result<Self, AutomaticRunError> {
        let mut state = Self::default();
        for event in events {
            state.apply(event)?;
        }
        Ok(state)
    }

    pub fn run(&self, run_id: Uuid) -> Option<&AutomaticRunState> {
        self.runs.get(&run_id)
    }

    /// The run still taking questions, if any.
    pub fn active_run(&self) -> Option<&AutomaticRunState> {
        self.runs.values().find(|r| r.status.is_active())
    }

    fn run_in_session(
        &self,
        session_id: Uuid,
        run_id: Uuid,
    ) -> Result<&AutomaticRunState, AutomaticRunError> {
        let run = self
            .runs
            .get(&run_id)
            .ok_or(AutomaticRunError::RunMissing)?;
        if run.session_id != session_id {
            return Err(AutomaticRunError::SessionMismatch);
        }
        Ok(run)
    }

    /// Borrowed validation shared by decisions and `apply`; nothing is copied.
    /// Events carry no owner except `Started`; decisions check the owner.
    pub fn check(&self, event: &AutomaticRunEvent) -> Result<(), AutomaticRunError> {
        match event {
            AutomaticRunEvent::Started { run_id, .. } => {
                if self.runs.contains_key(run_id) || self.active_run().is_some() {
                    return Err(AutomaticRunError::RunAlreadyStarted);
                }
                Ok(())
            }
            AutomaticRunEvent::QuestionProposed {
                session_id,
                run_id,
                question_id,
                call_id,
                ..
            } => {
                let run = self.run_in_session(*session_id, *run_id)?;
                match run.status {
                    AutomaticRunStatus::Generating => {}
                    AutomaticRunStatus::WaitingForAnswer => {
                        return Err(AutomaticRunError::QuestionPending)
                    }
                    // No new question after Exhausted or any other end.
                    _ => return Err(AutomaticRunError::RunNotActive),
                }
                if run
                    .questions
                    .iter()
                    .any(|q| q.question_id == *question_id || q.call_id == *call_id)
                {
                    return Err(AutomaticRunError::DuplicateQuestion);
                }
                Ok(())
            }
            AutomaticRunEvent::AnswerRecorded {
                session_id,
                run_id,
                question_id,
                ..
            }
            | AutomaticRunEvent::AnswerReused {
                session_id,
                run_id,
                question_id,
                ..
            } => {
                let run = self.run_in_session(*session_id, *run_id)?;
                // Only an active run or an exhausted one answers, and only a
                // question that was already proposed.
                if !run.status.is_active() && run.status != AutomaticRunStatus::Exhausted {
                    return Err(AutomaticRunError::RunNotActive);
                }
                let question = run
                    .questions
                    .iter()
                    .find(|q| q.question_id == *question_id)
                    .ok_or(AutomaticRunError::QuestionMissing)?;
                if question.answer.is_some() {
                    return Err(AutomaticRunError::QuestionAlreadyAnswered);
                }
                Ok(())
            }
            AutomaticRunEvent::Ended {
                session_id,
                run_id,
                status,
            } => {
                let run = self.run_in_session(*session_id, *run_id)?;
                if !run.status.is_active() {
                    return Err(AutomaticRunError::RunNotActive);
                }
                if *status == AutomaticRunEnd::Completed && run.pending().is_some() {
                    return Err(AutomaticRunError::QuestionPending);
                }
                Ok(())
            }
        }
    }

    /// Fold one event; rejects anything that is not a valid next step.
    pub fn apply(&mut self, event: &AutomaticRunEvent) -> Result<(), AutomaticRunError> {
        self.check(event)?;
        match event {
            AutomaticRunEvent::Started {
                session_id,
                run_id,
                owner_id,
                topic_id,
                topic_version,
            } => {
                self.runs.insert(
                    *run_id,
                    AutomaticRunState {
                        session_id: *session_id,
                        run_id: *run_id,
                        owner_id: *owner_id,
                        topic_id: *topic_id,
                        topic_version: *topic_version,
                        status: AutomaticRunStatus::Generating,
                        questions: Vec::new(),
                    },
                );
            }
            AutomaticRunEvent::QuestionProposed {
                run_id,
                question_id,
                call_id,
                question,
                reason,
                ..
            } => {
                let run = self
                    .runs
                    .get_mut(run_id)
                    .ok_or(AutomaticRunError::RunMissing)?;
                run.questions.push(AutomaticQuestionState {
                    question_id: *question_id,
                    call_id: *call_id,
                    question: question.clone(),
                    reason: reason.clone(),
                    answer: None,
                });
                run.status = AutomaticRunStatus::WaitingForAnswer;
            }
            AutomaticRunEvent::AnswerRecorded {
                run_id,
                question_id,
                answer,
                ..
            } => self.set_answer(
                *run_id,
                *question_id,
                AutomaticAnswer::Recorded(answer.clone()),
            )?,
            AutomaticRunEvent::AnswerReused {
                run_id,
                question_id,
                source,
                ..
            } => self.set_answer(
                *run_id,
                *question_id,
                AutomaticAnswer::Reused(source.clone()),
            )?,
            AutomaticRunEvent::Ended { run_id, status, .. } => {
                let run = self
                    .runs
                    .get_mut(run_id)
                    .ok_or(AutomaticRunError::RunMissing)?;
                run.status = match status {
                    AutomaticRunEnd::Exhausted => AutomaticRunStatus::Exhausted,
                    AutomaticRunEnd::Stopped => AutomaticRunStatus::Stopped,
                    AutomaticRunEnd::Interrupted => AutomaticRunStatus::Interrupted,
                    AutomaticRunEnd::Completed => AutomaticRunStatus::Completed,
                };
            }
        }
        Ok(())
    }

    fn set_answer(
        &mut self,
        run_id: Uuid,
        question_id: Uuid,
        answer: AutomaticAnswer,
    ) -> Result<(), AutomaticRunError> {
        let run = self
            .runs
            .get_mut(&run_id)
            .ok_or(AutomaticRunError::RunMissing)?;
        let question = run
            .questions
            .iter_mut()
            .find(|q| q.question_id == question_id)
            .ok_or(AutomaticRunError::QuestionMissing)?;
        question.answer = Some(answer);
        // An exhausted run stays exhausted; an active one asks the next question.
        if run.status == AutomaticRunStatus::WaitingForAnswer {
            run.status = AutomaticRunStatus::Generating;
        }
        Ok(())
    }
}

fn owned_run(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_version: Option<u64>,
) -> Result<(), AutomaticRunError> {
    let run = state.run_in_session(session_id, run_id)?;
    if run.owner_id != owner_id {
        return Err(AutomaticRunError::OwnerMismatch);
    }
    if topic_version.is_some_and(|v| v != run.topic_version) {
        return Err(AutomaticRunError::VersionMismatch);
    }
    Ok(())
}

fn checked(
    state: &AutomaticRunsState,
    event: AutomaticRunEvent,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    state.check(&event)?;
    Ok(vec![event])
}

/// Explicit start with a new run id. Rejects a reused id or a second active run.
pub fn decide_start(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_id: Uuid,
    topic_version: u64,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    checked(
        state,
        AutomaticRunEvent::Started {
            session_id,
            run_id,
            owner_id,
            topic_id,
            topic_version,
        },
    )
}

/// Record the next question (its model call was already admitted as `call_id`).
/// One open question at a time; only a run still taking questions accepts it,
/// so an exhausted or otherwise ended run never gets a new one. When the
/// admission exhausts the budget, emit this event first and
/// `decide_end(.., Exhausted)` after it in the same batch.
#[allow(clippy::too_many_arguments)]
pub fn decide_propose_question(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_version: u64,
    question_id: Uuid,
    call_id: Uuid,
    question: ContentRef,
    reason: ContentRef,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, Some(topic_version))?;
    checked(
        state,
        AutomaticRunEvent::QuestionProposed {
            session_id,
            run_id,
            question_id,
            call_id,
            question,
            reason,
        },
    )
}

/// The owner answers an already proposed, still open question. Allowed while
/// the run is active or exhausted; never after stop, interruption or completion.
pub fn decide_record_answer(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_version: u64,
    question_id: Uuid,
    answer: ContentRef,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, Some(topic_version))?;
    checked(
        state,
        AutomaticRunEvent::AnswerRecorded {
            session_id,
            run_id,
            question_id,
            answer,
        },
    )
}

/// The owner's existing answer row is reused for the open question (the caller
/// supplies that row's content; no alignment or matching happens here).
pub fn decide_reuse_answer(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_version: u64,
    question_id: Uuid,
    source: ContentRef,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, Some(topic_version))?;
    checked(
        state,
        AutomaticRunEvent::AnswerReused {
            session_id,
            run_id,
            question_id,
            source,
        },
    )
}

/// Explicit owner stop of an active run. A stopped run never restarts.
pub fn decide_stop(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    decide_end(
        state,
        session_id,
        run_id,
        owner_id,
        AutomaticRunEnd::Stopped,
    )
}

/// End an active run as `Exhausted`, `Interrupted`, `Completed` (no open
/// question) or `Stopped`. Ending an already ended run is rejected. An open
/// question survives `Exhausted` and stays answerable.
pub fn decide_end(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    status: AutomaticRunEnd,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, None)?;
    checked(
        state,
        AutomaticRunEvent::Ended {
            session_id,
            run_id,
            status,
        },
    )
}
