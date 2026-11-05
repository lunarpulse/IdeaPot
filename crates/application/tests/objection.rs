// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Objection lifecycle, privacy and atomic correction behavior.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Fixture failures must stop each behavioral scenario.
use async_trait::async_trait;
use ideapot_application::{
    testkit::{commit_memory::MemoryCommitPort, conformance::persistence::CommitStage},
    *,
};
use ideapot_wire::{sharing::*, understanding::*, workbench::*};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

struct Ids(AtomicU64);
impl IdPort for Ids {
    fn next_event_id(&self) -> Uuid {
        Uuid::from_u128(
            0x018f_1cd1_5f65_7000_8000_0000_0000_0000
                | u128::from(self.0.fetch_add(1, Ordering::SeqCst)),
        )
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.0.fetch_add(1, Ordering::SeqCst)) + 1000)
    }
}
struct Clock;
impl ClockPort for Clock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_000
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _: i64, _: i64) -> bool {
        false
    }
}
fn principal(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: Ids,
    owner: Uuid,
    member: Uuid,
    topic: Uuid,
}
impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = Ids(AtomicU64::new(10));
        let owner = Uuid::from_u128(1);
        let member = Uuid::from_u128(2);
        store.set_handle(owner, "owner");
        store.set_handle(member, "member");
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &Clock,
            &principal(owner),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic".into(),
                purpose: "Review".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            &Clock,
            &principal(owner),
            MembershipRequest {
                command_id: ids.next_uuid(),
                topic_id: topic,
                member_id: member,
                action: MembershipAction::Admit,
            },
        )
        .await
        .unwrap();
        Self {
            store,
            ids,
            owner,
            member,
            topic,
        }
    }
    fn request(&self, action: WorkbenchActionWire) -> WorkbenchCommandWire {
        WorkbenchCommandWire {
            command_id: self.ids.next_uuid(),
            topic_id: self.topic,
            action,
        }
    }
    async fn retry(
        &self,
        who: Uuid,
        request: WorkbenchCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &testkit::blob_memory::MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &testkit::extraction_stub::StubExtractionPort::new(),
                ids: &self.ids,
                clock: &Clock,
            },
            &principal(who),
            request,
        )
        .await
    }
    async fn execute(
        &self,
        who: Uuid,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.retry(who, self.request(action)).await
    }
    fn service(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(Clock),
        )
    }
    async fn view(&self, who: Uuid) -> TopicWorkbenchWire {
        self.service().read(who, self.topic).await.unwrap()
    }
    async fn material(&self, audience: &str) -> Uuid {
        self.execute(
            self.owner,
            WorkbenchActionWire::RegisterMaterial {
                filename: "evidence.md".into(),
                title: "SECRET_EVIDENCE_TITLE".into(),
                body: "Confirmed observation".into(),
                audience: audience.into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        )
        .await
        .unwrap()
        .target_id
    }
    async fn claim(&self, evidence: Vec<MaterialCitationWire>) -> Uuid {
        self.execute(
            self.owner,
            WorkbenchActionWire::RecordClaim {
                body: "Original assertion".into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence,
                condition: None,
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
        .unwrap()
        .target_id
    }
    async fn raise(&self, claim_id: Uuid, cited_evidence: Option<MaterialCitationWire>) -> Uuid {
        self.execute(
            self.owner,
            WorkbenchActionWire::RaiseObjection {
                claim_id,
                version: 1,
                cited_evidence,
                reason: "Check this assertion".into(),
            },
        )
        .await
        .unwrap()
        .target_id
    }
    async fn share(&self, material_id: Uuid) -> Uuid {
        let sessions = Arc::new(testkit::notification_reads::NotificationReads::default());
        let items = vec![ShareSelectionWire::Material { material_id }];
        let preview = SharingService::new(self.store.clone(), sessions.clone(), self.store.clone())
            .preview(
                self.owner,
                SharingPreviewRequestWire {
                    topic_id: self.topic,
                    items: items.clone(),
                    recipients: vec![self.member],
                },
            )
            .await
            .unwrap();
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions,
                content: self.store.clone(),
                ids: &self.ids,
                clock: &Clock,
            },
            &principal(self.owner),
            ShareItemsWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                items,
                recipients: vec![self.member],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .unwrap()[0]
    }
    async fn alignment(&self) -> Uuid {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &Clock,
            &principal(self.owner),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                member_id: self.member,
                action: MembershipAction::Relate {
                    reason: "Reviewer".into(),
                },
            },
        )
        .await
        .unwrap();
        let question = handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            &Clock,
            &principal(self.member),
            UnderstandingCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action: UnderstandingActionWire::PoseKeyQuestion {
                    question: "What supports this?".into(),
                },
            },
        )
        .await
        .unwrap()
        .target_id;
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            &Clock,
            &principal(self.member),
            UnderstandingCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action: UnderstandingActionWire::RecordAlignment {
                    topic_version: self.view(self.member).await.topic_version,
                    answers: vec![KeyQuestionAnswerInputWire {
                        question_id: question,
                        answer: "The observation".into(),
                        meaning_unclear: false,
                    }],
                    reason: "Reviewed current context".into(),
                    personal: None,
                },
            },
        )
        .await
        .unwrap()
        .target_id
    }
}
fn cite(material_id: Uuid) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id,
        version: 1,
    }
}
fn resolve(
    objection_id: Uuid,
    version: u64,
    claim_version: u64,
    status: &str,
    evidence: Vec<MaterialCitationWire>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::ResolveObjection {
        objection_id,
        version,
        claim_version,
        status: status.into(),
        known_reason: None,
        state: "Verified fact".into(),
        evidence,
        condition: None,
        result: "Confirmed by reviewed observation".into(),
    }
}

#[tokio::test]
async fn raise_maintain_unresolved_reject_records_only_explicit_facts_and_replays() {
    let f = Fixture::new().await;
    let claim = f.claim(Vec::new()).await;
    let before = f.view(f.member).await;
    let request = f.request(WorkbenchActionWire::RaiseObjection {
        claim_id: claim,
        version: 1,
        cited_evidence: None,
        reason: "Check this assertion".into(),
    });
    let first = f.retry(f.owner, request.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.retry(f.owner, request.clone()).await.unwrap(), first);
    assert_eq!(f.store.event_count(), count);
    let mut changed = request;
    changed.action = WorkbenchActionWire::RaiseObjection {
        claim_id: claim,
        version: 1,
        cited_evidence: None,
        reason: "Different reason".into(),
    };
    assert_eq!(
        f.retry(f.owner, changed).await,
        Err(WorkbenchError::Conflict)
    );
    let id = first.target_id;
    f.execute(
        f.member,
        WorkbenchActionWire::MaintainObjection {
            objection_id: id,
            version: 1,
            known_reason: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        f.execute(
            f.member,
            WorkbenchActionWire::MaintainObjection {
                objection_id: id,
                version: 2,
                known_reason: Some("Do not invent a second position".into())
            }
        )
        .await,
        Err(WorkbenchError::Invalid(_))
    ));
    f.execute(f.member, resolve(id, 2, 1, "Unresolved", Vec::new()))
        .await
        .unwrap();
    f.execute(f.owner, resolve(id, 3, 1, "Rejected", Vec::new()))
        .await
        .unwrap();
    assert!(matches!(
        f.execute(f.owner, resolve(id, 4, 1, "Accepted", Vec::new()))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
    let after = f.view(f.member).await;
    assert_eq!(after.topic_version, before.topic_version);
    let mut original = after.claims[0].clone();
    let objections = std::mem::take(&mut original.objections);
    assert_eq!(original, before.claims[0]);
    assert_eq!(objections[0].status, "Rejected");
    assert_eq!(objections[0].positions[0].member, "member");
    assert_eq!(objections[0].positions[0].known_reason, None);
    assert_eq!(objections[0].resolutions.len(), 2);
    assert!(objections[0]
        .resolutions
        .iter()
        .all(|resolution| resolution.known_reason.is_none()));
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    assert!(!snapshot.events.iter().any(|record| matches!(
        record.event,
        DomainEvent::ClaimReviewed(_)
            | DomainEvent::TopicContextAdvanced(_)
            | DomainEvent::AlignmentInvalidated(_)
    )));
    assert_ne!(f.raise(claim, None).await, id);
}

#[tokio::test]
async fn acceptance_is_linked_to_review_and_preserves_previous_state() {
    let f = Fixture::new().await;
    let evidence = f.material("Topic members").await;
    let claim = f.claim(Vec::new()).await;
    let id = f.raise(claim, None).await;
    let alignment_id = f.alignment().await;
    let other_topic = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &Clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Other topic".into(),
            purpose: "Unrelated".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let other_before = f.service().read(f.owner, other_topic).await.unwrap();
    let before = f.view(f.member).await;
    let command = f.request(resolve(id, 1, 1, "Accepted", vec![cite(evidence)]));
    let result = f.retry(f.member, command.clone()).await.unwrap();
    assert_eq!(result.target_id, id);
    let count = f.store.event_count();
    assert_eq!(f.retry(f.member, command).await.unwrap(), result);
    assert_eq!(f.store.event_count(), count);
    let after = f.view(f.member).await;
    assert_eq!(after.topic_version, before.topic_version + 1);
    let current = &after.claims[0];
    assert_eq!(current.body, "Original assertion");
    assert_eq!(current.state, "Verified fact");
    assert_eq!(current.version, 2);
    assert_eq!(
        current.review_history[1].previous_state.as_deref(),
        Some("Uncertainty")
    );
    let correction = current.objections[0].correction.as_ref().unwrap();
    assert_eq!(correction.previous_state, "Uncertainty");
    assert_eq!(correction.state, "Verified fact");
    let facts = f.service().objections(f.member, f.topic).await.unwrap();
    let review_id = facts[0].resolutions[0].review_event_id.unwrap();
    assert_eq!(facts[0].reason.version, 1);
    assert_eq!(
        facts[0].status,
        ideapot_domain::claim::ObjectionStatus::Accepted
    );
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let review = snapshot
        .events
        .iter()
        .find(|record| record.header.event_id == review_id)
        .unwrap();
    assert!(matches!(review.event, DomainEvent::ClaimReviewed(_)));
    let cause = snapshot
        .events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::TopicContextAdvanced(event) => Some(event),
            _ => None,
        })
        .unwrap();
    assert_eq!(cause.material_id, None);
    assert_eq!(cause.material_version, None);
    assert_eq!(
        cause.cause.as_ref().unwrap(),
        &ChangeCause {
            kind: ChangeCauseKind::ClaimCorrected,
            target: ChangeTarget::Claim { id: claim },
            event_id: review_id
        }
    );
    assert!(snapshot.events.iter().any(|record| matches!(&record.event,DomainEvent::AlignmentInvalidated(event) if event.alignment_id==alignment_id && event.material_id.is_none() && event.material_version.is_none() && event.cause.as_ref().is_some_and(|cause| cause.kind==ChangeCauseKind::ClaimCorrected && cause.event_id==review_id))));
    assert_eq!(
        f.service().read(f.owner, other_topic).await.unwrap(),
        other_before
    );
}

#[tokio::test]
async fn acceptance_requires_public_citable_evidence_and_nonblank_result_even_for_uncertainty() {
    let f = Fixture::new().await;
    let private = f.material("Only me").await;
    let public = f.material("Topic members").await;
    let claim = f.claim(Vec::new()).await;
    let id = f.raise(claim, None).await;
    let before = f.view(f.owner).await;
    let count = f.store.event_count();
    for evidence in [Vec::new(), vec![cite(private)]] {
        let mut action = resolve(id, 1, 1, "Accepted", evidence);
        if let WorkbenchActionWire::ResolveObjection { state, .. } = &mut action {
            *state = "Uncertainty".into();
        }
        let error = f.execute(f.owner, action).await.unwrap_err();
        assert!(matches!(error, WorkbenchError::Invalid(_)));
        if let WorkbenchError::Invalid(message) = error {
            if message.contains("every topic member") {
                assert_eq!(
                    message,
                    "Use evidence that every topic member can see to accept an objection"
                );
            }
        }
        assert_eq!(f.store.event_count(), count);
        assert_eq!(f.view(f.owner).await, before);
    }
    let mut action = resolve(id, 1, 1, "Accepted", vec![cite(public)]);
    if let WorkbenchActionWire::ResolveObjection { result, .. } = &mut action {
        *result = "  ".into();
    }
    assert!(matches!(
        f.execute(f.owner, action).await,
        Err(WorkbenchError::Invalid(_))
    ));
    f.execute(
        f.owner,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: public,
            reason: "No longer available".into(),
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        f.execute(f.owner, resolve(id, 1, 1, "Accepted", vec![cite(public)]))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
}

#[tokio::test]
async fn directly_shared_private_evidence_cannot_authorize_topic_wide_correction() {
    let f = Fixture::new().await;
    let private = f.material("Only me").await;
    f.share(private).await;
    let claim = f.claim(Vec::new()).await;
    let id = f.raise(claim, None).await;
    let before = f.view(f.member).await;
    let count = f.store.event_count();
    assert_eq!(
        f.execute(f.member, resolve(id, 1, 1, "Accepted", vec![cite(private)]))
            .await,
        Err(WorkbenchError::Invalid(
            "Use evidence that every topic member can see to accept an objection".into()
        ))
    );
    assert_eq!(f.view(f.member).await, before);
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn hidden_citation_view_is_noninterfering_across_private_source_changes() {
    let f = Fixture::new().await;
    let private = f.material("Only me").await;
    let claim = f.claim(vec![cite(private)]).await;
    let id = f.raise(claim, Some(cite(private))).await;
    let before = f.view(f.member).await;
    let facts = f.service().objections(f.member, f.topic).await.unwrap();
    assert_eq!(facts[0].objection_id, id);
    assert_eq!(facts[0].cited_evidence, None);
    assert_eq!(facts[0].inaccessible_evidence_count, 1);
    let json = serde_json::to_string(&before).unwrap();
    assert!(!json.contains(&private.to_string()));
    assert!(!json.contains("SECRET_EVIDENCE_TITLE"));
    let objection = &before.claims[0].objections[0];
    assert_eq!(objection.cited_evidence, None);
    assert_eq!(objection.inaccessible_evidence_count, 1);
    assert_eq!(objection.reason, "Check this assertion");
    f.execute(
        f.owner,
        WorkbenchActionWire::ReportMaterialAccessLost {
            material_id: private,
            reason: "SECRET_SOURCE_REASON".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(f.view(f.member).await, before);
    assert_eq!(
        f.service().objections(f.member, f.topic).await.unwrap(),
        facts
    );
    let count = f.store.event_count();
    assert_eq!(
        f.execute(
            f.member,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 1,
                cited_evidence: Some(cite(private)),
                reason: "Attempt".into()
            }
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn invalid_targets_reasons_versions_and_nonmembers_never_write() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(Vec::new()).await;
    let count = f.store.event_count();
    for (who, action, error) in [
        (
            f.owner,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 1,
                cited_evidence: None,
                reason: " ".into(),
            },
            "invalid",
        ),
        (
            f.owner,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 2,
                cited_evidence: None,
                reason: "Reason".into(),
            },
            "conflict",
        ),
        (
            f.owner,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 1,
                cited_evidence: Some(cite(material)),
                reason: "Reason".into(),
            },
            "notfound",
        ),
        (
            Uuid::from_u128(999),
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 1,
                cited_evidence: None,
                reason: "Reason".into(),
            },
            "notfound",
        ),
        (
            f.owner,
            WorkbenchActionWire::RaiseObjection {
                claim_id: Uuid::from_u128(999),
                version: 1,
                cited_evidence: None,
                reason: "Reason".into(),
            },
            "notfound",
        ),
    ] {
        let result = f.execute(who, action).await.unwrap_err();
        match error {
            "invalid" => assert!(matches!(result, WorkbenchError::Invalid(_))),
            "conflict" => assert_eq!(result, WorkbenchError::Conflict),
            _ => assert_eq!(result, WorkbenchError::NotFound),
        }
        assert_eq!(f.store.event_count(), count);
    }
}

#[tokio::test]
async fn every_acceptance_commit_failure_rolls_back_resolution_review_context_and_content() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        let material = f.material("Topic members").await;
        let claim = f.claim(Vec::new()).await;
        let id = f.raise(claim, None).await;
        let before = f.view(f.member).await;
        let count = f.store.event_count();
        let command = f.request(resolve(id, 1, 1, "Accepted", vec![cite(material)]));
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.retry(f.owner, command.clone()).await,
            Err(WorkbenchError::Unavailable)
        );
        assert_eq!(f.store.event_count(), count);
        assert_eq!(f.view(f.member).await, before);
        let receipt = f.retry(f.owner, command.clone()).await.unwrap();
        assert_eq!(f.retry(f.owner, command).await.unwrap(), receipt);
        assert_eq!(f.store.event_count(), count + 3);
    }
}

#[tokio::test]
async fn acceptance_conflicts_atomically_with_claim_citation_objection_and_snapshot_races() {
    for race in ["claim", "citation", "objection", "topic"] {
        let f = Arc::new(Fixture::new().await);
        let material = f.material("Topic members").await;
        let claim = f.claim(Vec::new()).await;
        let id = f.raise(claim, None).await;
        let command = f.request(resolve(id, 1, 1, "Accepted", vec![cite(material)]));
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move { writer.retry(writer.owner, command).await });
        hold.wait_held().await;
        let action = match race {
            "claim" => WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version: 1,
                condition: None,
                state: "Uncertainty".into(),
                evidence: Vec::new(),
                result: "Independent review".into(),
                interprets: None,
            },
            "citation" => WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: material,
                reason: "Lost".into(),
            },
            "objection" => WorkbenchActionWire::MaintainObjection {
                objection_id: id,
                version: 1,
                known_reason: None,
            },
            _ => WorkbenchActionWire::ProposeInvariant {
                statement: "New constraint".into(),
                source: "Observation".into(),
                applicability: "This topic".into(),
            },
        };
        f.execute(f.owner, action).await.unwrap();
        let before = f.view(f.member).await;
        let count = f.store.event_count();
        hold.release();
        assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
        assert_eq!(f.store.event_count(), count);
        assert_eq!(f.view(f.member).await, before);
    }
}

#[tokio::test]
async fn explicit_known_reasons_are_preserved_without_becoming_team_consensus() {
    let f = Fixture::new().await;
    let claim = f.claim(Vec::new()).await;
    let id = f.raise(claim, None).await;
    let before = f.view(f.member).await;
    f.execute(
        f.owner,
        WorkbenchActionWire::MaintainObjection {
            objection_id: id,
            version: 1,
            known_reason: Some("The measurement is repeatable".into()),
        },
    )
    .await
    .unwrap();
    let mut action = resolve(id, 2, 1, "Unresolved", Vec::new());
    if let WorkbenchActionWire::ResolveObjection { known_reason, .. } = &mut action {
        *known_reason = Some("Need a second measurement".into());
    }
    f.execute(f.member, action).await.unwrap();
    let view = f.view(f.member).await;
    let objection = &view.claims[0].objections[0];
    assert_eq!(objection.positions[0].member, "owner");
    assert_eq!(
        objection.positions[0].known_reason.as_deref(),
        Some("The measurement is repeatable")
    );
    assert_eq!(objection.resolutions[0].resolved_by, "member");
    assert_eq!(
        objection.resolutions[0].known_reason.as_deref(),
        Some("Need a second measurement")
    );
    assert_eq!(view.topic_version, before.topic_version);
    assert_eq!(
        view.claims[0].review_history,
        before.claims[0].review_history
    );
    let model = f.service().objections(f.member, f.topic).await.unwrap();
    assert_eq!(
        f.store
            .content(model[0].positions[0].known_reason.as_ref().unwrap())
            .as_deref(),
        Some("The measurement is repeatable")
    );
    assert_eq!(
        f.store
            .content(model[0].resolutions[0].known_reason.as_ref().unwrap())
            .as_deref(),
        Some("Need a second measurement")
    );
}

#[tokio::test]
async fn visible_historical_current_claim_citation_can_be_targeted_but_not_reused_as_confirmation()
{
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(vec![cite(material)]).await;
    f.execute(
        f.owner,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: material,
            reason: "Source withdrawn".into(),
        },
    )
    .await
    .unwrap();
    let id = f.raise(claim, Some(cite(material))).await;
    let objection = &f.view(f.member).await.claims[0].objections[0];
    assert_eq!(objection.cited_evidence, Some(cite(material)));
    let before = f.store.event_count();
    assert!(matches!(
        f.execute(f.owner, resolve(id, 1, 1, "Accepted", vec![cite(material)]))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.store.event_count(), before);
}

struct RevokeBeforeSecondSnapshot {
    fixture: Arc<Fixture>,
    share_id: Uuid,
    reads: AtomicU64,
}
#[async_trait]
impl WorkbenchReadPort for RevokeBeforeSecondSnapshot {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let f = &self.fixture;
        if self.reads.fetch_add(1, Ordering::SeqCst) == 1 {
            handle_stop_sharing(
                ideapot_application::StopSharingPorts {
                    commit: f.store.as_ref(),
                    reads: f.store.clone(),
                    ids: &f.ids,
                    clock: &Clock,
                },
                &principal(f.owner),
                StopSharingWire {
                    command_id: f.ids.next_uuid(),
                    topic_id: f.topic,
                    share_id: self.share_id,
                },
            )
            .await
            .unwrap();
        }
        f.store.workbench_snapshot(topic_id).await
    }
}

#[tokio::test]
async fn revocation_during_read_removes_objection_citation_identity_from_both_read_models() {
    for raw_model in [false, true] {
        let f = Arc::new(Fixture::new().await);
        let material = f.material("Only me").await;
        let share_id = f.share(material).await;
        let claim = f.claim(vec![cite(material)]).await;
        f.raise(claim, Some(cite(material))).await;
        let reads = Arc::new(RevokeBeforeSecondSnapshot {
            fixture: f.clone(),
            share_id,
            reads: AtomicU64::new(0),
        });
        let service =
            TopicWorkbenchService::new(reads, f.store.clone(), f.store.clone(), Arc::new(Clock));
        if raw_model {
            let facts = service.objections(f.member, f.topic).await.unwrap();
            assert_eq!(facts[0].cited_evidence, None);
            assert_eq!(facts[0].inaccessible_evidence_count, 1);
        } else {
            let view = service.read(f.member, f.topic).await.unwrap();
            let objection = &view.claims[0].objections[0];
            assert_eq!(objection.cited_evidence, None);
            assert_eq!(objection.inaccessible_evidence_count, 1);
            let serialized = serde_json::to_string(&view).unwrap();
            assert!(!serialized.contains(&material.to_string()));
            assert!(!serialized.contains("SECRET_EVIDENCE_TITLE"));
        }
    }
}
