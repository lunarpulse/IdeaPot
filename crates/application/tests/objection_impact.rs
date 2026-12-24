// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Claim/invariant lineage, authorized impact, and safe context-change markers.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use ideapot_application::{
    services::{
        agreement::{handle_agreement, TopicAgreementService},
        ai_impact::AiImpact,
        understanding::{handle_understanding, TopicUnderstandingService, UnderstandingReads},
    },
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    *,
};
use ideapot_wire::MessageCodeWire;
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
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: Vec::new(),
            hypotheses: vec!["Recorded hypothesis".into()],
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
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
        self.membership_at(self.topic, member_id, action).await;
    }
    async fn membership_at(&self, topic_id: Uuid, member_id: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &principal(self.owner),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id,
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
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: &self.clock,
            },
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
            interprets: Vec::new(),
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
                criteria: Default::default(),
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
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model,
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: self.ids.next_uuid(),
                question: question.into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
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
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model,
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: self.ids.next_uuid(),
                turn_ids: vec![turn],
                material_ids: Vec::new(),
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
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
        self.understanding_at(self.topic, who, action).await
    }
    async fn understanding_at(
        &self,
        topic_id: Uuid,
        who: Uuid,
        action: UnderstandingActionWire,
    ) -> WorkbenchResultWire {
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            &self.clock,
            &principal(who),
            UnderstandingCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id,
                action,
            },
        )
        .await
        .unwrap()
    }
    async fn agreement(&self, who: Uuid, action: AgreementActionWire) {
        self.agreement_at(self.topic, who, action).await;
    }
    async fn agreement_at(&self, topic_id: Uuid, who: Uuid, action: AgreementActionWire) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &principal(who),
            AgreementCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id,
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
    assert!(matches!(
        f.summary(&model, session, first).await,
        Err(AiSessionCommandError::Invalid(
            MessageCodeWire::EvidenceChanged
        ))
    ));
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
        .data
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
        facilitation_mode: None,
        purpose: "private-question".into(),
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
            facilitation_mode: None,
            purpose: "share-summary".into(),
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
        interprets: None,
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
                personal: None,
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
            premises: Vec::new(),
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
        None,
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
        assert_eq!(understanding.my_checks[0].invalidation_reasons, vec![
            "A claim was corrected after an objection: “An uncertain judgment” Uncertainty → Uncertainty"
        ]);
        assert!(
            understanding.my_checks[0].invalidation.is_none(),
            "a claim cause has no material details"
        );
        let agreement = agreement.read(member, f.topic).await.unwrap();
        assert_eq!(agreement.consensus.outcome, "NotConsensus");
        let context = agreement.context_change.unwrap();
        assert_eq!(context.since_topic_version, topic_version);
        assert!(context.other_topic_changes);
        assert_eq!(
            context.reasons,
            understanding.my_checks[0].invalidation_reasons
        );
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
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model,
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: command,
                question: "What should we examine next?".into(),
                objection_id: objection,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(budget),
            },
        )
        .await
    }

    async fn ask_mode(
        &self,
        model: &dyn ModelPort,
        session: Uuid,
        command: Uuid,
        objection: Option<Uuid>,
        mode: Option<&str>,
    ) -> Result<AiSessionResult, AiSessionCommandError> {
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model,
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: command,
                question: "What should we examine next?".into(),
                objection_id: objection,
                facilitation_mode: mode.map(str::to_owned),
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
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
        let prompt = model.0.lock()[0].data.clone();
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
    assert!(!model.0.lock()[0].data.contains("[Objection]"));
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
    let prompt = model.0.lock()[1].data.clone();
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
            &ideapot_application::AiSessionModelPorts {
                commit: f.store.as_ref(),
                reader: f.store.as_ref(),
                workbench: f.store.as_ref(),
                content: f.store.as_ref(),
                model: &model,
                ids: &f.ids,
                clock: &f.clock,
            },
            &principal(f.member),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: f.ids.next_uuid(),
                question: "Examine this objection".into(),
                objection_id: Some(objection),
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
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
    let prompt = model.0.lock()[0].data.clone();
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
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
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
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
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
        Err(AiSessionCommandError::CallUnavailable)
    );
    // The plain question was admitted before the provider output proved
    // invalid, so its debit stays while nothing is answered or replayed.
    assert_eq!(model.0.lock().len(), 2);
    assert_eq!(f.view(session).await.state.questions_used, 2);
    assert_eq!(f.view(session).await.turns.len(), 1);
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
                interprets: Vec::new(),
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
    assert!(!model.0.lock()[0].data.contains("[Objection]"));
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
async fn objection_change_during_inference_keeps_the_debit_without_an_answer() {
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
        Err(AiSessionCommandError::CallConflict)
    );
    // Admission had already been debited; the changed source only blocks the answer.
    let view = f.view(session).await;
    assert!(view.turns.is_empty());
    assert_eq!(view.state.questions_used, 1);
}

struct PostOutputHoldModel<'a> {
    fixture: &'a Fixture,
    slot: &'a Mutex<
        Option<Box<dyn ideapot_application::testkit::conformance::persistence::CommitHold>>,
    >,
}
#[async_trait]
impl ModelPort for PostOutputHoldModel<'_> {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        use ideapot_application::testkit::conformance::persistence::CommitStage;
        // Admission already committed; hold the next (output) commit.
        let hold = self
            .fixture
            .store
            .hold_next_commit_at(CommitStage::TransactionCommit);
        *self.slot.lock() = Some(hold);
        Model::default().answer(request).await
    }
}

#[tokio::test]
async fn objection_change_at_output_commit_after_provider_is_charged_without_answer() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let objection = f.raise(claim, 1).await;
    let session = f.session().await;
    let slot = Mutex::new(None);
    let model = PostOutputHoldModel {
        fixture: &f,
        slot: &slot,
    };
    let ask = f.ask_objection(&model, session, f.ids.next_uuid(), Some(objection), 12000);
    let change = async {
        let hold = loop {
            let taken = slot.lock().take();
            if let Some(hold) = taken {
                break hold;
            }
            tokio::task::yield_now().await;
        };
        hold.wait_held().await;
        f.execute(WorkbenchActionWire::MaintainObjection {
            objection_id: objection,
            version: 1,
            known_reason: Some("OUTPUT_COMMIT_RACE_REASON".into()),
        })
        .await;
        hold.release();
    };
    let (result, ()) = tokio::join!(ask, change);
    assert_eq!(result, Err(AiSessionCommandError::CallConflict));
    let view = f.view(session).await;
    assert!(view.turns.is_empty());
    assert_eq!(view.state.questions_used, 1);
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
    assert_eq!(decoded.facilitation_mode, None);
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
    assert_eq!(replay.facilitation_mode, None);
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
        // The first commit is admission: no provider call and no debit yet.
        hold.wait_held().await;
        assert!(model.0.lock().is_empty());
        f.execute(WorkbenchActionWire::MaintainObjection {
            objection_id: objection,
            version: 1,
            known_reason: Some("COMMIT_RACE_REASON".into()),
        })
        .await;
        let count = f.store.event_count();
        hold.release();
        count
    };
    let (result, before_release) = tokio::join!(ask, change);
    assert_eq!(result, Err(AiSessionCommandError::Conflict));
    assert!(model.0.lock().is_empty());
    assert_eq!(f.store.event_count(), before_release);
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
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: f.store.as_ref(),
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: &f.ids,
            clock: &f.clock,
        },
        &principal(f.member),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.ids.next_uuid(),
            question: "Investigate the concern".into(),
            objection_id: Some(objection),
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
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
            interprets: None,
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
        let ports = ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: f.store.as_ref(),
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: &f.ids,
            clock: &f.clock,
        };
        let ask = ask_question(
            &ports,
            &member,
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: f.ids.next_uuid(),
                question: "Examine the recorded objection".into(),
                objection_id: Some(objection),
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        );
        let mutate = async {
            // The hook holds model admission: no provider call or debit yet.
            hold.wait_held().await;
            assert!(model.0.lock().is_empty());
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
                    ideapot_application::ShareItemsPorts {
                        commit: f.store.as_ref(),
                        reads: f.store.clone(),
                        sessions: f.store.clone(),
                        content: f.store.clone(),
                        ids: &f.ids,
                        clock: &f.clock,
                    },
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
            assert!(model.0.lock().is_empty(), "{change}");
            assert_eq!(f.store.event_count(), before_commit);
            assert_eq!(view.state.questions_used, 0);
            assert!(view.turns.is_empty());
        } else {
            assert!(result.unwrap().answer.unwrap().stale.is_empty(), "{change}");
            let prompt = model.0.lock()[0].data.clone();
            for hidden in [
                "cited evidence revised; review needed",
                "Hidden evidence v2",
                "Still hidden v3",
            ] {
                assert!(!prompt.contains(hidden), "{change}: {hidden}");
            }
            assert_eq!(view.state.questions_used, 1);
            assert_eq!(view.turns.len(), 1);
        }
    }
}

impl Fixture {
    async fn invariant(&self) -> Uuid {
        self.execute(WorkbenchActionWire::ProposeInvariant {
            statement: "Keep a human review".into(),
            source: "Review policy".into(),
            applicability: "Every release".into(),
        })
        .await
        .target_id
    }

    async fn revise_invariant(&self, invariant_id: Uuid, version: u64) -> Uuid {
        self.execute(WorkbenchActionWire::ReviseInvariant {
            invariant_id,
            version,
            statement: format!("Keep a human review, revision {version}"),
            source: format!("Review policy {version}"),
            applicability: format!("Release scope {version}"),
            reason: format!("Clarify review {version}"),
        })
        .await;
        self.snapshot()
            .await
            .events
            .iter()
            .rev()
            .find_map(|record| {
                matches!(&record.event,
                    DomainEvent::TopicInvariantRevised(event)
                        if event.invariant_id == invariant_id)
                .then_some(record.header.event_id)
            })
            .unwrap()
    }
}

#[tokio::test]
async fn invariant_revision_stales_actual_lineage_and_regeneration_tracks_multiple_revisions() {
    let f = Fixture::new().await;
    let invariant = f.invariant().await;
    let session = f.session().await;
    let model = Model::default();
    f.ask(&model, session, "OLD_INVARIANT_QUESTION").await;
    let before = f.view(session).await;
    let first = before.turns[0].answer_ref.content_id;
    let proposal = f
        .snapshot()
        .await
        .events
        .iter()
        .find_map(|record| {
            matches!(&record.event,
                DomainEvent::TopicInvariantProposed(event) if event.invariant_id == invariant)
            .then_some(record.header.event_id)
        })
        .unwrap();
    assert!(before.turns[0]
        .provenance
        .as_ref()
        .unwrap()
        .used_event_ids
        .contains(&proposal));
    f.summary(&model, session, first).await.unwrap();
    let before = f.view(session).await;
    let summary = before.summaries[0].output.content_id;
    assert!(AiImpact::evaluate(f.owner, &f.snapshot().await, &before)
        .impacted_derivatives(&ChangeTarget::Invariant { id: invariant })
        .is_empty());

    let revision = f.revise_invariant(invariant, 1).await;
    let snapshot = f.snapshot().await;
    assert!(!snapshot
        .events
        .iter()
        .any(|record| { matches!(&record.event, DomainEvent::AlignmentInvalidated(_)) }));
    let impact = AiImpact::evaluate(f.owner, &snapshot, &before);
    assert_eq!(
        impact.stale(first),
        vec![AiStaleReasonWire::InvariantRevised]
    );
    assert!(impact
        .stale(summary)
        .contains(&AiStaleReasonWire::DependsOnStaleAnswer));
    assert_eq!(
        impact.impacted_derivatives(&ChangeTarget::Invariant { id: invariant }),
        [first, summary].into_iter().collect()
    );
    let calls = model.0.lock().len();
    assert!(matches!(
        f.summary(&model, session, first).await,
        Err(AiSessionCommandError::Invalid(
            MessageCodeWire::EvidenceChanged
        ))
    ));
    assert_eq!(model.0.lock().len(), calls);

    let regenerated = f
        .ask(&model, session, "Regenerate with revised invariant")
        .await;
    assert!(regenerated.answer.unwrap().stale.is_empty());
    assert!(!model
        .0
        .lock()
        .last()
        .unwrap()
        .data
        .contains("OLD_INVARIANT_QUESTION"));
    let current = f.view(session).await;
    let fresh = current.turns.last().unwrap();
    let fresh_id = fresh.answer_ref.content_id;
    let lineage = &fresh.provenance.as_ref().unwrap().used_event_ids;
    assert!(lineage.contains(&revision));
    assert!(!lineage.contains(&proposal));
    assert!(!AiImpact::evaluate(f.owner, &snapshot, &current).is_stale(fresh_id));

    let newest_revision = f.revise_invariant(invariant, 2).await;
    let snapshot = f.snapshot().await;
    assert_eq!(
        AiImpact::evaluate(f.owner, &snapshot, &current).stale(fresh_id),
        vec![AiStaleReasonWire::InvariantRevised]
    );
    f.ask(&model, session, "Regenerate after two revisions")
        .await;
    let newest = f.view(session).await;
    let fresh = newest.turns.last().unwrap();
    let lineage = &fresh.provenance.as_ref().unwrap().used_event_ids;
    assert!(lineage.contains(&newest_revision));
    assert!(!lineage.contains(&revision));
    assert!(!lineage.contains(&proposal));
    assert!(!AiImpact::evaluate(f.owner, &snapshot, &newest).is_stale(fresh.answer_ref.content_id));
    f.summary(&model, session, fresh.answer_ref.content_id)
        .await
        .unwrap();
}

#[tokio::test]
async fn invariant_impact_propagates_but_omitted_legacy_and_unrelated_lineage_stay_fresh() {
    let f = Fixture::new().await;
    let invariant = f.invariant().await;
    let session = f.session().await;
    let model = Model::default();
    f.ask(&model, session, "Initial invariant answer").await;
    f.ask_objection(&model, session, f.ids.next_uuid(), None, 1)
        .await
        .unwrap();
    let mut view = f.view(session).await;
    let omitted = view.turns[1].answer_ref.content_id;
    let answer: ModelAnswer = serde_json::from_str(&view.turns[1].answer).unwrap();
    assert!(answer
        .partial_perspective
        .missing
        .iter()
        .any(|missing| { missing.target == PerspectiveTarget::Invariant { id: invariant } }));
    let first = view.turns[0].answer_ref.clone();
    let mut dependent = view.turns[0].clone();
    dependent.answer_ref.content_id = f.ids.next_uuid();
    dependent.question_ref.content_id = f.ids.next_uuid();
    dependent.event_id = f.ids.next_event_id();
    dependent.provenance = Some(SessionProvenance {
        output_id: dependent.answer_ref.clone(),
        command_id: f.ids.next_uuid(),
        used_content: vec![first.clone()],
        used_event_ids: Vec::new(),
        facilitation_mode: None,
        purpose: "private-question".into(),
    });
    let dependent_ref = dependent.answer_ref.clone();
    view.turns.push(dependent);
    let summary_ref = ContentRef {
        content_id: f.ids.next_uuid(),
        version: 1,
    };
    view.summaries.push(SessionSummary {
        summary_id: f.ids.next_uuid(),
        turns: vec![dependent_ref.clone()],
        materials: Vec::new(),
        output: summary_ref.clone(),
        provenance: Some(SessionProvenance {
            output_id: summary_ref.clone(),
            command_id: f.ids.next_uuid(),
            used_content: vec![dependent_ref.clone()],
            used_event_ids: Vec::new(),
            facilitation_mode: None,
            purpose: "share-summary".into(),
        }),
    });

    // An invariant added after inference was never a dependency of this answer.
    let unrelated = f.invariant().await;
    f.revise_invariant(unrelated, 1).await;
    let impact = AiImpact::evaluate(f.owner, &f.snapshot().await, &view);
    assert!(!impact.is_stale(first.content_id));
    assert!(impact
        .impacted_derivatives(&ChangeTarget::Invariant { id: unrelated })
        .is_empty());

    f.revise_invariant(invariant, 1).await;
    let snapshot = f.snapshot().await;
    let impact = AiImpact::evaluate(f.owner, &snapshot, &view);
    assert_eq!(
        impact.stale(first.content_id),
        vec![AiStaleReasonWire::InvariantRevised]
    );
    for output in [dependent_ref.content_id, summary_ref.content_id] {
        assert_eq!(
            impact.stale(output),
            vec![AiStaleReasonWire::DependsOnStaleAnswer]
        );
    }
    assert!(!impact.is_stale(omitted));
    assert_eq!(
        impact.impacted_derivatives(&ChangeTarget::Invariant { id: invariant }),
        [
            first.content_id,
            dependent_ref.content_id,
            summary_ref.content_id
        ]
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
        .impacted_derivatives(&ChangeTarget::Invariant { id: invariant })
        .is_empty());
}

#[tokio::test]
async fn invariant_revision_sources_require_membership_and_matching_topic_stream_and_invariant() {
    let f = Fixture::new().await;
    let invariant = f.invariant().await;
    let session = f.session().await;
    f.ask(&Model::default(), session, "Use invariant").await;
    let view = f.view(session).await;
    let output = view.turns[0].answer_ref.content_id;
    let revision = f.revise_invariant(invariant, 1).await;
    let snapshot = f.snapshot().await;
    assert_eq!(
        AiImpact::evaluate(f.member, &snapshot, &view).stale(output),
        vec![AiStaleReasonWire::InvariantRevised]
    );
    let outsider = Uuid::from_u128(999);
    assert!(!AiImpact::evaluate(outsider, &snapshot, &view).is_stale(output));
    for mismatch in 0..3 {
        let mut invalid = snapshot.clone();
        let source = invalid
            .events
            .iter_mut()
            .find(|record| record.header.event_id == revision)
            .unwrap();
        match mismatch {
            0 => source.header.stream_id = outsider,
            1 => {
                let DomainEvent::TopicInvariantRevised(event) = &mut source.event else {
                    unreachable!()
                };
                event.topic_id = outsider;
            }
            2 => {
                let DomainEvent::TopicInvariantRevised(event) = &mut source.event else {
                    unreachable!()
                };
                event.invariant_id = outsider;
            }
            _ => unreachable!(),
        }
        assert!(
            !AiImpact::evaluate(f.member, &invalid, &view).is_stale(output),
            "source mismatch {mismatch}"
        );
    }
    let mut other_topic = snapshot;
    other_topic.access.facts.topic_id = outsider;
    assert!(!AiImpact::evaluate(f.member, &other_topic, &view).is_stale(output));
}

impl Fixture {
    async fn establish_consensus(&self, topic_id: Uuid) -> u64 {
        let question = self
            .understanding_at(
                topic_id,
                self.owner,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the review require?".into(),
                },
            )
            .await
            .target_id;
        let topic_version = self
            .store
            .workbench_snapshot(topic_id)
            .await
            .unwrap()
            .unwrap()
            .access
            .facts
            .version;
        for member in [self.owner, self.member] {
            self.understanding_at(
                topic_id,
                member,
                UnderstandingActionWire::RecordAlignment {
                    topic_version,
                    answers: vec![KeyQuestionAnswerInputWire {
                        question_id: question,
                        answer: "A person reviews each release".into(),
                        meaning_unclear: false,
                    }],
                    reason: "I understand this version".into(),
                    personal: None,
                },
            )
            .await;
        }
        self.agreement_at(
            topic_id,
            self.owner,
            AgreementActionWire::ProposeDecision {
                topic_version,
                wording: "Proceed with human review".into(),
                conditions: String::new(),
                uncertainty: String::new(),
                premises: Vec::new(),
            },
        )
        .await;
        for member in [self.owner, self.member] {
            self.agreement_at(
                topic_id,
                member,
                AgreementActionWire::RecordDecisionStatement {
                    topic_version,
                    wording_version: 1,
                    position: "Agree".into(),
                    reason: "This review is acceptable".into(),
                    audience: "RelatedMembers".into(),
                },
            )
            .await;
        }
        topic_version
    }
}

#[tokio::test]
async fn invariant_cause_marks_private_understanding_and_consensus_history_only_in_its_topic() {
    let f = Fixture::new().await;
    let invariant = f.invariant().await;
    let topic_version = f.establish_consensus(f.topic).await;
    let other = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Independent review".into(),
            purpose: "Keep another consensus current".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    f.membership_at(other, f.member, MembershipAction::Admit)
        .await;
    for member in [f.owner, f.member] {
        f.membership_at(
            other,
            member,
            MembershipAction::Relate {
                reason: "Independent perspective".into(),
            },
        )
        .await;
    }
    f.establish_consensus(other).await;
    let understanding = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        Arc::new(FakeClock::new(1)),
        None,
    );
    let agreement = TopicAgreementService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        Arc::new(FakeClock::new(1)),
    );
    let before = agreement.read(f.owner, f.topic).await.unwrap();
    assert_eq!(before.consensus.outcome, "Consensus");
    assert_eq!(before.consensus.agree, 2);
    let other_before = agreement.read(f.owner, other).await.unwrap();
    assert_eq!(other_before.consensus.outcome, "Consensus");
    let other_understanding = understanding.read(f.owner, other).await.unwrap();
    let session = f.session().await;
    f.ask(&Model::default(), session, "Use the review requirement")
        .await;
    let view = f.view(session).await;

    f.revise_invariant(invariant, 1).await;
    let snapshot = f.snapshot().await;
    assert!(!AiImpact::evaluate(
        f.owner,
        &f.store.workbench_snapshot(other).await.unwrap().unwrap(),
        &view,
    )
    .is_stale(view.turns[0].answer_ref.content_id));
    for member in [f.owner, f.member] {
        let checks = understanding.read(member, f.topic).await.unwrap();
        assert_eq!(
            checks.my_checks.len(),
            1,
            "other members' checks stay private"
        );
        assert!(checks.my_checks[0].context_changed);
        assert_eq!(
            checks.my_checks[0].invalidation_reasons,
            vec!["Invariant “Keep a human review, revision 1” was revised to v2"]
        );
        assert!(
            checks.my_checks[0].invalidation.is_none(),
            "no invented material details"
        );
        let current = agreement.read(member, f.topic).await.unwrap();
        assert_eq!(current.topic_version, topic_version + 1);
        assert_eq!(current.consensus.outcome, "NotConsensus");
        assert_eq!(
            current.consensus.block_reason.as_deref(),
            Some("StatementsNotCurrent")
        );
        assert_eq!(current.consensus.agree, 0);
        assert_eq!(
            current.history, before.history,
            "prior agreement statements remain intact"
        );
        assert!(current.related_members.iter().all(|member| {
            member.statement.as_ref().is_some_and(|statement| {
                statement.topic_version == topic_version && statement.position == "Agree"
            })
        }));
        let context = current.context_change.unwrap();
        assert_eq!(context.since_topic_version, topic_version);
        assert!(context.other_topic_changes);
        assert_eq!(context.reasons, checks.my_checks[0].invalidation_reasons);
        assert!(
            context.changes.is_empty(),
            "invariant causes have no material details"
        );
    }
    assert_eq!(agreement.read(f.owner, other).await.unwrap(), other_before);
    assert_eq!(
        understanding.read(f.owner, other).await.unwrap(),
        other_understanding
    );
    assert!(!snapshot.events.iter().any(|record| {
        matches!(&record.event,
            DomainEvent::TopicContextAdvanced(event)
                if event.cause.as_ref().is_some_and(|cause| cause.kind == ChangeCauseKind::InvariantRevised))
    }));
}

struct InvariantSnapshotReader(WorkbenchSnapshot);

#[async_trait]
impl WorkbenchReadPort for InvariantSnapshotReader {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
    }
}

#[tokio::test]
async fn invariant_understanding_context_marker_validates_the_exact_revision_cause() {
    let f = Fixture::new().await;
    let invariant = f.invariant().await;
    f.establish_consensus(f.topic).await;
    let revision = f.revise_invariant(invariant, 1).await;
    let snapshot = f.snapshot().await;
    let unrelated = Uuid::from_u128(999);
    for mismatch in 0..7 {
        let mut invalid = snapshot.clone();
        for record in &mut invalid.events {
            if record.header.event_id == revision {
                match mismatch {
                    4 => record.header.stream_id = unrelated,
                    5 => {
                        let DomainEvent::TopicInvariantRevised(event) = &mut record.event else {
                            unreachable!()
                        };
                        event.topic_id = unrelated;
                    }
                    6 => {
                        let DomainEvent::TopicInvariantRevised(event) = &mut record.event else {
                            unreachable!()
                        };
                        event.invariant_id = unrelated;
                    }
                    _ => {}
                }
            }
            if let DomainEvent::AlignmentInvalidated(event) = &mut record.event {
                let cause = event.cause.as_mut().unwrap();
                match mismatch {
                    0 => cause.event_id = unrelated,
                    1 => cause.target = ChangeTarget::Invariant { id: unrelated },
                    2 => cause.target = ChangeTarget::Claim { id: invariant },
                    3 => cause.kind = ChangeCauseKind::ClaimCorrected,
                    _ => {}
                }
            }
        }
        let understanding = TopicUnderstandingService::new(
            Arc::new(InvariantSnapshotReader(invalid)),
            f.store.clone(),
            f.store.clone(),
            Arc::new(FakeClock::new(1)),
            None,
        );
        let view = understanding.read(f.owner, f.topic).await.unwrap();
        assert!(
            view.my_checks[0].context_changed,
            "unverifiable cause must retain a generic marker: mismatch {mismatch}"
        );
        assert!(
            view.my_checks[0]
                .invalidation_reasons
                .iter()
                .any(|reason| reason == "Topic context changed — review your understanding again."),
            "cause mismatch {mismatch}"
        );
        assert!(view.my_checks[0].invalidation.is_none());
    }
}

#[tokio::test]
async fn mixed_context_causes_use_the_same_ordered_deduplicated_reasons_on_both_screens() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let invariant = f.invariant().await;
    let version = f.establish_consensus(f.topic).await;
    f.execute(WorkbenchActionWire::ReviseMaterial {
        material_id: material,
        version: 1,
        filename: "memo.md".into(),
        body: "Revised public evidence".into(),
        reason: "Correct the evidence".into(),
        attachment: None,
        interpretation: None,
        position: None,
    })
    .await;
    let objection = f.raise(claim, 1).await;
    f.execute(WorkbenchActionWire::ResolveObjection {
        objection_id: objection,
        version: 1,
        claim_version: 1,
        status: "Accepted".into(),
        known_reason: None,
        state: "Verified fact".into(),
        evidence: vec![MaterialCitationWire {
            material_id: material,
            version: 2,
        }],
        condition: None,
        result: "Confirmed against corrected evidence".into(),
    })
    .await;
    f.revise_invariant(invariant, 1).await;
    let understanding = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        Arc::new(FakeClock::new(1)),
        None,
    );
    let agreement = TopicAgreementService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        Arc::new(FakeClock::new(1)),
    );
    let checks = understanding.read(f.member, f.topic).await.unwrap();
    let context = agreement
        .read(f.member, f.topic)
        .await
        .unwrap()
        .context_change
        .unwrap();
    assert_eq!(context.reasons, checks.my_checks[0].invalidation_reasons);
    assert_eq!(
        context.reasons.len(),
        3,
        "topic and alignment reactions share one source"
    );
    assert!(context.reasons[0].contains("changed from v1 to v2"));
    assert!(context.reasons[0].contains(&format!("at Topic v{}", version + 1)));
    assert_eq!(context.reasons[1], "A claim was corrected after an objection: “An uncertain judgment” Uncertainty → Verified fact");
    assert_eq!(
        context.reasons[2],
        "Invariant “Keep a human review, revision 1” was revised to v2"
    );
}

#[tokio::test]
async fn agreement_unverifiable_and_hidden_material_causes_use_the_same_safe_fallback() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    f.establish_consensus(f.topic).await;
    f.execute(WorkbenchActionWire::ReviseMaterial {
        material_id: material,
        version: 1,
        filename: "memo.md".into(),
        body: "Revision".into(),
        reason: "SOURCE_REASON".into(),
        attachment: None,
        interpretation: None,
        position: None,
    })
    .await;
    let snapshot = f.snapshot().await;
    for hidden in [false, true] {
        let mut altered = snapshot.clone();
        for record in &mut altered.events {
            match &mut record.event {
                DomainEvent::MaterialRegistered(event) if hidden => {
                    event.audience = ideapot_domain::source::MaterialAudience::Registrant;
                }
                DomainEvent::MaterialRevised(event) if !hidden => {
                    event.topic_id = Uuid::from_u128(999)
                }
                _ => {}
            }
        }
        let reads = Arc::new(InvariantSnapshotReader(altered));
        let understanding = TopicUnderstandingService::new(
            reads.clone(),
            f.store.clone(),
            f.store.clone(),
            Arc::new(FakeClock::new(1)),
            None,
        )
        .read(f.member, f.topic)
        .await
        .unwrap();
        let agreement = TopicAgreementService::new(
            reads,
            f.store.clone(),
            f.store.clone(),
            Arc::new(FakeClock::new(1)),
        )
        .read(f.member, f.topic)
        .await
        .unwrap();
        let context = agreement.context_change.as_ref().unwrap();
        assert_eq!(
            context.reasons,
            understanding.my_checks[0].invalidation_reasons
        );
        assert_eq!(
            context.reasons,
            vec!["Topic context changed — review your understanding again."]
        );
        assert!(context.changes.is_empty());
        let json = serde_json::to_string(&agreement).unwrap();
        assert!(!json.contains(&material.to_string()));
        assert!(!json.contains("SOURCE_REASON"));
    }
}

#[tokio::test]
async fn malformed_topic_causes_and_inconsistent_material_fields_fall_back_without_failing_reads() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    f.establish_consensus(f.topic).await;
    f.execute(WorkbenchActionWire::ReviseMaterial {
        material_id: material,
        version: 1,
        filename: "memo.md".into(),
        body: "Revision".into(),
        reason: "Source correction".into(),
        attachment: None,
        interpretation: None,
        position: None,
    })
    .await;
    let snapshot = f.snapshot().await;
    for mismatch in 0..6 {
        let mut altered = snapshot.clone();
        for record in &mut altered.events {
            let fields = match &mut record.event {
                DomainEvent::TopicContextAdvanced(event) => Some((
                    &mut event.cause,
                    &mut event.material_id,
                    &mut event.material_version,
                )),
                DomainEvent::AlignmentInvalidated(event) if mismatch >= 2 => Some((
                    &mut event.cause,
                    &mut event.material_id,
                    &mut event.material_version,
                )),
                _ => None,
            };
            if let Some((cause, material_id, material_version)) = fields {
                match mismatch {
                    0 => cause.as_mut().unwrap().kind = ChangeCauseKind::MaterialWithdrawn,
                    1 => cause.as_mut().unwrap().target = ChangeTarget::Claim { id: material },
                    2 => *material_id = Some(Uuid::from_u128(999)),
                    3 => *material_version = Some(99),
                    4 => *material_id = None,
                    _ => *material_version = None,
                }
            }
        }
        let reads = Arc::new(InvariantSnapshotReader(altered));
        let checks = TopicUnderstandingService::new(
            reads.clone(),
            f.store.clone(),
            f.store.clone(),
            Arc::new(FakeClock::new(1)),
            None,
        )
        .read(f.member, f.topic)
        .await
        .unwrap();
        let context = TopicAgreementService::new(
            reads,
            f.store.clone(),
            f.store.clone(),
            Arc::new(FakeClock::new(1)),
        )
        .read(f.member, f.topic)
        .await
        .unwrap()
        .context_change
        .unwrap();
        assert_eq!(
            checks.my_checks[0].invalidation_reasons,
            vec!["Topic context changed — review your understanding again."],
            "mismatch {mismatch}"
        );
        assert_eq!(
            context.reasons, checks.my_checks[0].invalidation_reasons,
            "mismatch {mismatch}"
        );
        assert!(context.changes.is_empty(), "mismatch {mismatch}");
        if mismatch >= 2 {
            assert!(checks.my_checks[0].invalidation.is_none());
        }
    }
}

#[tokio::test]
async fn legacy_and_caused_material_changes_are_merged_in_topic_order_without_losing_legacy_details(
) {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    f.establish_consensus(f.topic).await;
    for version in 1..=3 {
        f.execute(WorkbenchActionWire::ReviseMaterial {
            material_id: material,
            version,
            filename: "memo.md".into(),
            body: format!("Revision {version}"),
            reason: format!("Correction {version}"),
            attachment: None,
            interpretation: None,
            position: None,
        })
        .await;
    }
    let snapshot = f.snapshot().await;
    for legacy_version in 2..=4 {
        let mut altered = snapshot.clone();
        for record in &mut altered.events {
            match &mut record.event {
                DomainEvent::TopicContextAdvanced(event)
                    if event.material_version == Some(legacy_version) =>
                {
                    event.cause = None
                }
                DomainEvent::AlignmentInvalidated(event)
                    if event.material_version == Some(legacy_version) =>
                {
                    event.cause = None
                }
                _ => {}
            }
        }
        let reads = Arc::new(InvariantSnapshotReader(altered));
        let checks = TopicUnderstandingService::new(
            reads.clone(),
            f.store.clone(),
            f.store.clone(),
            Arc::new(FakeClock::new(1)),
            None,
        )
        .read(f.member, f.topic)
        .await
        .unwrap();
        let context = TopicAgreementService::new(
            reads,
            f.store.clone(),
            f.store.clone(),
            Arc::new(FakeClock::new(1)),
        )
        .read(f.member, f.topic)
        .await
        .unwrap()
        .context_change
        .unwrap();
        assert_eq!(context.reasons.len(), 3);
        for (index, reason) in context.reasons.iter().enumerate() {
            let previous = index + 1;
            let version = previous + 1;
            assert!(reason.contains(&format!("Correction {previous}")));
            if version as u64 == legacy_version {
                assert!(
                    reason.contains(&format!("Topic members evidence v{previous} → v{version}"))
                );
            } else {
                assert!(reason.contains(&format!(
                    "“Topic members evidence” changed from v{previous} to v{version}"
                )));
            }
        }
        assert_eq!(checks.my_checks[0].invalidation_reasons.len(), 2);
        if legacy_version == 2 {
            let legacy = checks.my_checks[0].invalidation.as_ref().unwrap();
            assert!(legacy.cause.is_none());
            assert_eq!(legacy.material_title, "Topic members evidence");
            assert_eq!(legacy.reason, "Correction 1");
            assert_eq!(legacy.version, 2);
            assert!(checks.my_checks[0].invalidation_reasons[0].contains("changed from v2 to v3"));
        }
    }
}

#[tokio::test]
async fn insight_answer_does_not_record_claims_and_direct_contribution_still_works() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    f.claim(material).await;
    let count = || {
        f.store
            .events()
            .iter()
            .filter(|record| matches!(&record.event, DomainEvent::ClaimRecorded(_)))
            .count()
    };
    let before = count();
    let session = f.session().await;
    let result = f
        .ask_mode(
            &Model::default(),
            session,
            f.ids.next_uuid(),
            None,
            Some("insight_generation"),
        )
        .await
        .unwrap();
    assert_eq!(result.answer.unwrap().hypotheses, ["Recorded hypothesis"]);
    assert_eq!(count(), before);
    let direct = f.claim(material).await;
    assert_eq!(count(), before + 1);
    assert!(f.store.events().iter().any(|record| matches!(&record.event, DomainEvent::ClaimRecorded(claim) if claim.claim_id == direct)));
}

#[tokio::test]
async fn all_modes_persist_replay_and_conflict_with_another_selected_mode() {
    for mode in [
        "clarification",
        "conflict_detection",
        "minority_views",
        "insight_generation",
        "socratic",
    ] {
        let f = Fixture::new().await;
        let session = f.session().await;
        let command = f.ids.next_uuid();
        let model = Model::default();
        let first = f
            .ask_mode(&model, session, command, None, Some(mode))
            .await
            .unwrap();
        assert_eq!(first.facilitation_mode.as_deref(), Some(mode));
        assert_eq!(
            f.view(session).await.turns[0]
                .provenance
                .as_ref()
                .unwrap()
                .facilitation_mode
                .as_deref(),
            Some(mode)
        );
        assert!(model.0.lock()[0].instructions.starts_with(
            ideapot_application::services::context_assembler::facilitation_mode_prompt(mode)
                .unwrap()
        ));
        let events = f.store.events();
        assert_eq!(
            f.ask_mode(&model, session, command, None, Some(mode))
                .await
                .unwrap(),
            first
        );
        let other = if mode == "socratic" {
            "clarification"
        } else {
            "socratic"
        };
        assert_eq!(
            f.ask_mode(&model, session, command, None, Some(other))
                .await,
            Err(AiSessionCommandError::Conflict)
        );
        assert_eq!(model.0.lock().len(), 1);
        assert_eq!(f.store.events(), events);
        assert_eq!(f.view(session).await.state.questions_used, 1);
    }
}

#[tokio::test]
async fn clarification_persists_in_evidence_receipt_and_replay_without_another_debit() {
    use ideapot_kernel::sha2::{Digest, Sha256};
    let f = Fixture::new().await;
    let session = f.session().await;
    let command = f.ids.next_uuid();
    let model = Model::default();
    let first = f
        .ask_mode(&model, session, command, None, Some("clarification"))
        .await
        .unwrap();
    assert_eq!(first.facilitation_mode.as_deref(), Some("clarification"));
    assert_eq!(first.remaining, 9);
    let view = f.view(session).await;
    assert_eq!(view.turns.len(), 1);
    let provenance = view.turns[0].provenance.as_ref().unwrap();
    assert_eq!(
        provenance.facilitation_mode.as_deref(),
        Some("clarification")
    );
    assert_eq!(provenance.command_id, command);
    assert!(f.store.events().iter().any(|record| matches!(
        &record.event,
        DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
            output_id, purpose, facilitation_mode, ..
        }) if output_id == &view.turns[0].answer_ref
            && purpose == "private-question"
            && facilitation_mode.as_deref() == Some("clarification")
    )));
    let stored_answer: std::collections::BTreeMap<String, serde::de::IgnoredAny> =
        serde_json::from_str(&view.turns[0].answer).unwrap();
    assert!(!stored_answer.contains_key("facilitation_mode"));

    let mut digest = Sha256::new();
    digest.update(session.as_bytes());
    digest.update(b"What should we examine next?");
    digest.update([0xfe]);
    digest.update(b"clarification");
    let receipt = f
        .store
        .lookup_idempotent(
            &IdempotencyKey {
                principal_id: f.owner,
                command_type: "AskQuestion".into(),
                scope_marker: session.to_string(),
                key: command,
            },
            digest.finalize().into(),
        )
        .await
        .unwrap()
        .unwrap();
    let persisted: ideapot_application::AnswerReceipt =
        serde_json::from_slice(&receipt.result_bytes).unwrap();
    assert_eq!(
        persisted.facilitation_mode.as_deref(),
        Some("clarification")
    );
    // The receipt names the output; the answer text is only the content row.
    assert_eq!(persisted.answer, None);
    assert_eq!(
        persisted.output.as_ref(),
        Some(&f.view(session).await.turns[0].answer_ref)
    );
    let events = f.store.events();
    let replay = f
        .ask_mode(&model, session, command, None, Some("clarification"))
        .await
        .unwrap();
    assert_eq!(first, replay);
    assert_eq!(
        f.ask_mode(&model, session, command, None, None).await,
        Err(AiSessionCommandError::Conflict)
    );
    assert_eq!(model.0.lock().len(), 1);
    assert_eq!(f.store.events(), events);
    assert_eq!(f.view(session).await.state.questions_used, 1);

    let denied = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: f.store.as_ref(),
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: &f.ids,
            clock: &f.clock,
        },
        &principal(f.member),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.ids.next_uuid(),
            question: "Read another member's private clarification".into(),
            objection_id: None,
            facilitation_mode: Some("clarification".into()),
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(denied, Err(AiSessionCommandError::NotFound));
    assert_eq!(model.0.lock().len(), 1);
    assert_eq!(f.store.events(), events);
}

#[tokio::test]
async fn unknown_facilitation_modes_are_invalid_before_provider_or_commit() {
    let f = Fixture::new().await;
    let session = f.session().await;
    let model = Model::default();
    let events = f.store.events();
    for mode in [
        "",
        " ",
        "Clarification",
        " clarification",
        "Socratic",
        "conflict-detection",
    ] {
        let result = f
            .ask_mode(&model, session, f.ids.next_uuid(), None, Some(mode))
            .await;
        assert!(
            matches!(result, Err(AiSessionCommandError::Invalid(_))),
            "{mode:?}: {result:?}"
        );
        assert!(model.0.lock().is_empty());
        assert_eq!(f.store.events(), events);
        let view = f.view(session).await;
        assert!(view.turns.is_empty());
        assert_eq!(view.state.questions_used, 0);
    }
}

#[tokio::test]
async fn unselected_mode_keeps_legacy_digest_with_and_without_objection() {
    use ideapot_kernel::sha2::{Digest, Sha256};
    for selected in [false, true] {
        let f = Fixture::new().await;
        let material = f.material("Topic members").await;
        let claim = f.claim(material).await;
        let objection = selected.then_some(f.raise(claim, 1).await);
        let session = f.session().await;
        let command = f.ids.next_uuid();
        let model = Model::default();
        let first = f
            .ask_mode(&model, session, command, objection, None)
            .await
            .unwrap();
        assert_eq!(first.facilitation_mode, None);
        let mut legacy_digest = Sha256::new();
        legacy_digest.update(session.as_bytes());
        legacy_digest.update(b"What should we examine next?");
        if let Some(objection) = objection {
            legacy_digest.update([0xff]);
            legacy_digest.update(objection.as_bytes());
        }
        let receipt = f
            .store
            .lookup_idempotent(
                &IdempotencyKey {
                    principal_id: f.owner,
                    command_type: "AskQuestion".into(),
                    scope_marker: session.to_string(),
                    key: command,
                },
                legacy_digest.finalize().into(),
            )
            .await
            .unwrap()
            .unwrap();
        let json: std::collections::BTreeMap<String, serde::de::IgnoredAny> =
            serde_json::from_slice(&receipt.result_bytes).unwrap();
        assert!(!json.contains_key("facilitation_mode"));
        let view = f.view(session).await;
        assert_eq!(
            view.turns[0].provenance.as_ref().unwrap().facilitation_mode,
            None
        );
        let events = f.store.events();
        assert_eq!(
            f.ask_mode(&model, session, command, objection, Some("clarification"))
                .await,
            Err(AiSessionCommandError::Conflict)
        );
        assert_eq!(
            f.ask_mode(&model, session, command, objection, None)
                .await
                .unwrap(),
            first
        );
        assert_eq!(model.0.lock().len(), 1);
        assert_eq!(f.store.events(), events);
        assert_eq!(f.view(session).await.state.questions_used, 1);
    }
}

#[tokio::test]
async fn clarification_follows_objection_frame_without_changing_lineage_budget_or_staleness() {
    use ideapot_application::services::context_assembler::{
        FACILITATION_MODE_PROMPT_LINE, OBJECTION_PROMPT_FRAME_PREFIX,
    };
    let mut outcomes = Vec::new();
    for mode in [None, Some("clarification")] {
        let f = Fixture::new().await;
        let material = f.material("Topic members").await;
        let claim = f.claim(material).await;
        let objection = f.raise(claim, 1).await;
        let session = f.session().await;
        let model = Model::default();
        let command = f.ids.next_uuid();
        let result = f
            .ask_mode(&model, session, command, Some(objection), mode)
            .await
            .unwrap();
        let request = model.0.lock()[0].clone();
        let prompt = request.data.clone();
        let framed = prompt.strip_prefix(OBJECTION_PROMPT_FRAME_PREFIX).unwrap();
        let (length, body) = framed.split_once('\n').unwrap();
        let (objection_block, after_objection) = body.split_at(length.parse::<usize>().unwrap());
        assert!(objection_block.starts_with("[Objection]"));
        assert!(objection_block.ends_with("[End objection]\n"));
        assert!(after_objection.starts_with("사안 제목:"));
        assert!(!prompt.contains(FACILITATION_MODE_PROMPT_LINE));
        if mode.is_some() {
            assert!(request
                .instructions
                .starts_with(FACILITATION_MODE_PROMPT_LINE));
        } else {
            assert_eq!(
                request.instructions,
                format!("{}\n", ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN)
            );
        }
        let view = f.view(session).await;
        let provenance = view.turns[0].provenance.as_ref().unwrap().clone();
        let snapshot = f.snapshot().await;
        let impact = AiImpact::evaluate(f.owner, &snapshot, &view);
        assert!(!impact.is_stale(provenance.output_id.content_id));
        f.resolve(objection, 1, material, "Accepted").await;
        let snapshot = f.snapshot().await;
        let stale =
            AiImpact::evaluate(f.owner, &snapshot, &view).stale(provenance.output_id.content_id);
        assert_eq!(stale, vec![AiStaleReasonWire::ClaimCorrected]);
        let replay = f
            .ask_mode(&model, session, command, Some(objection), mode)
            .await
            .unwrap();
        assert_eq!(replay.facilitation_mode.as_deref(), mode);
        assert_eq!(replay.answer.unwrap().stale, stale);
        assert_eq!(model.0.lock().len(), 1);
        outcomes.push((
            prompt,
            provenance.used_content,
            provenance.used_event_ids,
            result.answer,
        ));
    }
    let plain = &outcomes[0];
    let selected = &outcomes[1];
    assert_eq!(selected.0, plain.0);
    assert_eq!(selected.1, plain.1);
    assert_eq!(selected.2, plain.2);
    assert_eq!(selected.3, plain.3);
}

#[tokio::test]
async fn summary_of_clarification_answer_does_not_inherit_private_facilitation_mode() {
    use ideapot_application::services::context_assembler::FACILITATION_MODE_PROMPT_LINE;
    let f = Fixture::new().await;
    let session = f.session().await;
    let model = Model::default();
    f.ask_mode(
        &model,
        session,
        f.ids.next_uuid(),
        None,
        Some("clarification"),
    )
    .await
    .unwrap();
    let turn = f.view(session).await.turns[0].answer_ref.content_id;
    let summary = f.summary(&model, session, turn).await.unwrap();
    assert_eq!(summary.facilitation_mode, None);
    {
        let requests = model.0.lock();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].purpose, "share-summary");
        assert!(!requests[1].data.contains(FACILITATION_MODE_PROMPT_LINE));
        assert!(!requests[1]
            .instructions
            .contains(FACILITATION_MODE_PROMPT_LINE));
    }
    let view = f.view(session).await;
    let provenance = view.summaries[0].provenance.as_ref().unwrap();
    assert_eq!(provenance.facilitation_mode, None);
    assert!(f.store.events().iter().any(|record| matches!(
        &record.event,
        DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
            output_id, purpose, facilitation_mode, assembly_version, ..
        }) if output_id == &view.summaries[0].output
            && purpose == "share-summary"
            && facilitation_mode.is_none()
            && assembly_version == "share-summary-v4"
    )));
}
