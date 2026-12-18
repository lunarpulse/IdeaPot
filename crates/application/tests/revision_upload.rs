// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A revision upload names its material (8.17) and is judged and reserved
//! under that material's deletion guard: only the registrant can reserve a key
//! for it, every other person gets the answer a missing material gets, and a
//! deletion request that commits first refuses the upload instead of letting
//! it reserve and store bytes after the request. The removal list names only
//! the registrant's uploads under the material's own topic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ideapot_application::attachment_lifecycle::AttachmentLifecycle;
use ideapot_application::services::attachments::{
    store_revision_attachment, RevisionUploadError, RevisionUploadPorts, StoreAttachmentPorts,
};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::*;

use deletion_common::contents::reference;
use deletion_common::ids::id;
use deletion_common::people::person;

mod deletion_common {
    pub mod contents;
    pub mod ids;
    pub mod people;
}

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const PDF: &[u8] = b"%PDF-1.7\n% revision\n%%EOF\n";

struct World {
    store: Arc<MemoryCommitPort>,
    blobs: MemoryBlobStore,
    ids: FakeId,
    clock: FakeClock,
    lifecycle: AttachmentLifecycle,
    topic: Uuid,
    fixture: AtomicU64,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(1, 1);
        let clock = FakeClock::new(1_000);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &person(OWNER),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            &clock,
            &person(OWNER),
            MembershipRequest {
                command_id: ids.next_uuid(),
                topic_id: topic,
                member_id: id(MEMBER),
                action: MembershipAction::Admit,
            },
        )
        .await
        .unwrap();
        Self {
            store,
            blobs: MemoryBlobStore::new(),
            ids: FakeId::new(900, 9000),
            clock,
            lifecycle: AttachmentLifecycle::committed(),
            topic,
            fixture: AtomicU64::new(0),
        }
    }

    async fn append(
        &self,
        stream: Uuid,
        version: u64,
        event: DomainEvent,
        writes: Vec<ContentWrite>,
    ) {
        let n = u128::from(self.fixture.fetch_add(1, Ordering::SeqCst));
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                events: vec![RecordedDomainEvent {
                    header: ideapot_kernel::hashchain::EventHeader {
                        schema_version: 1,
                        event_id: id(0xE000_0000 + n),
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: person(OWNER).actor,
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
                        key: id(0xF000_0000 + n),
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .unwrap();
    }

    /// A text material the owner registered, visible to every member.
    async fn register(&self) -> Uuid {
        let material = id(0xA001);
        self.append(
            material,
            0,
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                material_id: material,
                topic_id: self.topic,
                title: reference(0xA101),
                body: reference(0xA102),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::TopicMembers,
                registered_by: id(OWNER),
                attachment: None,
                offline: None,
                connector: None,
            }),
            vec![
                ContentWrite {
                    reference: reference(0xA101),
                    body: "Title".into(),
                },
                ContentWrite {
                    reference: reference(0xA102),
                    body: "Text".into(),
                },
            ],
        )
        .await;
        material
    }

    /// Commits the deletion request of `material` on its stream.
    async fn append_request(&self, material: Uuid) {
        self.append(
            material,
            1,
            DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
                schema_version: 1,
                topic_id: self.topic,
                material_id: material,
                material_version: 1,
                requested_by: id(OWNER),
            }),
            Vec::new(),
        )
        .await;
    }

    async fn upload(&self, who: u128, material: Uuid) -> Result<BlobRef, RevisionUploadError> {
        store_revision_attachment(
            &StoreAttachmentPorts {
                content: self.store.as_ref(),
                blobs: &self.blobs,
                ids: &self.ids,
                clock: &self.clock,
                lifecycle: &self.lifecycle,
            },
            RevisionUploadPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
            },
            id(who),
            self.topic,
            material,
            PDF.to_vec(),
        )
        .await
    }

    async fn listed(&self, material: Uuid) -> usize {
        self.store.reserved_uploads(material).await.unwrap().len()
    }

    async fn reserve(&self, who: u128, topic: Uuid, material: Uuid, number: u128) -> BlobKey {
        let key = BlobKey(id(0xB000 + number));
        self.store
            .reserve_attachment(&AttachmentReservation {
                key,
                principal_id: id(who),
                topic_id: topic,
                state: ReservationState::Reserved,
                reserved_at_micros: 1,
                expires_at_micros: 5_000_000,
                target_material_id: Some(material),
            })
            .await
            .unwrap();
        key
    }

    async fn targets(&self, request: Uuid) -> RemovalTargets {
        let snapshot = self
            .store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap();
        RemovalTargets::trace(&snapshot, self.store.as_ref(), request)
            .await
            .unwrap()
            .unwrap()
    }
}

#[tokio::test]
async fn only_the_registrant_reserves_a_key_for_a_material_and_everyone_else_gets_the_missing_answer(
) {
    let w = World::new().await;
    let material = w.register().await;

    // A member who can read it, and a name that is no material at all.
    let by_member = w.upload(MEMBER, material).await;
    let by_stranger = w.upload(0x99, material).await;
    let nothing = w.upload(OWNER, id(0xDEAD)).await;
    assert_eq!(by_member, Err(RevisionUploadError::NotRevisable));
    assert_eq!(by_stranger, by_member);
    assert_eq!(nothing, by_member, "one answer for every refusal");
    assert_eq!(
        w.listed(material).await,
        0,
        "a refused upload reserves nothing"
    );

    let blob = w.upload(OWNER, material).await.expect("the registrant");
    let reservation = w.store.reservation(&blob.key).await.unwrap().unwrap();
    assert_eq!(reservation.target_material_id, Some(material));
    assert_eq!(reservation.principal_id, id(OWNER));
    assert_eq!(w.listed(material).await, 1);
}

#[tokio::test]
async fn a_revision_upload_after_the_request_is_refused_and_stores_nothing() {
    let w = World::new().await;
    let material = w.register().await;
    let before = w.upload(OWNER, material).await.unwrap();
    w.append_request(material).await;
    assert_eq!(
        w.store
            .reservation(&before.key)
            .await
            .unwrap()
            .unwrap()
            .state,
        ReservationState::Reclaiming
    );

    let after = w.upload(OWNER, material).await;

    assert_eq!(after, Err(RevisionUploadError::NotRevisable));
    assert_eq!(w.listed(material).await, 1, "nothing was reserved after it");
}

#[tokio::test]
async fn an_upload_waiting_on_the_deletion_guard_judges_the_request_that_committed_meanwhile() {
    let w = Arc::new(World::new().await);
    let material = w.register().await;
    // The deletion request holds the material's guard across its commit.
    let guard = w
        .store
        .acquire_command_guard(&IdempotencyKey {
            principal_id: Uuid::nil(),
            command_type: "MaterialDeletionRequest".into(),
            scope_marker: w.topic.to_string(),
            key: material,
        })
        .await
        .unwrap();
    let upload = {
        let w = w.clone();
        tokio::spawn(async move { w.upload(OWNER, material).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!upload.is_finished(), "the upload waits for the request");
    assert_eq!(w.listed(material).await, 0);

    w.append_request(material).await;
    drop(guard);

    assert_eq!(
        upload.await.unwrap(),
        Err(RevisionUploadError::NotRevisable),
        "the upload judged the material after the request committed"
    );
    assert_eq!(w.listed(material).await, 0);
}

#[tokio::test]
async fn the_removal_list_names_only_the_registrants_uploads_under_the_materials_topic() {
    let w = World::new().await;
    let material = w.register().await;
    let own = w.reserve(OWNER, w.topic, material, 1).await;
    let of_member = w.reserve(MEMBER, w.topic, material, 2).await;
    let other_topic = id(0x70F1C);
    let of_other_topic = w.reserve(OWNER, other_topic, material, 3).await;
    w.append_request(material).await;

    for (key, expected) in [
        (own, ReservationState::Reclaiming),
        (of_other_topic, ReservationState::Reserved),
    ] {
        let state = w.store.reservation(&key).await.unwrap().unwrap().state;
        assert_eq!(state, expected);
    }
    let cause = w
        .store
        .events()
        .into_iter()
        .find(|event| matches!(event.event, DomainEvent::MaterialDeletionRequested(_)))
        .unwrap()
        .header
        .event_id;
    let targets = w
        .targets(cause)
        .await
        .with_reserved_uploads(w.store.as_ref(), w.store.as_ref(), 0)
        .await
        .unwrap();

    let keys: Vec<BlobKey> = targets.uploads().iter().map(|upload| upload.key).collect();
    assert!(!keys.contains(&of_member));
    assert_eq!(
        keys,
        vec![own],
        "another member's upload, and the registrant's under another topic, are not listed"
    );
}
