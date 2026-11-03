// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Execution freeze decision table: a reconsideration of the linked official
//! version records one judgment request per incomplete execution; the request
//! closes the round, halts executions treated as irreversible until a later
//! round holds, and only marks reversible ones as needing a judgment.
use ideapot_domain::{
    access::{
        evolve_topic_access, notification_decision, notification_topic, NotificationDecision,
        TopicAccessFacts,
    },
    agreement::{decision_stream_id, evolve_official, DecisionOfficialized, OfficialState},
    execution::*,
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::Uuid;

const TOPIC: u128 = 10;
/// Topic owner and a related member.
const OWNER: u128 = 1;
/// Related member.
const REL: u128 = 2;
/// Member who is not related.
const MEMBER: u128 = 3;
const OUTSIDER: u128 = 4;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: id(TOPIC),
        members: [id(OWNER), id(REL), id(MEMBER)].into(),
        related: [id(OWNER), id(REL)].into(),
        version: 7,
    }
}

fn official_record(official_version: u64) -> DecisionOfficialized {
    DecisionOfficialized {
        schema_version: 1,
        official_version,
        decision_id: decision_stream_id(id(TOPIC)),
        topic_id: id(TOPIC),
        wording_version: 1,
        topic_version: 7,
        wording: r(500),
        conditions: None,
        uncertainty: None,
        agreements: Vec::new(),
        officialized_by: id(REL),
    }
}

fn official(records: u64) -> OfficialState {
    let mut state = OfficialState::default();
    for version in 1..=records {
        evolve_official(
            &mut state,
            &DomainEvent::DecisionOfficialized(official_record(version)),
        );
    }
    state
}

fn relate(facts: &mut TopicAccessFacts, member: u128) {
    facts.members.insert(id(member));
    facts.related.insert(id(member));
    facts.version += 1;
}

/// A topic with official records, folded the way the application folds it.
struct World {
    facts: TopicAccessFacts,
    official: OfficialState,
    state: ExecutionsState,
    next: u128,
}

impl World {
    fn new() -> Self {
        Self {
            facts: facts(),
            official: official(1),
            state: ExecutionsState::default(),
            next: 1000,
        }
    }

    fn fresh(&mut self) -> Uuid {
        self.next += 1;
        id(self.next)
    }

    fn apply(&mut self, event: &ExecutionEvent) -> Result<Uuid, ExecutionError> {
        let event_id = self.fresh();
        evolve(&mut self.state, event_id, event)?;
        Ok(event_id)
    }

    /// Registers an execution linked to the current official version.
    fn register(&mut self, reversibility: Reversibility) -> Result<u64, ExecutionError> {
        let execution_id = self.fresh();
        let official_version =
            u64::try_from(self.official.records.len()).map_err(|_| ExecutionError::OutOfOrder)?;
        let command = RegisterExecution {
            execution_id,
            topic_id: id(TOPIC),
            topic_version: self.facts.version,
            registered_by: id(REL),
            name: r(100),
            description: r(101),
            assignee: id(REL),
            official_version,
            official_event_id: id(900 + u128::from(official_version)),
            reversibility,
        };
        let event = decide_register_execution(&self.facts, &self.official, &self.state, command)?;
        self.apply(&event)?;
        u64::try_from(self.state.executions.len()).map_err(|_| ExecutionError::OutOfOrder)
    }

    fn record(&self, number: u64) -> Result<&ExecutionRecord, ExecutionError> {
        self.state
            .get(number)
            .ok_or(ExecutionError::NoSuchExecution)
    }

    fn reconsideration(&self, reconsideration: u64, official_version: u64) -> RequestJudgments {
        RequestJudgments {
            topic_id: id(TOPIC),
            topic_version: self.facts.version,
            reconsideration,
            official_version,
        }
    }

    /// Opens a reconsideration of `official_version` and folds its requests in
    /// the order decided; returns the requests with their event ids.
    fn reconsider(
        &mut self,
        reconsideration: u64,
        official_version: u64,
    ) -> Result<Vec<(Uuid, ExecutionJudgmentRequested)>, ExecutionError> {
        let command = self.reconsideration(reconsideration, official_version);
        let mut folded = Vec::new();
        for event in decide_request_judgments(&self.state, &command) {
            let ExecutionEvent::JudgmentRequested(request) = &event else {
                return Err(ExecutionError::OutOfOrder);
            };
            let event_id = self.apply(&event)?;
            folded.push((event_id, request.clone()));
        }
        Ok(folded)
    }

    fn progress(&mut self, number: u64, completes: bool) -> Result<ExecutionEvent, ExecutionError> {
        let command = RecordProgress {
            topic_id: id(TOPIC),
            number,
            version: self.record(number)?.version,
            recorded_by: id(REL),
            note: r(200),
            completes,
        };
        let event = decide_record_progress(&self.facts, &self.state, command)?;
        self.apply(&event)?;
        Ok(event)
    }

    fn judgment_command(
        &mut self,
        judge: u128,
        number: u64,
        judgment: ExecutionJudgment,
    ) -> Result<StateJudgment, ExecutionError> {
        let version = self.record(number)?.version;
        let statement_id = self.fresh();
        Ok(StateJudgment {
            topic_id: id(TOPIC),
            topic_version: self.facts.version,
            number,
            version,
            judge: id(judge),
            statement_id,
            judgment,
            reason: r(300),
            conditions: Some(r(301)),
            review_condition: r(302),
        })
    }

    fn decide(&self, command: StateJudgment) -> Result<Vec<ExecutionEvent>, ExecutionError> {
        decide_state_judgment(&self.facts, id(OWNER), &self.state, command)
    }

    /// States a judgment and folds the result; the statement keeps the id the
    /// command assigned.
    fn judge(
        &mut self,
        judge: u128,
        number: u64,
        judgment: ExecutionJudgment,
    ) -> Result<Vec<ExecutionEvent>, ExecutionError> {
        let command = self.judgment_command(judge, number, judgment)?;
        let statement_id = command.statement_id;
        let events = self.decide(command)?;
        for (index, event) in events.iter().enumerate() {
            let event_id = if index == 0 {
                statement_id
            } else {
                self.fresh()
            };
            evolve(&mut self.state, event_id, event)?;
        }
        Ok(events)
    }

    /// Every required judge (owner and related member) states `judgment`.
    fn hold(&mut self, number: u64, judgment: ExecutionJudgment) -> Result<(), ExecutionError> {
        self.judge(OWNER, number, judgment)?;
        let events = self.judge(REL, number, judgment)?;
        if held(&events).map(|h| h.judgment) == Some(judgment) {
            Ok(())
        } else {
            Err(ExecutionError::OutOfOrder)
        }
    }

    fn status(&self, number: u64) -> Result<RoundStatus, ExecutionError> {
        Ok(round_status(
            self.record(number)?,
            &required_judges(id(OWNER), &self.facts),
        ))
    }

    fn operating(&self, number: u64) -> Result<ExecutionState, ExecutionError> {
        Ok(operating_state(self.record(number)?))
    }

    fn open(&self, number: u64) -> Result<Option<ExecutionJudgmentRequested>, ExecutionError> {
        Ok(open_request(self.record(number)?).map(|(_, request)| request.clone()))
    }
}

fn held(events: &[ExecutionEvent]) -> Option<&ExecutionJudgmentHeld> {
    events.iter().find_map(|event| match event {
        ExecutionEvent::ExecutionJudgmentHeld(held) => Some(held),
        _ => None,
    })
}

fn pending(reason: PendingReason) -> RoundStatus {
    RoundStatus::Pending(reason)
}

fn request_in(round: u64, execution_id: u128, effect: JudgmentRequestEffect) -> ExecutionEvent {
    ExecutionEvent::JudgmentRequested(ExecutionJudgmentRequested {
        execution_id: id(execution_id),
        topic_id: id(TOPIC),
        topic_version: 8,
        round,
        reconsideration: 1,
        official_version: 1,
        effect,
    })
}

fn registered(number: u64, execution_id: u128) -> ExecutionEvent {
    ExecutionEvent::ExecutionRegistered(ExecutionRegistered {
        execution_id: id(execution_id),
        number,
        topic_id: id(TOPIC),
        topic_version: 7,
        registered_by: id(REL),
        name: r(100),
        description: r(101),
        assignee: id(OWNER),
        official_version: 1,
        official_event_id: id(900),
        reversibility: Reversibility::Irreversible,
    })
}

fn completion_of(execution_id: u128) -> ExecutionEvent {
    ExecutionEvent::ExecutionCompleted(ExecutionCompleted {
        execution_id: id(execution_id),
        topic_id: id(TOPIC),
        completed_by: id(REL),
        note: r(200),
    })
}

fn stated_in(round: u64, execution_id: u128) -> ExecutionEvent {
    ExecutionEvent::ExecutionJudgmentStated(ExecutionJudgmentStated {
        execution_id: id(execution_id),
        topic_id: id(TOPIC),
        topic_version: 7,
        round,
        judge: id(OWNER),
        judgment: ExecutionJudgment::Stop,
        reason: r(300),
        conditions: None,
        review_condition: r(302),
    })
}

// ── which executions receive a request ──────────────────────────────────────

#[test]
fn requests_go_to_incomplete_executions_linked_to_that_official_version_in_number_order(
) -> Result<(), ExecutionError> {
    let mut world = World::new();
    let irreversible = world.register(Reversibility::Irreversible)?;
    let unclassified = world.register(Reversibility::Unclassified)?;
    let reversible = world.register(Reversibility::Reversible)?;
    let complete = world.register(Reversibility::Irreversible)?;
    world.progress(complete, true)?;
    // A second official version: a new execution links to it.
    world.official = official(2);
    let other_version = world.register(Reversibility::Irreversible)?;
    world.facts.version = 9;

    let before = world.state.clone();
    let command = world.reconsideration(1, 1);
    let events = decide_request_judgments(&world.state, &command);
    assert_eq!(world.state, before, "deciding folds nothing");
    let expected: Vec<ExecutionEvent> = [
        (irreversible, JudgmentRequestEffect::Halted),
        (unclassified, JudgmentRequestEffect::Halted),
        (reversible, JudgmentRequestEffect::JudgmentNeeded),
    ]
    .into_iter()
    .map(|(number, effect)| {
        world.record(number).map(|record| {
            ExecutionEvent::JudgmentRequested(ExecutionJudgmentRequested {
                execution_id: record.registered.execution_id,
                topic_id: id(TOPIC),
                topic_version: 9,
                round: 1,
                reconsideration: 1,
                official_version: 1,
                effect,
            })
        })
    })
    .collect::<Result<_, _>>()?;
    assert_eq!(events, expected);

    let folded = world.reconsider(1, 1)?;
    assert_eq!(folded.len(), 3);
    assert_eq!(world.operating(irreversible)?, ExecutionState::Halted);
    assert_eq!(world.operating(unclassified)?, ExecutionState::Halted);
    assert_eq!(world.operating(reversible)?, ExecutionState::NotJudged);
    // The complete execution and the one on another official version stay as
    // they were.
    for number in [complete, other_version] {
        assert_eq!(
            world.record(number)?,
            before.get(number).ok_or(ExecutionError::NoSuchExecution)?
        );
        assert_eq!(world.open(number)?, None);
    }
    assert_eq!(world.operating(other_version)?, ExecutionState::NotJudged);
    assert_eq!(progress_allowed(world.record(other_version)?), Ok(()));

    // A reconsideration of the second version reaches only its execution.
    let second = decide_request_judgments(&world.state, &world.reconsideration(2, 2));
    assert_eq!(
        second
            .iter()
            .map(ExecutionEvent::execution_id)
            .collect::<Vec<_>>(),
        vec![world.record(other_version)?.registered.execution_id]
    );
    Ok(())
}

#[test]
fn no_execution_matching_version_or_topic_gives_no_request() -> Result<(), ExecutionError> {
    let empty = World::new();
    assert!(decide_request_judgments(&empty.state, &empty.reconsideration(1, 1)).is_empty());

    let mut world = World::new();
    world.register(Reversibility::Irreversible)?;
    assert!(decide_request_judgments(&world.state, &world.reconsideration(1, 2)).is_empty());
    let other_topic = RequestJudgments {
        topic_id: id(TOPIC + 1),
        ..world.reconsideration(1, 1)
    };
    assert!(decide_request_judgments(&world.state, &other_topic).is_empty());

    let complete = world.register(Reversibility::Reversible)?;
    world.progress(complete, true)?;
    assert_eq!(
        decide_request_judgments(&world.state, &world.reconsideration(1, 1)).len(),
        1,
        "only the incomplete execution"
    );
    Ok(())
}

#[test]
fn the_request_effect_follows_the_reversibility_fixed_at_registration() -> Result<(), ExecutionError>
{
    let mut world = World::new();
    for (reversibility, effect) in [
        (Reversibility::Irreversible, JudgmentRequestEffect::Halted),
        (Reversibility::Unclassified, JudgmentRequestEffect::Halted),
        (
            Reversibility::Reversible,
            JudgmentRequestEffect::JudgmentNeeded,
        ),
    ] {
        let number = world.register(reversibility)?;
        let request = judgment_request(world.record(number)?, &world.reconsideration(3, 1));
        assert_eq!(request.effect, effect, "{reversibility:?}");
        assert_eq!(
            (
                request.reconsideration,
                request.official_version,
                request.topic_version
            ),
            (3, 1, world.facts.version)
        );
    }
    Ok(())
}

#[test]
fn the_request_closes_the_current_round() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Reversible)?;
    world.hold(number, ExecutionJudgment::Maintain)?;
    assert_eq!(world.record(number)?.round(), 2);
    let requests = world.reconsider(1, 1)?;
    assert_eq!(
        requests.iter().map(|(_, r)| r.round).collect::<Vec<_>>(),
        vec![2]
    );
    assert_eq!(world.record(number)?.round(), 3);
    // A judgment after the request is stated in the new round.
    let events = world.judge(REL, number, ExecutionJudgment::Maintain)?;
    let Some(ExecutionEvent::ExecutionJudgmentStated(stated)) = events.first() else {
        return Err(ExecutionError::OutOfOrder);
    };
    assert_eq!(stated.round, 3);
    Ok(())
}

#[test]
fn a_request_right_after_registration_closes_round_one() -> Result<(), ExecutionError> {
    // Registration while a reconsideration of its official version is open:
    // the request is decided against the freshly registered record and folded
    // right after it in the same batch.
    let mut world = World::new();
    let command = RegisterExecution {
        execution_id: id(77),
        topic_id: id(TOPIC),
        topic_version: world.facts.version,
        registered_by: id(REL),
        name: r(100),
        description: r(101),
        assignee: id(REL),
        official_version: 1,
        official_event_id: id(901),
        reversibility: Reversibility::Irreversible,
    };
    let event = decide_register_execution(&world.facts, &world.official, &world.state, command)?;
    let ExecutionEvent::ExecutionRegistered(registration) = &event else {
        return Err(ExecutionError::OutOfOrder);
    };
    let fresh = ExecutionRecord {
        registered: registration.clone(),
        version: 1,
        progress: Vec::new(),
        completed: None,
        statements: Vec::new(),
        held: Vec::new(),
        requests: Vec::new(),
    };
    let request = judgment_request(&fresh, &world.reconsideration(1, 1));
    assert_eq!(request.round, 1);
    assert_eq!(request.effect, JudgmentRequestEffect::Halted);
    assert_eq!(request.execution_id, id(77));
    world.apply(&event)?;
    let request_id = world.apply(&ExecutionEvent::JudgmentRequested(request.clone()))?;
    let record = world.record(1)?;
    assert_eq!((record.version, world.state.version), (2, 2));
    assert_eq!(open_request(record), Some(&(request_id, request)));
    assert_eq!(operating_state(record), ExecutionState::Halted);
    assert_eq!(progress_allowed(record), Err(ExecutionError::Halted));
    Ok(())
}

// ── evolve ──────────────────────────────────────────────────────────────────

#[test]
fn evolve_counts_a_request_as_one_execution_and_stream_version_and_one_round(
) -> Result<(), ExecutionError> {
    let mut state = ExecutionsState::default();
    evolve(&mut state, id(1), &registered(1, 50))?;
    evolve(&mut state, id(2), &registered(2, 51))?;
    evolve(
        &mut state,
        id(3),
        &request_in(1, 50, JudgmentRequestEffect::Halted),
    )?;
    assert_eq!(state.version, 3);
    let record = state.get(1).ok_or(ExecutionError::NoSuchExecution)?;
    assert_eq!((record.version, record.round()), (2, 2));
    assert_eq!(
        record
            .requests
            .iter()
            .map(|(event_id, _)| *event_id)
            .collect::<Vec<_>>(),
        vec![id(3)]
    );
    let untouched = state.get(2).ok_or(ExecutionError::NoSuchExecution)?;
    assert_eq!((untouched.version, untouched.round()), (1, 1));
    assert!(untouched.requests.is_empty());
    // A second request closes round 2.
    evolve(
        &mut state,
        id(4),
        &request_in(2, 50, JudgmentRequestEffect::Halted),
    )?;
    let record = state.get(1).ok_or(ExecutionError::NoSuchExecution)?;
    assert_eq!((record.version, record.round(), state.version), (3, 3, 4));
    Ok(())
}

#[test]
fn evolve_rejects_requests_for_unknown_or_complete_executions_or_another_round(
) -> Result<(), ExecutionError> {
    let out_of_order = Err(ExecutionError::OutOfOrder);
    let halted = JudgmentRequestEffect::Halted;
    let mut state = ExecutionsState::default();
    // Unknown execution.
    assert_eq!(
        evolve(&mut state, id(1), &request_in(1, 50, halted)),
        out_of_order
    );
    evolve(&mut state, id(1), &registered(1, 50))?;
    assert_eq!(
        evolve(&mut state, id(2), &request_in(1, 51, halted)),
        out_of_order
    );
    // Round mismatches, before and after a request closed round 1.
    assert_eq!(
        evolve(&mut state, id(2), &request_in(0, 50, halted)),
        out_of_order
    );
    assert_eq!(
        evolve(&mut state, id(2), &request_in(2, 50, halted)),
        out_of_order
    );
    evolve(&mut state, id(2), &request_in(1, 50, halted))?;
    assert_eq!(
        evolve(&mut state, id(3), &request_in(1, 50, halted)),
        out_of_order
    );
    // A statement of the closed round no longer folds.
    assert_eq!(evolve(&mut state, id(3), &stated_in(1, 50)), out_of_order);
    evolve(&mut state, id(3), &stated_in(2, 50))?;
    // Nothing after completion.
    evolve(&mut state, id(4), &completion_of(50))?;
    assert_eq!(
        evolve(&mut state, id(5), &request_in(2, 50, halted)),
        out_of_order
    );

    // Rejected events change nothing.
    assert_eq!(state.version, 4);
    let record = state.get(1).ok_or(ExecutionError::NoSuchExecution)?;
    assert_eq!(record.version, 4);
    assert_eq!(
        record
            .requests
            .iter()
            .map(|(event_id, _)| *event_id)
            .collect::<Vec<_>>(),
        vec![id(2)]
    );
    Ok(())
}

// ── open request ────────────────────────────────────────────────────────────

#[test]
fn a_later_hold_closes_the_request_and_a_new_request_reopens_it() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    assert_eq!(world.open(number)?, None);
    let first = world.reconsider(1, 1)?;
    assert_eq!(open_request(world.record(number)?), first.first());
    // One judge alone keeps it open.
    world.judge(OWNER, number, ExecutionJudgment::Resume)?;
    assert_eq!(open_request(world.record(number)?), first.first());
    world.judge(REL, number, ExecutionJudgment::Resume)?;
    assert_eq!(world.open(number)?, None);

    world.facts.version = 12;
    let second = world.reconsider(2, 1)?;
    assert_eq!(
        second
            .iter()
            .map(|(_, r)| (r.reconsideration, r.round))
            .collect::<Vec<_>>(),
        vec![(2, 3)]
    );
    assert_eq!(open_request(world.record(number)?), second.first());
    Ok(())
}

#[test]
fn a_new_reconsideration_requests_again_while_a_request_is_still_open() -> Result<(), ExecutionError>
{
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    world.reconsider(1, 1)?;
    world.judge(OWNER, number, ExecutionJudgment::Resume)?;
    let second = world.reconsider(2, 1)?;
    assert_eq!(
        second
            .iter()
            .map(|(_, r)| (r.reconsideration, r.round))
            .collect::<Vec<_>>(),
        vec![(2, 2)]
    );
    assert_eq!(open_request(world.record(number)?), second.first());
    assert_eq!(world.operating(number)?, ExecutionState::Halted);
    // The Resume stated before the second request no longer counts.
    assert_eq!(world.status(number)?, RoundStatus::NotStated);
    Ok(())
}

// ── operating state and progress ────────────────────────────────────────────

#[test]
fn a_halting_request_halts_and_refuses_progress_and_completion() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    world.progress(number, false)?;
    world.reconsider(1, 1)?;
    assert_eq!(world.operating(number)?, ExecutionState::Halted);
    assert_eq!(
        progress_allowed(world.record(number)?),
        Err(ExecutionError::Halted)
    );
    let before = world.state.clone();
    for completes in [false, true] {
        assert_eq!(
            world.progress(number, completes),
            Err(ExecutionError::Halted)
        );
    }
    assert_eq!(world.state, before, "refusals fold nothing");
    Ok(())
}

#[test]
fn a_judgment_needed_request_keeps_the_state_and_progress() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Reversible)?;
    world.hold(number, ExecutionJudgment::Maintain)?;
    let requests = world.reconsider(1, 1)?;
    assert_eq!(
        requests.iter().map(|(_, r)| r.effect).collect::<Vec<_>>(),
        vec![JudgmentRequestEffect::JudgmentNeeded]
    );
    assert_eq!(world.operating(number)?, ExecutionState::Maintained);
    assert_eq!(progress_allowed(world.record(number)?), Ok(()));
    assert_eq!(
        allowed_judgments(world.record(number)?),
        vec![
            ExecutionJudgment::Maintain,
            ExecutionJudgment::Restrict,
            ExecutionJudgment::Stop
        ]
    );
    let resume = world.judgment_command(OWNER, number, ExecutionJudgment::Resume)?;
    assert_eq!(world.decide(resume), Err(ExecutionError::ResumeNotStopped));
    world.progress(number, false)?;
    assert!(
        world.open(number)?.is_some(),
        "progress never closes a request"
    );
    // A held judgment in the new round closes it.
    world.hold(number, ExecutionJudgment::Restrict)?;
    assert_eq!(world.open(number)?, None);
    assert_eq!(world.operating(number)?, ExecutionState::Restricted);

    // Without any earlier hold the state stays not judged.
    let fresh = world.register(Reversibility::Reversible)?;
    world.reconsider(2, 1)?;
    assert_eq!(world.operating(fresh)?, ExecutionState::NotJudged);
    assert_eq!(progress_allowed(world.record(fresh)?), Ok(()));
    Ok(())
}

#[test]
fn a_halting_request_after_a_held_stop_halts_again() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Unclassified)?;
    world.hold(number, ExecutionJudgment::Stop)?;
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    world.reconsider(1, 1)?;
    assert_eq!(world.operating(number)?, ExecutionState::Halted);
    assert_eq!(
        progress_allowed(world.record(number)?),
        Err(ExecutionError::Halted)
    );
    Ok(())
}

#[test]
fn a_held_stop_from_halted_is_stopped_and_then_needs_a_held_resume() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    world.reconsider(1, 1)?;
    world.hold(number, ExecutionJudgment::Stop)?;
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    assert_eq!(world.open(number)?, None);
    assert_eq!(
        progress_allowed(world.record(number)?),
        Err(ExecutionError::Stopped)
    );
    assert_eq!(
        allowed_judgments(world.record(number)?),
        vec![ExecutionJudgment::Stop, ExecutionJudgment::Resume]
    );
    let maintain = world.judgment_command(OWNER, number, ExecutionJudgment::Maintain)?;
    assert_eq!(
        world.decide(maintain),
        Err(ExecutionError::StoppedNeedsResume)
    );
    world.hold(number, ExecutionJudgment::Resume)?;
    assert_eq!(world.operating(number)?, ExecutionState::Resumed);
    assert_eq!(progress_allowed(world.record(number)?), Ok(()));
    Ok(())
}

// ── judgments while halted ──────────────────────────────────────────────────

#[test]
fn a_halted_execution_takes_only_stop_or_resume() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    world.reconsider(1, 1)?;
    assert_eq!(
        allowed_judgments(world.record(number)?),
        vec![ExecutionJudgment::Stop, ExecutionJudgment::Resume]
    );
    for judgment in [ExecutionJudgment::Maintain, ExecutionJudgment::Restrict] {
        let command = world.judgment_command(OWNER, number, judgment)?;
        assert_eq!(
            world.decide(command),
            Err(ExecutionError::HaltedNeedsJudgment)
        );
    }
    for judgment in [ExecutionJudgment::Stop, ExecutionJudgment::Resume] {
        let command = world.judgment_command(OWNER, number, judgment)?;
        assert_eq!(world.decide(command).map(|events| events.len()), Ok(1));
    }
    // Resume still needs its risk and conditions.
    let command = StateJudgment {
        conditions: None,
        ..world.judgment_command(OWNER, number, ExecutionJudgment::Resume)?
    };
    assert_eq!(
        world.decide(command),
        Err(ExecutionError::ConditionsRequired)
    );
    // Non-judges are refused before any state rule.
    let command = world.judgment_command(MEMBER, number, ExecutionJudgment::Maintain)?;
    assert_eq!(world.decide(command), Err(ExecutionError::NotJudge));
    Ok(())
}

#[test]
fn only_every_required_judge_stating_resume_after_the_request_resumes() -> Result<(), ExecutionError>
{
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    world.reconsider(1, 1)?;
    // One judge alone: pending, still halted and refused.
    let events = world.judge(OWNER, number, ExecutionJudgment::Resume)?;
    assert_eq!(events.len(), 1);
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    assert_eq!(world.operating(number)?, ExecutionState::Halted);
    assert_eq!(world.progress(number, false), Err(ExecutionError::Halted));
    // Differing judgments: still halted.
    let events = world.judge(REL, number, ExecutionJudgment::Stop)?;
    assert_eq!(held(&events), None);
    assert_eq!(world.status(number)?, pending(PendingReason::Differ));
    assert_eq!(world.operating(number)?, ExecutionState::Halted);
    // Every judge's latest statement the same Resume: held in this batch.
    let events = world.judge(REL, number, ExecutionJudgment::Resume)?;
    assert_eq!(
        held(&events).map(|h| (h.round, h.judgment)),
        Some((2, ExecutionJudgment::Resume))
    );
    assert_eq!(world.operating(number)?, ExecutionState::Resumed);
    assert_eq!(world.open(number)?, None);
    world.progress(number, false)?;
    world.progress(number, true)?;
    Ok(())
}

#[test]
fn statements_before_the_request_never_count_after_it() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Reversible)?;
    // Round 1: the owner states Maintain, then the reconsideration opens.
    world.judge(OWNER, number, ExecutionJudgment::Maintain)?;
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    world.reconsider(1, 1)?;
    assert_eq!(world.status(number)?, RoundStatus::NotStated);
    assert!(world.record(number)?.current_round_statements().is_empty());
    // The related member's Maintain does not complete the closed round.
    let events = world.judge(REL, number, ExecutionJudgment::Maintain)?;
    assert_eq!(held(&events), None);
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    assert_eq!(world.operating(number)?, ExecutionState::NotJudged);
    let events = world.judge(OWNER, number, ExecutionJudgment::Maintain)?;
    assert_eq!(
        held(&events).map(|h| (h.round, h.judgment)),
        Some((2, ExecutionJudgment::Maintain))
    );
    Ok(())
}

#[test]
fn a_command_read_before_the_request_conflicts() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    let stale_judgment = world.judgment_command(OWNER, number, ExecutionJudgment::Stop)?;
    let stale_progress = RecordProgress {
        topic_id: id(TOPIC),
        number,
        version: world.record(number)?.version,
        recorded_by: id(REL),
        note: r(200),
        completes: false,
    };
    world.reconsider(1, 1)?;
    assert_eq!(world.decide(stale_judgment), Err(ExecutionError::Conflict));
    assert_eq!(
        decide_record_progress(&world.facts, &world.state, stale_progress),
        Err(ExecutionError::Conflict)
    );
    Ok(())
}

#[test]
fn judges_added_while_a_request_is_open_must_also_state() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(Reversibility::Irreversible)?;
    world.reconsider(1, 1)?;
    relate(&mut world.facts, MEMBER);
    world.judge(OWNER, number, ExecutionJudgment::Resume)?;
    let events = world.judge(REL, number, ExecutionJudgment::Resume)?;
    assert_eq!(held(&events), None);
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    assert_eq!(world.operating(number)?, ExecutionState::Halted);
    assert!(world.open(number)?.is_some());
    let events = world.judge(MEMBER, number, ExecutionJudgment::Resume)?;
    assert_eq!(
        held(&events).map(|h| h.statements.len()),
        Some(3),
        "every current judge counted"
    );
    assert_eq!(world.operating(number)?, ExecutionState::Resumed);
    Ok(())
}

// ── event facts ─────────────────────────────────────────────────────────────

#[test]
fn the_request_belongs_to_its_execution_and_topic_and_notifies_current_members_only() {
    let event = request_in(1, 50, JudgmentRequestEffect::Halted);
    assert_eq!(event.execution_id(), id(50));
    assert_eq!(event.topic_id(), id(TOPIC));
    let mut topic = facts();
    let event = DomainEvent::Execution(event);
    assert_eq!(notification_topic(&event), Some(id(TOPIC)));
    for principal in [OWNER, REL, MEMBER] {
        assert_eq!(
            notification_decision(id(principal), &event, &topic, &[], &[], None),
            NotificationDecision::Execution
        );
    }
    assert_eq!(
        notification_decision(id(OUTSIDER), &event, &topic, &[], &[], None),
        NotificationDecision::None
    );
    let mut other_topic = topic.clone();
    other_topic.topic_id = id(TOPIC + 1);
    assert_eq!(
        notification_decision(id(OWNER), &event, &other_topic, &[], &[], None),
        NotificationDecision::None
    );
    // The request never moves the topic version.
    evolve_topic_access(&mut topic, &event, 100);
    assert_eq!(topic.version, 7);
}

#[test]
fn freeze_refusal_messages_are_frozen() {
    for (error, message) in [
        (
            ExecutionError::Halted,
            "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.",
        ),
        (
            ExecutionError::HaltedNeedsJudgment,
            "A halted execution can only be stopped or resumed.",
        ),
        (
            ExecutionError::ResumeNotStopped,
            "Only a stopped execution can be resumed.",
        ),
    ] {
        assert_eq!(error.to_string(), message);
    }
}
