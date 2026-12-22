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

/// A step of the automatic pipeline, in the order the server runs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckStep {
    AnswerReview,
    ContextCheck,
    NextQuestion,
}

impl CanonicalEncode for CheckStep {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::AnswerReview => "AnswerReview",
            Self::ContextCheck => "ContextCheck",
            Self::NextQuestion => "NextQuestion",
        });
    }
}

/// Existing evidence a question was judged already covered by. Identity only:
/// the facts it names are re-judged whenever they are read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoveringEvidence {
    /// An exact material version the owner can read.
    Material { material_id: Uuid, version: u64 },
    /// The owner's own understanding check, recorded at `topic_version`.
    UnderstandingCheck {
        alignment_id: Uuid,
        topic_version: u64,
    },
}

impl CanonicalEncode for CoveringEvidence {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Material {
                material_id,
                version,
            } => {
                enc.field("kind", "Material");
                enc.field("material_id", material_id);
                enc.field("version", version);
            }
            Self::UnderstandingCheck {
                alignment_id,
                topic_version,
            } => {
                enc.field("alignment_id", alignment_id);
                enc.field("kind", "UnderstandingCheck");
                enc.field("topic_version", topic_version);
            }
        }
        enc.finish_map();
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
    /// The proposed question is not asked: the model judged the named existing
    /// evidence sufficient and the server verified it. The question stays
    /// recorded and the owner may still answer it.
    QuestionCovered {
        session_id: Uuid,
        run_id: Uuid,
        question_id: Uuid,
        evidence: Vec<CoveringEvidence>,
    },
    /// One finished `AnswerReview` or `ContextCheck` of a question, with the
    /// admitted call and the output it produced. `NextQuestion` is recorded by
    /// `QuestionProposed`, never here.
    StepRecorded {
        session_id: Uuid,
        run_id: Uuid,
        question_id: Uuid,
        step: CheckStep,
        call_id: Uuid,
        output: ContentRef,
    },
    /// The step the budget did not allow; always followed by
    /// `Ended(Exhausted)` in the same commit.
    CheckTargetRecorded {
        session_id: Uuid,
        run_id: Uuid,
        question_id: Uuid,
        step: CheckStep,
    },
    /// The run takes over the previous exhausted run's check target. Only
    /// directly after `Started`, in the same commit.
    Continued {
        session_id: Uuid,
        run_id: Uuid,
        previous_run_id: Uuid,
        question_id: Uuid,
        step: CheckStep,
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
            | Self::QuestionCovered { session_id, .. }
            | Self::StepRecorded { session_id, .. }
            | Self::CheckTargetRecorded { session_id, .. }
            | Self::Continued { session_id, .. }
            | Self::Ended { session_id, .. } => *session_id,
        }
    }

    pub fn run_id(&self) -> Uuid {
        match self {
            Self::Started { run_id, .. }
            | Self::QuestionProposed { run_id, .. }
            | Self::AnswerRecorded { run_id, .. }
            | Self::AnswerReused { run_id, .. }
            | Self::QuestionCovered { run_id, .. }
            | Self::StepRecorded { run_id, .. }
            | Self::CheckTargetRecorded { run_id, .. }
            | Self::Continued { run_id, .. }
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
            Self::QuestionCovered {
                session_id,
                run_id,
                question_id,
                evidence,
            } => {
                enc.field("event_type", "AutomaticQuestionCovered");
                enc.field("evidence", evidence);
                enc.field("question_id", question_id);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
            }
            Self::StepRecorded {
                session_id,
                run_id,
                question_id,
                step,
                call_id,
                output,
            } => {
                enc.field("call_id", call_id);
                enc.field("event_type", "AutomaticStepRecorded");
                enc.field("output", output);
                enc.field("question_id", question_id);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
                enc.field("step", step);
            }
            Self::CheckTargetRecorded {
                session_id,
                run_id,
                question_id,
                step,
            } => {
                enc.field("event_type", "AutomaticCheckTargetRecorded");
                enc.field("question_id", question_id);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
                enc.field("step", step);
            }
            Self::Continued {
                session_id,
                run_id,
                previous_run_id,
                question_id,
                step,
            } => {
                enc.field("event_type", "AutomaticRunContinued");
                enc.field("previous_run_id", previous_run_id);
                enc.field("question_id", question_id);
                enc.field("run_id", run_id);
                enc.field("session_id", session_id);
                enc.field("step", step);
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
    /// The existing evidence that covered this question instead of asking it;
    /// `None` for a question that was asked.
    pub covered: Option<Vec<CoveringEvidence>>,
    /// The steps finished for this question, in the order they finished. The
    /// review and scope check come from `StepRecorded`; `NextQuestion` is added
    /// when the question that follows it is proposed.
    pub steps: Vec<CheckStep>,
}

/// The step an exhausted run could not afford: the first unfinished step of
/// the question it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckTarget {
    pub question_id: Uuid,
    pub step: CheckStep,
}

/// The question a run took over from the exhausted run before it. The run
/// holds references only and does not list the question among its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Continued {
    pub previous_run_id: Uuid,
    pub question_id: Uuid,
    pub question: ContentRef,
    pub answer: ContentRef,
    /// The first step still to run.
    pub step: CheckStep,
    /// The carried question's steps finished so far: those the previous run
    /// finished, then the ones this run records.
    pub steps: Vec<CheckStep>,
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
    /// The step skipped for lack of budget; kept on the ended run as history.
    pub next_check: Option<CheckTarget>,
    /// Set when the run took over the exhausted run before it.
    pub continued: Option<Continued>,
}

impl AutomaticRunState {
    /// The one question still waiting for its answer, if any.
    /// A covered question is not asked, so it never waits.
    pub fn pending(&self) -> Option<&AutomaticQuestionState> {
        self.questions
            .iter()
            .find(|q| q.answer.is_none() && q.covered.is_none())
    }

    /// An answered question of this run or the one it carried: its question,
    /// its answer and its finished steps.
    fn answered_question(
        &self,
        question_id: Uuid,
    ) -> Option<(&ContentRef, &ContentRef, &[CheckStep])> {
        if let Some(q) = self.questions.iter().find(|q| q.question_id == question_id) {
            return match q.answer.as_ref()? {
                AutomaticAnswer::Recorded(answer) | AutomaticAnswer::Reused(answer) => {
                    Some((&q.question, answer, q.steps.as_slice()))
                }
            };
        }
        self.continued
            .as_ref()
            .filter(|c| c.question_id == question_id)
            .map(|c| (&c.question, &c.answer, c.steps.as_slice()))
    }

    /// The finished steps of an answered question of this run or the carried one.
    fn answered_steps(&self, question_id: Uuid) -> Result<&[CheckStep], AutomaticRunError> {
        if let Some(q) = self.questions.iter().find(|q| q.question_id == question_id) {
            return match q.answer {
                Some(_) => Ok(q.steps.as_slice()),
                None => Err(AutomaticRunError::QuestionPending),
            };
        }
        self.continued
            .as_ref()
            .filter(|c| c.question_id == question_id)
            .map(|c| c.steps.as_slice())
            .ok_or(AutomaticRunError::QuestionMissing)
    }

    /// The question the steps run for now: the run's last question (it must be
    /// answered), or the carried one while the run has no question of its own.
    fn last_answered_steps(&self) -> Result<(Uuid, &[CheckStep]), AutomaticRunError> {
        match self.questions.last() {
            Some(q) => Ok((q.question_id, self.answered_steps(q.question_id)?)),
            None => self
                .continued
                .as_ref()
                .map(|c| (c.question_id, c.steps.as_slice()))
                .ok_or(AutomaticRunError::QuestionMissing),
        }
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
    /// The step is not one a `StepRecorded` may carry now.
    StepInvalid,
    /// This step of the question is already recorded.
    StepAlreadyRecorded,
    /// The target is not the first unfinished step of the run's last or carried question.
    CheckTargetInvalid,
    /// The run already has its check target.
    CheckTargetAlreadyRecorded,
    /// The run holds a check target: it accepts only its exhausted end.
    CheckTargetRecorded,
    /// The run cannot take over that question and step from the previous run.
    ContinuationInvalid,
    /// A cover names no evidence, or the question is already covered.
    CoverInvalid,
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
                // A recorded check target leaves only the exhausted end.
                if run.next_check.is_some() {
                    return Err(AutomaticRunError::CheckTargetRecorded);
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
                // question that was already proposed. A completed run still
                // takes the answer of a question it covered but did not ask.
                let covered_open = run.status == AutomaticRunStatus::Completed
                    && run
                        .questions
                        .iter()
                        .any(|q| q.question_id == *question_id && q.covered.is_some());
                if !run.status.is_active()
                    && run.status != AutomaticRunStatus::Exhausted
                    && !covered_open
                {
                    return Err(AutomaticRunError::RunNotActive);
                }
                if run.status.is_active() && run.next_check.is_some() {
                    return Err(AutomaticRunError::CheckTargetRecorded);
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
            AutomaticRunEvent::QuestionCovered {
                session_id,
                run_id,
                question_id,
                evidence,
            } => {
                let run = self.run_in_session(*session_id, *run_id)?;
                if !run.status.is_active() {
                    return Err(AutomaticRunError::RunNotActive);
                }
                if run.next_check.is_some() {
                    return Err(AutomaticRunError::CheckTargetRecorded);
                }
                let question = run
                    .questions
                    .iter()
                    .find(|q| q.question_id == *question_id)
                    .ok_or(AutomaticRunError::QuestionMissing)?;
                if question.answer.is_some() {
                    return Err(AutomaticRunError::QuestionAlreadyAnswered);
                }
                if evidence.is_empty() || question.covered.is_some() {
                    return Err(AutomaticRunError::CoverInvalid);
                }
                Ok(())
            }
            AutomaticRunEvent::StepRecorded {
                session_id,
                run_id,
                question_id,
                step,
                ..
            } => {
                let run = self.run_in_session(*session_id, *run_id)?;
                if !run.status.is_active() {
                    return Err(AutomaticRunError::RunNotActive);
                }
                if run.next_check.is_some() {
                    return Err(AutomaticRunError::CheckTargetRecorded);
                }
                // The next question is recorded by `QuestionProposed`, never here.
                if *step == CheckStep::NextQuestion {
                    return Err(AutomaticRunError::StepInvalid);
                }
                let steps = run.answered_steps(*question_id)?;
                if steps.contains(step) {
                    return Err(AutomaticRunError::StepAlreadyRecorded);
                }
                if *step == CheckStep::ContextCheck && !steps.contains(&CheckStep::AnswerReview) {
                    return Err(AutomaticRunError::StepInvalid);
                }
                Ok(())
            }
            AutomaticRunEvent::CheckTargetRecorded {
                session_id,
                run_id,
                question_id,
                step,
            } => {
                let run = self.run_in_session(*session_id, *run_id)?;
                if !run.status.is_active() {
                    return Err(AutomaticRunError::RunNotActive);
                }
                if run.next_check.is_some() {
                    return Err(AutomaticRunError::CheckTargetAlreadyRecorded);
                }
                let (target_id, steps) = run.last_answered_steps()?;
                if target_id != *question_id {
                    return Err(AutomaticRunError::CheckTargetInvalid);
                }
                // The first unfinished step: the review while it is not
                // recorded, then the scope check or the next question.
                let valid = !steps.contains(step)
                    && (*step == CheckStep::AnswerReview
                        || steps.contains(&CheckStep::AnswerReview));
                if !valid {
                    return Err(AutomaticRunError::CheckTargetInvalid);
                }
                Ok(())
            }
            AutomaticRunEvent::Continued {
                session_id,
                run_id,
                previous_run_id,
                question_id,
                step,
            } => {
                let run = self.run_in_session(*session_id, *run_id)?;
                if !run.status.is_active() {
                    return Err(AutomaticRunError::RunNotActive);
                }
                // Only directly after `Started`: no question, nothing carried yet.
                if run.status != AutomaticRunStatus::Generating
                    || !run.questions.is_empty()
                    || run.continued.is_some()
                    || run.next_check.is_some()
                    || previous_run_id == run_id
                {
                    return Err(AutomaticRunError::ContinuationInvalid);
                }
                let previous = self.run_in_session(*session_id, *previous_run_id)?;
                let target = CheckTarget {
                    question_id: *question_id,
                    step: *step,
                };
                if previous.status != AutomaticRunStatus::Exhausted
                    || previous.next_check != Some(target)
                    || previous.answered_question(*question_id).is_none()
                {
                    return Err(AutomaticRunError::ContinuationInvalid);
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
                if run.next_check.is_some() && *status != AutomaticRunEnd::Exhausted {
                    return Err(AutomaticRunError::CheckTargetRecorded);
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
                        next_check: None,
                        continued: None,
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
                // The question it follows (the last one, or the carried one)
                // has finished its steps with this proposal.
                let previous = match run.questions.last_mut() {
                    Some(q) => Some(&mut q.steps),
                    None => run.continued.as_mut().map(|c| &mut c.steps),
                };
                if let Some(steps) = previous {
                    if !steps.contains(&CheckStep::NextQuestion) {
                        steps.push(CheckStep::NextQuestion);
                    }
                }
                run.questions.push(AutomaticQuestionState {
                    question_id: *question_id,
                    call_id: *call_id,
                    question: question.clone(),
                    reason: reason.clone(),
                    answer: None,
                    covered: None,
                    steps: Vec::new(),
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
            AutomaticRunEvent::QuestionCovered {
                run_id,
                question_id,
                evidence,
                ..
            } => {
                let run = self
                    .runs
                    .get_mut(run_id)
                    .ok_or(AutomaticRunError::RunMissing)?;
                let question = run
                    .questions
                    .iter_mut()
                    .find(|q| q.question_id == *question_id)
                    .ok_or(AutomaticRunError::QuestionMissing)?;
                question.covered = Some(evidence.clone());
            }
            AutomaticRunEvent::StepRecorded {
                run_id,
                question_id,
                step,
                ..
            } => {
                let run = self
                    .runs
                    .get_mut(run_id)
                    .ok_or(AutomaticRunError::RunMissing)?;
                let steps = match run
                    .questions
                    .iter_mut()
                    .find(|q| q.question_id == *question_id)
                {
                    Some(q) => &mut q.steps,
                    None => match run.continued.as_mut() {
                        Some(c) if c.question_id == *question_id => &mut c.steps,
                        _ => return Err(AutomaticRunError::QuestionMissing),
                    },
                };
                steps.push(*step);
            }
            AutomaticRunEvent::CheckTargetRecorded {
                run_id,
                question_id,
                step,
                ..
            } => {
                let run = self
                    .runs
                    .get_mut(run_id)
                    .ok_or(AutomaticRunError::RunMissing)?;
                run.next_check = Some(CheckTarget {
                    question_id: *question_id,
                    step: *step,
                });
            }
            AutomaticRunEvent::Continued {
                run_id,
                previous_run_id,
                question_id,
                step,
                ..
            } => {
                let (question, answer, steps) = self
                    .runs
                    .get(previous_run_id)
                    .and_then(|previous| previous.answered_question(*question_id))
                    .map(|(question, answer, steps)| {
                        (question.clone(), answer.clone(), steps.to_vec())
                    })
                    .ok_or(AutomaticRunError::ContinuationInvalid)?;
                let run = self
                    .runs
                    .get_mut(run_id)
                    .ok_or(AutomaticRunError::RunMissing)?;
                run.continued = Some(Continued {
                    previous_run_id: *previous_run_id,
                    question_id: *question_id,
                    question,
                    answer,
                    step: *step,
                    steps,
                });
            }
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

/// The just proposed question is covered by existing evidence the caller
/// verified (offered, readable, current); it is recorded but not asked. The
/// caller ends the run in the same batch.
pub fn decide_cover_question(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_version: u64,
    question_id: Uuid,
    evidence: Vec<CoveringEvidence>,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, Some(topic_version))?;
    checked(
        state,
        AutomaticRunEvent::QuestionCovered {
            session_id,
            run_id,
            question_id,
            evidence,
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

/// Record one finished `AnswerReview` or `ContextCheck` of an answered
/// question (or the carried one) with its admitted call and output. Each step
/// is recorded once; `ContextCheck` only after its `AnswerReview`.
#[allow(clippy::too_many_arguments)]
pub fn decide_record_step(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_version: u64,
    question_id: Uuid,
    step: CheckStep,
    call_id: Uuid,
    output: ContentRef,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, Some(topic_version))?;
    checked(
        state,
        AutomaticRunEvent::StepRecorded {
            session_id,
            run_id,
            question_id,
            step,
            call_id,
            output,
        },
    )
}

/// Record the step the budget did not allow: the first unfinished step of the
/// run's last question or of the carried question, once. Emit
/// `decide_end(.., Exhausted)` after it in the same batch; the run accepts
/// nothing else afterwards.
pub fn decide_record_check_target(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    topic_version: u64,
    question_id: Uuid,
    step: CheckStep,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, Some(topic_version))?;
    checked(
        state,
        AutomaticRunEvent::CheckTargetRecorded {
            session_id,
            run_id,
            question_id,
            step,
        },
    )
}

/// The just started run takes over the previous exhausted run's check target
/// (same session and owner, exactly that `next_check`). Emit it directly after
/// `decide_start`'s `Started`, in the same commit.
pub fn decide_continue(
    state: &AutomaticRunsState,
    session_id: Uuid,
    run_id: Uuid,
    owner_id: Uuid,
    previous_run_id: Uuid,
    question_id: Uuid,
    step: CheckStep,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    owned_run(state, session_id, run_id, owner_id, None)?;
    owned_run(state, session_id, previous_run_id, owner_id, None)?;
    checked(
        state,
        AutomaticRunEvent::Continued {
            session_id,
            run_id,
            previous_run_id,
            question_id,
            step,
        },
    )
}
