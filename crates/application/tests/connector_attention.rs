// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Connector change attention (epic 11, entry 11) against the in-memory
//! ledger: a revoked scope, a recorded access loss, an unconfirmed import, a
//! newer version at the source and a reviewed Git version gone from its
//! branch are derived on every read from the one snapshot the attention read
//! already folds, never stored. The expected keys, sentences and links are
//! written independently of the service; the states are compared with what
//! S-05 draws for the same viewer.
//!
//! Facts are committed straight through the commit port (the connector
//! commands themselves are the subject of their own entries).

use async_trait::async_trait;
use ideapot_application::ports::topic::TopicListSnapshot;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    connector_stub::{
        seed_connector_material, seed_connector_scope, seed_git_material, seed_slack_material,
    },
    determinism_fakes::{FakeClock, FakeId},
    inspection::contains_uuid as has_uuid,
};
use ideapot_application::*;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    connector::ReviewedAtSourceWire,
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire, StopSharingWire},
    workbench::MaterialWire,
    AttentionCategoryWire as Category, AttentionImportanceWire as Importance, AttentionItemWire,
    AttentionLinkWire, AttentionListWire, AttentionScreenWire as Screen,
    NotificationDeliveryWire as Delivery,
};
use parking_lot::Mutex;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

/// The topic owner; registers every material.
const OWNER: u128 = 1;
/// Shared recipient.
const R: u128 = 2;
/// A member the material is never shared with.
const C: u128 = 3;
/// A member the material is shared with and who is removed later.
const GONE: u128 = 4;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;
const DAY_MS: i64 = 86_400_000;

const V1: &str = "# Plan\nversion one\n";
const V2: &str = "# Plan\nversion two\n";
const V3: &str = "# Plan\nversion three\n";

const SCOPE: &str = "connector_scope_revoked";
const LOST: &str = "connector_access_lost";
const UNCONFIRMED: &str = "connector_unconfirmed";
const NEWER: &str = "connector_newer_version";
const REVIEWED: &str = "connector_reviewed_version_unavailable";
const KINDS: [&str; 5] = [SCOPE, LOST, UNCONFIRMED, NEWER, REVIEWED];

/// Everything an item must never carry: titles, locations, providers,
/// markers, reasons and handles.
const SECRETS: [&str; 14] = [
    "SECRET title",
    "connector-fake",
    "team/handbook",
    "docs/guide.md",
    "fake-docs",
    "fake-git",
    "fake-slack",
    "Fake team docs",
    "Fake Git host",
    "Fake Slack",
    "SECRET denied reason",
    "olive",
    "rita",
    "carl",
];

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn human(n: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(n).to_string(),
        },
    }
}

/// The independent item key oracle (`attention-item-v1`).
fn key(kind: &str, topic: Uuid, material: Uuid, revision: Uuid) -> String {
    let mut hash = Sha256::new();
    hash.update(b"attention-item-v1");
    hash.update(kind.as_bytes());
    hash.update([0]);
    hash.update(topic.as_bytes());
    hash.update(material.as_bytes());
    hash.update(revision.as_bytes());
    AttentionItemKey(hash.finalize().into()).to_hex()
}

// The fixed sentences, written out here independently of the service.
fn newer_text(version: u64, gone: bool, shared: bool) -> [String; 3] {
    let mut reason = format!(
        "A newer version of a material you imported was found at its source. The topic still uses version {version}."
    );
    if gone {
        reason.push_str(" The reviewed commit is no longer on the tracked branch.");
    }
    [
        reason,
        format!(
            "Nothing changes until you adopt it: your claims that cite this material still rely on version {version}."
        ),
        if shared {
            "This material is shared. To adopt the newer version, stop sharing it first, then compare and adopt."
        } else {
            "Compare the newer version with the one in use, then adopt it if it should replace it."
        }
        .into(),
    ]
}

fn reviewed_text(version: u64) -> [String; 3] {
    [
        "The reviewed version of a material you imported is no longer on its tracked branch at the source.".into(),
        format!("The topic keeps using the stored copy of version {version}, but it can no longer be checked against the source."),
        "Refresh from the source later, or keep relying on the stored copy.".into(),
    ]
}

fn lost_text(version: u64, registrant: bool) -> [String; 3] {
    [
        if registrant {
            "The source of a material you imported no longer gives access to it."
        } else {
            "The source of a material shared with you no longer gives access to it."
        }
        .into(),
        if registrant {
            format!("Version {version} stays stored, but it is unavailable as evidence until access is restored.")
        } else {
            "The stored copy is unavailable as evidence until access is restored.".into()
        },
        if registrant {
            "Refresh from the source when access may be back. If the document was removed at its source, withdraw the material."
        } else {
            "Do not rely on it as current evidence until access is restored."
        }
        .into(),
    ]
}

fn scope_text(registrant: bool) -> [String; 3] {
    [
        if registrant {
            "The connector scope of a material you imported was revoked."
        } else {
            "The connector scope of a material shared with you was revoked."
        }
        .into(),
        "Its recorded versions stay, but it cannot be imported again, refreshed, or cited as new evidence.".into(),
        if registrant {
            "Ask a sharing administrator to allow the scope again if you still need this material."
        } else {
            "Rely only on its recorded versions; it cannot be cited as new evidence."
        }
        .into(),
    ]
}

fn unconfirmed_text() -> [String; 3] {
    [
        "A material you imported was recorded as unconfirmed because its source could not be fetched.".into(),
        "It cannot be cited as evidence or used as input until an import succeeds.".into(),
        "Use Import again on the material when the source may be reachable.".into(),
    ]
}

fn texts(item: &AttentionItemWire) -> [String; 3] {
    [
        item.reason.clone(),
        item.impact.clone(),
        item.action.clone(),
    ]
}

// ── Ports ─────────────────────────────────────────────────────────────────

struct Topics {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(&self, _viewer: Uuid) -> Result<TopicListSnapshot, PortError> {
        let mut listed = Vec::new();
        if let Some(snapshot) = self.store.topic_access_snapshot(self.topic).await? {
            listed.push((
                TopicListItem {
                    topic_id: self.topic,
                    title: "Connectors".into(),
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, LedgerPosition(self.store.event_count() as u64)))
    }
}

/// Counts every full snapshot and light access snapshot of one read.
struct Reads {
    store: Arc<MemoryCommitPort>,
    snapshots: AtomicUsize,
    access: AtomicUsize,
    /// A fact committed right after the full snapshot is returned.
    inject: Mutex<Option<CommitBatch>>,
}

impl Reads {
    fn new(store: &Arc<MemoryCommitPort>) -> Arc<Self> {
        Arc::new(Self {
            store: store.clone(),
            snapshots: AtomicUsize::new(0),
            access: AtomicUsize::new(0),
            inject: Mutex::new(None),
        })
    }

    fn counts(&self) -> (usize, usize) {
        (
            self.snapshots.load(Ordering::SeqCst),
            self.access.load(Ordering::SeqCst),
        )
    }
}

#[async_trait]
impl WorkbenchReadPort for Reads {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        let snapshot = self.store.workbench_snapshot(topic).await?;
        let batch = self.inject.lock().take();
        if let Some(batch) = batch {
            self.store.commit(batch).await?;
        }
        Ok(snapshot)
    }
}

#[async_trait]
impl AccessReadPort for Reads {
    async fn topic_access_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.access.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic).await
    }

    async fn topic_access_snapshots(
        &self,
        viewer: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(viewer).await
    }
}

// ── The world ─────────────────────────────────────────────────────────────

/// One connector material the world registered.
#[derive(Clone, Copy)]
struct Mat {
    id: Uuid,
    /// The event that registered it.
    registered: Uuid,
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    steps: AtomicU64,
    contents: AtomicU64,
    commands: AtomicU64,
    materials: Mutex<Vec<Uuid>>,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for (member, handle) in [(OWNER, "olive"), (R, "rita"), (C, "carl"), (GONE, "gale")] {
            store.set_handle(id(member), handle);
        }
        let ids = FakeId::new(100, 1000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Connectors".into(),
                purpose: "Keep the sources current".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        let world = Self {
            store,
            ids,
            clock,
            topic,
            steps: AtomicU64::new(0),
            contents: AtomicU64::new(0),
            commands: AtomicU64::new(0),
            materials: Mutex::new(Vec::new()),
        };
        for member in [R, C, GONE] {
            world.membership(member, MembershipAction::Admit).await;
        }
        world
    }

    fn command(&self) -> Uuid {
        id(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn membership(&self, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: self.command(),
                topic_id: self.topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    fn remember(&self, mat: Mat) -> Mat {
        self.materials.lock().push(mat.id);
        mat
    }

    /// A confirmed web material of `registrant` (a seeded registration).
    async fn web(&self, material: u128, registrant: u128) -> Mat {
        let material = id(material);
        seed_connector_material(
            self.store.as_ref(),
            self.store.as_ref(),
            self.topic,
            material,
            id(registrant),
            "SECRET title web",
            V1,
        )
        .await;
        self.remember(Mat {
            id: material,
            registered: seeded_event(material),
        })
    }

    async fn git(&self, material: u128) -> Mat {
        let material = id(material);
        seed_git_material(
            self.store.as_ref(),
            self.store.as_ref(),
            self.topic,
            material,
            id(OWNER),
            "SECRET title git",
            V1,
        )
        .await;
        self.remember(Mat {
            id: material,
            registered: seeded_event(material),
        })
    }

    async fn slack(&self, material: u128) -> Mat {
        let material = id(material);
        seed_slack_material(
            self.store.as_ref(),
            self.store.as_ref(),
            self.topic,
            material,
            id(OWNER),
            "SECRET title slack",
            "Transcript text",
        )
        .await;
        self.remember(Mat {
            id: material,
            registered: seeded_event(material),
        })
    }

    /// The import that could not fetch: the registration recorded as
    /// unconfirmed, with its issue and no text.
    async fn unconfirmed(&self, material: u128) -> Mat {
        self.unconfirmed_with(material, MaterialAudience::Registrant)
            .await
    }

    /// An unconfirmed import recorded with the given stored audience.
    async fn unconfirmed_with(&self, material: u128, audience: MaterialAudience) -> Mat {
        let material = id(material);
        let grant = seed_connector_scope(
            self.store.as_ref(),
            self.store.as_ref(),
            self.topic,
            "fake-docs",
            "http://connector-fake:8090",
            "/",
        )
        .await;
        let (title, write_title) = self.fresh();
        let (body, write_body) = self.fresh();
        let (location, write_location) = self.fresh();
        let (provider, write_provider) = self.fresh();
        let event = DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: self.topic,
            title,
            body,
            original_location: Some(location),
            source_revision: None,
            authored_at_micros: None,
            audience,
            registered_by: id(OWNER),
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider,
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_000_000_000,
                version: None,
                format: None,
                body_sha256: None,
                issue: Some(ConnectorIssue::TimedOut),
                revision: None,
                grant: Some(grant),
                git: None,
                conversation: None,
            }),
        });
        let registered = self
            .commit(
                material,
                OWNER,
                event,
                vec![
                    write_title("SECRET title unconfirmed"),
                    write_body(""),
                    write_location("http://connector-fake:8090/docs/late.md"),
                    write_provider("Fake team docs"),
                ],
            )
            .await;
        self.remember(Mat {
            id: material,
            registered,
        })
    }

    /// A fresh content reference and the write that stores a text under it.
    fn fresh(&self) -> (ContentRef, impl FnOnce(&str) -> ContentWrite) {
        let reference = ContentRef {
            content_id: id(
                0xC0_0000_0000 + u128::from(self.contents.fetch_add(1, Ordering::SeqCst))
            ),
            version: 1,
        };
        let stored = reference.clone();
        (reference, move |text: &str| ContentWrite {
            reference: stored,
            body: text.into(),
        })
    }

    /// Commits one fact on `stream`, recorded one millisecond after the last;
    /// returns its event id.
    async fn commit(
        &self,
        stream: Uuid,
        actor: u128,
        event: DomainEvent,
        content_writes: Vec<ContentWrite>,
    ) -> Uuid {
        let version = self.store.load_events(stream).await.expect("stream").len() as u64;
        let step = self.steps.fetch_add(1, Ordering::SeqCst) + 1;
        let event_id = id(0xA77E_0000_0000 + u128::from(step));
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id,
                        causation_id: event_id,
                        correlation_id: event_id,
                        actor: human(actor).actor,
                        recorded_at: NOW_MS * 1_000 + step as i64 * 1_000,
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
                        principal_id: id(actor),
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key: event_id,
                    },
                    request_digest: [0; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("fixture commit");
        event_id
    }

    /// When `event` was recorded.
    fn at(&self, event: Uuid) -> i64 {
        self.store
            .events()
            .into_iter()
            .find(|recorded| recorded.header.event_id == event)
            .expect("the event")
            .header
            .recorded_at
    }

    /// The source of the material's current version and that version's number.
    async fn current(&self, mat: Mat) -> (ConnectorSource, u64) {
        let (mut source, mut version) = (None, 0);
        for recorded in self.store.load_events(mat.id).await.expect("stream") {
            match recorded.event {
                DomainEvent::MaterialRegistered(e) => {
                    source = e.connector;
                    version = 1;
                }
                DomainEvent::MaterialRevised(e) => {
                    source = e.connector;
                    version = e.version;
                }
                _ => {}
            }
        }
        (source.expect("an online material"), version)
    }

    /// The current source as a fetch of `body` with `marker` would record it
    /// (for Git the marker is the commit id).
    async fn fetched(
        &self,
        mat: Mat,
        body: &str,
        marker: &str,
    ) -> (ConnectorSource, u64, [ContentWrite; 2]) {
        let (mut source, version) = self.current(mat).await;
        let (marker_ref, marker_write) = self.fresh();
        let (_, body_write) = self.fresh();
        source.body_sha256 = Some(ContentDigest::of(body.as_bytes()));
        source.version = source.version.or(Some(ConnectorVersion::ETag));
        source.format = source.format.or(Some(OnlineFormat::Markdown));
        source.issue = None;
        source.collected_at_micros += 1_000;
        source.revision = Some(marker_ref);
        if let Some(pin) = source.git.as_mut().and_then(|git| git.pin.as_mut()) {
            pin.commit = GitObjectId::parse(marker).expect("a full commit id");
        }
        // The first write stores the body and names its reference.
        let writes = [body_write(body), marker_write(marker)];
        (source, version, writes)
    }

    /// The registrant's pass found `body` (and, for Git, the reviewed state)
    /// at the source.
    async fn observe(
        &self,
        mat: Mat,
        body: &str,
        marker: &str,
        reviewed: Option<ReviewedAtSource>,
    ) -> Uuid {
        let (source, version, writes) = self.fetched(mat, body, marker).await;
        let body_ref = writes[0].reference.clone();
        self.commit(
            mat.id,
            OWNER,
            DomainEvent::MaterialUpstreamChanged(MaterialUpstreamChanged {
                schema_version: 1,
                material_id: mat.id,
                topic_id: self.topic,
                observed_by: id(OWNER),
                compared_version: version,
                body: body_ref,
                connector: source,
                reviewed_at_source: reviewed,
            }),
            writes.into(),
        )
        .await
    }

    /// The registrant adopts the newer version, or imports again.
    async fn adopt(&self, mat: Mat, body: &str, marker: &str) -> Uuid {
        let (source, version, writes) = self.fetched(mat, body, marker).await;
        let body_ref = writes[0].reference.clone();
        let (reason_ref, reason_write) = self.fresh();
        let mut writes: Vec<ContentWrite> = writes.into();
        writes.push(reason_write(
            "Adopted the newer version found at the source.",
        ));
        self.commit(
            mat.id,
            OWNER,
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: mat.id,
                topic_id: self.topic,
                version: version + 1,
                body: body_ref,
                reason: reason_ref,
                revised_by: id(OWNER),
                attachment: None,
                connector: Some(source),
            }),
            writes,
        )
        .await
    }

    async fn lose(&self, mat: Mat, by: u128) -> Uuid {
        let (reason, write) = self.fresh();
        self.commit(
            mat.id,
            by,
            DomainEvent::MaterialAccessLost(MaterialAccessLost {
                schema_version: 1,
                material_id: mat.id,
                topic_id: self.topic,
                reported_by: id(by),
                reason,
            }),
            vec![write("SECRET denied reason")],
        )
        .await
    }

    async fn restore(&self, mat: Mat, by: u128) -> Uuid {
        self.commit(
            mat.id,
            by,
            DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
                schema_version: 1,
                material_id: mat.id,
                topic_id: self.topic,
                restored_by: id(by),
            }),
            Vec::new(),
        )
        .await
    }

    async fn withdraw(&self, mat: Mat) -> Uuid {
        let (reason, write) = self.fresh();
        self.commit(
            mat.id,
            OWNER,
            DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
                schema_version: 1,
                material_id: mat.id,
                topic_id: self.topic,
                withdrawn_by: id(OWNER),
                reason,
            }),
            vec![write("Not needed")],
        )
        .await
    }

    /// The grant that is active for the fake web connection.
    async fn web_grant(&self) -> Uuid {
        seed_connector_scope(
            self.store.as_ref(),
            self.store.as_ref(),
            self.topic,
            "fake-docs",
            "http://connector-fake:8090",
            "/",
        )
        .await
    }

    async fn revoke(&self, grant: Uuid) -> Uuid {
        self.commit(
            connector_scope_stream_id(self.topic),
            OWNER,
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
                ConnectorScopeRevoked {
                    topic_id: self.topic,
                    grant_id: grant,
                    revoked_by: id(OWNER),
                },
            )),
            Vec::new(),
        )
        .await
    }

    /// Allows the same web scope again; returns the new grant.
    async fn regrant(&self) -> Uuid {
        self.web_grant().await
    }

    async fn share(&self, mat: Mat, recipients: &[u128]) -> Uuid {
        let request = SharingPreviewRequestWire {
            topic_id: self.topic,
            items: vec![ShareSelectionWire::Material {
                material_id: mat.id,
            }],
            recipients: recipients.iter().map(|member| id(*member)).collect(),
        };
        let preview =
            SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
                .preview(id(OWNER), request.clone())
                .await
                .expect("preview");
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ShareItemsWire {
                command_id: self.command(),
                topic_id: self.topic,
                items: request.items,
                recipients: request.recipients,
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .expect("share")[0]
    }

    async fn stop_sharing(&self, share: Uuid) {
        handle_stop_sharing(
            StopSharingPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            StopSharingWire {
                command_id: self.command(),
                topic_id: self.topic,
                share_id: share,
            },
        )
        .await
        .expect("stop sharing");
    }

    // ── Reading ───────────────────────────────────────────────────────────

    fn personal(&self) -> AttentionCommandPorts<'_> {
        AttentionCommandPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    fn read_ports(&self, reads: &Arc<Reads>) -> AttentionReadPorts<'_> {
        AttentionReadPorts {
            topic_list: Arc::new(Topics {
                store: self.store.clone(),
                topic: self.topic,
            }),
            access: reads.clone(),
            workbench: reads.clone(),
            sessions: Some(self.store.clone() as Arc<dyn AiSessionReadPort>),
            content: self.store.clone(),
            ledger: self.store.as_ref(),
            clock: self.clock.clone(),
        }
    }

    async fn try_list(&self, viewer: u128) -> Result<AttentionListWire, AttentionError> {
        let reads = Reads::new(&self.store);
        AttentionService {
            ports: self.read_ports(&reads),
        }
        .read_reflected(&human(viewer), Some(self.topic))
        .await
        .map(|read| read.0)
    }

    async fn list(&self, viewer: u128) -> AttentionListWire {
        self.try_list(viewer).await.expect("attention list")
    }

    /// The connector items the viewer reads (the ones that link to an S-05
    /// material), read without any write and without any identifier,
    /// title, location, marker or reason in them.
    async fn items(&self, viewer: u128) -> Vec<AttentionItemWire> {
        let events = self.store.event_count();
        let list = self.list(viewer).await;
        assert_eq!(self.store.event_count(), events, "a read writes nothing");
        let items = connector_items(&list);
        for item in &items {
            let mut json = serde_json::to_string(item)
                .unwrap()
                .replace(&self.topic.to_string(), "TOPIC");
            for material in self.materials.lock().iter() {
                json = json.replace(&format!("material-{material}"), "material-ID");
            }
            assert!(!has_uuid(&json), "{json}");
            for secret in SECRETS {
                assert!(!json.contains(secret), "{secret}: {json}");
            }
            assert_eq!(item.category, Category::ChangesAffectingMe);
            assert_eq!(item.importance, Importance::Normal);
            assert_eq!(item.topic_id, self.topic);
        }
        items
    }

    async fn mark(&self, viewer: u128, keys: Vec<String>) {
        mark_attention_read(
            self.personal(),
            self.read_ports(&Reads::new(&self.store)),
            &human(viewer),
            Some(self.topic),
            keys,
            self.command(),
        )
        .await
        .expect("marked");
    }

    /// The viewer's S-05 rows by material.
    async fn s05(&self, viewer: u128) -> BTreeMap<Uuid, MaterialWire> {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read(id(viewer), self.topic)
        .await
        .expect("S-05")
        .materials
        .into_iter()
        .map(|row| (row.material_id, row))
        .collect()
    }

    /// Which kind of item `item` is, found by recomputing its key from every
    /// event of the world.
    fn kind_of(&self, item: &AttentionItemWire) -> &'static str {
        let material = material_of(item);
        for kind in KINDS {
            for recorded in self.store.events() {
                if item.item_key == key(kind, self.topic, material, recorded.header.event_id) {
                    return kind;
                }
            }
        }
        panic!("no connector kind and event give {}", item.item_key);
    }

    /// The item kinds the viewer reads, by material.
    async fn kinds(&self, viewer: u128) -> BTreeMap<Uuid, &'static str> {
        self.items(viewer)
            .await
            .iter()
            .map(|item| (material_of(item), self.kind_of(item)))
            .collect()
    }
}

fn seeded_event(material: Uuid) -> Uuid {
    id(0x5eed_0001_0000_0000_0000 | material.as_u128())
}

fn connector_items(list: &AttentionListWire) -> Vec<AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| {
            item.links
                .iter()
                .any(|link| link.anchor.starts_with("material-"))
        })
        .cloned()
        .collect()
}

fn material_of(item: &AttentionItemWire) -> Uuid {
    item.links[0]
        .anchor
        .strip_prefix("material-")
        .and_then(|text| text.parse().ok())
        .expect("a material anchor")
}

fn link(material: Uuid) -> Vec<AttentionLinkWire> {
    vec![AttentionLinkWire {
        label: "Open the material".into(),
        anchor: format!("material-{material}"),
        screen: Screen::Topic,
    }]
}

/// What S-05 draws about `row` for its viewer, in the order the items rank
/// it: the one state whose action the others wait for.
fn drawn(row: &MaterialWire) -> Option<&'static str> {
    let online = row.online.as_ref()?;
    if row.withdrawal.is_some() {
        return None;
    }
    if online.scope_revoked {
        return Some(SCOPE);
    }
    // Only the registrant's own report is a refresh's loss.
    if row
        .access_losses
        .iter()
        .any(|loss| loss.changed_by == "olive")
    {
        return Some(LOST);
    }
    if online.can_import_again {
        return Some(UNCONFIRMED);
    }
    if online.newer.is_some() {
        return Some(NEWER);
    }
    if online.git.as_ref().is_some_and(|git| {
        matches!(
            git.reviewed_at_source,
            Some(ReviewedAtSourceWire::Unavailable)
        )
    }) {
        return Some(REVIEWED);
    }
    None
}

/// The S-05 states and the items agree for every viewer.
async fn assert_parity(w: &World, step: &str) {
    for viewer in [OWNER, R, C] {
        let expected: BTreeMap<Uuid, &'static str> = w
            .s05(viewer)
            .await
            .iter()
            .filter_map(|(material, row)| drawn(row).map(|kind| (*material, kind)))
            .collect();
        assert_eq!(w.kinds(viewer).await, expected, "{step}: viewer {viewer}");
    }
}

// ── Newer version ─────────────────────────────────────────────────────────

#[tokio::test]
async fn a_newer_version_is_the_registrants_alone_and_follows_its_observation() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    for viewer in [OWNER, R, C, GONE] {
        assert!(w.items(viewer).await.is_empty());
    }
    let nothing_for_c = w.list(C).await;

    let seen = w.observe(m, V2, "\"v2\"", None).await;
    let items = w.items(OWNER).await;
    let [item] = items.as_slice() else {
        panic!("one item: {items:?}")
    };
    assert_eq!(item.item_key, key(NEWER, w.topic, m.id, seen));
    assert_eq!(texts(item), newer_text(1, false, false));
    assert_eq!(item.links, link(m.id));
    assert_eq!(item.since_micros, w.at(seen));
    assert!(!item.read && item.announce);
    // Nobody else: the list is the one a topic without the material reads.
    for viewer in [R, C, GONE] {
        assert!(w.items(viewer).await.is_empty());
    }
    assert_eq!(w.list(C).await, nothing_for_c);
    assert_eq!(
        w.try_list(OUTSIDER).await,
        Err(AttentionError::NotFound),
        "a stranger learns nothing"
    );

    // Reading again, and the same text found under another marker, keep the
    // key; the text of another version is a new observation.
    assert_eq!(w.items(OWNER).await, items);
    w.observe(m, V2, "\"v2-again\"", None).await;
    assert_eq!(w.items(OWNER).await[0].item_key, item.item_key);
    let third = w.observe(m, V3, "\"v3\"", None).await;
    let items = w.items(OWNER).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item_key, key(NEWER, w.topic, m.id, third));
    assert_eq!(items[0].since_micros, w.at(third));

    // Adopting it closes the item; so does the source returning to the
    // version in use.
    w.adopt(m, V3, "\"v3\"").await;
    assert!(w.items(OWNER).await.is_empty());
    let n = w.web(31, OWNER).await;
    w.observe(n, V2, "\"v2\"", None).await;
    assert_eq!(w.items(OWNER).await.len(), 1);
    w.observe(n, V1, "\"v1\"", None).await;
    assert!(w.items(OWNER).await.is_empty());
}

#[tokio::test]
async fn a_newer_version_of_a_shared_copy_says_so_and_stays_the_registrants() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    w.share(m, &[R]).await;
    let seen = w.observe(m, V2, "\"v2\"", None).await;
    let items = w.items(OWNER).await;
    let [item] = items.as_slice() else {
        panic!("one item: {items:?}")
    };
    assert_eq!(item.item_key, key(NEWER, w.topic, m.id, seen));
    assert_eq!(texts(item), newer_text(1, false, true));
    for viewer in [R, C] {
        assert!(w.items(viewer).await.is_empty(), "the recipient reads none");
    }
}

#[tokio::test]
async fn a_withdrawn_material_has_no_item_of_any_kind() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    w.share(m, &[R]).await;
    w.observe(m, V2, "\"v2\"", None).await;
    w.lose(m, OWNER).await;
    assert_eq!(w.items(OWNER).await.len(), 1);
    w.withdraw(m).await;
    for viewer in [OWNER, R, C] {
        assert!(w.items(viewer).await.is_empty());
    }
    let u = w.unconfirmed(31).await;
    assert_eq!(w.items(OWNER).await.len(), 1);
    w.withdraw(u).await;
    assert!(w.items(OWNER).await.is_empty());
}

#[tokio::test]
async fn a_requested_deletion_takes_every_connector_item_away() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    let other = w.web(31, OWNER).await;
    w.share(m, &[R]).await;
    let lost = w.lose(m, OWNER).await;
    w.lose(other, OWNER).await;
    let items = w.items(OWNER).await;
    assert_eq!(items.len(), 2);
    assert_eq!(
        w.kinds(OWNER).await.get(&m.id),
        Some(&LOST),
        "the registrant's item exists before the request"
    );
    assert!(items
        .iter()
        .any(|item| item.item_key == key(LOST, w.topic, m.id, lost)));
    assert_eq!(
        w.kinds(R).await.get(&m.id),
        Some(&LOST),
        "so does the recipient's"
    );

    w.commit(
        m.id,
        OWNER,
        DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
            schema_version: 1,
            topic_id: w.topic,
            material_id: m.id,
            material_version: 1,
            requested_by: id(OWNER),
        }),
        Vec::new(),
    )
    .await;
    // The requested material has no item for anyone; the other import keeps its.
    assert_eq!(
        w.kinds(OWNER).await,
        BTreeMap::from([(other.id, LOST)]),
        "the registrant's item for the requested import is gone"
    );
    assert!(w.items(R).await.is_empty(), "so is the recipient's");
}

// ── Access loss ───────────────────────────────────────────────────────────

#[tokio::test]
async fn a_loss_reaches_the_registrant_and_the_current_recipients_and_ends_with_its_restoration() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    let share = w.share(m, &[R, GONE]).await;
    let seen = w.observe(m, V2, "\"v2\"", None).await;
    assert_eq!(w.items(OWNER).await.len(), 1, "the newer version");

    let lost = w.lose(m, OWNER).await;
    let expected = key(LOST, w.topic, m.id, lost);
    let registrant = w.items(OWNER).await;
    let [item] = registrant.as_slice() else {
        panic!("one item: {registrant:?}")
    };
    // The loss outranks the newer version.
    assert_eq!(item.item_key, expected);
    assert_eq!(texts(item), lost_text(1, true));
    assert_eq!(item.links, link(m.id));
    assert_eq!(item.since_micros, w.at(lost));
    for viewer in [R, GONE] {
        let items = w.items(viewer).await;
        let [item] = items.as_slice() else {
            panic!("one item for {viewer}: {items:?}")
        };
        assert_eq!(item.item_key, expected);
        assert_eq!(texts(item), lost_text(1, false));
        assert_eq!(item.links, link(m.id));
    }
    assert!(w.items(C).await.is_empty());

    // A report by another member makes no item and closes none.
    w.lose(m, R).await;
    assert_eq!(w.items(OWNER).await, registrant);
    assert_eq!(w.items(R).await[0].item_key, expected);
    assert!(w.items(C).await.is_empty());

    // The registrant's restoration closes theirs only: the lower item
    // returns under its first key; the recipients' item is gone.
    w.restore(m, OWNER).await;
    let items = w.items(OWNER).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item_key, key(NEWER, w.topic, m.id, seen));
    for viewer in [R, GONE, C] {
        assert!(w.items(viewer).await.is_empty());
    }

    // Lost again: a new transition is a new key; stopping the share or
    // removing the member takes the recipients' items away.
    let again = w.lose(m, OWNER).await;
    assert_eq!(
        w.items(OWNER).await[0].item_key,
        key(LOST, w.topic, m.id, again)
    );
    assert_eq!(w.items(R).await.len(), 1);
    assert_eq!(w.items(GONE).await.len(), 1);
    w.membership(GONE, MembershipAction::Remove).await;
    assert_eq!(w.try_list(GONE).await, Err(AttentionError::NotFound));
    assert_eq!(w.items(R).await.len(), 1);
    w.stop_sharing(share).await;
    assert!(w.items(R).await.is_empty());
    assert_eq!(w.items(OWNER).await.len(), 1);
}

#[tokio::test]
async fn another_members_report_alone_makes_no_connector_item() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    w.share(m, &[R]).await;
    w.lose(m, R).await;
    for viewer in [OWNER, R, C] {
        assert!(w.items(viewer).await.is_empty());
    }
}

// ── Unconfirmed ───────────────────────────────────────────────────────────

#[tokio::test]
async fn an_unconfirmed_import_is_the_registrants_and_ends_when_an_import_succeeds() {
    let w = World::new().await;
    let u = w.unconfirmed(30).await;
    let items = w.items(OWNER).await;
    let [item] = items.as_slice() else {
        panic!("one item: {items:?}")
    };
    assert_eq!(item.item_key, key(UNCONFIRMED, w.topic, u.id, u.registered));
    assert_eq!(texts(item), unconfirmed_text());
    assert_eq!(item.links, link(u.id));
    assert_eq!(item.since_micros, w.at(u.registered));
    for viewer in [R, C, GONE] {
        assert!(w.items(viewer).await.is_empty());
    }
    w.adopt(u, V1, "\"v1\"").await;
    assert!(w.items(OWNER).await.is_empty());
}

// ── Scope ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_revoked_scope_outranks_everything_and_a_regrant_returns_what_it_hid() {
    let w = World::new().await;
    let shared = w.web(30, OWNER).await;
    let share = w.share(shared, &[R]).await;
    let pending = w.unconfirmed(31).await;
    let grant = w.web_grant().await;
    let before_owner = w.items(OWNER).await;
    assert_eq!(before_owner.len(), 1, "only the unconfirmed one");
    let hidden = before_owner[0].clone();
    w.mark(OWNER, vec![hidden.item_key.clone()]).await;
    assert!(w.items(OWNER).await[0].read);

    let revoked = w.revoke(grant).await;
    let owner = w.items(OWNER).await;
    assert_eq!(owner.len(), 2);
    let by_material: BTreeMap<Uuid, &AttentionItemWire> =
        owner.iter().map(|item| (material_of(item), item)).collect();
    for material in [shared, pending] {
        let item = by_material[&material.id];
        assert_eq!(item.item_key, key(SCOPE, w.topic, material.id, revoked));
        assert_eq!(texts(item), scope_text(true));
        assert_eq!(item.links, link(material.id));
        assert_eq!(item.since_micros, w.at(revoked));
        assert!(!item.read);
    }
    // The recipient reads the shared copy's only; others read nothing.
    let recipient = w.items(R).await;
    let [item] = recipient.as_slice() else {
        panic!("one item: {recipient:?}")
    };
    assert_eq!(material_of(item), shared.id);
    assert_eq!(item.item_key, key(SCOPE, w.topic, shared.id, revoked));
    assert_eq!(texts(item), scope_text(false));
    for viewer in [C, GONE] {
        assert!(w.items(viewer).await.is_empty());
    }

    // The same scope allowed again: both are gone and the unconfirmed one
    // is the item it was, still read.
    w.regrant().await;
    let owner = w.items(OWNER).await;
    assert_eq!(owner.len(), 1);
    assert_eq!(owner[0].item_key, hidden.item_key);
    assert_eq!(texts(&owner[0]), unconfirmed_text());
    assert!(owner[0].read && !owner[0].announce);
    assert!(w.items(R).await.is_empty());

    // Revoked once more: a new revocation is a new key and an unread item.
    let second = w.revoke(w.web_grant().await).await;
    let again = w.items(OWNER).await;
    assert!(again
        .iter()
        .all(|item| item.item_key == key(SCOPE, w.topic, material_of(item), second) && !item.read));
    // Stopping the share takes the recipient's item away.
    w.stop_sharing(share).await;
    assert!(w.items(R).await.is_empty());
}

#[tokio::test]
async fn a_scope_that_contradicts_itself_fails_closed_as_a_revoked_scope_on_both_surfaces() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    w.share(m, &[R]).await;
    // A revocation of a grant that never existed: no honest writer makes it.
    w.revoke(id(0xDEAD_BEEF)).await;
    // No revocation can be named, so the item is keyed on the version's event.
    let expected = key(SCOPE, w.topic, m.id, m.registered);
    for (viewer, registrant) in [(OWNER, true), (R, false)] {
        let items = w.items(viewer).await;
        let [item] = items.as_slice() else {
            panic!("one item for {viewer}: {items:?}")
        };
        assert_eq!(item.item_key, expected);
        assert_eq!(texts(item), scope_text(registrant));
        assert_eq!(item.since_micros, w.at(m.registered));
        assert_eq!(drawn(&w.s05(viewer).await[&m.id]), Some(SCOPE));
    }
    // The members who cannot see the material are not judged by it.
    for viewer in [C, GONE] {
        assert!(w.items(viewer).await.is_empty());
        assert!(w.s05(viewer).await.is_empty());
    }
}

#[tokio::test]
async fn an_unshared_registration_with_a_malformed_audience_fails_only_the_registrants_read() {
    let w = World::new().await;
    // A topic-wide audience is invalid for a connector registration; it must
    // not make the material anyone else's to be judged by.
    w.unconfirmed_with(30, MaterialAudience::TopicMembers).await;
    assert_eq!(w.try_list(OWNER).await, Err(AttentionError::Storage));
    for viewer in [R, C, GONE] {
        assert!(w.items(viewer).await.is_empty());
    }
    // A well-formed share of another registration changes nothing for a
    // member it does not reach.
    let shared = w.web(31, OWNER).await;
    w.share(shared, &[R]).await;
    assert!(w.items(C).await.is_empty());
}

#[tokio::test]
async fn a_share_stopped_between_the_snapshot_and_the_recheck_never_tells_the_recipient() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    let share = w.share(m, &[R]).await;
    w.lose(m, OWNER).await;
    assert_eq!(w.items(R).await.len(), 1);

    // Capture the real stop command's batch, then commit it right after the
    // read's snapshot: the topic's own version does not move.
    struct Capture(Mutex<Option<CommitBatch>>, Arc<MemoryCommitPort>);
    #[async_trait]
    impl CommitPort for Capture {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.1.acquire_command_guard(key).await
        }
        async fn verify_snapshot(
            &self,
            topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
            expected_versions: &[ideapot_application::ExpectedStreamVersion],
        ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
            self.1.verify_snapshot(topic_guard, expected_versions).await
        }

        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.1.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
            *self.0.lock() = Some(batch);
            Err(PortError::Unavailable("captured".into()))
        }
    }
    let capture = Capture(Mutex::new(None), w.store.clone());
    let stopped = handle_stop_sharing(
        StopSharingPorts {
            commit: &capture,
            reads: w.store.clone(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OWNER),
        StopSharingWire {
            command_id: w.command(),
            topic_id: w.topic,
            share_id: share,
        },
    )
    .await;
    assert!(stopped.is_err());
    let reads = Reads::new(&w.store);
    *reads.inject.lock() = capture.0.lock().take();
    let list = AttentionService {
        ports: w.read_ports(&reads),
    }
    .read_reflected(&human(R), Some(w.topic))
    .await
    .expect("the retried read")
    .0;
    assert!(connector_items(&list).is_empty());
    assert_eq!(reads.counts().0, 2, "the stale snapshot is read again");
    assert!(w.items(R).await.is_empty());
    assert_eq!(w.items(OWNER).await.len(), 1);
}

#[tokio::test]
async fn a_source_that_contradicts_itself_fails_the_read_of_the_one_who_sees_the_material() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    // A revision with no online source on an online material.
    let (body, write_body) = w.fresh();
    let (reason, write_reason) = w.fresh();
    w.commit(
        m.id,
        OWNER,
        DomainEvent::MaterialRevised(MaterialRevised {
            schema_version: 1,
            material_id: m.id,
            topic_id: w.topic,
            version: 2,
            body,
            reason,
            revised_by: id(OWNER),
            attachment: None,
            connector: None,
        }),
        vec![write_body("Text"), write_reason("Why")],
    )
    .await;
    assert_eq!(w.try_list(OWNER).await, Err(AttentionError::Storage));
    for viewer in [R, C, GONE] {
        assert!(w.items(viewer).await.is_empty());
    }
}

// ── Priority ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn one_material_has_one_item_and_the_lower_kind_returns_under_its_first_key() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    let seen = w.observe(m, V2, "\"v2\"", None).await;
    let newer = w.items(OWNER).await[0].item_key.clone();
    assert_eq!(newer, key(NEWER, w.topic, m.id, seen));
    w.mark(OWNER, vec![newer.clone()]).await;

    let lost = w.lose(m, OWNER).await;
    let items = w.items(OWNER).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item_key, key(LOST, w.topic, m.id, lost));
    assert!(!items[0].read, "another item is unread");

    let grant = w.web_grant().await;
    let revoked = w.revoke(grant).await;
    let items = w.items(OWNER).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item_key, key(SCOPE, w.topic, m.id, revoked));

    // Allowed again and restored: the newer version is the item it was,
    // already read.
    w.regrant().await;
    assert_eq!(
        w.items(OWNER).await[0].item_key,
        key(LOST, w.topic, m.id, lost)
    );
    w.restore(m, OWNER).await;
    let items = w.items(OWNER).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item_key, newer);
    assert!(items[0].read && !items[0].announce);
}

#[tokio::test]
async fn an_unconfirmed_import_outranks_a_newer_version_and_is_outranked_by_a_loss() {
    let w = World::new().await;
    let u = w.unconfirmed(30).await;
    // Another material of the registrant under the same scope: one item each.
    let m = w.web(31, OWNER).await;
    w.observe(m, V2, "\"v2\"", None).await;
    let kinds = w.kinds(OWNER).await;
    assert_eq!(kinds[&u.id], UNCONFIRMED);
    assert_eq!(kinds[&m.id], NEWER);
    w.lose(u, OWNER).await;
    assert_eq!(w.kinds(OWNER).await[&u.id], LOST);
}

#[tokio::test]
async fn items_follow_the_real_order_newest_first() {
    let w = World::new().await;
    let a = w.web(30, OWNER).await;
    let b = w.web(31, OWNER).await;
    let first = w.observe(a, V2, "\"a2\"", None).await;
    let second = w.observe(b, V2, "\"b2\"", None).await;
    assert!(w.at(second) > w.at(first));
    let order: Vec<Uuid> = w.items(OWNER).await.iter().map(material_of).collect();
    assert_eq!(order, [b.id, a.id]);
}

// ── Git and conversation materials ───────────────────────────────────────

#[tokio::test]
async fn a_reviewed_commit_gone_from_its_branch_keeps_its_key_across_later_observations() {
    let w = World::new().await;
    let m = w.git(40).await;
    let c = |digit: &str| digit.repeat(40);
    // Force push, text the same: the stored copy is fine, the review is not
    // checkable any more.
    let gone = w
        .observe(m, V1, &c("b"), Some(ReviewedAtSource::Unavailable))
        .await;
    let items = w.items(OWNER).await;
    let [item] = items.as_slice() else {
        panic!("one item: {items:?}")
    };
    assert_eq!(item.item_key, key(REVIEWED, w.topic, m.id, gone));
    assert_eq!(texts(item), reviewed_text(1));
    assert_eq!(item.links, link(m.id));
    assert_eq!(item.since_micros, w.at(gone));
    for viewer in [R, C, GONE] {
        assert!(w.items(viewer).await.is_empty());
    }
    w.mark(OWNER, vec![item.item_key.clone()]).await;

    // The same state seen again is the same interval.
    w.observe(m, V1, &c("c"), Some(ReviewedAtSource::Unavailable))
        .await;
    let items = w.items(OWNER).await;
    assert_eq!(items[0].item_key, key(REVIEWED, w.topic, m.id, gone));
    assert!(items[0].read);

    // A newer text found while the commit is still gone: one item with both
    // sentences.
    let newer = w
        .observe(m, V2, &c("d"), Some(ReviewedAtSource::Unavailable))
        .await;
    let items = w.items(OWNER).await;
    let [item] = items.as_slice() else {
        panic!("one item: {items:?}")
    };
    assert_eq!(item.item_key, key(NEWER, w.topic, m.id, newer));
    assert_eq!(texts(item), newer_text(1, true, false));
    assert_parity(&w, "git newer and gone").await;

    // Reachable again: the sentence goes, the observation of the text stays.
    w.observe(m, V2, &c("e"), Some(ReviewedAtSource::Reachable))
        .await;
    let items = w.items(OWNER).await;
    assert_eq!(items[0].item_key, key(NEWER, w.topic, m.id, newer));
    assert_eq!(texts(&items[0]), newer_text(1, false, false));

    // Back to the text in use and gone again: a new interval, a new key.
    let again = w
        .observe(m, V1, &c("f"), Some(ReviewedAtSource::Unavailable))
        .await;
    let items = w.items(OWNER).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item_key, key(REVIEWED, w.topic, m.id, again));
    assert!(!items[0].read);
    assert_parity(&w, "git gone again").await;

    // Adopting a version moves the reviewed commit: nothing is left.
    w.adopt(m, V2, &c("9")).await;
    assert!(w.items(OWNER).await.is_empty());
}

#[tokio::test]
async fn a_conversation_has_a_newer_version_like_any_online_material() {
    let w = World::new().await;
    let m = w.slack(50).await;
    // A pass that recorded nothing (a failure, a channel that moved between
    // public and private) leaves no fact and no item.
    for viewer in [OWNER, R, C] {
        assert!(w.items(viewer).await.is_empty());
    }
    let seen = w
        .observe(m, "Edited transcript", "sha256:edited", None)
        .await;
    let items = w.items(OWNER).await;
    let [item] = items.as_slice() else {
        panic!("one item: {items:?}")
    };
    assert_eq!(item.item_key, key(NEWER, w.topic, m.id, seen));
    assert_eq!(texts(item), newer_text(1, false, false));
    assert_parity(&w, "slack").await;
    let lost = w.lose(m, OWNER).await;
    assert_eq!(
        w.items(OWNER).await[0].item_key,
        key(LOST, w.topic, m.id, lost)
    );
}

// ── Parity with S-05 ─────────────────────────────────────────────────────

#[tokio::test]
async fn items_and_s05_draw_the_same_states_at_every_step_for_every_viewer() {
    let w = World::new().await;
    let web = w.web(30, OWNER).await;
    let shared = w.web(31, OWNER).await;
    let git = w.git(32).await;
    let slack = w.slack(33).await;
    let unconfirmed = w.unconfirmed(34).await;
    assert_parity(&w, "registered").await;

    w.share(shared, &[R]).await;
    assert_parity(&w, "shared").await;
    w.observe(web, V2, "\"v2\"", None).await;
    w.observe(shared, V2, "\"s2\"", None).await;
    w.observe(
        git,
        V2,
        &"b".repeat(40),
        Some(ReviewedAtSource::Unavailable),
    )
    .await;
    w.observe(slack, "Edited", "sha256:edited", None).await;
    assert_parity(&w, "observed").await;

    w.lose(shared, OWNER).await;
    w.lose(web, R).await;
    assert_parity(&w, "lost").await;
    w.restore(shared, OWNER).await;
    assert_parity(&w, "restored").await;

    let grant = w.web_grant().await;
    w.revoke(grant).await;
    assert_parity(&w, "revoked").await;
    w.regrant().await;
    assert_parity(&w, "regranted").await;

    w.adopt(web, V2, "\"v2\"").await;
    w.adopt(unconfirmed, V1, "\"v1\"").await;
    assert_parity(&w, "adopted").await;
    w.withdraw(shared).await;
    assert_parity(&w, "withdrawn").await;
}

// ── Reads ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_read_costs_one_snapshot_and_one_recheck_whatever_the_connector_state() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    w.share(m, &[R]).await;
    w.observe(m, V2, "\"v2\"", None).await;
    w.lose(m, OWNER).await;
    w.unconfirmed(31).await;
    for viewer in [OWNER, R, C] {
        let reads = Reads::new(&w.store);
        let events = w.store.event_count();
        AttentionService {
            ports: w.read_ports(&reads),
        }
        .read_reflected(&human(viewer), Some(w.topic))
        .await
        .expect("read");
        assert_eq!(reads.counts(), (1, 1), "viewer {viewer}");
        assert_eq!(w.store.event_count(), events);
    }
}

#[tokio::test]
async fn read_state_settings_and_the_clock_only_word_the_item() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    let seen = w.observe(m, V2, "\"v2\"", None).await;
    let before = w.items(OWNER).await;
    assert!(before[0].announce);

    set_notification_settings(
        w.personal(),
        &human(OWNER),
        Delivery::Immediate,
        Delivery::DailySummary,
        w.command(),
    )
    .await
    .unwrap();
    let batched = w.items(OWNER).await;
    assert!(!batched[0].announce);
    assert_eq!(batched[0].item_key, key(NEWER, w.topic, m.id, seen));

    w.mark(OWNER, vec![batched[0].item_key.clone()]).await;
    assert!(w.items(OWNER).await[0].read);
    // A later new observation is unread again.
    let next = w.observe(m, V3, "\"v3\"", None).await;
    let items = w.items(OWNER).await;
    assert_eq!(items[0].item_key, key(NEWER, w.topic, m.id, next));
    assert!(!items[0].read);

    // Neither a day nor more than a year changes the key or the sentence.
    let today = w.items(OWNER).await;
    w.clock.set_time(NOW_MS + 400 * DAY_MS);
    let later = w.items(OWNER).await;
    assert_eq!(later, today);
    let next_day = {
        w.clock.set_time(NOW_MS + DAY_MS);
        w.list(OWNER).await
    };
    let counted = next_day
        .items
        .iter()
        .filter(|item| item.category == Category::ChangesAffectingMe)
        .count();
    let summary = next_day
        .summaries
        .iter()
        .find(|summary| summary.category == Category::ChangesAffectingMe)
        .expect("yesterday's line");
    assert_eq!(summary.count as usize, counted);
}

#[tokio::test]
async fn another_members_keys_cannot_be_marked_by_a_stranger_to_the_item() {
    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    w.observe(m, V2, "\"v2\"", None).await;
    let owner_key = w.items(OWNER).await[0].item_key.clone();
    let events = w.store.event_count();
    let refused = mark_attention_read(
        w.personal(),
        w.read_ports(&Reads::new(&w.store)),
        &human(C),
        Some(w.topic),
        vec![owner_key],
        w.command(),
    )
    .await;
    assert!(refused.is_err());
    assert_eq!(w.store.event_count(), events);
}

// ── Delivery and recovery ────────────────────────────────────────────────

#[tokio::test]
async fn the_facts_the_items_use_notify_and_recover_by_the_rules_they_already_had() {
    use ideapot_domain::access::{notification_decision, NotificationDecision as N};
    use ideapot_domain::recovery::{effects_of, EffectKind};

    let w = World::new().await;
    let m = w.web(30, OWNER).await;
    w.share(m, &[R]).await;
    let observed = w.observe(m, V2, "\"v2\"", None).await;
    let lost = w.lose(m, OWNER).await;
    let restored = w.restore(m, OWNER).await;
    let grant = w.web_grant().await;
    let revoked = w.revoke(grant).await;
    w.regrant().await;
    let granted_event = w
        .store
        .load_events(connector_scope_stream_id(w.topic))
        .await
        .unwrap()
        .last()
        .unwrap()
        .header
        .event_id;
    let unconfirmed = w.unconfirmed(31).await;

    let snapshot = w.store.workbench_snapshot(w.topic).await.unwrap().unwrap();
    let registrations: Vec<MaterialRegistered> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(event) => Some(event.clone()),
            _ => None,
        })
        .collect();
    let materials: Vec<&MaterialRegistered> = registrations.iter().collect();
    let shares = AccessService::<dyn AccessReadPort>::sharing_states(&snapshot);
    let event = |event_id: Uuid| {
        w.store
            .events()
            .into_iter()
            .find(|recorded| recorded.header.event_id == event_id)
            .expect("the event")
            .event
    };
    let decide = |viewer: u128, fact: Uuid| {
        let mut facts = snapshot.access.facts.clone();
        if viewer == OUTSIDER {
            facts.members.remove(&id(viewer));
        }
        notification_decision(id(viewer), &event(fact), &facts, &materials, &shares, None)
    };
    // The registrant alone hears of an observation and of an unconfirmed
    // import; the registrant and the recipient hear of a loss and its
    // restoration; every member hears of a scope change.
    for (fact, who) in [
        (observed, [N::Material, N::None, N::None]),
        (unconfirmed.registered, [N::Material, N::None, N::None]),
        (lost, [N::Material, N::Material, N::None]),
        (restored, [N::Material, N::Material, N::None]),
        (revoked, [N::Topic, N::Topic, N::Topic]),
        (granted_event, [N::Topic, N::Topic, N::Topic]),
    ] {
        for (viewer, expected) in [OWNER, R, C].into_iter().zip(who) {
            assert_eq!(decide(viewer, fact), expected, "viewer {viewer}");
        }
        assert_eq!(decide(OUTSIDER, fact), N::None, "a stranger hears nothing");
    }

    // No new recovery effect: an observation, a restoration, a grant and a
    // registration restrict nothing; the loss and the revocation keep the
    // effects they had.
    let recorded: Vec<RecordedDomainEvent> = w
        .store
        .events()
        .into_iter()
        .filter(|recorded| {
            [
                observed,
                restored,
                granted_event,
                m.registered,
                unconfirmed.registered,
            ]
            .contains(&recorded.header.event_id)
        })
        .collect();
    assert_eq!(recorded.len(), 5);
    assert!(effects_of(&recorded).is_empty());
    let restricting: Vec<RecordedDomainEvent> = w
        .store
        .events()
        .into_iter()
        .filter(|recorded| [lost, revoked].contains(&recorded.header.event_id))
        .collect();
    let kinds: Vec<EffectKind> = effects_of(&restricting)
        .into_iter()
        .map(|effect| effect.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            EffectKind::MaterialAccessLost,
            EffectKind::ConnectorScopeRevoked
        ]
    );
}
