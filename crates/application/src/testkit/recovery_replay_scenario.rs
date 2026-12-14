// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared recovery-replay scenario (13.18): one deterministic history that the
//! memory, Turso and PostgreSQL backends all run (ticket conformance).
//!
//! The history is split in stages so a shorter run is the "old dump" of a
//! longer one (same ids): stage A is what the dump holds, stage B the
//! restrictions applied after the backup, stage C a topic that only exists
//! after the backup.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{future::Future, sync::Arc};

use super::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    conformance::persistence::PersistencePorts,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use crate::ports::realtime::EventScope;
use crate::recovery_replay::{count_pending, gate, replay, ReplayPorts, ReplayReport};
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
                action: ideapot_wire::workbench::WorkbenchActionWire::WithdrawMaterial {
                    material_id: id(WITHDRAWN_MATERIAL),
                    reason: "Private reason that must never reach the record".into(),
                },
            },
        )
        .await
        .unwrap();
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
