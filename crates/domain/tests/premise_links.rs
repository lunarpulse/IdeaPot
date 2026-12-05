// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Decision premise table: normalization, decision commands, premise chains,
//! watched wording versions, hits, and the `PremiseChanged` cause shape.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{
        decide_propose_decision, decide_revise_decision, decision_stream_id, evolve,
        premise::{
            normalize_premises, ChainClaim, PremiseGraph, PremiseHit, PremiseOfficial,
            PremiseTarget, MAX_CHAIN_CLAIMS, MAX_CHAIN_DEPTH, MAX_PREMISES,
        },
        AgreementError, DecisionOfficialized, DecisionProposed, DecisionRevised, DecisionState,
        ProposeDecision, ReviseDecision,
    },
    cause::{valid_context_change, ChangeCause, ChangeCauseKind, ChangeTarget},
    claim::{
        ClaimRecorded, ClaimRelated, ClaimReviewed, ContributionForm, EpistemicState,
        MaterialCitation, RelationKind,
    },
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::Uuid;
use std::collections::BTreeSet;

const TOPIC: u128 = 1;
const OTHER_TOPIC: u128 = 77;
const ALICE: u128 = 2;
const BORIS: u128 = 3;
/// Member who is not related to the decision.
const CHLOE: u128 = 4;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn ids(ns: &[u128]) -> Vec<Uuid> {
    ns.iter().copied().map(id).collect()
}
fn r(n: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version,
    }
}
fn citations(materials: &[u128]) -> Vec<MaterialCitation> {
    materials
        .iter()
        .map(|material| MaterialCitation {
            material_id: id(*material),
            version: 1,
        })
        .collect()
}
fn claim_in(topic: u128, n: u128, materials: &[u128]) -> DomainEvent {
    DomainEvent::ClaimRecorded(ClaimRecorded {
        proposal_origin: None,
        schema_version: 1,
        claim_id: id(n),
        topic_id: id(topic),
        body: r(10_000 + n, 1),
        form: ContributionForm::Claim,
        state: EpistemicState::ConditionalAssumption,
        evidence: citations(materials),
        condition: Some(r(20_000 + n, 1)),
        scope: None,
        review_result: None,
        contributor: id(ALICE),
        interprets: None,
    })
}
fn claim(n: u128) -> DomainEvent {
    claim_in(TOPIC, n, &[])
}
fn cited(n: u128, materials: &[u128]) -> DomainEvent {
    claim_in(TOPIC, n, materials)
}
fn relation(from: u128, to: u128, kind: RelationKind) -> DomainEvent {
    DomainEvent::ClaimRelated(ClaimRelated {
        schema_version: 1,
        claim_id: id(from),
        topic_id: id(TOPIC),
        related_claim_id: id(to),
        kind,
        recorded_by: id(ALICE),
    })
}
fn depends(from: u128, to: u128) -> DomainEvent {
    relation(from, to, RelationKind::DependsOn)
}
fn review(
    n: u128,
    state: EpistemicState,
    materials: &[u128],
    condition: Option<ContentRef>,
) -> DomainEvent {
    DomainEvent::ClaimReviewed(ClaimReviewed {
        schema_version: 1,
        claim_id: id(n),
        topic_id: id(TOPIC),
        state,
        evidence: citations(materials),
        condition,
        result: r(30_000 + n, 1),
        reviewer: id(BORIS),
        interprets: None,
    })
}
fn premises_of(ns: &[u128]) -> Option<Vec<Uuid>> {
    (!ns.is_empty()).then(|| ids(ns))
}
fn proposed(premises: &[u128]) -> DomainEvent {
    DomainEvent::DecisionProposed(DecisionProposed {
        schema_version: 1,
        decision_id: decision_stream_id(id(TOPIC)),
        topic_id: id(TOPIC),
        topic_version: 7,
        wording: r(3, 1),
        conditions: None,
        uncertainty: None,
        proposed_by: id(ALICE),
        premises: premises_of(premises),
    })
}
fn revised(wording_version: u64, premises: &[u128]) -> DomainEvent {
    DomainEvent::DecisionRevised(DecisionRevised {
        schema_version: 1,
        decision_id: decision_stream_id(id(TOPIC)),
        topic_id: id(TOPIC),
        topic_version: 7,
        wording_version,
        wording: r(3, 1),
        conditions: None,
        uncertainty: None,
        reason: r(5, 1),
        revised_by: id(BORIS),
        premises: premises_of(premises),
    })
}
fn officialized(official_version: u64, wording_version: u64, topic_version: u64) -> DomainEvent {
    DomainEvent::DecisionOfficialized(DecisionOfficialized {
        schema_version: 1,
        official_version,
        decision_id: decision_stream_id(id(TOPIC)),
        topic_id: id(TOPIC),
        wording_version,
        topic_version,
        wording: r(3, 1),
        conditions: None,
        uncertainty: None,
        agreements: Vec::new(),
        officialized_by: id(ALICE),
    })
}
fn graph(events: &[DomainEvent]) -> PremiseGraph {
    let mut graph = PremiseGraph::default();
    for event in events {
        graph.evolve(event);
    }
    graph
}
fn chain_ids(graph: &PremiseGraph, premises: &[u128]) -> Vec<Uuid> {
    graph
        .chain(&ids(premises))
        .claims
        .iter()
        .map(|claim| claim.claim_id)
        .collect()
}

fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: id(TOPIC),
        members: [id(ALICE), id(BORIS), id(CHLOE)].into(),
        related: [id(ALICE), id(BORIS)].into(),
        version: 7,
    }
}
fn propose(premises: &[u128]) -> ProposeDecision {
    ProposeDecision {
        decision_id: decision_stream_id(id(TOPIC)),
        topic_id: id(TOPIC),
        topic_version: 7,
        wording: r(3, 1),
        conditions: None,
        uncertainty: None,
        proposed_by: id(ALICE),
        premises: ids(premises),
    }
}
fn revise(premises: &[u128]) -> ReviseDecision {
    ReviseDecision {
        decision_id: decision_stream_id(id(TOPIC)),
        topic_id: id(TOPIC),
        topic_version: 7,
        wording_version: 1,
        wording: r(3, 1),
        conditions: None,
        uncertainty: None,
        reason: r(5, 1),
        revised_by: id(BORIS),
        premises: ids(premises),
    }
}
/// Ten topic claims, 10..=19, in record order.
fn topic_claims() -> Vec<Uuid> {
    (10..20).map(id).collect()
}

#[test]
fn normalization_checks_duplicates_then_membership_then_count() {
    let topic = topic_claims();
    assert_eq!(MAX_PREMISES, 8);
    assert_eq!(normalize_premises(&[], &topic), Ok(None));
    assert_eq!(
        normalize_premises(&ids(&[15, 12, 10]), &topic),
        Ok(Some(ids(&[10, 12, 15])))
    );
    // The same set in any request order is the same stored value.
    assert_eq!(
        normalize_premises(&ids(&[10, 15, 12]), &topic),
        normalize_premises(&ids(&[12, 10, 15]), &topic)
    );
    assert_eq!(
        normalize_premises(&ids(&[10, 10]), &topic),
        Err(AgreementError::DuplicatePremise)
    );
    // Duplicates win over foreign ids and over the count.
    assert_eq!(
        normalize_premises(&ids(&[99, 99]), &topic),
        Err(AgreementError::DuplicatePremise)
    );
    assert_eq!(
        normalize_premises(&ids(&[10, 11, 12, 13, 14, 15, 16, 17, 18, 18]), &topic),
        Err(AgreementError::DuplicatePremise)
    );
    // Unknown ids and claims of another topic are the same answer.
    let unknown = normalize_premises(&ids(&[10, 99]), &topic);
    let foreign = normalize_premises(&ids(&[10, 50]), &topic);
    assert_eq!(unknown, Err(AgreementError::InvalidPremise));
    assert_eq!(unknown, foreign);
    // Membership wins over the count.
    assert_eq!(
        normalize_premises(&ids(&[10, 11, 12, 13, 14, 15, 16, 17, 18, 99]), &topic),
        Err(AgreementError::InvalidPremise)
    );
    assert_eq!(
        normalize_premises(&ids(&[18, 17, 16, 15, 14, 13, 12, 11, 10]), &topic),
        Err(AgreementError::TooManyPremises)
    );
    assert_eq!(
        normalize_premises(&ids(&[17, 16, 15, 14, 13, 12, 11, 10]), &topic),
        Ok(Some(ids(&[10, 11, 12, 13, 14, 15, 16, 17])))
    );
}

#[test]
fn premise_errors_have_exact_messages() {
    for (error, text) in [
        (
            AgreementError::InvalidPremise,
            "Choose premises from this topic's claims.",
        ),
        (
            AgreementError::TooManyPremises,
            "Link at most 8 premises to a decision wording.",
        ),
        (
            AgreementError::DuplicatePremise,
            "Link each premise only once.",
        ),
    ] {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn proposals_record_normalized_premises_after_existing_checks() -> Result<(), AgreementError> {
    let topic = topic_claims();
    let empty = DecisionState::default();
    let event = decide_propose_decision(&facts(), &empty, &topic, propose(&[12, 10]))?;
    assert_eq!(event.premises, Some(ids(&[10, 12])));
    let event = decide_propose_decision(&facts(), &empty, &topic, propose(&[]))?;
    assert_eq!(event.premises, None);

    // Relatedness, versions, content and existence are judged first.
    let mut unrelated = propose(&[99]);
    unrelated.proposed_by = id(CHLOE);
    assert_eq!(
        decide_propose_decision(&facts(), &empty, &topic, unrelated),
        Err(AgreementError::NotRelated)
    );
    let mut stale = propose(&[99]);
    stale.topic_version = 6;
    assert_eq!(
        decide_propose_decision(&facts(), &empty, &topic, stale),
        Err(AgreementError::Conflict)
    );
    let mut invalid = propose(&[10, 10]);
    invalid.wording.version = 0;
    assert_eq!(
        decide_propose_decision(&facts(), &empty, &topic, invalid),
        Err(AgreementError::InvalidContentReference)
    );
    let mut existing = DecisionState::default();
    evolve(&mut existing, &proposed(&[]));
    assert_eq!(
        decide_propose_decision(&facts(), &existing, &topic, propose(&[99])),
        Err(AgreementError::DecisionAlreadyExists)
    );
    for (premises, error) in [
        (&[10, 10][..], AgreementError::DuplicatePremise),
        (&[10, 99][..], AgreementError::InvalidPremise),
        (
            &[10, 11, 12, 13, 14, 15, 16, 17, 18][..],
            AgreementError::TooManyPremises,
        ),
    ] {
        assert_eq!(
            decide_propose_decision(&facts(), &empty, &topic, propose(premises)),
            Err(error)
        );
    }
    Ok(())
}

#[test]
fn revisions_carry_the_complete_premise_set_without_inheritance() -> Result<(), AgreementError> {
    let topic = topic_claims();
    let mut state = DecisionState::default();
    let first = decide_propose_decision(&facts(), &state, &topic, propose(&[11]))?;
    evolve(&mut state, &DomainEvent::DecisionProposed(first));
    assert_eq!(
        state.current.as_ref().map(|v| v.premises.clone()),
        Some(ids(&[11]))
    );

    // Leaving premises out is an empty set, not the previous one.
    let cleared = decide_revise_decision(&facts(), &state, &topic, revise(&[]))?;
    assert_eq!(cleared.premises, None);
    assert_eq!(cleared.wording_version, 2);

    // Changing only the premises is still a new wording version.
    let swapped = decide_revise_decision(&facts(), &state, &topic, revise(&[13, 12]))?;
    assert_eq!(swapped.premises, Some(ids(&[12, 13])));
    assert_eq!(swapped.wording_version, 2);
    evolve(&mut state, &DomainEvent::DecisionRevised(swapped));
    assert_eq!(
        state.current.as_ref().map(|v| v.premises.clone()),
        Some(ids(&[12, 13]))
    );
    assert_eq!(state.earlier_versions[0].premises, ids(&[11]));

    // A version folded from an event without premises has none.
    let mut legacy = DecisionState::default();
    evolve(&mut legacy, &proposed(&[]));
    assert_eq!(
        legacy.current.as_ref().map(|v| v.premises.clone()),
        Some(Vec::new())
    );

    let mut state = DecisionState::default();
    evolve(&mut state, &proposed(&[11]));
    let mut unrelated = revise(&[99]);
    unrelated.revised_by = id(CHLOE);
    assert_eq!(
        decide_revise_decision(&facts(), &state, &topic, unrelated),
        Err(AgreementError::NotRelated)
    );
    assert_eq!(
        decide_revise_decision(&facts(), &DecisionState::default(), &topic, revise(&[99])),
        Err(AgreementError::NoDecision)
    );
    let mut stale = revise(&[99]);
    stale.wording_version = 2;
    assert_eq!(
        decide_revise_decision(&facts(), &state, &topic, stale),
        Err(AgreementError::Conflict)
    );
    let mut no_reason = revise(&[10, 10]);
    no_reason.reason.version = 0;
    assert_eq!(
        decide_revise_decision(&facts(), &state, &topic, no_reason),
        Err(AgreementError::InvalidContentReference)
    );
    for (premises, error) in [
        (&[12, 12][..], AgreementError::DuplicatePremise),
        (&[99][..], AgreementError::InvalidPremise),
        (
            &[10, 11, 12, 13, 14, 15, 16, 17, 18][..],
            AgreementError::TooManyPremises,
        ),
    ] {
        assert_eq!(
            decide_revise_decision(&facts(), &state, &topic, revise(premises)),
            Err(error)
        );
    }
    Ok(())
}

#[test]
fn graph_folds_topic_claims_reviews_and_dependencies() {
    let g = graph(&[
        claim(10),
        cited(11, &[500]),
        claim_in(OTHER_TOPIC, 60, &[]),
        claim(12),
        depends(11, 99),
        relation(10, 12, RelationKind::Disputes),
        review(11, EpistemicState::Uncertainty, &[501], None),
        review(12, EpistemicState::VerifiedFact, &[], Some(r(7, 2))),
    ]);
    assert_eq!(g.topic_id(), Some(id(TOPIC)));
    assert_eq!(g.topic_claims(), ids(&[10, 11, 12]));
    assert_eq!(g.claims().len(), 3);
    assert!(g.claim(id(60)).is_none());
    let reviewed = g.claim(id(11));
    assert_eq!(reviewed.map(|c| c.state), Some(EpistemicState::Uncertainty));
    // A review without a condition keeps the previous condition.
    assert_eq!(
        reviewed.and_then(|c| c.condition.clone()),
        Some(r(20_011, 1))
    );
    assert_eq!(
        reviewed.map(|c| c.citations.clone()),
        Some(citations(&[501]))
    );
    assert_eq!(reviewed.map(|c| c.body.clone()), Some(r(10_011, 1)));
    assert_eq!(
        g.claim(id(12)).and_then(|c| c.condition.clone()),
        Some(r(7, 2))
    );
    // A relation to an unknown claim and a dispute are not chain edges.
    assert_eq!(chain_ids(&g, &[11]), ids(&[11]));
    assert_eq!(chain_ids(&g, &[10]), ids(&[10]));
    assert_eq!(g.current_wording_version(), None);
    assert_eq!(g.official(), None);
    assert!(g.targets().is_empty());
    assert_eq!(g.claim_hit(id(10)), None);
}

#[test]
fn chains_are_breadth_first_in_ledger_order_and_stop_at_cycles() {
    let g = graph(&[
        claim(10),
        claim(11),
        claim(12),
        claim(13),
        claim(14),
        claim(15),
        claim(16),
        depends(10, 12),
        depends(11, 13),
        depends(12, 14),
        depends(10, 15),
        relation(10, 16, RelationKind::Disputes),
        depends(14, 10),
        depends(13, 13),
    ]);
    let chain = g.chain(&ids(&[10, 11]));
    assert_eq!(
        chain.claims,
        vec![
            ChainClaim {
                claim_id: id(10),
                depth: 0,
                parent: None
            },
            ChainClaim {
                claim_id: id(11),
                depth: 0,
                parent: None
            },
            ChainClaim {
                claim_id: id(12),
                depth: 1,
                parent: Some(id(10))
            },
            ChainClaim {
                claim_id: id(15),
                depth: 1,
                parent: Some(id(10))
            },
            ChainClaim {
                claim_id: id(13),
                depth: 1,
                parent: Some(id(11))
            },
            ChainClaim {
                claim_id: id(14),
                depth: 2,
                parent: Some(id(12))
            },
        ]
    );
    assert!(!chain.truncated);
    assert!(!chain.contains(id(16)));
    assert_eq!(chain.path_to(id(14)), Some(ids(&[10, 12, 14])));
    assert_eq!(chain.path_to(id(16)), None);
    // A two-claim cycle visits each claim once and ends.
    let cycle = graph(&[claim(10), claim(11), depends(10, 11), depends(11, 10)]);
    assert_eq!(chain_ids(&cycle, &[10]), ids(&[10, 11]));
    assert_eq!(chain_ids(&cycle, &[11]), ids(&[11, 10]));
    // Unknown premise ids are ignored, repeated ones counted once.
    assert_eq!(g.chain(&ids(&[99])).claims, Vec::new());
    assert_eq!(chain_ids(&g, &[13, 13]), ids(&[13]));
}

#[test]
fn chains_stop_beyond_depth_eight_deterministically() {
    assert_eq!(MAX_CHAIN_DEPTH, 8);
    let mut events: Vec<DomainEvent> = (100..=110).map(claim).collect();
    events.extend((100..110).map(|n| depends(n, n + 1)));
    let g = graph(&events);
    let chain = g.chain(&ids(&[100]));
    assert_eq!(
        chain.claims.iter().map(|c| c.claim_id).collect::<Vec<_>>(),
        (100..=108).map(id).collect::<Vec<_>>()
    );
    assert_eq!(chain.claims.last().map(|c| c.depth), Some(8));
    assert!(chain.truncated);
    // A change beyond the cap reaches no watched wording.
    let mut decided = events.clone();
    decided.push(proposed(&[100]));
    let decided = graph(&decided);
    assert_eq!(decided.claim_hit(id(109)), None);
    assert_eq!(decided.claim_hit(id(110)), None);
    assert_eq!(
        decided.claim_hit(id(108)).map(|hit| hit.path),
        Some((100..=108).map(id).collect::<Vec<_>>())
    );
    // Exactly eight steps (eleven claims, the first eight edges) is complete.
    let exact = graph(&events[..11 + 8]);
    let chain = exact.chain(&ids(&[100]));
    assert_eq!(chain.claims.len(), 9);
    assert!(!chain.truncated);
    // A shallower route keeps a claim that a deep route would cut.
    let mut shortcut = events.clone();
    shortcut.push(depends(100, 109));
    let chain = graph(&shortcut).chain(&ids(&[100]));
    assert!(chain.contains(id(109)));
    assert_eq!(chain.path_to(id(109)), Some(ids(&[100, 109])));
    assert!(chain.contains(id(110)));
    assert!(!chain.truncated);
}

#[test]
fn chains_stop_at_sixty_four_claims_deterministically() {
    assert_eq!(MAX_CHAIN_CLAIMS, 64);
    let mut events = vec![claim(200)];
    events.extend((300..370).map(claim));
    events.extend((300..370).map(|n| depends(200, n)));
    let g = graph(&events);
    let chain = g.chain(&ids(&[200]));
    assert_eq!(chain.claims.len(), 64);
    assert!(chain.truncated);
    assert_eq!(
        chain.claims.iter().map(|c| c.claim_id).collect::<Vec<_>>(),
        std::iter::once(200)
            .chain(300..363)
            .map(id)
            .collect::<Vec<_>>()
    );
    assert_eq!(g.chain(&ids(&[200])), chain);
    // Sixty-four exactly is complete.
    let exact = graph(&events[..1 + 70 + 63]);
    let chain = exact.chain(&ids(&[200]));
    assert_eq!(chain.claims.len(), 64);
    assert!(!chain.truncated);
}

#[test]
fn chain_materials_are_the_current_citations_of_chain_claims() {
    let g = graph(&[
        cited(10, &[500]),
        cited(12, &[501, 502]),
        cited(20, &[503]),
        depends(10, 12),
        review(12, EpistemicState::ConditionalAssumption, &[504], None),
    ]);
    let chain = g.chain(&ids(&[10]));
    assert_eq!(
        chain.materials,
        [id(500), id(504)].into_iter().collect::<BTreeSet<_>>()
    );
}

#[test]
fn targets_are_the_current_and_current_official_wordings() {
    let base = [claim(10), claim(11), claim(12), claim(13)];
    let with = |extra: &[DomainEvent]| {
        let mut events = base.to_vec();
        events.extend_from_slice(extra);
        graph(&events)
    };
    let target = |wording_version: u64, premises: &[u128]| PremiseTarget {
        wording_version,
        premises: ids(premises),
    };
    // Current only.
    let current = with(&[proposed(&[10])]);
    assert_eq!(current.targets(), vec![target(1, &[10])]);
    assert_eq!(current.current_wording_version(), Some(1));
    assert_eq!(current.premises(1), &ids(&[10])[..]);
    assert!(current.premises(2).is_empty());
    // Same wording official and current: one target.
    let same = with(&[proposed(&[10]), officialized(1, 1, 7)]);
    assert_eq!(same.targets(), vec![target(1, &[10])]);
    assert_eq!(
        same.official(),
        Some(PremiseOfficial {
            official_version: 1,
            wording_version: 1,
            topic_version: 7
        })
    );
    // Official on an older wording and a newer current wording: both.
    let both = with(&[proposed(&[10]), officialized(1, 1, 7), revised(2, &[11])]);
    assert_eq!(both.targets(), vec![target(1, &[10]), target(2, &[11])]);
    // Earlier unofficial wordings are not watched.
    let earlier = with(&[proposed(&[10]), revised(2, &[11]), revised(3, &[12])]);
    assert_eq!(earlier.targets(), vec![target(3, &[12])]);
    assert_eq!(earlier.premises(1), &ids(&[10])[..]);
    // The latest official record is the current one.
    let reofficial = with(&[
        proposed(&[10]),
        officialized(1, 1, 7),
        revised(2, &[11]),
        revised(3, &[12, 13]),
        officialized(2, 3, 9),
    ]);
    assert_eq!(reofficial.targets(), vec![target(3, &[12, 13])]);
    // A wording without premises is still a target with nothing to watch.
    let unlinked = with(&[proposed(&[])]);
    assert_eq!(unlinked.targets(), vec![target(1, &[])]);
    assert_eq!(unlinked.claim_hit(id(10)), None);
    assert!(unlinked.target_claims().is_empty());
    // Decision events of another topic are ignored.
    let mut foreign = base.to_vec();
    foreign.push(DomainEvent::DecisionProposed(DecisionProposed {
        topic_id: id(OTHER_TOPIC),
        decision_id: decision_stream_id(id(OTHER_TOPIC)),
        schema_version: 1,
        topic_version: 1,
        wording: r(3, 1),
        conditions: None,
        uncertainty: None,
        proposed_by: id(ALICE),
        premises: Some(ids(&[10])),
    }));
    assert!(graph(&foreign).targets().is_empty());
}

#[test]
fn claim_hits_use_the_first_stored_premise_that_reaches_the_claim() {
    let g = graph(&[
        claim(10),
        claim(11),
        claim(12),
        claim(13),
        claim(14),
        claim(15),
        depends(10, 13),
        depends(13, 12),
        depends(11, 12),
        depends(11, 14),
        proposed(&[10, 11]),
    ]);
    // The first premise's own shortest path wins over a nearer later premise.
    assert_eq!(
        g.claim_hit(id(12)),
        Some(PremiseHit {
            wording_versions: vec![1],
            premise: id(10),
            path: ids(&[10, 13, 12]),
            material: None,
        })
    );
    assert_eq!(g.claim_hit(id(10)).map(|hit| hit.path), Some(ids(&[10])));
    assert_eq!(g.claim_hit(id(11)).map(|hit| hit.path), Some(ids(&[11])));
    assert_eq!(
        g.claim_hit(id(13)).map(|hit| hit.path),
        Some(ids(&[10, 13]))
    );
    // Only the second premise reaches 14.
    assert_eq!(
        g.claim_hit(id(14)).map(|hit| (hit.premise, hit.path)),
        Some((id(11), ids(&[11, 14])))
    );
    assert_eq!(g.claim_hit(id(15)), None);
    assert_eq!(
        g.target_claims(),
        ids(&[10, 11, 12, 13, 14])
            .into_iter()
            .collect::<BTreeSet<_>>()
    );

    // Equal routes: the first premise in stored (record) order.
    let tie = graph(&[
        claim(10),
        claim(11),
        claim(12),
        depends(10, 12),
        depends(11, 12),
        proposed(&[10, 11]),
    ]);
    assert_eq!(
        tie.claim_hit(id(12)).map(|hit| (hit.premise, hit.path)),
        Some((id(10), ids(&[10, 12])))
    );
}

/// P1 → A → B → X and P2 → X, with X citing material 500.
fn unequal_routes() -> Vec<DomainEvent> {
    vec![
        claim(10),
        claim(11),
        claim(20),
        claim(21),
        cited(22, &[500]),
        depends(10, 20),
        depends(20, 21),
        depends(21, 22),
        depends(11, 22),
        proposed(&[10, 11]),
    ]
}

#[test]
fn hits_report_the_first_premise_even_when_a_later_premise_is_nearer() {
    let g = graph(&unequal_routes());
    // The union chain still discovers X from the nearer premise.
    let chain = g.chain(&ids(&[10, 11]));
    assert_eq!(chain.path_to(id(22)), Some(ids(&[11, 22])));
    assert!(!chain.truncated);
    assert_eq!(
        g.claim_hit(id(22)),
        Some(PremiseHit {
            wording_versions: vec![1],
            premise: id(10),
            path: ids(&[10, 20, 21, 22]),
            material: None,
        })
    );
    assert_eq!(
        g.material_hit(id(500)),
        Some(PremiseHit {
            wording_versions: vec![1],
            premise: id(10),
            path: ids(&[10, 20, 21, 22]),
            material: Some(id(500)),
        })
    );
}

#[test]
fn hit_paths_stay_within_the_depth_cap_of_their_premise() {
    // 10 reaches 109 only in nine steps; 11 reaches it in one.
    let mut events = vec![claim(10), claim(11)];
    events.extend((101..=108).map(claim));
    events.push(cited(109, &[500]));
    events.push(depends(10, 101));
    events.extend((101..=108).map(|n| depends(n, n + 1)));
    events.push(depends(11, 109));
    events.push(proposed(&[10, 11]));
    let g = graph(&events);
    assert!(g.chain(&ids(&[10, 11])).contains(id(109)));
    assert_eq!(
        g.claim_hit(id(109)).map(|hit| (hit.premise, hit.path)),
        Some((id(11), ids(&[11, 109])))
    );
    assert_eq!(
        g.material_hit(id(500)).map(|hit| (hit.premise, hit.path)),
        Some((id(11), ids(&[11, 109])))
    );
    // Within eight steps the first premise still explains the hit.
    assert_eq!(
        g.claim_hit(id(108)).map(|hit| hit.path),
        Some(
            std::iter::once(10)
                .chain(101..=108)
                .map(id)
                .collect::<Vec<_>>()
        )
    );
}

#[test]
fn hits_list_every_reached_wording_and_explain_with_the_current_one() {
    let g = graph(&[
        claim(10),
        claim(11),
        claim(12),
        claim(13),
        depends(10, 12),
        depends(11, 12),
        proposed(&[10]),
        officialized(1, 1, 7),
        revised(2, &[11]),
    ]);
    assert_eq!(
        g.claim_hit(id(12)),
        Some(PremiseHit {
            wording_versions: vec![1, 2],
            premise: id(11),
            path: ids(&[11, 12]),
            material: None,
        })
    );
    // Only the official wording depends on 10.
    assert_eq!(
        g.claim_hit(id(10)),
        Some(PremiseHit {
            wording_versions: vec![1],
            premise: id(10),
            path: ids(&[10]),
            material: None,
        })
    );
    // A wording-scoped hit lists the same wordings but is explained by the
    // chain of the named wording; an unreached or unwatched wording is no hit.
    assert_eq!(
        g.claim_hit_in(id(12), 1),
        Some(PremiseHit {
            wording_versions: vec![1, 2],
            premise: id(10),
            path: ids(&[10, 12]),
            material: None,
        })
    );
    assert_eq!(g.claim_hit_in(id(12), 2), g.claim_hit(id(12)));
    assert_eq!(g.claim_hit_in(id(10), 2), None);
    assert_eq!(g.claim_hit_in(id(12), 3), None);
    assert_eq!(g.claim_hit(id(13)), None);
    assert_eq!(
        g.target_claims(),
        ids(&[10, 11, 12]).into_iter().collect::<BTreeSet<_>>()
    );
}

#[test]
fn material_hits_follow_the_first_chain_claim_citing_the_material() {
    let g = graph(&[
        cited(10, &[500]),
        cited(11, &[]),
        cited(12, &[500, 501]),
        cited(13, &[502]),
        depends(10, 11),
        depends(11, 12),
        proposed(&[10]),
    ]);
    assert_eq!(
        g.material_hit(id(500)),
        Some(PremiseHit {
            wording_versions: vec![1],
            premise: id(10),
            path: ids(&[10]),
            material: Some(id(500)),
        })
    );
    assert_eq!(
        g.material_hit(id(501)),
        Some(PremiseHit {
            wording_versions: vec![1],
            premise: id(10),
            path: ids(&[10, 11, 12]),
            material: Some(id(501)),
        })
    );
    // Cited only outside the chain, or not at all.
    assert_eq!(g.material_hit(id(502)), None);
    assert_eq!(g.material_hit(id(503)), None);
    // A review that drops the citation drops the hit.
    let mut events = vec![
        cited(10, &[500]),
        cited(11, &[]),
        cited(12, &[500, 501]),
        depends(10, 11),
        depends(11, 12),
        proposed(&[10]),
    ];
    events.push(review(12, EpistemicState::Uncertainty, &[500], None));
    assert_eq!(graph(&events).material_hit(id(501)), None);
}

#[test]
fn premise_cause_accepts_only_the_decision_target_without_material_fields() {
    let kinds = [
        ChangeCauseKind::MaterialRevised,
        ChangeCauseKind::MaterialWithdrawn,
        ChangeCauseKind::MaterialAccessLost,
        ChangeCauseKind::ClaimCorrected,
        ChangeCauseKind::InvariantRevised,
        ChangeCauseKind::PremiseChanged,
    ];
    for kind in kinds {
        for target in [
            ChangeTarget::Material { id: id(2) },
            ChangeTarget::Claim { id: id(2) },
            ChangeTarget::Invariant { id: id(2) },
            ChangeTarget::Decision { id: id(2) },
        ] {
            let cause = ChangeCause {
                kind,
                target,
                event_id: id(9),
            };
            let material = matches!(
                kind,
                ChangeCauseKind::MaterialRevised
                    | ChangeCauseKind::MaterialWithdrawn
                    | ChangeCauseKind::MaterialAccessLost
            ) && matches!(target, ChangeTarget::Material { .. });
            let nonmaterial = matches!(
                (kind, target),
                (ChangeCauseKind::ClaimCorrected, ChangeTarget::Claim { .. })
                    | (
                        ChangeCauseKind::InvariantRevised,
                        ChangeTarget::Invariant { .. }
                    )
                    | (
                        ChangeCauseKind::PremiseChanged,
                        ChangeTarget::Decision { .. }
                    )
            );
            assert_eq!(
                valid_context_change(None, None, Some(&cause)),
                nonmaterial,
                "{kind:?} {target:?}"
            );
            assert_eq!(
                valid_context_change(Some(id(2)), Some(2), Some(&cause)),
                material,
                "{kind:?} {target:?}"
            );
            assert!(!valid_context_change(Some(id(2)), None, Some(&cause)));
            assert!(!valid_context_change(None, Some(2), Some(&cause)));
            assert!(!valid_context_change(Some(id(99)), Some(2), Some(&cause)));
            assert!(!valid_context_change(Some(id(2)), Some(0), Some(&cause)));
        }
    }
}
