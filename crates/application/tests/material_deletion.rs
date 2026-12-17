// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The request to delete the original text of a material: the cases the
//! shared persistence contract does not own: whose standing counts, what a
//! changed policy does to a decision already judged, and the direct sharing
//! path. The contract itself runs in `persistence_conformance`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use ideapot_application::services::sharing_policy::{
    designate_sharing_admin, SharingPolicyCommandPorts,
};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use ideapot_application::*;
use ideapot_wire::sharing::{ShareSelectionWire, SharingPreviewRequestWire};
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
        self.send_through(
            self.store.clone(),
            &person(id(who)),
            self.ids.next_uuid(),
            WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: "Memo".into(),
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
