// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared recovery-replay scenario (13.18): one deterministic history that the
//! memory, Turso and PostgreSQL backends all run (ticket conformance).
//!
//! The history is split in stages so a shorter run is the "old dump" of a
//! longer one (same ids): stage A is what the dump holds, stage B the
//! restrictions applied after the backup, stage C a topic that only exists
//! after the backup.
//!
//! [`recovery_unaccepted_scenario`] is the 8.14 history: deletion requests
//! whose ledger commit was refused, failed, cancelled or accepted, and what a
//! restore of the old dump may do with each.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    future::Future,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use parking_lot::Mutex;
use tokio::sync::Notify;

use super::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    conformance::persistence::PersistencePorts,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use crate::ports::realtime::EventScope;
use crate::ports::{CommandExecutionGuard, CommitReceipt, RecoveryRecordError};
use crate::recovery::{EffectKind, RecordHead, RecoveryEffect, Segment};
use crate::recovery_erasure::{
    count_unerased, erase_restored, restore_apply, RestoredErasurePorts,
};
use crate::recovery_replay::{
    confirm_deletions, count_pending, count_unproven, gate, import_chain, replay, Reflected,
    ReplayError, ReplayPorts, ReplayReport,
};
use crate::recovery_resolve::{resolve_unproven, Resolution};
use crate::*;

pub const OWNER: u128 = 1;
pub const MEMBER_B: u128 = 2;
pub const MEMBER_C: u128 = 3;
pub const MEMBER_D: u128 = 4;
pub const SHARED_MATERIAL: u128 = 0x30;
pub const WITHDRAWN_MATERIAL: u128 = 0x40;
pub const SHARE: u128 = 0x5a;

/// Every principal the scenario acts as or about; SQL backends need an
/// account row for each.
pub fn scenario_principals() -> Vec<Uuid> {
    [OWNER, MEMBER_B, MEMBER_C, MEMBER_D]
        .into_iter()
        .map(Uuid::from_u128)
        .collect()
}

pub fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

pub fn principal(n: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(n).to_string(),
        },
    }
}

fn reference(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

/// The stored title and body of a scenario material (`register` writes both).
pub fn material_refs(material: u128) -> (ContentRef, ContentRef) {
    let base = material * 10;
    (reference(base + 1), reference(base + 2))
}

/// The ports of a memory store, as a backend harness would hand them out.
pub fn memory_ports(store: Arc<MemoryCommitPort>) -> PersistencePorts {
    PersistencePorts {
        commit: store.clone(),
        content: store.clone(),
        reader: store.clone(),
        sessions: store.clone(),
        workbench: store.clone(),
        notification_policy: store.clone(),
        access: store.clone(),
        data_processing: store.clone(),
        projections: store,
    }
}

/// One deterministic history against one store.
pub struct Script {
    pub ports: PersistencePorts,
    ids: FakeId,
    clock: FakeClock,
    pub topic: Uuid,
}

impl Script {
    pub fn new(ports: PersistencePorts) -> Self {
        Self {
            ports,
            ids: FakeId::new(1, 1),
            clock: FakeClock::new(1_000),
            topic: Uuid::nil(),
        }
    }

    async fn open_topic(&self, commit: &dyn CommitPort, title: &str) -> Uuid {
        handle_open_topic(
            commit,
            &self.ids,
            &self.clock,
            &principal(OWNER),
            OpenTopicRequest {
                command_id: self.ids.next_uuid(),
                title: title.into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id
    }

    async fn membership(
        &self,
        commit: &dyn CommitPort,
        topic: Uuid,
        member: u128,
        action: MembershipAction,
    ) {
        handle_membership(
            commit,
            self.ports.access.clone(),
            &self.ids,
            &self.clock,
            &principal(OWNER),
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

    /// Fixture events go straight to the store: they restrict nothing.
    async fn append(&self, event: DomainEvent, stream: Uuid, writes: Vec<ContentWrite>) {
        self.ports
            .commit
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version: 0,
                }],
                events: vec![RecordedDomainEvent {
                    header: ideapot_kernel::hashchain::EventHeader {
                        schema_version: 1,
                        event_id: self.ids.next_event_id(),
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: principal(OWNER).actor,
                        recorded_at: 1,
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: writes,
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key: self.ids.next_uuid(),
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .unwrap();
    }

    async fn register(&self, material: u128, audience: MaterialAudience) {
        let base = material * 10;
        self.append(
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                material_id: id(material),
                topic_id: self.topic,
                title: reference(base + 1),
                body: reference(base + 2),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience,
                registered_by: id(OWNER),
                attachment: None,
                offline: None,
                connector: None,
            }),
            id(material),
            vec![
                ContentWrite {
                    reference: reference(base + 1),
                    body: "Memo title".into(),
                },
                ContentWrite {
                    reference: reference(base + 2),
                    body: "Memo body".into(),
                },
            ],
        )
        .await;
    }

    /// What the dump already holds: a topic with three members, two materials,
    /// one share of the first to member B.
    pub async fn stage_a(&mut self, commit: &dyn CommitPort) {
        self.topic = self.open_topic(commit, "Topic").await;
        for member in [MEMBER_B, MEMBER_C] {
            self.membership(commit, self.topic, member, MembershipAction::Admit)
                .await;
        }
        self.register(SHARED_MATERIAL, MaterialAudience::Registrant)
            .await;
        self.register(WITHDRAWN_MATERIAL, MaterialAudience::TopicMembers)
            .await;
        let shared = ideapot_domain::sharing::decide_share(
            &ShareState::default(),
            ShareItems {
                share_id: id(SHARE),
                topic_id: self.topic,
                sharer: id(OWNER),
                recipients: vec![id(MEMBER_B)],
                item: SharedItem::Material {
                    material_id: id(SHARED_MATERIAL),
                },
            },
        )
        .unwrap();
        self.append(DomainEvent::ItemShared(shared), id(SHARE), vec![])
            .await;
    }

    /// Restrictions after the dump: stop the share, remove C, withdraw a material.
    pub async fn stage_b(&self, commit: &dyn CommitPort) {
        handle_stop_sharing(
            StopSharingPorts {
                commit,
                reads: self.ports.workbench.clone(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(OWNER),
            ideapot_wire::sharing::StopSharingWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                share_id: id(SHARE),
            },
        )
        .await
        .unwrap();
        self.membership(commit, self.topic, MEMBER_C, MembershipAction::Remove)
            .await;
        self.owner_workbench_command(
            commit,
            ideapot_wire::workbench::WorkbenchActionWire::WithdrawMaterial {
                material_id: id(WITHDRAWN_MATERIAL),
                reason: "Private reason that must never reach the record".into(),
            },
        )
        .await;
    }

    /// The registrant asks, through the real service, for the deletion of a
    /// material's original text. `commit` must be a recording port: the
    /// request is refused without a verified record.
    pub async fn request_deletion(&self, commit: &dyn CommitPort, material: u128) {
        self.try_request_deletion(commit, material).await.unwrap();
    }

    /// [`Self::request_deletion`] with the service's answer, for a commit
    /// that is made to fail.
    pub async fn try_request_deletion(
        &self,
        commit: &dyn CommitPort,
        material: u128,
    ) -> Result<(), WorkbenchError> {
        self.try_owner_workbench_command(
            commit,
            ideapot_wire::workbench::WorkbenchActionWire::RequestMaterialDeletion {
                material_id: id(material),
            },
        )
        .await
        .map(|_| ())
    }

    /// One workbench command of the owner on the scenario's topic, through
    /// the real service.
    async fn owner_workbench_command(
        &self,
        commit: &dyn CommitPort,
        action: ideapot_wire::workbench::WorkbenchActionWire,
    ) {
        self.try_owner_workbench_command(commit, action)
            .await
            .unwrap();
    }

    async fn try_owner_workbench_command(
        &self,
        commit: &dyn CommitPort,
        action: ideapot_wire::workbench::WorkbenchActionWire,
    ) -> Result<ideapot_wire::workbench::WorkbenchResultWire, WorkbenchError> {
        let blobs = MemoryBlobStore::new();
        let extraction = StubExtractionPort::new();
        handle_workbench(
            WorkbenchCommandPorts {
                commit,
                reads: self.ports.workbench.clone(),
                access: self.ports.access.clone(),
                blobs: &blobs,
                content_store: self.ports.content.as_ref(),
                extraction: &extraction,
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(OWNER),
            ideapot_wire::workbench::WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    /// A topic that only exists after the dump, with a member admitted and removed.
    pub async fn stage_c(&self, commit: &dyn CommitPort) -> Uuid {
        let topic = self.open_topic(commit, "Later topic").await;
        self.membership(commit, topic, MEMBER_D, MembershipAction::Admit)
            .await;
        self.membership(commit, topic, MEMBER_D, MembershipAction::Remove)
            .await;
        topic
    }

    pub async fn received_by_b(&self) -> usize {
        SharingService::new(
            self.ports.workbench.clone(),
            self.ports.sessions.clone(),
            self.ports.content.clone(),
        )
        .received(id(MEMBER_B), self.topic)
        .await
        .unwrap()
        .len()
    }

    pub async fn member_allowed(&self, member: u128) -> bool {
        let snapshot = self
            .ports
            .access
            .topic_access_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap();
        AccessService::<dyn AccessReadPort>::topic_decision(id(member), &snapshot).allowed
    }

    /// A withdrawn material stays readable to the topic but is marked
    /// withdrawn and excluded from every analysis and citation path; that
    /// exclusion is the restriction a replay must restore.
    pub async fn material_excluded_for_b(&self) -> bool {
        TopicWorkbenchService::new(
            self.ports.workbench.clone(),
            self.ports.access.clone(),
            self.ports.content.clone(),
            Arc::new(FakeClock::new(1)),
        )
        .material(id(MEMBER_B), self.topic, id(WITHDRAWN_MATERIAL), None)
        .await
        .expect("the topic member can still read the material")
        .material
        .excluded
    }

    /// Whether `member` can read the body of `material` through the real
    /// service: a material whose deletion was requested answers `NotFound`
    /// there (its read is pending, body-free), so `true` means a readable body.
    pub async fn material_readable(&self, member: u128, material: u128) -> bool {
        TopicWorkbenchService::new(
            self.ports.workbench.clone(),
            self.ports.access.clone(),
            self.ports.content.clone(),
            Arc::new(FakeClock::new(1)),
        )
        .material(id(member), self.topic, id(material), None)
        .await
        .is_ok()
    }

    /// Every event of the ledger, in order.
    pub async fn all_events(&self) -> Vec<RecordedDomainEvent> {
        let mut after = LedgerPosition::ZERO;
        let mut events = Vec::new();
        loop {
            let batch = self
                .ports
                .reader
                .load_events_after_global(after, &EventScope::All)
                .await
                .unwrap();
            let Some(last) = batch.events.last() else {
                break;
            };
            after = last.cursor;
            events.extend(batch.events.into_iter().map(|e| e.recorded));
        }
        events
    }
}

/// Fresh ids and clock for replay events (disjoint from the script's ids).
pub struct Replayer {
    ids: FakeId,
    clock: FakeClock,
}

impl Default for Replayer {
    fn default() -> Self {
        Self {
            ids: FakeId::new(5_000, 5_000),
            clock: FakeClock::new(9_000),
        }
    }
}

impl Replayer {
    pub fn ports<'a>(
        &'a self,
        store: &'a PersistencePorts,
        commit: &'a dyn CommitPort,
    ) -> ReplayPorts<'a> {
        ReplayPorts {
            commit,
            ledger: store.reader.as_ref(),
            approvals: store.data_processing.as_ref(),
            ids: &self.ids,
            clock: &self.clock,
        }
    }

    /// Replay through the store's own, undecorated commit port.
    pub fn plain<'a>(&'a self, store: &'a PersistencePorts) -> ReplayPorts<'a> {
        self.ports(store, store.commit.as_ref())
    }
}

/// The full history behind the recording decorator, and its record.
pub struct Full {
    pub script: Script,
    pub record: Arc<MemoryRecoveryRecord>,
    pub later_topic: Uuid,
}

pub async fn full_run(ports: PersistencePorts) -> Full {
    let mut script = Script::new(ports);
    let record = Arc::new(MemoryRecoveryRecord::default());
    record.init(id(0x1318)).await.unwrap();
    let commit = RecordingCommitPort::new(script.ports.commit.clone(), record.clone());
    script.stage_a(&commit).await;
    script.stage_b(&commit).await;
    let later_topic = script.stage_c(&commit).await;
    Full {
        script,
        record,
        later_topic,
    }
}

/// The old dump: only stage A, same ids.
pub async fn dump(ports: PersistencePorts) -> Script {
    let mut script = Script::new(ports);
    let commit = script.ports.commit.clone();
    script.stage_a(commit.as_ref()).await;
    script
}

pub async fn effects_of_record(
    record: &MemoryRecoveryRecord,
) -> Vec<crate::recovery::RecoveryEffect> {
    gate(record, None).await.unwrap().effects()
}

/// Old state plus the record of later restrictions: the share stop, member
/// removal and material withdrawal are applied and denied through the real
/// service checks; a second apply applies nothing; the replay never appends to
/// the record; a topic created after the dump stays absent.
///
/// `fresh` hands out a new, empty store each call (the first call serves the
/// full history, the second the old dump); a store may be retired once the
/// next one is requested.
pub async fn recovery_replay_scenario<F, Fut>(fresh: F)
where
    F: Fn() -> Fut,
    Fut: Future<Output = PersistencePorts>,
{
    let full = full_run(fresh().await).await;
    let effects = effects_of_record(&full.record).await;
    assert_eq!(effects.len(), 4);
    let topic = full.script.topic;
    let later_topic = full.later_topic;
    let record = full.record.clone();
    drop(full.script);

    let old = dump(fresh().await).await;
    assert_eq!(old.topic, topic);
    let replayer = Replayer::default();

    // The restored dump still grants everything.
    assert_eq!(old.received_by_b().await, 1);
    assert!(old.member_allowed(MEMBER_C).await);
    assert!(!old.material_excluded_for_b().await);
    assert_eq!(
        count_pending(replayer.plain(&old.ports), &effects)
            .await
            .unwrap(),
        3
    );

    let events_before = old.all_events().await.len();
    let record_before = record.segments();
    let report = replay(replayer.plain(&old.ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 3,
            skipped: 0,
            noop: 1
        }
    );

    // The restrictions hold through the real checks.
    assert_eq!(old.received_by_b().await, 0, "the share is stopped");
    assert!(!old.member_allowed(MEMBER_C).await, "C is removed");
    assert!(old.member_allowed(MEMBER_B).await, "B is untouched");
    assert!(
        old.material_excluded_for_b().await,
        "the material is withdrawn"
    );

    // Exactly three new events; nothing for the topic created after the dump.
    let events = old.all_events().await;
    assert_eq!(events.len(), events_before + 3);
    assert!(events.iter().all(|e| e.header.stream_id != later_topic));

    // Replay is idempotent and never appends to the record.
    let again = replay(replayer.plain(&old.ports), &effects).await.unwrap();
    assert_eq!(
        again,
        ReplayReport {
            applied: 0,
            skipped: 3,
            noop: 1
        }
    );
    assert_eq!(
        count_pending(replayer.plain(&old.ports), &effects)
            .await
            .unwrap(),
        0
    );
    assert_eq!(old.all_events().await.len(), events_before + 3);
    assert_eq!(record.segments(), record_before);
}

/// A backup taken before a deletion request, plus the record that holds the
/// request: the replay writes the request back for the person the record names
/// (the cause kept as causation), the removal pass takes the text of that
/// material out of the restored store and leaves the unrelated material's text,
/// and a second run applies and changes nothing. The record is never appended
/// to, and the durable position of the effect in it is the record's head.
///
/// `fresh` hands out a new, empty store and its deleting role each call (the
/// first call serves the full history, the second the old dump).
pub async fn recovery_deletion_scenario<F, Fut>(fresh: F)
where
    F: Fn() -> Fut,
    Fut: Future<Output = (PersistencePorts, Arc<dyn ContentEraserPort>)>,
{
    let (full_ports, _) = fresh().await;
    let mut script = Script::new(full_ports);
    let record = Arc::new(MemoryRecoveryRecord::default());
    record.init(id(0x1318)).await.unwrap();
    let commit = RecordingCommitPort::new(script.ports.commit.clone(), record.clone());
    script.stage_a(&commit).await;
    script.request_deletion(&commit, WITHDRAWN_MATERIAL).await;
    let topic = script.topic;
    drop(script);

    let verified = gate(record.as_ref(), None).await.unwrap();
    let effects = verified.effects();
    // The request's effect, then the receipt of its accepted commit.
    assert_eq!(effects.len(), 2);
    assert_eq!(effects[0].kind, EffectKind::MaterialDeletionRequested);
    assert_eq!(effects[1].kind, EffectKind::RequestAccepted);
    let cause = effects[0].cause_event_id;
    assert_eq!(effects[1].cause_event_id, cause);
    let positions = verified.deletion_positions();
    assert_eq!(positions.len(), 1);
    assert_eq!(
        (
            positions[0].cause_event_id,
            positions[0].material_id,
            positions[0].topic_id
        ),
        (cause, id(WITHDRAWN_MATERIAL), topic)
    );
    assert_ne!(
        positions[0].head(),
        verified.head,
        "the receipt follows the effect in its own segment"
    );
    assert_eq!(
        verified.deletion_head(),
        Some(verified.head),
        "the deletion head reaches the receipt"
    );

    let (old_ports, eraser) = fresh().await;
    let old = dump(old_ports).await;
    assert_eq!(old.topic, topic);
    let (deleted_title, deleted_body) = material_refs(WITHDRAWN_MATERIAL);
    let (kept_title, kept_body) = material_refs(SHARED_MATERIAL);
    let replayer = Replayer::default();
    let replay_ports = replayer.plain(&old.ports);
    let erasure = RestoredErasurePorts {
        replay: replay_ports,
        workbench: old.ports.workbench.as_ref(),
        sessions: old.ports.sessions.as_ref(),
        text: eraser.as_ref(),
        blobs: None,
    };

    // The restored backup still holds both texts and no request.
    for reference in [&deleted_title, &deleted_body, &kept_title, &kept_body] {
        assert!(eraser.get(reference).await.unwrap().is_some());
    }
    let missing = confirm_deletions(replay_ports, &effects).await.unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(
        missing[0].reflected,
        Reflected::Missing,
        "the receipt proves the request, so the replay applies it"
    );
    assert!(!missing[0].reflected.is_durable());
    assert_eq!(missing[0].request_event_id, None);
    assert_eq!(count_pending(replay_ports, &effects).await.unwrap(), 1);
    assert_eq!(count_unerased(erasure, &effects).await.unwrap(), 0);
    assert!(matches!(
        erase_restored(erasure, &effects).await,
        Err(ReplayError::Inconsistent(_))
    ));
    assert!(old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);
    assert!(old.material_readable(OWNER, SHARED_MATERIAL).await);

    let events_before = old.all_events().await.len();
    let record_before = record.segments();
    let report = replay(replay_ports, &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    let events = old.all_events().await;
    assert_eq!(events.len(), events_before + 1);
    let request = events
        .iter()
        .find(|e| matches!(e.event, DomainEvent::MaterialDeletionRequested(_)))
        .unwrap();
    assert_eq!(request.header.causation_id, cause);
    assert_eq!(request.header.correlation_id, cause);
    assert_ne!(request.header.event_id, cause);
    assert_eq!(request.header.actor.kind, ActorKind::System);
    match &request.event {
        DomainEvent::MaterialDeletionRequested(event) => {
            assert_eq!(event.requested_by, id(OWNER));
            assert_eq!(event.material_id, id(WITHDRAWN_MATERIAL));
            assert_eq!(event.topic_id, topic);
        }
        _ => unreachable!(),
    }
    let replayed = confirm_deletions(replay_ports, &effects).await.unwrap();
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].reflected, Reflected::Replayed);
    assert!(replayed[0].reflected.is_durable());
    assert_eq!(replayed[0].request_event_id, Some(request.header.event_id));
    assert_eq!(replayed[0].stream_version, Some(2));
    assert_eq!(
        (
            replayed[0].cause_event_id,
            replayed[0].material_id,
            replayed[0].topic_id
        ),
        (cause, id(WITHDRAWN_MATERIAL), topic)
    );

    // The request restricts, but the restored text is still stored until the
    // removal pass has run.
    assert_eq!(count_pending(replay_ports, &effects).await.unwrap(), 0);
    assert_eq!(count_unerased(erasure, &effects).await.unwrap(), 1);
    assert!(!old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);
    assert!(old.material_readable(OWNER, SHARED_MATERIAL).await);
    let erased = erase_restored(erasure, &effects).await.unwrap();
    assert_eq!(erased.len(), 1);
    assert!(erased[0].confirmed());
    assert!(erased[0].texts_removed && erased[0].blobs_removed);
    assert_eq!(erased[0].cause_event_id, cause);
    assert_eq!(erased[0].request_event_id, request.header.event_id);
    assert_eq!(erased[0].material_id, id(WITHDRAWN_MATERIAL));
    assert_eq!(erased[0].trace, TraceStatus::Complete);

    // Only the deleted material's text is gone, and it is recorded as erased.
    for reference in [&deleted_title, &deleted_body] {
        assert_eq!(eraser.get(reference).await.unwrap(), None);
    }
    assert_eq!(
        eraser
            .erased(&[deleted_title.clone(), deleted_body.clone()])
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        eraser.get(&kept_title).await.unwrap().as_deref(),
        Some("Memo title")
    );
    assert_eq!(
        eraser.get(&kept_body).await.unwrap().as_deref(),
        Some("Memo body")
    );
    assert_eq!(count_unerased(erasure, &effects).await.unwrap(), 0);
    assert!(!old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);
    assert!(old.material_readable(OWNER, SHARED_MATERIAL).await);

    // A second run applies nothing, removes the same, and the record is untouched.
    let again = replay(replay_ports, &effects).await.unwrap();
    assert_eq!(
        again,
        ReplayReport {
            applied: 0,
            skipped: 1,
            noop: 0
        }
    );
    let erased_again = erase_restored(erasure, &effects).await.unwrap();
    assert_eq!(erased_again, erased);
    assert_eq!(count_pending(replay_ports, &effects).await.unwrap(), 0);
    assert_eq!(count_unerased(erasure, &effects).await.unwrap(), 0);
    assert_eq!(old.all_events().await.len(), events_before + 1);
    assert_eq!(record.segments(), record_before);
}

/// What the commit port in front of the real one does with the next batch
/// that carries a deletion request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    /// A version conflict: nothing was applied.
    Conflict,
    /// The result is unknown.
    Unavailable,
    /// The commit never returns; the caller's future is dropped instead.
    Hang,
}

struct FaultingCommit {
    inner: Arc<dyn CommitPort>,
    next: Mutex<Option<Fault>>,
    /// Notified once a batch reached a `Hang`.
    reached: Notify,
}

impl FaultingCommit {
    fn new(inner: Arc<dyn CommitPort>) -> Self {
        Self {
            inner,
            next: Mutex::new(None),
            reached: Notify::new(),
        }
    }

    fn arm(&self, fault: Fault) {
        *self.next.lock() = Some(fault);
    }
}

#[async_trait]
impl CommitPort for FaultingCommit {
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
        let carries_request = batch
            .events
            .iter()
            .any(|recorded| matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_)));
        let fault = if carries_request {
            let mut next = self.next.lock();
            next.take()
        } else {
            None
        };
        match fault {
            None => self.inner.commit(batch).await,
            Some(Fault::Conflict) => Err(PortError::Conflict),
            Some(Fault::Unavailable) => Err(PortError::Unavailable("injected failure".into())),
            Some(Fault::Hang) => {
                self.reached.notify_one();
                std::future::pending().await
            }
        }
    }

    fn records_restrictions(&self) -> bool {
        self.inner.records_restrictions()
    }
}

/// The record, able to refuse every append that holds only commit outcomes:
/// a commit that succeeded whose receipt could not be written.
struct FlakyOutcomes {
    inner: Arc<MemoryRecoveryRecord>,
    refuse_outcomes: AtomicBool,
}

#[async_trait]
impl RecoveryRecordPort for FlakyOutcomes {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        self.inner.init(installation_id).await
    }

    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        if self.refuse_outcomes.load(Ordering::SeqCst)
            && effects.iter().all(|effect| effect.kind.is_outcome())
        {
            return Err(RecoveryRecordError::Unavailable("injected failure".into()));
        }
        self.inner.append(effects).await
    }

    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        self.inner.head().await
    }

    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        self.inner.read_all().await
    }
}

/// A restore must not erase, or open, on a deletion request nobody proved
/// (8.14). Through a real `RecordingCommitPort` over a commit port that can
/// fail, five requests are made after the backup:
///
/// 1. `WITHDRAWN_MATERIAL`, refused with a version conflict (`Rejected`);
/// 2. the same, the commit fails with an unknown result (no outcome);
/// 3. the same, the server function is cancelled in the commit (no outcome);
/// 4. `SHARED_MATERIAL`, accepted (`Accepted`);
/// 5. `WITHDRAWN_MATERIAL`, committed, but its receipt could not be written
///    (no outcome, the event is in the live ledger).
///
/// The old dump restored with that record is refused before anything is
/// written or erased (3 unproven requests); the refusal alone is a noop that
/// leaves the text readable; the accepted request is applied and its text
/// removed; `resolve_unproven` against the live ledger settles the rest (the
/// committed one accepted, the others refused only with the writers stopped,
/// never by an event a replay wrote), and the resolved record restores.
///
/// `fresh` hands out a new, empty store and its deleting role each call (the
/// first call serves the live history, the second the old dump).
pub async fn recovery_unaccepted_scenario<F, Fut>(fresh: F)
where
    F: Fn() -> Fut,
    Fut: Future<Output = (PersistencePorts, Arc<dyn ContentEraserPort>)>,
{
    let (live_ports, _) = fresh().await;
    let live_reader = live_ports.reader.clone();
    let mut script = Script::new(live_ports);
    let memory = Arc::new(MemoryRecoveryRecord::default());
    memory.init(id(0x1418)).await.unwrap();
    let flaky = Arc::new(FlakyOutcomes {
        inner: memory.clone(),
        refuse_outcomes: AtomicBool::new(false),
    });
    let faulting = Arc::new(FaultingCommit::new(script.ports.commit.clone()));
    let commit = RecordingCommitPort::new(faulting.clone(), flaky.clone());
    script.stage_a(&commit).await;

    // 1. A version conflict: nothing was applied.
    faulting.arm(Fault::Conflict);
    assert!(script
        .try_request_deletion(&commit, WITHDRAWN_MATERIAL)
        .await
        .is_err());
    // 2. A failed commit whose outcome is unknown.
    faulting.arm(Fault::Unavailable);
    assert!(script
        .try_request_deletion(&commit, WITHDRAWN_MATERIAL)
        .await
        .is_err());
    // 3. A cancelled server function: the future is dropped inside the commit.
    faulting.arm(Fault::Hang);
    {
        let cancelled = script.try_request_deletion(&commit, WITHDRAWN_MATERIAL);
        tokio::pin!(cancelled);
        tokio::select! {
            _ = &mut cancelled => panic!("the commit must not return"),
            () = faulting.reached.notified() => {}
        }
    }
    // 4. An accepted request on the other material.
    script.request_deletion(&commit, SHARED_MATERIAL).await;
    // 5. A commit that succeeded; its receipt could not be written.
    flaky.refuse_outcomes.store(true, Ordering::SeqCst);
    script.request_deletion(&commit, WITHDRAWN_MATERIAL).await;
    flaky.refuse_outcomes.store(false, Ordering::SeqCst);
    let topic = script.topic;

    let verified = gate(memory.as_ref(), None).await.unwrap();
    let effects = verified.effects();
    assert_eq!(
        effects.iter().map(|effect| effect.kind).collect::<Vec<_>>(),
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestRejected,
            EffectKind::MaterialDeletionRequested,
            EffectKind::MaterialDeletionRequested,
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestAccepted,
            EffectKind::MaterialDeletionRequested,
        ]
    );
    assert_eq!(effects[1].cause_event_id, effects[0].cause_event_id);
    assert_eq!(effects[5].cause_event_id, effects[4].cause_event_id);
    let causes: std::collections::BTreeSet<Uuid> =
        effects.iter().map(|effect| effect.cause_event_id).collect();
    assert_eq!(causes.len(), 5, "five distinct requests");

    // The live ledger still knows which commit happened: settle on a copy of
    // the record (the live store is retired once the old dump is requested).
    let resolved_record = Arc::new(MemoryRecoveryRecord::default());
    import_chain(resolved_record.as_ref(), &verified)
        .await
        .unwrap();
    let first = resolve_unproven(
        resolved_record.as_ref(),
        live_reader.as_ref(),
        &effects,
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        first,
        Resolution {
            accepted: 1,
            rejected: 0,
            unresolved: 2
        },
        "the committed request is accepted; the other two stay open without --writers-stopped"
    );
    let after_first = gate(resolved_record.as_ref(), None).await.unwrap();
    assert_eq!(after_first.segments.len(), verified.segments.len() + 1);
    let second = resolve_unproven(
        resolved_record.as_ref(),
        live_reader.as_ref(),
        &after_first.effects(),
        true,
    )
    .await
    .unwrap();
    assert_eq!(
        second,
        Resolution {
            accepted: 0,
            rejected: 2,
            unresolved: 0
        }
    );
    let resolved = gate(resolved_record.as_ref(), None).await.unwrap();
    let resolved_effects = resolved.effects();
    let segments_resolved = resolved_record.segments();
    assert_eq!(
        resolve_unproven(
            resolved_record.as_ref(),
            live_reader.as_ref(),
            &resolved_effects,
            true
        )
        .await
        .unwrap(),
        Resolution::default()
    );
    assert_eq!(
        resolved_record.segments(),
        segments_resolved,
        "nothing is appended when nothing is left to settle"
    );

    // A refusal the live ledger contradicts (a `--writers-stopped` assertion
    // that proved wrong) is corrected by an acceptance, which always wins in a
    // restore; a refusal the ledger agrees with is left alone.
    let wrong = Arc::new(MemoryRecoveryRecord::default());
    import_chain(wrong.as_ref(), &verified).await.unwrap();
    wrong
        .append(&[RecoveryEffect::rejected_for(&effects[6])])
        .await
        .unwrap();
    let wrong_effects = gate(wrong.as_ref(), None).await.unwrap().effects();
    assert_eq!(
        resolve_unproven(wrong.as_ref(), live_reader.as_ref(), &wrong_effects, false)
            .await
            .unwrap(),
        Resolution {
            accepted: 1,
            rejected: 0,
            unresolved: 2
        }
    );
    let corrected = gate(wrong.as_ref(), None).await.unwrap().effects();
    assert_eq!(
        corrected.last().map(|e| e.kind),
        Some(EffectKind::RequestAccepted)
    );
    assert_eq!(
        corrected.last().map(|e| e.cause_event_id),
        Some(effects[6].cause_event_id)
    );

    // The old dump: both materials stored and readable, no request.
    let (old_ports, eraser) = fresh().await;
    let old = dump(old_ports).await;
    assert_eq!(old.topic, topic);
    let (wd_title, wd_body) = material_refs(WITHDRAWN_MATERIAL);
    let (sh_title, sh_body) = material_refs(SHARED_MATERIAL);
    let replayer = Replayer::default();
    let replay_ports = replayer.plain(&old.ports);
    let erasure = RestoredErasurePorts {
        replay: replay_ports,
        workbench: old.ports.workbench.as_ref(),
        sessions: old.ports.sessions.as_ref(),
        text: eraser.as_ref(),
        blobs: None,
    };
    let events_before = old.all_events().await.len();

    // The record as it stands: three requests are unproven, so the restore
    // writes nothing, erases nothing and says it cannot be opened.
    assert_eq!(count_unproven(replay_ports, &effects).await.unwrap(), 3);
    assert_eq!(count_pending(replay_ports, &effects).await.unwrap(), 4);
    assert_eq!(
        replay(replay_ports, &effects).await,
        Err(ReplayError::Unproven(3))
    );
    assert_eq!(
        restore_apply(replay_ports, erasure, &effects).await,
        Err(ReplayError::Unproven(3))
    );
    assert_eq!(old.all_events().await.len(), events_before);
    for reference in [&wd_title, &wd_body, &sh_title, &sh_body] {
        assert!(eraser.get(reference).await.unwrap().is_some());
    }
    assert!(old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);
    assert!(old.material_readable(OWNER, SHARED_MATERIAL).await);

    // The refused request alone is a noop: nothing is written, the text stays.
    let refused = restore_apply(replay_ports, erasure, &effects[..2])
        .await
        .unwrap();
    assert_eq!(
        refused.report,
        ReplayReport {
            applied: 0,
            skipped: 0,
            noop: 1
        }
    );
    assert_eq!(refused.erased, 0);
    assert_eq!(old.all_events().await.len(), events_before);
    assert!(old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);
    assert!(eraser.get(&wd_body).await.unwrap().is_some());

    // The accepted request the backup lacks is applied and its text removed.
    let accepted = restore_apply(replay_ports, erasure, &effects[4..6])
        .await
        .unwrap();
    assert_eq!(
        accepted.report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    assert_eq!(accepted.erased, 1);
    assert_eq!(old.all_events().await.len(), events_before + 1);
    assert!(!old.material_readable(OWNER, SHARED_MATERIAL).await);
    for reference in [&sh_title, &sh_body] {
        assert_eq!(eraser.get(reference).await.unwrap(), None);
    }
    assert!(old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);
    for reference in [&wd_title, &wd_body] {
        assert!(eraser.get(reference).await.unwrap().is_some());
    }

    // The whole record is still refused for the three that stay unproven.
    assert_eq!(
        replay(replay_ports, &effects).await,
        Err(ReplayError::Unproven(3))
    );
    assert_eq!(old.all_events().await.len(), events_before + 1);
    assert!(old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);

    // Resolved against the live ledger, the record restores: the committed
    // request is applied and removed, the refused and cancelled ones are noops.
    assert_eq!(
        count_unproven(replay_ports, &resolved_effects)
            .await
            .unwrap(),
        0
    );
    let restored = restore_apply(replay_ports, erasure, &resolved_effects)
        .await
        .unwrap();
    assert_eq!(
        restored.report,
        ReplayReport {
            applied: 1,
            skipped: 1,
            noop: 3
        }
    );
    assert_eq!(restored.erased, 2);
    assert_eq!(old.all_events().await.len(), events_before + 2);
    assert!(!old.material_readable(OWNER, WITHDRAWN_MATERIAL).await);
    assert!(!old.material_readable(OWNER, SHARED_MATERIAL).await);
    for reference in [&wd_title, &wd_body, &sh_title, &sh_body] {
        assert_eq!(eraser.get(reference).await.unwrap(), None);
    }
    assert_eq!(
        count_pending(replay_ports, &resolved_effects)
            .await
            .unwrap(),
        0
    );
    assert_eq!(count_unerased(erasure, &resolved_effects).await.unwrap(), 0);

    // An event a replay wrote is not evidence of the original commit: against
    // this restored ledger the unsettled requests stay open.
    let untouched = Arc::new(MemoryRecoveryRecord::default());
    import_chain(untouched.as_ref(), &verified).await.unwrap();
    assert_eq!(
        resolve_unproven(
            untouched.as_ref(),
            old.ports.reader.as_ref(),
            &effects,
            false
        )
        .await
        .unwrap(),
        Resolution {
            accepted: 0,
            rejected: 0,
            unresolved: 3
        }
    );
    assert_eq!(untouched.segments().len(), verified.segments.len());

    // The restores never wrote to the record.
    assert_eq!(memory.segments(), verified.segments);
}
