// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a meaning correction reaches (epic 7 entry 7) against the in-memory
//! ledger: a correction that reaches the current decision wording, the
//! current official record or a premise-chain claim through a link that was
//! active just before it commits, in the one atomic batch, the
//! `ConceptCorrected` context advance and the reconsideration reaction caused
//! by the correction's own event; a correction that reaches nothing there
//! writes nothing beyond the concept stream; S-06, S-09 and S-02 derive the
//! same reach on every read from one snapshot and write nothing.
use super::relations::recording_ports;
use super::*;
use ideapot_application::agreement::decision_stream_id;
use ideapot_application::{
    correct_link, execution_stream_id, official_stream_id, register_execution, retract_link,
    retract_relation, ChangeCause, ChangeCauseKind, ChangeTarget, ExecutionEvent,
    ImpactReviewService, ReconsiderationEvent, RegisterExecutionRequest, Reversibility,
    TopicAgreementService, TopicUnderstandingService, TopicWorkbenchService,
};
use ideapot_wire::{
    ClaimReviewNeedWire, CorrectionDecisionWire, CorrectionImpactWire, ImpactCauseKindWire,
    ImpactClaimReviewWire, ImpactClaimRoleWire, ImpactReviewWire, LinkTargetChoiceWire,
    LinkTargetKindWire, MeaningEndWire, RelationTypeWire, TopicWorkbenchWire,
};
use std::collections::BTreeMap;

const P_TEXT: &str = "Accounts are billing entities";
const Q_TEXT: &str = "Orders are never deleted";
const OUT_TEXT: &str = "Invoices are monthly";
const NEW_TEXT: &str = "A paying organisation";
const NEW_REASON: &str = "Billing is per customer";

/// The claims of a world: `p` is the decision's premise, `q` the claim `p`
/// depends on (in the premise chain), `out` a claim outside every chain.
struct World {
    f: Arc<Fixture>,
    p: Uuid,
    q: Uuid,
    out: Uuid,
}

/// Concepts 1 ("Account", meaning 1, zara) and 2 ("Order", meaning 2, mina),
/// the claims, the one client statement and a decision wording v1 with premise
/// `p`; with `official`, wording v1 is also official v1.
async fn world(official: bool) -> World {
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    f.create(B, "Order", "A purchase").await;
    let p = f
        .claim(
            OWNER,
            P_TEXT,
            "Conditional assumption",
            Some("Only for paying customers"),
        )
        .await;
    let q = f.claim(B, Q_TEXT, "Uncertainty", None).await;
    let out = f.claim(B, OUT_TEXT, "Uncertainty", None).await;
    f.workbench(
        OWNER,
        WorkbenchActionWire::RelateClaim {
            claim_id: p,
            related_claim_id: q,
            kind: "Depends on".into(),
        },
    )
    .await;
    f.statement(OWNER).await;
    if official {
        f.decided_and_official_with(vec![p]).await;
    } else {
        f.proposed_decision(vec![p]).await;
    }
    World {
        f: Arc::new(f),
        p,
        q,
        out,
    }
}

impl World {
    /// An irreversible execution of official v1, assigned to `mina`.
    async fn execution(&self) {
        register_execution(
            &self.f.ports(),
            &human(OWNER),
            RegisterExecutionRequest {
                topic_id: self.f.topic,
                command_id: self.f.command(),
                official_version: 1,
                name: "Pilot rollout".into(),
                description: "Roll out the pilot".into(),
                assignee: "mina".into(),
                reversibility: Reversibility::Irreversible,
            },
        )
        .await
        .expect("execution registered");
    }

    async fn link_p(&self) {
        self.f
            .link(OWNER, end(1, 1, 1), LinkTargetKindWire::Claim, Some(P_TEXT))
            .await;
    }

    fn fix(&self) -> CorrectMeaningRequest {
        self.f.correct_request(1, 1, 1, NEW_TEXT, NEW_REASON)
    }

    /// The events recorded after the first `before`.
    fn since(&self, before: usize) -> Vec<RecordedDomainEvent> {
        self.f.store.events().split_off(before)
    }

    /// The streams of the events recorded after the first `before`, in order.
    fn streams_since(&self, before: usize) -> Vec<Uuid> {
        self.since(before)
            .iter()
            .map(|recorded| recorded.header.stream_id)
            .collect()
    }

    fn concept_stream(&self) -> Uuid {
        concept_stream_id(self.f.topic)
    }

    async fn impact(&self, viewer: u128) -> ImpactReviewWire {
        let (mut read, _) = ImpactReviewService::new(
            self.f.store.clone(),
            self.f.store.clone(),
            self.f.store.clone(),
            self.f.clock.clone(),
        )
        .read_reflected(id(viewer), self.f.topic)
        .await
        .expect("impact read");
        read.read_at_micros = 0;
        read
    }

    async fn s02(&self, viewer: u128) -> TopicWorkbenchWire {
        TopicWorkbenchService::new(
            self.f.store.clone(),
            self.f.store.clone(),
            self.f.store.clone(),
            self.f.clock.clone(),
        )
        .read(id(viewer), self.f.topic)
        .await
        .expect("workbench read")
    }

    /// The `correction_impact` of version `version` of meaning `meaning` of
    /// concept `concept` as `viewer` reads it on S-06.
    async fn impact_of(
        &self,
        viewer: u128,
        (concept, meaning, version): (u64, u64, u64),
    ) -> CorrectionImpactWire {
        let read = self.f.read(viewer).await;
        let record = read
            .concepts
            .iter()
            .find(|row| row.concept == concept)
            .and_then(|row| row.meanings.iter().find(|row| row.meaning == meaning))
            .expect("the meaning");
        std::iter::once(&record.current)
            .chain(&record.previous)
            .find(|row| row.version == version)
            .and_then(|row| row.correction_impact.clone())
            .expect("the version's correction impact")
    }

    fn need_of(&self, read: &TopicWorkbenchWire, claim_text: &str) -> Option<ClaimReviewNeedWire> {
        read.claim_review_need(
            read.claims
                .iter()
                .find(|claim| claim.body == claim_text)
                .expect("the claim"),
        )
    }
}

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

fn kinds(events: &[RecordedDomainEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|recorded| match &recorded.event {
            DomainEvent::Concept(ConceptEvent::MeaningCorrected(_)) => "MeaningCorrected",
            DomainEvent::TopicContextAdvanced(_) => "TopicContextAdvanced",
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_)) => {
                "ReconsiderationOpened"
            }
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(_)) => "JudgmentRequested",
            _ => "other",
        })
        .collect()
}

// ── the reaction batch ────────────────────────────────────────────────────

#[tokio::test]
async fn a_correction_reaching_the_official_premise_chain_commits_one_batch_with_its_reaction() {
    let w = world(true).await;
    w.execution().await;
    w.link_p().await;
    w.f.link(OWNER, end(1, 1, 1), LinkTargetKindWire::Statement, None)
        .await;
    let topic_before = w.f.topic_version().await;
    let before = w.f.store.event_count();
    let judged: Vec<(Uuid, u64)> = [
        w.concept_stream(),
        decision_stream_id(w.f.topic),
        w.p,
        w.q,
        official_stream_id(w.f.topic),
        execution_stream_id(w.f.topic),
    ]
    .into_iter()
    .map(|stream| (stream, w.f.events_on(stream).len() as u64))
    .collect();
    let recording = Recording::new(&w.f);
    let request = w.fix();
    let command = request.command_id;
    let receipt = correct_meaning(
        &recording_ports(&w.f, &recording),
        &human(A),
        request.clone(),
    )
    .await
    .expect("corrected");
    assert_eq!(
        (receipt.concept, receipt.meaning, receipt.version),
        (1, 1, 2)
    );

    // One commit: the correction, the caused context advance, the opening and
    // the judgment request of the one irreversible execution, in that order,
    // each on its own stream, in one batch.
    let batch = recording.batch();
    assert_eq!(
        kinds(&batch.events),
        [
            "MeaningCorrected",
            "TopicContextAdvanced",
            "ReconsiderationOpened",
            "JudgmentRequested"
        ]
    );
    assert_eq!(
        batch
            .events
            .iter()
            .map(|recorded| recorded.header.stream_id)
            .collect::<Vec<_>>(),
        [
            w.concept_stream(),
            w.f.topic,
            official_stream_id(w.f.topic),
            execution_stream_id(w.f.topic)
        ]
    );
    let source = batch.events[0].header.event_id;
    assert_eq!(batch.events[0].header.causation_id, command);
    for recorded in &batch.events {
        assert_eq!(recorded.header.correlation_id, command);
    }
    for recorded in &batch.events[1..] {
        assert_eq!(
            recorded.header.causation_id, source,
            "caused by the correction"
        );
    }
    let cause = ChangeCause {
        kind: ChangeCauseKind::ConceptCorrected,
        target: ChangeTarget::ConceptMeaning {
            concept: 1,
            meaning: 1,
        },
        event_id: source,
    };
    let DomainEvent::TopicContextAdvanced(advanced) = &batch.events[1].event else {
        panic!("the advance")
    };
    assert_eq!(advanced.cause, Some(cause.clone()));
    assert_eq!(
        (advanced.material_id, advanced.material_version),
        (None, None)
    );
    assert_eq!(advanced.topic_id, w.f.topic);
    assert_eq!(advanced.advanced_by, id(A));
    let DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) =
        &batch.events[2].event
    else {
        panic!("the opening")
    };
    assert_eq!(opened.causes, [cause]);
    assert_eq!(opened.topic_version, topic_before + 1);
    assert_eq!((opened.reconsideration, opened.official_version), (1, 1));
    let DomainEvent::Execution(ExecutionEvent::JudgmentRequested(requested)) =
        &batch.events[3].event
    else {
        panic!("the judgment request")
    };
    assert_eq!(
        (
            requested.reconsideration,
            requested.official_version,
            requested.topic_version
        ),
        (1, 1, topic_before + 1)
    );

    // The batch declares the topic and concept streams, the decision stream,
    // every claim stream of the premise chain, the official stream and the
    // execution stream the reaction judged, at their judged versions, and has
    // no topic-wide guard.
    let declared: BTreeMap<Uuid, u64> = batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(
        declared.len(),
        batch.expected_versions.len(),
        "each stream once"
    );
    assert_eq!(declared[&w.f.topic], topic_before);
    for (stream, version) in judged {
        assert_eq!(declared[&stream], version, "{stream}");
    }
    assert!(!declared.contains_key(&w.out), "a claim outside the chain");
    assert!(batch.topic_guard.is_none());
    // The correction's own bodies and receipt are the 7.5 ones.
    assert_eq!(batch.content_writes.len(), 2);
    assert_eq!(
        w.since(before).len(),
        4,
        "exactly the four facts were recorded"
    );

    // Nothing else changed: no claim, decision or official record fact.
    let streams = w.streams_since(before);
    for stream in [w.p, w.q, w.out, decision_stream_id(w.f.topic)] {
        assert!(!streams.contains(&stream), "{stream}");
    }
    assert_eq!(
        w.f.store
            .events()
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::DecisionOfficialized(_)))
            .count(),
        1
    );

    // A retry is the original receipt and writes nothing.
    let events = w.f.store.event_count();
    assert_eq!(
        correct_meaning(&w.f.ports(), &human(A), request.clone())
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(w.f.store.event_count(), events);
    // The same key with any other input is a conflict, and writes nothing.
    for changed in [
        CorrectMeaningRequest {
            reason: "Another reason".into(),
            ..request.clone()
        },
        CorrectMeaningRequest {
            text: "Another text".into(),
            ..request.clone()
        },
        CorrectMeaningRequest {
            version: 2,
            ..request.clone()
        },
        CorrectMeaningRequest {
            meaning: 2,
            ..request.clone()
        },
    ] {
        assert_eq!(
            correct_meaning(&w.f.ports(), &human(A), changed).await,
            Err(WorkbenchError::Conflict)
        );
    }
    assert_eq!(w.f.store.event_count(), events);
    // Another member with the same command id is another key: judged afresh.
    assert_eq!(
        correct_meaning(&w.f.ports(), &human(B), request).await,
        Err(WorkbenchError::Conflict),
        "version 1 is no longer the meaning's current version"
    );
}

#[tokio::test]
async fn s06_s09_and_s02_show_the_same_reach_the_reaction_recorded() {
    let w = world(true).await;
    w.execution().await;
    w.link_p().await;
    w.f.link(OWNER, end(1, 1, 1), LinkTargetKindWire::Statement, None)
        .await;
    // A second meaning depends on the first; a third depends on the second
    // (never followed).
    w.f.create(B, "Invoice", "A bill").await;
    w.f.relate(B, end(2, 2, 1), end(1, 1, 1), RelationTypeWire::DependsOn)
        .await;
    w.f.relate(B, end(3, 3, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    let before = w.f.store.event_count();
    let topic_before = w.f.topic_version().await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let advanced_to = topic_before + 1;
    let anchor = format!("impact-change-v{advanced_to}");

    // S-06: the same for every member.
    let mut impacts = Vec::new();
    for viewer in MEMBERS {
        impacts.push(w.impact_of(viewer, (1, 1, 2)).await);
    }
    for impact in &impacts {
        assert_eq!(impact, &impacts[0], "shared topic content");
    }
    let impact = &impacts[0];
    assert_eq!(impact.decision, CorrectionDecisionWire::Reached);
    let read = w.f.read(OWNER).await;
    let linked = read
        .links
        .iter()
        .find(|link| link.current.target.kind == LinkTargetKindWire::Claim)
        .expect("the claim link");
    assert_eq!(impact.claims.len(), 1);
    assert_eq!(impact.claims[0].claim, linked.current.target.handle);
    assert_eq!(
        (
            impact.claims[0].linked_version,
            impact.claims[0].text.as_str(),
            impact.claims[0].review
        ),
        (1, P_TEXT, ImpactClaimReviewWire::ReviewNeeded)
    );
    assert_eq!(impact.officials, Vec::<u64>::new());
    assert_eq!(impact.wordings, Vec::<u64>::new());
    assert_eq!(
        impact.statements,
        [ideapot_wire::CorrectionStatementWire {
            statement: 1,
            version: 1
        }]
    );
    assert_eq!(
        impact.dependent_meanings,
        [ideapot_wire::CorrectionDependentWire {
            concept: 2,
            meaning: 2
        }]
    );
    assert_eq!(
        impact.reconsideration,
        Some(ideapot_wire::ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true
        })
    );
    assert_eq!(impact.change_anchor.as_deref(), Some(anchor.as_str()));
    assert!(impact.generated_drafts.is_empty() && !impact.generated_drafts_unavailable);
    assert_eq!(
        w.f.store.event_count(),
        before + 1 + 3,
        "the reads wrote nothing"
    );

    // S-09: the row the S-06 anchor names.
    let review = w.impact(OWNER).await;
    let row = review
        .changes
        .iter()
        .find(|change| change.topic_version == advanced_to)
        .expect("the row");
    assert_eq!(row.kinds, [ImpactCauseKindWire::ConceptCorrected]);
    assert_eq!(
        row.causes,
        ["Concept 1, meaning 1 was corrected from v1 to v2."]
    );
    assert_eq!(row.reason.as_deref(), Some(NEW_REASON));
    assert_eq!(row.changed_by.as_deref(), Some("zara"));
    let correction = row.concept_correction.as_ref().expect("the correction");
    assert_eq!(
        (
            correction.concept,
            correction.meaning,
            correction.previous_version,
            correction.version
        ),
        (1, 1, 1, 2)
    );
    assert_eq!(correction.statements.len(), 1);
    assert_eq!(correction.dependent_meanings.len(), 1);
    assert_eq!(row.claims.len(), 1);
    assert_eq!(row.claims[0].claim, P_TEXT);
    assert_eq!(
        row.claims[0].role,
        ImpactClaimRoleWire::LinkedToCorrectedMeaning
    );
    assert_eq!(row.claims[0].review, ImpactClaimReviewWire::ReviewNeeded);
    let decision = row.decision.as_ref().expect("the decision before");
    assert!(decision.determined);
    let official = row.official.as_ref().expect("the official record");
    assert!(official.determined && official.current);
    assert_eq!(
        official.reconsideration,
        Some(ideapot_wire::ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true
        })
    );
    assert_eq!(row.executions.len(), 1);
    assert!(row.executions[0].judgment_request.is_some());
    assert!(row.executions[0].treated_as_irreversible);
    // Rows of other causes keep their shape: only this row has a correction.
    assert_eq!(
        review
            .changes
            .iter()
            .filter(|change| change.concept_correction.is_some())
            .count(),
        1
    );
    // The same row for every member; no UUID that is not the claim's own.
    for viewer in MEMBERS {
        let other = w.impact(viewer).await;
        let other_row = other
            .changes
            .iter()
            .find(|change| change.topic_version == advanced_to)
            .unwrap();
        assert_eq!(other_row.concept_correction, row.concept_correction);
        assert_eq!(other_row.causes, row.causes);
    }
    let impact_json = json(row.concept_correction.as_ref().unwrap());
    assert!(!has_uuid(&impact_json));

    // S-02: the claim in the premise chain needs a review, no other claim does.
    let s02 = w.s02(OWNER).await;
    assert_eq!(
        w.need_of(&s02, P_TEXT),
        Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
    );
    assert_eq!(w.need_of(&s02, Q_TEXT), None);
    assert_eq!(w.need_of(&s02, OUT_TEXT), None);
    let claim = s02
        .claims
        .iter()
        .find(|claim| claim.body == P_TEXT)
        .unwrap();
    assert_eq!(
        claim.meaning_corrections,
        [ideapot_wire::ClaimMeaningCorrectionWire {
            concept: 1,
            meaning: 1,
            linked_version: 1,
            current_version: 2
        }]
    );
    // Every member reads the same S-02 reason; no id beyond the claim's own.
    for viewer in MEMBERS {
        assert_eq!(
            w.s02(viewer)
                .await
                .claims
                .iter()
                .map(|claim| claim.meaning_corrections.clone())
                .collect::<Vec<_>>(),
            s02.claims
                .iter()
                .map(|claim| claim.meaning_corrections.clone())
                .collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn a_link_to_the_official_record_or_the_current_wording_alone_reaches_the_decision() {
    for kind in [LinkTargetKindWire::Official, LinkTargetKindWire::Decision] {
        let w = world(true).await;
        w.execution().await;
        w.f.link(OWNER, end(1, 1, 1), kind, None).await;
        let before = w.f.store.event_count();
        let judged: Vec<(Uuid, u64)> = [
            decision_stream_id(w.f.topic),
            w.p,
            w.q,
            official_stream_id(w.f.topic),
        ]
        .into_iter()
        .map(|stream| (stream, w.f.events_on(stream).len() as u64))
        .collect();
        let recording = Recording::new(&w.f);
        correct_meaning(&recording_ports(&w.f, &recording), &human(A), w.fix())
            .await
            .expect("corrected");
        let declared: BTreeMap<Uuid, u64> = recording
            .batch()
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect();
        for (stream, version) in judged {
            assert_eq!(declared.get(&stream), Some(&version), "{kind:?}: {stream}");
        }
        assert_eq!(
            kinds(&w.since(before)),
            [
                "MeaningCorrected",
                "TopicContextAdvanced",
                "ReconsiderationOpened",
                "JudgmentRequested"
            ],
            "{kind:?}"
        );
        let impact = w.impact_of(OWNER, (1, 1, 2)).await;
        assert_eq!(impact.decision, CorrectionDecisionWire::Reached, "{kind:?}");
        assert!(impact.claims.is_empty());
        let review = w.impact(OWNER).await;
        let row = review
            .changes
            .iter()
            .find(|change| change.concept_correction.is_some())
            .expect("the row");
        assert!(row.decision.as_ref().unwrap().determined, "{kind:?}");
        assert!(row.official.as_ref().unwrap().determined, "{kind:?}");
        assert!(row.claims.is_empty());
    }
}

#[tokio::test]
async fn an_open_reconsideration_is_joined_and_never_opened_twice() {
    let w = world(true).await;
    w.execution().await;
    w.link_p().await;
    w.f.link(OWNER, end(2, 2, 1), LinkTargetKindWire::Decision, None)
        .await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let opened_at = w.f.topic_version().await;
    let before = w.f.store.event_count();
    // Another meaning linked to the current wording is corrected while the
    // reconsideration is open: the context advances again, nothing opens.
    w.f.correct(B, (2, 2, 1), "A purchase order", "Clearer")
        .await;
    assert_eq!(
        kinds(&w.since(before)),
        ["MeaningCorrected", "TopicContextAdvanced"],
        "no second opening and no new judgment request"
    );
    assert_eq!(w.f.topic_version().await, opened_at + 1);
    let joined = w.impact_of(OWNER, (2, 2, 2)).await;
    assert_eq!(joined.decision, CorrectionDecisionWire::Reached);
    assert_eq!(
        joined.reconsideration,
        Some(ideapot_wire::ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: false
        })
    );
    let first = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(
        first.reconsideration.map(|row| row.opened_by_this_change),
        Some(true)
    );
    let review = w.impact(OWNER).await;
    let rows: Vec<_> = review
        .changes
        .iter()
        .filter(|change| change.concept_correction.is_some())
        .collect();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(
            row.official
                .as_ref()
                .unwrap()
                .reconsideration
                .map(|row| row.reconsideration),
            Some(1)
        );
    }
}

#[tokio::test]
async fn a_current_wording_without_an_official_record_only_advances_the_topic() {
    let w = world(false).await;
    w.link_p().await;
    let before = w.f.store.event_count();
    let topic_before = w.f.topic_version().await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    assert_eq!(
        kinds(&w.since(before)),
        ["MeaningCorrected", "TopicContextAdvanced"]
    );
    assert_eq!(w.f.topic_version().await, topic_before + 1);
    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(impact.decision, CorrectionDecisionWire::Reached);
    assert_eq!(impact.reconsideration, None);
    assert!(
        impact.change_anchor.is_some(),
        "the row exists without an official record"
    );
}

// ── corrections that reach nothing there ─────────────────────────────────

#[tokio::test]
async fn a_claim_outside_the_chain_and_a_statement_leave_only_the_concept_stream_written() {
    let w = world(true).await;
    w.execution().await;
    w.f.link(
        OWNER,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some(OUT_TEXT),
    )
    .await;
    w.f.link(OWNER, end(1, 1, 1), LinkTargetKindWire::Statement, None)
        .await;
    let before = w.f.store.event_count();
    let topic_before = w.f.topic_version().await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    assert_eq!(w.streams_since(before), [w.concept_stream()]);
    assert_eq!(
        w.f.topic_version().await,
        topic_before,
        "the topic is untouched"
    );

    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(impact.decision, CorrectionDecisionWire::NotReached);
    assert_eq!(impact.claims.len(), 1);
    assert_eq!(impact.claims[0].text, OUT_TEXT);
    assert_eq!(impact.statements.len(), 1);
    assert!(impact.reconsideration.is_none() && impact.change_anchor.is_none());
    // No S-09 row is invented.
    assert!(w
        .impact(OWNER)
        .await
        .changes
        .iter()
        .all(|change| change.concept_correction.is_none()));
    // S-02 asks for the claim's review; the premise chain stays current.
    let s02 = w.s02(OWNER).await;
    assert_eq!(
        w.need_of(&s02, OUT_TEXT),
        Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
    );
    assert_eq!(w.need_of(&s02, P_TEXT), None);
    assert_eq!(w.need_of(&s02, Q_TEXT), None);
}

#[tokio::test]
async fn a_link_to_a_replaced_wording_is_no_decision_reach_and_a_link_free_meaning_says_so() {
    let w = world(false).await;
    w.f.link(OWNER, end(1, 1, 1), LinkTargetKindWire::Decision, None)
        .await;
    w.f.revise_decision().await;
    let before = w.f.store.event_count();
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    assert_eq!(w.streams_since(before), [w.concept_stream()]);
    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(impact.decision, CorrectionDecisionWire::NotReached);
    assert_eq!(
        impact.wordings,
        [1],
        "the past version is still shown as a target"
    );

    // A meaning with no link at all.
    let before = w.f.store.event_count();
    w.f.correct(B, (2, 2, 1), "A purchase order", "Clearer")
        .await;
    assert_eq!(w.streams_since(before), [w.concept_stream()]);
    let none = w.impact_of(OWNER, (2, 2, 2)).await;
    assert_eq!(
        none,
        CorrectionImpactWire {
            decision: CorrectionDecisionWire::NotReached,
            claims: Vec::new(),
            wordings: Vec::new(),
            officials: Vec::new(),
            statements: Vec::new(),
            dependent_meanings: Vec::new(),
            generated_drafts: Vec::new(),
            generated_drafts_unavailable: false,
            reconsideration: None,
            change_anchor: None,
        }
    );
}

#[tokio::test]
async fn a_link_made_after_a_correction_does_not_change_what_that_correction_reached() {
    let w = world(true).await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let first = w.impact_of(OWNER, (1, 1, 2)).await;
    assert!(first.claims.is_empty());
    w.f.link(OWNER, end(1, 1, 2), LinkTargetKindWire::Claim, Some(P_TEXT))
        .await;
    assert_eq!(
        w.impact_of(OWNER, (1, 1, 2)).await,
        first,
        "history is kept"
    );
    // The next correction does reach it.
    let before = w.f.store.event_count();
    w.f.correct(A, (1, 1, 2), "A paying organisation unit", "Narrower")
        .await;
    assert_eq!(
        kinds(&w.since(before)),
        [
            "MeaningCorrected",
            "TopicContextAdvanced",
            "ReconsiderationOpened"
        ]
    );
    assert_eq!(w.impact_of(OWNER, (1, 1, 3)).await.claims.len(), 1);
    assert_eq!(w.impact_of(OWNER, (1, 1, 2)).await, first);
}

#[tokio::test]
async fn only_one_depends_on_step_is_shown_and_only_for_active_relations() {
    let w = world(false).await;
    w.f.create(B, "Invoice", "A bill").await;
    w.f.create(B, "Receipt", "A proof").await;
    // Meaning 3 and meaning 4 depend, directly or not, on meaning 1.
    w.f.relate(B, end(2, 2, 1), end(1, 1, 1), RelationTypeWire::DependsOn)
        .await;
    w.f.relate(B, end(3, 3, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    w.f.relate(B, end(4, 4, 1), end(1, 1, 1), RelationTypeWire::Disputes)
        .await;
    w.f.relate(B, end(4, 4, 1), end(1, 1, 1), RelationTypeWire::RelatedTo)
        .await;
    let retracted =
        w.f.relate(B, end(3, 3, 1), end(1, 1, 1), RelationTypeWire::DependsOn)
            .await;
    retract_relation(
        &w.f.ports(),
        &human(B),
        w.f.retract_relation_request(retracted.relation, retracted.version, "Not so"),
    )
    .await
    .unwrap();
    let before = w.f.store.event_count();
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    assert_eq!(
        w.streams_since(before),
        [w.concept_stream()],
        "no link: no reaction"
    );
    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(
        impact.dependent_meanings,
        [ideapot_wire::CorrectionDependentWire {
            concept: 2,
            meaning: 2
        }]
    );
    assert!(impact.claims.is_empty() && impact.officials.is_empty());
}

#[tokio::test]
async fn a_chain_cut_short_leaves_an_unreached_claim_undetermined_and_records_nothing() {
    // Claim 0 is the premise, claim n depends on claim n + 1: claims past the
    // chain depth cap are cut off.
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    let mut claims = Vec::new();
    for n in 0..10 {
        claims.push(
            f.claim(OWNER, &format!("Claim {n}"), "Uncertainty", None)
                .await,
        );
    }
    for pair in claims.windows(2) {
        f.workbench(
            OWNER,
            WorkbenchActionWire::RelateClaim {
                claim_id: pair[0],
                related_claim_id: pair[1],
                kind: "Depends on".into(),
            },
        )
        .await;
    }
    f.proposed_decision(vec![claims[0]]).await;
    let w = World {
        f: Arc::new(f),
        p: claims[0],
        q: claims[1],
        out: claims[9],
    };
    w.f.link(
        OWNER,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some("Claim 9"),
    )
    .await;
    let before = w.f.store.event_count();
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    assert_eq!(w.streams_since(before), [w.concept_stream()]);
    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(impact.decision, CorrectionDecisionWire::Undetermined);
    assert!(
        impact.change_anchor.is_none(),
        "an undetermined reach records nothing"
    );
    // A claim the chain does hold is a decision reach.
    let w2 = world(false).await;
    w2.f.link(OWNER, end(1, 1, 1), LinkTargetKindWire::Claim, Some(Q_TEXT))
        .await;
    let before = w2.f.store.event_count();
    w2.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    assert_eq!(
        kinds(&w2.since(before)),
        ["MeaningCorrected", "TopicContextAdvanced"]
    );
}

// ── stale claim links ─────────────────────────────────────────────────────

#[tokio::test]
async fn a_stale_claim_link_clears_when_the_claim_is_reviewed_relinked_or_unlinked() {
    // Reviewed.
    let w = world(false).await;
    w.f.link(
        OWNER,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some(OUT_TEXT),
    )
    .await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    assert_eq!(
        w.need_of(&w.s02(B).await, OUT_TEXT),
        Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
    );
    w.f.review(B, w.out, "Uncertainty").await;
    assert_eq!(w.need_of(&w.s02(B).await, OUT_TEXT), None);
    // The correction and its recorded reach stay, now reviewed since.
    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(
        impact.claims[0].review,
        ImpactClaimReviewWire::ReviewedSince
    );
    // A new correction asks again, against the newest version.
    w.f.correct(A, (1, 1, 2), "Narrower", "Again").await;
    let read = w.s02(B).await;
    let claim = read
        .claims
        .iter()
        .find(|claim| claim.body == OUT_TEXT)
        .unwrap();
    assert_eq!(claim.meaning_corrections.len(), 1);
    assert_eq!(claim.meaning_corrections[0].linked_version, 1);
    assert_eq!(claim.meaning_corrections[0].current_version, 3);

    // Relinked to the current meaning version.
    let w = world(false).await;
    w.f.link(
        OWNER,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some(OUT_TEXT),
    )
    .await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let read = w.f.read(OWNER).await;
    let target = LinkTargetChoiceWire {
        kind: LinkTargetKindWire::Claim,
        handle: read.links[0].current.target.handle,
        version: read.links[0].current.target.current_version,
    };
    correct_link(
        &w.f.ports(),
        &human(OWNER),
        w.f.correct_link_request(&read, 1, 1, end(1, 1, 2), target, "Still true"),
    )
    .await
    .unwrap();
    assert_eq!(w.need_of(&w.s02(B).await, OUT_TEXT), None);

    // Unlinked.
    let w = world(false).await;
    w.f.link(
        OWNER,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some(OUT_TEXT),
    )
    .await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let read = w.f.read(OWNER).await;
    retract_link(
        &w.f.ports(),
        &human(OWNER),
        w.f.retract_link_request(&read, 1, 1, "Not about this"),
    )
    .await
    .unwrap();
    assert_eq!(w.need_of(&w.s02(B).await, OUT_TEXT), None);
}

// ── races and failures ────────────────────────────────────────────────────

/// Runs the correction `request` as `who` with its commit held, runs `other`
/// and releases it, returning the correction's outcome.
async fn held_correction<F, Fut>(
    w: &World,
    who: u128,
    request: CorrectMeaningRequest,
    other: F,
) -> Result<ConceptReceipt, WorkbenchError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    let hold =
        w.f.store
            .hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = w.f.clone();
    let pending =
        tokio::spawn(async move { correct_meaning(&writer.ports(), &human(who), request).await });
    hold.wait_held().await;
    other().await;
    hold.release();
    pending.await.unwrap()
}

#[tokio::test]
async fn anything_the_reaction_judged_that_moves_before_the_commit_conflicts_with_no_trace() {
    for race in 0..5 {
        let w = world(true).await;
        w.execution().await;
        w.link_p().await;
        let events = w.f.store.event_count();
        let request = w.fix();
        let outcome = held_correction(&w, A, request.clone(), || async {
            match race {
                // The decision wording is revised.
                0 => w.f.revise_decision().await,
                // A claim of the premise chain is reviewed.
                1 => w.f.review(B, w.q, "Uncertainty").await,
                // Another execution registers.
                2 => w.execution().await,
                // A link of the corrected meaning changes.
                3 => {
                    let read = w.f.read(OWNER).await;
                    retract_link(
                        &w.f.ports(),
                        &human(OWNER),
                        w.f.retract_link_request(&read, 1, 1, "Not about this"),
                    )
                    .await
                    .unwrap();
                }
                // Another member's correction of the same meaning wins.
                _ => {
                    w.f.correct(B, (1, 1, 1), "Another view", "Mine").await;
                }
            }
        })
        .await;
        assert_eq!(outcome, Err(WorkbenchError::Conflict), "race {race}");
        // Only the competitor wrote: no event, body or receipt of the loser.
        let added = w.f.store.event_count() - events;
        assert!(added >= 1, "race {race}");
        assert!(
            !w.since(events)
                .iter()
                .any(|recorded| matches!(&recorded.event,
                    DomainEvent::Concept(ConceptEvent::MeaningCorrected(c)) if c.author == id(A))),
            "race {race}: the loser left a correction"
        );
        let topic_advances = w
            .since(events)
            .iter()
            .filter(|recorded| {
                matches!(&recorded.event, DomainEvent::TopicContextAdvanced(event)
                    if event.cause.as_ref().is_some_and(|cause| cause.kind == ChangeCauseKind::ConceptCorrected)
                        && recorded.header.causation_id == request.command_id)
            })
            .count();
        assert_eq!(topic_advances, 0, "race {race}");
    }
}

#[tokio::test]
async fn a_failed_commit_of_the_reaction_batch_leaves_nothing_and_the_retry_records_it_once() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::ProjectionUpdate,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let w = world(true).await;
        w.execution().await;
        w.link_p().await;
        let events = w.f.store.event_count();
        let topic = w.f.topic_version().await;
        let recording = Recording::new(&w.f);
        let request = w.fix();
        w.f.store.fail_next_commit_at(stage);
        assert_eq!(
            correct_meaning(
                &recording_ports(&w.f, &recording),
                &human(A),
                request.clone()
            )
            .await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(w.f.store.event_count(), events, "{stage:?}");
        assert_eq!(w.f.topic_version().await, topic, "{stage:?}");
        for write in &recording.batch().content_writes {
            assert_eq!(
                w.f.store.content(&write.reference),
                None,
                "{stage:?}: a body leaked"
            );
        }
        let retried = correct_meaning(&w.f.ports(), &human(A), request.clone())
            .await
            .unwrap();
        assert_eq!(w.f.store.event_count(), events + 4, "{stage:?}");
        assert_eq!(
            correct_meaning(&w.f.ports(), &human(A), request)
                .await
                .unwrap(),
            retried
        );
        assert_eq!(w.f.store.event_count(), events + 4, "{stage:?}");
    }
}

#[tokio::test]
async fn a_removed_member_and_a_non_member_are_refused_and_leave_no_trace() {
    let w = world(true).await;
    w.execution().await;
    w.link_p().await;
    let request = w.fix();
    w.f.member(A, MembershipAction::Remove).await;
    let events = w.f.store.event_count();
    for who in [A, OUTSIDER] {
        assert_eq!(
            correct_meaning(&w.f.ports(), &human(who), request.clone()).await,
            Err(WorkbenchError::NotFound),
            "{who}"
        );
    }
    assert_eq!(w.f.store.event_count(), events);
    // A replay of the removed member's earlier success is not served either.
    let w = world(true).await;
    w.execution().await;
    w.link_p().await;
    let request = w.fix();
    correct_meaning(&w.f.ports(), &human(A), request.clone())
        .await
        .unwrap();
    w.f.member(A, MembershipAction::Remove).await;
    let events = w.f.store.event_count();
    assert_eq!(
        correct_meaning(&w.f.ports(), &human(A), request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.f.store.event_count(), events);
}

#[tokio::test]
async fn every_read_takes_one_snapshot_one_recheck_and_writes_nothing() {
    let w = world(true).await;
    w.execution().await;
    w.link_p().await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let events = w.f.store.event_count();

    let reads = Arc::new(Recording::new(&w.f));
    let access = Arc::new(AccessCounter {
        store: w.f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    ConceptService::new(
        reads.clone(),
        access.clone(),
        w.f.store.clone(),
        w.f.clock.clone(),
    )
    .read_reflected(id(OWNER), w.f.topic)
    .await
    .unwrap();
    assert_eq!(reads.snapshots(), 1, "S-06: one full snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "S-06: one recheck");

    let reads = Arc::new(Recording::new(&w.f));
    let access = Arc::new(AccessCounter {
        store: w.f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    ImpactReviewService::new(
        reads.clone(),
        access.clone(),
        w.f.store.clone(),
        w.f.clock.clone(),
    )
    .read_reflected(id(OWNER), w.f.topic)
    .await
    .unwrap();
    assert_eq!(reads.snapshots(), 1, "S-09: one full snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "S-09: one recheck");

    // S-02 takes no snapshot beyond what it took before a correction existed.
    let snapshots_of = |f: Arc<Fixture>| async move {
        let reads = Arc::new(Recording::new(&f));
        TopicWorkbenchService::new(
            reads.clone(),
            f.store.clone(),
            f.store.clone(),
            f.clock.clone(),
        )
        .read(id(OWNER), f.topic)
        .await
        .unwrap();
        reads.snapshots()
    };
    let plain = world(true).await;
    assert_eq!(
        snapshots_of(w.f.clone()).await,
        snapshots_of(plain.f.clone()).await,
        "S-02: the correction adds no snapshot"
    );
    assert_eq!(w.f.store.event_count(), events, "every read wrote nothing");
}

#[tokio::test]
async fn a_failing_assessment_fails_the_read_and_never_reads_as_no_impact() {
    let w = world(true).await;
    w.link_p().await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    // The reason of the correction cannot be read: S-09 fails whole.
    let reason =
        w.f.store
            .events()
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::Concept(ConceptEvent::MeaningCorrected(event)) => Some(event.reason),
                _ => None,
            })
            .expect("the correction");
    let gated = Arc::new(GatedContent {
        store: w.f.store.clone(),
        hidden: Mutex::new(BTreeSet::from([(reason.content_id, reason.version)])),
    });
    assert!(ImpactReviewService::new(
        w.f.store.clone(),
        w.f.store.clone(),
        gated,
        w.f.clock.clone(),
    )
    .read_reflected(id(OWNER), w.f.topic)
    .await
    .is_err());
    // The claim a link names cannot be read on S-06: the whole read fails.
    let hidden =
        w.f.store
            .events()
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::ClaimRecorded(event) if event.claim_id == w.p => Some(event.body),
                _ => None,
            })
            .expect("the claim");
    let gated = Arc::new(GatedContent {
        store: w.f.store.clone(),
        hidden: Mutex::new(BTreeSet::from([(hidden.content_id, hidden.version)])),
    });
    assert_eq!(
        ConceptService::new(
            w.f.store.clone(),
            w.f.store.clone(),
            gated,
            w.f.clock.clone(),
        )
        .read_reflected(id(OWNER), w.f.topic)
        .await
        .map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
}

#[tokio::test]
async fn a_private_source_never_reaches_the_impact_and_a_viewer_never_sees_another_viewers_hidden_source(
) {
    let (f, _private) = private_fixture(true).await;
    let w = World {
        f: Arc::new(f),
        p: Uuid::nil(),
        q: Uuid::nil(),
        out: Uuid::nil(),
    };
    // Corrected by the member with the owner's Only-me material cited: the
    // sources stay the owner's alone, while the reach is the same for all.
    let outsider_read = w.f.read(B).await;
    assert!(!json(&outsider_read).contains("Private"));
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let mut impacts = Vec::new();
    for viewer in MEMBERS {
        impacts.push(w.impact_of(viewer, (1, 1, 2)).await);
    }
    for impact in &impacts {
        assert_eq!(impact, &impacts[0]);
        assert!(!has_uuid(&json(impact)));
    }
    for viewer in MEMBERS {
        let read = w.f.read(viewer).await;
        assert!(!json(&read.concepts[0].meanings[0].current.correction_impact).contains("Private"));
    }
}

#[tokio::test]
async fn the_reasons_every_surface_gives_name_the_correction_by_numbers_only() {
    let w = world(true).await;
    w.link_p().await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let sentence = "Concept 1, meaning 1 was corrected from v1 to v2; recorded links to it may depend on the earlier meaning.";
    let understanding = TopicUnderstandingService::new(
        w.f.store.clone(),
        w.f.store.clone(),
        w.f.store.clone(),
        w.f.clock.clone(),
        None,
    );
    let agreement = TopicAgreementService::new(
        w.f.store.clone(),
        w.f.store.clone(),
        w.f.store.clone(),
        w.f.clock.clone(),
    );
    for viewer in [OWNER, B] {
        // S-07: the member's earlier alignment check is no longer current.
        let read = understanding.read(id(viewer), w.f.topic).await.unwrap();
        let reasons: Vec<_> = read
            .my_checks
            .iter()
            .flat_map(|check| check.invalidation_reasons.iter())
            .collect();
        assert!(
            reasons.iter().any(|reason| reason.as_str() == sentence),
            "{viewer}: {reasons:?}"
        );
        // S-08: the decision statements are no longer current.
        let change = agreement
            .read(id(viewer), w.f.topic)
            .await
            .unwrap()
            .context_change
            .expect("the statements are no longer current");
        assert!(change
            .reasons
            .iter()
            .any(|reason| reason.as_str() == sentence));
        let text = json(&(&read.my_checks, &change.reasons));
        assert!(!text.contains(NEW_TEXT) && !text.contains(NEW_REASON));
    }
    // A non-member reads nothing; the topic reads are `not found`.
    assert_eq!(
        understanding
            .read(id(OUTSIDER), w.f.topic)
            .await
            .map(|_| ())
            .unwrap_err(),
        WorkbenchError::NotFound
    );
}

/// Appends, as an older build recorded it, a meaning correction that wrote the
/// concept stream alone (no context advance), whatever its links reached.
async fn inject_correction(f: &Fixture, version: u64) {
    use ideapot_application::{
        canonicalize, ContentWrite, ExpectedStreamVersion, IdempotencyRecord, MeaningCorrected,
    };
    let template = f.concept_events().pop().expect("a concept event");
    let stream = concept_stream_id(f.topic);
    let events = f.concept_events().len() as u64;
    let text = ContentRef {
        content_id: id(0xC0FFEE + u128::from(version)),
        version: 1,
    };
    let reason = ContentRef {
        content_id: id(0xC0FFEF + u128::from(version)),
        version: 1,
    };
    let event = DomainEvent::Concept(ConceptEvent::MeaningCorrected(MeaningCorrected {
        topic_id: f.topic,
        topic_version: 3,
        concept: 1,
        meaning: 1,
        previous_version: version - 1,
        version,
        text: text.clone(),
        reason: reason.clone(),
        author: id(A),
        sources: Vec::new(),
    }));
    let mut recorded = template;
    recorded.header.event_id = id(0xBAD5 + u128::from(version));
    recorded.header.payload = canonicalize(&event);
    recorded.event = event;
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version: events,
            }],
            events: vec![recorded],
            content_writes: vec![
                ContentWrite {
                    reference: text,
                    body: "An older build's meaning".into(),
                },
                ContentWrite {
                    reference: reason,
                    body: "An older build's reason".into(),
                },
            ],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: ideapot_application::IdempotencyKey {
                    principal_id: id(A),
                    command_type: "StrayCorrection".into(),
                    scope_marker: f.topic.to_string(),
                    key: id(0xBAD6 + u128::from(version)),
                },
                request_digest: [3; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("the older correction commits");
}

#[tokio::test]
async fn a_correction_recorded_before_the_reaction_existed_shows_its_derived_reach_and_nothing_recorded(
) {
    let w = world(true).await;
    w.execution().await;
    w.link_p().await;
    let events = w.f.store.event_count();
    let topic = w.f.topic_version().await;
    inject_correction(&w.f, 2).await;
    assert_eq!(w.f.store.event_count(), events + 1);
    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(impact.decision, CorrectionDecisionWire::Reached);
    assert_eq!(impact.claims.len(), 1);
    // No reaction was recorded, so there is nothing to anchor, join or open.
    assert!(impact.change_anchor.is_none() && impact.reconsideration.is_none());
    assert_eq!(w.f.topic_version().await, topic);
    assert!(w
        .impact(OWNER)
        .await
        .changes
        .iter()
        .all(|change| change.concept_correction.is_none()));
    // The claim still asks for its review.
    assert_eq!(
        w.need_of(&w.s02(OWNER).await, P_TEXT),
        Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
    );
}

#[tokio::test]
async fn a_link_whose_recorded_tuple_is_not_in_its_targets_history_fails_the_command_and_every_read(
) {
    use ideapot_application::LinkTarget;
    for malformed in [
        // A claim version the claim never had.
        0, // The official record with another wording version than it recorded.
        1,
    ] {
        let w = world(true).await;
        w.execution().await;
        w.link_p().await;
        // A first, whole correction records its reaction.
        w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
        let target = if malformed == 0 {
            LinkTarget::Claim {
                claim_id: w.p,
                version: 9,
            }
        } else {
            LinkTarget::Official {
                official_version: 1,
                wording_version: 7,
                topic_version: 3,
            }
        };
        super::relations::inject_link(&w.f, target, malformed).await;
        let events = w.f.store.event_count();
        // The next correction would reach the claim and advance the topic: it
        // is refused whole, nothing committed.
        assert_eq!(
            correct_meaning(
                &w.f.ports(),
                &human(A),
                w.f.correct_request(1, 1, 2, "Narrower", "Again")
            )
            .await,
            Err(WorkbenchError::Unavailable),
            "{malformed}"
        );
        assert_eq!(w.f.store.event_count(), events, "{malformed}");
        // Every read that derives a reach fails the same way.
        assert_eq!(
            w.f.read_result(OWNER).await.map(|_| ()),
            Err(WorkbenchError::Unavailable)
        );
        let wb = TopicWorkbenchService::new(
            w.f.store.clone(),
            w.f.store.clone(),
            w.f.store.clone(),
            w.f.clock.clone(),
        );
        assert_eq!(
            wb.read(id(OWNER), w.f.topic).await.map(|_| ()),
            Err(WorkbenchError::Unavailable)
        );
        assert!(ImpactReviewService::new(
            w.f.store.clone(),
            w.f.store.clone(),
            w.f.store.clone(),
            w.f.clock.clone(),
        )
        .read_reflected(id(OWNER), w.f.topic)
        .await
        .is_err());
    }
}

#[tokio::test]
async fn a_relinked_or_retracted_link_no_longer_asks_for_the_review_on_s06() {
    for retract in [false, true] {
        let w = world(false).await;
        w.f.link(
            OWNER,
            end(1, 1, 1),
            LinkTargetKindWire::Claim,
            Some(OUT_TEXT),
        )
        .await;
        w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
        assert_eq!(
            w.impact_of(OWNER, (1, 1, 2)).await.claims[0].review,
            ImpactClaimReviewWire::ReviewNeeded
        );
        let read = w.f.read(OWNER).await;
        if retract {
            retract_link(
                &w.f.ports(),
                &human(OWNER),
                w.f.retract_link_request(&read, 1, 1, "Not about this"),
            )
            .await
            .unwrap();
        } else {
            let target = LinkTargetChoiceWire {
                kind: LinkTargetKindWire::Claim,
                handle: read.links[0].current.target.handle,
                version: read.links[0].current.target.current_version,
            };
            correct_link(
                &w.f.ports(),
                &human(OWNER),
                w.f.correct_link_request(&read, 1, 1, end(1, 1, 2), target, "Still true"),
            )
            .await
            .unwrap();
        }
        // The same judgement S-02 and attention use: the need is gone.
        assert_eq!(w.need_of(&w.s02(B).await, OUT_TEXT), None, "{retract}");
        let impact = w.impact_of(OWNER, (1, 1, 2)).await;
        assert_eq!(
            impact.claims[0].review,
            ImpactClaimReviewWire::NotApplicable,
            "{retract}"
        );
    }
}

#[tokio::test]
async fn a_linked_claims_state_and_condition_at_the_linked_version_are_shown() {
    let w = world(false).await;
    w.link_p().await;
    w.f.correct(A, (1, 1, 1), NEW_TEXT, NEW_REASON).await;
    let impact = w.impact_of(OWNER, (1, 1, 2)).await;
    assert_eq!(
        impact.claims[0].epistemic_state.as_deref(),
        Some("Conditional assumption")
    );
    assert_eq!(
        impact.claims[0].condition.as_deref(),
        Some("Only for paying customers")
    );
}
