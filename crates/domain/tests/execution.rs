// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Execution decision table: registration against the current official record,
//! progress refusal at one point, and joint judgments that hold only when every
//! required judge states the same judgment in the current round.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{
        decision_stream_id, evolve_official, official_stream_id, DecisionOfficialized,
        OfficialState,
    },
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

fn zero(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 0,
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

fn remove(facts: &mut TopicAccessFacts, member: u128) {
    facts.members.remove(&id(member));
    facts.related.remove(&id(member));
    facts.version += 1;
}

/// A topic with one official record, folded the way the application folds it.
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

    fn register_command(&mut self, by: u128, assignee: u128) -> RegisterExecution {
        let execution_id = self.fresh();
        RegisterExecution {
            execution_id,
            topic_id: id(TOPIC),
            topic_version: self.facts.version,
            registered_by: id(by),
            name: r(100),
            description: r(101),
            assignee: id(assignee),
            official_version: 1,
            official_event_id: id(900),
            reversibility: Reversibility::Reversible,
        }
    }

    fn apply(&mut self, event: &ExecutionEvent) -> Result<Uuid, ExecutionError> {
        let event_id = self.fresh();
        evolve(&mut self.state, event_id, event)?;
        Ok(event_id)
    }

    fn register(&mut self, by: u128, assignee: u128) -> Result<u64, ExecutionError> {
        let command = self.register_command(by, assignee);
        let event = decide_register_execution(&self.facts, &self.official, &self.state, command)?;
        self.apply(&event)?;
        u64::try_from(self.state.executions.len()).map_err(|_| ExecutionError::OutOfOrder)
    }

    fn record(&self, number: u64) -> Result<&ExecutionRecord, ExecutionError> {
        self.state
            .get(number)
            .ok_or(ExecutionError::NoSuchExecution)
    }

    fn progress_command(
        &self,
        by: u128,
        number: u64,
        completes: bool,
    ) -> Result<RecordProgress, ExecutionError> {
        Ok(RecordProgress {
            topic_id: id(TOPIC),
            number,
            version: self.record(number)?.version,
            recorded_by: id(by),
            note: r(200),
            completes,
        })
    }

    fn progress(
        &mut self,
        by: u128,
        number: u64,
        completes: bool,
    ) -> Result<ExecutionEvent, ExecutionError> {
        let command = self.progress_command(by, number, completes)?;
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
    /// command assigned. Returns the statement id and the folded events.
    fn judge(
        &mut self,
        judge: u128,
        number: u64,
        judgment: ExecutionJudgment,
    ) -> Result<(Uuid, Vec<ExecutionEvent>), ExecutionError> {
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
        Ok((statement_id, events))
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

// ── stream ──────────────────────────────────────────────────────────────────

#[test]
fn execution_stream_is_deterministic_topic_specific_and_apart_from_other_streams() {
    let stream = execution_stream_id(id(TOPIC));
    assert_eq!(stream, execution_stream_id(id(TOPIC)));
    assert_ne!(stream, execution_stream_id(id(TOPIC + 1)));
    assert_ne!(stream, id(TOPIC));
    assert_ne!(stream, decision_stream_id(id(TOPIC)));
    assert_ne!(stream, official_stream_id(id(TOPIC)));
}

// ── registration ────────────────────────────────────────────────────────────

#[test]
fn a_related_member_registers_numbered_executions_linked_to_the_current_official_record(
) -> Result<(), ExecutionError> {
    let mut world = World::new();
    let command = world.register_command(REL, OWNER);
    let execution_id = command.execution_id;
    let event = decide_register_execution(&world.facts, &world.official, &world.state, command)?;
    assert_eq!(
        event,
        ExecutionEvent::ExecutionRegistered(ExecutionRegistered {
            execution_id,
            number: 1,
            topic_id: id(TOPIC),
            topic_version: 7,
            registered_by: id(REL),
            name: r(100),
            description: r(101),
            assignee: id(OWNER),
            official_version: 1,
            official_event_id: id(900),
            reversibility: Reversibility::Reversible,
        })
    );
    assert_eq!(event.execution_id(), execution_id);
    assert_eq!(event.topic_id(), id(TOPIC));
    world.apply(&event)?;

    let mut second = world.register_command(OWNER, REL);
    second.reversibility = Reversibility::Unclassified;
    let event = decide_register_execution(&world.facts, &world.official, &world.state, second)?;
    let ExecutionEvent::ExecutionRegistered(registered) = &event else {
        return Err(ExecutionError::OutOfOrder);
    };
    assert_eq!(registered.number, 2);
    assert_eq!(registered.reversibility, Reversibility::Unclassified);
    world.apply(&event)?;
    assert_eq!(world.state.version, 2);
    assert_eq!(
        world
            .state
            .executions
            .iter()
            .map(|record| (record.registered.number, record.version))
            .collect::<Vec<_>>(),
        vec![(1, 1), (2, 1)]
    );
    assert_eq!(world.state.get(0), None);
    assert_eq!(world.state.get(3), None);
    Ok(())
}

#[test]
fn only_current_related_members_register() {
    let mut world = World::new();
    let mut owner_unrelated = world.facts.clone();
    owner_unrelated.related.remove(&id(OWNER));
    for (facts, by) in [
        (world.facts.clone(), MEMBER),
        (world.facts.clone(), OUTSIDER),
        (owner_unrelated, OWNER),
    ] {
        let command = world.register_command(by, REL);
        assert_eq!(
            decide_register_execution(&facts, &world.official, &world.state, command),
            Err(ExecutionError::NotRelated)
        );
    }
}

#[test]
fn registration_needs_current_topic_and_official_versions() {
    let mut world = World::new();
    let mut stale = world.register_command(REL, OWNER);
    stale.topic_version = 6;
    assert_eq!(
        decide_register_execution(&world.facts, &world.official, &world.state, stale),
        Err(ExecutionError::Conflict)
    );

    let command = world.register_command(REL, OWNER);
    assert_eq!(
        decide_register_execution(
            &world.facts,
            &OfficialState::default(),
            &world.state,
            command
        ),
        Err(ExecutionError::NoOfficialContent)
    );

    // Official v2 was recorded after the screen showed v1.
    let command = world.register_command(REL, OWNER);
    assert_eq!(
        decide_register_execution(&world.facts, &official(2), &world.state, command),
        Err(ExecutionError::Conflict)
    );

    // The link is the official record number, never the official stream version.
    let ahead = OfficialState {
        records: vec![official_record(1)],
        version: 3,
    };
    let command = world.register_command(REL, OWNER);
    assert!(decide_register_execution(&world.facts, &ahead, &world.state, command).is_ok());
    let mut by_stream_version = world.register_command(REL, OWNER);
    by_stream_version.official_version = 3;
    assert_eq!(
        decide_register_execution(&world.facts, &ahead, &world.state, by_stream_version),
        Err(ExecutionError::Conflict)
    );
}

#[test]
fn the_assignee_is_a_current_related_member_and_content_is_versioned() {
    let mut world = World::new();
    for assignee in [MEMBER, OUTSIDER] {
        let command = world.register_command(REL, assignee);
        assert_eq!(
            decide_register_execution(&world.facts, &world.official, &world.state, command),
            Err(ExecutionError::InvalidAssignee)
        );
    }
    let mut no_name = world.register_command(REL, OWNER);
    no_name.name = zero(100);
    assert_eq!(
        decide_register_execution(&world.facts, &world.official, &world.state, no_name),
        Err(ExecutionError::InvalidContentReference)
    );
    let mut no_description = world.register_command(REL, OWNER);
    no_description.description = zero(101);
    assert_eq!(
        decide_register_execution(&world.facts, &world.official, &world.state, no_description),
        Err(ExecutionError::InvalidContentReference)
    );
}

// ── progress ────────────────────────────────────────────────────────────────

#[test]
fn related_members_and_a_member_assignee_record_progress_and_completion(
) -> Result<(), ExecutionError> {
    let mut world = World::new();
    // The assignee is related at registration and later loses relatedness.
    relate(&mut world.facts, MEMBER);
    let number = world.register(REL, MEMBER)?;
    world.facts.related.remove(&id(MEMBER));
    let progress = world.progress(MEMBER, number, false)?;
    let execution_id = world.record(number)?.registered.execution_id;
    assert_eq!(
        progress,
        ExecutionEvent::ExecutionProgressRecorded(ExecutionProgressRecorded {
            execution_id,
            topic_id: id(TOPIC),
            recorded_by: id(MEMBER),
            note: r(200),
        })
    );
    world.progress(OWNER, number, false)?;
    let completed = world.progress(REL, number, true)?;
    assert_eq!(
        completed,
        ExecutionEvent::ExecutionCompleted(ExecutionCompleted {
            execution_id,
            topic_id: id(TOPIC),
            completed_by: id(REL),
            note: r(200),
        })
    );
    let record = world.record(number)?;
    assert_eq!(record.version, 4);
    assert_eq!(record.progress.len(), 2);
    assert!(record.completed.is_some());
    assert_eq!(world.state.version, 4);
    Ok(())
}

#[test]
fn others_cannot_record_progress() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    for by in [MEMBER, OUTSIDER] {
        let command = world.progress_command(by, number, false)?;
        assert_eq!(
            decide_record_progress(&world.facts, &world.state, command),
            Err(ExecutionError::NotRecorder)
        );
    }
    // A removed assignee is no longer a recorder.
    relate(&mut world.facts, MEMBER);
    let assigned = world.register(REL, MEMBER)?;
    remove(&mut world.facts, MEMBER);
    let command = world.progress_command(MEMBER, assigned, false)?;
    assert_eq!(
        decide_record_progress(&world.facts, &world.state, command),
        Err(ExecutionError::NotRecorder)
    );
    let missing = RecordProgress {
        number: 9,
        ..world.progress_command(REL, number, false)?
    };
    assert_eq!(
        decide_record_progress(&world.facts, &world.state, missing),
        Err(ExecutionError::NoSuchExecution)
    );
    Ok(())
}

#[test]
fn progress_needs_the_current_execution_version_and_a_versioned_note() -> Result<(), ExecutionError>
{
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    let stale = world.progress_command(REL, number, false)?;
    world.progress(OWNER, number, false)?;
    assert_eq!(
        decide_record_progress(&world.facts, &world.state, stale),
        Err(ExecutionError::Conflict)
    );
    // Another execution's writes do not stale this one.
    let other = world.register(REL, OWNER)?;
    let current = world.progress_command(REL, number, false)?;
    world.progress(REL, other, false)?;
    assert!(decide_record_progress(&world.facts, &world.state, current).is_ok());
    let mut unversioned = world.progress_command(REL, number, false)?;
    unversioned.note = zero(200);
    assert_eq!(
        decide_record_progress(&world.facts, &world.state, unversioned),
        Err(ExecutionError::InvalidContentReference)
    );
    Ok(())
}

#[test]
fn completion_closes_progress_and_judgments() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    world.progress(REL, number, true)?;
    for completes in [false, true] {
        let command = world.progress_command(OWNER, number, completes)?;
        assert_eq!(
            decide_record_progress(&world.facts, &world.state, command),
            Err(ExecutionError::Completed)
        );
    }
    let command = world.judgment_command(OWNER, number, ExecutionJudgment::Stop)?;
    assert_eq!(world.decide(command), Err(ExecutionError::Completed));
    assert_eq!(
        progress_allowed(world.record(number)?),
        Err(ExecutionError::Completed)
    );
    assert!(allowed_judgments(world.record(number)?).is_empty());
    Ok(())
}

#[test]
fn a_stopped_execution_refuses_progress_and_a_restricted_one_allows_it(
) -> Result<(), ExecutionError> {
    let mut world = World::new();
    let stopped = world.register(REL, OWNER)?;
    world.judge(OWNER, stopped, ExecutionJudgment::Stop)?;
    world.judge(REL, stopped, ExecutionJudgment::Stop)?;
    assert_eq!(world.operating(stopped)?, ExecutionState::Stopped);
    for completes in [false, true] {
        let command = world.progress_command(REL, stopped, completes)?;
        assert_eq!(
            decide_record_progress(&world.facts, &world.state, command),
            Err(ExecutionError::Stopped)
        );
    }

    let restricted = world.register(REL, OWNER)?;
    world.judge(OWNER, restricted, ExecutionJudgment::Restrict)?;
    world.judge(REL, restricted, ExecutionJudgment::Restrict)?;
    assert_eq!(world.operating(restricted)?, ExecutionState::Restricted);
    assert_eq!(progress_allowed(world.record(restricted)?), Ok(()));
    world.progress(OWNER, restricted, false)?;
    Ok(())
}

// ── judgments ───────────────────────────────────────────────────────────────

#[test]
fn only_required_judges_state_judgments() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    for judge in [MEMBER, OUTSIDER] {
        let command = world.judgment_command(judge, number, ExecutionJudgment::Stop)?;
        assert_eq!(world.decide(command), Err(ExecutionError::NotJudge));
    }
    // The owner judges as the product owner even when not related…
    world.facts.related.remove(&id(OWNER));
    let command = world.judgment_command(OWNER, number, ExecutionJudgment::Stop)?;
    assert!(world.decide(command).is_ok());
    // …but not after leaving the topic.
    remove(&mut world.facts, OWNER);
    let command = world.judgment_command(OWNER, number, ExecutionJudgment::Stop)?;
    assert_eq!(world.decide(command), Err(ExecutionError::NotJudge));
    let missing = StateJudgment {
        number: 5,
        ..world.judgment_command(REL, number, ExecutionJudgment::Stop)?
    };
    assert_eq!(world.decide(missing), Err(ExecutionError::NoSuchExecution));
    Ok(())
}

#[test]
fn a_single_or_differing_statement_is_pending_and_the_last_same_statement_holds(
) -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    assert_eq!(world.status(number)?, RoundStatus::NotStated);

    let (owner_stop, events) = world.judge(OWNER, number, ExecutionJudgment::Stop)?;
    assert_eq!(events.len(), 1);
    let ExecutionEvent::ExecutionJudgmentStated(stated) = &events[0] else {
        return Err(ExecutionError::OutOfOrder);
    };
    assert_eq!(stated.round, 1);
    assert_eq!(stated.topic_version, 7);
    assert_eq!(stated.judge, id(OWNER));
    assert_eq!(stated.conditions, Some(r(301)));
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    assert_eq!(world.operating(number)?, ExecutionState::NotJudged);
    assert_eq!(progress_allowed(world.record(number)?), Ok(()));

    let (_, events) = world.judge(REL, number, ExecutionJudgment::Maintain)?;
    assert_eq!(events.len(), 1);
    assert_eq!(world.status(number)?, pending(PendingReason::Differ));
    assert_eq!(world.operating(number)?, ExecutionState::NotJudged);

    // The related member changes their statement; only the latest counts.
    let (rel_stop, events) = world.judge(REL, number, ExecutionJudgment::Stop)?;
    assert_eq!(events.len(), 2);
    assert_eq!(
        held(&events),
        Some(&ExecutionJudgmentHeld {
            execution_id: world.record(number)?.registered.execution_id,
            topic_id: id(TOPIC),
            topic_version: 7,
            round: 1,
            judgment: ExecutionJudgment::Stop,
            statements: vec![
                HeldStatement {
                    judge: id(OWNER),
                    statement_id: owner_stop,
                },
                HeldStatement {
                    judge: id(REL),
                    statement_id: rel_stop,
                },
            ],
        })
    );
    let record = world.record(number)?;
    assert_eq!(record.round(), 2);
    // Registered, three statements and the hold.
    assert_eq!(record.version, 5);
    assert_eq!(record.statements.len(), 3);
    assert_eq!(world.status(number)?, RoundStatus::NotStated);
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    Ok(())
}

#[test]
fn restating_the_same_judgment_counts_once_and_closed_rounds_never_count(
) -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    world.judge(OWNER, number, ExecutionJudgment::Maintain)?;
    let (latest, events) = world.judge(OWNER, number, ExecutionJudgment::Maintain)?;
    assert_eq!(events.len(), 1, "one judge alone never holds");
    let (_, events) = world.judge(REL, number, ExecutionJudgment::Maintain)?;
    let statements = held(&events).map(|held| held.statements.clone());
    assert_eq!(
        statements.as_ref().map(|s| s[0].statement_id),
        Some(latest),
        "the latest statement of the owner is the one that counted"
    );

    // Round 2: round-1 statements do not count toward a new hold.
    let (_, events) = world.judge(REL, number, ExecutionJudgment::Maintain)?;
    assert_eq!(events.len(), 1);
    let ExecutionEvent::ExecutionJudgmentStated(stated) = &events[0] else {
        return Err(ExecutionError::OutOfOrder);
    };
    assert_eq!(stated.round, 2);
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    assert_eq!(world.record(number)?.current_round_statements().len(), 1);
    // A later differing statement leaves the held state in place.
    world.judge(OWNER, number, ExecutionJudgment::Stop)?;
    assert_eq!(world.status(number)?, pending(PendingReason::Differ));
    assert_eq!(world.operating(number)?, ExecutionState::Maintained);
    Ok(())
}

#[test]
fn stop_then_resume_needs_the_same_joint_judgment() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    // Resume is only for a stopped execution.
    let resume = world.judgment_command(OWNER, number, ExecutionJudgment::Resume)?;
    assert_eq!(world.decide(resume), Err(ExecutionError::ResumeNotStopped));
    assert_eq!(
        allowed_judgments(world.record(number)?),
        vec![
            ExecutionJudgment::Maintain,
            ExecutionJudgment::Restrict,
            ExecutionJudgment::Stop
        ]
    );

    world.judge(OWNER, number, ExecutionJudgment::Stop)?;
    world.judge(REL, number, ExecutionJudgment::Stop)?;
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    assert_eq!(
        allowed_judgments(world.record(number)?),
        vec![ExecutionJudgment::Stop, ExecutionJudgment::Resume]
    );
    for judgment in [ExecutionJudgment::Maintain, ExecutionJudgment::Restrict] {
        let command = world.judgment_command(OWNER, number, judgment)?;
        assert_eq!(
            world.decide(command),
            Err(ExecutionError::StoppedNeedsResume)
        );
    }

    let (_, events) = world.judge(OWNER, number, ExecutionJudgment::Resume)?;
    assert_eq!(events.len(), 1);
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    assert_eq!(
        progress_allowed(world.record(number)?),
        Err(ExecutionError::Stopped)
    );

    let (_, events) = world.judge(REL, number, ExecutionJudgment::Resume)?;
    assert_eq!(
        held(&events).map(|h| (h.round, h.judgment)),
        Some((2, ExecutionJudgment::Resume))
    );
    assert_eq!(world.operating(number)?, ExecutionState::Resumed);
    assert_eq!(progress_allowed(world.record(number)?), Ok(()));
    world.progress(REL, number, false)?;
    // Resumed is not stopped: resuming again is refused.
    let resume = world.judgment_command(OWNER, number, ExecutionJudgment::Resume)?;
    assert_eq!(world.decide(resume), Err(ExecutionError::ResumeNotStopped));
    Ok(())
}

#[test]
fn maintain_restrict_and_resume_need_conditions_and_stop_does_not() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    for judgment in [ExecutionJudgment::Maintain, ExecutionJudgment::Restrict] {
        let command = StateJudgment {
            conditions: None,
            ..world.judgment_command(OWNER, number, judgment)?
        };
        assert_eq!(
            world.decide(command),
            Err(ExecutionError::ConditionsRequired)
        );
    }
    let stop = StateJudgment {
        conditions: None,
        ..world.judgment_command(OWNER, number, ExecutionJudgment::Stop)?
    };
    let statement_id = stop.statement_id;
    let events = world.decide(stop)?;
    evolve(&mut world.state, statement_id, &events[0])?;
    world.judge(REL, number, ExecutionJudgment::Stop)?;
    let resume = StateJudgment {
        conditions: None,
        ..world.judgment_command(OWNER, number, ExecutionJudgment::Resume)?
    };
    assert_eq!(
        world.decide(resume),
        Err(ExecutionError::ConditionsRequired)
    );
    Ok(())
}

#[test]
fn judgments_need_current_versions_and_versioned_content() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    let stale_execution = world.judgment_command(OWNER, number, ExecutionJudgment::Stop)?;
    world.judge(REL, number, ExecutionJudgment::Maintain)?;
    assert_eq!(world.decide(stale_execution), Err(ExecutionError::Conflict));

    let stale_topic = StateJudgment {
        topic_version: 6,
        ..world.judgment_command(OWNER, number, ExecutionJudgment::Stop)?
    };
    assert_eq!(world.decide(stale_topic), Err(ExecutionError::Conflict));

    for (reason, conditions, review_condition) in [
        (zero(300), Some(r(301)), r(302)),
        (r(300), Some(zero(301)), r(302)),
        (r(300), Some(r(301)), zero(302)),
    ] {
        let command = StateJudgment {
            reason,
            conditions,
            review_condition,
            ..world.judgment_command(OWNER, number, ExecutionJudgment::Maintain)?
        };
        assert_eq!(
            world.decide(command),
            Err(ExecutionError::InvalidContentReference)
        );
    }
    Ok(())
}

// ── required judges and round status ────────────────────────────────────────

#[test]
fn required_judges_are_the_member_owner_and_every_related_member() {
    let facts = facts();
    assert_eq!(
        required_judges(id(OWNER), &facts),
        RequiredJudges {
            owner: id(OWNER),
            owner_is_member: true,
            judges: [id(OWNER), id(REL)].into(),
        }
    );
    let mut unrelated_owner = facts.clone();
    unrelated_owner.related.remove(&id(OWNER));
    assert_eq!(
        required_judges(id(OWNER), &unrelated_owner).judges,
        [id(OWNER), id(REL)].into()
    );
    let mut absent_owner = facts.clone();
    remove(&mut absent_owner, OWNER);
    assert_eq!(
        required_judges(id(OWNER), &absent_owner),
        RequiredJudges {
            owner: id(OWNER),
            owner_is_member: false,
            judges: [id(REL)].into(),
        }
    );
}

#[test]
fn a_related_member_added_mid_round_or_after_a_hold_must_also_state() -> Result<(), ExecutionError>
{
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    world.judge(OWNER, number, ExecutionJudgment::Maintain)?;
    world.judge(REL, number, ExecutionJudgment::Maintain)?;
    assert_eq!(world.operating(number)?, ExecutionState::Maintained);

    // Added after the hold: the recorded hold stays.
    relate(&mut world.facts, MEMBER);
    assert_eq!(world.status(number)?, RoundStatus::NotStated);
    assert_eq!(world.operating(number)?, ExecutionState::Maintained);
    assert_eq!(world.record(number)?.held.len(), 1);

    world.judge(OWNER, number, ExecutionJudgment::Restrict)?;
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    let (_, events) = world.judge(REL, number, ExecutionJudgment::Restrict)?;
    assert!(held(&events).is_none(), "the added member has not stated");
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    let (_, events) = world.judge(MEMBER, number, ExecutionJudgment::Restrict)?;
    let restricted = held(&events).ok_or(ExecutionError::OutOfOrder)?;
    assert_eq!(restricted.round, 2);
    assert_eq!(
        restricted
            .statements
            .iter()
            .map(|s| s.judge)
            .collect::<Vec<_>>(),
        vec![id(OWNER), id(REL), id(MEMBER)]
    );
    assert_eq!(world.operating(number)?, ExecutionState::Restricted);

    // Added mid-round: the round now waits for them too.
    world.facts.related.remove(&id(MEMBER));
    world.judge(OWNER, number, ExecutionJudgment::Stop)?;
    relate(&mut world.facts, MEMBER);
    let (_, events) = world.judge(REL, number, ExecutionJudgment::Stop)?;
    assert!(held(&events).is_none());
    assert_eq!(world.status(number)?, pending(PendingReason::Missing));
    let (_, events) = world.judge(MEMBER, number, ExecutionJudgment::Stop)?;
    assert_eq!(held(&events).map(|h| h.statements.len()), Some(3));
    Ok(())
}

#[test]
fn removing_a_differing_judge_never_holds_by_itself() -> Result<(), ExecutionError> {
    let mut world = World::new();
    relate(&mut world.facts, MEMBER);
    let number = world.register(REL, OWNER)?;
    let (owner_stop, _) = world.judge(OWNER, number, ExecutionJudgment::Stop)?;
    world.judge(REL, number, ExecutionJudgment::Stop)?;
    world.judge(MEMBER, number, ExecutionJudgment::Maintain)?;
    assert_eq!(world.status(number)?, pending(PendingReason::Differ));

    remove(&mut world.facts, MEMBER);
    assert_eq!(world.status(number)?, pending(PendingReason::JudgesChanged));
    assert_eq!(world.operating(number)?, ExecutionState::NotJudged);
    assert!(world.record(number)?.held.is_empty());

    // A remaining judge states again: now it holds with the current judges.
    let (rel_again, events) = world.judge(REL, number, ExecutionJudgment::Stop)?;
    assert_eq!(
        held(&events).map(|h| h.statements.clone()),
        Some(vec![
            HeldStatement {
                judge: id(OWNER),
                statement_id: owner_stop,
            },
            HeldStatement {
                judge: id(REL),
                statement_id: rel_again,
            },
        ])
    );
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    Ok(())
}

#[test]
fn nothing_holds_without_the_owner_as_a_member_or_with_one_judge() -> Result<(), ExecutionError> {
    let mut world = World::new();
    relate(&mut world.facts, MEMBER);
    let number = world.register(REL, OWNER)?;
    remove(&mut world.facts, OWNER);
    let (_, events) = world.judge(REL, number, ExecutionJudgment::Stop)?;
    assert!(held(&events).is_none());
    let (_, events) = world.judge(MEMBER, number, ExecutionJudgment::Stop)?;
    assert!(held(&events).is_none(), "related members alone never hold");
    assert_eq!(
        world.status(number)?,
        pending(PendingReason::OwnerNotMember)
    );
    assert_eq!(world.operating(number)?, ExecutionState::NotJudged);

    // The owner is the only judge: a judgment is never made alone.
    let mut lone = World::new();
    let number = lone.register(REL, OWNER)?;
    remove(&mut lone.facts, REL);
    let (_, events) = lone.judge(OWNER, number, ExecutionJudgment::Stop)?;
    assert!(held(&events).is_none(), "the owner alone never holds");
    assert_eq!(lone.status(number)?, pending(PendingReason::TooFewJudges));
    Ok(())
}

#[test]
fn pending_reasons_follow_their_priority() -> Result<(), ExecutionError> {
    let mut world = World::new();
    relate(&mut world.facts, MEMBER);
    let number = world.register(REL, OWNER)?;
    world.judge(OWNER, number, ExecutionJudgment::Stop)?;
    world.judge(REL, number, ExecutionJudgment::Maintain)?;
    // Differ outranks Missing (MEMBER has not stated).
    assert_eq!(world.status(number)?, pending(PendingReason::Differ));
    let record = world.record(number)?.clone();

    // TooFewJudges outranks Differ: the owner alone remains with a removed
    // judge's differing statement.
    let mut only_owner = world.facts.clone();
    only_owner.related = [id(OWNER)].into();
    assert_eq!(
        round_status(&record, &required_judges(id(OWNER), &only_owner)),
        pending(PendingReason::TooFewJudges)
    );
    // OwnerNotMember outranks TooFewJudges.
    let mut no_owner = only_owner.clone();
    no_owner.members.remove(&id(OWNER));
    no_owner.related = [id(REL)].into();
    assert_eq!(
        round_status(&record, &required_judges(id(OWNER), &no_owner)),
        pending(PendingReason::OwnerNotMember)
    );
    // Missing outranks JudgesChanged: everyone stated alike so far but one is missing.
    let mut agreeing = World::new();
    relate(&mut agreeing.facts, MEMBER);
    let n = agreeing.register(REL, OWNER)?;
    agreeing.judge(OWNER, n, ExecutionJudgment::Stop)?;
    agreeing.judge(REL, n, ExecutionJudgment::Stop)?;
    assert_eq!(agreeing.status(n)?, pending(PendingReason::Missing));
    Ok(())
}

#[test]
fn operating_state_changes_only_through_held_judgments() -> Result<(), ExecutionError> {
    let mut world = World::new();
    let number = world.register(REL, OWNER)?;
    assert_eq!(world.operating(number)?, ExecutionState::NotJudged);
    world.judge(OWNER, number, ExecutionJudgment::Stop)?;
    assert_eq!(world.operating(number)?, ExecutionState::NotJudged);
    world.judge(REL, number, ExecutionJudgment::Stop)?;
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    world.judge(REL, number, ExecutionJudgment::Resume)?;
    assert_eq!(world.operating(number)?, ExecutionState::Stopped);
    world.judge(OWNER, number, ExecutionJudgment::Resume)?;
    assert_eq!(world.operating(number)?, ExecutionState::Resumed);
    world.judge(OWNER, number, ExecutionJudgment::Maintain)?;
    world.judge(REL, number, ExecutionJudgment::Maintain)?;
    assert_eq!(world.operating(number)?, ExecutionState::Maintained);
    assert_eq!(world.record(number)?.round(), 4);
    Ok(())
}

#[test]
fn unclassified_executions_are_treated_as_irreversible() {
    assert!(!treated_as_irreversible(Reversibility::Reversible));
    assert!(treated_as_irreversible(Reversibility::Irreversible));
    assert!(treated_as_irreversible(Reversibility::Unclassified));
}

// ── evolve ──────────────────────────────────────────────────────────────────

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

fn held_in(round: u64, execution_id: u128) -> ExecutionEvent {
    ExecutionEvent::ExecutionJudgmentHeld(ExecutionJudgmentHeld {
        execution_id: id(execution_id),
        topic_id: id(TOPIC),
        topic_version: 7,
        round,
        judgment: ExecutionJudgment::Stop,
        statements: Vec::new(),
    })
}

fn progress_of(execution_id: u128) -> ExecutionEvent {
    ExecutionEvent::ExecutionProgressRecorded(ExecutionProgressRecorded {
        execution_id: id(execution_id),
        topic_id: id(TOPIC),
        recorded_by: id(REL),
        note: r(200),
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

#[test]
fn evolve_rejects_stream_order_violations() -> Result<(), ExecutionError> {
    let out_of_order = Err(ExecutionError::OutOfOrder);
    // Unknown execution, number gaps and duplicate ids.
    let mut state = ExecutionsState::default();
    assert_eq!(evolve(&mut state, id(1), &progress_of(50)), out_of_order);
    assert_eq!(evolve(&mut state, id(1), &registered(2, 50)), out_of_order);
    evolve(&mut state, id(1), &registered(1, 50))?;
    assert_eq!(evolve(&mut state, id(2), &registered(2, 50)), out_of_order);
    assert_eq!(evolve(&mut state, id(2), &registered(3, 51)), out_of_order);
    assert_eq!(evolve(&mut state, id(2), &stated_in(1, 51)), out_of_order);

    // Round mismatches.
    assert_eq!(evolve(&mut state, id(2), &stated_in(2, 50)), out_of_order);
    assert_eq!(evolve(&mut state, id(2), &held_in(2, 50)), out_of_order);
    evolve(&mut state, id(2), &stated_in(1, 50))?;
    evolve(&mut state, id(3), &held_in(1, 50))?;
    assert_eq!(evolve(&mut state, id(4), &stated_in(1, 50)), out_of_order);
    evolve(&mut state, id(4), &stated_in(2, 50))?;

    // Nothing after completion.
    evolve(&mut state, id(5), &completion_of(50))?;
    assert_eq!(evolve(&mut state, id(6), &progress_of(50)), out_of_order);
    assert_eq!(evolve(&mut state, id(6), &completion_of(50)), out_of_order);

    // Rejected events change nothing.
    assert_eq!(state.version, 5);
    let record = state.get(1).ok_or(ExecutionError::NoSuchExecution)?;
    assert_eq!(record.version, 5);
    assert_eq!(
        record.statements.iter().map(|s| s.0).collect::<Vec<_>>(),
        vec![id(2), id(4)]
    );
    assert_eq!(
        record.held.iter().map(|h| h.0).collect::<Vec<_>>(),
        vec![id(3)]
    );
    assert_eq!(record.completed.as_ref().map(|c| c.0), Some(id(5)));
    Ok(())
}

#[test]
fn evolve_counts_stream_and_per_execution_versions_separately() -> Result<(), ExecutionError> {
    let mut state = ExecutionsState::default();
    evolve(&mut state, id(1), &registered(1, 50))?;
    evolve(&mut state, id(2), &registered(2, 51))?;
    evolve(&mut state, id(3), &progress_of(50))?;
    evolve(&mut state, id(4), &progress_of(51))?;
    evolve(&mut state, id(5), &progress_of(51))?;
    assert_eq!(state.version, 5);
    assert_eq!(state.get(1).map(|r| r.version), Some(2));
    assert_eq!(state.get(2).map(|r| r.version), Some(3));
    assert_eq!(
        state
            .get(2)
            .map(|r| r.progress.iter().map(|p| p.0).collect::<Vec<_>>()),
        Some(vec![id(4), id(5)])
    );
    Ok(())
}

#[test]
fn refusal_messages_are_frozen() {
    for (error, message) in [
        (
            ExecutionError::NotRelated,
            "Only related members can register executions.",
        ),
        (
            ExecutionError::NoOfficialContent,
            "Register executions after the decision is official.",
        ),
        (
            ExecutionError::InvalidAssignee,
            "Choose a related member as the assignee.",
        ),
        (ExecutionError::NoSuchExecution, "There is no such execution."),
        (
            ExecutionError::NotRecorder,
            "Only related members and the assignee can record progress.",
        ),
        (
            ExecutionError::NotJudge,
            "Only the topic owner and related members can state a judgment on an execution.",
        ),
        (ExecutionError::Completed, "This execution is complete."),
        (
            ExecutionError::Stopped,
            "This execution is stopped. Progress and completion are recorded again only after every required judge states Resume.",
        ),
        (
            ExecutionError::ResumeNotStopped,
            "Only a stopped execution can be resumed.",
        ),
        (
            ExecutionError::StoppedNeedsResume,
            "A stopped execution can only be kept stopped or resumed.",
        ),
        (
            ExecutionError::ConditionsRequired,
            "State the risk and conditions for this judgment.",
        ),
    ] {
        assert_eq!(error.to_string(), message);
    }
}
