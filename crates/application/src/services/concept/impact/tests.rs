// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a meaning correction reaches, from hand-built ledgers: the targets of
//! the links and the one-step `DependsOn` relations active just before it,
//! the decision judgement, what a later change cannot move, the stale claim
//! links and the storage faults that fail the whole read.
use super::*;
use crate::{
    canonicalize, Actor, ActorKind, EventHeader, LedgerPosition, RecordedDomainEvent,
    TopicAccessFacts, TopicAccessSnapshot,
};
use ideapot_domain::agreement::{
    decision_stream_id, DecisionOfficialized, DecisionProposed, DecisionRevised,
};
use ideapot_domain::claim::{
    ClaimRecorded, ClaimRelated, ClaimReviewed, ContributionForm, EpistemicState, RelationKind,
};
use ideapot_domain::concept::{
    ConceptCreated, MeaningAdded, MeaningCorrected, MeaningEnd, MeaningLinkCorrected,
    MeaningLinkRecorded, MeaningLinkRetracted, RelationRecorded, RelationRetracted,
};
use ideapot_domain::topic::ContentRef;

const TOPIC: u128 = 1;
const OTHER_TOPIC: u128 = 2;
const MEMBER: u128 = 3;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

/// The ledger a test builds: events with the streams they sit on, in order.
struct Ledger {
    events: Vec<(Uuid, DomainEvent)>,
}

impl Ledger {
    fn new() -> Self {
        Self { events: Vec::new() }
    }

    fn on(&mut self, stream: Uuid, event: DomainEvent) -> &mut Self {
        self.events.push((stream, event));
        self
    }

    fn concept(&mut self, event: ConceptEvent) -> &mut Self {
        self.on(concept_stream_id(id(TOPIC)), DomainEvent::Concept(event))
    }

    fn claim(&mut self, n: u128) -> &mut Self {
        self.on(
            id(n),
            DomainEvent::ClaimRecorded(ClaimRecorded {
                proposal_origin: None,
                schema_version: 1,
                claim_id: id(n),
                topic_id: id(TOPIC),
                body: r(10_000 + n),
                form: ContributionForm::Claim,
                state: EpistemicState::ConditionalAssumption,
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                contributor: id(MEMBER),
                interprets: None,
            }),
        )
    }

    fn review(&mut self, n: u128) -> &mut Self {
        self.on(
            id(n),
            DomainEvent::ClaimReviewed(ClaimReviewed {
                schema_version: 1,
                claim_id: id(n),
                topic_id: id(TOPIC),
                state: EpistemicState::Uncertainty,
                evidence: Vec::new(),
                condition: None,
                result: r(30_000 + n),
                reviewer: id(MEMBER),
                interprets: None,
            }),
        )
    }

    fn depends(&mut self, from: u128, to: u128) -> &mut Self {
        self.on(
            id(from),
            DomainEvent::ClaimRelated(ClaimRelated {
                schema_version: 1,
                claim_id: id(from),
                topic_id: id(TOPIC),
                related_claim_id: id(to),
                kind: RelationKind::DependsOn,
                recorded_by: id(MEMBER),
            }),
        )
    }

    fn proposed(&mut self, premises: &[u128]) -> &mut Self {
        let topic = id(TOPIC);
        self.on(
            decision_stream_id(topic),
            DomainEvent::DecisionProposed(DecisionProposed {
                schema_version: 1,
                decision_id: decision_stream_id(topic),
                topic_id: topic,
                topic_version: 7,
                wording: r(3),
                conditions: None,
                uncertainty: None,
                proposed_by: id(MEMBER),
                premises: (!premises.is_empty())
                    .then(|| premises.iter().copied().map(id).collect()),
            }),
        )
    }

    fn revised(&mut self, wording_version: u64, premises: &[u128]) -> &mut Self {
        let topic = id(TOPIC);
        self.on(
            decision_stream_id(topic),
            DomainEvent::DecisionRevised(DecisionRevised {
                schema_version: 1,
                decision_id: decision_stream_id(topic),
                topic_id: topic,
                topic_version: 8,
                wording_version,
                wording: r(4),
                conditions: None,
                uncertainty: None,
                reason: r(5),
                revised_by: id(MEMBER),
                premises: (!premises.is_empty())
                    .then(|| premises.iter().copied().map(id).collect()),
            }),
        )
    }

    fn official(&mut self, official_version: u64, wording_version: u64) -> &mut Self {
        let topic = id(TOPIC);
        self.on(
            ideapot_domain::agreement::official_stream_id(topic),
            DomainEvent::DecisionOfficialized(DecisionOfficialized {
                schema_version: 1,
                official_version,
                decision_id: decision_stream_id(topic),
                topic_id: topic,
                wording_version,
                topic_version: 9,
                wording: r(3),
                conditions: None,
                uncertainty: None,
                agreements: Vec::new(),
                officialized_by: id(MEMBER),
            }),
        )
    }

    fn create(&mut self, concept: u64, meaning: u64) -> &mut Self {
        self.concept(ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: id(TOPIC),
            topic_version: 1,
            concept,
            meaning,
            version: 1,
            term: r(100 + u128::from(concept)),
            text: r(200 + u128::from(meaning)),
            author: id(MEMBER),
            sources: Vec::new(),
        }))
    }

    fn add(&mut self, concept: u64, meaning: u64) -> &mut Self {
        self.concept(ConceptEvent::MeaningAdded(MeaningAdded {
            topic_id: id(TOPIC),
            topic_version: 1,
            concept,
            meaning,
            version: 1,
            text: r(200 + u128::from(meaning)),
            author: id(MEMBER),
            sources: Vec::new(),
        }))
    }

    fn correct(&mut self, concept: u64, meaning: u64, previous: u64) -> &mut Self {
        self.concept(ConceptEvent::MeaningCorrected(MeaningCorrected {
            topic_id: id(TOPIC),
            topic_version: 2,
            concept,
            meaning,
            previous_version: previous,
            version: previous + 1,
            text: r(300 + u128::from(previous)),
            reason: r(400 + u128::from(previous)),
            author: id(MEMBER),
            sources: Vec::new(),
        }))
    }

    fn link(&mut self, link: u128, end: (u64, u64, u64), target: LinkTarget) -> &mut Self {
        self.concept(ConceptEvent::MeaningLinkRecorded(MeaningLinkRecorded {
            topic_id: id(TOPIC),
            topic_version: 2,
            link_id: id(link),
            version: 1,
            meaning: MeaningEnd {
                concept: end.0,
                meaning: end.1,
                version: end.2,
            },
            target,
            condition: None,
            author: id(MEMBER),
            sources: Vec::new(),
        }))
    }

    fn relink(
        &mut self,
        link: u128,
        previous: u64,
        end: (u64, u64, u64),
        target: LinkTarget,
    ) -> &mut Self {
        self.concept(ConceptEvent::MeaningLinkCorrected(MeaningLinkCorrected {
            topic_id: id(TOPIC),
            topic_version: 3,
            link_id: id(link),
            previous_version: previous,
            version: previous + 1,
            meaning: MeaningEnd {
                concept: end.0,
                meaning: end.1,
                version: end.2,
            },
            target,
            condition: None,
            reason: r(500),
            author: id(MEMBER),
            sources: Vec::new(),
        }))
    }

    fn unlink(&mut self, link: u128, previous: u64) -> &mut Self {
        self.concept(ConceptEvent::MeaningLinkRetracted(MeaningLinkRetracted {
            topic_id: id(TOPIC),
            topic_version: 3,
            link_id: id(link),
            previous_version: previous,
            reason: r(501),
            author: id(MEMBER),
        }))
    }

    /// A relation between two meanings, each `(concept, meaning, version)`.
    fn relate(
        &mut self,
        relation: u64,
        from: (u64, u64, u64),
        to: (u64, u64, u64),
        relation_type: RelationType,
    ) -> &mut Self {
        let end = |(concept, meaning, version): (u64, u64, u64)| MeaningEnd {
            concept,
            meaning,
            version,
        };
        self.concept(ConceptEvent::RelationRecorded(RelationRecorded {
            topic_id: id(TOPIC),
            topic_version: 2,
            relation,
            version: 1,
            from: end(from),
            to: end(to),
            relation_type,
            condition: None,
            author: id(MEMBER),
            sources: Vec::new(),
        }))
    }

    fn unrelate(&mut self, relation: u64) -> &mut Self {
        self.concept(ConceptEvent::RelationRetracted(RelationRetracted {
            topic_id: id(TOPIC),
            topic_version: 3,
            relation,
            previous_version: 1,
            reason: r(502),
            author: id(MEMBER),
        }))
    }

    fn snapshot(&self) -> WorkbenchSnapshot {
        let events = self
            .events
            .iter()
            .enumerate()
            .map(|(index, (stream, event))| RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: id(9_000 + index as u128),
                    causation_id: id(1),
                    correlation_id: id(1),
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: id(MEMBER).to_string(),
                    },
                    recorded_at: 100 + index as i64,
                    stream_id: *stream,
                    payload: canonicalize(event),
                },
                event: event.clone(),
            })
            .collect();
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: id(TOPIC),
                    members: [id(MEMBER)].into(),
                    related: [id(MEMBER)].into(),
                    version: 12,
                },
                authorization_position: LedgerPosition(0),
            },
            events,
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        }
    }

    /// The event id of the `index`-th event of the ledger.
    fn event(&self, index: usize) -> Uuid {
        id(9_000 + index as u128)
    }

    fn impact(&self) -> ConceptImpact {
        ConceptImpact::of_unvalidated(&self.snapshot()).expect("the ledger folds")
    }
}

const P: u128 = 10;
const Q: u128 = 11;
const OUTSIDE: u128 = 12;

fn claim_link(claim: u128, version: u64) -> LinkTarget {
    LinkTarget::Claim {
        claim_id: id(claim),
        version,
    }
}

/// Meanings 1 (concept 1), 2 (concept 2) and 3 (concept 3); claims P, Q (P
/// depends on Q) and OUTSIDE; the decision wording 1 with premise P,
/// official 1.
fn base() -> Ledger {
    let mut ledger = Ledger::new();
    ledger
        .create(1, 1)
        .create(2, 2)
        .create(3, 3)
        .claim(P)
        .claim(Q)
        .claim(OUTSIDE)
        .depends(P, Q)
        .proposed(&[P])
        .official(1, 1);
    ledger
}

#[test]
fn a_correction_reaches_exactly_the_targets_of_the_links_active_just_before_it() {
    let mut ledger = base();
    let official = LinkTarget::Official {
        official_version: 1,
        wording_version: 1,
        topic_version: 9,
    };
    ledger
        .link(1, (1, 1, 1), claim_link(P, 1))
        .link(2, (1, 1, 1), claim_link(OUTSIDE, 1))
        .link(
            3,
            (1, 1, 1),
            LinkTarget::Statement {
                statement: 1,
                version: 1,
            },
        )
        .link(4, (1, 1, 1), LinkTarget::Decision { wording_version: 1 })
        .link(5, (1, 1, 1), official)
        // Meaning 2 depends on meaning 1; meaning 3 depends on meaning 2
        // (never followed), meaning 3 disputes meaning 1 and meaning 2 is
        // related to it (not a dependence); a retracted dependence is gone.
        .relate(1, (2, 2, 1), (1, 1, 1), RelationType::DependsOn)
        .relate(2, (3, 3, 1), (2, 2, 1), RelationType::DependsOn)
        .relate(3, (3, 3, 1), (1, 1, 1), RelationType::Disputes)
        .relate(4, (3, 3, 1), (1, 1, 1), RelationType::RelatedTo)
        .relate(5, (3, 3, 1), (1, 1, 1), RelationType::DependsOn)
        .unrelate(5);
    let first = ledger.events.len();
    ledger.correct(1, 1, 1);
    // Everything recorded after the correction leaves its reach alone.
    ledger
        .link(6, (1, 1, 2), claim_link(Q, 1))
        .relate(6, (3, 3, 1), (1, 1, 2), RelationType::DependsOn)
        .unlink(1, 1);
    let impact = ledger.impact();
    let correction = impact
        .correction(ledger.event(first))
        .expect("the correction");
    assert_eq!(
        (
            correction.concept,
            correction.meaning,
            correction.previous_version,
            correction.version
        ),
        (1, 1, 1, 2)
    );
    assert_eq!(correction.position, first);
    let reach = &correction.reach;
    let mut claims = vec![(id(P), 1), (id(OUTSIDE), 1)];
    claims.sort();
    assert_eq!(reach.claims, claims);
    assert_eq!(reach.wordings, [1]);
    assert_eq!(reach.officials, [1]);
    assert_eq!(reach.statements, [(1, 1)]);
    // Only the first-step DependsOn of meaning 2 (relation 1) and meaning
    // 3's relation 5 was retracted before the correction; relation 2 is a
    // dependence of meaning 3 on meaning 2, never of meaning 1.
    assert_eq!(reach.dependents, [(2, 2)]);
    assert_eq!(
        reach.decision,
        DecisionReach::Reached {
            claims: vec![id(P)],
            wording_versions: vec![1],
            official_versions: vec![1],
        }
    );
    assert_eq!(impact.corrections.len(), 1);
}

#[test]
fn a_link_made_after_a_correction_is_reached_only_by_the_next_correction() {
    let mut ledger = base();
    ledger.correct(1, 1, 1);
    ledger.link(1, (1, 1, 2), claim_link(P, 1));
    ledger.correct(1, 1, 2);
    let impact = ledger.impact();
    let [first, second] = impact.corrections.as_slice() else {
        panic!("two corrections")
    };
    assert_eq!(first.reach.claims, []);
    assert_eq!(first.reach.decision, DecisionReach::None);
    assert_eq!(second.reach.claims, [(id(P), 1)]);
    assert!(matches!(
        second.reach.decision,
        DecisionReach::Reached { .. }
    ));
}

#[test]
fn a_retracted_or_corrected_link_reaches_only_what_it_points_at_just_before() {
    let mut ledger = base();
    ledger
        .link(1, (1, 1, 1), claim_link(P, 1))
        .link(2, (1, 1, 1), claim_link(Q, 1))
        .unlink(1, 1)
        .relink(2, 1, (1, 1, 1), claim_link(OUTSIDE, 1));
    ledger.correct(1, 1, 1);
    let impact = ledger.impact();
    let correction = &impact.corrections[0];
    assert_eq!(correction.reach.claims, [(id(OUTSIDE), 1)]);
    assert_eq!(correction.reach.decision, DecisionReach::None);
}

#[test]
fn a_link_outside_the_premise_chain_or_to_a_replaced_version_is_not_a_decision_reach() {
    // Outside the chain of the current wording.
    let mut ledger = base();
    ledger
        .link(1, (1, 1, 1), claim_link(OUTSIDE, 1))
        .correct(1, 1, 1);
    assert_eq!(
        ledger.impact().corrections[0].reach.decision,
        DecisionReach::None
    );

    // A chain claim reached through `DependsOn` counts.
    let mut ledger = base();
    ledger.link(1, (1, 1, 1), claim_link(Q, 1)).correct(1, 1, 1);
    assert_eq!(
        ledger.impact().corrections[0].reach.decision,
        DecisionReach::Reached {
            claims: vec![id(Q)],
            wording_versions: vec![1],
            official_versions: Vec::new(),
        }
    );

    // The wording was revised after the link: version 1 is neither the
    // current wording nor the wording of the official record (version 1 is
    // official, so it still counts as the official record's wording).
    let mut ledger = base();
    ledger
        .link(1, (1, 1, 1), LinkTarget::Decision { wording_version: 1 })
        .revised(2, &[P])
        .correct(1, 1, 1);
    assert!(matches!(
        ledger.impact().corrections[0].reach.decision,
        DecisionReach::Reached { .. }
    ));

    // Without an official record, a replaced wording is not watched.
    let mut ledger = Ledger::new();
    ledger
        .create(1, 1)
        .claim(P)
        .proposed(&[P])
        .link(1, (1, 1, 1), LinkTarget::Decision { wording_version: 1 })
        .revised(2, &[P])
        .correct(1, 1, 1);
    assert_eq!(
        ledger.impact().corrections[0].reach.decision,
        DecisionReach::None
    );

    // An official version that is no longer the current record.
    let mut ledger = base();
    ledger
        .link(
            1,
            (1, 1, 1),
            LinkTarget::Official {
                official_version: 1,
                wording_version: 1,
                topic_version: 9,
            },
        )
        .revised(2, &[P])
        .official(2, 2)
        .correct(1, 1, 1);
    // Official 1 is replaced and wording 1 is no longer watched.
    assert_eq!(
        ledger.impact().corrections[0].reach.decision,
        DecisionReach::None
    );
}

#[test]
fn a_decision_without_an_official_record_still_reaches_through_the_current_wording() {
    let mut ledger = Ledger::new();
    ledger
        .create(1, 1)
        .claim(P)
        .proposed(&[P])
        .link(1, (1, 1, 1), claim_link(P, 1))
        .correct(1, 1, 1);
    assert_eq!(
        ledger.impact().corrections[0].reach.decision,
        DecisionReach::Reached {
            claims: vec![id(P)],
            wording_versions: vec![1],
            official_versions: Vec::new(),
        }
    );
}

#[test]
fn a_cut_short_chain_leaves_an_unhit_claim_undetermined_and_a_hit_claim_reached() {
    // A chain deeper than the cap: claim 20 is the premise and claim 20 + n
    // depends on claim 20 + n + 1; the last claims are cut off.
    let depth = ideapot_domain::agreement::premise::MAX_CHAIN_DEPTH as u128 + 2;
    let build = |linked: u128| {
        let mut ledger = Ledger::new();
        ledger.create(1, 1);
        for n in 0..=depth {
            ledger.claim(20 + n);
        }
        for n in 0..depth {
            ledger.depends(20 + n, 20 + n + 1);
        }
        ledger
            .proposed(&[20])
            .link(1, (1, 1, 1), claim_link(linked, 1))
            .correct(1, 1, 1);
        ledger
    };
    let cut = build(20 + depth);
    assert_eq!(
        cut.impact().corrections[0].reach.decision,
        DecisionReach::Undetermined
    );
    let hit = build(21);
    assert!(matches!(
        hit.impact().corrections[0].reach.decision,
        DecisionReach::Reached { .. }
    ));
    // A claim outside an uncut chain is not undetermined.
    let mut ledger = base();
    ledger
        .link(1, (1, 1, 1), claim_link(OUTSIDE, 1))
        .correct(1, 1, 1);
    assert_eq!(
        ledger.impact().corrections[0].reach.decision,
        DecisionReach::None
    );
}

#[test]
fn a_correction_with_no_links_reaches_nothing_and_says_so() {
    let mut ledger = base();
    ledger.add(1, 4).correct(1, 4, 1);
    let impact = ledger.impact();
    let reach = &impact.corrections[0].reach;
    assert_eq!(
        (
            &reach.claims,
            &reach.wordings,
            &reach.officials,
            &reach.statements,
            &reach.dependents
        ),
        (
            &Vec::new(),
            &Vec::new(),
            &Vec::new(),
            &Vec::new(),
            &Vec::new()
        )
    );
    assert_eq!(reach.decision, DecisionReach::None);
    assert!(!reach.links_decision_context());
}

#[test]
fn a_claim_link_to_an_earlier_meaning_version_is_stale_until_reviewed_relinked_or_retracted() {
    // Corrected once: stale.
    let mut ledger = base();
    ledger.link(1, (1, 1, 1), claim_link(P, 1)).correct(1, 1, 1);
    let correction = ledger.event(ledger.events.len() - 1);
    let stale = ledger.impact();
    let [entry] = stale.stale_for(id(P)) else {
        panic!("one stale link")
    };
    assert_eq!(
        (
            entry.concept,
            entry.meaning,
            entry.linked_version,
            entry.current_version,
            entry.correction
        ),
        (1, 1, 1, 2, correction)
    );
    assert!(stale.stale_for(id(Q)).is_empty());
    assert!(!stale.reviewed_since(id(P), ledger.events.len() - 1));

    // Reviewed after the correction: resolved, the correction stays.
    let mut reviewed = base();
    reviewed
        .link(1, (1, 1, 1), claim_link(P, 1))
        .correct(1, 1, 1)
        .review(P);
    let impact = reviewed.impact();
    assert!(impact.stale_for(id(P)).is_empty());
    assert_eq!(impact.corrections.len(), 1);
    assert!(impact.reviewed_since(id(P), impact.corrections[0].position));

    // Reviewed before the correction: still stale.
    let mut early = base();
    early
        .link(1, (1, 1, 1), claim_link(P, 1))
        .review(P)
        .correct(1, 1, 1);
    assert_eq!(early.impact().stale_for(id(P)).len(), 1);

    // Corrected to the current meaning version: resolved.
    let mut relinked = base();
    relinked
        .link(1, (1, 1, 1), claim_link(P, 1))
        .correct(1, 1, 1)
        .relink(1, 1, (1, 1, 2), claim_link(P, 1));
    assert!(relinked.impact().stale_for(id(P)).is_empty());

    // Retracted: resolved.
    let mut retracted = base();
    retracted
        .link(1, (1, 1, 1), claim_link(P, 1))
        .correct(1, 1, 1)
        .unlink(1, 1);
    assert!(retracted.impact().stale_for(id(P)).is_empty());

    // Re-corrected after a review: stale again, against the newest version.
    let mut again = base();
    again
        .link(1, (1, 1, 1), claim_link(P, 1))
        .correct(1, 1, 1)
        .review(P)
        .correct(1, 1, 2);
    let impact = again.impact();
    let [entry] = impact.stale_for(id(P)) else {
        panic!("stale again")
    };
    assert_eq!((entry.linked_version, entry.current_version), (1, 3));

    // A link to a statement, the decision or the official record never makes
    // a claim stale.
    let mut other = base();
    other
        .link(1, (1, 1, 1), LinkTarget::Decision { wording_version: 1 })
        .correct(1, 1, 1);
    assert!(other.impact().stale_for(id(P)).is_empty());
}

#[test]
fn a_concept_event_that_is_misplaced_or_refused_by_the_domain_fails_the_whole_pass() {
    // Another topic's concept event in this topic's snapshot.
    let mut other_topic = Ledger::new();
    other_topic.concept(ConceptEvent::ConceptCreated(ConceptCreated {
        topic_id: id(OTHER_TOPIC),
        topic_version: 1,
        concept: 1,
        meaning: 1,
        version: 1,
        term: r(1),
        text: r(2),
        author: id(MEMBER),
        sources: Vec::new(),
    }));
    assert!(matches!(
        ConceptImpact::of(&other_topic.snapshot()),
        Err(WorkbenchError::Unavailable)
    ));
    // The right topic on another stream.
    let mut elsewhere = Ledger::new();
    elsewhere.on(
        id(77),
        DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: id(TOPIC),
            topic_version: 1,
            concept: 1,
            meaning: 1,
            version: 1,
            term: r(1),
            text: r(2),
            author: id(MEMBER),
            sources: Vec::new(),
        })),
    );
    assert!(matches!(
        ConceptImpact::of(&elsewhere.snapshot()),
        Err(WorkbenchError::Unavailable)
    ));
    // A correction of a meaning that does not exist.
    let mut missing = Ledger::new();
    missing.create(1, 1).correct(1, 9, 1);
    assert!(matches!(
        ConceptImpact::of(&missing.snapshot()),
        Err(WorkbenchError::Unavailable)
    ));
    // A correction that skips a version.
    let mut skipped = Ledger::new();
    skipped.create(1, 1).correct(1, 1, 2);
    assert!(matches!(
        ConceptImpact::of(&skipped.snapshot()),
        Err(WorkbenchError::Unavailable)
    ));
}

#[test]
fn a_cause_names_its_correction_exactly_and_only_a_current_member_verifies_it() {
    use crate::services::context_reason::concept_correction_source;
    use crate::{ChangeCause, ChangeCauseKind, ChangeTarget};
    let mut ledger = base();
    ledger.correct(1, 1, 1);
    let correction = ledger.event(ledger.events.len() - 1);
    let snapshot = ledger.snapshot();
    let cause = ChangeCause {
        kind: ChangeCauseKind::ConceptCorrected,
        target: ChangeTarget::ConceptMeaning {
            concept: 1,
            meaning: 1,
        },
        event_id: correction,
    };
    let (event, record) = concept_correction_source(id(MEMBER), &snapshot, &cause)
        .expect("the member verifies the correction");
    assert_eq!(
        (
            event.concept,
            event.meaning,
            event.previous_version,
            event.version
        ),
        (1, 1, 1, 2)
    );
    assert_eq!(record.header.event_id, correction);
    // A viewer who is not a current member verifies nothing.
    assert!(concept_correction_source(id(99), &snapshot, &cause).is_none());
    // A forged cause: another meaning, another concept, another kind, an
    // event that is no correction (the concept's creation) or one that does
    // not exist.
    let forged = |change: &dyn Fn(&mut ChangeCause)| {
        let mut forged = cause.clone();
        change(&mut forged);
        concept_correction_source(id(MEMBER), &snapshot, &forged).is_none()
    };
    assert!(forged(&|cause| cause.target =
        ChangeTarget::ConceptMeaning {
            concept: 1,
            meaning: 2
        }));
    assert!(forged(&|cause| cause.target =
        ChangeTarget::ConceptMeaning {
            concept: 2,
            meaning: 1
        }));
    assert!(forged(
        &|cause| cause.kind = ChangeCauseKind::ClientStatementRecorded
    ));
    assert!(forged(
        &|cause| cause.target = ChangeTarget::Claim { id: id(P) }
    ));
    assert!(forged(&|cause| cause.event_id = ledger.event(0)));
    assert!(forged(&|cause| cause.event_id = id(1)));
}
