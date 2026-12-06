// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Owner-private views of automatic-question runs and the one fold every
//! session read backend shares, so run projection cannot drift.
//!
//! Backends feed session events in stream (ledger) order, load only the
//! human `Recorded` answer bodies from the read snapshot they already hold,
//! and finish with `into_views`. Question and reason texts are taken from the
//! automatic output turns the same read already hydrated; a `Reused` answer
//! never has its body loaded and is exposed as a flag only.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::ai_session::AiSessionEvent;
use ideapot_domain::automatic_questions::{
    AutomaticAnswer, AutomaticRunEvent, AutomaticRunState, AutomaticRunsState,
};

use super::ai_session::SessionTurn;
use crate::{ContentRef, PortError, Uuid};

/// One run with its questions, shown only to the authorized session owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticRunView {
    pub state: AutomaticRunState,
    /// Parallel to `state.questions`, in proposal order.
    pub questions: Vec<AutomaticQuestionView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticQuestionView {
    pub question_id: Uuid,
    pub question: Option<String>,
    pub reason: Option<String>,
    /// Body of a human `Recorded` answer; always `None` for a reused one.
    pub answer: Option<String>,
    pub reused: bool,
    /// The question's finished steps, in the order they finished.
    pub steps: Vec<ideapot_domain::automatic_questions::CheckStep>,
}

/// Folds the `AutomaticRun` events of one session in ledger order.
#[derive(Debug, Default)]
pub struct AutomaticRunsFold {
    state: AutomaticRunsState,
    /// Run ids in the order their `Started` events were folded.
    order: Vec<Uuid>,
}

impl AutomaticRunsFold {
    /// Applies `event` when it is an automatic-run fact; any other event is
    /// ignored. An event the run fold rejects means a corrupt stream.
    pub fn apply(&mut self, event: &AiSessionEvent) -> Result<(), PortError> {
        let AiSessionEvent::AutomaticRun(run_event) = event else {
            return Ok(());
        };
        self.state.apply(run_event).map_err(|error| {
            PortError::Unavailable(format!("automatic run stream is inconsistent: {error:?}"))
        })?;
        if let AutomaticRunEvent::Started { run_id, .. } = run_event {
            self.order.push(*run_id);
        }
        Ok(())
    }

    /// The human `Recorded` answer refs to hydrate, deduplicated, in run then
    /// question order. `Reused` answers are never listed.
    pub fn recorded_answer_refs(&self) -> Vec<ContentRef> {
        let mut seen = BTreeSet::new();
        let mut refs = Vec::new();
        for run in self.runs() {
            for question in &run.questions {
                if let Some(AutomaticAnswer::Recorded(reference)) = &question.answer {
                    if seen.insert((reference.content_id, reference.version)) {
                        refs.push(reference.clone());
                    }
                }
            }
        }
        refs
    }

    /// Builds the views. `outputs` are the split automatic output turns of the
    /// same read; `answers` holds the bodies of `recorded_answer_refs`, keyed
    /// by `(content_id, version)`.
    pub fn into_views(
        self,
        outputs: &[SessionTurn],
        answers: &BTreeMap<(Uuid, u64), String>,
    ) -> Vec<AutomaticRunView> {
        let key = |reference: &ContentRef| (reference.content_id, reference.version);
        let mut questions = BTreeMap::new();
        let mut reasons = BTreeMap::new();
        for turn in outputs {
            questions.insert(key(&turn.question_ref), &turn.question);
            reasons.insert(key(&turn.answer_ref), &turn.answer);
        }
        let Self { mut state, order } = self;
        order
            .into_iter()
            .filter_map(|run_id| state.runs.remove(&run_id))
            .map(|run| {
                let views = run
                    .questions
                    .iter()
                    .map(|question| {
                        let (answer, reused) = match &question.answer {
                            Some(AutomaticAnswer::Recorded(reference)) => {
                                (answers.get(&key(reference)).cloned(), false)
                            }
                            Some(AutomaticAnswer::Reused(_)) => (None, true),
                            None => (None, false),
                        };
                        AutomaticQuestionView {
                            question_id: question.question_id,
                            question: questions
                                .get(&key(&question.question))
                                .map(|t| (*t).clone()),
                            reason: reasons.get(&key(&question.reason)).map(|t| (*t).clone()),
                            answer,
                            reused,
                            steps: question.steps.clone(),
                        }
                    })
                    .collect();
                AutomaticRunView {
                    state: run,
                    questions: views,
                }
            })
            .collect()
    }

    fn runs(&self) -> impl Iterator<Item = &AutomaticRunState> {
        self.order.iter().filter_map(|id| self.state.runs.get(id))
    }
}
