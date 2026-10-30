// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Claim-correction lineage, authorized impact, and safe context-change markers.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use ideapot_application::{
    services::{
        agreement::{handle_agreement, TopicAgreementService},
        ai_impact::AiImpact,
        understanding::{handle_understanding, TopicUnderstandingService},
    },
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    *,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{
        MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    },
    AiStaleReasonWire,
};
use parking_lot::Mutex;
use std::sync::Arc;

fn principal(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

#[derive(Default)]
struct Model(Mutex<Vec<ModelRequest>>);
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.0.lock().push(request);
        Ok(ModelAnswer {
            evidence: Vec::new(),
            hypotheses: vec!["Recorded hypothesis".into()],
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
        })
    }
}

struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    owner: Uuid,
    member: Uuid,
    topic: Uuid,
}
impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(1, 1000);
        let clock = FakeClock::new(1_700_000_000_000);
        let owner = Uuid::from_u128(1);
        let member = Uuid::from_u128(2);
        store.set_handle(owner, "owner");
        store.set_handle(member, "member");
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &principal(owner),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Correction topic".into(),
                purpose: "Review a claim without inventing consensus".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        let f = Self {
            store,
            ids,
            clock,
            owner,
            member,
            topic,
        };
        f.membership(member, MembershipAction::Admit).await;
        for member in [owner, member] {
            f.membership(
                member,
                MembershipAction::Relate {
                    reason: "Relevant perspective".into(),
                },
            )
            .await;
        }
        f
    }
    async fn membership(&self, member_id: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &principal(self.owner),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                member_id,
                action,
            },
        )
        .await
        .unwrap();
    }
    async fn execute(&self, action: WorkbenchActionWire) -> WorkbenchResultWire {
        self.execute_at(self.topic, action).await
    }
    async fn execute_at(&self, topic: Uuid, action: WorkbenchActionWire) -> WorkbenchResultWire {
        handle_workbench(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &MemoryBlobStore::new(),
            self.store.as_ref(),
            &StubExtractionPort::new(),
            &self.ids,
            &self.clock,
            &principal(self.owner),
            WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: topic,
                action,
            },
        )
        .await
        .unwrap()
    }
    async fn material(&self, audience: &str) -> Uuid {
        self.execute(WorkbenchActionWire::RegisterMaterial {
            filename: "evidence.md".into(),
            title: format!("{audience} evidence"),
            body: "Confirmed evidence content".into(),
            audience: audience.into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        })
        .await
        .target_id
    }
    async fn claim(&self, material: Uuid) -> Uuid {
        self.execute(WorkbenchActionWire::RecordClaim {
            body: "An uncertain judgment".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![cite(material)],
            condition: None,
            scope: None,
            review_result: None,
        })
        .await
        .target_id
    }
    async fn raise(&self, claim_id: Uuid, version: u64) -> Uuid {
        self.execute(WorkbenchActionWire::RaiseObjection {
            claim_id,
            version,
            cited_evidence: None,
            reason: "The judgment needs correction".into(),
        })
        .await
        .target_id
    }
    async fn resolve(&self, objection_id: Uuid, claim_version: u64, material: Uuid, status: &str) {
        self.execute(WorkbenchActionWire::ResolveObjection {
            objection_id,
            version: 1,
            claim_version,
            status: status.into(),
            known_reason: None,
            state: "Uncertainty".into(),
            evidence: vec![cite(material)],
            condition: None,
            result: "The evidence changes the reviewed judgment".into(),
        })
        .await;
    }
    async fn correct(&self, claim_id: Uuid, claim_version: u64, material: Uuid) -> Uuid {
        let objection = self.raise(claim_id, claim_version).await;
        self.resolve(objection, claim_version, material, "Accepted")
            .await;
        self.snapshot()
            .await
            .events
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                DomainEvent::ClaimReviewed(review) if review.claim_id == claim_id => {
                    Some(record.header.event_id)
                }
                _ => None,
            })
            .unwrap()
    }
    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }
    async fn session(&self) -> Uuid {
        approve_data_processing(
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &principal(self.owner),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: Vec::new(),
                approver_id: self.owner,
                approved_topic_ids: vec![self.topic],
            },
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
        open_ai_session(
            self.store.as_ref(),
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &principal(self.owner),
            self.topic,
            Some(10),
        )
        .await
        .unwrap()
        .session_id
    }
    async fn ask(&self, model: &Model, session: Uuid, question: &str) -> AiSessionResult {
        ask_question(
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            model,
            &self.ids,
            &self.clock,
            &principal(self.owner),
            session,
            self.ids.next_uuid(),
            question.into(),
            None,
            "gpt-6-luna",
            Some(12000),
        )
        .await
        .unwrap()
    }
    async fn summary(
        &self,
        model: &Model,
        session: Uuid,
        turn: Uuid,
    ) -> Result<AiSessionResult, AiSessionCommandError> {
        compose_summary(
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            model,
            &self.ids,
            &self.clock,
            &principal(self.owner),
            session,
            self.ids.next_uuid(),
            vec![turn],
            Vec::new(),
            "gpt-6-luna",
            Some(12000),
        )
        .await
    }
    async fn view(&self, session: Uuid) -> AiSessionView {
        self.store.session_content(session).await.unwrap().unwrap()
    }
    async fn understanding(
        &self,
        who: Uuid,
        action: UnderstandingActionWire,
    ) -> WorkbenchResultWire {
        handle_understanding(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &principal(who),
            UnderstandingCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .unwrap()
    }
    async fn agreement(&self, who: Uuid, action: AgreementActionWire) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &principal(who),
            AgreementCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .unwrap();
    }
}
fn cite(material_id: Uuid) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id,
        version: 1,
    }
}

#[tokio::test]
async fn accepted_correction_stales_prior_outputs_and_regeneration_uses_latest_review_lineage() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let session = f.session().await;
    let model = Model::default();
    f.ask(&model, session, "OLD_QUESTION_BEFORE_CORRECTION")
        .await;
    let first = f.view(session).await.turns[0].answer_ref.content_id;
    f.summary(&model, session, first).await.unwrap();
    let before = f.view(session).await;
    let summary = before.summaries[0].output.content_id;
    let snapshot = f.snapshot().await;
    assert!(AiImpact::evaluate(f.owner, &snapshot, &before)
        .impacted_derivatives(&ChangeTarget::Claim { id: claim })
        .is_empty());

    // Merely raising, maintaining, rejecting or leaving unresolved never corrects a claim.
    let objection = f.raise(claim, 1).await;
    f.execute(WorkbenchActionWire::MaintainObjection {
        objection_id: objection,
        version: 1,
        known_reason: None,
    })
    .await;
    let unresolved = f.raise(claim, 1).await;
    f.resolve(unresolved, 1, material, "Unresolved").await;
    let rejected = f.raise(claim, 1).await;
    f.resolve(rejected, 1, material, "Rejected").await;
    let unchanged = AiImpact::evaluate(f.owner, &f.snapshot().await, &before);
    assert!(!unchanged.is_stale(first));
    assert!(unchanged
        .impacted_derivatives(&ChangeTarget::Claim { id: claim })
        .is_empty());

    let review_event = f.correct(claim, 1, material).await;
    let snapshot = f.snapshot().await;
    let impact = AiImpact::evaluate(f.owner, &snapshot, &before);
    assert_eq!(impact.stale(first), vec![AiStaleReasonWire::ClaimCorrected]);
    assert!(impact
        .stale(summary)
        .contains(&AiStaleReasonWire::DependsOnStaleAnswer));
    assert_eq!(
        impact.impacted_derivatives(&ChangeTarget::Claim { id: claim }),
        [first, summary].into_iter().collect()
    );
    assert!(impact
        .impacted_derivatives(&ChangeTarget::Claim {
            id: Uuid::from_u128(999)
        })
        .is_empty());
    let calls = model.0.lock().len();
    assert!(matches!(f.summary(&model, session, first).await,
        Err(AiSessionCommandError::Invalid(message)) if message.contains("regenerate")));
    assert_eq!(
        model.0.lock().len(),
        calls,
        "stale answers must not reach inference"
    );

    let fresh = f
        .ask(&model, session, "Regenerate against the corrected claim")
        .await;
    assert!(fresh.answer.unwrap().stale.is_empty());
    assert!(!model
        .0
        .lock()
        .last()
        .unwrap()
        .prompt
        .contains("OLD_QUESTION_BEFORE_CORRECTION"));
    let current = f.view(session).await;
    let latest = current.turns.last().unwrap();
    assert!(latest
        .provenance
        .as_ref()
        .unwrap()
        .used_event_ids
        .contains(&review_event));
    let fresh_id = latest.answer_ref.content_id;
    let impact = AiImpact::evaluate(f.owner, &snapshot, &current);
    assert!(!impact.is_stale(fresh_id));
    assert_eq!(
        impact.impacted_derivatives(&ChangeTarget::Claim { id: claim }),
        [first, summary].into_iter().collect()
    );
    f.summary(&model, session, fresh_id).await.unwrap();
    let current = f.view(session).await;
    let latest_summary = current.summaries.last().unwrap();
    assert!(latest_summary
        .provenance
        .as_ref()
        .unwrap()
        .used_event_ids
        .contains(&review_event));
    assert!(!AiImpact::evaluate(f.owner, &snapshot, &current)
        .is_stale(latest_summary.output.content_id));

    let newest_review = f.correct(claim, 2, material).await;
    let newest_snapshot = f.snapshot().await;
    assert!(AiImpact::evaluate(f.owner, &newest_snapshot, &current).is_stale(fresh_id));
    f.ask(&model, session, "Regenerate after the second correction")
        .await;
    let newest = f.view(session).await;
    let latest = newest.turns.last().unwrap();
    let lineage = &latest.provenance.as_ref().unwrap().used_event_ids;
    assert!(lineage.contains(&newest_review));
    assert!(
        !lineage.contains(&review_event),
        "only the current claim state was used"
    );
    assert!(!AiImpact::evaluate(f.owner, &newest_snapshot, &newest)
        .is_stale(latest.answer_ref.content_id));
}

#[tokio::test]
async fn correction_impact_propagates_through_answer_and_summary_only_lineage() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let session = f.session().await;
    f.ask(&Model::default(), session, "Initial answer").await;
    let mut view = f.view(session).await;
    let first = view.turns[0].answer_ref.clone();
    let mut second = view.turns[0].clone();
    second.answer_ref.content_id = f.ids.next_uuid();
    second.question_ref.content_id = f.ids.next_uuid();
    second.event_id = f.ids.next_event_id();
    second.provenance = Some(SessionProvenance {
        output_id: second.answer_ref.clone(),
        command_id: f.ids.next_uuid(),
        used_content: vec![first.clone()],
        used_event_ids: Vec::new(),
    });
    let second_ref = second.answer_ref.clone();
    view.turns.push(second);
    let output = ContentRef {
        content_id: f.ids.next_uuid(),
        version: 1,
    };
    view.summaries.push(SessionSummary {
        summary_id: f.ids.next_uuid(),
        turns: vec![second_ref.clone()],
        materials: Vec::new(),
        output: output.clone(),
        provenance: Some(SessionProvenance {
            output_id: output.clone(),
            command_id: f.ids.next_uuid(),
            used_content: vec![second_ref.clone()],
            used_event_ids: Vec::new(),
        }),
    });
    f.correct(claim, 1, material).await;
    let snapshot = f.snapshot().await;
    let impact = AiImpact::evaluate(f.owner, &snapshot, &view);
    assert_eq!(
        impact.stale(first.content_id),
        vec![AiStaleReasonWire::ClaimCorrected]
    );
    for id in [second_ref.content_id, output.content_id] {
        assert_eq!(
            impact.stale(id),
            vec![AiStaleReasonWire::DependsOnStaleAnswer]
        );
    }
    assert_eq!(
        impact.impacted_derivatives(&ChangeTarget::Claim { id: claim }),
        [first.content_id, second_ref.content_id, output.content_id]
            .into_iter()
            .collect()
    );
    for turn in &mut view.turns {
        turn.provenance = None;
    }
    view.summaries[0].provenance = None;
    let legacy = AiImpact::evaluate(f.owner, &snapshot, &view);
    assert!(!legacy.is_stale(first.content_id));
    assert!(legacy
        .impacted_derivatives(&ChangeTarget::Claim { id: claim })
        .is_empty());
}

#[tokio::test]
async fn correction_sources_are_validated_and_hidden_citations_do_not_change_public_status() {
    let f = Fixture::new().await;
    let private = f.material("Only me").await;
    let public = f.material("Topic members").await;
    let claim = f.claim(private).await;
    let session = f.session().await;
    f.ask(&Model::default(), session, "Initial judgment").await;
    let view = f.view(session).await;
    let output = view.turns[0].answer_ref.content_id;
    let review_event = f.correct(claim, 1, public).await;
    let snapshot = f.snapshot().await;
    let owner = AiImpact::evaluate(f.owner, &snapshot, &view);
    let member = AiImpact::evaluate(f.member, &snapshot, &view);
    assert_eq!(
        member.stale(output),
        vec![AiStaleReasonWire::ClaimCorrected]
    );
    assert_eq!(
        serde_json::to_vec(&owner.stale(output)).unwrap(),
        serde_json::to_vec(&member.stale(output)).unwrap()
    );
    let mut without_private = snapshot.clone();
    without_private
        .events
        .retain(|record| record.header.stream_id != private);
    assert_eq!(
        member.stale(output),
        AiImpact::evaluate(f.member, &without_private, &view).stale(output)
    );
    let outsider = AiImpact::evaluate(Uuid::from_u128(999), &snapshot, &view);
    assert!(outsider.stale(output).is_empty());
    assert!(outsider
        .impacted_derivatives(&ChangeTarget::Claim { id: claim })
        .is_empty());

    let original_event = snapshot.events.iter().find_map(|record| {
        matches!(&record.event, DomainEvent::ClaimRecorded(created) if created.claim_id == claim)
            .then_some(record.header.event_id)
    }).unwrap();
    for invalid_source in 0..8 {
        let mut invalid = snapshot.clone();
        for record in &mut invalid.events {
            if record.header.event_id == review_event {
                match invalid_source {
                    0 => record.header.event_id = f.ids.next_event_id(),
                    1 => record.header.stream_id = public,
                    2 => {
                        if let DomainEvent::ClaimReviewed(review) = &mut record.event {
                            review.claim_id = public;
                        }
                    }
                    3 => {
                        if let DomainEvent::ClaimReviewed(review) = &mut record.event {
                            review.topic_id = public;
                        }
                    }
                    _ => {}
                }
            }
            if let DomainEvent::TopicContextAdvanced(event) = &mut record.event {
                if let Some(cause) = event.cause.as_mut() {
                    match invalid_source {
                        4 => cause.target = ChangeTarget::Material { id: claim },
                        5 => cause.kind = ChangeCauseKind::MaterialRevised,
                        6 => event.topic_id = public,
                        7 => cause.event_id = original_event,
                        _ => {}
                    }
                }
            }
        }
        assert!(
            !AiImpact::evaluate(f.member, &invalid, &view).is_stale(output),
            "invalid source {invalid_source}"
        );
    }
    let mut other_topic = snapshot.clone();
    other_topic.access.facts.topic_id = Uuid::from_u128(999);
    assert!(!AiImpact::evaluate(f.member, &other_topic, &view).is_stale(output));

    // Ordinary later reviews are not corrections, and a later used claim event
    // is not made stale by an older correction absent from that output's lineage.
    f.execute(WorkbenchActionWire::ReviewClaim {
        claim_id: claim,
        version: 2,
        state: "Uncertainty".into(),
        evidence: vec![cite(public)],
        condition: None,
        result: "Later ordinary review".into(),
    })
    .await;
    let later = f.snapshot().await;
    let latest = later
        .events
        .iter()
        .rev()
        .find_map(|record| {
            matches!(&record.event,
        DomainEvent::ClaimReviewed(review) if review.claim_id == claim)
            .then_some(record.header.event_id)
        })
        .unwrap();
    let mut regenerated = view.clone();
    regenerated.turns[0]
        .provenance
        .as_mut()
        .unwrap()
        .used_event_ids = vec![latest];
    assert!(!AiImpact::evaluate(f.member, &later, &regenerated).is_stale(output));
    let mut no_correction = later.clone();
    no_correction.events.retain(|record| {
        !matches!(
            &record.event,
            DomainEvent::TopicContextAdvanced(_) | DomainEvent::AlignmentInvalidated(_)
        )
    });
    assert!(!AiImpact::evaluate(f.member, &no_correction, &view).is_stale(output));
}

#[tokio::test]
async fn correction_causes_mark_understanding_and_agreement_without_material_details() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let question = f
        .understanding(
            f.owner,
            UnderstandingActionWire::PoseKeyQuestion {
                question: "What does this judgment mean?".into(),
            },
        )
        .await
        .target_id;
    let topic_version = f.snapshot().await.access.facts.version;
    for member in [f.owner, f.member] {
        f.understanding(
            member,
            UnderstandingActionWire::RecordAlignment {
                topic_version,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: question,
                    answer: "I understand the reviewed judgment".into(),
                    meaning_unclear: false,
                }],
                reason: "I understand this version".into(),
            },
        )
        .await;
    }
    f.agreement(
        f.owner,
        AgreementActionWire::ProposeDecision {
            topic_version,
            wording: "Proceed on the reviewed claim".into(),
            conditions: String::new(),
            uncertainty: String::new(),
        },
    )
    .await;
    for member in [f.owner, f.member] {
        f.agreement(
            member,
            AgreementActionWire::RecordDecisionStatement {
                topic_version,
                wording_version: 1,
                position: "Agree".into(),
                reason: "This version is acceptable".into(),
                audience: "RelatedMembers".into(),
            },
        )
        .await;
    }
    let understanding = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        Arc::new(FakeClock::new(1)),
    );
    let agreement = TopicAgreementService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        Arc::new(FakeClock::new(1)),
    );
    assert!(
        !understanding
            .read(f.owner, f.topic)
            .await
            .unwrap()
            .my_checks[0]
            .context_changed
    );
    assert_eq!(
        agreement
            .read(f.owner, f.topic)
            .await
            .unwrap()
            .consensus
            .outcome,
        "Consensus"
    );
    let session = f.session().await;
    f.ask(&Model::default(), session, "Used before correction")
        .await;
    let view = f.view(session).await;
    let output = view.turns[0].answer_ref.content_id;
    f.correct(claim, 1, material).await;
    for member in [f.owner, f.member] {
        let understanding = understanding.read(member, f.topic).await.unwrap();
        assert!(understanding.my_checks[0].context_changed);
        assert!(
            understanding.my_checks[0].invalidation.is_none(),
            "a claim cause has no material details"
        );
        let agreement = agreement.read(member, f.topic).await.unwrap();
        assert_eq!(agreement.consensus.outcome, "NotConsensus");
        let context = agreement.context_change.unwrap();
        assert_eq!(context.since_topic_version, topic_version);
        assert!(context.other_topic_changes);
        assert!(
            context.changes.is_empty(),
            "claim corrections must not invent a material cause"
        );
    }
    let snapshot = f.snapshot().await;
    // Either owner module's valid cause can establish the same source correction.
    for keep_topic in [true, false] {
        let mut one_cause = snapshot.clone();
        one_cause.events.retain(|record| {
            if keep_topic {
                !matches!(&record.event, DomainEvent::AlignmentInvalidated(_))
            } else {
                !matches!(&record.event, DomainEvent::TopicContextAdvanced(_))
            }
        });
        assert_eq!(
            AiImpact::evaluate(f.owner, &one_cause, &view).stale(output),
            vec![AiStaleReasonWire::ClaimCorrected]
        );
    }
}

// Story 3.12 exercises the private question command with real persisted
// objection facts, not a model that merely returns a fixed wiring marker.
impl Fixture {
    async fn ask_objection(
        &self,
        model: &dyn ModelPort,
        session: Uuid,
        command: Uuid,
        objection: Option<Uuid>,
        budget: u32,
    ) -> Result<AiSessionResult, AiSessionCommandError> {
        ask_question(
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            model,
            &self.ids,
            &self.clock,
            &principal(self.owner),
            session,
            command,
            "What should we examine next?".into(),
            objection,
            "gpt-6-luna",
            Some(budget),
        )
        .await
    }
}

#[tokio::test]
async fn selected_objection_records_neutral_facts_and_exact_lineage_for_each_status() {
    for status in ["Reviewing", "Unresolved", "Rejected", "Accepted"] {
        let f = Fixture::new().await;
        let material = f.material("Topic members").await;
        let claim = f.claim(material).await;
        let objection = f.raise(claim, 1).await;
        f.execute(WorkbenchActionWire::MaintainObjection {
            objection_id: objection,
            version: 1,
            known_reason: None,
        })
        .await;
        if status != "Reviewing" {
            f.execute(WorkbenchActionWire::ResolveObjection {
                objection_id: objection,
                version: 2,
                claim_version: 1,
                status: status.into(),
                known_reason: Some("RECORDED_RESOLUTION_REASON".into()),
                state: "Verified fact".into(),
                evidence: vec![cite(material)],
                condition: None,
                result: "RECORDED_REVIEW_RESULT".into(),
            })
            .await;
        }
        let session = f.session().await;
        let model = Model::default();
        let command = f.ids.next_uuid();
        let first = f
            .ask_objection(&model, session, command, Some(objection), 12000)
            .await
            .unwrap();
        assert_eq!(first.remaining, 9);
        let prompt = model.0.lock()[0].prompt.clone();
        for fact in [
            "[Objection]",
            &format!("Status: {status}"),
            "The person who raised the objection",
            "The judgment needs correction",
            "explicitly maintained their position",
            "No reason recorded",
            "An uncertain judgment",
        ] {
            assert!(prompt.contains(fact), "{status}: missing {fact}");
        }
        assert!(!prompt.contains("owner"));
        if status != "Reviewing" {
            assert!(prompt.contains("RECORDED_RESOLUTION_REASON"));
        }
        if status == "Accepted" {
            assert!(prompt.contains("Recorded correction: Uncertainty → Verified fact"));
            assert!(prompt.contains("RECORDED_REVIEW_RESULT"));
        } else {
            assert!(!prompt.contains("Recorded correction:"));
        }
        let view = f.view(session).await;
        let provenance = view.turns[0].provenance.as_ref().unwrap();
        let snapshot = f.snapshot().await;
        for record in &snapshot.events {
            match &record.event {
                DomainEvent::ObjectionRaised(event) if event.objection_id == objection => {
                    assert!(provenance.used_content.contains(&event.reason));
                    assert!(provenance.used_event_ids.contains(&record.header.event_id));
                }
                DomainEvent::ObjectionPositionMaintained(event)
                    if event.objection_id == objection =>
                {
                    assert!(provenance.used_event_ids.contains(&record.header.event_id));
                }
                DomainEvent::ObjectionResolved(event) if event.objection_id == objection => {
                    assert!(provenance.used_event_ids.contains(&record.header.event_id));
                    assert!(provenance
                        .used_content
                        .contains(event.known_reason.as_ref().unwrap()));
                    if let Some(id) = event.review_event_id {
                        assert!(provenance.used_event_ids.contains(&id));
                    }
                }
                _ => {}
            }
        }
        let count = f.store.event_count();
        let replay = f
            .ask_objection(&model, session, command, Some(objection), 12000)
            .await
            .unwrap();
        assert_eq!(first, replay);
        assert_eq!(model.0.lock().len(), 1);
        assert_eq!(f.store.event_count(), count);
        assert_eq!(
            f.ask_objection(&model, session, command, None, 12000).await,
            Err(AiSessionCommandError::Conflict)
        );
        assert_eq!(model.0.lock().len(), 1);
    }
}

#[tokio::test]
async fn selected_objection_is_prioritized_and_omission_does_not_claim_its_lineage() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let objection = f.raise(claim, 1).await;
    let session = f.session().await;
    let model = Model::default();
    f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 1)
        .await
        .unwrap();
    let view = f.view(session).await;
    let provenance = view.turns[0].provenance.as_ref().unwrap();
    let answer: ModelAnswer = serde_json::from_str(&view.turns[0].answer).unwrap();
    assert!(answer
        .partial_perspective
        .missing
        .contains(&MissingPerspective {
            kind: PerspectiveKind::Objection,
            target: PerspectiveTarget::Objection { id: objection },
        }));
    assert!(!model.0.lock()[0].prompt.contains("[Objection]"));
    let snapshot = f.snapshot().await;
    let raised = snapshot.events.iter().find(|record| matches!(&record.event, DomainEvent::ObjectionRaised(event) if event.objection_id == objection)).unwrap();
    let DomainEvent::ObjectionRaised(raised_event) = &raised.event else {
        unreachable!()
    };
    assert!(!provenance.used_content.contains(&raised_event.reason));
    assert!(!provenance.used_event_ids.contains(&raised.header.event_id));

    // Selected record fits exactly, leaving no room for the ordinary claim
    // perspective. This fails if creation order puts the claim first.
    f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 12000)
        .await
        .unwrap();
    let prompt = model.0.lock()[1].prompt.clone();
    let block = prompt
        .split_once("[Objection]")
        .unwrap()
        .1
        .split_once("[End objection]\n")
        .unwrap()
        .0;
    let cost = ("[Objection]".chars().count()
        + block.chars().count()
        + "[End objection]\n".chars().count()) as u32;
    f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), cost)
        .await
        .unwrap();
    let view = f.view(session).await;
    let answer: ModelAnswer = serde_json::from_str(&view.turns[2].answer).unwrap();
    assert!(!answer
        .partial_perspective
        .missing
        .iter()
        .any(|missing| matches!(missing.target, PerspectiveTarget::Objection { .. })));
    assert!(answer
        .partial_perspective
        .missing
        .iter()
        .any(|missing| missing.target == PerspectiveTarget::Claim { id: claim }));
    assert!(view.turns[2]
        .provenance
        .as_ref()
        .unwrap()
        .used_content
        .contains(&raised_event.reason));
}

#[tokio::test]
async fn hidden_citation_keeps_objection_reason_without_material_identity_or_source_lineage() {
    let f = Fixture::new().await;
    let material = f.material("Only me").await;
    let claim = f.claim(material).await;
    let objection = f
        .execute(WorkbenchActionWire::RaiseObjection {
            claim_id: claim,
            version: 1,
            cited_evidence: Some(cite(material)),
            reason: "TOPIC_VISIBLE_OBJECTION_REASON".into(),
        })
        .await
        .target_id;
    f.session().await;
    let session = open_ai_session(
        f.store.as_ref(),
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(f.member),
        f.topic,
        Some(10),
    )
    .await
    .unwrap()
    .session_id;
    let model = Model::default();
    let run = async {
        ask_question(
            f.store.as_ref(),
            f.store.as_ref(),
            f.store.as_ref(),
            f.store.as_ref(),
            &model,
            &f.ids,
            &f.clock,
            &principal(f.member),
            session,
            f.ids.next_uuid(),
            "Examine this objection".into(),
            Some(objection),
            "gpt-6-luna",
            Some(12000),
        )
        .await
        .unwrap()
    };
    let answer = run.await.answer.unwrap();
    assert_eq!(answer.inaccessible_evidence_count, 1);
    assert!(f.store.events().iter().any(|record| matches!(
        &record.event,
        DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
            excluded_count: 1, excluded_reason, ..
        }) if record.header.stream_id == session && excluded_reason == "private_owner"
    )));
    let prompt = model.0.lock()[0].prompt.clone();
    assert!(prompt.contains("TOPIC_VISIBLE_OBJECTION_REASON"));
    assert!(prompt.contains("1 cited evidence item(s) you cannot access"));
    for hidden in [
        material.to_string(),
        "Only me evidence".into(),
        "Confirmed evidence content".into(),
    ] {
        assert!(!prompt.contains(&hidden));
    }
    let view = f.view(session).await;
    let events = &view.turns[0].provenance.as_ref().unwrap().used_event_ids;
    for record in f.snapshot().await.events {
        if record.header.stream_id == material {
            assert!(!events.contains(&record.header.event_id));
        }
    }
}

struct FollowUpOnlyModel(Mutex<Vec<ModelRequest>>);
#[async_trait]
impl ModelPort for FollowUpOnlyModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.0.lock().push(request);
        Ok(ModelAnswer {
            evidence: Vec::new(),
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            stale: Vec::new(),
            follow_up: Some(FollowUpQuestion {
                question: "Which recorded evidence would clarify this objection?".into(),
                reason: "The recorded reasons do not settle the uncertainty.".into(),
            }),
        })
    }
}

#[tokio::test]
async fn follow_up_only_is_valid_for_objection_and_replays_without_another_debit() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let objection = f.raise(claim, 1).await;
    let session = f.session().await;
    let model = FollowUpOnlyModel(Mutex::new(Vec::new()));
    let command = f.ids.next_uuid();
    let answer = f
        .ask_objection(&model, session, command, Some(objection), 12000)
        .await
        .unwrap();
    assert!(answer.answer.as_ref().unwrap().evidence.is_empty());
    assert!(answer.answer.as_ref().unwrap().follow_up.is_some());
    assert_eq!(answer.remaining, 9);
    assert_eq!(
        f.ask_objection(&model, session, command, Some(objection), 12000)
            .await
            .unwrap(),
        answer
    );
    assert_eq!(model.0.lock().len(), 1);
    assert_eq!(f.view(session).await.state.questions_used, 1);
    assert_eq!(
        f.ask_objection(&model, session, f.ids.next_uuid(), None, 12000)
            .await,
        Err(AiSessionCommandError::InvalidModelResponse)
    );
    assert_eq!(f.view(session).await.state.questions_used, 1);
}

#[tokio::test]
async fn selected_objection_denial_and_limit_never_call_model_or_commit_output() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let objection = f.raise(claim, 1).await;
    let session = open_ai_session(
        f.store.as_ref(),
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(f.owner),
        f.topic,
        Some(1),
    )
    .await
    .unwrap()
    .session_id;
    let model = Model::default();
    let before = f.store.event_count();
    assert_eq!(
        f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 12000)
            .await,
        Err(AiSessionCommandError::Denied)
    );
    assert!(model.0.lock().is_empty());
    assert_eq!(f.store.event_count(), before);
    f.session().await; // Existing session keeps its creation limit of one.
    f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 12000)
        .await
        .unwrap();
    let before = f.store.event_count();
    assert_eq!(
        f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 12000)
            .await,
        Err(AiSessionCommandError::BudgetExhausted)
    );
    assert_eq!(model.0.lock().len(), 1);
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn foreign_objection_is_not_found_before_inference_and_ordinary_question_is_unchanged() {
    let f = Fixture::new().await;
    let session = f.session().await;
    let other = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Other".into(),
            purpose: "Isolated".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let claim = f
        .execute_at(
            other,
            WorkbenchActionWire::RecordClaim {
                body: "Foreign claim".into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence: vec![],
                condition: None,
                scope: None,
                review_result: None,
            },
        )
        .await
        .target_id;
    let foreign = f
        .execute_at(
            other,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 1,
                cited_evidence: None,
                reason: "Foreign reason".into(),
            },
        )
        .await
        .target_id;
    let before = f.store.workbench_snapshot(other).await.unwrap().unwrap();
    let model = Model::default();
    let event_count = f.store.event_count();
    for id in [foreign, Uuid::from_u128(99999)] {
        assert_eq!(
            f.ask_objection(&model, session, f.ids.next_uuid(), Some(id), 12000)
                .await,
            Err(AiSessionCommandError::NotFound)
        );
    }
    assert!(model.0.lock().is_empty());
    assert_eq!(f.store.event_count(), event_count);
    f.ask_objection(&model, session, f.ids.next_uuid(), None, 12000)
        .await
        .unwrap();
    assert!(!model.0.lock()[0].prompt.contains("[Objection]"));
    assert_eq!(
        f.store
            .workbench_snapshot(other)
            .await
            .unwrap()
            .unwrap()
            .events,
        before.events
    );
}

struct ObjectionChangingModel<'a> {
    fixture: &'a Fixture,
    objection: Uuid,
}
#[async_trait]
impl ModelPort for ObjectionChangingModel<'_> {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.fixture
            .execute(WorkbenchActionWire::MaintainObjection {
                objection_id: self.objection,
                version: 1,
                known_reason: Some("Changed during inference".into()),
            })
            .await;
        Model::default().answer(request).await
    }
}

#[tokio::test]
async fn objection_change_during_inference_conflicts_without_answer_or_debit() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let objection = f.raise(claim, 1).await;
    let session = f.session().await;
    let model = ObjectionChangingModel {
        fixture: &f,
        objection,
    };
    assert_eq!(
        f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 12000)
            .await,
        Err(AiSessionCommandError::Conflict)
    );
    let view = f.view(session).await;
    assert!(view.turns.is_empty());
    assert_eq!(view.state.questions_used, 0);
}

#[tokio::test]
async fn objection_non_acceptance_activity_is_audit_lineage_not_a_stale_trigger() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let objection = f.raise(claim, 1).await;
    let session = f.session().await;
    f.ask_objection(
        &Model::default(),
        session,
        f.ids.next_uuid(),
        Some(objection),
        12000,
    )
    .await
    .unwrap();
    f.execute(WorkbenchActionWire::MaintainObjection {
        objection_id: objection,
        version: 1,
        known_reason: None,
    })
    .await;
    for (version, status) in [(2, "Unresolved"), (3, "Rejected")] {
        f.execute(WorkbenchActionWire::ResolveObjection {
            objection_id: objection,
            version,
            claim_version: 1,
            status: status.into(),
            known_reason: None,
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            result: String::new(),
        })
        .await;
        let view = f.view(session).await;
        assert!(!AiImpact::evaluate(f.owner, &f.snapshot().await, &view)
            .is_stale(view.turns[0].answer_ref.content_id));
    }
}

#[tokio::test]
async fn old_receipt_without_follow_up_replays_without_model_or_new_output() {
    use ideapot_kernel::sha2::{Digest, Sha256};
    let f = Fixture::new().await;
    let session = f.session().await;
    let command = f.ids.next_uuid();
    let old = format!(
        r#"{{"session_id":"{session}","topic_id":"{}","remaining":10,"answer":{{"evidence":["Legacy evidence"],"hypotheses":[],"unknowns":[]}},"cursor":""}}"#,
        f.topic,
    );
    let decoded: AiSessionResult = serde_json::from_str(&old).unwrap();
    assert!(decoded.answer.as_ref().unwrap().follow_up.is_none());
    let mut digest = Sha256::new();
    digest.update(session.as_bytes());
    digest.update(b"What should we examine next?");
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: Vec::new(),
            events: Vec::new(),
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: f.owner,
                    command_type: "AskQuestion".into(),
                    scope_marker: session.to_string(),
                    key: command,
                },
                request_digest: digest.finalize().into(),
                result_bytes: old.into_bytes(),
            },
        })
        .await
        .unwrap();
    let before = f.store.event_count();
    let model = Model::default();
    let replay = f
        .ask_objection(&model, session, command, None, 12000)
        .await
        .unwrap();
    assert_eq!(replay.answer, decoded.answer);
    assert!(model.0.lock().is_empty());
    assert_eq!(f.store.event_count(), before);
    assert_eq!(f.view(session).await.state.questions_used, 0);
}

#[tokio::test]
async fn objection_change_at_atomic_commit_conflicts_without_question_debit() {
    use ideapot_application::testkit::conformance::persistence::CommitStage;
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let objection = f.raise(claim, 1).await;
    let session = f.session().await;
    let model = Model::default();
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let ask = f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 12000);
    let change = async {
        hold.wait_held().await;
        f.execute(WorkbenchActionWire::MaintainObjection {
            objection_id: objection,
            version: 1,
            known_reason: Some("COMMIT_RACE_REASON".into()),
        })
        .await;
        hold.release();
    };
    let (result, ()) = tokio::join!(ask, change);
    assert_eq!(result, Err(AiSessionCommandError::Conflict));
    assert_eq!(model.0.lock().len(), 1);
    assert_eq!(f.view(session).await.state.questions_used, 0);
    assert!(f.view(session).await.turns.is_empty());
}

struct HiddenSourceChangingModel<'a> {
    fixture: &'a Fixture,
    material: Uuid,
}
#[async_trait]
impl ModelPort for HiddenSourceChangingModel<'_> {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.fixture
            .execute(WorkbenchActionWire::ReviseMaterial {
                material_id: self.material,
                version: 1,
                filename: "evidence.md".into(),
                body: "HIDDEN_REVISION_BODY".into(),
                reason: "HIDDEN_REVISION_REASON".into(),
                attachment: None,
                interpretation: None,
                position: None,
            })
            .await;
        Model::default().answer(request).await
    }
}

#[tokio::test]
async fn hidden_citation_revision_during_objection_inference_does_not_cause_conflict_or_stale() {
    let f = Fixture::new().await;
    let material = f.material("Only me").await;
    let claim = f.claim(material).await;
    let objection = f
        .execute(WorkbenchActionWire::RaiseObjection {
            claim_id: claim,
            version: 1,
            cited_evidence: Some(cite(material)),
            reason: "Visible concern".into(),
        })
        .await
        .target_id;
    f.session().await;
    let session = open_ai_session(
        f.store.as_ref(),
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(f.member),
        f.topic,
        Some(10),
    )
    .await
    .unwrap()
    .session_id;
    let model = HiddenSourceChangingModel {
        fixture: &f,
        material,
    };
    let result = ask_question(
        f.store.as_ref(),
        f.store.as_ref(),
        f.store.as_ref(),
        f.store.as_ref(),
        &model,
        &f.ids,
        &f.clock,
        &principal(f.member),
        session,
        f.ids.next_uuid(),
        "Investigate the concern".into(),
        Some(objection),
        "gpt-6-luna",
        Some(12000),
    )
    .await
    .unwrap();
    assert_eq!(result.remaining, 9);
    assert!(result.answer.unwrap().stale.is_empty());
    let view = f.view(session).await;
    let snapshot = f.snapshot().await;
    let lineage = &view.turns[0].provenance.as_ref().unwrap().used_event_ids;
    for record in &snapshot.events {
        if record.header.stream_id == material {
            assert!(!lineage.contains(&record.header.event_id));
        }
    }
    assert!(!AiImpact::evaluate(f.member, &snapshot, &view)
        .is_stale(view.turns[0].answer_ref.content_id));
}

#[tokio::test]
async fn late_grants_to_objection_or_claim_evidence_conflict_but_hidden_activity_does_not() {
    use ideapot_application::testkit::conformance::persistence::CommitStage;
    use ideapot_wire::sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire};
    for change in [
        "grant_objection",
        "grant_claim",
        "grant_unrelated",
        "hidden_revision",
    ] {
        let f = Fixture::new().await;
        let target = f.material("Only me").await;
        let claim_source = f.material("Only me").await;
        let unrelated = f.material("Only me").await;
        let claim = f.claim(target).await;
        let objection = f
            .execute(WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 1,
                cited_evidence: Some(cite(target)),
                reason: "Visible concern about a previous citation".into(),
            })
            .await
            .target_id;
        f.execute(WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: 1,
            state: "Verified fact".into(),
            evidence: vec![cite(claim_source)],
            condition: None,
            result: "Recorded private review".into(),
        })
        .await;
        for material in [target, claim_source] {
            f.execute(WorkbenchActionWire::ReviseMaterial {
                material_id: material,
                version: 1,
                filename: "evidence.md".into(),
                body: "Hidden evidence v2".into(),
                reason: "Hidden revision".into(),
                attachment: None,
                interpretation: None,
                position: None,
            })
            .await;
        }
        f.session().await;
        let session = open_ai_session(
            f.store.as_ref(),
            f.store.as_ref(),
            &f.ids,
            &f.clock,
            &principal(f.member),
            f.topic,
            Some(10),
        )
        .await
        .unwrap()
        .session_id;
        let model = Model::default();
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let member = principal(f.member);
        let ask = ask_question(
            f.store.as_ref(),
            f.store.as_ref(),
            f.store.as_ref(),
            f.store.as_ref(),
            &model,
            &f.ids,
            &f.clock,
            &member,
            session,
            f.ids.next_uuid(),
            "Examine the recorded objection".into(),
            Some(objection),
            "gpt-6-luna",
            Some(12000),
        );
        let mutate = async {
            // The memory hook is after the final workbench snapshot and before
            // atomic expected-version/topic-grant checks, not during inference.
            hold.wait_held().await;
            assert!(!model.0.lock()[0]
                .prompt
                .contains("cited evidence revised; review needed"));
            if change == "hidden_revision" {
                f.execute(WorkbenchActionWire::ReviseMaterial {
                    material_id: target,
                    version: 2,
                    filename: "evidence.md".into(),
                    body: "Still hidden v3".into(),
                    reason: "Still private".into(),
                    attachment: None,
                    interpretation: None,
                    position: None,
                })
                .await;
            } else {
                let material_id = match change {
                    "grant_objection" => target,
                    "grant_claim" => claim_source,
                    _ => unrelated,
                };
                let items = vec![ShareSelectionWire::Material { material_id }];
                let preview = ideapot_application::SharingService::new(
                    f.store.clone(),
                    f.store.clone(),
                    f.store.clone(),
                )
                .preview(
                    f.owner,
                    SharingPreviewRequestWire {
                        topic_id: f.topic,
                        items: items.clone(),
                        recipients: vec![f.member],
                    },
                )
                .await
                .unwrap();
                handle_share_items(
                    f.store.as_ref(),
                    f.store.clone(),
                    f.store.clone(),
                    f.store.clone(),
                    &f.ids,
                    &f.clock,
                    &principal(f.owner),
                    ShareItemsWire {
                        command_id: f.ids.next_uuid(),
                        topic_id: f.topic,
                        items,
                        recipients: vec![f.member],
                        expected_versions: preview.expected_versions,
                    },
                )
                .await
                .unwrap();
            }
            let count = f.store.event_count();
            hold.release();
            count
        };
        let (result, before_commit) = tokio::join!(ask, mutate);
        let view = f.view(session).await;
        if matches!(change, "grant_objection" | "grant_claim") {
            assert_eq!(result, Err(AiSessionCommandError::Conflict), "{change}");
            assert_eq!(f.store.event_count(), before_commit);
            assert_eq!(view.state.questions_used, 0);
            assert!(view.turns.is_empty());
        } else {
            assert!(result.unwrap().answer.unwrap().stale.is_empty(), "{change}");
            assert_eq!(view.state.questions_used, 1);
            assert_eq!(view.turns.len(), 1);
        }
    }
}
