// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Version-pinned agreement, explicit consensus, and authorization-first reason reads.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use ideapot_application::{
    ports::realtime::EventScope,
    services::{
        access::NotificationDecision as N,
        agreement::{handle_agreement, TopicAgreementService},
        understanding::{handle_understanding, UnderstandingReads},
    },
    testkit::{commit_memory::MemoryCommitPort, conformance::persistence::CommitStage},
    *,
};
use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader};
use ideapot_wire::{agreement::*, understanding::*, workbench::WorkbenchResultWire};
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
    ids: Arc<Ids>,
    owner: Uuid,
    member: Uuid,
    observer: Uuid,
    topic: Uuid,
}
impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = Arc::new(Ids(AtomicU64::new(1)));
        let owner = Uuid::from_u128(1);
        let member = Uuid::from_u128(2);
        let observer = Uuid::from_u128(3);
        for (id, name) in [(owner, "junho"), (member, "jimin"), (observer, "minseo")] {
            store.set_handle(id, name);
        }
        let topic = handle_open_topic(
            store.as_ref(),
            ids.as_ref(),
            &Clock,
            &principal(owner),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Agreement topic".into(),
                purpose: "Explicit decisions".into(),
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
            observer,
            topic,
        };
        f.membership(member, MembershipAction::Admit).await;
        f.membership(observer, MembershipAction::Admit).await;
        f.membership(
            owner,
            MembershipAction::Relate {
                reason: "Product perspective".into(),
            },
        )
        .await;
        f.membership(
            member,
            MembershipAction::Relate {
                reason: "Delivery perspective".into(),
            },
        )
        .await;
        f
    }
    async fn membership(&self, member_id: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            self.ids.as_ref(),
            &Clock,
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
    fn service(&self) -> TopicAgreementService {
        TopicAgreementService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(Clock),
        )
    }
    async fn view(&self) -> TopicAgreementWire {
        self.service().read(self.owner, self.topic).await.unwrap()
    }
    async fn version(&self) -> u64 {
        self.view().await.topic_version
    }
    fn request(&self, action: AgreementActionWire) -> AgreementCommandWire {
        AgreementCommandWire {
            command_id: self.ids.next_uuid(),
            topic_id: self.topic,
            action,
        }
    }
    async fn retry(
        &self,
        who: Uuid,
        request: AgreementCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            self.ids.as_ref(),
            &Clock,
            &principal(who),
            request,
        )
        .await
    }
    async fn execute(
        &self,
        who: Uuid,
        action: AgreementActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.retry(who, self.request(action)).await
    }
    async fn understanding(
        &self,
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
            self.ids.as_ref(),
            &Clock,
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
    async fn question(&self) -> Uuid {
        self.understanding(
            self.owner,
            UnderstandingActionWire::PoseKeyQuestion {
                question: "What does this decision mean?".into(),
            },
        )
        .await
        .target_id
    }
    async fn align(&self, who: Uuid, question_id: Uuid, held: bool) {
        self.understanding(
            who,
            UnderstandingActionWire::RecordAlignment {
                topic_version: self.version().await,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id,
                    answer: "SECRET_ALIGNMENT_ANSWER".into(),
                    meaning_unclear: held,
                }],
                reason: "SECRET_ALIGNMENT_REASON".into(),
                personal: None,
            },
        )
        .await;
    }
    async fn propose(&self) {
        self.execute(self.owner, propose(self.version().await))
            .await
            .unwrap();
    }
    async fn workbench(&self, action: ideapot_wire::workbench::WorkbenchActionWire) -> Uuid {
        ideapot_application::services::workbench::handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: self.ids.as_ref(),
                clock: &Clock,
            },
            &principal(self.owner),
            ideapot_wire::workbench::WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .unwrap()
        .target_id
    }
    async fn material(&self) -> Uuid {
        self.workbench(
            ideapot_wire::workbench::WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: "Pilot memo".into(),
                body: "Original".into(),
                audience: "Topic members".into(),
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
    }
    async fn revise_material(&self, material_id: Uuid, version: u64) {
        self.workbench(
            ideapot_wire::workbench::WorkbenchActionWire::ReviseMaterial {
                material_id,
                version,
                filename: "memo.md".into(),
                body: "Revised".into(),
                reason: format!("Evidence revision {}", version + 1),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await;
    }
}
fn propose(topic_version: u64) -> AgreementActionWire {
    AgreementActionWire::ProposeDecision {
        topic_version,
        wording: "Ship the pilot".into(),
        conditions: "After review".into(),
        uncertainty: String::new(),
        premises: Vec::new(),
    }
}
fn revise(topic_version: u64, wording_version: u64) -> AgreementActionWire {
    AgreementActionWire::ReviseDecision {
        topic_version,
        wording_version,
        wording: "Ship the reviewed pilot".into(),
        conditions: String::new(),
        uncertainty: "Demand is unknown".into(),
        reason: "Clarify review requirement".into(),
        premises: Vec::new(),
    }
}
fn statement(
    topic_version: u64,
    wording_version: u64,
    position: &str,
    reason: &str,
    audience: &str,
) -> AgreementActionWire {
    AgreementActionWire::RecordDecisionStatement {
        topic_version,
        wording_version,
        position: position.into(),
        reason: reason.into(),
        audience: audience.into(),
    }
}

#[tokio::test]
async fn wording_is_shared_versioned_and_does_not_advance_the_topic_head() {
    let f = Fixture::new().await;
    let initial = f.view().await;
    assert!(initial.decision.is_none());
    assert_eq!(initial.consensus.outcome, "NotConsensus");
    assert_eq!(
        initial.consensus.block_reason.as_deref(),
        Some("NoDecision")
    );
    let version = initial.topic_version;
    f.propose().await;
    let first = f.view().await;
    assert_eq!(first.schema_version, 1);
    assert_eq!(first.topic_id, f.topic);
    assert_eq!(first.topic_version, version);
    assert_eq!(first.read_at_micros, 1_700_000_000_000_000);
    let decision = first.decision.unwrap();
    assert_eq!(decision.wording_version, 1);
    assert_eq!(decision.wording, "Ship the pilot");
    assert_eq!(decision.conditions.as_deref(), Some("After review"));
    assert_eq!(decision.uncertainty, None);
    assert_eq!(decision.recorded_by, "junho");
    assert_eq!(decision.recorded_at_micros, 1_700_000_000_000_000);
    assert!(decision.earlier_versions.is_empty());
    f.execute(
        f.member,
        statement(version, 1, "Hold", "Review first", "Holder"),
    )
    .await
    .unwrap();
    f.execute(f.member, revise(version, 1)).await.unwrap();
    for reader in [f.owner, f.member, f.observer] {
        let view = f.service().read(reader, f.topic).await.unwrap();
        assert_eq!(view.topic_version, version);
        let current = view.decision.unwrap();
        assert_eq!(current.wording_version, 2);
        assert_eq!(current.wording, "Ship the reviewed pilot");
        assert_eq!(current.conditions, None);
        assert_eq!(current.uncertainty.as_deref(), Some("Demand is unknown"));
        assert_eq!(
            current.revision_reason.as_deref(),
            Some("Clarify review requirement")
        );
        assert_eq!(current.earlier_versions.len(), 1);
        assert_eq!(current.earlier_versions[0].wording, "Ship the pilot");
        assert_eq!(view.consensus.not_stated, 2);
        assert_eq!(view.consensus.hold, 0);
        assert!(view.related_members.iter().all(|m| m.statement.is_none()));
        assert_eq!(view.history.len(), 1);
        assert_eq!(view.history[0].wording_version, 1);
    }
}

#[tokio::test]
async fn consensus_requires_every_related_members_latest_explicit_agreement() {
    let f = Fixture::new().await;
    f.membership(
        f.observer,
        MembershipAction::Relate {
            reason: "Consultant perspective".into(),
        },
    )
    .await;
    let question = f.question().await;
    let version = f.version().await;
    f.propose().await;
    f.align(f.member, question, false).await;
    f.execute(
        f.member,
        statement(version, 1, "Agree", "Ready", "RelatedMembers"),
    )
    .await
    .unwrap();
    f.execute(
        f.observer,
        statement(version, 1, "Hold", "Need time", "Holder"),
    )
    .await
    .unwrap();
    let partial = f.view().await;
    assert_eq!(
        (
            partial.consensus.related,
            partial.consensus.agree,
            partial.consensus.hold,
            partial.consensus.not_stated
        ),
        (3, 1, 1, 1)
    );
    assert_eq!(partial.consensus.outcome, "NotConsensus");
    assert_eq!(
        partial.consensus.block_reason.as_deref(),
        Some("AgreementMissing")
    );
    for who in [f.owner, f.observer] {
        f.align(who, question, false).await;
        f.execute(who, statement(version, 1, "Agree", "Ready too", "Holder"))
            .await
            .unwrap();
    }
    let agreed = f.view().await;
    assert_eq!(agreed.consensus.outcome, "Consensus");
    assert_eq!(agreed.consensus.block_reason, None);
    assert_eq!(agreed.consensus.agree, 3);
    assert_eq!(agreed.history.len(), 4);
    f.execute(
        f.owner,
        statement(version, 1, "Dissent", "Reconsider", "Holder"),
    )
    .await
    .unwrap();
    let changed = f.view().await;
    assert_eq!(changed.consensus.outcome, "NotConsensus");
    assert_eq!(
        (
            changed.consensus.agree,
            changed.consensus.dissent,
            changed.consensus.not_stated
        ),
        (2, 1, 0)
    );
    assert_eq!(changed.history.len(), 5);
    assert_eq!(changed.history[0].position, "Dissent");
    let before = f.store.event_count();
    assert_eq!(f.version().await, version);
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn a_single_related_members_agreement_is_not_consensus() {
    let f = Fixture::new().await;
    f.membership(f.member, MembershipAction::Remove).await;
    let question = f.question().await;
    f.align(f.owner, question, false).await;
    f.propose().await;
    f.execute(
        f.owner,
        statement(f.version().await, 1, "Agree", "Sole declaration", "Holder"),
    )
    .await
    .unwrap();
    let view = f.view().await;
    assert_eq!(view.consensus.agree, 1);
    assert_eq!(view.consensus.related, 1);
    assert_eq!(view.consensus.outcome, "NotConsensus");
    assert_eq!(
        view.consensus.block_reason.as_deref(),
        Some("TooFewRelatedMembers")
    );
}

#[tokio::test]
async fn agreeing_requires_current_aligned_understanding_but_dissent_and_hold_do_not() {
    let f = Fixture::new().await;
    let question = f.question().await;
    f.propose().await;
    for state in 0..3 {
        if state == 1 {
            f.align(f.owner, question, true).await;
        }
        if state == 2 {
            f.align(f.owner, question, false).await;
            f.question().await;
        }
        let version = f.version().await;
        let before = f.store.event_count();
        assert!(matches!(
            f.execute(
                f.owner,
                statement(version, 1, "Agree", "Not ready", "Holder")
            )
            .await,
            Err(WorkbenchError::Invalid(_))
        ));
        assert_eq!(f.store.event_count(), before);
        for position in ["Dissent", "Hold"] {
            f.execute(
                f.owner,
                statement(version, 1, position, "Explicit alternative", "Holder"),
            )
            .await
            .unwrap();
        }
    }
    let understanding =
        ideapot_application::services::understanding::TopicUnderstandingService::new(
            f.store.clone(),
            f.store.clone(),
            f.store.clone(),
            Arc::new(Clock),
            None,
        )
        .read(f.owner, f.topic)
        .await
        .unwrap();
    assert_eq!(understanding.my_checks.len(), 2);
    assert!(understanding.my_stances.is_empty());
}

#[tokio::test]
async fn missing_inputs_illegal_order_and_unrelated_writers_never_commit() {
    let f = Fixture::new().await;
    let version = f.version().await;
    let mut blank_wording = propose(version);
    if let AgreementActionWire::ProposeDecision { wording, .. } = &mut blank_wording {
        *wording = " \n\t ".into();
    }
    for action in [
        blank_wording,
        revise(version, 1),
        statement(version, 1, "Hold", "No decision", "Holder"),
    ] {
        let before = f.store.event_count();
        assert!(matches!(
            f.execute(f.owner, action).await,
            Err(WorkbenchError::Invalid(_))
        ));
        assert_eq!(f.store.event_count(), before);
    }
    let before = f.store.event_count();
    assert!(matches!(
        f.execute(f.observer, propose(version)).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.store.event_count(), before);
    f.propose().await;
    let before = f.store.event_count();
    assert_eq!(
        f.execute(f.owner, propose(version)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), before);
    let mut blank_revision = revise(version, 1);
    if let AgreementActionWire::ReviseDecision { reason, .. } = &mut blank_revision {
        *reason = " \t ".into();
    }
    let mut blank_revised_wording = revise(version, 1);
    if let AgreementActionWire::ReviseDecision { wording, .. } = &mut blank_revised_wording {
        *wording = " \n ".into();
    }
    for action in [
        blank_revision,
        blank_revised_wording,
        statement(version, 1, "Hold", " \n ", "Holder"),
        statement(version, 1, "", "Choose position", "Holder"),
        statement(version, 1, "Support", "Wrong position", "Holder"),
        statement(version, 1, "Hold", "Choose visibility", ""),
        statement(version, 1, "Hold", "Wrong visibility", "Public"),
    ] {
        let before = f.store.event_count();
        assert!(matches!(
            f.execute(f.owner, action).await,
            Err(WorkbenchError::Invalid(_))
        ));
        assert_eq!(f.store.event_count(), before);
    }
    for action in [
        revise(version, 1),
        statement(version, 1, "Dissent", "Not related", "Holder"),
    ] {
        let before = f.store.event_count();
        assert!(matches!(
            f.execute(f.observer, action).await,
            Err(WorkbenchError::Invalid(_))
        ));
        assert_eq!(f.store.event_count(), before);
    }
    assert!(
        !f.service()
            .read(f.observer, f.topic)
            .await
            .unwrap()
            .viewer_related
    );
}

#[tokio::test]
async fn stale_topic_and_wording_versions_conflict_without_writing() {
    let f = Fixture::new().await;
    let old_topic = f.version().await;
    f.question().await;
    let before = f.store.event_count();
    assert_eq!(
        f.execute(f.owner, propose(old_topic)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), before);
    f.propose().await;
    let version = f.version().await;
    f.execute(f.owner, revise(version, 1)).await.unwrap();
    for action in [
        revise(version, 1),
        statement(version, 1, "Hold", "Old wording", "Holder"),
        revise(old_topic, 2),
        statement(old_topic, 2, "Hold", "Old topic", "Holder"),
    ] {
        let before = f.store.event_count();
        assert_eq!(
            f.execute(f.owner, action).await,
            Err(WorkbenchError::Conflict)
        );
        assert_eq!(f.store.event_count(), before);
    }
}

struct ContentSpy {
    store: Arc<MemoryCommitPort>,
    reads: Mutex<Vec<Uuid>>,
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
        self.reads.lock().push(reference.content_id);
        self.store.get(reference).await
    }
}

#[tokio::test]
async fn unauthorized_reasons_and_other_members_alignment_are_never_read_or_serialized() {
    let f = Fixture::new().await;
    let question = f.question().await;
    f.align(f.owner, question, false).await;
    f.propose().await;
    let version = f.version().await;
    f.execute(
        f.owner,
        statement(version, 1, "Hold", "SECRET_PRIVATE_REASON", "Holder"),
    )
    .await
    .unwrap();
    f.execute(
        f.member,
        statement(
            version,
            1,
            "Dissent",
            "SECRET_RELATED_REASON",
            "RelatedMembers",
        ),
    )
    .await
    .unwrap();
    for reader in [f.owner, f.member, f.observer] {
        let denied: Vec<_> = f
            .store
            .events()
            .iter()
            .flat_map(|recorded| match &recorded.event {
                DomainEvent::DecisionStatementRecorded(event)
                    if (event.member == f.owner && reader != f.owner)
                        || (event.member == f.member && reader == f.observer) =>
                {
                    vec![event.reason.content_id]
                }
                DomainEvent::AlignmentRecorded(event) => {
                    let mut refs = vec![event.reason.content_id];
                    refs.extend(
                        event
                            .answers
                            .iter()
                            .filter_map(|answer| answer.answer.as_ref().map(|r| r.content_id)),
                    );
                    refs
                }
                _ => vec![],
            })
            .collect();
        let spy = Arc::new(ContentSpy {
            store: f.store.clone(),
            reads: Mutex::new(vec![]),
        });
        let view = TopicAgreementService::new(
            f.store.clone(),
            f.store.clone(),
            spy.clone(),
            Arc::new(Clock),
        )
        .read(reader, f.topic)
        .await
        .unwrap();
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains("SECRET_ALIGNMENT_ANSWER"));
        assert!(!json.contains("SECRET_ALIGNMENT_REASON"));
        assert_eq!(json.contains("SECRET_PRIVATE_REASON"), reader == f.owner);
        assert_eq!(json.contains("SECRET_RELATED_REASON"), reader != f.observer);
        assert_eq!(view.history.len(), 2);
        assert_eq!(view.related_members.len(), 2);
        for member in &view.related_members {
            assert!(!member.participation_reason.is_empty());
            if !member.is_viewer {
                assert_eq!(member.understanding, DecisionUnderstandingWire::NotVisible);
            }
        }
        assert!(!spy.reads.lock().is_empty());
        assert!(spy.reads.lock().iter().all(|id| !denied.contains(id)));
        for id in denied {
            assert!(!json.contains(&id.to_string()));
        }
        if reader == f.observer {
            assert!(view.history.iter().all(|entry| entry.reason.is_none()));
        }
    }
}

#[tokio::test]
async fn missing_denied_and_removed_topics_are_indistinguishable_and_do_not_read_content() {
    let f = Fixture::new().await;
    f.propose().await;
    let request = f.request(statement(f.version().await, 1, "Hold", "Private", "Holder"));
    f.retry(f.member, request.clone()).await.unwrap();
    f.membership(f.member, MembershipAction::Remove).await;
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(vec![]),
    });
    let service = TopicAgreementService::new(
        f.store.clone(),
        f.store.clone(),
        spy.clone(),
        Arc::new(Clock),
    );
    let before = f.store.event_count();
    assert_eq!(
        f.retry(f.member, request).await,
        Err(WorkbenchError::NotFound)
    );
    for reader in [f.member, Uuid::from_u128(99)] {
        for topic in [f.topic, Uuid::from_u128(999)] {
            assert_eq!(
                service.read(reader, topic).await,
                Err(WorkbenchError::NotFound)
            );
            for action in [
                propose(1),
                revise(1, 1),
                statement(1, 1, "Hold", "Denied", "Holder"),
            ] {
                let mut request = f.request(action);
                request.topic_id = topic;
                assert_eq!(
                    f.retry(reader, request).await,
                    Err(WorkbenchError::NotFound)
                );
                assert_eq!(f.store.event_count(), before);
            }
        }
    }
    assert!(spy.reads.lock().is_empty());
}

#[tokio::test]
async fn retries_preserve_receipts_after_context_changes_and_reject_changed_payloads() {
    for command in 0..3 {
        let f = Fixture::new().await;
        if command > 0 {
            f.propose().await;
        }
        let version = f.version().await;
        let action = match command {
            0 => propose(version),
            1 => revise(version, 1),
            _ => statement(version, 1, "Hold", "Retry reason", "Holder"),
        };
        let request = f.request(action);
        let before = f.store.event_count();
        let first = f.retry(f.member, request.clone()).await.unwrap();
        assert_eq!(f.store.event_count(), before + 1);
        f.question().await;
        assert_eq!(f.retry(f.member, request.clone()).await.unwrap(), first);
        assert_eq!(f.store.event_count(), before + 2);
        let mut changed = request;
        match &mut changed.action {
            AgreementActionWire::ProposeDecision { wording, .. } => wording.push_str(" changed"),
            AgreementActionWire::ReviseDecision { reason, .. }
            | AgreementActionWire::RecordDecisionStatement { reason, .. } => {
                reason.push_str(" changed")
            }
        }
        assert_eq!(
            f.retry(f.member, changed).await,
            Err(WorkbenchError::Conflict)
        );
        assert_eq!(f.store.event_count(), before + 2);
    }
}

#[tokio::test]
async fn failed_batches_are_atomic_and_retryable_for_each_command() {
    for command in 0..3 {
        for stage in [
            CommitStage::ContentWrite,
            CommitStage::AfterFirstEvent,
            CommitStage::IdempotencyRecord,
            CommitStage::TransactionCommit,
        ] {
            let f = Fixture::new().await;
            if command > 0 {
                f.propose().await;
            }
            let version = f.version().await;
            let action = match command {
                0 => propose(version),
                1 => revise(version, 1),
                _ => statement(version, 1, "Hold", "Atomic reason", "Holder"),
            };
            let request = f.request(action);
            let before = f.store.event_count();
            let view = f.view().await;
            f.store.fail_next_commit_at(stage);
            assert_eq!(
                f.retry(f.owner, request.clone()).await,
                Err(WorkbenchError::Unavailable)
            );
            assert_eq!(f.store.event_count(), before);
            assert_eq!(f.view().await, view);
            let receipt = f.retry(f.owner, request.clone()).await.unwrap();
            assert_eq!(f.retry(f.owner, request).await.unwrap(), receipt);
            assert_eq!(f.store.event_count(), before + 1);
        }
    }
}

#[tokio::test]
async fn concurrent_first_proposals_have_exactly_one_winner() {
    let f = Arc::new(Fixture::new().await);
    let version = f.version().await;
    let before = f.store.event_count();
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.execute(writer.owner, propose(version)).await });
    hold.wait_held().await;
    f.execute(f.member, propose(version)).await.unwrap();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), before + 1);
    assert_eq!(f.view().await.decision.unwrap().wording_version, 1);
}

#[tokio::test]
async fn concurrent_topic_membership_and_wording_changes_reject_whole_batches() {
    for command in 0..3 {
        for change in 0..3 {
            if command == 0 && change == 2 {
                continue;
            }
            let f = Arc::new(Fixture::new().await);
            if command > 0 {
                f.propose().await;
            }
            let version = f.version().await;
            let action = match command {
                0 => propose(version),
                1 => revise(version, 1),
                _ => statement(version, 1, "Hold", "Racing reason", "Holder"),
            };
            let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
            let writer = f.clone();
            let pending = tokio::spawn(async move { writer.execute(writer.member, action).await });
            hold.wait_held().await;
            match change {
                0 => {
                    f.question().await;
                }
                1 => f.membership(f.member, MembershipAction::Remove).await,
                _ => {
                    f.execute(f.owner, revise(version, 1)).await.unwrap();
                }
            }
            let before = f.store.event_count();
            hold.release();
            assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
            assert_eq!(f.store.event_count(), before);
            assert!(f.view().await.history.is_empty());
        }
    }
}

#[tokio::test]
async fn held_command_conflicts_when_a_fresh_stream_event_lands_on_the_topic() {
    let f = Arc::new(Fixture::new().await);
    let version = f.version().await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending =
        tokio::spawn(async move { writer.execute(writer.member, propose(version)).await });
    hold.wait_held().await;
    // Same-topic event on a fresh, undeclared stream: no expected version in
    // the held batch changes, so only the topic guard can reject the batch.
    let stream = Uuid::from_u128(9000);
    let event = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: f.topic,
        material_id: Some(Uuid::from_u128(9001)),
        material_version: Some(1),
        cause: None,
        advanced_by: f.owner,
    });
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version: 0,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: Uuid::from_u128(9002),
                    correlation_id: Uuid::from_u128(9002),
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: f.owner.to_string(),
                    },
                    recorded_at: 1,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: f.owner,
                    command_type: "FreshStreamRace".into(),
                    scope_marker: f.topic.to_string(),
                    key: f.ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .unwrap();
    let before = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), before);
    let view = f.view().await;
    assert!(view.decision.is_none());
    assert!(view.history.is_empty());
}

#[tokio::test]
async fn concurrent_identical_commands_share_one_receipt_and_event() {
    for command in 0..3 {
        let f = Arc::new(Fixture::new().await);
        if command > 0 {
            f.propose().await;
        }
        let version = f.version().await;
        let action = match command {
            0 => propose(version),
            1 => revise(version, 1),
            _ => statement(version, 1, "Hold", "Same request", "Holder"),
        };
        let request = f.request(action);
        let before = f.store.event_count();
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let first_request = request.clone();
        let first = tokio::spawn(async move { writer.retry(writer.owner, first_request).await });
        hold.wait_held().await;
        let writer = f.clone();
        let second = tokio::spawn(async move { writer.retry(writer.owner, request).await });
        hold.release();
        assert_eq!(
            first.await.unwrap().unwrap(),
            second.await.unwrap().unwrap()
        );
        assert_eq!(f.store.event_count(), before + 1);
    }
}

#[tokio::test]
async fn agreement_notifications_reach_all_current_members_without_exposing_private_reasons() {
    let f = Fixture::new().await;
    f.propose().await;
    let version = f.version().await;
    f.execute(
        f.owner,
        statement(version, 1, "Hold", "Private notification reason", "Holder"),
    )
    .await
    .unwrap();
    f.execute(
        f.member,
        statement(
            version,
            1,
            "Dissent",
            "Related notification reason",
            "RelatedMembers",
        ),
    )
    .await
    .unwrap();
    f.execute(f.owner, revise(version, 1)).await.unwrap();
    let page: Vec<_> = f
        .store
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
        .await
        .unwrap()
        .events
        .into_iter()
        .filter(|event| {
            matches!(
                event.recorded.event,
                DomainEvent::DecisionProposed(_)
                    | DomainEvent::DecisionRevised(_)
                    | DomainEvent::DecisionStatementRecorded(_)
            )
        })
        .collect();
    assert_eq!(page.len(), 4);
    let reads =
        Arc::new(ideapot_application::testkit::notification_reads::NotificationReads::default());
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    reads.topics.lock().insert(f.topic, snapshot);
    let access = AccessService::new(reads.clone());
    for reader in [f.owner, f.member, f.observer] {
        assert_eq!(
            access.notifications(reader, &page).await.unwrap(),
            vec![Some((N::Agreement, f.topic)); 4]
        );
    }
    assert_eq!(
        access
            .notifications(Uuid::from_u128(99), &page)
            .await
            .unwrap(),
        vec![None; 4]
    );
    f.membership(f.member, MembershipAction::Remove).await;
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    reads.topics.lock().insert(f.topic, snapshot);
    assert_eq!(
        access.notifications(f.member, &page).await.unwrap(),
        vec![None; 4]
    );
}

#[tokio::test]
async fn removed_members_statements_remain_history_but_do_not_count_toward_consensus() {
    let f = Fixture::new().await;
    f.propose().await;
    f.execute(
        f.member,
        statement(
            f.version().await,
            1,
            "Dissent",
            "Former participant",
            "RelatedMembers",
        ),
    )
    .await
    .unwrap();
    f.membership(f.member, MembershipAction::Remove).await;
    let view = f.view().await;
    assert_eq!(view.consensus.related, 1);
    assert_eq!(view.consensus.dissent, 0);
    assert_eq!(view.consensus.not_stated, 1);
    assert_eq!(view.history.len(), 1);
    assert_eq!(view.history[0].handle, "jimin");
    assert!(view
        .related_members
        .iter()
        .all(|member| member.handle != "jimin"));
}

#[tokio::test]
async fn reflected_reads_include_agreement_commits_and_event_payloads_hold_only_content_references()
{
    let f = Fixture::new().await;
    let (_, before) = f.service().read_reflected(f.owner, f.topic).await.unwrap();
    f.propose().await;
    f.execute(
        f.owner,
        statement(
            f.version().await,
            1,
            "Hold",
            "UNIQUE_PRIVATE_STATEMENT_BODY",
            "Holder",
        ),
    )
    .await
    .unwrap();
    f.execute(f.owner, revise(f.version().await, 1))
        .await
        .unwrap();
    let (view, reflected) = f.service().read_reflected(f.owner, f.topic).await.unwrap();
    assert!(reflected > before);
    assert_eq!(view.decision.unwrap().wording_version, 2);
    assert_eq!(view.history.len(), 1);
    for recorded in f.store.events() {
        let references = match &recorded.event {
            DomainEvent::DecisionProposed(event) => {
                let mut refs = vec![event.wording.clone()];
                refs.extend(event.conditions.clone());
                refs.extend(event.uncertainty.clone());
                refs
            }
            DomainEvent::DecisionRevised(event) => {
                let mut refs = vec![event.wording.clone(), event.reason.clone()];
                refs.extend(event.conditions.clone());
                refs.extend(event.uncertainty.clone());
                refs
            }
            DomainEvent::DecisionStatementRecorded(event) => vec![event.reason.clone()],
            _ => continue,
        };
        for reference in references {
            let body = f.store.get(&reference).await.unwrap().unwrap();
            assert!(!String::from_utf8_lossy(recorded.header.payload.as_bytes()).contains(&body));
        }
    }
}

#[tokio::test]
async fn context_changes_preserve_rows_and_history_but_only_current_statements_count() {
    let f = Fixture::new().await;
    let question = f.question().await;
    let material = f.material().await;
    f.revise_material(material, 1).await;
    f.propose().await;
    let since = f.version().await;
    for member in [f.owner, f.member] {
        f.align(member, question, false).await;
        f.execute(
            member,
            statement(since, 1, "Agree", "Original agreement", "Holder"),
        )
        .await
        .unwrap();
    }
    assert_eq!(f.view().await.consensus.outcome, "Consensus");
    f.revise_material(material, 2).await;
    let first_advance = f.version().await;
    f.align(f.owner, question, false).await;
    f.execute(
        f.owner,
        statement(first_advance, 1, "Agree", "Reconfirmed", "Holder"),
    )
    .await
    .unwrap();
    f.workbench(
        ideapot_wire::workbench::WorkbenchActionWire::RevisePurpose {
            purpose_version: 1,
            purpose: "Review the changed evidence".into(),
            reason: "Clarify scope".into(),
        },
    )
    .await;
    f.revise_material(material, 3).await;
    let view = f.view().await;
    assert_eq!(
        view.consensus.block_reason.as_deref(),
        Some("StatementsNotCurrent")
    );
    assert_eq!(view.consensus.agree, 0);
    assert_eq!(view.consensus.not_stated, 2);
    assert_eq!(view.history.len(), 3);
    assert!(view
        .related_members
        .iter()
        .all(|row| row.statement.is_some()));
    let context = view.context_change.unwrap();
    assert_eq!(context.since_topic_version, since);
    assert!(context.other_topic_changes);
    assert_eq!(context.changes.len(), 2);
    assert_eq!(context.changes[0].previous_version, 2);
    assert_eq!(context.changes[0].version, 3);
    assert_eq!(context.changes[0].topic_version, first_advance);
    assert_eq!(context.changes[1].version, 4);
    assert_eq!(context.changes[1].topic_version, view.topic_version);
    assert_eq!(context.changes[1].material_title, "Pilot memo");
    assert_eq!(context.changes[1].reason, "Evidence revision 4");
    f.align(f.member, question, false).await;
    f.execute(
        f.member,
        statement(view.topic_version, 1, "Agree", "Current", "Holder"),
    )
    .await
    .unwrap();
    let partial = f.view().await;
    assert_eq!(partial.consensus.agree, 1);
    assert_eq!(partial.consensus.not_stated, 1);
    assert_eq!(
        partial.context_change.unwrap().since_topic_version,
        first_advance
    );
    f.align(f.owner, question, false).await;
    f.execute(
        f.owner,
        statement(view.topic_version, 1, "Agree", "Current", "Holder"),
    )
    .await
    .unwrap();
    let current = f.view().await;
    assert_eq!(current.consensus.outcome, "Consensus");
    assert!(current.context_change.is_none());
    assert_eq!(current.history.len(), 5);
}

struct AgreementSnapshot(WorkbenchSnapshot);
#[async_trait]
impl WorkbenchReadPort for AgreementSnapshot {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        Ok((topic_id == self.0.access.facts.topic_id).then(|| self.0.clone()))
    }
}

#[tokio::test]
async fn hidden_context_material_metadata_and_reason_are_not_read_or_serialized() {
    let f = Fixture::new().await;
    let material = f.material().await;
    f.propose().await;
    let since = f.version().await;
    f.execute(f.member, statement(since, 1, "Hold", "Review", "Holder"))
        .await
        .unwrap();
    f.revise_material(material, 1).await;
    let mut snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let mut denied = Vec::new();
    for recorded in &mut snapshot.events {
        match &mut recorded.event {
            DomainEvent::MaterialRegistered(event) => {
                event.audience = ideapot_domain::source::MaterialAudience::Registrant;
                denied.extend([event.title.content_id, event.body.content_id]);
            }
            DomainEvent::MaterialRevised(event) => {
                denied.extend([event.body.content_id, event.reason.content_id]);
            }
            _ => {}
        }
    }
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(vec![]),
    });
    let view = TopicAgreementService::new(
        Arc::new(AgreementSnapshot(snapshot)),
        f.store.clone(),
        spy.clone(),
        Arc::new(Clock),
    )
    .read(f.member, f.topic)
    .await
    .unwrap();
    let json = serde_json::to_string(&view).unwrap();
    let context = view.context_change.unwrap();
    assert_eq!(context.since_topic_version, since);
    assert!(context.changes.is_empty());
    assert!(!context.other_topic_changes);
    assert!(!json.contains("Pilot memo"));
    assert!(!json.contains("Evidence revision"));
    assert!(!json.contains(&material.to_string()));
    assert!(spy.reads.lock().iter().all(|id| !denied.contains(id)));
}

#[tokio::test]
async fn the_s08_read_reports_the_current_official_record_and_omits_it_before_one_exists() {
    let f = Fixture::new().await;
    let question = f.question().await;
    f.propose().await;
    for who in [f.owner, f.member] {
        f.align(who, question, false).await;
    }
    let version = f.version().await;
    for who in [f.owner, f.member] {
        f.execute(
            who,
            statement(version, 1, "Agree", "Ready to run it", "Holder"),
        )
        .await
        .unwrap();
    }
    let before = f.view().await;
    assert_eq!(before.consensus.outcome, "Consensus");
    assert_eq!(before.official, None);
    let json = serde_json::to_string(&before).unwrap();
    assert!(!json.contains("\"official\""), "{json}");

    let receipt = officialize_decision(
        &OfficializationPorts {
            commit: f.store.as_ref(),
            reads: f.store.as_ref(),
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.member),
        OfficializeDecisionRequest {
            topic_id: f.topic,
            command_id: f.ids.next_uuid(),
            topic_version: version,
            wording_version: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(receipt.official_version, 1);
    let expected = Some(OfficialStatusWire {
        official_version: 1,
        wording_version: 1,
        topic_version: version,
        agreement: None,
    });
    for viewer in [f.owner, f.member, f.observer] {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        assert_eq!(view.official, expected, "viewer {viewer}");
        let json = serde_json::to_string(&view).unwrap();
        assert!(json.contains("\"official\":{"), "{json}");
    }
    // Only the official status differs; consensus, statements and history stay.
    let mut after = f.view().await;
    after.official = None;
    assert_eq!(after, before);
    // A later revision is a new wording; the status keeps the official versions.
    f.execute(f.member, revise(version, 1)).await.unwrap();
    assert_eq!(f.view().await.official, expected);
}
