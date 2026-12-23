// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The request to delete the original text of a material: the cases the
//! shared persistence contract does not own: whose standing counts, what a
//! changed policy does to a decision already judged, and the direct sharing
//! path. The contract itself runs in `persistence_conformance`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use ideapot_application::services::agreement::{handle_agreement, TopicAgreementService};
use ideapot_application::services::sharing_policy::{
    designate_sharing_admin, SharingPolicyCommandPorts,
};
use ideapot_application::services::understanding::{
    handle_understanding, TopicUnderstandingService, UnderstandingReads,
};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use ideapot_application::*;
use ideapot_wire::agreement::{AgreementActionWire, AgreementCommandWire, TopicAgreementWire};
use ideapot_wire::sharing::{
    OwnShareUnavailableWire, ShareSelectionWire, SharingPreviewRequestWire,
};
use ideapot_wire::understanding::{
    TopicUnderstandingWire, UnderstandingActionWire, UnderstandingCommandWire,
};
use ideapot_wire::workbench::*;
use std::sync::Arc;

use deletion_common::ids::id;

mod deletion_common {
    pub mod ids;
}

fn person(who: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: who.to_string(),
        },
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    recorder: Arc<MemoryRecoveryRecord>,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
}

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const ADMIN: u128 = 3;
const ELSEWHERE: u128 = 4;

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let recorder = Arc::new(MemoryRecoveryRecord::default());
        recorder.init(id(0x5001)).await.unwrap();
        let ids = FakeId::new(1, 1);
        let clock = FakeClock::new(1_000);
        let topic = Self::open(&store, &ids, &clock, OWNER, "Topic").await;
        let world = Self {
            store,
            recorder,
            ids,
            clock,
            topic,
        };
        for member in [MEMBER, ADMIN] {
            world
                .membership(topic, OWNER, member, MembershipAction::Admit)
                .await;
        }
        world
    }

    async fn open(
        store: &Arc<MemoryCommitPort>,
        ids: &FakeId,
        clock: &FakeClock,
        by: u128,
        title: &str,
    ) -> Uuid {
        handle_open_topic(
            store.as_ref(),
            ids,
            clock,
            &person(id(by)),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: title.into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id
    }

    async fn membership(&self, topic: Uuid, by: u128, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &person(id(by)),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .unwrap();
    }

    async fn designate(&self, account: u128) {
        self.set_admin(account, true).await;
    }

    async fn set_admin(&self, account: u128, designated: bool) {
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: self.store.as_ref(),
                ledger: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &person(id(OWNER)),
            id(account),
            designated,
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
    }

    async fn send_through(
        &self,
        commit: Arc<dyn CommitPort>,
        principal: &Principal,
        command: Uuid,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        let recording = RecordingCommitPort::new(commit, self.recorder.clone());
        handle_workbench(
            WorkbenchCommandPorts {
                commit: &recording,
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: &self.clock,
            },
            principal,
            WorkbenchCommandWire {
                command_id: command,
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn send(
        &self,
        who: u128,
        command: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.send_through(self.store.clone(), &person(id(who)), id(command), action)
            .await
    }

    async fn register(&self, who: u128, audience: &str) -> Uuid {
        self.register_titled(who, audience, "Memo").await
    }

    /// A command with a fresh command id, for the cases that send many.
    async fn act(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.send_through(
            self.store.clone(),
            &person(id(who)),
            self.ids.next_uuid(),
            action,
        )
        .await
    }

    async fn revise(&self, who: u128, material: Uuid, version: u64, reason: &str) {
        self.act(
            who,
            WorkbenchActionWire::ReviseMaterial {
                material_id: material,
                version,
                filename: "memo.md".into(),
                body: "Revised body".into(),
                reason: reason.into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await
        .unwrap();
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }

    /// The event that asked for the deletion of `material`.
    fn request_event(&self, material: Uuid) -> Uuid {
        self.store
            .events()
            .into_iter()
            .find(|recorded| {
                recorded.header.stream_id == material
                    && matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))
            })
            .unwrap()
            .header
            .event_id
    }

    async fn register_titled(&self, who: u128, audience: &str, title: &str) -> Uuid {
        self.send_through(
            self.store.clone(),
            &person(id(who)),
            self.ids.next_uuid(),
            WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: title.into(),
                body: "# Memo\nA body".into(),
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

    fn requests(&self) -> usize {
        self.store
            .events()
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_)))
            .count()
    }
}

fn delete(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    }
}

#[tokio::test]
async fn an_administrator_of_another_topic_or_a_removed_member_gets_nothing() {
    let w = World::new().await;
    World::open(&w.store, &w.ids, &w.clock, ELSEWHERE, "Elsewhere").await;
    // An administrator of the workspace who belongs to another topic only.
    w.designate(ELSEWHERE).await;
    let material = w.register(MEMBER, "Topic members").await;
    let effects = w.recorder.appended_effects().len();

    // The workspace role without a seat in this topic is not a way in.
    assert_eq!(
        w.send(ELSEWHERE, 0x200, delete(material)).await,
        Err(WorkbenchError::NotFound)
    );
    // A member who is only a reader of the material may not ask either.
    assert_eq!(
        w.send(OWNER, 0x201, delete(material)).await,
        Err(WorkbenchError::NotFound),
        "the topic's creator is neither its registrant nor a named administrator"
    );
    assert_eq!(
        (w.requests(), w.recorder.appended_effects().len()),
        (0, effects)
    );

    // The registrant asks; once removed from the topic neither a new command
    // nor the stored one gets an answer.
    w.send(MEMBER, 0x202, delete(material)).await.unwrap();
    assert_eq!(w.requests(), 1);
    w.membership(w.topic, OWNER, MEMBER, MembershipAction::Remove)
        .await;
    for command in [0x202, 0x203] {
        assert_eq!(
            w.send(MEMBER, command, delete(material)).await,
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(w.requests(), 1);
}

#[tokio::test]
async fn a_person_who_is_not_a_human_account_cannot_ask() {
    let w = World::new().await;
    let material = w.register(OWNER, "Topic members").await;
    let system = Principal {
        actor: Actor {
            kind: ActorKind::System,
            id: id(OWNER).to_string(),
        },
    };
    assert_eq!(
        w.send_through(w.store.clone(), &system, id(0x210), delete(material))
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.requests(), 0);
}

/// Commits a competing batch just before the judged one.
struct CompetingFirst {
    inner: Arc<MemoryCommitPort>,
    competing: parking_lot::Mutex<Option<CommitBatch>>,
}

#[async_trait]
impl CommitPort for CompetingFirst {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }
    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let competing = self.competing.lock().take();
        if let Some(competing) = competing {
            self.inner.commit(competing).await?;
        }
        self.inner.commit(batch).await
    }
}

#[tokio::test]
async fn an_administrator_revoked_before_the_commit_cannot_have_asked() {
    let w = World::new().await;
    w.designate(ADMIN).await;
    let material = w.register(MEMBER, "Topic members").await;
    let revoked = DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
        account: id(ADMIN),
        revoked_by: id(OWNER),
    });
    let policy = sharing_policy::workspace_policy_stream_id();
    let competing = CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: policy,
            version: 1,
        }],
        events: vec![RecordedDomainEvent {
            header: ideapot_kernel::hashchain::EventHeader {
                schema_version: 1,
                event_id: id(0x9001),
                causation_id: id(0x9002),
                correlation_id: id(0x9002),
                actor: person(id(OWNER)).actor,
                recorded_at: 1,
                stream_id: policy,
                payload: canonicalize(&revoked),
            },
            event: revoked,
        }],
        content_writes: Vec::new(),
        attachment_writes: Vec::new(),
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: id(OWNER),
                command_type: "Fixture".into(),
                scope_marker: "policy".into(),
                key: id(0x9003),
            },
            request_digest: [0; 32],
            result_bytes: Vec::new(),
        },
    };
    let racing = CompetingFirst {
        inner: w.store.clone(),
        competing: parking_lot::Mutex::new(Some(competing)),
    };
    assert_eq!(
        w.send_through(
            Arc::new(racing),
            &person(id(ADMIN)),
            id(0x220),
            delete(material)
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(w.requests(), 0);
    // Judged again against the policy as it now is, the same person is refused.
    assert_eq!(
        w.send(ADMIN, 0x220, delete(material)).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.requests(), 0);
}

#[tokio::test]
async fn a_material_asked_to_be_deleted_is_not_previewed_for_sharing() {
    let w = World::new().await;
    let kept = w.register(OWNER, "Only me").await;
    let asked = w.register(OWNER, "Only me").await;
    let sharing = SharingService::new(w.store.clone(), w.store.clone(), w.store.clone());
    let preview = |material: Uuid| SharingPreviewRequestWire {
        topic_id: w.topic,
        items: vec![ShareSelectionWire::Material {
            material_id: material,
        }],
        recipients: vec![id(MEMBER)],
    };
    assert!(sharing.preview(id(OWNER), preview(asked)).await.is_ok());
    w.send(OWNER, 0x230, delete(asked)).await.unwrap();
    assert_eq!(
        sharing.preview(id(OWNER), preview(asked)).await.map(|_| ()),
        Err(SharingError::NotFound)
    );
    assert!(sharing.preview(id(OWNER), preview(kept)).await.is_ok());
}

/// A commit port that grants one command guard at a time, like a pool of one
/// connection: acquiring a second guard while holding one never returns.
struct OneGuardAtATime {
    inner: Arc<MemoryCommitPort>,
    permits: Arc<tokio::sync::Semaphore>,
}

struct HeldGuard {
    _inner: Box<dyn CommandExecutionGuard>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
impl CommandExecutionGuard for HeldGuard {}

#[async_trait]
impl CommitPort for OneGuardAtATime {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        let permit = self
            .permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| PortError::Unavailable("guard pool closed".into()))?;
        Ok(Box::new(HeldGuard {
            _inner: self.inner.acquire_command_guard(key).await?,
            _permit: permit,
        }))
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }
    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.inner.commit(batch).await
    }
}

#[tokio::test]
async fn a_request_needs_one_guard_so_a_pool_of_one_does_not_starve() {
    let w = World::new().await;
    let material = w.register(MEMBER, "Topic members").await;
    let single = Arc::new(OneGuardAtATime {
        inner: w.store.clone(),
        permits: Arc::new(tokio::sync::Semaphore::new(1)),
    });
    let sent = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        w.send_through(single, &person(id(MEMBER)), id(0x300), delete(material)),
    )
    .await
    .expect("the request must not wait for a second guard");
    sent.unwrap();
    assert_eq!(w.requests(), 1);
}

#[tokio::test]
async fn a_key_that_acknowledged_one_material_cannot_be_taken_for_another() {
    let w = World::new().await;
    w.designate(ADMIN).await;
    let x = w.register(MEMBER, "Topic members").await;
    let y = w.register(MEMBER, "Topic members").await;
    let first = w.send(MEMBER, 0x310, delete(x)).await.unwrap();
    // The administrator's request is the duplicate: it gets the first result
    // and no second write, and its key is now bound to that result.
    let duplicate = w.send(ADMIN, 0x311, delete(x)).await.unwrap();
    assert_eq!(duplicate, first);
    assert_eq!(
        w.send(ADMIN, 0x311, delete(x)).await.unwrap(),
        first,
        "the bound key replays"
    );
    let effects = w.recorder.appended_effects().len();
    assert_eq!(
        w.send(ADMIN, 0x311, delete(y)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        (w.requests(), w.recorder.appended_effects().len()),
        (1, effects),
        "binding the key wrote neither an event nor an effect"
    );
    // Y is untouched and still readable.
    let service =
        TopicWorkbenchService::new(w.store.clone(), w.store.clone(), w.store.clone(), clock());
    assert!(service.material(id(OWNER), w.topic, y, None).await.is_ok());
}

/// What commits just before the second snapshot a read takes.
enum Between {
    Delete {
        by: u128,
        command: u128,
        material: Uuid,
    },
    RevokeAdmin(u128),
}

struct BetweenReads {
    world: Arc<World>,
    calls: std::sync::atomic::AtomicUsize,
    step: Between,
}

#[async_trait]
impl WorkbenchReadPort for BetweenReads {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
            match &self.step {
                Between::Delete {
                    by,
                    command,
                    material,
                } => {
                    self.world
                        .send(*by, *command, delete(*material))
                        .await
                        .unwrap();
                }
                Between::RevokeAdmin(account) => self.world.set_admin(*account, false).await,
            }
        }
        self.world.store.workbench_snapshot(topic_id).await
    }
}

fn racing(world: &Arc<World>, step: Between) -> Arc<BetweenReads> {
    Arc::new(BetweenReads {
        world: world.clone(),
        calls: std::sync::atomic::AtomicUsize::new(0),
        step,
    })
}

#[tokio::test]
async fn a_deletion_committed_while_a_received_share_is_read_drops_the_share() {
    let w = Arc::new(World::new().await);
    let material = w.register(OWNER, "Only me").await;
    let sharing = SharingService::new(w.store.clone(), w.store.clone(), w.store.clone());
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = sharing
        .preview(
            id(OWNER),
            SharingPreviewRequestWire {
                topic_id: w.topic,
                items: items.clone(),
                recipients: vec![id(MEMBER)],
            },
        )
        .await
        .unwrap();
    handle_share_items(
        ShareItemsPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            sessions: w.store.clone(),
            content: w.store.clone(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &person(id(OWNER)),
        ideapot_wire::sharing::ShareItemsWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            items,
            recipients: vec![id(MEMBER)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        sharing.received(id(MEMBER), w.topic).await.unwrap().len(),
        1
    );

    let racing_reads = racing(
        &w,
        Between::Delete {
            by: OWNER,
            command: 0x340,
            material,
        },
    );
    let racing_sharing = SharingService::new(racing_reads, w.store.clone(), w.store.clone());
    assert!(
        racing_sharing
            .received(id(MEMBER), w.topic)
            .await
            .unwrap()
            .is_empty(),
        "the title and body fetched before the request committed are dropped"
    );
    assert_eq!(w.requests(), 1);
}

fn clock() -> Arc<dyn ClockPort> {
    Arc::new(ideapot_application::testkit::determinism_fakes::FakeClock::new(1_000))
}

#[tokio::test]
async fn a_grant_revoked_while_the_workbench_is_read_leaves_no_progress_row() {
    let w = Arc::new(World::new().await);
    w.designate(ADMIN).await;
    let material = w.register(MEMBER, "Topic members").await;
    w.send(ADMIN, 0x350, delete(material)).await.unwrap();
    let steady =
        TopicWorkbenchService::new(w.store.clone(), w.store.clone(), w.store.clone(), clock());
    assert_eq!(
        steady
            .read(id(ADMIN), w.topic)
            .await
            .unwrap()
            .pending_deletions,
        vec![PendingDeletionWire {
            material_id: material
        }]
    );
    let racing_service = TopicWorkbenchService::new(
        racing(&w, Between::RevokeAdmin(ADMIN)),
        w.store.clone(),
        w.store.clone(),
        clock(),
    );
    let view = racing_service.read(id(ADMIN), w.topic).await.unwrap();
    assert!(
        view.pending_deletions.is_empty(),
        "{:?}",
        view.pending_deletions
    );
}

#[tokio::test]
async fn a_deleted_material_is_no_withdrawal_and_cannot_be_cited_or_objected_with() {
    let w = World::new().await;
    let material = w.register(OWNER, "Topic members").await;
    let record = |body: &str| WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: "Uncertainty".into(),
        evidence: vec![MaterialCitationWire {
            material_id: material,
            version: 1,
        }],
        condition: None,
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    };
    let claim = w
        .send(OWNER, 0x360, record("Cited claim"))
        .await
        .unwrap()
        .target_id;
    w.send(OWNER, 0x361, delete(material)).await.unwrap();

    let service =
        TopicWorkbenchService::new(w.store.clone(), w.store.clone(), w.store.clone(), clock());
    let view = service.read(id(MEMBER), w.topic).await.unwrap();
    let cited = view.claims.iter().find(|c| c.claim_id == claim).unwrap();
    assert_eq!(cited.evidence_unavailable_count, 0);
    assert_eq!(view.claim_review_need(cited), None);

    // The refusal is the one a missing material gets, for the reader who may
    // not know about the request and for the one who made it.
    for who in [MEMBER, OWNER] {
        assert_eq!(
            w.send(who, 0x362 + u128::from(who as u8), record("Another claim"))
                .await,
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(
        w.send(
            MEMBER,
            0x370,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: 1,
                cited_evidence: Some(MaterialCitationWire {
                    material_id: material,
                    version: 1,
                }),
                reason: "It does not follow".into(),
            },
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
}

/// Shares `material` (registered by OWNER with audience "Only me") to MEMBER.
async fn share_to_member(w: &World, sharing: &SharingService, material: Uuid) {
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = sharing
        .preview(
            id(OWNER),
            SharingPreviewRequestWire {
                topic_id: w.topic,
                items: items.clone(),
                recipients: vec![id(MEMBER)],
            },
        )
        .await
        .unwrap();
    handle_share_items(
        ShareItemsPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            sessions: w.store.clone(),
            content: w.store.clone(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &person(id(OWNER)),
        ideapot_wire::sharing::ShareItemsWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            items,
            recipients: vec![id(MEMBER)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn current_entitlement_material_commands_on_a_requested_material_answer_as_an_unknown_id() {
    let w = World::new().await;
    let requested = w.register(OWNER, "Topic members").await;
    w.send(OWNER, 0x900, delete(requested)).await.unwrap();
    let unknown = id(0xDEAD);

    let report = |material: Uuid, reason: &str| WorkbenchActionWire::ReportMaterialAccessLost {
        material_id: material,
        reason: reason.into(),
    };
    let withdraw = |material: Uuid, reason: &str| WorkbenchActionWire::WithdrawMaterial {
        material_id: material,
        reason: reason.into(),
    };
    type Make<'a> = &'a dyn Fn(Uuid, &str) -> WorkbenchActionWire;
    let commands: [(&str, Make); 2] = [("report", &report), ("withdraw", &withdraw)];

    let mut command = 0x910_u128;
    for (name, make) in commands {
        for reason in ["The file no longer opens for me", ""] {
            let before = w.store.events().len();
            command += 1;
            let for_unknown = w.send(MEMBER, command, make(unknown, reason)).await;
            command += 1;
            let for_requested = w.send(MEMBER, command, make(requested, reason)).await;
            assert_eq!(
                for_unknown,
                Err(WorkbenchError::NotFound),
                "{name} with reason {reason:?} on an unknown id"
            );
            assert_eq!(
                for_requested, for_unknown,
                "{name} with reason {reason:?} by a member on a requested material"
            );
            assert_eq!(
                w.store.events().len(),
                before,
                "{name} with reason {reason:?} appended an event"
            );
        }
    }
}

#[tokio::test]
async fn current_entitlement_the_registrant_still_reports_and_withdraws_after_a_deletion_request() {
    let w = World::new().await;
    let requested = w.register(OWNER, "Topic members").await;
    w.send(OWNER, 0x980, delete(requested)).await.unwrap();

    let count = |keep: fn(&DomainEvent) -> bool| {
        w.store
            .events()
            .iter()
            .filter(|recorded| keep(&recorded.event))
            .count()
    };
    let lost = |event: &DomainEvent| matches!(event, DomainEvent::MaterialAccessLost(_));
    let withdrawn = |event: &DomainEvent| matches!(event, DomainEvent::MaterialWithdrawn(_));
    w.send(
        OWNER,
        0x981,
        WorkbenchActionWire::ReportMaterialAccessLost {
            material_id: requested,
            reason: "The file no longer opens for me".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(count(lost), 1, "the report is recorded");
    w.send(
        OWNER,
        0x982,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: requested,
            reason: "No longer relevant".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(count(withdrawn), 1, "the withdrawal is recorded");
    assert_eq!(w.requests(), 1, "neither adds a deletion request");
}

#[tokio::test]
async fn current_entitlement_report_access_lost_on_a_usable_material_is_kept() {
    let w = World::new().await;
    let usable = w.register(OWNER, "Topic members").await;
    let report = |reason: &str| WorkbenchActionWire::ReportMaterialAccessLost {
        material_id: usable,
        reason: reason.into(),
    };
    let before = w.store.events().len();
    assert!(w
        .send(MEMBER, 0x9A0, report("The file no longer opens for me"))
        .await
        .is_ok());
    assert!(w.store.events().len() > before);
    assert!(matches!(
        w.send(MEMBER, 0x9A1, report("")).await,
        Err(WorkbenchError::Invalid(_))
    ));
}

#[tokio::test]
async fn current_entitlement_a_requested_private_share_puts_no_title_body_or_english_copy_on_the_list(
) {
    let w = World::new().await;
    let secret_title = "CURRENT_ENTITLEMENT_UNIQUE_TITLE";
    let blocked = w.register_titled(OWNER, "Only me", secret_title).await;
    let other_title = "CURRENT_ENTITLEMENT_OTHER_TITLE";
    let other = w.register_titled(OWNER, "Only me", other_title).await;
    let sharing = SharingService::new(w.store.clone(), w.store.clone(), w.store.clone());
    share_to_member(&w, &sharing, blocked).await;
    share_to_member(&w, &sharing, other).await;

    let before = sharing.own_shares(id(OWNER), w.topic).await.unwrap();
    assert_eq!(before.len(), 2);
    let untouched: Vec<_> = before
        .iter()
        .filter(|share| share.content.title == other_title)
        .cloned()
        .collect();
    assert_eq!(untouched.len(), 1, "the unrelated share is listed");

    w.send(OWNER, 0x9B0, delete(blocked)).await.unwrap();
    assert_eq!(w.requests(), 1);

    let after = sharing.own_shares(id(OWNER), w.topic).await.unwrap();
    assert_eq!(after.len(), 2, "the share is still listed");
    let blocked_share: Vec<_> = after
        .iter()
        .filter(|share| share.share_id != untouched[0].share_id)
        .collect();
    assert_eq!(blocked_share.len(), 1);
    let text = serde_json::to_string(&blocked_share).unwrap();
    for forbidden in [
        secret_title,
        "# Memo",
        "A body",
        "Unavailable material",
        "no longer available",
    ] {
        assert!(
            !text.contains(forbidden),
            "the sent-share list names {forbidden:?}: {text}"
        );
    }
    assert_eq!(
        blocked_share[0].unavailable,
        Some(OwnShareUnavailableWire::MaterialText),
        "the sent share is a closed unavailable state"
    );
    assert!(untouched[0].unavailable.is_none());
    let unrelated: Vec<_> = after
        .iter()
        .filter(|share| share.share_id == untouched[0].share_id)
        .collect();
    assert_eq!(
        unrelated,
        vec![&untouched[0]],
        "the other share keeps its title and body"
    );
}

const TITLE_B: &str = "FINAL_PROJECTION_TITLE_B";
const TITLE_K: &str = "FINAL_PROJECTION_TITLE_K";
const REASON_B: &str = "FINAL_PROJECTION_REASON_B";
const REASON_K: &str = "FINAL_PROJECTION_REASON_K";

/// A read port that always answers with one fixed snapshot.
struct FixedSnapshot(WorkbenchSnapshot);

#[async_trait]
impl WorkbenchReadPort for FixedSnapshot {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
    }
}

/// The snapshot as a store written before changes carried a cause would
/// give it: every revision carrier names its material and version only.
fn causeless(mut snapshot: WorkbenchSnapshot) -> WorkbenchSnapshot {
    for recorded in &mut snapshot.events {
        match &mut recorded.event {
            DomainEvent::TopicContextAdvanced(event) => event.cause = None,
            DomainEvent::AlignmentInvalidated(event) => event.cause = None,
            _ => {}
        }
    }
    snapshot
}

fn agreement_service(w: &World) -> TopicAgreementService {
    TopicAgreementService::new(w.store.clone(), w.store.clone(), w.store.clone(), clock())
}

fn understanding_service(w: &World) -> TopicUnderstandingService {
    TopicUnderstandingService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        clock(),
        None,
    )
}

async fn agree(w: &World, who: u128, action: AgreementActionWire) {
    handle_agreement(
        w.store.as_ref(),
        w.store.clone(),
        w.store.clone(),
        &w.ids,
        &w.clock,
        &person(id(who)),
        AgreementCommandWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            action,
        },
    )
    .await
    .unwrap();
}

async fn understand(w: &World, who: u128, action: UnderstandingActionWire) {
    handle_understanding(
        w.store.as_ref(),
        UnderstandingReads {
            reads: w.store.clone(),
            access: w.store.clone(),
            sessions: None,
        },
        &w.ids,
        &w.clock,
        &person(id(who)),
        UnderstandingCommandWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            action,
        },
    )
    .await
    .unwrap();
}

/// Every member records an understanding check at the topic head.
async fn align_everyone(w: &World, reason: &str) {
    for who in [OWNER, MEMBER] {
        let head = understanding_service(w)
            .read(id(who), w.topic)
            .await
            .unwrap()
            .topic_version;
        understand(
            w,
            who,
            UnderstandingActionWire::RecordAlignment {
                topic_version: head,
                answers: Vec::new(),
                reason: format!("{reason} of {who}"),
                personal: None,
            },
        )
        .await;
    }
}

/// Erases the stored texts of the requested deletion of `material`.
async fn erase_texts_of(w: &World, snapshot: &WorkbenchSnapshot, material: Uuid) {
    let trace = RemovalTargets::trace(snapshot, w.store.as_ref(), w.request_event(material))
        .await
        .unwrap()
        .unwrap();
    let report = erase_requested(w.store.as_ref(), &trace).await;
    assert!(report.texts_removed(), "{report:?}");
}

fn assert_names_no_blocked_material(json: &str, blocked: Uuid, surface: &str, when: &str) {
    for (needle, what) in [
        (TITLE_B.to_string(), "title"),
        (REASON_B.to_string(), "revision reason"),
        (blocked.to_string(), "id"),
    ] {
        assert!(
            !json.contains(&needle),
            "{surface} {when} leaked the blocked material's {what}: {json}"
        );
    }
}

async fn read_agreement(w: &World, snapshot: &WorkbenchSnapshot, who: u128) -> TopicAgreementWire {
    TopicAgreementService::new(
        Arc::new(FixedSnapshot(snapshot.clone())),
        w.store.clone(),
        w.store.clone(),
        clock(),
    )
    .read(id(who), w.topic)
    .await
    .unwrap_or_else(|error| panic!("the agreement read of {who} must succeed: {error:?}"))
}

async fn read_understanding(
    w: &World,
    snapshot: &WorkbenchSnapshot,
    who: u128,
) -> TopicUnderstandingWire {
    TopicUnderstandingService::new(
        Arc::new(FixedSnapshot(snapshot.clone())),
        w.store.clone(),
        w.store.clone(),
        clock(),
        None,
    )
    .read(id(who), w.topic)
    .await
    .unwrap_or_else(|error| panic!("the understanding read of {who} must succeed: {error:?}"))
}

#[tokio::test]
async fn final_projection_agreement_names_no_blocked_material_without_a_cause() {
    let w = World::new().await;
    for (member, reason) in [
        (OWNER, "Product perspective"),
        (MEMBER, "Delivery perspective"),
    ] {
        w.membership(
            w.topic,
            OWNER,
            member,
            MembershipAction::Relate {
                reason: reason.into(),
            },
        )
        .await;
    }
    let b = w.register_titled(OWNER, "Topic members", TITLE_B).await;
    let k = w.register_titled(OWNER, "Topic members", TITLE_K).await;
    let head = agreement_service(&w)
        .read(id(OWNER), w.topic)
        .await
        .unwrap()
        .topic_version;
    agree(
        &w,
        OWNER,
        AgreementActionWire::ProposeDecision {
            topic_version: head,
            wording: "Ship the pilot".into(),
            conditions: "After review".into(),
            uncertainty: String::new(),
            premises: Vec::new(),
        },
    )
    .await;
    let since = agreement_service(&w)
        .read(id(OWNER), w.topic)
        .await
        .unwrap()
        .topic_version;
    agree(
        &w,
        MEMBER,
        AgreementActionWire::RecordDecisionStatement {
            topic_version: since,
            wording_version: 1,
            position: "Hold".into(),
            reason: "Review".into(),
            audience: "Holder".into(),
        },
    )
    .await;
    // Both revisions land after the statement, as context carriers.
    w.revise(OWNER, b, 1, REASON_B).await;
    w.revise(OWNER, k, 1, REASON_K).await;
    w.act(OWNER, delete(b)).await.unwrap();

    let original = w.snapshot().await;
    let snapshot = causeless(original.clone());
    for erased in [false, true] {
        if erased {
            erase_texts_of(&w, &original, b).await;
        }
        let when = if erased {
            "after the stored texts were erased"
        } else {
            "right after the request"
        };
        for (who, reader) in [(OWNER, "the registrant"), (MEMBER, "an ordinary member")] {
            let view = read_agreement(&w, &snapshot, who).await;
            let surface = format!("the agreement read for {reader}");
            let json = serde_json::to_string(&view).unwrap();
            assert_names_no_blocked_material(&json, b, &surface, when);
            let context = view.context_change.as_ref().unwrap_or_else(|| {
                panic!("{surface} {when} dropped the whole context change: {json}")
            });
            assert!(
                context.changes.iter().all(|change| change.material_id != b),
                "{surface} {when} lists a change of the blocked material: {json}"
            );
            assert!(
                context.changes.iter().any(|change| change.material_id == k
                    && change.material_title == TITLE_K
                    && change.reason == REASON_K),
                "{surface} {when} dropped the unrelated material's change: {json}"
            );
        }
    }
}

#[tokio::test]
async fn final_projection_understanding_names_no_blocked_material_without_a_cause() {
    let w = World::new().await;
    let b = w.register_titled(OWNER, "Topic members", TITLE_B).await;
    let k = w.register_titled(OWNER, "Topic members", TITLE_K).await;
    understand(
        &w,
        OWNER,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "What does this change?".into(),
        },
    )
    .await;
    // The first check of each member is invalidated by the blocked material's
    // revision, the second by the unrelated one's.
    align_everyone(&w, "FINAL_PROJECTION_FIRST_CHECK").await;
    w.revise(OWNER, b, 1, REASON_B).await;
    align_everyone(&w, "FINAL_PROJECTION_SECOND_CHECK").await;
    w.revise(OWNER, k, 1, REASON_K).await;
    w.act(OWNER, delete(b)).await.unwrap();

    let original = w.snapshot().await;
    let snapshot = causeless(original.clone());
    for erased in [false, true] {
        if erased {
            erase_texts_of(&w, &original, b).await;
        }
        let when = if erased {
            "after the stored texts were erased"
        } else {
            "right after the request"
        };
        for (who, reader) in [(OWNER, "the registrant"), (MEMBER, "an ordinary member")] {
            let view = read_understanding(&w, &snapshot, who).await;
            let surface = format!("the understanding read for {reader}");
            let json = serde_json::to_string(&view).unwrap();
            assert_names_no_blocked_material(&json, b, &surface, when);
            assert_eq!(
                view.my_checks.len(),
                2,
                "{surface} {when} lost a check from the history: {json}"
            );
            assert!(
                view.my_checks
                    .iter()
                    .filter_map(|check| check.invalidation.as_ref())
                    .all(|invalidation| invalidation.material_id != b),
                "{surface} {when} carries an invalidation by the blocked material: {json}"
            );
            assert!(
                view.my_checks
                    .iter()
                    .filter_map(|check| check.invalidation.as_ref())
                    .any(|invalidation| invalidation.material_id == k
                        && invalidation.material_title == TITLE_K
                        && invalidation.reason == REASON_K),
                "{surface} {when} dropped the unrelated material's invalidation: {json}"
            );
        }
    }
}

fn cite(material: Uuid) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id: material,
        version: 1,
    }
}

#[tokio::test]
async fn final_projection_workbench_claims_and_objections_cite_no_blocked_material_to_an_ordinary_reader(
) {
    let w = World::new().await;
    let b = w.register_titled(OWNER, "Topic members", TITLE_B).await;
    let k = w.register_titled(OWNER, "Topic members", TITLE_K).await;
    let record =
        |body: &str, evidence: Vec<MaterialCitationWire>| WorkbenchActionWire::RecordClaim {
            body: body.into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence,
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        };
    let object = |claim_id: Uuid, cited: Uuid, reason: &str| WorkbenchActionWire::RaiseObjection {
        claim_id,
        version: 1,
        cited_evidence: Some(cite(cited)),
        reason: reason.into(),
    };
    let both = w
        .act(
            OWNER,
            record("FINAL_PROJECTION_CLAIM_BOTH", vec![cite(b), cite(k)]),
        )
        .await
        .unwrap()
        .target_id;
    let only_b = w
        .act(
            OWNER,
            record("FINAL_PROJECTION_CLAIM_ONLY_B", vec![cite(b)]),
        )
        .await
        .unwrap()
        .target_id;
    let objects_to_b = w
        .act(
            MEMBER,
            object(both, b, "FINAL_PROJECTION_OBJECTION_CITING_B"),
        )
        .await
        .unwrap()
        .target_id;
    let objects_to_k = w
        .act(
            MEMBER,
            object(both, k, "FINAL_PROJECTION_OBJECTION_CITING_K"),
        )
        .await
        .unwrap()
        .target_id;
    w.act(OWNER, delete(b)).await.unwrap();

    let service =
        TopicWorkbenchService::new(w.store.clone(), w.store.clone(), w.store.clone(), clock());
    let view = service.read(id(MEMBER), w.topic).await.unwrap();
    let json = serde_json::to_string(&view).unwrap();
    assert!(
        !json.contains(&b.to_string()),
        "the ordinary member's workbench serialized the blocked material's id: {json}"
    );
    let both_claim = view
        .claims
        .iter()
        .find(|claim| claim.claim_id == both)
        .expect("the claim that also cites an unrelated material must stay");
    let only_b_claim = view
        .claims
        .iter()
        .find(|claim| claim.claim_id == only_b)
        .expect("the independently authored claim must stay");
    for claim in &view.claims {
        assert!(
            claim
                .evidence
                .iter()
                .all(|citation| citation.material_id != b),
            "claim evidence names the blocked material: {:?}",
            claim.evidence
        );
        assert!(
            claim.private_material_revisions.iter().all(|revision| {
                !matches!(revision.cause.target, ChangeTargetWire::Material { id: target } if target == b)
            }),
            "a private revision names the blocked material: {:?}",
            claim.private_material_revisions
        );
        assert_eq!(
            claim.inaccessible_evidence_count, 0,
            "the claim counts a citation of the blocked material as inaccessible"
        );
        assert_eq!(
            claim.evidence_unavailable_count, 0,
            "the claim counts a citation of the blocked material as unavailable"
        );
    }
    assert!(
        both_claim
            .evidence
            .iter()
            .any(|citation| citation.material_id == k && citation.version == 1),
        "the unrelated citation was dropped with the blocked one: {:?}",
        both_claim.evidence
    );
    assert!(only_b_claim.evidence.is_empty());
    let cited_by = |claim: &ClaimWire, objection: Uuid| {
        claim
            .objections
            .iter()
            .find(|raised| raised.objection_id == objection)
            .cloned()
    };
    let to_b = cited_by(both_claim, objects_to_b)
        .expect("the objection that cited the blocked material must stay");
    let to_k = cited_by(both_claim, objects_to_k)
        .expect("the objection that cited the unrelated material must stay");
    assert_eq!(
        to_b.cited_evidence, None,
        "the objection still cites the blocked material"
    );
    assert_eq!(
        to_k.cited_evidence,
        Some(cite(k)),
        "the unrelated objection's citation was dropped"
    );
    for objection in [&to_b, &to_k] {
        assert_eq!(
            objection.inaccessible_evidence_count, 0,
            "an objection counts a citation of the blocked material as inaccessible"
        );
    }
    assert_eq!(
        view.inaccessible_evidence_count, 0,
        "the view counts a citation of the blocked material as inaccessible"
    );
    assert!(
        view.pending_deletions.is_empty(),
        "{:?}",
        view.pending_deletions
    );

    // Control: the registrant may ask about the deletion and still sees it.
    let registrant = service.read(id(OWNER), w.topic).await.unwrap();
    assert_eq!(
        registrant.pending_deletions,
        vec![PendingDeletionWire { material_id: b }],
        "the registrant's pending deletion changed"
    );
    for claim in [both, only_b] {
        let shown = registrant
            .claims
            .iter()
            .find(|shown| shown.claim_id == claim)
            .unwrap();
        assert!(
            shown.evidence.contains(&cite(b)),
            "the registrant lost the citation of the blocked material: {:?}",
            shown.evidence
        );
    }
    let registrant_both = registrant
        .claims
        .iter()
        .find(|claim| claim.claim_id == both)
        .unwrap();
    assert_eq!(
        cited_by(registrant_both, objects_to_b).map(|raised| raised.cited_evidence),
        Some(Some(cite(b))),
        "the registrant lost the objection's citation of the blocked material"
    );
}
