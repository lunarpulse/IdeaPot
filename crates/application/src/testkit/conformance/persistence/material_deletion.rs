// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The request to delete the original of a material, whatever channel it came
//! through, through the real command and read services over each backend's ports: who
//! may ask, what an accepted request writes and records, what a refused or
//! repeated one leaves untouched, what no reader or reuse path gets back, and
//! how a request races a read and a reuse.

mod erasure;

use super::officialization::officialization_events;
use super::*;
use crate::recovery::{EffectKind, RecoveryEffect};
use crate::recovery_replay::{
    count_pending, count_unproven, replay as replay_record, ReplayError, ReplayPorts, ReplayReport,
};
use crate::services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts};
use crate::services::workbench::{TopicWorkbenchService, WorkbenchError};
use crate::testkit::{
    blob_memory::MemoryBlobStore,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use crate::{MaterialAudience, RecordingCommitPort};
use ideapot_wire::workbench::{
    MaterialCitationWire, MaterialReadWire, WorkbenchActionWire, WorkbenchCommandWire,
    WorkbenchResultWire,
};

pub(super) const TOPIC: Uuid = Uuid::from_u128(0x81000);
/// Two versions; the request is made on it.
const FIRST: Uuid = Uuid::from_u128(0x81010);
/// Unrelated to every request: must stay usable throughout.
const CONTROL: Uuid = Uuid::from_u128(0x81020);
/// Only its registrant can see it.
const ONLY_ME: Uuid = Uuid::from_u128(0x81030);
/// Read by the registrant while an administrator asks.
const READ_BY_OWNER: Uuid = Uuid::from_u128(0x81040);
/// Read by a plain member while the registrant asks.
const READ_BY_READER: Uuid = Uuid::from_u128(0x81050);
/// Cited by a claim while a request commits.
const CITED: Uuid = Uuid::from_u128(0x81060);
/// Asked about while the recovery record or the commit fails.
const FAILING: Uuid = Uuid::from_u128(0x81070);

pub(super) fn human(account: Uuid) -> crate::Principal {
    crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: account.to_string(),
        },
    }
}

pub(super) fn reference(content: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(content),
        version,
    }
}

pub(super) async fn append(
    p: &PersistencePorts,
    owner: Uuid,
    identity: u128,
    stream: Uuid,
    version: u64,
    events: Vec<DomainEvent>,
    writes: Vec<ContentWrite>,
) {
    let mut candidate = batch(owner, identity, &[(stream, version, events.len())]);
    candidate.content_writes = writes;
    officialization_events(&mut candidate, events);
    p.commit
        .commit(candidate)
        .await
        .expect("material_deletion: fixture");
}

pub(super) async fn register(
    p: &PersistencePorts,
    owner: Uuid,
    identity: u128,
    material: Uuid,
    audience: MaterialAudience,
) {
    let base = material.as_u128() * 16;
    append(
        p,
        owner,
        identity,
        material,
        0,
        vec![DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: TOPIC,
            title: reference(base + 1, 1),
            body: reference(base + 2, 1),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        })],
        vec![
            ContentWrite {
                reference: reference(base + 1, 1),
                body: "Memo title".into(),
            },
            ContentWrite {
                reference: reference(base + 2, 1),
                body: "Memo body".into(),
            },
        ],
    )
    .await;
}

/// The commands and the recovery record of one run, cloneable into a read
/// that fires a request from inside it.
#[derive(Clone)]
pub(super) struct Rig {
    pub(super) commit: Arc<dyn CommitPort>,
    pub(super) workbench: Arc<dyn WorkbenchReadPort>,
    pub(super) access: Arc<dyn AccessReadPort>,
    pub(super) content: Arc<dyn ContentStorePort>,
    pub(super) recorder: Arc<MemoryRecoveryRecord>,
    pub(super) ids: Arc<FakeId>,
}

impl Rig {
    pub(super) async fn send(
        &self,
        who: Uuid,
        command: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.send_in(TOPIC, who, command, action).await
    }

    /// The same command on another topic of the same store.
    pub(super) async fn send_in(
        &self,
        topic: Uuid,
        who: Uuid,
        command: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        let recording = RecordingCommitPort::new(self.commit.clone(), self.recorder.clone());
        Box::pin(crate::handle_workbench(
            crate::WorkbenchCommandPorts {
                commit: &recording,
                reads: self.workbench.clone(),
                access: self.access.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.content.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: self.ids.as_ref(),
                clock: &FakeClock::new(81),
            },
            &human(who),
            WorkbenchCommandWire {
                command_id: fixture_uuid(command),
                topic_id: topic,
                action,
            },
        ))
        .await
    }

    fn service(&self, content: Arc<dyn ContentStorePort>) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.workbench.clone(),
            self.access.clone(),
            content,
            Arc::new(FakeClock::new(82)),
        )
    }
}

pub(super) fn delete(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    }
}

fn claim(evidence: &[(Uuid, u64)]) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: "Claim".into(),
        form: "Insight".into(),
        state: "Verified fact".into(),
        evidence: evidence
            .iter()
            .map(|(material_id, version)| MaterialCitationWire {
                material_id: *material_id,
                version: *version,
            })
            .collect(),
        condition: None,
        scope: Some("This topic".into()),
        review_result: Some("Reviewed source".into()),
        interprets: Vec::new(),
    }
}

async fn stream_len(p: &PersistencePorts, stream: Uuid) -> usize {
    p.reader
        .load_events(stream)
        .await
        .expect("material_deletion: stream read")
        .len()
}

async fn total(p: &PersistencePorts) -> usize {
    replay(p, "material_deletion: total").await.events.len()
}

/// The event id of the deletion request on `material`, if it has one.
pub(super) async fn request_event(p: &PersistencePorts, material: Uuid) -> Option<(Uuid, Uuid)> {
    p.reader
        .load_events(material)
        .await
        .expect("material_deletion: stream read")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialDeletionRequested(event) => {
                Some((recorded.header.event_id, event.requested_by))
            }
            _ => None,
        })
}

/// Fires `fire` the first time `target` is read, then serves the read.
struct FireOnRead {
    inner: Arc<dyn ContentStorePort>,
    target: ContentRef,
    fire: tokio::sync::Mutex<Option<Pin<Box<dyn Future<Output = ()> + Send>>>>,
}

#[async_trait]
impl ContentStorePort for FireOnRead {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if *reference == self.target {
            let fire = self.fire.lock().await.take();
            if let Some(fire) = fire {
                fire.await;
            }
        }
        self.inner.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.inner.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.inner.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.inner.finish_reclaim(key).await
    }
    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.inner.reservation(key).await
    }
}

/// Commits one competing batch just before the judged one, as a request that
/// won the race would.
struct CompetingFirst {
    inner: Arc<dyn CommitPort>,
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
        topic_guard: Option<&crate::TopicSnapshotGuard>,
        expected_versions: &[crate::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, crate::ports::PortError> {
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

pub(super) async fn material_deletion(
    h: &impl PersistenceHarness,
    owner: Uuid,
    reader: Uuid,
    admin: Uuid,
    transcript: &mut String,
) {
    let stranger = Uuid::from_u128(0x81f01);
    let p = h.fresh().await;
    // Fixture: a topic of three members, and seven materials of the owner.
    append(
        &p,
        owner,
        0x81001,
        TOPIC,
        0,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: TOPIC,
                owner_id: owner,
                title: reference(0x81f10, 1),
                purpose: reference(0x81f11, 1),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: reader,
            }),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: admin,
            }),
        ],
        vec![
            ContentWrite {
                reference: reference(0x81f10, 1),
                body: "Topic".into(),
            },
            ContentWrite {
                reference: reference(0x81f11, 1),
                body: "Purpose".into(),
            },
        ],
    )
    .await;
    for (index, (material, audience)) in [
        (FIRST, MaterialAudience::TopicMembers),
        (CONTROL, MaterialAudience::TopicMembers),
        (ONLY_ME, MaterialAudience::Registrant),
        (READ_BY_OWNER, MaterialAudience::TopicMembers),
        (READ_BY_READER, MaterialAudience::TopicMembers),
        (CITED, MaterialAudience::TopicMembers),
        (FAILING, MaterialAudience::TopicMembers),
    ]
    .into_iter()
    .enumerate()
    {
        register(&p, owner, 0x81100 + index as u128, material, audience).await;
    }
    let first_base = FIRST.as_u128() * 16;
    append(
        &p,
        owner,
        0x81200,
        FIRST,
        1,
        vec![DomainEvent::MaterialRevised(crate::MaterialRevised {
            schema_version: 1,
            material_id: FIRST,
            topic_id: TOPIC,
            version: 2,
            body: reference(first_base + 2, 2),
            reason: reference(first_base + 3, 1),
            revised_by: owner,
            attachment: None,
            connector: None,
        })],
        vec![
            ContentWrite {
                reference: reference(first_base + 2, 2),
                body: "Memo body, second version".into(),
            },
            ContentWrite {
                reference: reference(first_base + 3, 1),
                body: "Revised".into(),
            },
        ],
    )
    .await;

    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder
        .init(Uuid::from_u128(0x8101))
        .await
        .expect("material_deletion: record genesis");
    let rig = Rig {
        commit: p.commit.clone(),
        workbench: p.workbench.clone(),
        access: p.access.clone(),
        content: p.content.clone(),
        recorder: recorder.clone(),
        ids: Arc::new(FakeId::new(0x81_5000, 0x81_5000)),
    };
    let service = rig.service(p.content.clone());
    let key = |who: Uuid, command: u128| IdempotencyKey {
        principal_id: who,
        command_type: "RequestMaterialDeletion".into(),
        scope_marker: TOPIC.to_string(),
        key: fixture_uuid(command),
    };

    // Refused: a plain member, a stranger and an administrator the policy does
    // not name write nothing, record nothing and leave no receipt.
    let before = total(&p).await;
    for (who, command) in [(reader, 0x81300), (stranger, 0x81301), (admin, 0x81302)] {
        assert_eq!(
            rig.send(who, command, delete(FIRST)).await,
            Err(WorkbenchError::NotFound),
            "material_deletion: refused"
        );
        assert_eq!(
            p.commit
                .lookup_idempotent(&key(who, command), [0; 32])
                .await,
            Ok(None),
            "material_deletion: refused leaves no receipt"
        );
    }
    assert_eq!(total(&p).await, before, "material_deletion: refused writes");
    assert!(recorder.appended_effects().is_empty());
    transcript.push_str(
        "material_deletion_refused: reader stranger unnamed_admin writes=0 effects=0 receipts=0\n",
    );

    // The policy names the administrator; that is the only thing that changes.
    designate_sharing_admin(
        SharingPolicyCommandPorts {
            commit: p.commit.as_ref(),
            ledger: p.reader.as_ref(),
            ids: rig.ids.as_ref(),
            clock: &FakeClock::new(83),
        },
        &human(owner),
        admin,
        true,
        fixture_uuid(0x81a00),
    )
    .await
    .expect("material_deletion: designate administrator");
    let before = total(&p).await;
    assert_eq!(
        rig.send(reader, 0x81303, delete(FIRST)).await,
        Err(WorkbenchError::NotFound),
        "material_deletion: reading is not enough"
    );
    assert_eq!(
        rig.send(admin, 0x81304, delete(ONLY_ME)).await,
        Err(WorkbenchError::NotFound),
        "material_deletion: an administrator does not see an Only-me material"
    );
    assert_eq!(
        rig.send(stranger, 0x81305, delete(FIRST)).await,
        Err(WorkbenchError::NotFound),
        "material_deletion: a non-member is not an administrator"
    );
    assert_eq!(total(&p).await, before, "material_deletion: still refused");
    transcript.push_str("material_deletion_scope: reader refused only_me_hidden_from_admin non_member refused writes=0\n");

    // Uploads reserved before the request: one for FIRST, one for CONTROL and
    // one for nobody.
    let upload = |number: u128, target: Option<Uuid>| AttachmentReservation {
        key: BlobKey(Uuid::from_u128(0x81f20 + number)),
        principal_id: owner,
        topic_id: TOPIC,
        state: ReservationState::Reserved,
        reserved_at_micros: 1,
        expires_at_micros: i64::MAX / 2,
        target_material_id: target,
    };
    for reservation in [
        upload(0, Some(FIRST)),
        upload(1, Some(CONTROL)),
        upload(2, None),
    ] {
        p.content
            .reserve_attachment(&reservation)
            .await
            .expect("material_deletion: reserve upload");
    }

    // The registrant asks: one event, one effect, one cause.
    let first = rig
        .send(owner, 0x81310, delete(FIRST))
        .await
        .expect("material_deletion: registrant request");
    assert_eq!(first.target_id, FIRST);
    assert!(!first.cursor.is_empty());
    assert_eq!(stream_len(&p, FIRST).await, 3);
    let (cause, requested_by) = request_event(&p, FIRST)
        .await
        .expect("material_deletion: the request is in the stream");
    assert_eq!(requested_by, owner);
    let effects = recorder.appended_effects();
    assert_eq!(
        effects.len(),
        2,
        "the effect, then the receipt of the commit"
    );
    assert_eq!(effects[0].kind, EffectKind::MaterialDeletionRequested);
    assert_eq!(effects[0].cause_event_id, cause);
    assert_eq!(
        (
            effects[0].topic_id,
            effects[0].material_id,
            effects[0].actor_id
        ),
        (Some(TOPIC), Some(FIRST), Some(owner))
    );
    assert_eq!(effects[1].kind, EffectKind::RequestAccepted);
    assert_eq!(effects[1].cause_event_id, cause);
    assert_eq!(
        (
            effects[1].topic_id,
            effects[1].material_id,
            effects[1].actor_id
        ),
        (None, None, None),
        "the receipt carries the cause only"
    );
    // The request moved the upload reserved for its material and no other.
    for (number, expected) in [
        (0, ReservationState::Reclaiming),
        (1, ReservationState::Reserved),
        (2, ReservationState::Reserved),
    ] {
        let reservation = p
            .content
            .reservation(&upload(number, None).key)
            .await
            .expect("material_deletion: reservation read")
            .expect("material_deletion: reservation recorded");
        assert_eq!(
            reservation.state, expected,
            "material_deletion: upload {number} after the request"
        );
    }
    assert_eq!(
        h.content_eraser()
            .await
            .reserved_uploads(FIRST)
            .await
            .expect("material_deletion: uploads read")
            .iter()
            .map(|reservation| reservation.key)
            .collect::<Vec<_>>(),
        vec![upload(0, None).key],
        "material_deletion: the removal list names the upload of its material only"
    );
    transcript.push_str(
        "material_deletion_accepted: registrant events=1 effects=1 receipts=1 cause=event_id version=2\n",
    );

    // Repeated and concurrent requests share the first result and write nothing.
    let events_after_first = total(&p).await;
    assert_eq!(
        rig.send(owner, 0x81310, delete(FIRST)).await,
        Ok(first.clone()),
        "material_deletion: same key"
    );
    for (who, command) in [(owner, 0x81311), (admin, 0x81312)] {
        let again = rig
            .send(who, command, delete(FIRST))
            .await
            .expect("material_deletion: another key");
        assert_eq!(again, first, "material_deletion: another key, same result");
    }
    assert_eq!(
        rig.send(owner, 0x81310, delete(CONTROL)).await,
        Err(WorkbenchError::Conflict),
        "material_deletion: the same key for another target conflicts"
    );
    assert_eq!(
        rig.send(reader, 0x81310, delete(FIRST)).await,
        Err(WorkbenchError::NotFound),
        "material_deletion: a refused caller cannot reuse a stored key"
    );
    assert_eq!(total(&p).await, events_after_first);
    assert_eq!(
        recorder.appended_effects().len(),
        2,
        "a repeated request records nothing more"
    );
    assert_eq!(stream_len(&p, CONTROL).await, 1);
    transcript.push_str("material_deletion_duplicates: same_key another_key administrator same_result events=1 effects=1 receipts=1 other_target conflict\n");

    // What each reader gets: no row and no text of the blocked material, for
    // anyone; a progress row only for those who may ask.
    let ids_of = |read: &ideapot_wire::workbench::TopicWorkbenchWire| {
        read.materials
            .iter()
            .map(|material| material.material_id)
            .collect::<BTreeSet<_>>()
    };
    let owner_view = service.read(owner, TOPIC).await.expect("owner read");
    let admin_view = service.read(admin, TOPIC).await.expect("admin read");
    let reader_view = service.read(reader, TOPIC).await.expect("reader read");
    assert!(!ids_of(&owner_view).contains(&FIRST));
    assert!(ids_of(&owner_view).contains(&CONTROL));
    assert!(ids_of(&owner_view).contains(&ONLY_ME));
    assert!(!ids_of(&admin_view).contains(&FIRST));
    assert!(!ids_of(&admin_view).contains(&ONLY_ME));
    assert!(!ids_of(&reader_view).contains(&FIRST));
    let pending = |read: &ideapot_wire::workbench::TopicWorkbenchWire| {
        read.pending_deletions
            .iter()
            .map(|row| row.material_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(pending(&owner_view), vec![FIRST]);
    assert_eq!(pending(&admin_view), vec![FIRST]);
    assert!(pending(&reader_view).is_empty());
    assert_eq!(
        reader_view.inaccessible_evidence_count, 0,
        "material_deletion: a hidden request adds no hidden count"
    );
    let can_ask = |read: &ideapot_wire::workbench::TopicWorkbenchWire, material: Uuid| {
        read.materials
            .iter()
            .find(|row| row.material_id == material)
            .map(|row| row.can_request_deletion)
    };
    assert_eq!(can_ask(&owner_view, CONTROL), Some(true));
    assert_eq!(can_ask(&admin_view, CONTROL), Some(true));
    assert_eq!(can_ask(&reader_view, CONTROL), Some(false));
    transcript.push_str("material_deletion_list: owner pending=1 administrator pending=1 reader pending=0 row=absent can_request registrant administrator\n");

    for version in [None, Some(1), Some(2)] {
        for who in [owner, admin] {
            assert_eq!(
                service.material_read(who, TOPIC, FIRST, version).await,
                Ok(MaterialReadWire::Pending { material_id: FIRST }),
                "material_deletion: progress, every version"
            );
        }
        for who in [reader, stranger] {
            assert_eq!(
                service.material_read(who, TOPIC, FIRST, version).await,
                Err(WorkbenchError::NotFound),
                "material_deletion: no text for anyone else"
            );
        }
        assert_eq!(
            service.material(owner, TOPIC, FIRST, version).await,
            Err(WorkbenchError::NotFound),
            "material_deletion: the detail read never carries the text"
        );
    }
    let pending_text = serde_json::to_string(&MaterialReadWire::Pending { material_id: FIRST })
        .expect("material_deletion: serialize progress");
    assert!(!pending_text.contains("Memo"));
    let control = service
        .material_read(reader, TOPIC, CONTROL, None)
        .await
        .expect("material_deletion: an unrelated material stays readable");
    assert!(matches!(control, MaterialReadWire::Available(_)));
    transcript.push_str("material_deletion_detail: versions=none,1,2 owner administrator progress reader non_member not_found control available\n");

    // Reuse: the blocked text is not cited, revised, or counted as evidence;
    // the unrelated material still is.
    assert!(matches!(
        rig.send(reader, 0x81320, claim(&[(FIRST, 2)])).await,
        Err(WorkbenchError::NotFound)
    ));
    rig.send(reader, 0x81321, claim(&[(CONTROL, 1)]))
        .await
        .expect("material_deletion: an unrelated material can be cited");
    assert_eq!(
        rig.send(
            owner,
            0x81322,
            WorkbenchActionWire::ReviseMaterial {
                material_id: FIRST,
                version: 2,
                filename: "memo.md".into(),
                body: "New text".into(),
                reason: "Edit".into(),
                attachment: None,
                interpretation: None,
                position: None,
            }
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(stream_len(&p, FIRST).await, 3);
    transcript.push_str(
        "material_deletion_reuse: claim_citation refused revision refused control cited\n",
    );

    // A read that already fetched the body when the request commits returns
    // no text: the request wins over the fetched body.
    let raced = |material: Uuid, asker: Uuid, command: u128| {
        let rig = rig.clone();
        Box::pin(async move {
            rig.send(asker, command, delete(material))
                .await
                .expect("material_deletion: request during a read");
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    };
    for (material, reading, asking, command, expect_progress) in [
        (READ_BY_OWNER, owner, admin, 0x81330, true),
        (READ_BY_READER, reader, owner, 0x81331, false),
    ] {
        let content = Arc::new(FireOnRead {
            inner: p.content.clone(),
            target: reference(material.as_u128() * 16 + 2, 1),
            fire: tokio::sync::Mutex::new(Some(raced(material, asking, command))),
        });
        let racing = rig.service(content);
        let outcome = racing.material_read(reading, TOPIC, material, None).await;
        if expect_progress {
            assert_eq!(
                outcome,
                Ok(MaterialReadWire::Pending {
                    material_id: material
                }),
                "material_deletion: the registrant sees progress, not the fetched text"
            );
        } else {
            assert_eq!(
                outcome,
                Err(WorkbenchError::NotFound),
                "material_deletion: another reader sees nothing"
            );
        }
        assert!(request_event(&p, material).await.is_some());
    }
    transcript.push_str("material_deletion_read_race: request_first fetched_body_dropped owner progress reader not_found\n");

    // A reuse judged before the request commits fails; nothing is recorded.
    let competing = {
        let mut candidate = batch(owner, 0x81900, &[(CITED, 1, 1)]);
        officialization_events(
            &mut candidate,
            vec![DomainEvent::MaterialDeletionRequested(
                crate::MaterialDeletionRequested {
                    schema_version: 1,
                    topic_id: TOPIC,
                    material_id: CITED,
                    material_version: 1,
                    requested_by: owner,
                },
            )],
        );
        candidate
    };
    let before = total(&p).await;
    let interleaved = Rig {
        commit: Arc::new(CompetingFirst {
            inner: p.commit.clone(),
            competing: parking_lot::Mutex::new(Some(competing)),
        }),
        ..rig.clone()
    };
    assert_eq!(
        interleaved
            .send(reader, 0x81340, claim(&[(CITED, 1)]))
            .await,
        Err(WorkbenchError::Conflict),
        "material_deletion: a stale citation is a conflict"
    );
    assert_eq!(
        total(&p).await,
        before + 1,
        "material_deletion: only the request"
    );
    assert!(matches!(
        rig.send(reader, 0x81341, claim(&[(CITED, 1)])).await,
        Err(WorkbenchError::NotFound)
    ));
    transcript.push_str(
        "material_deletion_reuse_race: stale_citation conflict nothing_recorded then_refused\n",
    );

    // Failure directions: the record unavailable, then the commit failing after
    // the record is written, then success under the same key and the same cause.
    let effects_before = recorder.appended_effects().len();
    let before = total(&p).await;
    recorder.fail_next_appends(
        1,
        crate::ports::RecoveryRecordError::Unavailable("down".into()),
    );
    assert_eq!(
        rig.send(owner, 0x81350, delete(FAILING)).await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(total(&p).await, before);
    assert_eq!(recorder.appended_effects().len(), effects_before);
    assert_eq!(
        p.commit
            .lookup_idempotent(&key(owner, 0x81350), [0; 32])
            .await,
        Ok(None)
    );
    h.fail_next_commit_at(CommitStage::TransactionCommit).await;
    assert!(rig.send(owner, 0x81350, delete(FAILING)).await.is_err());
    assert_eq!(total(&p).await, before);
    assert_eq!(
        recorder.appended_effects().len(),
        effects_before + 1,
        "material_deletion: the confirmed intent outlives a failed commit"
    );
    assert_ne!(
        recorder.appended_effects().last().map(|effect| effect.kind),
        Some(EffectKind::RequestAccepted),
        "material_deletion: a failed commit has no receipt"
    );
    assert!(request_event(&p, FAILING).await.is_none());
    let retried = rig
        .send(owner, 0x81350, delete(FAILING))
        .await
        .expect("material_deletion: retry under the same key");
    assert_eq!(retried.target_id, FAILING);
    let (cause, _) = request_event(&p, FAILING)
        .await
        .expect("material_deletion: the retry committed");
    let effects = recorder.appended_effects();
    assert_eq!(
        effects.len(),
        effects_before + 3,
        "material_deletion: the failed attempt's effect, the retry's effect and its receipt"
    );
    assert!(
        effects[effects_before..]
            .iter()
            .all(|effect| effect.cause_event_id == cause),
        "material_deletion: a retry names the same cause"
    );
    assert_eq!(
        effects[effects_before + 2].kind,
        EffectKind::RequestAccepted,
        "material_deletion: the receipt follows the successful commit"
    );
    transcript.push_str("material_deletion_failure: record_down nothing_written commit_failed intent_kept no_receipt retry same_cause receipt\n");

    // The record and the database agree: every cause is a request in the
    // ledger, so the restore check counts nothing pending. An effect of another
    // cause for a material that already carries a request, or for a material the
    // database does not hold, restricts nothing more: each effect is judged on
    // its own, so a mix of them is a noop and writes nothing.
    let ids = FakeId::new(0x81_6000, 0x81_6000);
    let clock = FakeClock::new(84);
    let ports = ReplayPorts {
        commit: p.commit.as_ref(),
        ledger: p.reader.as_ref(),
        approvals: p.data_processing.as_ref(),
        ids: &ids,
        clock: &clock,
    };
    let effects = recorder.appended_effects();
    assert!(effects.iter().all(|effect| matches!(
        effect.kind,
        EffectKind::MaterialDeletionRequested | EffectKind::RequestAccepted
    )));
    assert_eq!(count_pending(ports, &effects).await, Ok(0));
    assert_eq!(count_unproven(ports, &effects).await, Ok(0));
    let report = replay_record(ports, &effects)
        .await
        .expect("material_deletion: replay of proven requests");
    let intents = effects
        .iter()
        .filter(|effect| effect.kind == EffectKind::MaterialDeletionRequested)
        .count();
    assert_eq!(
        (report.applied, report.noop, report.skipped),
        (0, 0, intents)
    );
    let orphan = RecoveryEffect {
        cause_event_id: fixture_uuid(0x81bad),
        ..effects[0].clone()
    };
    assert_eq!(
        count_pending(ports, std::slice::from_ref(&orphan)).await,
        Ok(0),
        "material_deletion: another cause for a requested material is a noop"
    );
    let absent = RecoveryEffect {
        material_id: Some(fixture_uuid(0x81c1)),
        cause_event_id: fixture_uuid(0x81c2),
        ..effects[0].clone()
    };
    let before = total(&p).await;
    assert_eq!(
        replay_record(ports, &[absent, orphan]).await,
        Ok(ReplayReport {
            applied: 0,
            skipped: 0,
            noop: 2
        })
    );
    assert_eq!(
        total(&p).await,
        before,
        "material_deletion: a noop writes nothing"
    );

    // A request the database lacks restores only on proof: the effect of a
    // material that exists and carries no request is applied with the receipt
    // of its accepted commit, a noop with the receipt of its refusal, and
    // unproven (a restore refuses it before any write) with neither.
    let intent = RecoveryEffect {
        material_id: Some(CONTROL),
        cause_event_id: fixture_uuid(0x81d0),
        ..effects[0].clone()
    };
    let before = total(&p).await;
    assert_eq!(
        count_pending(ports, std::slice::from_ref(&intent)).await,
        Ok(1)
    );
    assert_eq!(
        count_unproven(ports, std::slice::from_ref(&intent)).await,
        Ok(1)
    );
    assert_eq!(
        replay_record(ports, std::slice::from_ref(&intent)).await,
        Err(ReplayError::Unproven(1))
    );
    let accepted = [intent.clone(), RecoveryEffect::accepted_for(&intent)];
    assert_eq!(count_pending(ports, &accepted).await, Ok(1));
    assert_eq!(count_unproven(ports, &accepted).await, Ok(0));
    let refused = [intent.clone(), RecoveryEffect::rejected_for(&intent)];
    assert_eq!(count_pending(ports, &refused).await, Ok(0));
    assert_eq!(count_unproven(ports, &refused).await, Ok(0));
    assert_eq!(
        replay_record(ports, &refused).await,
        Ok(ReplayReport {
            applied: 0,
            skipped: 0,
            noop: 1
        })
    );
    let both = [
        intent.clone(),
        RecoveryEffect::rejected_for(&intent),
        RecoveryEffect::accepted_for(&intent),
    ];
    assert_eq!(
        count_pending(ports, &both).await,
        Ok(1),
        "material_deletion: an acceptance wins over a refusal"
    );
    assert_eq!(
        total(&p).await,
        before,
        "material_deletion: unproven and refused write nothing"
    );
    transcript.push_str("material_deletion_recovery: causes_in_ledger pending=0 replay_skipped orphan_noop target_absent_noop writes=0 accepted_pending refused_noop unproven_refused acceptance_wins\n");
    Box::pin(dependent_copies(h, owner, reader, admin, transcript)).await;
    Box::pin(online_copies(h, owner, reader, admin, transcript)).await;
}

/// The original of the dependent-copies scenario: two versions, read by every
/// member.
const COPIED: Uuid = Uuid::from_u128(0x82010);
/// Unrelated to the request: its outputs must stay as they were.
const UNRELATED: Uuid = Uuid::from_u128(0x82020);
const OWNER_SESSION: Uuid = Uuid::from_u128(0x82100);
const READER_SESSION: Uuid = Uuid::from_u128(0x82200);
const CLAIM: Uuid = Uuid::from_u128(0x82300);

pub(super) fn model_answer(text: &str) -> String {
    let mut answer = crate::ModelAnswer::withheld();
    answer.stale.clear();
    answer.evidence = vec![text.into()];
    serde_json::to_string(&answer).expect("material_deletion: encode answer")
}

pub(super) fn evidence_used(
    recipient: Uuid,
    output: ContentRef,
    used_content: Vec<ContentRef>,
    used_event_ids: Vec<Uuid>,
) -> DomainEvent {
    DomainEvent::AiSession(crate::AiSessionEvent::EvidenceUsed {
        output_id: output,
        purpose: "deletion-test".into(),
        facilitation_mode: None,
        recipient_id: recipient,
        model_id: "fixture".into(),
        assembly_version: "fixture".into(),
        used_content,
        used_event_ids,
        authorization_position: 0,
        excluded_count: 0,
        excluded_reason: String::new(),
    })
}

/// One reading of everything a request on `COPIED` decides about AI outputs,
/// as stable text: which outputs are withheld and why, and the removal
/// targets with who may see them.
struct DependentReading {
    withheld: BTreeSet<u128>,
    stale: BTreeMap<u128, Vec<ideapot_wire::AiStaleReasonWire>>,
    targets: BTreeSet<String>,
    visible: BTreeMap<&'static str, BTreeSet<String>>,
    status: crate::TraceStatus,
}

impl DependentReading {
    fn line(&self) -> String {
        format!(
            "withheld={:?} stale={:?} targets={:?} visible={:?} status={:?}",
            self.withheld, self.stale, self.targets, self.visible, self.status
        )
    }
}

async fn read_dependents(
    p: &PersistencePorts,
    owner: Uuid,
    reader: Uuid,
    admin: Uuid,
    cause: Uuid,
) -> DependentReading {
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .expect("material_deletion: snapshot")
        .expect("material_deletion: topic");
    let mut withheld = BTreeSet::new();
    let mut stale = BTreeMap::new();
    for (session, viewer) in [(OWNER_SESSION, owner), (READER_SESSION, reader)] {
        let view = p
            .sessions
            .session_content(session)
            .await
            .expect("material_deletion: session read")
            .expect("material_deletion: session");
        let impact = crate::services::ai_impact::AiImpact::evaluate(viewer, &snapshot, &view);
        let outputs = view
            .turns
            .iter()
            .map(|turn| turn.answer_ref.content_id)
            .chain(view.summaries.iter().map(|s| s.output.content_id));
        for output in outputs {
            if impact.withholds(output) {
                withheld.insert(output.as_u128());
            }
            let reasons = impact.stale(output);
            if !reasons.is_empty() {
                stale.insert(output.as_u128(), reasons);
            }
        }
    }
    let trace = crate::RemovalTargets::trace(&snapshot, p.sessions.as_ref(), cause)
        .await
        .expect("material_deletion: trace read")
        .expect("material_deletion: the request is in the snapshot");
    let describe = |target: &crate::RemovalTarget| {
        format!(
            "{:?}:{}:{:x}:{:?}",
            target.kind,
            target.material_version,
            target
                .content
                .iter()
                .map(|content| content.content_id.as_u128())
                .max()
                .unwrap_or(0),
            target.owner == owner
        )
    };
    let targets = trace.targets().iter().map(describe).collect();
    let visible = [("owner", owner), ("reader", reader), ("admin", admin)]
        .into_iter()
        .map(|(name, who)| {
            (
                name,
                trace.visible_to(who).into_iter().map(describe).collect(),
            )
        })
        .collect();
    DependentReading {
        withheld,
        stale,
        targets,
        visible,
        status: trace.trace_status(),
    }
}

/// The AI outputs that carry the text of a material whose deletion was asked:
/// found from the recorded inputs, withheld for every reader, listed as
/// removal targets for whoever may see them, and the same after every read.
async fn dependent_copies(
    h: &impl PersistenceHarness,
    owner: Uuid,
    reader: Uuid,
    admin: Uuid,
    transcript: &mut String,
) {
    use crate::{AiSessionEvent, MaterialCitation};
    use ideapot_wire::sharing::{ShareSelectionWire, SharingPreviewRequestWire};
    use ideapot_wire::AiStaleReasonWire::SourceDeletionRequested;

    let p = h.fresh().await;
    append(
        &p,
        owner,
        0x82001,
        TOPIC,
        0,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: TOPIC,
                owner_id: owner,
                title: reference(0x82f10, 1),
                purpose: reference(0x82f11, 1),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: reader,
            }),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: admin,
            }),
        ],
        vec![
            ContentWrite {
                reference: reference(0x82f10, 1),
                body: "Topic".into(),
            },
            ContentWrite {
                reference: reference(0x82f11, 1),
                body: "Purpose".into(),
            },
        ],
    )
    .await;
    for (index, material) in [COPIED, UNRELATED].into_iter().enumerate() {
        register(
            &p,
            owner,
            0x82100 + index as u128,
            material,
            MaterialAudience::TopicMembers,
        )
        .await;
    }
    let base = COPIED.as_u128() * 16;
    append(
        &p,
        owner,
        0x82200,
        COPIED,
        1,
        vec![DomainEvent::MaterialRevised(crate::MaterialRevised {
            schema_version: 1,
            material_id: COPIED,
            topic_id: TOPIC,
            version: 2,
            body: reference(base + 2, 2),
            reason: reference(base + 3, 1),
            revised_by: owner,
            attachment: None,
            connector: None,
        })],
        vec![
            ContentWrite {
                reference: reference(base + 2, 2),
                body: "Memo body, second version".into(),
            },
            ContentWrite {
                reference: reference(base + 3, 1),
                body: "Revised".into(),
            },
        ],
    )
    .await;
    // A claim that cites the material: a record of a member, not a copy.
    append(
        &p,
        owner,
        0x82300,
        CLAIM,
        0,
        vec![DomainEvent::ClaimRecorded(crate::ClaimRecorded {
            proposal_origin: None,
            schema_version: 1,
            claim_id: CLAIM,
            topic_id: TOPIC,
            body: reference(0x82301, 1),
            form: ideapot_domain::claim::ContributionForm::Claim,
            state: ideapot_domain::claim::EpistemicState::ConditionalAssumption,
            evidence: vec![MaterialCitation {
                material_id: COPIED,
                version: 1,
            }],
            condition: None,
            scope: None,
            review_result: None,
            contributor: owner,
            interprets: None,
        })],
        vec![ContentWrite {
            reference: reference(0x82301, 1),
            body: "A claim citing the memo".into(),
        }],
    )
    .await;
    let claim_event = p
        .reader
        .load_events(CLAIM)
        .await
        .expect("material_deletion: claim stream")[0]
        .header
        .event_id;

    // The owner's session: a turn on the copied text (A) and a summary that
    // selects it and names the material (S); a turn and summary on the
    // unrelated material; a turn that only rests on the claim. The reader's
    // session holds one private turn on the second version.
    let copied_body = |version| reference(base + 2, version);
    let unrelated_body = reference(UNRELATED.as_u128() * 16 + 2, 1);
    let (turn_a, turn_unrelated, turn_claim) = (
        reference(0x82402, 1),
        reference(0x82404, 1),
        reference(0x82406, 1),
    );
    let (summary_copied, summary_unrelated) = (reference(0x82407, 1), reference(0x82409, 1));
    let turn_reader = reference(0x82502, 1);
    let question = |id| ContentWrite {
        reference: reference(id, 1),
        body: format!("Question {id:x}"),
    };
    let output = |content: &ContentRef, text: &str| ContentWrite {
        reference: content.clone(),
        body: model_answer(text),
    };
    let answered = |session, who, question: u128, answer: &ContentRef| {
        DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
            session_id: session,
            owner_id: who,
            question: reference(question, 1),
            answer: answer.clone(),
        })
    };
    let composed =
        |id: u128, turns: Vec<ContentRef>, material: Uuid, version: u64, out: &ContentRef| {
            DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
                session_id: OWNER_SESSION,
                owner_id: owner,
                summary_id: Uuid::from_u128(id),
                turns,
                materials: vec![MaterialCitation {
                    material_id: material,
                    version,
                }],
                output: out.clone(),
            })
        };
    let opened = |session, who| {
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            session_id: session,
            topic_id: TOPIC,
            owner_id: who,
            title: reference(0x82f10, 1),
            purpose: reference(0x82f11, 1),
            question_limit: 10,
        })
    };
    append(
        &p,
        owner,
        0x82400,
        OWNER_SESSION,
        0,
        vec![
            opened(OWNER_SESSION, owner),
            answered(OWNER_SESSION, owner, 0x82401, &turn_a),
            evidence_used(owner, turn_a.clone(), vec![copied_body(1)], vec![]),
            answered(OWNER_SESSION, owner, 0x82403, &turn_unrelated),
            evidence_used(owner, turn_unrelated.clone(), vec![unrelated_body], vec![]),
            answered(OWNER_SESSION, owner, 0x82405, &turn_claim),
            evidence_used(
                owner,
                turn_claim.clone(),
                vec![reference(0x82301, 1)],
                vec![claim_event],
            ),
            composed(0x82408, vec![turn_a.clone()], COPIED, 2, &summary_copied),
            evidence_used(owner, summary_copied.clone(), vec![turn_a.clone()], vec![]),
            composed(
                0x8240a,
                vec![turn_unrelated.clone()],
                UNRELATED,
                1,
                &summary_unrelated,
            ),
            evidence_used(
                owner,
                summary_unrelated.clone(),
                vec![turn_unrelated.clone()],
                vec![],
            ),
        ],
        vec![
            question(0x82401),
            output(&turn_a, "Answer from the memo"),
            question(0x82403),
            output(&turn_unrelated, "Answer from the other memo"),
            question(0x82405),
            output(&turn_claim, "Answer from the claim"),
            output(&summary_copied, "Summary of the memo"),
            output(&summary_unrelated, "Summary of the other memo"),
        ],
    )
    .await;
    append(
        &p,
        reader,
        0x82500,
        READER_SESSION,
        0,
        vec![
            opened(READER_SESSION, reader),
            answered(READER_SESSION, reader, 0x82501, &turn_reader),
            evidence_used(reader, turn_reader.clone(), vec![copied_body(2)], vec![]),
        ],
        vec![
            question(0x82501),
            output(&turn_reader, "Private answer from the memo"),
        ],
    )
    .await;

    let selections = |session: Uuid| {
        [
            ShareSelectionWire::Turn {
                session_id: session,
                turn_id: turn_a.content_id,
            },
            ShareSelectionWire::Summary {
                session_id: session,
                summary_id: Uuid::from_u128(0x82408),
            },
            ShareSelectionWire::Turn {
                session_id: session,
                turn_id: turn_unrelated.content_id,
            },
            ShareSelectionWire::Summary {
                session_id: session,
                summary_id: Uuid::from_u128(0x8240a),
            },
        ]
    };
    let sharing =
        crate::SharingService::new(p.workbench.clone(), p.sessions.clone(), p.content.clone());
    let preview_of = |items: Vec<ShareSelectionWire>| SharingPreviewRequestWire {
        topic_id: TOPIC,
        items,
        recipients: vec![reader],
    };

    // Shared before the request: all four reach the reader with their text.
    let items = selections(OWNER_SESSION).to_vec();
    let preview = sharing
        .preview(owner, preview_of(items.clone()))
        .await
        .expect("material_deletion: preview before the request");
    let ids = FakeId::new(0x82_8000, 0x82_8000);
    crate::handle_share_items(
        crate::ShareItemsPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.clone(),
            sessions: p.sessions.clone(),
            content: p.content.clone(),
            ids: &ids,
            clock: &FakeClock::new(85),
        },
        &human(owner),
        ideapot_wire::sharing::ShareItemsWire {
            command_id: fixture_uuid(0x82600),
            topic_id: TOPIC,
            items: items.clone(),
            recipients: vec![reader],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("material_deletion: share before the request");
    let received = |sharer_view: Vec<ideapot_wire::sharing::SharedItemWire>| {
        sharer_view
            .into_iter()
            .map(|item| item.content)
            .collect::<Vec<_>>()
    };
    let before = received(
        sharing
            .received(reader, TOPIC)
            .await
            .expect("material_deletion: received before"),
    );
    assert_eq!(before.len(), 4);
    assert!(before.iter().all(|content| content
        .answer
        .as_ref()
        .is_some_and(|answer| !answer.evidence.is_empty() && answer.stale.is_empty())));
    let others_before = {
        let third = sharing
            .received(admin, TOPIC)
            .await
            .expect("material_deletion: a third member's shares");
        assert!(third.is_empty());
        serde_json::to_string(&third).expect("material_deletion: encode")
    };
    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder
        .init(Uuid::from_u128(0x8201))
        .await
        .expect("material_deletion: record genesis");
    let rig = Rig {
        commit: p.commit.clone(),
        workbench: p.workbench.clone(),
        access: p.access.clone(),
        content: p.content.clone(),
        recorder,
        ids: Arc::new(FakeId::new(0x82_5000, 0x82_5000)),
    };
    rig.send(owner, 0x82610, delete(COPIED))
        .await
        .expect("material_deletion: the registrant asks");
    let (cause, _) = request_event(&p, COPIED)
        .await
        .expect("material_deletion: the request is in the stream");

    let reading = read_dependents(&p, owner, reader, admin, cause).await;
    let id = |content: &ContentRef| content.content_id.as_u128();
    assert_eq!(
        reading.withheld,
        BTreeSet::from([id(&turn_a), id(&summary_copied), id(&turn_reader)]),
        "material_deletion: the turn, the summary that selected it and the private turn"
    );
    for withheld in &reading.withheld {
        assert_eq!(reading.stale[withheld], vec![SourceDeletionRequested]);
    }
    for kept in [&turn_unrelated, &summary_unrelated, &turn_claim] {
        assert!(
            !reading
                .stale
                .get(&id(kept))
                .is_some_and(|reasons| reasons.contains(&SourceDeletionRequested)),
            "material_deletion: unrelated or claim-only output is not a copy"
        );
    }
    let kinds = |targets: &BTreeSet<String>, kind: &str| {
        targets
            .iter()
            .filter(|target| target.starts_with(kind))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(&reading.targets, "OriginalText").len(),
        2,
        "material_deletion: one original text target per version"
    );
    assert!(reading
        .targets
        .iter()
        .any(|t| t.starts_with("OriginalText:1:")));
    assert!(reading
        .targets
        .iter()
        .any(|t| t.starts_with("OriginalText:2:")));
    assert_eq!(
        kinds(&reading.targets, "AiOutput").len(),
        3,
        "material_deletion: A, S and the reader's private turn only"
    );
    assert_eq!(reading.status, crate::TraceStatus::Complete);
    let outputs_of = |who: &str| kinds(&reading.visible[who], "AiOutput").len();
    assert_eq!(
        outputs_of("admin"),
        0,
        "material_deletion: a private output is not the administrator's"
    );
    assert_eq!(
        outputs_of("reader"),
        3,
        "material_deletion: the reader's own and the shared ones"
    );
    assert_eq!(
        outputs_of("owner"),
        2,
        "material_deletion: the owner does not see the private one"
    );
    assert_eq!(kinds(&reading.visible["admin"], "OriginalText").len(), 2);
    transcript.push_str(&format!(
        "material_deletion_dependents: {}\n",
        reading.line()
    ));

    // A second, fresh read of the ports gives the same result. The workbench
    // and session reads are derived from the ledger on each call, so there is
    // no projection of them to drop; this is the rebuild.
    let again = read_dependents(&p, owner, reader, admin, cause).await;
    assert_eq!(again.line(), reading.line(), "material_deletion: re-read");
    transcript.push_str("material_deletion_dependents_reread: same\n");

    // Withheld outputs cannot be selected or shared; the unrelated ones can.
    let refused = |result: Result<_, crate::SharingError>| result.is_err();
    for blocked in [0, 1] {
        assert!(
            refused(
                sharing
                    .preview(owner, preview_of(vec![items[blocked].clone()]))
                    .await
            ),
            "material_deletion: preview of a copy is refused"
        );
    }
    for allowed in [2, 3] {
        assert!(
            sharing
                .preview(owner, preview_of(vec![items[allowed].clone()]))
                .await
                .is_ok(),
            "material_deletion: preview of an unrelated output is allowed"
        );
    }
    transcript.push_str("material_deletion_dependents_preview: copies refused unrelated allowed\n");

    // The reader's received copies: no text and the one reason of an output
    // whose source is gone for the two copies (the reader may not ask about
    // the deletion, so is not told one was requested), the others as before.
    let after = received(
        sharing
            .received(reader, TOPIC)
            .await
            .expect("material_deletion: received after"),
    );
    assert_eq!(after.len(), 4);
    for (index, content) in after.iter().enumerate() {
        if index < 2 {
            assert_eq!(
                content.answer,
                Some(ideapot_wire::AiAnswerWire::withheld(vec![
                    ideapot_wire::AiStaleReasonWire::SourceWithdrawn
                ])),
                "material_deletion: a received copy has no text"
            );
            assert_eq!(
                content.stale,
                vec![ideapot_wire::AiStaleReasonWire::SourceWithdrawn]
            );
            assert!(content.inputs.is_empty());
        } else {
            assert_eq!(content.answer, before[index].answer);
            assert!(content.stale.is_empty());
        }
    }
    transcript.push_str(
        "material_deletion_dependents_received: copies empty with reason unrelated unchanged\n",
    );

    // What each reader is shown of the owner's copies: the registrant is told
    // the deletion was requested; a member who may not ask about it (neither
    // the registrant nor a persisted administrator) is not, while the
    // judgment that withholds is the same for both.
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .expect("material_deletion: snapshot for presentation")
        .expect("material_deletion: topic for presentation");
    let owner_view = p
        .sessions
        .session_content(OWNER_SESSION)
        .await
        .expect("material_deletion: owner session for presentation")
        .expect("material_deletion: owner session");
    for (viewer, expected) in [
        (owner, SourceDeletionRequested),
        (reader, ideapot_wire::AiStaleReasonWire::SourceWithdrawn),
        (admin, ideapot_wire::AiStaleReasonWire::SourceWithdrawn),
    ] {
        let impact = crate::services::ai_impact::AiImpact::evaluate_for_reader(
            viewer,
            &snapshot,
            &owner_view,
            p.workbench.as_ref(),
        )
        .await
        .expect("material_deletion: reader-aware evaluation");
        for output in [&turn_a, &summary_copied] {
            assert!(impact.withholds(output.content_id));
            assert_eq!(
                impact.stale(output.content_id),
                vec![SourceDeletionRequested],
                "material_deletion: the judgment does not depend on the reader"
            );
            assert_eq!(
                impact.shown_stale(output.content_id),
                vec![expected],
                "material_deletion: the reason shown depends on who may ask"
            );
        }
    }
    transcript.push_str("material_deletion_dependents_reason: told only to who may ask\n");

    // A third member sees no change from the reader's private copy.
    assert_eq!(
        serde_json::to_string(
            &sharing
                .received(admin, TOPIC)
                .await
                .expect("material_deletion: a third member's shares")
        )
        .expect("material_deletion: encode"),
        others_before
    );
    transcript.push_str("material_deletion_dependents_third_member: shares unchanged\n");

    // The copies are now taken out of the store itself.
    let removed = vec![
        reference(base + 1, 1),
        copied_body(1),
        copied_body(2),
        turn_a.clone(),
        summary_copied.clone(),
        turn_reader.clone(),
    ];
    let kept = vec![
        reference(base + 3, 1),
        reference(UNRELATED.as_u128() * 16 + 1, 1),
        reference(UNRELATED.as_u128() * 16 + 2, 1),
        turn_unrelated.clone(),
        summary_unrelated.clone(),
        turn_claim.clone(),
        reference(0x82401, 1),
        reference(0x82403, 1),
        reference(0x82405, 1),
        reference(0x82501, 1),
        reference(0x82301, 1),
        reference(0x82f10, 1),
        reference(0x82f11, 1),
    ];
    Box::pin(erasure::erase_dependent_copies(
        h,
        &p,
        &erasure::DependentCopies {
            rig: &rig,
            owner,
            reader,
            admin,
            cause,
            removed,
            kept,
            turn_copied: turn_a.clone(),
            turn_unrelated: turn_unrelated.clone(),
        },
        transcript,
    ))
    .await;
}

/// A web import with two versions (the second adopted) and two observations
/// of its source that were never adopted.
const ONLINE: Uuid = Uuid::from_u128(0x83010);
/// Another import: not part of the request.
const ONLINE_OTHER: Uuid = Uuid::from_u128(0x83020);
/// A claim that cites the import.
const ONLINE_CLAIM: Uuid = Uuid::from_u128(0x83300);

const ONLINE_CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "origins": ["http://connector-fake:8090"],
    "auth": {"scheme": "none"} } ] }"#;

/// The stored copies a request on a connector import lists, the claim that
/// cites it (by id, for those who can read the import only), and the refresh
/// no backend lets bring a copy back.
async fn online_copies(
    h: &impl PersistenceHarness,
    owner: Uuid,
    reader: Uuid,
    admin: Uuid,
    transcript: &mut String,
) {
    use crate::testkit::connector_stub::{open_admission, seed_connector_material};
    use crate::{ConnectorSource, ContentDigest, MaterialCitation};
    use ideapot_wire::connector::RefreshOnlineMaterialRequestWire;

    let p = h.fresh().await;
    append(
        &p,
        owner,
        0x83001,
        TOPIC,
        0,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: TOPIC,
                owner_id: owner,
                title: reference(0x83f10, 1),
                purpose: reference(0x83f11, 1),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: reader,
            }),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: admin,
            }),
        ],
        vec![
            ContentWrite {
                reference: reference(0x83f10, 1),
                body: "Topic".into(),
            },
            ContentWrite {
                reference: reference(0x83f11, 1),
                body: "Purpose".into(),
            },
        ],
    )
    .await;
    for (material, body) in [
        (ONLINE, "Online first text"),
        (ONLINE_OTHER, "Other online text"),
    ] {
        seed_connector_material(
            p.commit.as_ref(),
            p.reader.as_ref(),
            TOPIC,
            material,
            owner,
            "Online memo",
            body,
        )
        .await;
    }
    let registered = p
        .reader
        .load_events(ONLINE)
        .await
        .expect("material_deletion: import stream")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event) => Some(event),
            _ => None,
        })
        .expect("material_deletion: the import is registered");
    let first_source = registered
        .connector
        .clone()
        .expect("material_deletion: a connector source");
    let later = |base: &ConnectorSource, marker: &ContentRef, text: &str| ConnectorSource {
        revision: Some(marker.clone()),
        body_sha256: Some(ContentDigest::of(text.as_bytes())),
        collected_at_micros: base.collected_at_micros + 1,
        ..base.clone()
    };
    let write = |content: &ContentRef, text: &str| ContentWrite {
        reference: content.clone(),
        body: text.into(),
    };
    // Version 2 is adopted; the two observations after it are not.
    let (body_2, marker_2, reason_2) = (
        reference(0x83101, 1),
        reference(0x83102, 1),
        reference(0x83103, 1),
    );
    let source_2 = later(&first_source, &marker_2, "Online second text");
    append(
        &p,
        owner,
        0x83100,
        ONLINE,
        1,
        vec![DomainEvent::MaterialRevised(crate::MaterialRevised {
            schema_version: 1,
            material_id: ONLINE,
            topic_id: TOPIC,
            version: 2,
            body: body_2.clone(),
            reason: reason_2.clone(),
            revised_by: owner,
            attachment: None,
            connector: Some(source_2.clone()),
        })],
        vec![
            write(&body_2, "Online second text"),
            write(&marker_2, "marker-2"),
            write(&reason_2, "Adopted"),
        ],
    )
    .await;
    for (index, (body, marker, text)) in [
        (
            reference(0x83104, 1),
            reference(0x83105, 1),
            "Online third text",
        ),
        (
            reference(0x83106, 1),
            reference(0x83107, 1),
            "Online fourth text",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        append(
            &p,
            owner,
            0x83110 + index as u128,
            ONLINE,
            2 + index as u64,
            vec![DomainEvent::MaterialUpstreamChanged(
                crate::MaterialUpstreamChanged {
                    schema_version: 1,
                    material_id: ONLINE,
                    topic_id: TOPIC,
                    observed_by: owner,
                    compared_version: 2,
                    body: body.clone(),
                    connector: later(&source_2, &marker, text),
                    reviewed_at_source: None,
                },
            )],
            vec![write(&body, text), write(&marker, "marker")],
        )
        .await;
    }
    append(
        &p,
        owner,
        0x83300,
        ONLINE_CLAIM,
        0,
        vec![DomainEvent::ClaimRecorded(crate::ClaimRecorded {
            proposal_origin: None,
            schema_version: 1,
            claim_id: ONLINE_CLAIM,
            topic_id: TOPIC,
            body: reference(0x83301, 1),
            form: ideapot_domain::claim::ContributionForm::Claim,
            state: ideapot_domain::claim::EpistemicState::ConditionalAssumption,
            evidence: vec![MaterialCitation {
                material_id: ONLINE,
                version: 1,
            }],
            condition: None,
            scope: None,
            review_result: None,
            contributor: owner,
            interprets: None,
        })],
        vec![ContentWrite {
            reference: reference(0x83301, 1),
            body: "A claim citing the import".into(),
        }],
    )
    .await;

    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder
        .init(Uuid::from_u128(0x8301))
        .await
        .expect("material_deletion: record genesis");
    let rig = Rig {
        commit: p.commit.clone(),
        workbench: p.workbench.clone(),
        access: p.access.clone(),
        content: p.content.clone(),
        recorder,
        ids: Arc::new(FakeId::new(0x83_5000, 0x83_5000)),
    };
    for stranger in [reader, admin] {
        assert_eq!(
            rig.send(stranger, 0x83600, delete(ONLINE)).await,
            Err(WorkbenchError::NotFound),
            "material_deletion: the import is the registrant's own"
        );
    }
    assert!(request_event(&p, ONLINE).await.is_none());
    rig.send(owner, 0x83610, delete(ONLINE))
        .await
        .expect("material_deletion: the registrant asks about an import");
    let (cause, _) = request_event(&p, ONLINE)
        .await
        .expect("material_deletion: the request is in the stream");

    async fn read(
        p: &PersistencePorts,
        owner: Uuid,
        reader: Uuid,
        admin: Uuid,
        cause: Uuid,
    ) -> (crate::RemovalTargets, String) {
        let snapshot = p
            .workbench
            .workbench_snapshot(TOPIC)
            .await
            .expect("material_deletion: snapshot")
            .expect("material_deletion: topic");
        let trace = crate::RemovalTargets::trace(&snapshot, p.sessions.as_ref(), cause)
            .await
            .expect("material_deletion: trace read")
            .expect("material_deletion: the request is in the snapshot");
        let targets: Vec<String> = trace
            .targets()
            .iter()
            .map(|target| {
                format!(
                    "{:?}:{}:{:x}:{}",
                    target.kind,
                    target.material_version,
                    target
                        .content
                        .iter()
                        .map(|content| content.content_id.as_u128())
                        .max()
                        .unwrap_or(0),
                    target.content.len()
                )
            })
            .collect();
        let visible = [("owner", owner), ("reader", reader), ("admin", admin)]
            .into_iter()
            .map(|(name, who)| (name, trace.visible_to(who).len()))
            .collect::<Vec<_>>();
        let derivatives = [("owner", owner), ("reader", reader)]
            .into_iter()
            .map(|(name, who)| {
                (
                    name,
                    trace
                        .derivatives_visible_to(who)
                        .claims
                        .iter()
                        .copied()
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        let line = format!(
            "targets={targets:?} visible={visible:?} derivatives={derivatives:?} status={:?}",
            trace.trace_status()
        );
        (trace, line)
    }
    let (trace, line) = read(&p, owner, reader, admin, cause).await;
    let kinds: Vec<_> = trace
        .targets()
        .iter()
        .map(|target| (target.kind, target.material_version))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (crate::RemovalKind::OnlineNormalizedText, 1),
            (crate::RemovalKind::OnlineNormalizedText, 2),
            (crate::RemovalKind::ObservedUpstreamText, 2),
            (crate::RemovalKind::ObservedUpstreamText, 2),
        ],
        "material_deletion: both versions and both observations, adopted or not"
    );
    let other_base = (ONLINE_OTHER.as_u128() << 8) | 0x5eed_0000_0000_0000_0000;
    for target in trace.targets() {
        assert!(
            target
                .content
                .iter()
                .all(|content| content.content_id.as_u128() & !0xff != other_base),
            "material_deletion: an unrelated import is not listed"
        );
    }
    assert_eq!(
        trace.derivatives_visible_to(owner).claims,
        BTreeSet::from([ONLINE_CLAIM])
    );
    assert!(trace.derivatives_visible_to(reader).is_empty());
    assert!(trace.derivatives_visible_to(admin).is_empty());
    assert_eq!(trace.visible_to(reader).len(), 0);
    assert_eq!(trace.trace_status(), crate::TraceStatus::Complete);
    transcript.push_str(&format!("material_deletion_online: {line}\n"));

    // Pending progress only; an unrelated import reads on.
    let service = rig.service(p.content.clone());
    assert_eq!(
        service.material_read(owner, TOPIC, ONLINE, None).await,
        Ok(MaterialReadWire::Pending {
            material_id: ONLINE
        })
    );
    assert!(matches!(
        service
            .material_read(owner, TOPIC, ONLINE_OTHER, None)
            .await,
        Ok(MaterialReadWire::Available(_))
    ));

    // A refresh now is refused before the host is asked or anything is
    // written, and the list reads the same afterwards.
    let stub = crate::testkit::connector_stub::StubConnectorFetch::new(
        crate::connectors_config::ConnectorsConfig::parse(ONLINE_CONFIG)
            .expect("material_deletion: connector config"),
    );
    let ids = FakeId::new(0x83_7000, 0x83_7000);
    let clock = FakeClock::new(83);
    let admission = open_admission();
    let before = total(&p).await;
    let refused = crate::refresh_online_material(
        &crate::ConnectorPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            access: p.access.as_ref(),
            fetch: &stub,
            ids: &ids,
            content: p.content.as_ref(),
            ledger: p.reader.as_ref(),
            admission: &admission,
            clock: &clock,
        },
        &human(owner),
        RefreshOnlineMaterialRequestWire {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x83700),
            material_id: ONLINE,
            expected_version: 2,
        },
    )
    .await;
    assert_eq!(
        refused.map(|_| ()),
        Err(WorkbenchError::Invalid(
            MessageCodeWire::OnlineMaterialUnavailable
        )),
        "material_deletion: a refresh after the request"
    );
    assert!(stub.calls().is_empty() && stub.credential_reads().is_empty());
    assert_eq!(total(&p).await, before);
    let (_, again) = read(&p, owner, reader, admin, cause).await;
    assert_eq!(again, line, "material_deletion: re-read");
    transcript.push_str("material_deletion_online_refresh: refused fetches=0 writes=0 list=same\n");

    // The copies are now taken out of the store itself.
    let other = p
        .reader
        .load_events(ONLINE_OTHER)
        .await
        .expect("material_deletion: other import stream")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event) => Some(event),
            _ => None,
        })
        .expect("material_deletion: the other import is registered");
    let mut kept = vec![other.title, other.body];
    kept.extend(other.original_location);
    kept.extend(other.source_revision);
    kept.extend([reference(0x83301, 1), reference(0x83f10, 1)]);
    Box::pin(erasure::erase_online_copies(
        h,
        &p,
        &erasure::OnlineCopies {
            rig: &rig,
            owner,
            cause,
            kept,
        },
        transcript,
    ))
    .await;
}
