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
