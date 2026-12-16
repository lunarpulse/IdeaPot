// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The request to delete the original text of a directly entered material,
//! through the real command and read services over each backend's ports: who
//! may ask, what an accepted request writes and records, what a refused or
//! repeated one leaves untouched, what no reader or reuse path gets back, and
//! how a request races a read and a reuse.

use super::officialization::officialization_events;
use super::*;
use crate::recovery::{EffectKind, RecoveryEffect};
use crate::recovery_replay::{count_pending, replay as replay_record, ReplayError, ReplayPorts};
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

const TOPIC: Uuid = Uuid::from_u128(0x81000);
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

fn human(account: Uuid) -> crate::Principal {
    crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: account.to_string(),
        },
    }
}

fn reference(content: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(content),
        version,
    }
}

async fn append(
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

async fn register(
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
struct Rig {
    commit: Arc<dyn CommitPort>,
    workbench: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    recorder: Arc<MemoryRecoveryRecord>,
    ids: Arc<FakeId>,
}

impl Rig {
    async fn send(
        &self,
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
                topic_id: TOPIC,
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

fn delete(material: Uuid) -> WorkbenchActionWire {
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
async fn request_event(p: &PersistencePorts, material: Uuid) -> Option<(Uuid, Uuid)> {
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
    assert_eq!(effects.len(), 1);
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
    transcript.push_str(
        "material_deletion_accepted: registrant events=1 effects=1 cause=event_id version=2\n",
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
    assert_eq!(recorder.appended_effects().len(), 1);
    assert_eq!(stream_len(&p, CONTROL).await, 1);
    transcript.push_str("material_deletion_duplicates: same_key another_key administrator same_result events=1 effects=1 other_target conflict\n");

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
    assert_eq!(effects.len(), effects_before + 2);
    assert!(
        effects[effects_before..]
            .iter()
            .all(|effect| effect.cause_event_id == cause),
        "material_deletion: a retry names the same cause"
    );
    transcript.push_str("material_deletion_failure: record_down nothing_written commit_failed intent_kept retry same_cause\n");

    // The record and the database agree: every cause is a request in the
    // ledger, so the restore check counts nothing pending; an unproven one, or
    // one mixed with a restriction that would be applied, fails before any write.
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
    assert!(effects
        .iter()
        .all(|effect| effect.kind == EffectKind::MaterialDeletionRequested));
    assert_eq!(count_pending(ports, &effects).await, Ok(0));
    let report = replay_record(ports, &effects)
        .await
        .expect("material_deletion: replay of proven requests");
    assert_eq!(
        (report.applied, report.noop, report.skipped),
        (0, 0, effects.len())
    );
    let orphan = RecoveryEffect {
        cause_event_id: fixture_uuid(0x81bad),
        ..effects[0].clone()
    };
    assert_eq!(
        count_pending(ports, std::slice::from_ref(&orphan)).await,
        Err(ReplayError::Unsupported(
            EffectKind::MaterialDeletionRequested
        ))
    );
    let withdrawal = RecoveryEffect {
        kind: EffectKind::MaterialWithdrawn,
        material_id: Some(CONTROL),
        cause_event_id: fixture_uuid(0x81c0),
        ..effects[0].clone()
    };
    let before = total(&p).await;
    assert_eq!(
        replay_record(ports, &[withdrawal, orphan])
            .await
            .map(|_| ()),
        Err(ReplayError::Unsupported(
            EffectKind::MaterialDeletionRequested
        ))
    );
    assert_eq!(
        total(&p).await,
        before,
        "material_deletion: preflight writes nothing"
    );
    transcript.push_str("material_deletion_recovery: causes_in_ledger pending=0 replay_skipped unproven_fails mixed_preflight writes=0\n");
}
