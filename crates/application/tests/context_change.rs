// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Material revisions atomically advance only their topic and invalidate its current checks.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use async_trait::async_trait;
use ideapot_application::{
    services::understanding::{
        handle_understanding, TopicUnderstandingService, UnderstandingReads,
    },
    testkit::{commit_memory::MemoryCommitPort, conformance::persistence::CommitStage},
    *,
};
use ideapot_wire::{sharing::*, understanding::*, workbench::*};
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

struct Ids(AtomicU64);
impl IdPort for Ids {
    fn next_event_id(&self) -> ideapot_kernel::hashchain::EventId {
        // Deterministic v7-shaped fixture id: fixed 48-bit timestamp + counter.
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
        store.set_handle(owner, "junho");
        store.set_handle(member, "jimin");
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &Clock,
            &principal(owner),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic A".into(),
                purpose: "Review evidence".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        let f = Self {
            store,
            ids,
            owner,
            member,
            topic,
        };
        f.admit(topic).await;
        f
    }
    async fn admit(&self, topic_id: Uuid) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &Clock,
            &principal(self.owner),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id,
                member_id: self.member,
                action: MembershipAction::Admit,
            },
        )
        .await
        .unwrap();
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
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: &self.ids,
                clock: &Clock,
            },
            &principal(who),
            request,
        )
        .await
    }
    async fn execute(&self, action: WorkbenchActionWire) -> WorkbenchResultWire {
        self.retry(self.owner, self.request(action)).await.unwrap()
    }
    async fn material(&self, audience: &str) -> Uuid {
        self.execute(WorkbenchActionWire::RegisterMaterial {
            filename: "memo.md".into(),
            title: "Pilot prep meeting memo".into(),
            body: "Original v1".into(),
            audience: audience.into(),
            original_location: Some("meeting-notes".into()),
            source_revision: Some("source-rev".into()),
            authored_at_micros: Some(123),
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        })
        .await
        .target_id
    }
    fn workbench(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(Clock),
        )
    }
    fn understanding(&self) -> TopicUnderstandingService {
        TopicUnderstandingService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(Clock),
            None,
        )
    }
    async fn understand(
        &self,
        topic_id: Uuid,
        action: UnderstandingActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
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
                topic_id,
                action,
            },
        )
        .await
    }
    async fn question(&self, topic_id: Uuid) -> Uuid {
        self.understand(
            topic_id,
            UnderstandingActionWire::PoseKeyQuestion {
                question: "What evidence changed?".into(),
            },
        )
        .await
        .unwrap()
        .target_id
    }
    async fn alignment_action(&self, topic_id: Uuid, question_id: Uuid) -> UnderstandingActionWire {
        UnderstandingActionWire::RecordAlignment {
            topic_version: self
                .understanding()
                .read(self.member, topic_id)
                .await
                .unwrap()
                .topic_version,
            answers: vec![KeyQuestionAnswerInputWire {
                question_id,
                answer: "The current memo".into(),
                meaning_unclear: false,
            }],
            reason: "PRIVATE_UNDERSTANDING_REASON".into(),
            personal: None,
        }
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
    async fn stop_share(&self, share_id: Uuid) {
        handle_stop_sharing(
            ideapot_application::StopSharingPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                ids: &self.ids,
                clock: &Clock,
            },
            &principal(self.owner),
            StopSharingWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                share_id,
            },
        )
        .await
        .unwrap();
    }
}
fn revision(material_id: Uuid, version: u64) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseMaterial {
        material_id,
        version,
        filename: "memo.md".into(),
        body: format!("Revised v{}", version + 1),
        reason: format!("Evidence correction {}", version + 1),
        attachment: None,
        interpretation: None,
        position: None,
    }
}
fn claim(evidence: Vec<MaterialCitationWire>) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: "A judgment".into(),
        form: "Claim".into(),
        state: "Uncertainty".into(),
        evidence,
        condition: None,
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    }
}

#[tokio::test]
async fn stale_allowed_citations_conflict_but_unreadable_and_unknown_citations_stay_not_found() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let private = f.material("Only me").await;
    let claim_id = f.execute(claim(vec![])).await.target_id;
    f.execute(revision(material, 1)).await;
    let count = f.store.event_count();
    for (material_id, expected) in [
        (material, WorkbenchError::Conflict),
        (private, WorkbenchError::NotFound),
        (Uuid::from_u128(999), WorkbenchError::NotFound),
    ] {
        let evidence = vec![MaterialCitationWire {
            material_id,
            version: 1,
        }];
        for action in [
            claim(evidence.clone()),
            WorkbenchActionWire::ReviewClaim {
                claim_id,
                version: 1,
                condition: None,
                state: "Uncertainty".into(),
                evidence,
                result: "Draft review".into(),
                interprets: None,
            },
        ] {
            assert_eq!(
                f.retry(f.member, f.request(action)).await,
                Err(expected.clone())
            );
        }
    }
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn revision_preserves_metadata_history_and_citations_until_explicit_review() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let cited = f
        .execute(claim(vec![MaterialCitationWire {
            material_id: material,
            version: 1,
        }]))
        .await
        .target_id;
    let uncited = f.execute(claim(vec![])).await.target_id;
    let before = f.workbench().read(f.owner, f.topic).await.unwrap();
    let registered = before.materials[0].clone();
    assert!(registered.can_revise);
    assert!(
        !f.workbench()
            .read(f.member, f.topic)
            .await
            .unwrap()
            .materials[0]
            .can_revise
    );
    for version in 1..4 {
        f.execute(revision(material, version)).await;
    }
    let view = f.workbench().read(f.member, f.topic).await.unwrap();
    assert_eq!(view.topic_version, before.topic_version + 3);
    let current = &view.materials[0];
    assert_eq!(current.version, 4);
    assert_eq!(current.title, registered.title);
    assert_eq!(current.contributor, registered.contributor);
    assert_eq!(
        current.registered_at_micros,
        registered.registered_at_micros
    );
    assert_eq!(current.original_location, registered.original_location);
    assert_eq!(current.source_revision, registered.source_revision);
    assert_eq!(current.authored_at_micros, registered.authored_at_micros);
    assert_eq!(
        current
            .versions
            .iter()
            .map(|v| v.version)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(current.versions[0].reason, None);
    assert_eq!(
        current.versions[3].reason.as_deref(),
        Some("Evidence correction 4")
    );
    for version in 1..=4 {
        let detail = f
            .workbench()
            .material(f.member, f.topic, material, Some(version))
            .await
            .unwrap();
        assert_eq!(
            detail.body,
            if version == 1 {
                "Original v1".into()
            } else {
                format!("Revised v{version}")
            }
        );
    }
    assert_eq!(
        f.workbench()
            .material(f.member, f.topic, material, None)
            .await
            .unwrap()
            .body,
        "Revised v4"
    );
    assert_eq!(
        f.workbench()
            .material(f.member, f.topic, material, Some(99))
            .await,
        Err(WorkbenchError::NotFound)
    );
    let stale = view.claims.iter().find(|c| c.claim_id == cited).unwrap();
    assert_eq!(stale.evidence[0].version, 1);
    assert_eq!(stale.state, "Uncertainty");
    assert_eq!(
        view.claims.iter().find(|c| c.claim_id == uncited).unwrap(),
        before
            .claims
            .iter()
            .find(|c| c.claim_id == uncited)
            .unwrap()
    );
    f.execute(WorkbenchActionWire::ReviewClaim {
        claim_id: cited,
        version: 1,
        condition: None,
        state: "Uncertainty".into(),
        evidence: vec![MaterialCitationWire {
            material_id: material,
            version: 4,
        }],
        result: "Reviewed latest evidence".into(),
        interprets: None,
    })
    .await;
    assert_eq!(
        f.workbench()
            .read(f.member, f.topic)
            .await
            .unwrap()
            .claims
            .iter()
            .find(|c| c.claim_id == cited)
            .unwrap()
            .evidence[0]
            .version,
        4
    );
}

#[tokio::test]
async fn only_current_checks_in_the_revised_topic_are_invalidated_once() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let question = f.question(f.topic).await;
    let obsolete = f
        .understand(f.topic, f.alignment_action(f.topic, question).await)
        .await
        .unwrap()
        .target_id;
    f.question(f.topic).await;
    let current = f
        .understand(f.topic, f.alignment_action(f.topic, question).await)
        .await
        .unwrap()
        .target_id;
    let topic_b = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &Clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Topic B".into(),
            purpose: "Unrelated".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    f.admit(topic_b).await;
    let question_b = f.question(topic_b).await;
    f.understand(topic_b, f.alignment_action(topic_b, question_b).await)
        .await
        .unwrap();
    let before_b = f.understanding().read(f.member, topic_b).await.unwrap();
    let old_version = f
        .understanding()
        .read(f.member, f.topic)
        .await
        .unwrap()
        .topic_version;
    let before_count = f.store.event_count();
    let result = f.execute(revision(material, 1)).await;
    assert_eq!(f.store.event_count(), before_count + 3);
    assert_eq!(result.target_id, material);
    let serialized = serde_json::to_value(result).unwrap();
    assert_eq!(serialized.as_object().unwrap().len(), 2);
    let view = f.understanding().read(f.member, f.topic).await.unwrap();
    let invalidation = view
        .my_checks
        .iter()
        .find(|c| c.alignment_id == current)
        .unwrap()
        .invalidation
        .as_ref()
        .unwrap();
    assert_eq!(invalidation.topic_version, old_version + 1);
    assert_eq!(invalidation.previous_version, 1);
    assert_eq!(invalidation.version, 2);
    assert_eq!(invalidation.material_title, "Pilot prep meeting memo");
    assert_eq!(invalidation.reason, "Evidence correction 2");
    assert!(view
        .my_checks
        .iter()
        .find(|c| c.alignment_id == obsolete)
        .unwrap()
        .invalidation
        .is_none());
    assert_eq!(
        f.understanding().read(f.member, topic_b).await.unwrap(),
        before_b
    );
    assert!(f
        .understanding()
        .read(f.owner, f.topic)
        .await
        .unwrap()
        .my_checks
        .is_empty());
    let count = f.store.event_count();
    f.execute(revision(material, 2)).await;
    assert_eq!(f.store.event_count(), count + 2);
    let current_check = f
        .understanding()
        .read(f.member, f.topic)
        .await
        .unwrap()
        .my_checks
        .into_iter()
        .find(|c| c.alignment_id == current)
        .unwrap();
    assert_eq!(current_check.invalidation.unwrap().version, 2);
}

#[tokio::test]
async fn revision_rejects_invalid_inputs_authority_and_stale_versions_without_effects() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let private = f.material("Only me").await;
    let baseline = f.store.event_count();
    for (who, action, expected) in [
        (
            f.member,
            revision(material, 1),
            WorkbenchError::Invalid(
                "Only the registrant can register a new version of material".into(),
            ),
        ),
        (f.member, revision(private, 1), WorkbenchError::NotFound),
        (
            Uuid::from_u128(999),
            revision(material, 1),
            WorkbenchError::NotFound,
        ),
        (
            f.owner,
            revision(Uuid::from_u128(999), 1),
            WorkbenchError::NotFound,
        ),
        (f.owner, revision(material, 9), WorkbenchError::Conflict),
    ] {
        assert_eq!(f.retry(who, f.request(action)).await, Err(expected));
    }
    for (filename, body, reason) in [
        ("memo.txt", "body", "reason"),
        ("memo.md", "  ", "reason"),
        ("memo.md", "body", " "),
    ] {
        let result = f
            .retry(
                f.owner,
                f.request(WorkbenchActionWire::ReviseMaterial {
                    material_id: material,
                    version: 1,
                    filename: filename.into(),
                    body: body.into(),
                    reason: reason.into(),
                    attachment: None,
                    interpretation: None,
                    position: None,
                }),
            )
            .await;
        assert!(matches!(result, Err(WorkbenchError::Invalid(_))));
    }
    assert_eq!(f.store.event_count(), baseline);
    f.execute(revision(material, 1)).await;
    let count = f.store.event_count();
    assert_eq!(
        f.retry(f.owner, f.request(revision(material, 1))).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
    f.execute(revision(material, 2)).await;
}

#[tokio::test]
async fn revision_is_idempotent_and_receipt_recovery_rechecks_current_access() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let request = f.request(revision(material, 1));
    let first = f.retry(f.owner, request.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.retry(f.owner, request.clone()).await.unwrap(), first);
    assert_eq!(f.store.event_count(), count);
    let mut altered = request.clone();
    altered.action = revision(material, 2);
    assert_eq!(
        f.retry(f.owner, altered).await,
        Err(WorkbenchError::Conflict)
    );
    // A removed registrant cannot recover a formerly successful receipt.
    handle_membership(
        f.store.as_ref(),
        f.store.clone(),
        &f.ids,
        &Clock,
        &principal(f.owner),
        MembershipRequest {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            member_id: f.owner,
            action: MembershipAction::Remove,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        f.retry(f.owner, request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.store.event_count(), count + 1);
}

#[tokio::test]
async fn every_commit_stage_rolls_back_revision_context_invalidation_and_content() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        let material = f.material("Topic members").await;
        let q = f.question(f.topic).await;
        f.understand(f.topic, f.alignment_action(f.topic, q).await)
            .await
            .unwrap();
        let before = f.workbench().read(f.member, f.topic).await.unwrap();
        let check = f.understanding().read(f.member, f.topic).await.unwrap();
        let count = f.store.event_count();
        let request = f.request(revision(material, 1));
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.retry(f.owner, request.clone()).await,
            Err(WorkbenchError::Unavailable)
        );
        assert_eq!(f.store.event_count(), count);
        assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), before);
        assert_eq!(
            f.understanding().read(f.member, f.topic).await.unwrap(),
            check
        );
        f.retry(f.owner, request).await.unwrap();
        assert_eq!(f.store.event_count(), count + 3);
    }
}

#[tokio::test]
async fn racing_alignment_revision_preserves_topic_version_safety_in_both_orders() {
    for revision_first in [false, true] {
        let f = Arc::new(Fixture::new().await);
        let material = f.material("Topic members").await;
        let q = f.question(f.topic).await;
        handle_membership(
            f.store.as_ref(),
            f.store.clone(),
            &f.ids,
            &Clock,
            &principal(f.owner),
            MembershipRequest {
                command_id: f.ids.next_uuid(),
                topic_id: f.topic,
                member_id: f.member,
                action: MembershipAction::Relate {
                    reason: "Evidence reviewer".into(),
                },
            },
        )
        .await
        .unwrap();
        let version = f
            .understanding()
            .read(f.member, f.topic)
            .await
            .unwrap()
            .topic_version;
        ideapot_application::services::agreement::handle_agreement(
            f.store.as_ref(),
            f.store.clone(),
            f.store.clone(),
            &f.ids,
            &Clock,
            &principal(f.member),
            ideapot_wire::agreement::AgreementCommandWire {
                command_id: f.ids.next_uuid(),
                topic_id: f.topic,
                action: ideapot_wire::agreement::AgreementActionWire::ProposeDecision {
                    topic_version: version,
                    wording: "Proceed with pilot".into(),
                    conditions: String::new(),
                    uncertainty: String::new(),
                    premises: Vec::new(),
                },
            },
        )
        .await
        .unwrap();
        let alignment = f.alignment_action(f.topic, q).await;
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move {
            if revision_first {
                writer
                    .retry(writer.owner, writer.request(revision(material, 1)))
                    .await
            } else {
                writer.understand(writer.topic, alignment).await
            }
        });
        hold.wait_held().await;
        if revision_first {
            f.understand(f.topic, f.alignment_action(f.topic, q).await)
                .await
                .unwrap();
        } else {
            f.execute(revision(material, 1)).await;
        }
        let count = f.store.event_count();
        hold.release();
        if revision_first {
            pending.await.unwrap().unwrap();
            let view = f.understanding().read(f.member, f.topic).await.unwrap();
            assert_eq!(view.topic_version, version + 1);
            assert_eq!(view.my_checks[0].topic_version, version);
            assert!(view.my_checks[0].invalidation.is_none());
            let agree = ideapot_application::services::agreement::handle_agreement(
                f.store.as_ref(),
                f.store.clone(),
                f.store.clone(),
                &f.ids,
                &Clock,
                &principal(f.member),
                ideapot_wire::agreement::AgreementCommandWire {
                    command_id: f.ids.next_uuid(),
                    topic_id: f.topic,
                    action: ideapot_wire::agreement::AgreementActionWire::RecordDecisionStatement {
                        topic_version: version + 1,
                        wording_version: 1,
                        position: "Agree".into(),
                        reason: "Old understanding must not count".into(),
                        audience: "Holder".into(),
                    },
                },
            )
            .await;
            assert!(matches!(agree, Err(WorkbenchError::Invalid(_))));
            assert_eq!(f.store.event_count(), count + 2);
        } else {
            assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
            assert_eq!(f.store.event_count(), count);
        }
    }
}

#[tokio::test]
async fn revision_first_rejects_old_topic_statements_and_write_first_preserves_history() {
    use ideapot_application::services::agreement::{handle_agreement, TopicAgreementService};
    use ideapot_wire::agreement::{AgreementActionWire, AgreementCommandWire};
    for write_first in [false, true] {
        let f = Arc::new(Fixture::new().await);
        let material = f.material("Topic members").await;
        handle_membership(
            f.store.as_ref(),
            f.store.clone(),
            &f.ids,
            &Clock,
            &principal(f.owner),
            MembershipRequest {
                command_id: f.ids.next_uuid(),
                topic_id: f.topic,
                member_id: f.member,
                action: MembershipAction::Relate {
                    reason: "Related reviewer".into(),
                },
            },
        )
        .await
        .unwrap();
        let version = f
            .understanding()
            .read(f.member, f.topic)
            .await
            .unwrap()
            .topic_version;
        let propose = AgreementCommandWire {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            action: AgreementActionWire::ProposeDecision {
                topic_version: version,
                wording: "Pilot".into(),
                conditions: String::new(),
                uncertainty: String::new(),
                premises: Vec::new(),
            },
        };
        handle_agreement(
            f.store.as_ref(),
            f.store.clone(),
            f.store.clone(),
            &f.ids,
            &Clock,
            &principal(f.member),
            propose,
        )
        .await
        .unwrap();
        let request = AgreementCommandWire {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            action: AgreementActionWire::RecordDecisionStatement {
                topic_version: version,
                wording_version: 1,
                position: "Hold".into(),
                reason: "Need more evidence".into(),
                audience: "RelatedMembers".into(),
            },
        };
        if write_first {
            handle_agreement(
                f.store.as_ref(),
                f.store.clone(),
                f.store.clone(),
                &f.ids,
                &Clock,
                &principal(f.member),
                request,
            )
            .await
            .unwrap();
            f.execute(revision(material, 1)).await;
            let service = TopicAgreementService::new(
                f.store.clone(),
                f.store.clone(),
                f.store.clone(),
                Arc::new(Clock),
            );
            let view = service.read(f.member, f.topic).await.unwrap();
            assert_eq!(view.consensus.hold, 0);
            assert_eq!(view.history[0].topic_version, version);
            assert!(view.context_change.is_some());
        } else {
            let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
            let writer = f.clone();
            let pending = tokio::spawn(async move {
                handle_agreement(
                    writer.store.as_ref(),
                    writer.store.clone(),
                    writer.store.clone(),
                    &writer.ids,
                    &Clock,
                    &principal(writer.member),
                    request,
                )
                .await
            });
            hold.wait_held().await;
            f.execute(revision(material, 1)).await;
            let count = f.store.event_count();
            hold.release();
            assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
            assert_eq!(f.store.event_count(), count);
        }
    }
}

struct ContentSpy {
    store: Arc<MemoryCommitPort>,
    reads: Mutex<Vec<ContentRef>>,
}
#[async_trait]
impl ContentStorePort for ContentSpy {
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.reads.lock().push(reference.clone());
        self.store.get(reference).await
    }
}

#[tokio::test]
async fn inaccessible_material_history_is_not_read_or_serialized() {
    let f = Fixture::new().await;
    let private = f.material("Only me").await;
    let public = f.material("Topic members").await;
    f.execute(revision(public, 1)).await;
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let private_refs: Vec<_> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(e) if e.material_id == private => {
                Some(vec![e.title.clone(), e.body.clone()])
            }
            _ => None,
        })
        .flatten()
        .collect();
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(Vec::new()),
    });
    let service = TopicWorkbenchService::new(
        f.store.clone(),
        f.store.clone(),
        spy.clone(),
        Arc::new(Clock),
    );
    let view = service.read(f.member, f.topic).await.unwrap();
    assert_eq!(view.materials.len(), 1);
    assert_eq!(view.materials[0].material_id, public);
    assert_eq!(
        service.material(f.member, f.topic, private, Some(1)).await,
        Err(WorkbenchError::NotFound)
    );
    assert!(spy
        .reads
        .lock()
        .iter()
        .all(|reference| !private_refs.contains(reference)));
}

fn withdrawal(material_id: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::WithdrawMaterial {
        material_id,
        reason: "The original was withdrawn".into(),
    }
}
fn access_loss(material_id: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::ReportMaterialAccessLost {
        material_id,
        reason: "Original location is gone".into(),
    }
}

#[tokio::test]
async fn withdrawal_and_access_loss_react_atomically_with_source_causation() {
    for lost in [false, true] {
        let f = Fixture::new().await;
        let material = f.material("Topic members").await;
        let cited = f
            .execute(claim(vec![MaterialCitationWire {
                material_id: material,
                version: 1,
            }]))
            .await
            .target_id;
        let independent = f.execute(claim(vec![])).await.target_id;
        let q = f.question(f.topic).await;
        f.understand(f.topic, f.alignment_action(f.topic, q).await)
            .await
            .unwrap();
        let other = handle_open_topic(
            f.store.as_ref(),
            &f.ids,
            &Clock,
            &principal(f.owner),
            OpenTopicRequest {
                command_id: f.ids.next_uuid(),
                title: "Unrelated topic".into(),
                purpose: "Unchanged".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        f.admit(other).await;
        let other_question = f.question(other).await;
        f.understand(other, f.alignment_action(other, other_question).await)
            .await
            .unwrap();
        let other_before = f.understanding().read(f.member, other).await.unwrap();
        let before = f.workbench().read(f.member, f.topic).await.unwrap();
        let request = f.request(if lost {
            access_loss(material)
        } else {
            withdrawal(material)
        });
        let actor = if lost { f.member } else { f.owner };
        let count = f.store.event_count();
        let first = f.retry(actor, request.clone()).await.unwrap();
        assert_eq!(f.store.event_count(), count + 3);
        assert_eq!(f.retry(actor, request).await.unwrap(), first);
        assert_eq!(f.store.event_count(), count + 3);
        let view = f.workbench().read(f.member, f.topic).await.unwrap();
        assert_eq!(
            f.understanding().read(f.member, other).await.unwrap(),
            other_before
        );
        assert_eq!(view.topic_version, before.topic_version + 1);
        assert!(view.materials[0].excluded);
        assert_eq!(
            view.claims
                .iter()
                .find(|c| c.claim_id == cited)
                .unwrap()
                .evidence_unavailable_count,
            1
        );
        assert_eq!(
            view.claims.iter().find(|c| c.claim_id == independent),
            before.claims.iter().find(|c| c.claim_id == independent)
        );
        assert_eq!(
            view.claims
                .iter()
                .find(|c| c.claim_id == cited)
                .unwrap()
                .state,
            "Uncertainty"
        );
        let understanding = f.understanding().read(f.member, f.topic).await.unwrap();
        assert_eq!(
            understanding.my_checks[0].invalidation_reasons,
            vec![format!(
                "No longer current: “Pilot prep meeting memo” {} at Topic v{}. Reason: {}.",
                if lost {
                    "has an unavailable original location"
                } else {
                    "was withdrawn"
                },
                understanding.topic_version,
                if lost {
                    "Original location is gone"
                } else {
                    "The original was withdrawn"
                },
            )]
        );
        let invalidation = understanding.my_checks[0].invalidation.as_ref().unwrap();
        assert_eq!(invalidation.version, 1);
        assert_eq!(
            invalidation.cause.as_ref().unwrap().kind,
            if lost {
                "MaterialAccessLost"
            } else {
                "MaterialWithdrawn"
            }
        );
        let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
        let source = snapshot
            .events
            .iter()
            .find(|e| {
                matches!(
                    &e.event,
                    DomainEvent::MaterialWithdrawn(_) | DomainEvent::MaterialAccessLost(_)
                )
            })
            .unwrap();
        for record in snapshot.events.iter().filter(|e| {
            matches!(
                &e.event,
                DomainEvent::TopicContextAdvanced(_) | DomainEvent::AlignmentInvalidated(_)
            )
        }) {
            assert_eq!(record.header.causation_id, source.header.event_id);
        }
        assert_eq!(
            invalidation.cause.as_ref().unwrap().event_id,
            source.header.event_id
        );
        for action in [
            claim(vec![MaterialCitationWire {
                material_id: material,
                version: 1,
            }]),
            WorkbenchActionWire::ReviewClaim {
                claim_id: cited,
                version: 1,
                condition: None,
                state: "Uncertainty".into(),
                evidence: vec![MaterialCitationWire {
                    material_id: material,
                    version: 1,
                }],
                result: "Cannot reuse withdrawn evidence".into(),
                interprets: None,
            },
        ] {
            assert_eq!(
                f.retry(f.owner, f.request(action)).await,
                Err(WorkbenchError::Invalid(
                    "Withdrawn or unavailable material cannot be cited as evidence".into()
                ))
            );
        }
        if lost {
            assert_eq!(
                f.retry(f.member, f.request(access_loss(material))).await,
                Err(WorkbenchError::Invalid(
                    "You have already reported original location access loss".into()
                ))
            );
            f.execute(access_loss(material)).await; // another reporter is permitted
        } else {
            assert!(matches!(
                f.retry(f.owner, f.request(revision(material, 1))).await,
                Err(WorkbenchError::Invalid(_))
            ));
            assert!(matches!(
                f.retry(f.owner, f.request(withdrawal(material))).await,
                Err(WorkbenchError::Invalid(_))
            ));
        }
    }
}

#[tokio::test]
async fn private_availability_changes_preserve_topic_and_only_mark_visible_citing_claims() {
    for lost in [false, true] {
        let f = Fixture::new().await;
        let material = f.material("Only me").await;
        let cited = f
            .execute(claim(vec![MaterialCitationWire {
                material_id: material,
                version: 1,
            }]))
            .await
            .target_id;
        let q = f.question(f.topic).await;
        f.understand(f.topic, f.alignment_action(f.topic, q).await)
            .await
            .unwrap();
        let before = f.workbench().read(f.member, f.topic).await.unwrap();
        let checks = f.understanding().read(f.member, f.topic).await.unwrap();
        assert_eq!(before.inaccessible_evidence_count, 1);
        for action in [withdrawal(material), access_loss(material)] {
            assert_eq!(
                f.retry(f.member, f.request(action)).await,
                Err(WorkbenchError::NotFound)
            );
        }
        let count = f.store.event_count();
        f.execute(if lost {
            access_loss(material)
        } else {
            withdrawal(material)
        })
        .await;
        assert_eq!(f.store.event_count(), count + 1);
        let owner = f.workbench().read(f.owner, f.topic).await.unwrap();
        assert_eq!(owner.topic_version, before.topic_version);
        assert_eq!(
            owner
                .claims
                .iter()
                .find(|c| c.claim_id == cited)
                .unwrap()
                .evidence_unavailable_count,
            1
        );
        assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), before);
        assert_eq!(
            f.understanding().read(f.member, f.topic).await.unwrap(),
            checks
        );
        let encoded = serde_json::to_string(&before).unwrap();
        assert!(!encoded.contains("Pilot prep meeting memo"));
        assert!(!encoded.contains(&material.to_string()));
        assert!(encoded.contains("a limit of independent review, not a rebuttal"));
    }
}

#[tokio::test]
async fn withdrawal_requires_registrant_and_nonblank_reason_without_committing() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let count = f.store.event_count();
    assert_eq!(
        f.retry(f.member, f.request(withdrawal(material))).await,
        Err(WorkbenchError::Invalid(
            "Only the registrant can withdraw this material".into()
        ))
    );
    for action in [
        WorkbenchActionWire::WithdrawMaterial {
            material_id: material,
            reason: " ".into(),
        },
        WorkbenchActionWire::ReportMaterialAccessLost {
            material_id: material,
            reason: " ".into(),
        },
    ] {
        assert_eq!(
            f.retry(f.owner, f.request(action)).await,
            Err(WorkbenchError::Invalid("A reason is required".into()))
        );
    }
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn each_commit_stage_rolls_back_withdrawal_and_access_loss_then_retry_replays() {
    for lost in [false, true] {
        for stage in [
            CommitStage::ContentWrite,
            CommitStage::AfterFirstEvent,
            CommitStage::IdempotencyRecord,
            CommitStage::TransactionCommit,
        ] {
            let f = Fixture::new().await;
            let material = f.material("Topic members").await;
            let q = f.question(f.topic).await;
            f.understand(f.topic, f.alignment_action(f.topic, q).await)
                .await
                .unwrap();
            let before = f.workbench().read(f.member, f.topic).await.unwrap();
            let checks = f.understanding().read(f.member, f.topic).await.unwrap();
            let count = f.store.event_count();
            let request = f.request(if lost {
                access_loss(material)
            } else {
                withdrawal(material)
            });
            f.store.fail_next_commit_at(stage);
            assert_eq!(
                f.retry(f.owner, request.clone()).await,
                Err(WorkbenchError::Unavailable)
            );
            assert_eq!(f.store.event_count(), count);
            assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), before);
            assert_eq!(
                f.understanding().read(f.member, f.topic).await.unwrap(),
                checks
            );
            let first = f.retry(f.owner, request.clone()).await.unwrap();
            assert_eq!(f.retry(f.owner, request).await.unwrap(), first);
            assert_eq!(f.store.event_count(), count + 3);
        }
    }
}

#[tokio::test]
async fn withdrawal_races_with_alignment_and_new_evidence_conflict_without_partial_commit() {
    for alignment_race in [false, true] {
        for withdrawal_first in [false, true] {
            let f = Arc::new(Fixture::new().await);
            let material = f.material("Topic members").await;
            let q = f.question(f.topic).await;
            let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
            let writer = f.clone();
            let pending = tokio::spawn(async move {
                if withdrawal_first {
                    writer
                        .retry(writer.owner, writer.request(withdrawal(material)))
                        .await
                } else if alignment_race {
                    writer
                        .understand(writer.topic, writer.alignment_action(writer.topic, q).await)
                        .await
                } else {
                    writer
                        .retry(
                            writer.owner,
                            writer.request(claim(vec![MaterialCitationWire {
                                material_id: material,
                                version: 1,
                            }])),
                        )
                        .await
                }
            });
            hold.wait_held().await;
            if withdrawal_first {
                if alignment_race {
                    f.understand(f.topic, f.alignment_action(f.topic, q).await)
                        .await
                        .unwrap();
                } else {
                    f.execute(claim(vec![MaterialCitationWire {
                        material_id: material,
                        version: 1,
                    }]))
                    .await;
                }
            } else {
                f.execute(withdrawal(material)).await;
            }
            let count = f.store.event_count();
            hold.release();
            assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
            assert_eq!(f.store.event_count(), count);
        }
    }
}

#[tokio::test]
async fn private_revisions_only_mark_registrants_current_citations_and_preserve_other_views() {
    let f = Fixture::new().await;
    let material = f.material("Only me").await;
    let evidence = vec![MaterialCitationWire {
        material_id: material,
        version: 1,
    }];
    let own_claim = f.execute(claim(evidence.clone())).await.target_id;
    let unrelated = f.execute(claim(vec![])).await.target_id;
    let share = f.share(material).await;
    let other_claim = f
        .retry(f.member, f.request(claim(evidence)))
        .await
        .unwrap()
        .target_id;
    f.stop_share(share).await;
    let question = f.question(f.topic).await;
    f.understand(f.topic, f.alignment_action(f.topic, question).await)
        .await
        .unwrap();
    let before = f.workbench().read(f.member, f.topic).await.unwrap();
    let before_bytes = serde_json::to_vec(&before).unwrap();
    let checks = f.understanding().read(f.member, f.topic).await.unwrap();
    assert!(
        f.workbench()
            .read(f.owner, f.topic)
            .await
            .unwrap()
            .materials[0]
            .can_revise
    );
    assert_eq!(
        f.retry(f.member, f.request(revision(material, 1))).await,
        Err(WorkbenchError::NotFound)
    );
    for version in [1, 2] {
        let count = f.store.event_count();
        f.execute(revision(material, version)).await;
        assert_eq!(f.store.event_count(), count + 1);
        let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
        let source = snapshot.events.last().unwrap();
        assert!(
            matches!(&source.event, DomainEvent::MaterialRevised(event) if event.version == version + 1)
        );
        let owner = f.workbench().read(f.owner, f.topic).await.unwrap();
        assert_eq!(owner.topic_version, before.topic_version);
        let source_material = owner
            .materials
            .iter()
            .find(|m| m.material_id == material)
            .unwrap();
        assert_eq!(source_material.version, version + 1);
        assert_eq!(
            source_material.versions.len(),
            usize::try_from(version + 1).unwrap()
        );
        assert_eq!(
            source_material.versions.last().unwrap().reason,
            Some(format!("Evidence correction {}", version + 1))
        );
        for claim_id in [own_claim, other_claim] {
            let card = owner
                .claims
                .iter()
                .find(|c| c.claim_id == claim_id)
                .unwrap();
            assert_eq!(card.state, "Uncertainty");
            assert_eq!(card.version, 1);
            assert_eq!(card.private_material_revisions.len(), 1);
            let impact = &card.private_material_revisions[0];
            assert_eq!(impact.previous_version, 1);
            assert_eq!(impact.current_version, version + 1);
            assert_eq!(impact.cause.event_id, source.header.event_id);
            assert_eq!(impact.cause.kind, "MaterialRevised");
            assert_eq!(
                impact.cause.target,
                ChangeTargetWire::Material { id: material }
            );
        }
        assert!(owner
            .claims
            .iter()
            .find(|c| c.claim_id == unrelated)
            .unwrap()
            .private_material_revisions
            .is_empty());
        assert_eq!(
            serde_json::to_vec(&f.workbench().read(f.member, f.topic).await.unwrap()).unwrap(),
            before_bytes
        );
        assert_eq!(
            f.understanding().read(f.member, f.topic).await.unwrap(),
            checks
        );
    }
    f.execute(WorkbenchActionWire::ReviewClaim {
        claim_id: own_claim,
        version: 1,
        state: "Uncertainty".into(),
        evidence: vec![MaterialCitationWire {
            material_id: material,
            version: 3,
        }],
        result: "Reviewed current private version".into(),
        condition: None,
        interprets: None,
    })
    .await;
    let owner = f.workbench().read(f.owner, f.topic).await.unwrap();
    assert!(owner
        .claims
        .iter()
        .find(|c| c.claim_id == own_claim)
        .unwrap()
        .private_material_revisions
        .is_empty());
    assert_eq!(
        owner
            .claims
            .iter()
            .find(|c| c.claim_id == other_claim)
            .unwrap()
            .private_material_revisions
            .len(),
        1
    );
}

#[tokio::test]
async fn private_revision_refuses_every_active_direct_share_and_succeeds_after_all_stop() {
    let f = Fixture::new().await;
    let material = f.material("Only me").await;
    let first_share = f.share(material).await;
    let second_share = f.share(material).await;
    for stopped in [None, Some(first_share)] {
        if let Some(share_id) = stopped {
            f.stop_share(share_id).await;
        }
        let owner = f.workbench().read(f.owner, f.topic).await.unwrap();
        let member = f.workbench().read(f.member, f.topic).await.unwrap();
        let count = f.store.event_count();
        assert_eq!(
            f.retry(f.owner, f.request(revision(material, 1))).await,
            Err(WorkbenchError::Invalid(
                "Stop sharing this material before revising it".into()
            ))
        );
        assert_eq!(f.store.event_count(), count);
        assert_eq!(f.workbench().read(f.owner, f.topic).await.unwrap(), owner);
        assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), member);
        assert!(
            matches!(f.retry(f.member, f.request(revision(material, 1))).await, Err(WorkbenchError::Invalid(message)) if !message.contains("Stop sharing"))
        );
    }
    f.stop_share(second_share).await;
    f.execute(revision(material, 1)).await;
    assert_eq!(
        f.workbench()
            .read(f.owner, f.topic)
            .await
            .unwrap()
            .materials[0]
            .version,
        2
    );
    assert!(f
        .workbench()
        .read(f.member, f.topic)
        .await
        .unwrap()
        .materials
        .is_empty());
}

#[tokio::test]
async fn private_revision_share_race_conflicts_atomically_then_same_command_can_retry() {
    let f = Arc::new(Fixture::new().await);
    let material = f.material("Only me").await;
    let request = f.request(revision(material, 1));
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.retry(writer.owner, pending_request).await });
    hold.wait_held().await;
    let share = f.share(material).await;
    let count = f.store.event_count();
    let owner = f.workbench().read(f.owner, f.topic).await.unwrap();
    let member = f.workbench().read(f.member, f.topic).await.unwrap();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.workbench().read(f.owner, f.topic).await.unwrap(), owner);
    assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), member);
    f.stop_share(share).await;
    let receipt = f.retry(f.owner, request.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.retry(f.owner, request).await.unwrap(), receipt);
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn private_revision_failures_rollback_content_and_source_then_retry_replays_once() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        let material = f.material("Only me").await;
        let owner = f.workbench().read(f.owner, f.topic).await.unwrap();
        let member = f.workbench().read(f.member, f.topic).await.unwrap();
        let count = f.store.event_count();
        let request = f.request(revision(material, 1));
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.retry(f.owner, request.clone()).await,
            Err(WorkbenchError::Unavailable)
        );
        assert_eq!(f.store.event_count(), count);
        assert_eq!(f.workbench().read(f.owner, f.topic).await.unwrap(), owner);
        assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), member);
        let receipt = f.retry(f.owner, request.clone()).await.unwrap();
        assert_eq!(f.retry(f.owner, request).await.unwrap(), receipt);
        assert_eq!(f.store.event_count(), count + 1);
        assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), member);
    }
}

async fn propose_invariant(f: &Fixture) -> Uuid {
    f.execute(WorkbenchActionWire::ProposeInvariant {
        statement: "Keep the original constraint".into(),
        source: "Original source".into(),
        applicability: "All pilot runs".into(),
    })
    .await
    .target_id
}

fn invariant_revision(invariant_id: Uuid, version: u64) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseInvariant {
        invariant_id,
        version,
        statement: "Use the revised constraint".into(),
        source: "Reviewed source".into(),
        applicability: "Pilot runs after review".into(),
        reason: format!("Constraint review {version}"),
    }
}

#[tokio::test]
async fn invariant_revision_advances_once_invalidates_only_current_checks_and_retains_history() {
    use ideapot_domain::cause::{ChangeCauseKind, ChangeTarget};
    let f = Fixture::new().await;
    let invariant = propose_invariant(&f).await;
    let question = f.question(f.topic).await;
    let obsolete = f
        .understand(f.topic, f.alignment_action(f.topic, question).await)
        .await
        .unwrap()
        .target_id;
    f.question(f.topic).await;
    let current = f
        .understand(f.topic, f.alignment_action(f.topic, question).await)
        .await
        .unwrap()
        .target_id;
    let topic_b = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &Clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Unrelated invariant topic".into(),
            purpose: "Independent context".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    f.admit(topic_b).await;
    let question_b = f.question(topic_b).await;
    f.understand(topic_b, f.alignment_action(topic_b, question_b).await)
        .await
        .unwrap();
    let before_b = f.understanding().read(f.member, topic_b).await.unwrap();
    let before = f.workbench().read(f.member, f.topic).await.unwrap();
    let count = f.store.event_count();
    let request = f.request(invariant_revision(invariant, 1));
    let receipt = f.retry(f.owner, request.clone()).await.unwrap();
    assert_eq!(f.retry(f.owner, request).await.unwrap(), receipt);
    assert_eq!(receipt.target_id, invariant);
    assert_eq!(f.store.event_count(), count + 2);
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let revision = snapshot
        .events
        .iter()
        .rev()
        .find(|record| {
            matches!(&record.event, DomainEvent::TopicInvariantRevised(event)
            if event.invariant_id == invariant)
        })
        .unwrap();
    let invalidation = snapshot
        .events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::AlignmentInvalidated(event) if event.alignment_id == current => {
                Some((record, event))
            }
            _ => None,
        })
        .unwrap();
    let cause = invalidation.1.cause.as_ref().unwrap();
    assert_eq!(cause.kind, ChangeCauseKind::InvariantRevised);
    assert_eq!(cause.target, ChangeTarget::Invariant { id: invariant });
    assert_eq!(cause.event_id, revision.header.event_id);
    assert_eq!(invalidation.0.header.causation_id, revision.header.event_id);
    assert_eq!(invalidation.1.topic_version, before.topic_version + 1);
    assert!(invalidation.1.material_id.is_none());
    assert!(invalidation.1.material_version.is_none());
    assert!(!snapshot
        .events
        .iter()
        .any(|record| { matches!(&record.event, DomainEvent::TopicContextAdvanced(_)) }));
    assert!(!snapshot.events.iter().any(|record| {
        matches!(&record.event, DomainEvent::AlignmentInvalidated(event)
            if event.alignment_id == obsolete)
    }));
    let after = f.workbench().read(f.member, f.topic).await.unwrap();
    assert_eq!(after.topic_version, before.topic_version + 1);
    let history = &after.invariants[0].history;
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].version, 1);
    assert_eq!(history[0].statement, "Keep the original constraint");
    assert_eq!(history[0].source, "Original source");
    assert_eq!(history[0].applicability, "All pilot runs");
    assert_eq!(history[0].reason, None);
    assert_eq!(history[0].changed_by, "junho");
    assert_eq!(history[1].version, 2);
    assert_eq!(history[1].statement, "Use the revised constraint");
    assert_eq!(history[1].source, "Reviewed source");
    assert_eq!(history[1].applicability, "Pilot runs after review");
    assert_eq!(history[1].reason.as_deref(), Some("Constraint review 1"));
    assert_eq!(history[1].changed_by, "junho");
    assert_eq!(history[1].changed_at_micros, revision.header.recorded_at);
    assert_eq!(
        f.understanding().read(f.member, topic_b).await.unwrap(),
        before_b
    );
    assert!(f
        .understanding()
        .read(f.owner, f.topic)
        .await
        .unwrap()
        .my_checks
        .is_empty());
    // Textually identical submissions remain real revisions, but old checks are not invalidated twice.
    let count = f.store.event_count();
    f.execute(invariant_revision(invariant, 2)).await;
    assert_eq!(f.store.event_count(), count + 1);
    let history = f
        .workbench()
        .read(f.member, f.topic)
        .await
        .unwrap()
        .invariants
        .remove(0)
        .history;
    assert_eq!(history.len(), 3);
    assert_eq!(history[2].version, 3);
    assert_eq!(history[2].statement, history[1].statement);
    assert_eq!(history[2].reason.as_deref(), Some("Constraint review 2"));
}

#[tokio::test]
async fn invariant_revision_rolls_back_every_stage_and_replays_only_the_committed_batch() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        let invariant = propose_invariant(&f).await;
        let q = f.question(f.topic).await;
        f.understand(f.topic, f.alignment_action(f.topic, q).await)
            .await
            .unwrap();
        let before = f.workbench().read(f.member, f.topic).await.unwrap();
        let checks = f.understanding().read(f.member, f.topic).await.unwrap();
        let count = f.store.event_count();
        let request = f.request(invariant_revision(invariant, 1));
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.retry(f.owner, request.clone()).await,
            Err(WorkbenchError::Unavailable)
        );
        assert_eq!(f.store.event_count(), count);
        assert_eq!(f.workbench().read(f.member, f.topic).await.unwrap(), before);
        assert_eq!(
            f.understanding().read(f.member, f.topic).await.unwrap(),
            checks
        );
        let receipt = f.retry(f.owner, request.clone()).await.unwrap();
        assert_eq!(f.retry(f.owner, request).await.unwrap(), receipt);
        assert_eq!(f.store.event_count(), count + 2);
    }
}

#[tokio::test]
async fn invariant_revision_and_alignment_races_conflict_in_both_orders() {
    for revision_first in [false, true] {
        let f = Arc::new(Fixture::new().await);
        let invariant = propose_invariant(&f).await;
        let q = f.question(f.topic).await;
        let alignment = f.alignment_action(f.topic, q).await;
        let request = f.request(invariant_revision(invariant, 1));
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move {
            if revision_first {
                writer.retry(writer.owner, request).await
            } else {
                writer.understand(writer.topic, alignment).await
            }
        });
        hold.wait_held().await;
        if revision_first {
            f.understand(f.topic, f.alignment_action(f.topic, q).await)
                .await
                .unwrap();
        } else {
            f.execute(invariant_revision(invariant, 1)).await;
        }
        let count = f.store.event_count();
        hold.release();
        assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
        assert_eq!(f.store.event_count(), count);
    }
}

#[tokio::test]
async fn invariant_revision_rejects_missing_stale_empty_and_nonmember_commands_atomically() {
    let f = Fixture::new().await;
    let invariant = propose_invariant(&f).await;
    let count = f.store.event_count();
    assert_eq!(
        f.retry(
            f.owner,
            f.request(invariant_revision(Uuid::from_u128(999999), 1))
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        f.retry(f.owner, f.request(invariant_revision(invariant, 2)))
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        f.retry(
            Uuid::from_u128(404),
            f.request(invariant_revision(invariant, 1))
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    for field in 0..4 {
        let mut action = invariant_revision(invariant, 1);
        if let WorkbenchActionWire::ReviseInvariant {
            statement,
            source,
            applicability,
            reason,
            ..
        } = &mut action
        {
            *match field {
                0 => statement,
                1 => source,
                2 => applicability,
                _ => reason,
            } = " \n ".into();
        }
        assert!(matches!(
            f.retry(f.owner, f.request(action)).await,
            Err(WorkbenchError::Invalid(_))
        ));
    }
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        f.workbench()
            .read(f.member, f.topic)
            .await
            .unwrap()
            .invariants[0]
            .history
            .len(),
        1
    );
}
