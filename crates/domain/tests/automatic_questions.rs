// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::automatic_questions::*;
use ideapot_domain::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn c(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn started() -> AutomaticRunsState {
    let mut s = AutomaticRunsState::default();
    for e in decide_start(&s, id(1), id(2), id(3), id(4), 7).unwrap() {
        s.apply(&e).unwrap();
    }
    s
}

fn apply(s: &mut AutomaticRunsState, events: Vec<AutomaticRunEvent>) {
    for e in events {
        s.apply(&e).unwrap();
    }
}

fn propose(
    s: &AutomaticRunsState,
    q: u128,
    call: u128,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    decide_propose_question(
        s,
        id(1),
        id(2),
        id(3),
        7,
        id(q),
        id(call),
        c(q),
        c(q + 1000),
    )
}

#[test]
fn one_question_at_a_time_then_answer() {
    let mut s = started();
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    assert_eq!(propose(&s, 11, 21), Err(AutomaticRunError::QuestionPending));
    assert_eq!(
        s.run(id(2)).unwrap().status,
        AutomaticRunStatus::WaitingForAnswer
    );
    let ev = decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)).unwrap();
    apply(&mut s, ev);
    assert_eq!(s.run(id(2)).unwrap().status, AutomaticRunStatus::Generating);
    assert_eq!(
        decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(51)),
        Err(AutomaticRunError::QuestionAlreadyAnswered)
    );
    let ev = propose(&s, 11, 21).unwrap();
    apply(&mut s, ev);
    let ev = decide_reuse_answer(&s, id(1), id(2), id(3), 7, id(11), c(60)).unwrap();
    apply(&mut s, ev);
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Completed).unwrap();
    apply(&mut s, ev);
    assert_eq!(s.run(id(2)).unwrap().status, AutomaticRunStatus::Completed);
}

#[test]
fn start_is_unique_and_never_restarts() {
    let mut s = started();
    assert_eq!(
        decide_start(&s, id(1), id(9), id(3), id(4), 7),
        Err(AutomaticRunError::RunAlreadyStarted)
    );
    let ev = decide_stop(&s, id(1), id(2), id(3)).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        decide_start(&s, id(1), id(2), id(3), id(4), 7),
        Err(AutomaticRunError::RunAlreadyStarted)
    );
    assert_eq!(propose(&s, 10, 20), Err(AutomaticRunError::RunNotActive));
    assert_eq!(
        decide_stop(&s, id(1), id(2), id(3)),
        Err(AutomaticRunError::RunNotActive)
    );
    assert!(decide_start(&s, id(1), id(9), id(3), id(4), 8).is_ok());
}

#[test]
fn owner_run_and_version_are_checked() {
    let mut s = started();
    assert_eq!(
        decide_propose_question(&s, id(1), id(2), id(99), 7, id(10), id(20), c(1), c(2)),
        Err(AutomaticRunError::OwnerMismatch)
    );
    assert_eq!(
        decide_propose_question(&s, id(1), id(99), id(3), 7, id(10), id(20), c(1), c(2)),
        Err(AutomaticRunError::RunMissing)
    );
    assert_eq!(
        decide_propose_question(&s, id(1), id(2), id(3), 8, id(10), id(20), c(1), c(2)),
        Err(AutomaticRunError::VersionMismatch)
    );
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        decide_record_answer(&s, id(1), id(2), id(3), 7, id(77), c(1)),
        Err(AutomaticRunError::QuestionMissing)
    );
    assert_eq!(
        decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Completed),
        Err(AutomaticRunError::QuestionPending)
    );
}

#[test]
fn exhausted_run_keeps_only_its_proposed_question_answerable() {
    // Result-batch order: proposal, then Ended(Exhausted).
    let mut s = started();
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Exhausted).unwrap();
    apply(&mut s, ev);
    assert_eq!(s.run(id(2)).unwrap().status, AutomaticRunStatus::Exhausted);
    assert_eq!(propose(&s, 11, 21), Err(AutomaticRunError::RunNotActive));
    assert_eq!(
        decide_record_answer(&s, id(1), id(2), id(3), 7, id(99), c(50)),
        Err(AutomaticRunError::QuestionMissing)
    );
    let ev = decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)).unwrap();
    apply(&mut s, ev);
    let run = s.run(id(2)).unwrap();
    assert_eq!(run.status, AutomaticRunStatus::Exhausted);
    assert!(run.pending().is_none());
    assert_eq!(propose(&s, 11, 21), Err(AutomaticRunError::RunNotActive));
    assert_eq!(
        decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Stopped),
        Err(AutomaticRunError::RunNotActive)
    );
    assert_eq!(
        decide_start(&s, id(1), id(2), id(3), id(4), 7),
        Err(AutomaticRunError::RunAlreadyStarted)
    );
    assert_eq!(
        decide_reuse_answer(&s, id(1), id(2), id(3), 7, id(10), c(51)),
        Err(AutomaticRunError::QuestionAlreadyAnswered)
    );
    // Explicit new start with new ids is allowed after exhaustion.
    assert!(decide_start(&s, id(1), id(9), id(3), id(4), 8).is_ok());
}

#[test]
fn exhausted_before_proposal_accepts_no_question() {
    let mut s = started();
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Exhausted).unwrap();
    apply(&mut s, ev);
    assert_eq!(propose(&s, 10, 20), Err(AutomaticRunError::RunNotActive));
}

#[test]
fn stopped_interrupted_completed_reject_answers() {
    for end in [AutomaticRunEnd::Stopped, AutomaticRunEnd::Interrupted] {
        let mut s = started();
        let ev = propose(&s, 10, 20).unwrap();
        apply(&mut s, ev);
        let ev = decide_end(&s, id(1), id(2), id(3), end).unwrap();
        apply(&mut s, ev);
        assert_eq!(
            decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)),
            Err(AutomaticRunError::RunNotActive)
        );
        assert_eq!(
            decide_reuse_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)),
            Err(AutomaticRunError::RunNotActive)
        );
    }
    let mut s = started();
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Completed).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)),
        Err(AutomaticRunError::RunNotActive)
    );
}

#[test]
fn fold_rejects_invalid_sequences() {
    let started_ev = AutomaticRunEvent::Started {
        session_id: id(1),
        run_id: id(2),
        owner_id: id(3),
        topic_id: id(4),
        topic_version: 7,
    };
    let ended = AutomaticRunEvent::Ended {
        session_id: id(1),
        run_id: id(2),
        status: AutomaticRunEnd::Exhausted,
    };
    let late = AutomaticRunEvent::QuestionProposed {
        session_id: id(1),
        run_id: id(2),
        question_id: id(10),
        call_id: id(20),
        question: c(1),
        reason: c(2),
    };
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &ended, &late]),
        Err(AutomaticRunError::RunNotActive)
    );
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &started_ev]),
        Err(AutomaticRunError::RunAlreadyStarted)
    );
}

#[test]
fn canonical_bytes_are_stable_and_distinct() {
    let a = AutomaticRunEvent::Ended {
        session_id: id(1),
        run_id: id(2),
        status: AutomaticRunEnd::Exhausted,
    };
    let b = AutomaticRunEvent::Ended {
        session_id: id(1),
        run_id: id(2),
        status: AutomaticRunEnd::Stopped,
    };
    let enc = |e: &AutomaticRunEvent| {
        let mut x = CanonicalEncoder::new();
        e.encode(&mut x);
        x.finish()
    };
    assert_eq!(enc(&a), enc(&a));
    assert_ne!(enc(&a), enc(&b));
}

fn step_of(
    s: &AutomaticRunsState,
    q: u128,
    step: CheckStep,
    call: u128,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    decide_record_step(
        s,
        id(1),
        id(2),
        id(3),
        7,
        id(q),
        step,
        id(call),
        c(call + 500),
    )
}

fn target_of(
    s: &AutomaticRunsState,
    q: u128,
    step: CheckStep,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    decide_record_check_target(s, id(1), id(2), id(3), 7, id(q), step)
}

/// Run 2 with question 10 proposed and answered (`c(50)`).
fn answered() -> AutomaticRunsState {
    let mut s = started();
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    let ev = decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)).unwrap();
    apply(&mut s, ev);
    s
}

/// Run 2 ended `Exhausted` at `step` of question 10 (its review is recorded
/// first unless the review itself is the target).
fn exhausted_at(step: CheckStep) -> AutomaticRunsState {
    let mut s = answered();
    if step != CheckStep::AnswerReview {
        let ev = step_of(&s, 10, CheckStep::AnswerReview, 30).unwrap();
        apply(&mut s, ev);
    }
    let ev = target_of(&s, 10, step).unwrap();
    apply(&mut s, ev);
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Exhausted).unwrap();
    apply(&mut s, ev);
    s
}

fn start_run(s: &mut AutomaticRunsState, run: u128) {
    let ev = decide_start(s, id(1), id(run), id(3), id(4), 7).unwrap();
    apply(s, ev);
}

fn continue_run(
    s: &AutomaticRunsState,
    run: u128,
    previous: u128,
    q: u128,
    step: CheckStep,
) -> Result<Vec<AutomaticRunEvent>, AutomaticRunError> {
    decide_continue(s, id(1), id(run), id(3), id(previous), id(q), step)
}

#[test]
fn steps_record_once_in_order_and_the_next_question_closes_them() {
    let mut s = started();
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    // The first question has no earlier question to close.
    assert!(s.run(id(2)).unwrap().questions[0].steps.is_empty());
    // A review needs the answer first.
    assert_eq!(
        step_of(&s, 10, CheckStep::AnswerReview, 30),
        Err(AutomaticRunError::QuestionPending)
    );
    let ev = decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        step_of(&s, 10, CheckStep::ContextCheck, 31),
        Err(AutomaticRunError::StepInvalid)
    );
    assert_eq!(
        step_of(&s, 10, CheckStep::NextQuestion, 31),
        Err(AutomaticRunError::StepInvalid)
    );
    assert_eq!(
        step_of(&s, 77, CheckStep::AnswerReview, 31),
        Err(AutomaticRunError::QuestionMissing)
    );
    let ev = step_of(&s, 10, CheckStep::AnswerReview, 30).unwrap();
    assert_eq!(
        ev,
        vec![AutomaticRunEvent::StepRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            step: CheckStep::AnswerReview,
            call_id: id(30),
            output: c(530),
        }]
    );
    apply(&mut s, ev);
    assert_eq!(
        step_of(&s, 10, CheckStep::AnswerReview, 32),
        Err(AutomaticRunError::StepAlreadyRecorded)
    );
    let ev = step_of(&s, 10, CheckStep::ContextCheck, 31).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        step_of(&s, 10, CheckStep::ContextCheck, 33),
        Err(AutomaticRunError::StepAlreadyRecorded)
    );
    assert_eq!(
        s.run(id(2)).unwrap().questions[0].steps,
        vec![CheckStep::AnswerReview, CheckStep::ContextCheck]
    );
    // The next question's proposal closes the question it follows, not itself.
    let ev = propose(&s, 11, 21).unwrap();
    apply(&mut s, ev);
    let run = s.run(id(2)).unwrap();
    assert_eq!(
        run.questions[0].steps,
        vec![
            CheckStep::AnswerReview,
            CheckStep::ContextCheck,
            CheckStep::NextQuestion
        ]
    );
    assert!(run.questions[1].steps.is_empty());
    // The earlier answered question still takes no second review.
    assert_eq!(
        step_of(&s, 10, CheckStep::AnswerReview, 34),
        Err(AutomaticRunError::StepAlreadyRecorded)
    );
}

#[test]
fn step_decisions_check_owner_version_and_run_status() {
    let mut s = answered();
    assert_eq!(
        decide_record_step(
            &s,
            id(1),
            id(2),
            id(99),
            7,
            id(10),
            CheckStep::AnswerReview,
            id(30),
            c(1)
        ),
        Err(AutomaticRunError::OwnerMismatch)
    );
    assert_eq!(
        decide_record_step(
            &s,
            id(1),
            id(2),
            id(3),
            8,
            id(10),
            CheckStep::AnswerReview,
            id(30),
            c(1)
        ),
        Err(AutomaticRunError::VersionMismatch)
    );
    let ev = decide_stop(&s, id(1), id(2), id(3)).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        step_of(&s, 10, CheckStep::AnswerReview, 30),
        Err(AutomaticRunError::RunNotActive)
    );
    assert_eq!(
        target_of(&s, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::RunNotActive)
    );
}

#[test]
fn check_target_is_the_first_unfinished_step_of_the_last_question_once() {
    let mut s = started();
    // Nothing to check before a question exists.
    assert_eq!(
        target_of(&s, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::QuestionMissing)
    );
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    // An unanswered question has nothing to review.
    assert_eq!(
        target_of(&s, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::QuestionPending)
    );
    let ev = decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)).unwrap();
    apply(&mut s, ev);
    // The review comes first; later steps need it recorded.
    assert_eq!(
        target_of(&s, 10, CheckStep::ContextCheck),
        Err(AutomaticRunError::CheckTargetInvalid)
    );
    assert_eq!(
        target_of(&s, 10, CheckStep::NextQuestion),
        Err(AutomaticRunError::CheckTargetInvalid)
    );
    assert_eq!(
        target_of(&s, 77, CheckStep::AnswerReview),
        Err(AutomaticRunError::CheckTargetInvalid)
    );
    // A recorded review is no longer a target; the scope check and the next
    // question are.
    let mut reviewed = s.clone();
    let ev = step_of(&reviewed, 10, CheckStep::AnswerReview, 30).unwrap();
    apply(&mut reviewed, ev);
    assert_eq!(
        target_of(&reviewed, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::CheckTargetInvalid)
    );
    assert!(target_of(&reviewed, 10, CheckStep::ContextCheck).is_ok());
    assert!(target_of(&reviewed, 10, CheckStep::NextQuestion).is_ok());
    let mut checked = reviewed.clone();
    let ev = step_of(&checked, 10, CheckStep::ContextCheck, 31).unwrap();
    apply(&mut checked, ev);
    assert_eq!(
        target_of(&checked, 10, CheckStep::ContextCheck),
        Err(AutomaticRunError::CheckTargetInvalid)
    );
    assert!(target_of(&checked, 10, CheckStep::NextQuestion).is_ok());
    // Once recorded, the run accepts only its exhausted end.
    let ev = target_of(&s, 10, CheckStep::AnswerReview).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        s.run(id(2)).unwrap().next_check,
        Some(CheckTarget {
            question_id: id(10),
            step: CheckStep::AnswerReview
        })
    );
    assert_eq!(
        target_of(&s, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::CheckTargetAlreadyRecorded)
    );
    assert_eq!(
        propose(&s, 11, 21),
        Err(AutomaticRunError::CheckTargetRecorded)
    );
    assert_eq!(
        step_of(&s, 10, CheckStep::AnswerReview, 30),
        Err(AutomaticRunError::CheckTargetRecorded)
    );
    for status in [
        AutomaticRunEnd::Stopped,
        AutomaticRunEnd::Interrupted,
        AutomaticRunEnd::Completed,
    ] {
        assert_eq!(
            decide_end(&s, id(1), id(2), id(3), status),
            Err(AutomaticRunError::CheckTargetRecorded)
        );
    }
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Exhausted).unwrap();
    apply(&mut s, ev);
    // The target stays on the ended run as history.
    let run = s.run(id(2)).unwrap();
    assert_eq!(run.status, AutomaticRunStatus::Exhausted);
    assert_eq!(
        run.next_check,
        Some(CheckTarget {
            question_id: id(10),
            step: CheckStep::AnswerReview
        })
    );
}

#[test]
fn check_target_names_the_carried_question_while_the_run_has_none_of_its_own() {
    let mut s = exhausted_at(CheckStep::ContextCheck);
    start_run(&mut s, 9);
    let ev = continue_run(&s, 9, 2, 10, CheckStep::ContextCheck).unwrap();
    apply(&mut s, ev);
    let target = |s: &AutomaticRunsState, q: u128, step: CheckStep| {
        decide_record_check_target(s, id(1), id(9), id(3), 7, id(q), step)
    };
    assert_eq!(
        target(&s, 77, CheckStep::ContextCheck),
        Err(AutomaticRunError::CheckTargetInvalid)
    );
    assert_eq!(
        target(&s, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::CheckTargetInvalid)
    );
    let ev = target(&s, 10, CheckStep::ContextCheck).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        s.run(id(9)).unwrap().next_check,
        Some(CheckTarget {
            question_id: id(10),
            step: CheckStep::ContextCheck
        })
    );
}

#[test]
fn continued_takes_over_the_exhausted_targets_question_and_leaves_the_old_run() {
    let mut s = exhausted_at(CheckStep::NextQuestion);
    let before = s.run(id(2)).unwrap().clone();
    assert_eq!(
        before.next_check,
        Some(CheckTarget {
            question_id: id(10),
            step: CheckStep::NextQuestion
        })
    );
    start_run(&mut s, 9);
    // Exactly the previous run's next check, and nothing else.
    assert_eq!(
        continue_run(&s, 9, 2, 10, CheckStep::ContextCheck),
        Err(AutomaticRunError::ContinuationInvalid)
    );
    assert_eq!(
        continue_run(&s, 9, 2, 11, CheckStep::NextQuestion),
        Err(AutomaticRunError::ContinuationInvalid)
    );
    assert_eq!(
        continue_run(&s, 9, 77, 10, CheckStep::NextQuestion),
        Err(AutomaticRunError::RunMissing)
    );
    assert_eq!(
        continue_run(&s, 9, 9, 10, CheckStep::NextQuestion),
        Err(AutomaticRunError::ContinuationInvalid)
    );
    assert_eq!(
        decide_continue(
            &s,
            id(1),
            id(9),
            id(99),
            id(2),
            id(10),
            CheckStep::NextQuestion
        ),
        Err(AutomaticRunError::OwnerMismatch)
    );
    let ev = continue_run(&s, 9, 2, 10, CheckStep::NextQuestion).unwrap();
    assert_eq!(
        ev,
        vec![AutomaticRunEvent::Continued {
            session_id: id(1),
            run_id: id(9),
            previous_run_id: id(2),
            question_id: id(10),
            step: CheckStep::NextQuestion,
        }]
    );
    apply(&mut s, ev);
    let run = s.run(id(9)).unwrap();
    assert!(run.questions.is_empty());
    assert_eq!(run.status, AutomaticRunStatus::Generating);
    assert_eq!(
        run.continued,
        Some(Continued {
            previous_run_id: id(2),
            question_id: id(10),
            question: c(10),
            answer: c(50),
            step: CheckStep::NextQuestion,
            steps: vec![CheckStep::AnswerReview],
        })
    );
    // Continuing twice is not "directly after Started".
    assert_eq!(
        continue_run(&s, 9, 2, 10, CheckStep::NextQuestion),
        Err(AutomaticRunError::ContinuationInvalid)
    );
    // The carried question takes a step of its own under the new run, and its
    // next question closes it there, never in the old run.
    let ev = decide_record_step(
        &s,
        id(1),
        id(9),
        id(3),
        7,
        id(10),
        CheckStep::ContextCheck,
        id(40),
        c(540),
    )
    .unwrap();
    apply(&mut s, ev);
    let ev = decide_propose_question(&s, id(1), id(9), id(3), 7, id(20), id(41), c(20), c(1020))
        .unwrap();
    apply(&mut s, ev);
    let run = s.run(id(9)).unwrap();
    assert_eq!(
        run.continued.as_ref().map(|c| c.steps.clone()),
        Some(vec![
            CheckStep::AnswerReview,
            CheckStep::ContextCheck,
            CheckStep::NextQuestion
        ])
    );
    assert_eq!(run.questions.len(), 1);
    assert_eq!(s.run(id(2)).unwrap(), &before);
}

#[test]
fn continued_needs_a_new_run_in_the_session_and_an_exhausted_previous_with_a_target() {
    // A previous run that ended without a target cannot be continued.
    let mut s = answered();
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Exhausted).unwrap();
    apply(&mut s, ev);
    start_run(&mut s, 9);
    assert_eq!(
        continue_run(&s, 9, 2, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::ContinuationInvalid)
    );
    // Neither can a stopped run with a leftover question.
    let mut s = answered();
    let ev = decide_stop(&s, id(1), id(2), id(3)).unwrap();
    apply(&mut s, ev);
    start_run(&mut s, 9);
    assert_eq!(
        continue_run(&s, 9, 2, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::ContinuationInvalid)
    );
    // Another session's run is not this session's previous run.
    let mut s = exhausted_at(CheckStep::AnswerReview);
    let ev = decide_start(&s, id(5), id(8), id(3), id(4), 7).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        decide_continue(
            &s,
            id(5),
            id(8),
            id(3),
            id(2),
            id(10),
            CheckStep::AnswerReview
        ),
        Err(AutomaticRunError::SessionMismatch)
    );
    // Only directly after `Started`: a run with a question of its own refuses.
    let mut s = exhausted_at(CheckStep::AnswerReview);
    start_run(&mut s, 9);
    let ev = decide_propose_question(&s, id(1), id(9), id(3), 7, id(20), id(41), c(20), c(1020))
        .unwrap();
    apply(&mut s, ev);
    assert_eq!(
        continue_run(&s, 9, 2, 10, CheckStep::AnswerReview),
        Err(AutomaticRunError::ContinuationInvalid)
    );
}

#[test]
fn a_continued_run_that_exhausts_again_can_be_continued_from_the_carried_question() {
    let mut s = exhausted_at(CheckStep::ContextCheck);
    start_run(&mut s, 9);
    let ev = continue_run(&s, 9, 2, 10, CheckStep::ContextCheck).unwrap();
    apply(&mut s, ev);
    let ev = decide_record_step(
        &s,
        id(1),
        id(9),
        id(3),
        7,
        id(10),
        CheckStep::ContextCheck,
        id(40),
        c(540),
    )
    .unwrap();
    apply(&mut s, ev);
    assert_eq!(
        decide_record_step(
            &s,
            id(1),
            id(9),
            id(3),
            7,
            id(10),
            CheckStep::ContextCheck,
            id(41),
            c(541)
        ),
        Err(AutomaticRunError::StepAlreadyRecorded)
    );
    let ev =
        decide_record_check_target(&s, id(1), id(9), id(3), 7, id(10), CheckStep::NextQuestion)
            .unwrap();
    apply(&mut s, ev);
    let ev = decide_end(&s, id(1), id(9), id(3), AutomaticRunEnd::Exhausted).unwrap();
    apply(&mut s, ev);
    start_run(&mut s, 11);
    let ev = continue_run(&s, 11, 9, 10, CheckStep::NextQuestion).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        s.run(id(11)).unwrap().continued,
        Some(Continued {
            previous_run_id: id(9),
            question_id: id(10),
            question: c(10),
            answer: c(50),
            step: CheckStep::NextQuestion,
            steps: vec![CheckStep::AnswerReview, CheckStep::ContextCheck],
        })
    );
}

#[test]
fn fold_rejects_invalid_step_target_and_continuation_sequences() {
    let started_ev = AutomaticRunEvent::Started {
        session_id: id(1),
        run_id: id(2),
        owner_id: id(3),
        topic_id: id(4),
        topic_version: 7,
    };
    let step = |question: u128, step: CheckStep| AutomaticRunEvent::StepRecorded {
        session_id: id(1),
        run_id: id(2),
        question_id: id(question),
        step,
        call_id: id(30),
        output: c(530),
    };
    let proposed = AutomaticRunEvent::QuestionProposed {
        session_id: id(1),
        run_id: id(2),
        question_id: id(10),
        call_id: id(20),
        question: c(10),
        reason: c(1010),
    };
    let answered_ev = AutomaticRunEvent::AnswerRecorded {
        session_id: id(1),
        run_id: id(2),
        question_id: id(10),
        answer: c(50),
    };
    let target = AutomaticRunEvent::CheckTargetRecorded {
        session_id: id(1),
        run_id: id(2),
        question_id: id(10),
        step: CheckStep::AnswerReview,
    };
    let continued = AutomaticRunEvent::Continued {
        session_id: id(1),
        run_id: id(2),
        previous_run_id: id(9),
        question_id: id(10),
        step: CheckStep::AnswerReview,
    };
    let review = step(10, CheckStep::AnswerReview);
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &review]),
        Err(AutomaticRunError::QuestionMissing)
    );
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &proposed, &review]),
        Err(AutomaticRunError::QuestionPending)
    );
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &proposed, &answered_ev, &review, &review]),
        Err(AutomaticRunError::StepAlreadyRecorded)
    );
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &proposed, &answered_ev, &target, &target]),
        Err(AutomaticRunError::CheckTargetAlreadyRecorded)
    );
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &proposed, &answered_ev, &target, &review]),
        Err(AutomaticRunError::CheckTargetRecorded)
    );
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &continued]),
        Err(AutomaticRunError::RunMissing)
    );
    assert_eq!(
        AutomaticRunsState::fold([&continued]),
        Err(AutomaticRunError::RunMissing)
    );
    let ended = AutomaticRunEvent::Ended {
        session_id: id(1),
        run_id: id(2),
        status: AutomaticRunEnd::Exhausted,
    };
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &proposed, &answered_ev, &ended, &review]),
        Err(AutomaticRunError::RunNotActive)
    );
    assert_eq!(
        AutomaticRunsState::fold([&started_ev, &proposed, &answered_ev, &ended, &target]),
        Err(AutomaticRunError::RunNotActive)
    );
}

// An independent writer of the frozen canonical form (version byte, tagged
// values, 8-byte big-endian lengths, sorted map keys), so a changed encoding of
// an existing event fails here and not only against itself.
fn ref_len(n: usize) -> Vec<u8> {
    (n as u64).to_be_bytes().to_vec()
}

fn ref_tagged(tag: u8, text: &str) -> Vec<u8> {
    let mut out = vec![1, tag];
    out.extend(ref_len(text.len()));
    out.extend(text.as_bytes());
    out
}

fn ref_uuid(n: u128) -> Vec<u8> {
    ref_tagged(b's', &id(n).hyphenated().to_string())
}

fn ref_u64(n: u64) -> Vec<u8> {
    ref_tagged(b'u', &n.to_string())
}

fn ref_tag(tag: &str) -> Vec<u8> {
    ref_tagged(b'e', tag)
}

fn ref_text(text: &str) -> Vec<u8> {
    ref_tagged(b's', text)
}

fn ref_content(n: u128) -> Vec<u8> {
    ref_map(vec![("content_id", ref_uuid(n)), ("version", ref_u64(1))])
}

fn ref_map(mut fields: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    fields.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = vec![1, b'm'];
    out.extend(ref_len(fields.len()));
    for (key, value) in fields {
        out.extend(ref_len(key.len()));
        out.extend(key.as_bytes());
        out.extend(ref_len(value.len()));
        out.extend(value);
    }
    out
}

fn bytes_of(event: &AutomaticRunEvent) -> Vec<u8> {
    let mut x = CanonicalEncoder::new();
    event.encode(&mut x);
    x.finish().as_bytes().to_vec()
}

#[test]
fn existing_events_keep_their_canonical_bytes() {
    let session = || ("session_id", ref_uuid(1));
    let run = || ("run_id", ref_uuid(2));
    assert_eq!(
        bytes_of(&AutomaticRunEvent::Started {
            session_id: id(1),
            run_id: id(2),
            owner_id: id(3),
            topic_id: id(4),
            topic_version: 7,
        }),
        ref_map(vec![
            ("event_type", ref_text("AutomaticRunStarted")),
            ("owner_id", ref_uuid(3)),
            run(),
            session(),
            ("topic_id", ref_uuid(4)),
            ("topic_version", ref_u64(7)),
        ])
    );
    assert_eq!(
        bytes_of(&AutomaticRunEvent::QuestionProposed {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            call_id: id(20),
            question: c(11),
            reason: c(12),
        }),
        ref_map(vec![
            ("call_id", ref_uuid(20)),
            ("event_type", ref_text("AutomaticQuestionProposed")),
            ("question", ref_content(11)),
            ("question_id", ref_uuid(10)),
            ("reason", ref_content(12)),
            run(),
            session(),
        ])
    );
    assert_eq!(
        bytes_of(&AutomaticRunEvent::AnswerRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            answer: c(50),
        }),
        ref_map(vec![
            ("answer", ref_content(50)),
            ("event_type", ref_text("AutomaticAnswerRecorded")),
            ("question_id", ref_uuid(10)),
            run(),
            session(),
        ])
    );
    assert_eq!(
        bytes_of(&AutomaticRunEvent::AnswerReused {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            source: c(60),
        }),
        ref_map(vec![
            ("event_type", ref_text("AutomaticAnswerReused")),
            ("question_id", ref_uuid(10)),
            run(),
            session(),
            ("source", ref_content(60)),
        ])
    );
    for (status, tag) in [
        (AutomaticRunEnd::Exhausted, "Exhausted"),
        (AutomaticRunEnd::Stopped, "Stopped"),
        (AutomaticRunEnd::Interrupted, "Interrupted"),
        (AutomaticRunEnd::Completed, "Completed"),
    ] {
        assert_eq!(
            bytes_of(&AutomaticRunEvent::Ended {
                session_id: id(1),
                run_id: id(2),
                status,
            }),
            ref_map(vec![
                ("event_type", ref_text("AutomaticRunEnded")),
                run(),
                session(),
                ("status", ref_tag(tag)),
            ])
        );
    }
}

#[test]
fn new_events_have_their_own_canonical_bytes_bound_to_every_field() {
    let session = || ("session_id", ref_uuid(1));
    let run = || ("run_id", ref_uuid(2));
    let recorded = AutomaticRunEvent::StepRecorded {
        session_id: id(1),
        run_id: id(2),
        question_id: id(10),
        step: CheckStep::AnswerReview,
        call_id: id(30),
        output: c(530),
    };
    assert_eq!(
        bytes_of(&recorded),
        ref_map(vec![
            ("call_id", ref_uuid(30)),
            ("event_type", ref_text("AutomaticStepRecorded")),
            ("output", ref_content(530)),
            ("question_id", ref_uuid(10)),
            run(),
            session(),
            ("step", ref_tag("AnswerReview")),
        ])
    );
    let target = AutomaticRunEvent::CheckTargetRecorded {
        session_id: id(1),
        run_id: id(2),
        question_id: id(10),
        step: CheckStep::ContextCheck,
    };
    assert_eq!(
        bytes_of(&target),
        ref_map(vec![
            ("event_type", ref_text("AutomaticCheckTargetRecorded")),
            ("question_id", ref_uuid(10)),
            run(),
            session(),
            ("step", ref_tag("ContextCheck")),
        ])
    );
    let continued = AutomaticRunEvent::Continued {
        session_id: id(1),
        run_id: id(2),
        previous_run_id: id(9),
        question_id: id(10),
        step: CheckStep::NextQuestion,
    };
    assert_eq!(
        bytes_of(&continued),
        ref_map(vec![
            ("event_type", ref_text("AutomaticRunContinued")),
            ("previous_run_id", ref_uuid(9)),
            ("question_id", ref_uuid(10)),
            run(),
            session(),
            ("step", ref_tag("NextQuestion")),
        ])
    );
    // Every field is bound: changing any one changes the bytes.
    let base = bytes_of(&recorded);
    for changed in [
        AutomaticRunEvent::StepRecorded {
            session_id: id(5),
            run_id: id(2),
            question_id: id(10),
            step: CheckStep::AnswerReview,
            call_id: id(30),
            output: c(530),
        },
        AutomaticRunEvent::StepRecorded {
            session_id: id(1),
            run_id: id(5),
            question_id: id(10),
            step: CheckStep::AnswerReview,
            call_id: id(30),
            output: c(530),
        },
        AutomaticRunEvent::StepRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(5),
            step: CheckStep::AnswerReview,
            call_id: id(30),
            output: c(530),
        },
        AutomaticRunEvent::StepRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            step: CheckStep::ContextCheck,
            call_id: id(30),
            output: c(530),
        },
        AutomaticRunEvent::StepRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            step: CheckStep::AnswerReview,
            call_id: id(5),
            output: c(530),
        },
        AutomaticRunEvent::StepRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            step: CheckStep::AnswerReview,
            call_id: id(30),
            output: c(5),
        },
    ] {
        assert_ne!(base, bytes_of(&changed));
    }
}

#[test]
fn new_events_round_trip_through_json() {
    for event in [
        AutomaticRunEvent::StepRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            step: CheckStep::AnswerReview,
            call_id: id(30),
            output: c(530),
        },
        AutomaticRunEvent::CheckTargetRecorded {
            session_id: id(1),
            run_id: id(2),
            question_id: id(10),
            step: CheckStep::NextQuestion,
        },
        AutomaticRunEvent::Continued {
            session_id: id(1),
            run_id: id(2),
            previous_run_id: id(9),
            question_id: id(10),
            step: CheckStep::ContextCheck,
        },
    ] {
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(
            serde_json::from_str::<AutomaticRunEvent>(&json).unwrap(),
            event
        );
    }
}

#[test]
fn a_covered_question_is_not_asked_but_the_owner_may_still_answer_it() {
    let evidence = || {
        vec![CoveringEvidence::Material {
            material_id: id(70),
            version: 1,
        }]
    };
    let mut s = started();
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        decide_cover_question(&s, id(1), id(2), id(3), 7, id(10), Vec::new()),
        Err(AutomaticRunError::CoverInvalid),
        "a cover names its evidence"
    );
    let ev = decide_cover_question(&s, id(1), id(2), id(3), 7, id(10), evidence()).unwrap();
    apply(&mut s, ev);
    assert_eq!(
        decide_cover_question(&s, id(1), id(2), id(3), 7, id(10), evidence()),
        Err(AutomaticRunError::CoverInvalid)
    );
    assert!(s.run(id(2)).unwrap().pending().is_none(), "nothing waits");
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Completed).unwrap();
    apply(&mut s, ev);
    assert_eq!(s.run(id(2)).unwrap().status, AutomaticRunStatus::Completed);
    // Still answerable once, and the run stays completed.
    let ev = decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)).unwrap();
    apply(&mut s, ev);
    assert_eq!(s.run(id(2)).unwrap().status, AutomaticRunStatus::Completed);
    assert_eq!(
        decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(51)),
        Err(AutomaticRunError::QuestionAlreadyAnswered)
    );
}

#[test]
fn a_question_that_was_asked_is_not_answerable_after_the_run_completed() {
    let mut s = started();
    let ev = propose(&s, 10, 20).unwrap();
    apply(&mut s, ev);
    let ev = decide_record_answer(&s, id(1), id(2), id(3), 7, id(10), c(50)).unwrap();
    apply(&mut s, ev);
    let ev = propose(&s, 11, 21).unwrap();
    apply(&mut s, ev);
    let ev = decide_reuse_answer(&s, id(1), id(2), id(3), 7, id(11), c(60)).unwrap();
    apply(&mut s, ev);
    let ev = decide_end(&s, id(1), id(2), id(3), AutomaticRunEnd::Completed).unwrap();
    apply(&mut s, ev);
    // A question already answered is not covered, and covering needs an active run.
    assert!(decide_cover_question(
        &s,
        id(1),
        id(2),
        id(3),
        7,
        id(11),
        vec![CoveringEvidence::UnderstandingCheck {
            alignment_id: id(71),
            topic_version: 7
        }]
    )
    .is_err());
}
