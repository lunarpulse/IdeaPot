// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Officialization decision table: consensus gates the record, ownership grants nothing.
use ideapot_domain::{
    access::TopicAccessFacts, agreement::*, canonicalize, topic::ContentRef, DomainEvent,
};
use ideapot_kernel::Uuid;

const TOPIC: u128 = 1;
/// Topic owner; a member but deliberately not related.
const OWNER: u128 = 2;
const ALICE: u128 = 3;
const BORIS: u128 = 4;
/// Member who is not related to the decision.
const CHLOE: u128 = 5;
const OUTSIDER: u128 = 6;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn r(n: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version,
    }
}
fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: id(TOPIC),
        members: [id(OWNER), id(ALICE), id(BORIS), id(CHLOE)].into(),
        related: [id(ALICE), id(BORIS)].into(),
        version: 7,
    }
}
fn decision_id() -> Uuid {
    decision_stream_id(id(TOPIC))
}
fn proposed() -> DecisionState {
    let mut state = DecisionState::default();
    evolve(
        &mut state,
        &DomainEvent::DecisionProposed(DecisionProposed {
            schema_version: 1,
            decision_id: decision_id(),
            topic_id: id(TOPIC),
            topic_version: 7,
            wording: r(10, 1),
            conditions: Some(r(11, 1)),
            uncertainty: None,
            proposed_by: id(ALICE),
            premises: None,
        }),
    );
    state
}
fn revised() -> DecisionState {
    let mut state = proposed();
    evolve(
        &mut state,
        &DomainEvent::DecisionRevised(DecisionRevised {
            schema_version: 1,
            decision_id: decision_id(),
            topic_id: id(TOPIC),
            topic_version: 7,
            wording_version: 2,
            wording: r(20, 1),
            conditions: None,
            uncertainty: Some(r(21, 1)),
            reason: r(22, 1),
            revised_by: id(BORIS),
            premises: None,
        }),
    );
    state
}
fn stated(
    statement_id: u128,
    member: u128,
    wording_version: u64,
    topic_version: u64,
    position: DecisionPosition,
) -> DecisionStatementRecorded {
    DecisionStatementRecorded {
        schema_version: 1,
        statement_id: id(statement_id),
        decision_id: decision_id(),
        topic_id: id(TOPIC),
        member: id(member),
        wording_version,
        topic_version,
        position,
        reason: r(statement_id + 100, 1),
        audience: StatementAudience::Holder,
    }
}
fn both_agree(wording_version: u64, topic_version: u64) -> Vec<DecisionStatementRecorded> {
    vec![
        stated(
            40,
            ALICE,
            wording_version,
            topic_version,
            DecisionPosition::Agree,
        ),
        stated(
            41,
            BORIS,
            wording_version,
            topic_version,
            DecisionPosition::Agree,
        ),
    ]
}
fn command(by: u128) -> OfficializeDecision {
    OfficializeDecision {
        decision_id: decision_id(),
        topic_id: id(TOPIC),
        topic_version: 7,
        wording_version: 1,
        officialized_by: id(by),
    }
}

#[test]
fn official_stream_is_deterministic_topic_specific_and_not_the_decision_stream() {
    let first = official_stream_id(id(TOPIC));
    assert_eq!(first, official_stream_id(id(TOPIC)));
    assert_ne!(first, official_stream_id(id(TOPIC + 100)));
    assert_ne!(first, decision_stream_id(id(TOPIC)));
    assert_ne!(first, id(TOPIC));
    assert_eq!(first.get_version_num(), 5);
}

#[test]
fn any_related_member_officializes_the_agreed_refs_without_the_owner() -> Result<(), AgreementError>
{
    let decision = proposed();
    let official = OfficialState::default();
    let statements = both_agree(1, 7);
    // Boris is related but neither the owner nor the proposer.
    let event =
        decide_officialize_decision(&facts(), &decision, &official, &statements, command(BORIS))?;
    assert_eq!(
        event,
        DecisionOfficialized {
            schema_version: 1,
            official_version: 1,
            decision_id: decision_id(),
            topic_id: id(TOPIC),
            wording_version: 1,
            topic_version: 7,
            wording: r(10, 1),
            conditions: Some(r(11, 1)),
            uncertainty: None,
            agreements: vec![
                OfficialAgreement {
                    member: id(ALICE),
                    statement_id: id(40),
                },
                OfficialAgreement {
                    member: id(BORIS),
                    statement_id: id(41),
                },
            ],
            officialized_by: id(BORIS),
        }
    );
    // The references are exactly the current wording's, never copies.
    let current = decision
        .current
        .as_ref()
        .ok_or(AgreementError::NoDecision)?;
    assert_eq!(event.wording, current.wording);
    assert_eq!(event.conditions, current.conditions);
    assert_eq!(event.uncertainty, current.uncertainty);
    // The owner, not related, holds no extra right to officialize.
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &statements, command(OWNER)),
        Err(AgreementError::NotRelated)
    );
    Ok(())
}

#[test]
fn agreements_follow_the_related_set_order_not_the_ledger_order() -> Result<(), AgreementError> {
    let statements = vec![
        stated(50, BORIS, 1, 7, DecisionPosition::Agree),
        stated(51, ALICE, 1, 7, DecisionPosition::Agree),
    ];
    let event = decide_officialize_decision(
        &facts(),
        &proposed(),
        &OfficialState::default(),
        &statements,
        command(ALICE),
    )?;
    assert_eq!(
        event.agreements,
        vec![
            OfficialAgreement {
                member: id(ALICE),
                statement_id: id(51),
            },
            OfficialAgreement {
                member: id(BORIS),
                statement_id: id(50),
            },
        ]
    );
    Ok(())
}

#[test]
fn the_last_agree_after_a_hold_is_the_recorded_statement() -> Result<(), AgreementError> {
    let statements = vec![
        stated(60, ALICE, 1, 7, DecisionPosition::Agree),
        stated(61, BORIS, 1, 7, DecisionPosition::Agree),
        stated(62, ALICE, 1, 7, DecisionPosition::Hold),
        stated(63, ALICE, 1, 7, DecisionPosition::Agree),
    ];
    let event = decide_officialize_decision(
        &facts(),
        &proposed(),
        &OfficialState::default(),
        &statements,
        command(ALICE),
    )?;
    assert_eq!(
        event.agreements,
        vec![
            OfficialAgreement {
                member: id(ALICE),
                statement_id: id(63),
            },
            OfficialAgreement {
                member: id(BORIS),
                statement_id: id(61),
            },
        ]
    );
    Ok(())
}

#[test]
fn only_current_related_members_may_officialize() {
    let decision = proposed();
    let official = OfficialState::default();
    let statements = both_agree(1, 7);
    for by in [CHLOE, OUTSIDER, OWNER] {
        assert_eq!(
            decide_officialize_decision(&facts(), &decision, &official, &statements, command(by)),
            Err(AgreementError::NotRelated),
            "{by}"
        );
    }
    // Relatedness never grants membership.
    let mut removed = facts();
    removed.members.remove(&id(ALICE));
    assert_eq!(
        decide_officialize_decision(&removed, &decision, &official, &statements, command(ALICE)),
        Err(AgreementError::NotRelated)
    );
}

#[test]
fn decision_identity_and_observed_versions_are_checked_first() {
    let decision = proposed();
    let official = OfficialState::default();
    let statements = both_agree(1, 7);
    let mut other_decision = command(ALICE);
    other_decision.decision_id = decision_stream_id(id(TOPIC + 100));
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &statements, other_decision),
        Err(AgreementError::InvalidDecisionId)
    );
    let mut other_topic = command(ALICE);
    other_topic.topic_id = id(TOPIC + 100);
    other_topic.decision_id = decision_stream_id(id(TOPIC + 100));
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &statements, other_topic),
        Err(AgreementError::InvalidDecisionId)
    );
    assert_eq!(
        decide_officialize_decision(
            &facts(),
            &DecisionState::default(),
            &official,
            &[],
            command(ALICE)
        ),
        Err(AgreementError::NoDecision)
    );
    let mut stale_topic = command(ALICE);
    stale_topic.topic_version = 6;
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &statements, stale_topic),
        Err(AgreementError::Conflict)
    );
    let mut stale_wording = command(ALICE);
    stale_wording.wording_version = 2;
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &statements, stale_wording),
        Err(AgreementError::Conflict)
    );
}

#[test]
fn anything_short_of_explicit_agreement_by_every_related_member_is_refused() {
    let decision = proposed();
    let official = OfficialState::default();
    let cases = [
        (
            "hold",
            vec![
                stated(40, ALICE, 1, 7, DecisionPosition::Agree),
                stated(41, BORIS, 1, 7, DecisionPosition::Hold),
            ],
        ),
        (
            "dissent",
            vec![
                stated(40, ALICE, 1, 7, DecisionPosition::Agree),
                stated(41, BORIS, 1, 7, DecisionPosition::Dissent),
            ],
        ),
        (
            "silence",
            vec![stated(40, ALICE, 1, 7, DecisionPosition::Agree)],
        ),
        (
            "agree then dissent",
            vec![
                stated(40, ALICE, 1, 7, DecisionPosition::Agree),
                stated(41, BORIS, 1, 7, DecisionPosition::Agree),
                stated(42, BORIS, 1, 7, DecisionPosition::Dissent),
            ],
        ),
        (
            "earlier topic version",
            vec![
                stated(40, ALICE, 1, 7, DecisionPosition::Agree),
                stated(41, BORIS, 1, 6, DecisionPosition::Agree),
            ],
        ),
        (
            "non-related member's agreement does not substitute",
            vec![
                stated(40, ALICE, 1, 7, DecisionPosition::Agree),
                stated(41, OWNER, 1, 7, DecisionPosition::Agree),
                stated(42, CHLOE, 1, 7, DecisionPosition::Agree),
            ],
        ),
    ];
    for (name, statements) in cases {
        assert_eq!(
            decide_officialize_decision(
                &facts(),
                &decision,
                &official,
                &statements,
                command(ALICE)
            ),
            Err(AgreementError::NotConsensus),
            "{name}"
        );
    }
    // Agreement on an earlier wording does not carry over to the revision.
    let mut on_revision = command(ALICE);
    on_revision.wording_version = 2;
    assert_eq!(
        decide_officialize_decision(
            &facts(),
            &revised(),
            &official,
            &both_agree(1, 7),
            on_revision
        ),
        Err(AgreementError::NotConsensus)
    );
    // One related member's agreement is never consensus.
    let mut alone = facts();
    alone.related.remove(&id(BORIS));
    assert_eq!(
        decide_officialize_decision(
            &alone,
            &decision,
            &official,
            &[stated(40, ALICE, 1, 7, DecisionPosition::Agree)],
            command(ALICE)
        ),
        Err(AgreementError::NotConsensus)
    );
}

#[test]
fn the_same_wording_at_the_same_topic_version_is_already_official() -> Result<(), AgreementError> {
    let decision = proposed();
    let statements = both_agree(1, 7);
    let mut official = OfficialState::default();
    let first =
        decide_officialize_decision(&facts(), &decision, &official, &statements, command(ALICE))?;
    evolve_official(&mut official, &DomainEvent::DecisionOfficialized(first));
    for by in [ALICE, BORIS] {
        assert_eq!(
            decide_officialize_decision(&facts(), &decision, &official, &statements, command(by)),
            Err(AgreementError::AlreadyOfficial)
        );
    }
    // The official check precedes the consensus check.
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &[], command(ALICE)),
        Err(AgreementError::AlreadyOfficial)
    );
    Ok(())
}

#[test]
fn a_new_topic_version_or_wording_officializes_the_next_version() -> Result<(), AgreementError> {
    let mut official = OfficialState::default();
    let first = decide_officialize_decision(
        &facts(),
        &proposed(),
        &official,
        &both_agree(1, 7),
        command(ALICE),
    )?;
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(first.clone()),
    );

    // Same wording, new topic version, everyone stated again.
    let mut advanced = facts();
    advanced.version = 8;
    let mut statements = both_agree(1, 7);
    statements.extend([
        stated(70, ALICE, 1, 8, DecisionPosition::Agree),
        stated(71, BORIS, 1, 8, DecisionPosition::Agree),
    ]);
    let mut at_eight = command(BORIS);
    at_eight.topic_version = 8;
    // Earlier-version statements alone are not consensus at the new version.
    assert_eq!(
        decide_officialize_decision(
            &advanced,
            &proposed(),
            &official,
            &both_agree(1, 7),
            at_eight.clone()
        ),
        Err(AgreementError::NotConsensus)
    );
    let second =
        decide_officialize_decision(&advanced, &proposed(), &official, &statements, at_eight)?;
    assert_eq!(second.official_version, 2);
    assert_eq!(second.wording_version, 1);
    assert_eq!(second.topic_version, 8);
    assert_eq!(second.wording, first.wording);
    assert_eq!(
        second
            .agreements
            .iter()
            .map(|a| a.statement_id)
            .collect::<Vec<_>>(),
        vec![id(70), id(71)]
    );
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(second.clone()),
    );

    // Revised wording, everyone agreed on it.
    let mut on_revision = command(ALICE);
    on_revision.topic_version = 8;
    on_revision.wording_version = 2;
    let third = decide_officialize_decision(
        &advanced,
        &revised(),
        &official,
        &both_agree(2, 8),
        on_revision,
    )?;
    assert_eq!(third.official_version, 3);
    assert_eq!(third.wording_version, 2);
    assert_eq!(third.wording, r(20, 1));
    assert_eq!(third.conditions, None);
    assert_eq!(third.uncertainty, Some(r(21, 1)));
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(third.clone()),
    );
    assert_eq!(official.records, vec![first, second, third]);
    Ok(())
}

#[test]
fn evolve_official_keeps_ledger_order_and_ignores_other_events() -> Result<(), AgreementError> {
    let mut official = OfficialState::default();
    let statements = both_agree(1, 7);
    let record = decide_officialize_decision(
        &facts(),
        &proposed(),
        &official,
        &statements,
        command(ALICE),
    )?;
    for statement in &statements {
        evolve_official(
            &mut official,
            &DomainEvent::DecisionStatementRecorded(statement.clone()),
        );
    }
    assert_eq!(official, OfficialState::default());
    let mut later = record.clone();
    later.official_version = 2;
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(record.clone()),
    );
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(later.clone()),
    );
    assert_eq!(official.records, vec![record, later.clone()]);
    assert_eq!(official.records.last(), Some(&later));
    // The decision fold does not treat an official record as wording.
    let mut decision = proposed();
    evolve(&mut decision, &DomainEvent::DecisionOfficialized(later));
    assert_eq!(decision, proposed());
    Ok(())
}

#[test]
fn official_stream_version_counts_folded_events_apart_from_the_record_sequence(
) -> Result<(), AgreementError> {
    let mut official = OfficialState::default();
    assert_eq!(official.version, 0);
    let statements = both_agree(1, 7);
    let first = decide_officialize_decision(
        &facts(),
        &proposed(),
        &official,
        &statements,
        command(ALICE),
    )?;
    // Events from other streams never move the official stream version.
    for statement in &statements {
        evolve_official(
            &mut official,
            &DomainEvent::DecisionStatementRecorded(statement.clone()),
        );
    }
    assert_eq!(official.version, 0);
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(first.clone()),
    );
    assert_eq!(official.version, 1);
    let mut second = first.clone();
    second.official_version = 2;
    evolve_official(&mut official, &DomainEvent::DecisionOfficialized(second));
    assert_eq!(official.version, 2);
    assert_eq!(official.records.len(), 2);

    // The next record number follows the records, never the stream version:
    // other official-stream events (5.8 reconsideration) advance only `version`.
    let ahead = OfficialState {
        records: vec![first],
        version: 3,
    };
    let mut advanced = facts();
    advanced.version = 8;
    let mut at_eight = command(BORIS);
    at_eight.topic_version = 8;
    let next = decide_officialize_decision(
        &advanced,
        &proposed(),
        &ahead,
        &[
            stated(70, ALICE, 1, 8, DecisionPosition::Agree),
            stated(71, BORIS, 1, 8, DecisionPosition::Agree),
        ],
        at_eight,
    )?;
    assert_eq!(next.official_version, 2);
    Ok(())
}

#[test]
fn refusal_messages_are_frozen() {
    assert_eq!(
        AgreementError::NotConsensus.to_string(),
        "Officializing requires explicit agreement from every related member on the current wording at the current topic version."
    );
    assert_eq!(
        AgreementError::AlreadyOfficial.to_string(),
        "This wording is already official at the current topic version."
    );
}

#[test]
fn canonical_payload_keys_are_in_name_order() -> Result<(), AgreementError> {
    let event = decide_officialize_decision(
        &facts(),
        &proposed(),
        &OfficialState::default(),
        &both_agree(1, 7),
        command(ALICE),
    )?;
    let bytes = canonicalize(&DomainEvent::DecisionOfficialized(event));
    let bytes = bytes.as_bytes();
    let key = |name: &str| {
        // Map keys are length-prefixed; the prefix keeps `wording` from matching `wording_version`.
        let mut needle = (name.len() as u64).to_be_bytes().to_vec();
        needle.extend_from_slice(name.as_bytes());
        bytes
            .windows(needle.len())
            .position(|window| window == needle.as_slice())
    };
    let order = [
        "DecisionOfficialized",
        "agreements",
        "conditions",
        "decision_id",
        "official_version",
        "officialized_by",
        "schema_version",
        "topic_id",
        "topic_version",
        "wording",
        "wording_version",
    ]
    .map(key);
    assert!(order.iter().all(Option::is_some), "{order:?}");
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
    // `uncertainty` is absent when not stated; nested agreement maps keep member before id.
    assert_eq!(key("uncertainty"), None);
    assert!(matches!(
        (key("member"), key("statement_id")),
        (Some(member), Some(statement)) if member < statement
    ));
    Ok(())
}

/// Story 5.5: every refinement is the ordinary revision of the observed
/// wording; nothing marks it as wording-only.
fn refine(by: u128, decision: &DecisionState) -> Result<DecisionRevised, AgreementError> {
    decide_revise_decision(
        &facts(),
        decision,
        &[],
        ReviseDecision {
            decision_id: decision_id(),
            topic_id: id(TOPIC),
            topic_version: 7,
            wording_version: 1,
            // Only the wording reference differs from v1 (a typo fix).
            wording: r(30, 1),
            conditions: Some(r(11, 1)),
            uncertainty: None,
            reason: r(31, 1),
            revised_by: id(by),
            premises: Vec::new(),
        },
    )
}

/// The sorted top-level map keys of canonical bytes holding one map.
fn canonical_keys(bytes: &[u8]) -> Option<Vec<String>> {
    fn length(bytes: &[u8]) -> Option<(usize, &[u8])> {
        let (head, rest) = bytes.split_first_chunk::<8>()?;
        Some((usize::try_from(u64::from_be_bytes(*head)).ok()?, rest))
    }
    let (_version, rest) = bytes.split_first()?;
    let (tag, rest) = rest.split_first()?;
    if *tag != b'm' {
        return None;
    }
    let (count, mut rest) = length(rest)?;
    let mut keys = Vec::new();
    for _ in 0..count {
        let (key_length, after) = length(rest)?;
        let (key, after) = after.split_at_checked(key_length)?;
        let (value_length, after) = length(after)?;
        let (_value, after) = after.split_at_checked(value_length)?;
        keys.push(String::from_utf8(key.to_vec()).ok()?);
        rest = after;
    }
    rest.is_empty().then_some(keys)
}

#[test]
fn a_refinement_replaces_the_agreed_wording_and_voids_its_consensus() -> Result<(), AgreementError>
{
    let agreed = proposed();
    let statements = both_agree(1, 7);
    let related = facts().related;
    assert_eq!(
        consensus(&related, Some(1), 7, &statements).outcome,
        ConsensusOutcome::Consensus
    );
    let revision = refine(BORIS, &agreed)?;
    assert_eq!(revision.wording_version, 2);
    assert_eq!(revision.wording, r(30, 1));
    assert_eq!(revision.premises, None);
    let mut decision = agreed.clone();
    evolve(&mut decision, &DomainEvent::DecisionRevised(revision));
    // The agreed version stays as the earlier version, untouched.
    assert_eq!(
        decision.earlier_versions,
        agreed.current.clone().into_iter().collect::<Vec<_>>()
    );
    let official = OfficialState::default();
    // The agreed (now earlier) wording can no longer be officialized ...
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &statements, command(ALICE)),
        Err(AgreementError::Conflict)
    );
    // ... and the refinement cannot be officialized before restatement.
    let mut on_refinement = command(ALICE);
    on_refinement.wording_version = 2;
    assert_eq!(
        decide_officialize_decision(&facts(), &decision, &official, &statements, on_refinement),
        Err(AgreementError::NotConsensus)
    );
    let tally = consensus(&related, Some(2), 7, &statements);
    assert_eq!(
        tally.outcome,
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::AgreementMissing)
    );
    assert_eq!((tally.agree, tally.not_stated), (0, 2));
    Ok(())
}

#[test]
fn identical_content_is_still_a_new_version_that_needs_restatement() -> Result<(), AgreementError> {
    let agreed = proposed();
    let current = agreed.current.clone().ok_or(AgreementError::NoDecision)?;
    // The domain has no same-content exemption: the observed refs again are v2.
    let revision = decide_revise_decision(
        &facts(),
        &agreed,
        &[],
        ReviseDecision {
            decision_id: decision_id(),
            topic_id: id(TOPIC),
            topic_version: 7,
            wording_version: 1,
            wording: current.wording.clone(),
            conditions: current.conditions.clone(),
            uncertainty: current.uncertainty.clone(),
            reason: r(31, 1),
            revised_by: id(ALICE),
            premises: Vec::new(),
        },
    )?;
    assert_eq!(revision.wording_version, 2);
    let tally = consensus(&facts().related, Some(2), 7, &both_agree(1, 7));
    assert_eq!(
        tally.outcome,
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::AgreementMissing)
    );
    assert_eq!(tally.not_stated, 2);
    Ok(())
}

#[test]
fn a_restated_refinement_becomes_the_next_official_version_and_the_first_stays(
) -> Result<(), AgreementError> {
    let agreed = proposed();
    let mut official = OfficialState::default();
    let first = decide_officialize_decision(
        &facts(),
        &agreed,
        &official,
        &both_agree(1, 7),
        command(ALICE),
    )?;
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(first.clone()),
    );
    let revision = refine(ALICE, &agreed)?;
    let mut decision = agreed;
    evolve(&mut decision, &DomainEvent::DecisionRevised(revision));
    let mut on_refinement = command(BORIS);
    on_refinement.wording_version = 2;
    // Before restatement the official record stays the only one.
    assert_eq!(
        decide_officialize_decision(
            &facts(),
            &decision,
            &official,
            &both_agree(1, 7),
            on_refinement.clone()
        ),
        Err(AgreementError::NotConsensus)
    );
    let mut statements = both_agree(1, 7);
    statements.extend([
        stated(80, ALICE, 2, 7, DecisionPosition::Agree),
        stated(81, BORIS, 2, 7, DecisionPosition::Agree),
    ]);
    let second =
        decide_officialize_decision(&facts(), &decision, &official, &statements, on_refinement)?;
    assert_eq!(second.official_version, 2);
    assert_eq!(second.wording_version, 2);
    assert_eq!(second.wording, r(30, 1));
    assert_eq!(second.conditions, Some(r(11, 1)));
    assert_eq!(
        second.agreements,
        vec![
            OfficialAgreement {
                member: id(ALICE),
                statement_id: id(80),
            },
            OfficialAgreement {
                member: id(BORIS),
                statement_id: id(81),
            },
        ]
    );
    evolve_official(
        &mut official,
        &DomainEvent::DecisionOfficialized(second.clone()),
    );
    // The first official version keeps the v1 references and v1 agreements.
    assert_eq!(official.records, vec![first.clone(), second]);
    assert_eq!(first.wording_version, 1);
    assert_eq!(first.wording, r(10, 1));
    assert_eq!(
        first
            .agreements
            .iter()
            .map(|agreement| agreement.statement_id)
            .collect::<Vec<_>>(),
        vec![id(40), id(41)]
    );
    Ok(())
}

#[test]
fn a_refinement_event_has_exactly_the_revision_keys_and_no_marker() -> Result<(), AgreementError> {
    let revision = refine(BORIS, &proposed())?;
    let bytes = canonicalize(&revision);
    // Absent options (`uncertainty`, `premises`) are omitted, as for any revision.
    assert_eq!(
        canonical_keys(bytes.as_bytes()).unwrap_or_default(),
        [
            "conditions",
            "decision_id",
            "reason",
            "revised_by",
            "schema_version",
            "topic_id",
            "topic_version",
            "wording",
            "wording_version",
        ]
    );
    // A revision with every option present names only the frozen field set.
    let full = DecisionRevised {
        uncertainty: Some(r(32, 1)),
        premises: Some(vec![id(33)]),
        ..revision
    };
    assert_eq!(
        canonical_keys(canonicalize(&full).as_bytes()).unwrap_or_default(),
        [
            "conditions",
            "decision_id",
            "premises",
            "reason",
            "revised_by",
            "schema_version",
            "topic_id",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version",
        ]
    );
    Ok(())
}
