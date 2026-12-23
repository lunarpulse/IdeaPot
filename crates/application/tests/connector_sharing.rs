// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Sharing a connector material with chosen topic members: only a fetched,
//! in-scope stored copy is selectable, the preview names its closed source
//! boundary, the share is bound to the scope stream so a revocation between
//! preview and commit is a stale preview, and a later revocation neither
//! retracts a share nor allows a new one. Recipients read the stored copy
//! and never gain more than what they are shown.
use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    connector_stub::{seed_connector_scope, seed_git_material},
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::*;
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{sharing::*, workbench::TopicWorkbenchWire};
use std::sync::Arc;

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const OTHER: u128 = 3;
const OUTSIDER: u128 = 99;
const STORED: &str = "Stored copy of the design document";

struct NoSessions(Arc<MemoryCommitPort>);
#[async_trait]
impl AccessReadPort for NoSessions {
    async fn topic_access_snapshot(
        &self,
        id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.0.topic_access_snapshot(id).await
    }
    async fn topic_access_snapshots(
        &self,
        id: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.0.topic_access_snapshots(id).await
    }
}
#[async_trait]
impl AiSessionReadPort for NoSessions {
    async fn session_content(&self, _: Uuid) -> Result<Option<AiSessionView>, PortError> {
        Ok(None)
    }
    async fn session_facts(&self, _: Uuid) -> Result<Option<(AiSessionState, u64)>, PortError> {
        Ok(None)
    }
    async fn session_facts_for_topic(&self, _: Uuid) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        Ok(Vec::new())
    }
    async fn topic_content(&self, _: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        Ok(None)
    }
    async fn current_data_processing(
        &self,
        _topic_id: Uuid,
        _provider: &str,
        _purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        Ok(None)
    }
    async fn expert_request_recipient(&self, _: Uuid, _: Uuid) -> Result<Option<Uuid>, PortError> {
        Ok(None)
    }
    async fn expert_exchanges_for(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<ParticipantExpertExchanges, PortError> {
        Ok(ParticipantExpertExchanges {
            entries: Vec::new(),
            position: Default::default(),
        })
    }
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn principal(n: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(n).to_string(),
        },
    }
}

/// How a connector material is recorded.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fetch {
    /// A confirmed, current fetched copy.
    Fetched,
    /// A fetched copy whose source sent no usable ETag, so its version
    /// marker is derived from the stored text's digest.
    FetchedWithoutEtag,
    /// A copy whose stored record contradicts itself.
    Corrupt,
    /// The import that did not fetch (`issue` recorded, no text).
    Unconfirmed,
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(100, 1000);
        let clock = FakeClock::new(1);
        for (n, handle) in [(OWNER, "owner"), (MEMBER, "member"), (OTHER, "other")] {
            store.set_handle(id(n), handle);
        }
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &principal(OWNER),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        for member in [MEMBER, OTHER] {
            handle_membership(
                store.as_ref(),
                store.clone(),
                &ids,
                &clock,
                &principal(OWNER),
                MembershipRequest {
                    command_id: ids.next_uuid(),
                    topic_id: topic,
                    member_id: id(member),
                    action: MembershipAction::Admit,
                },
            )
            .await
            .unwrap();
        }
        Self {
            store,
            ids,
            clock,
            topic,
        }
    }

    fn service(&self) -> SharingService {
        SharingService::new(
            self.store.clone(),
            Arc::new(NoSessions(self.store.clone())),
            self.store.clone(),
        )
    }

    /// Registers a connector material of `registrant`, returning the grant it
    /// was fetched under.
    async fn register(
        &self,
        material: Uuid,
        registrant: u128,
        boundary: SourceBoundary,
        fetch: Fetch,
        title: &str,
    ) -> Uuid {
        let (connection, origin) = match boundary {
            SourceBoundary::ConnectionInternal => ("fake-docs", "http://connector-fake:8090"),
            SourceBoundary::PublicWeb => {
                ("fake-public", "http://public-web.connector-fake.test:8090")
            }
            SourceBoundary::PublicChannel | SourceBoundary::PrivateChannel => {
                panic!("a web registration has a web boundary")
            }
        };
        let grant = seed_connector_scope(
            self.store.as_ref(),
            self.store.as_ref(),
            self.topic,
            connection,
            origin,
            "/",
        )
        .await;
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(0xC5A0_0000 | (material.as_u128() << 8) | n),
            version: 1,
        };
        let fetched = fetch != Fetch::Unconfirmed;
        let etag = fetch == Fetch::Fetched;
        let marker = if etag {
            "\"v1\"".to_owned()
        } else {
            format!("sha256:{}", ContentDigest::of(STORED.as_bytes()))
        };
        let event = DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: self.topic,
            title: reference(0),
            body: reference(1),
            original_location: Some(reference(2)),
            source_revision: (fetched && fetch != Fetch::Corrupt).then(|| reference(3)),
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: id(registrant),
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Web,
                connection: connection.into(),
                provider: reference(4),
                boundary,
                collected_at_micros: 1_700_000_000_000_000,
                version: fetched.then_some(if etag {
                    ConnectorVersion::ETag
                } else {
                    ConnectorVersion::ContentDigest
                }),
                format: fetched.then_some(OnlineFormat::Markdown),
                body_sha256: fetched.then(|| ContentDigest::of(STORED.as_bytes())),
                issue: (!fetched).then_some(ConnectorIssue::TimedOut),
                revision: None,
                grant: Some(grant),
                git: None,
                conversation: None,
            }),
        });
        let write = |n: u128, body: &str| ContentWrite {
            reference: reference(n),
            body: body.into(),
        };
        self.commit_one(
            event,
            material,
            0,
            vec![
                write(0, title),
                write(1, if fetched { STORED } else { "" }),
                write(2, "http://connector-fake:8090/docs/design.md"),
                write(3, &marker),
                write(4, "Fake team docs"),
            ],
        )
        .await;
        grant
    }

    /// A file material only its registrant can open, like any other
    /// unshared upload.
    async fn register_file(&self, material: Uuid, title: &str) {
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(0xF11E_0000 | (material.as_u128() << 8) | n),
            version: 1,
        };
        let event = DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: self.topic,
            title: reference(0),
            body: reference(1),
            original_location: Some(reference(2)),
            source_revision: Some(reference(3)),
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: id(OWNER),
            attachment: None,
            offline: None,
            connector: None,
        });
        let write = |n: u128, body: &str| ContentWrite {
            reference: reference(n),
            body: body.into(),
        };
        self.commit_one(
            event,
            material,
            0,
            vec![
                write(0, title),
                write(1, "File body"),
                write(2, "notes.md"),
                write(3, "r1"),
            ],
        )
        .await;
    }

    async fn revoke_batch(&self, grant: Uuid) -> CommitBatch {
        let stream = connector_scope_stream_id(self.topic);
        let version = self.store.load_events(stream).await.unwrap().len() as u64;
        self.batch(
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
                ConnectorScopeRevoked {
                    topic_id: self.topic,
                    grant_id: grant,
                    revoked_by: id(OWNER),
                },
            )),
            stream,
            version,
            Vec::new(),
        )
    }

    async fn revoke(&self, grant: Uuid) {
        let batch = self.revoke_batch(grant).await;
        self.store.commit(batch).await.expect("fixture commit");
    }

    /// The recovery of an unconfirmed copy: a fetched revision with `etag` as
    /// its marker and the text `Revised copy`.
    async fn import_again(&self, material: Uuid, grant: Uuid, etag: &str) {
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(0xC5B0_0000 | (material.as_u128() << 8) | n),
            version: 1,
        };
        let event = DomainEvent::MaterialRevised(MaterialRevised {
            schema_version: 1,
            material_id: material,
            topic_id: self.topic,
            version: 2,
            body: reference(1),
            reason: reference(2),
            revised_by: id(OWNER),
            attachment: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider: reference(3),
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_100_000_000,
                version: Some(ConnectorVersion::ETag),
                format: Some(OnlineFormat::Markdown),
                body_sha256: Some(ContentDigest::of(b"Revised copy")),
                issue: None,
                revision: Some(reference(4)),
                grant: Some(grant),
                git: None,
                conversation: None,
            }),
        });
        let write = |n: u128, body: &str| ContentWrite {
            reference: reference(n),
            body: body.into(),
        };
        self.commit_one(
            event,
            material,
            1,
            vec![
                write(1, "Revised copy"),
                write(2, "Imported again"),
                write(3, "Fake team docs"),
                write(4, etag),
            ],
        )
        .await;
    }

    async fn commit_one(
        &self,
        event: DomainEvent,
        stream: Uuid,
        version: u64,
        content_writes: Vec<ContentWrite>,
    ) {
        let batch = self.batch(event, stream, version, content_writes);
        self.store.commit(batch).await.expect("fixture commit");
    }

    fn batch(
        &self,
        event: DomainEvent,
        stream: Uuid,
        version: u64,
        content_writes: Vec<ContentWrite>,
    ) -> CommitBatch {
        CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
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
            content_writes,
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
                result_bytes: Vec::new(),
            },
        }
    }

    async fn workbench_for(&self, viewer: u128) -> TopicWorkbenchWire {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(FakeClock::new(1)),
        )
        .read(id(viewer), self.topic)
        .await
        .unwrap()
    }

    fn request(&self, material: Uuid, recipients: &[u128]) -> SharingPreviewRequestWire {
        SharingPreviewRequestWire {
            topic_id: self.topic,
            items: vec![ShareSelectionWire::Material {
                material_id: material,
            }],
            recipients: recipients.iter().map(|n| id(*n)).collect(),
        }
    }

    async fn preview(
        &self,
        viewer: u128,
        material: Uuid,
        recipients: &[u128],
    ) -> Result<SharingPreviewWire, SharingError> {
        self.service()
            .preview(id(viewer), self.request(material, recipients))
            .await
    }

    async fn share(
        &self,
        viewer: u128,
        request: &SharingPreviewRequestWire,
        preview: &SharingPreviewWire,
    ) -> Result<Vec<Uuid>, SharingError> {
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: Arc::new(NoSessions(self.store.clone())),
                content: self.store.clone(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(viewer),
            ShareItemsWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                items: request.items.clone(),
                recipients: request.recipients.clone(),
                expected_versions: preview.expected_versions.clone(),
            },
        )
        .await
    }

    async fn received(&self, viewer: u128) -> Vec<SharedItemWire> {
        self.service()
            .received(id(viewer), self.topic)
            .await
            .unwrap()
    }

    async fn workbench(&self, material: Uuid) -> (WorkbenchSnapshot, MaterialRegistered) {
        let snapshot = self
            .store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap();
        let registration = snapshot
            .events
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::MaterialRegistered(item) if item.material_id == material => {
                    Some(item.clone())
                }
                _ => None,
            })
            .unwrap();
        (snapshot, registration)
    }
}

fn metadata(content: &SharingContentWire) -> &SharingMaterialMetadataWire {
    content.material_metadata.as_ref().expect("material")
}

#[tokio::test]
async fn a_fetched_material_is_shared_as_its_stored_copy_with_its_boundary_and_nothing_more() {
    let w = World::new().await;
    let material = id(30);
    let grant = w
        .register(
            material,
            OWNER,
            SourceBoundary::ConnectionInternal,
            Fetch::Fetched,
            "Design doc",
        )
        .await;
    let request = w.request(material, &[MEMBER]);
    let before = w.store.event_count();
    let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
    assert_eq!(w.store.event_count(), before, "a preview writes nothing");
    assert_eq!(preview.content.len(), 1);
    assert_eq!(preview.content[0].body, STORED);
    assert_eq!(
        metadata(&preview.content[0]).online_boundary,
        Some(SourceBoundaryWire::ConnectionInternal)
    );
    assert!(preview.blocks.is_empty());
    let shares = w.share(OWNER, &request, &preview).await.unwrap();
    assert_eq!(shares.len(), 1);
    assert_eq!(w.store.event_count(), before + 1);

    // The recipient reads the stored copy and its closed boundary only.
    let received = w.received(MEMBER).await;
    assert_eq!(received.len(), 1);
    let copy = &received[0].content;
    assert_eq!(copy.body, STORED);
    assert_eq!(copy.title, "Design doc");
    assert_eq!(
        metadata(copy).online_boundary,
        Some(SourceBoundaryWire::ConnectionInternal)
    );
    let json = serde_json::to_string(&received).unwrap();
    for hidden in [
        grant.to_string(),
        ContentDigest::of(STORED.as_bytes()).to_string(),
        "fake-docs".to_owned(),
        id(OWNER).to_string(),
    ] {
        assert!(!json.contains(&hidden), "{hidden}: {json}");
    }
    // A member it was not shared with, and a stranger, read nothing.
    assert!(w.received(OTHER).await.is_empty());
    assert_eq!(
        w.service().received(id(OUTSIDER), w.topic).await,
        Err(SharingError::NotFound)
    );
    // The share does not widen the material: it stays its registrant's and
    // is still no common-visible input for any topic-wide use.
    let (snapshot, registration) = w.workbench(material).await;
    assert_eq!(registration.audience, MaterialAudience::Registrant);
    assert!(
        !AccessService::<dyn AccessReadPort>::material_common_visible(
            &snapshot,
            &registration,
            false
        )
    );
    // The owner lists it among their shares, to the chosen member only.
    let own = w.service().own_shares(id(OWNER), w.topic).await.unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(
        own[0]
            .recipients
            .iter()
            .map(|recipient| recipient.handle.as_str())
            .collect::<Vec<_>>(),
        ["member"]
    );
}

#[tokio::test]
async fn the_boundary_follows_the_source_and_a_file_material_carries_none() {
    let w = World::new().await;
    let public = id(31);
    let file = id(32);
    w.register(
        public,
        OWNER,
        SourceBoundary::PublicWeb,
        Fetch::Fetched,
        "Public page",
    )
    .await;
    w.register_file(file, "Notes").await;
    let preview = w.preview(OWNER, public, &[MEMBER]).await.unwrap();
    assert_eq!(
        metadata(&preview.content[0]).online_boundary,
        Some(SourceBoundaryWire::PublicWeb)
    );
    let preview = w.preview(OWNER, file, &[MEMBER]).await.unwrap();
    assert_eq!(metadata(&preview.content[0]).online_boundary, None);
    // A file material's metadata keeps its key set: the boundary is absent,
    // not null.
    let keys: Vec<String> = serde_json::to_value(metadata(&preview.content[0]))
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert!(!keys.iter().any(|key| key.contains("boundary")), "{keys:?}");
    assert_eq!(
        serde_json::to_value(SourceBoundaryWire::ConnectionInternal).unwrap(),
        "connection_internal"
    );
    assert_eq!(
        serde_json::to_value(SourceBoundaryWire::PublicWeb).unwrap(),
        "public_web"
    );
    assert_eq!(
        serde_json::to_value(SourceBoundaryWire::PublicChannel).unwrap(),
        "public_channel"
    );
    assert_eq!(
        serde_json::to_value(SourceBoundaryWire::PrivateChannel).unwrap(),
        "private_channel"
    );
    // The scope label is a conversation's alone: another material's metadata
    // keeps its key set.
    assert!(
        !keys.iter().any(|key| key.contains("conversation")),
        "{keys:?}"
    );
}

#[tokio::test]
async fn a_registrant_learns_why_a_connector_copy_is_not_shareable_and_nobody_else_learns_anything()
{
    let w = World::new().await;
    let unconfirmed = id(33);
    let revoked = id(34);
    let theirs = id(35);
    let corrupt = id(38);
    w.register(
        unconfirmed,
        OWNER,
        SourceBoundary::ConnectionInternal,
        Fetch::Unconfirmed,
        "Unconfirmed",
    )
    .await;
    let revoked_grant = w
        .register(
            revoked,
            OWNER,
            SourceBoundary::PublicWeb,
            Fetch::Fetched,
            "Revoked",
        )
        .await;
    w.register(
        theirs,
        MEMBER,
        SourceBoundary::ConnectionInternal,
        Fetch::Fetched,
        "Theirs",
    )
    .await;
    w.register(
        corrupt,
        OWNER,
        SourceBoundary::ConnectionInternal,
        Fetch::Corrupt,
        "Corrupt",
    )
    .await;
    w.revoke(revoked_grant).await;
    let before = w.store.event_count();
    // Another member's material, or one that is unconfirmed, is refused
    // uniformly.
    let other_members = w.preview(OWNER, theirs, &[MEMBER]).await.map(|_| ());
    assert_eq!(other_members, Err(SharingError::NotFound));
    assert_eq!(
        w.preview(OWNER, unconfirmed, &[MEMBER]).await.map(|_| ()),
        other_members
    );
    // The registrant is told what the connector flows already tell them.
    assert_eq!(
        w.preview(OWNER, revoked, &[MEMBER]).await.map(|_| ()),
        Err(SharingError::Invalid(MessageCodeWire::OnlineScopeRevoked))
    );
    assert_eq!(
        w.preview(OWNER, corrupt, &[MEMBER]).await.map(|_| ()),
        Err(SharingError::Unavailable)
    );
    // A member who is not the registrant learns nothing of those states.
    for material in [unconfirmed, revoked, corrupt] {
        assert_eq!(
            w.preview(MEMBER, material, &[OWNER]).await.map(|_| ()),
            other_members,
            "{material}"
        );
    }
    assert_eq!(w.store.event_count(), before, "nothing was written");
    // Their own is still theirs to share.
    assert!(w.preview(MEMBER, theirs, &[OWNER]).await.is_ok());
}

#[tokio::test]
async fn a_revision_derived_from_the_digest_is_never_shown_to_a_recipient() {
    let w = World::new().await;
    let digest_only = id(40);
    let versioned = id(41);
    w.register(
        digest_only,
        OWNER,
        SourceBoundary::ConnectionInternal,
        Fetch::FetchedWithoutEtag,
        "No etag",
    )
    .await;
    w.register(
        versioned,
        OWNER,
        SourceBoundary::ConnectionInternal,
        Fetch::Fetched,
        "Etag",
    )
    .await;
    let digest = ContentDigest::of(STORED.as_bytes()).to_string();
    for material in [digest_only, versioned] {
        let request = w.request(material, &[MEMBER]);
        let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
        w.share(OWNER, &request, &preview).await.unwrap();
    }
    let preview = w.preview(OWNER, digest_only, &[OTHER]).await.unwrap();
    assert_eq!(metadata(&preview.content[0]).source_revision, "Unknown");
    let received = w.received(MEMBER).await;
    let revision = |title: &str| {
        let item = received
            .iter()
            .find(|item| item.content.title == title)
            .unwrap();
        metadata(&item.content).source_revision.clone()
    };
    assert_eq!(revision("No etag"), "Unknown");
    assert_eq!(revision("Etag"), "\"v1\"");
    // The workbench row the recipient opens carries neither the digest nor a
    // marker derived from it.
    let view = w.workbench_for(MEMBER).await;
    for row in &view.materials {
        let online = row.online.as_ref().unwrap();
        assert_eq!(online.sha256, None, "{}", row.material_id);
        if row.material_id == digest_only {
            assert_eq!(row.source_revision, "Unknown");
        } else {
            assert_eq!(row.source_revision, "\"v1\"");
        }
    }
    let json = serde_json::to_string(&(&preview, &received, &view)).unwrap();
    assert!(!json.contains(&digest), "{json}");
    // The registrant keeps both.
    let own = w.workbench_for(OWNER).await;
    let row = own
        .materials
        .iter()
        .find(|row| row.material_id == digest_only)
        .unwrap();
    assert_eq!(row.online.as_ref().unwrap().sha256, Some(digest.clone()));
    assert_eq!(row.source_revision, format!("sha256:{digest}"));
}

#[tokio::test]
async fn a_copy_imported_again_shows_the_marker_of_its_current_version() {
    let w = World::new().await;
    let material = id(42);
    let grant = w
        .register(
            material,
            OWNER,
            SourceBoundary::ConnectionInternal,
            Fetch::Unconfirmed,
            "Recovered",
        )
        .await;
    w.import_again(material, grant, "\"v2\"").await;
    let request = w.request(material, &[MEMBER]);
    let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
    assert_eq!(preview.content[0].body, "Revised copy");
    assert_eq!(metadata(&preview.content[0]).source_revision, "\"v2\"");
    w.share(OWNER, &request, &preview).await.unwrap();
    let received = w.received(MEMBER).await;
    assert_eq!(metadata(&received[0].content).source_revision, "\"v2\"");
}

/// A port that lands a queued batch (a revocation) after the share command has
/// passed its own checks and before its batch is applied.
struct LandsBeforeCommit {
    store: Arc<MemoryCommitPort>,
    pending: std::sync::Mutex<Option<CommitBatch>>,
    attempted: std::sync::Mutex<Vec<Vec<ExpectedStreamVersion>>>,
}
#[async_trait]
impl CommitPort for LandsBeforeCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.store.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.store
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.store.lookup_idempotent(key, request_digest).await
    }
    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let queued = self.pending.lock().unwrap().take();
        if let Some(queued) = queued {
            self.store.commit(queued).await?;
        }
        self.attempted
            .lock()
            .unwrap()
            .push(batch.expected_versions.clone());
        self.store.commit(batch).await
    }
}

#[tokio::test]
async fn a_revocation_landing_after_the_last_check_still_stops_the_share_at_the_commit() {
    let w = World::new().await;
    let material = id(43);
    let grant = w
        .register(
            material,
            OWNER,
            SourceBoundary::ConnectionInternal,
            Fetch::Fetched,
            "Design doc",
        )
        .await;
    let request = w.request(material, &[MEMBER]);
    let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
    let scope_stream = connector_scope_stream_id(w.topic);
    let racing = LandsBeforeCommit {
        store: w.store.clone(),
        pending: std::sync::Mutex::new(Some(w.revoke_batch(grant).await)),
        attempted: std::sync::Mutex::new(Vec::new()),
    };
    let command_id = w.ids.next_uuid();
    let before = w.store.event_count();
    let result = handle_share_items(
        ShareItemsPorts {
            commit: &racing,
            reads: w.store.clone(),
            sessions: Arc::new(NoSessions(w.store.clone())),
            content: w.store.clone(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &principal(OWNER),
        ShareItemsWire {
            command_id,
            topic_id: w.topic,
            items: request.items.clone(),
            recipients: request.recipients.clone(),
            expected_versions: preview.expected_versions.clone(),
        },
    )
    .await;
    // The command's own snapshot checks all passed before the revocation
    // landed; only the scope stream's version among the commit's
    // preconditions can refuse it.
    let attempted = racing.attempted.lock().unwrap().clone();
    assert_eq!(attempted.len(), 1, "the command reached the commit");
    assert!(
        attempted[0]
            .iter()
            .any(|expected| expected.stream_id == scope_stream && expected.version > 0),
        "the scope stream is a precondition of the share commit"
    );
    assert_eq!(result, Err(SharingError::Conflict));
    assert_eq!(
        w.store.event_count(),
        before + 1,
        "only the revocation was written"
    );
    assert!(w
        .store
        .events()
        .iter()
        .all(|recorded| !matches!(recorded.event, DomainEvent::ItemShared(_))));
    assert!(w.received(MEMBER).await.is_empty());
    let key = IdempotencyKey {
        principal_id: id(OWNER),
        command_type: "ShareItems".into(),
        scope_marker: w.topic.to_string(),
        key: command_id,
    };
    assert!(matches!(
        w.store.lookup_idempotent(&key, [0; 32]).await,
        Ok(None)
    ));
}

#[tokio::test]
async fn a_revocation_between_preview_and_commit_is_a_stale_preview_with_no_write() {
    let w = World::new().await;
    let material = id(36);
    let grant = w
        .register(
            material,
            OWNER,
            SourceBoundary::ConnectionInternal,
            Fetch::Fetched,
            "Design doc",
        )
        .await;
    let request = w.request(material, &[MEMBER]);
    let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
    w.revoke(grant).await;
    let before = w.store.event_count();
    assert_eq!(
        w.share(OWNER, &request, &preview).await,
        Err(SharingError::Conflict)
    );
    assert_eq!(w.store.event_count(), before, "a stale preview writes 0");
    assert!(w.received(MEMBER).await.is_empty());
}

#[tokio::test]
async fn a_revocation_after_sharing_keeps_the_copy_readable_and_blocks_a_new_share() {
    let w = World::new().await;
    let material = id(37);
    let grant = w
        .register(
            material,
            OWNER,
            SourceBoundary::ConnectionInternal,
            Fetch::Fetched,
            "Design doc",
        )
        .await;
    let request = w.request(material, &[MEMBER]);
    let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
    let shares = w.share(OWNER, &request, &preview).await.unwrap();
    w.revoke(grant).await;
    // The recipient keeps the stored copy and its boundary.
    let received = w.received(MEMBER).await;
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].content.body, STORED);
    assert_eq!(
        metadata(&received[0].content).online_boundary,
        Some(SourceBoundaryWire::ConnectionInternal)
    );
    // The registrant still sees and can stop that share.
    assert_eq!(
        w.service()
            .own_shares(id(OWNER), w.topic)
            .await
            .unwrap()
            .len(),
        1
    );
    // A new share of the revoked material is refused for its registrant with
    // the revoked-scope reason the connector flows use, whoever the
    // recipient is.
    assert_eq!(
        w.preview(OWNER, material, &[OTHER]).await.map(|_| ()),
        Err(SharingError::Invalid(MessageCodeWire::OnlineScopeRevoked))
    );
    handle_stop_sharing(
        StopSharingPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &principal(OWNER),
        StopSharingWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            share_id: shares[0],
        },
    )
    .await
    .unwrap();
    assert!(w.received(MEMBER).await.is_empty());
}

#[tokio::test]
async fn a_git_material_is_registrant_only_shareable_like_a_web_copy_and_ends_with_its_grant() {
    use ideapot_wire::connector::GitRefKindWire;
    let w = World::new().await;
    let material = id(40);
    let grant = seed_git_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        material,
        id(OWNER),
        "Guide",
        STORED,
    )
    .await;

    // The registrant sees where it came from and what was reviewed.
    let owner_view = w.workbench_for(OWNER).await;
    let mine = owner_view
        .materials
        .iter()
        .find(|item| item.material_id == material)
        .expect("the registrant's own Git material");
    assert_eq!(mine.channel, "Git document");
    assert_eq!(mine.original_location, "team/handbook:docs/guide.md");
    let online = mine.online.as_ref().expect("an online source");
    assert_eq!(online.version_kind.as_deref(), Some("Git commit"));
    assert!(online.can_refresh, "seeded on the branch main: tracked");
    assert!(!online.scope_revoked);
    let git = online.git.as_ref().expect("the Git source");
    assert_eq!(git.repository, "team/handbook");
    assert_eq!(git.path, "docs/guide.md");
    assert_eq!(git.ref_kind, GitRefKindWire::Branch);
    assert_eq!(git.reference, "main");
    assert!(git.tracked);
    assert_eq!(git.commit.as_deref(), Some("a".repeat(40).as_str()));
    assert_eq!(git.blob.as_deref(), Some("b".repeat(40).as_str()));
    assert_eq!(git.committed_at_micros, Some(1_699_999_000_000_000));

    // Nobody else reads it, and it is no common input.
    for viewer in [MEMBER, OTHER] {
        let view = w.workbench_for(viewer).await;
        assert!(
            view.materials
                .iter()
                .all(|item| item.material_id != material),
            "{viewer}"
        );
    }
    let (snapshot, registration) = w.workbench(material).await;
    assert_eq!(registration.audience, MaterialAudience::Registrant);
    assert!(
        !AccessService::<dyn AccessReadPort>::material_common_visible(
            &snapshot,
            &registration,
            false
        )
    );

    // It is shared like a web copy: its stored text and closed boundary.
    let request = w.request(material, &[MEMBER]);
    let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
    assert_eq!(preview.content[0].body, STORED);
    assert_eq!(
        metadata(&preview.content[0]).online_boundary,
        Some(SourceBoundaryWire::ConnectionInternal)
    );
    w.share(OWNER, &request, &preview).await.unwrap();
    let received = w.received(MEMBER).await;
    assert_eq!(received.len(), 1);
    let json = serde_json::to_string(&received).unwrap();
    for hidden in [
        grant.to_string(),
        "a".repeat(40),
        "b".repeat(40),
        "fake-git".to_owned(),
        id(OWNER).to_string(),
    ] {
        assert!(!json.contains(&hidden), "{hidden}: {json}");
    }
    // The recipient's own read of the shared material carries no Git source.
    let shared_view = w.workbench_for(MEMBER).await;
    assert!(shared_view
        .materials
        .iter()
        .filter(|item| item.material_id == material)
        .all(|item| item
            .online
            .as_ref()
            .is_none_or(|online| online.git.is_none())));

    // Revoking its grant excludes it for the registrant as for any online copy.
    w.revoke(grant).await;
    let owner_view = w.workbench_for(OWNER).await;
    let mine = owner_view
        .materials
        .iter()
        .find(|item| item.material_id == material)
        .unwrap();
    let online = mine.online.as_ref().unwrap();
    assert!(online.scope_revoked && !online.can_refresh);
    assert_eq!(
        w.preview(OWNER, material, &[OTHER]).await.map(|_| ()),
        Err(SharingError::Invalid(MessageCodeWire::OnlineScopeRevoked))
    );
}

#[tokio::test]
async fn a_slack_conversation_is_registrant_only_shareable_like_a_web_copy_and_ends_with_its_grant()
{
    use ideapot_application::testkit::connector_stub::seed_slack_material;
    use ideapot_wire::connector::ConversationUnitKindWire;
    let w = World::new().await;
    let material = id(41);
    let grant = seed_slack_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        material,
        id(OWNER),
        "Design thread",
        STORED,
    )
    .await;

    // The registrant sees the conversation, its scope and its counts.
    let owner_view = w.workbench_for(OWNER).await;
    let mine = owner_view
        .materials
        .iter()
        .find(|item| item.material_id == material)
        .expect("the registrant's own conversation");
    assert_eq!(mine.channel, "Slack conversation");
    assert_eq!(
        mine.original_location,
        "https://fake-workspace.slack.test/archives/C0ABCDEFGH/p1762765920000100"
    );
    let online = mine.online.as_ref().expect("an online source");
    assert_eq!(online.source, "Fake Slack");
    assert_eq!(online.boundary, "Private channel");
    assert_eq!(online.version_kind.as_deref(), Some("content digest"));
    assert_eq!(online.issue, None);
    assert!(online.git.is_none());
    assert!(!online.scope_revoked);
    let conversation = online.conversation.as_ref().expect("the conversation");
    assert_eq!(conversation.provider, "Slack");
    assert_eq!(conversation.unit, ConversationUnitKindWire::Thread);
    assert_eq!(
        conversation.scope_label,
        "Thread started 2025-11-10 09:12 UTC"
    );
    assert_eq!((conversation.messages, conversation.speakers), (4, 3));

    // Nobody else reads it, and it is no common input.
    for viewer in [MEMBER, OTHER] {
        let view = w.workbench_for(viewer).await;
        assert!(
            view.materials
                .iter()
                .all(|item| item.material_id != material),
            "{viewer}"
        );
    }
    let (snapshot, registration) = w.workbench(material).await;
    assert_eq!(registration.audience, MaterialAudience::Registrant);
    assert!(
        !AccessService::<dyn AccessReadPort>::material_common_visible(
            &snapshot,
            &registration,
            false
        )
    );

    // It is shared like a web copy: the preview names the channel's boundary
    // and what the copy covers, and the web screen warns for both channel
    // boundaries.
    let request = w.request(material, &[MEMBER]);
    let preview = w.preview(OWNER, material, &[MEMBER]).await.unwrap();
    assert_eq!(preview.content[0].body, STORED);
    assert_eq!(
        metadata(&preview.content[0]).online_boundary,
        Some(SourceBoundaryWire::PrivateChannel)
    );
    assert_eq!(
        metadata(&preview.content[0]).conversation_scope.as_deref(),
        Some("Thread started 2025-11-10 09:12 UTC")
    );
    w.share(OWNER, &request, &preview).await.unwrap();
    let received = w.received(MEMBER).await;
    assert_eq!(received.len(), 1);
    let json = serde_json::to_string(&received).unwrap();
    for hidden in [
        grant.to_string(),
        "fake-slack".to_owned(),
        id(OWNER).to_string(),
        "\"conversation\"".to_owned(),
        "messages".to_owned(),
        "speakers".to_owned(),
    ] {
        assert!(!json.contains(&hidden), "{hidden}: {json}");
    }
    // The recipient does read what the copy covers, beside the boundary.
    assert_eq!(
        metadata(&received[0].content).conversation_scope.as_deref(),
        Some("Thread started 2025-11-10 09:12 UTC")
    );
    // The recipient does see the source address of the stored copy: the
    // permalink names the channel and message by design.
    assert!(json.contains("https://fake-workspace.slack.test/archives/C0ABCDEFGH/"));
    // The recipient's own read of the shared material carries no conversation.
    let shared_view = w.workbench_for(MEMBER).await;
    assert!(shared_view
        .materials
        .iter()
        .filter(|item| item.material_id == material)
        .all(|item| item
            .online
            .as_ref()
            .is_none_or(|online| online.conversation.is_none())));

    // Revoking its grant excludes it for the registrant as for any online copy.
    w.revoke(grant).await;
    let owner_view = w.workbench_for(OWNER).await;
    let mine = owner_view
        .materials
        .iter()
        .find(|item| item.material_id == material)
        .unwrap();
    let online = mine.online.as_ref().unwrap();
    assert!(online.scope_revoked && !online.can_refresh);
    assert_eq!(
        w.preview(OWNER, material, &[OTHER]).await.map(|_| ()),
        Err(SharingError::Invalid(MessageCodeWire::OnlineScopeRevoked))
    );
}
