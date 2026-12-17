// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A deletion request on material imported from the web, Git or Slack: which
//! stored copies it lists (every version, every observation of the source,
//! adopted or not), what no later refresh, adoption, import or comparison
//! brings back, and that the request is a fact about the local copies only:
//! the remote source is never asked, and what happens to it afterwards does not
//! move the block or the list.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use ideapot_application::connectors_config::ConnectorsConfig;
use ideapot_application::services::sharing_policy::{
    designate_sharing_admin, SharingPolicyCommandPorts,
};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    connector_stub::{
        open_admission, seed_connector_material, seed_git_material, seed_slack_material,
        StubConnectorFetch,
    },
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use ideapot_application::*;
use ideapot_domain::concept::{
    ConceptCreated, ConceptEvent, ConceptSource, LinkTarget, MeaningEnd, MeaningLinkRecorded,
    RelationRecorded, RelationType,
};
use ideapot_wire::connector::{
    AdoptOnlineVersionRequestWire, ImportOnlineMaterialAgainRequestWire,
    OnlineVersionDiffRequestWire, RefreshOnlineMaterialRequestWire, ONLINE_IMPORT_NOT_REGISTRANT,
    ONLINE_MATERIAL_UNAVAILABLE,
};
use ideapot_wire::sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire};
use ideapot_wire::workbench::*;

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const ADMIN: u128 = 3;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "origins": ["http://connector-fake:8090"],
    "auth": {"scheme": "none"} } ] }"#;

/// The address `seed_connector_material` records as the original location.
const SEEDED_ADDRESS: &str = "http://connector-fake:8090/docs/tracer.md";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn person(who: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(who).to_string(),
        },
    }
}

fn delete(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    }
}

fn clock() -> Arc<dyn ClockPort> {
    Arc::new(FakeClock::new(NOW_MS))
}

const NOT_REGISTRANT_REFRESH: &str = "Only the member who registered this material can refresh it.";
const NOT_REGISTRANT_ADOPT: &str =
    "Only the member who registered this material can adopt a newer version.";
const NOT_REGISTRANT_COMPARE: &str =
    "Only the member who registered this material can compare its versions.";
const WITHDRAWN: &str = "Withdrawn material cannot be revised or withdrawn again";

fn invalid(sentence: &str) -> WorkbenchError {
    WorkbenchError::Invalid(sentence.into())
}

/// The refusal a requested deletion gives a command that would fetch, read or
/// write a copy.
fn unavailable<T: std::fmt::Debug>(result: Result<T, WorkbenchError>) {
    match result {
        Err(WorkbenchError::Invalid(sentence)) => assert_eq!(sentence, ONLINE_MATERIAL_UNAVAILABLE),
        other => panic!("expected the unavailable refusal, got {other:?}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    Web,
    Git,
    Slack,
}

const CHANNELS: [Channel; 3] = [Channel::Web, Channel::Git, Channel::Slack];

/// What `grow` recorded after the registration: the texts of the target
/// contents of each version and observation, by their stored content ids.
struct Grown {
    /// Title, body, location and source marker of the registration, and the
    /// marks of its source.
    first: BTreeSet<Uuid>,
    /// The adopted second version: body, marker and marks.
    second: BTreeSet<Uuid>,
    /// Each observation of the source, adopted or not: body, marker, marks.
    observed: Vec<BTreeSet<Uuid>>,
}

impl Grown {
    fn every_id(&self) -> BTreeSet<Uuid> {
        let mut all = self.first.clone();
        all.extend(&self.second);
        all.extend(self.observed.iter().flatten());
        all
    }
}

/// The stored text that marks where a version came from, written out here
/// independently of the service: the marker, a branch or tag name, a
/// conversation's range and label.
fn marks(source: &ConnectorSource) -> Vec<ContentRef> {
    let mut marks: Vec<ContentRef> = source.revision.iter().cloned().collect();
    if let Some(git) = &source.git {
        match &git.reference {
            GitReference::Branch(name) | GitReference::Tag(name) => marks.push(name.clone()),
            GitReference::Commit(_) => {}
        }
    }
    if let Some(conversation) = &source.conversation {
        marks.push(conversation.scope.clone());
        marks.push(conversation.label.clone());
    }
    marks
}

fn ids_of(contents: impl IntoIterator<Item = ContentRef>) -> BTreeSet<Uuid> {
    contents
        .into_iter()
        .map(|content| content.content_id)
        .collect()
}

fn target_ids(target: &RemovalTarget) -> BTreeSet<Uuid> {
    ids_of(target.content.iter().cloned())
}

struct World {
    store: Arc<MemoryCommitPort>,
    recorder: Arc<MemoryRecoveryRecord>,
    stub: StubConnectorFetch,
    admission: ConnectorAdmission,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
    fixture: AtomicU64,
    contents: AtomicU64,
    commands: AtomicU64,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        store.set_handle(id(MEMBER), "mina");
        store.set_handle(id(ADMIN), "admin");
        let recorder = Arc::new(MemoryRecoveryRecord::default());
        recorder.init(id(0x5001)).await.unwrap();
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = FakeClock::new(NOW_MS);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &person(OWNER),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Online copies".into(),
                purpose: "Delete what was imported".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        let world = Self {
            store,
            recorder,
            stub: StubConnectorFetch::new(ConnectorsConfig::parse(CONFIG).unwrap()),
            admission: open_admission(),
            ids,
            clock,
            topic,
            fixture: AtomicU64::new(0),
            contents: AtomicU64::new(0),
            commands: AtomicU64::new(0),
        };
        for member in [MEMBER, ADMIN] {
            handle_membership(
                world.store.as_ref(),
                world.store.clone(),
                &world.ids,
                &world.clock,
                &person(OWNER),
                MembershipRequest {
                    command_id: world.ids.next_uuid(),
                    topic_id: world.topic,
                    member_id: id(member),
                    action: MembershipAction::Admit,
                },
            )
            .await
            .unwrap();
        }
        world
    }

    fn command(&self) -> Uuid {
        id(0xC0DE_1000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    fn ports(&self) -> ConnectorPorts<'_> {
        ConnectorPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            access: self.store.as_ref(),
            fetch: &self.stub,
            ids: &self.ids,
            content: self.store.as_ref(),
            ledger: self.store.as_ref(),
            admission: &self.admission,
            clock: &self.clock,
        }
    }

    fn service(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            clock(),
        )
    }

    async fn send(
        &self,
        who: u128,
        command: Uuid,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        let recording = RecordingCommitPort::new(self.store.clone(), self.recorder.clone());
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
            &person(who),
            WorkbenchCommandWire {
                command_id: command,
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    /// A command that must succeed, under a fresh command id.
    async fn run(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        self.send(who, self.command(), action)
            .await
            .unwrap()
            .target_id
    }

    async fn seed(&self, channel: Channel, material: Uuid, title: &str, body: &str) {
        let (commit, ledger) = (self.store.as_ref(), self.store.as_ref());
        match channel {
            Channel::Web => {
                seed_connector_material(
                    commit,
                    ledger,
                    self.topic,
                    material,
                    id(OWNER),
                    title,
                    body,
                )
                .await;
            }
            Channel::Git => {
                seed_git_material(commit, ledger, self.topic, material, id(OWNER), title, body)
                    .await;
            }
            Channel::Slack => {
                seed_slack_material(commit, ledger, self.topic, material, id(OWNER), title, body)
                    .await;
            }
        }
    }

    fn stream(&self, stream: Uuid) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .collect()
    }

    fn registered(&self, material: Uuid) -> MaterialRegistered {
        self.stream(material)
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) => Some(event),
                _ => None,
            })
            .unwrap()
    }

    fn request_event(&self, material: Uuid) -> Uuid {
        self.stream(material)
            .into_iter()
            .find(|recorded| matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_)))
            .unwrap()
            .header
            .event_id
    }

    fn observations(&self, material: Uuid) -> usize {
        self.stream(material)
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::MaterialUpstreamChanged(_)))
            .count()
    }

    /// Appends one fixture event to a stream, as a stored record a later pass
    /// of the service could have left.
    async fn append(
        &self,
        stream: Uuid,
        actor: u128,
        event: DomainEvent,
        writes: Vec<ContentWrite>,
    ) {
        let version = self.stream(stream).len() as u64;
        let n = u128::from(self.fixture.fetch_add(1, Ordering::SeqCst));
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
                        event_id: id(0xE000_0000 + n),
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: person(actor).actor,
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
                        principal_id: id(actor),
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

    fn stored(&self, text: &str) -> (ContentRef, ContentWrite) {
        let reference = ContentRef {
            content_id: id(0x7000_0000 + u128::from(self.contents.fetch_add(1, Ordering::SeqCst))),
            version: 1,
        };
        (
            reference.clone(),
            ContentWrite {
                reference,
                body: text.into(),
            },
        )
    }

    /// A Git marker is the pinned commit; any other marker is free text.
    fn marker_text(base: &ConnectorSource, text: &str, digit: &str) -> String {
        if base.git.is_some() {
            digit.repeat(40)
        } else {
            text.to_owned()
        }
    }

    /// The source of a later version of the document `base` registered: its
    /// own marker, its own text digest and, for Git, its own pinned commit.
    fn later(
        base: &ConnectorSource,
        marker: &ContentRef,
        text: &str,
        digit: &str,
    ) -> ConnectorSource {
        let mut source = base.clone();
        source.revision = Some(marker.clone());
        source.body_sha256 = Some(ContentDigest::of(text.as_bytes()));
        source.collected_at_micros += 1;
        if let Some(git) = source.git.as_mut() {
            git.pin = Some(GitPin {
                commit: GitObjectId::parse(&digit.repeat(40)).unwrap(),
                blob: GitObjectId::parse(&"f".repeat(40)).unwrap(),
                committed_at_micros: 1_699_999_100_000_000,
            });
        }
        source
    }

    /// Takes a seeded material to a second, adopted version and records two
    /// observations of the source after it, neither adopted: the later one
    /// replaces the earlier as "the newer version", the earlier body is still
    /// a stored copy.
    async fn grow(&self, material: Uuid) -> Grown {
        let registered = self.registered(material);
        let base = registered.connector.clone().unwrap();
        let first = ids_of(
            [
                registered.title.clone(),
                registered.body.clone(),
                registered.original_location.clone().unwrap(),
                registered.source_revision.clone().unwrap(),
            ]
            .into_iter()
            .chain(marks(&base)),
        );

        let (body, write_body) = self.stored("Second version text");
        let (marker, write_marker) = self.stored(&Self::marker_text(&base, "marker-2", "c"));
        let (reason, write_reason) = self.stored("Adopted the newer version found at the source.");
        let second_source = Self::later(&base, &marker, "Second version text", "c");
        self.append(
            material,
            OWNER,
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: material,
                topic_id: self.topic,
                version: 2,
                body: body.clone(),
                reason,
                revised_by: id(OWNER),
                attachment: None,
                connector: Some(second_source.clone()),
            }),
            vec![write_body, write_marker, write_reason],
        )
        .await;
        let second = ids_of(std::iter::once(body).chain(marks(&second_source)));

        let mut observed = Vec::new();
        for (name, digit) in [("Third", "d"), ("Fourth", "e")] {
            let text = format!("{name} version text");
            let (body, write_body) = self.stored(&text);
            let (marker, write_marker) = self.stored(&Self::marker_text(
                &second_source,
                &format!("marker-{name}"),
                digit,
            ));
            let source = Self::later(&second_source, &marker, &text, digit);
            self.append(
                material,
                OWNER,
                DomainEvent::MaterialUpstreamChanged(MaterialUpstreamChanged {
                    schema_version: 1,
                    material_id: material,
                    topic_id: self.topic,
                    observed_by: id(OWNER),
                    compared_version: 2,
                    body: body.clone(),
                    connector: source.clone(),
                    reviewed_at_source: source.git.as_ref().map(|_| ReviewedAtSource::Reachable),
                }),
                vec![write_body, write_marker],
            )
            .await;
            observed.push(ids_of(std::iter::once(body).chain(marks(&source))));
        }
        Grown {
            first,
            second,
            observed,
        }
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }

    async fn trace(&self, material: Uuid) -> RemovalTargets {
        RemovalTargets::trace(
            &self.snapshot().await,
            self.store.as_ref(),
            self.request_event(material),
        )
        .await
        .unwrap()
        .expect("the request is in the ledger")
    }

    /// Every way a request could have touched or asked the remote source.
    fn remote_touches(&self) -> usize {
        self.stub.calls().len()
            + self.stub.git_track_calls().len()
            + self.stub.git_calls().len()
            + self.stub.conversation_calls().len()
            + self.stub.credential_reads().len()
    }

    fn refresh_request(&self, material: Uuid, version: u64) -> RefreshOnlineMaterialRequestWire {
        RefreshOnlineMaterialRequestWire {
            topic_id: self.topic,
            command_id: self.command(),
            material_id: material,
            expected_version: version,
        }
    }

    /// Refresh, adopt, import again and compare as the registrant: each must
    /// be refused, and nothing may be fetched or written.
    async fn every_new_copy_is_refused(&self, material: Uuid, version: u64) {
        let (events, touches) = (self.store.event_count(), self.remote_touches());
        unavailable(
            refresh_online_material(
                &self.ports(),
                &person(OWNER),
                self.refresh_request(material, version),
            )
            .await,
        );
        unavailable(
            adopt_online_material_version(
                &self.ports(),
                &person(OWNER),
                AdoptOnlineVersionRequestWire {
                    topic_id: self.topic,
                    command_id: self.command(),
                    material_id: material,
                    expected_version: version,
                    sha256: ContentDigest::of(b"Fourth version text").to_string(),
                },
            )
            .await,
        );
        unavailable(
            import_online_material_again(
                &self.ports(),
                &person(OWNER),
                ImportOnlineMaterialAgainRequestWire {
                    topic_id: self.topic,
                    command_id: self.command(),
                    material_id: material,
                    expected_version: version,
                },
            )
            .await,
        );
        unavailable(
            compare_online_versions(
                &self.ports(),
                &person(OWNER),
                OnlineVersionDiffRequestWire {
                    topic_id: self.topic,
                    material_id: material,
                },
            )
            .await,
        );
        assert_eq!(self.store.event_count(), events, "nothing was written");
        assert_eq!(self.remote_touches(), touches, "nothing was fetched");
    }

    /// Refresh, adopt, import again and compare as `who`, in that order, with
    /// what each answered.
    async fn attempts(
        &self,
        who: u128,
        material: Uuid,
        version: u64,
    ) -> [Result<(), WorkbenchError>; 4] {
        [
            refresh_online_material(
                &self.ports(),
                &person(who),
                self.refresh_request(material, version),
            )
            .await
            .map(|_| ()),
            adopt_online_material_version(
                &self.ports(),
                &person(who),
                AdoptOnlineVersionRequestWire {
                    topic_id: self.topic,
                    command_id: self.command(),
                    material_id: material,
                    expected_version: version,
                    sha256: ContentDigest::of(b"Fourth version text").to_string(),
                },
            )
            .await
            .map(|_| ()),
            import_online_material_again(
                &self.ports(),
                &person(who),
                ImportOnlineMaterialAgainRequestWire {
                    topic_id: self.topic,
                    command_id: self.command(),
                    material_id: material,
                    expected_version: version,
                },
            )
            .await
            .map(|_| ()),
            compare_online_versions(
                &self.ports(),
                &person(who),
                OnlineVersionDiffRequestWire {
                    topic_id: self.topic,
                    material_id: material,
                },
            )
            .await
            .map(|_| ()),
        ]
    }

    async fn designate_admin(&self, account: u128) {
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: self.store.as_ref(),
                ledger: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &person(OWNER),
            id(account),
            true,
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
    }

    /// The registrant shares `material` with `recipient`.
    async fn share(&self, material: Uuid, recipient: u128) {
        let sharing =
            SharingService::new(self.store.clone(), self.store.clone(), self.store.clone());
        let items = vec![ShareSelectionWire::Material {
            material_id: material,
        }];
        let preview = sharing
            .preview(
                id(OWNER),
                SharingPreviewRequestWire {
                    topic_id: self.topic,
                    items: items.clone(),
                    recipients: vec![id(recipient)],
                },
            )
            .await
            .unwrap();
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &person(OWNER),
            ShareItemsWire {
                command_id: self.command(),
                topic_id: self.topic,
                items,
                recipients: vec![id(recipient)],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn every_version_and_every_observed_text_is_a_target_for_web_git_and_slack() {
    for channel in CHANNELS {
        let w = World::new().await;
        let (m, unrelated) = (id(0x9100), id(0x9200));
        w.seed(channel, m, "Design doc", "First version text").await;
        let grown = w.grow(m).await;
        w.seed(channel, unrelated, "Other doc", "Other text").await;
        let other = w.grow(unrelated).await;

        w.run(OWNER, delete(m)).await;
        let cause = w.request_event(m);
        let targets = w.trace(m).await;
        assert_eq!(targets.cause_event_id(), cause, "{channel:?}");
        assert_eq!(targets.requested_version(), 2, "{channel:?}");
        assert_eq!(
            targets
                .targets()
                .iter()
                .map(|target| (target.kind, target.material_version))
                .collect::<Vec<_>>(),
            vec![
                (RemovalKind::OnlineNormalizedText, 1),
                (RemovalKind::OnlineNormalizedText, 2),
                (RemovalKind::ObservedUpstreamText, 2),
                (RemovalKind::ObservedUpstreamText, 2),
            ],
            "{channel:?}: both versions and both observations, adopted or not"
        );
        let listed = targets.targets();
        assert_eq!(target_ids(&listed[0]), grown.first, "{channel:?}");
        assert_eq!(target_ids(&listed[1]), grown.second, "{channel:?}");
        assert_eq!(target_ids(&listed[2]), grown.observed[0], "{channel:?}");
        assert_eq!(
            target_ids(&listed[3]),
            grown.observed[1],
            "{channel:?}: the observation the newer one replaced is still a copy"
        );
        let mut all = BTreeSet::new();
        for target in listed {
            assert_eq!(target.cause_event_id, cause);
            assert_eq!(target.material_id, m);
            assert_eq!(target.owner, id(OWNER));
            all.extend(target_ids(target));
        }
        assert!(
            all.is_disjoint(&other.every_id()),
            "{channel:?}: an unrelated import is not listed"
        );
        let registered_unrelated = w.registered(unrelated);
        assert!(!all.contains(&registered_unrelated.body.content_id));
        assert_eq!(targets.trace_status(), TraceStatus::Complete);

        // Only the registrant sees the observed bodies; another member sees
        // nothing of the request.
        assert_eq!(targets.visible_to(id(OWNER)).len(), 4);
        assert!(targets.visible_to(id(MEMBER)).is_empty());

        // The read shows progress only; the unrelated import is untouched.
        let service = w.service();
        assert_eq!(
            service
                .material_read(id(OWNER), w.topic, m, None)
                .await
                .unwrap(),
            MaterialReadWire::Pending { material_id: m },
            "{channel:?}"
        );
        for version in [Some(1), Some(2)] {
            assert_eq!(
                service
                    .material_read(id(OWNER), w.topic, m, version)
                    .await
                    .unwrap(),
                MaterialReadWire::Pending { material_id: m }
            );
        }
        let unrelated_read = service
            .material_read(id(OWNER), w.topic, unrelated, None)
            .await;
        assert!(
            matches!(unrelated_read, Ok(MaterialReadWire::Available(_))),
            "{channel:?}: {:?}",
            unrelated_read.as_ref().err()
        );
        assert_eq!(
            w.remote_touches(),
            0,
            "{channel:?}: the request asked no remote"
        );
    }
}

#[tokio::test]
async fn after_the_request_no_refresh_adoption_import_or_comparison_brings_a_copy_back() {
    for channel in CHANNELS {
        let w = World::new().await;
        let m = id(0x9300);
        w.seed(channel, m, "Design doc", "First version text").await;
        w.grow(m).await;
        // The remote document has changed again, and would be fetched if asked.
        w.stub.script(
            SEEDED_ADDRESS,
            WebFetchOutcome::Fetched(FetchedBody {
                final_address: SEEDED_ADDRESS.into(),
                format: OnlineFormat::Markdown,
                bytes: b"# A newer remote\n".to_vec(),
                etag: Some("\"v9\"".into()),
            }),
        );
        w.run(OWNER, delete(m)).await;
        let before = w.trace(m).await;
        let observations = w.observations(m);

        for _ in 0..2 {
            w.every_new_copy_is_refused(m, 2).await;
        }
        assert_eq!(w.observations(m), observations, "{channel:?}");
        assert_eq!(
            w.trace(m).await,
            before,
            "{channel:?}: the list is unchanged"
        );
        assert!(matches!(
            w.service().material_read(id(OWNER), w.topic, m, None).await,
            Ok(MaterialReadWire::Pending { .. })
        ));
        // A command id that was already used still gets the same answer.
        let command = w.command();
        let first = w
            .send(OWNER, command, delete(m))
            .await
            .expect("the request was already accepted");
        assert_eq!(w.send(OWNER, command, delete(m)).await, Ok(first));
    }
}

#[tokio::test]
async fn what_happens_at_the_source_after_the_request_neither_lifts_nor_adds_to_it() {
    for channel in CHANNELS {
        let w = World::new().await;
        let m = id(0x9400);
        w.seed(channel, m, "Design doc", "First version text").await;
        w.grow(m).await;
        w.run(OWNER, delete(m)).await;
        let before = w.trace(m).await;

        // The registrant reports the original gone, the source answers again
        // (a stored restoration), and the registrant withdraws the material:
        // each is its own recorded fact.
        w.run(
            OWNER,
            WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: m,
                reason: "The document is gone at the source".into(),
            },
        )
        .await;
        w.append(
            m,
            OWNER,
            DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
                schema_version: 1,
                material_id: m,
                topic_id: w.topic,
                restored_by: id(OWNER),
            }),
            Vec::new(),
        )
        .await;
        // A restored source does not make a refresh possible again.
        w.every_new_copy_is_refused(m, 2).await;
        w.run(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: m,
                reason: "No longer needed".into(),
            },
        )
        .await;
        assert_eq!(w.trace(m).await, before, "{channel:?}");
        assert!(matches!(
            w.service().material_read(id(OWNER), w.topic, m, None).await,
            Ok(MaterialReadWire::Pending { .. })
        ));

        // An access loss and a withdrawal recorded first do not stop a request,
        // and a later restoration does not lift it.
        let earlier = id(0x9401);
        w.seed(channel, earlier, "Earlier doc", "Earlier text")
            .await;
        w.grow(earlier).await;
        w.run(
            OWNER,
            WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: earlier,
                reason: "The document is gone at the source".into(),
            },
        )
        .await;
        w.run(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: earlier,
                reason: "No longer needed".into(),
            },
        )
        .await;
        w.run(OWNER, delete(earlier)).await;
        let listed = w.trace(earlier).await;
        assert_eq!(listed.targets().len(), 4, "{channel:?}");
        w.append(
            earlier,
            OWNER,
            DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
                schema_version: 1,
                material_id: earlier,
                topic_id: w.topic,
                restored_by: id(OWNER),
            }),
            Vec::new(),
        )
        .await;
        assert_eq!(w.trace(earlier).await, listed);
        assert!(matches!(
            w.service()
                .material_read(id(OWNER), w.topic, earlier, None)
                .await,
            Ok(MaterialReadWire::Pending { .. })
        ));
        assert_eq!(
            w.remote_touches(),
            0,
            "{channel:?}: the remote was never asked"
        );
    }
}

#[tokio::test]
async fn a_claim_that_cites_the_import_is_listed_by_id_only_and_stays_readable() {
    for channel in CHANNELS {
        let w = World::new().await;
        let (m, unrelated) = (id(0x9500), id(0x9501));
        w.seed(channel, m, "Design doc", "First version text").await;
        w.seed(channel, unrelated, "Other doc", "Other text").await;
        let cite = |material: Uuid| WorkbenchActionWire::RecordClaim {
            body: "A claim".into(),
            form: "Claim".into(),
            state: "Verified fact".into(),
            evidence: vec![MaterialCitationWire {
                material_id: material,
                version: 1,
            }],
            condition: None,
            scope: None,
            review_result: Some("Checked".into()),
            interprets: Vec::new(),
        };
        let claim = w.run(OWNER, cite(m)).await;
        let unrelated_claim = w.run(OWNER, cite(unrelated)).await;
        w.run(OWNER, delete(m)).await;

        let targets = w.trace(m).await;
        let derived = targets.derivatives_visible_to(id(OWNER));
        assert_eq!(derived.claims, BTreeSet::from([claim]), "{channel:?}");
        assert!(!derived.claims.contains(&unrelated_claim));
        assert!(
            targets.derivatives_visible_to(id(MEMBER)).is_empty(),
            "{channel:?}: a member who cannot read the import is told nothing of what rests on it"
        );
        assert!(targets.derivatives_visible_to(id(OUTSIDER)).is_empty());
        // Neither listed nor removed: the claim is a member's own record and
        // reads as it did.
        for who in [OWNER, MEMBER] {
            let view = w.service().read(id(who), w.topic).await.unwrap();
            assert!(
                view.claims.iter().any(|row| row.claim_id == claim),
                "{channel:?}: the claim is not blocked"
            );
        }
        assert!(targets
            .targets()
            .iter()
            .all(|target| target.kind != RemovalKind::AiOutput));
    }
}

#[tokio::test]
async fn only_the_registrant_or_an_administrator_who_can_read_it_may_ask() {
    for channel in CHANNELS {
        let w = World::new().await;
        let m = id(0x9600);
        w.seed(channel, m, "Design doc", "First version text").await;
        w.grow(m).await;
        w.designate_admin(ADMIN).await;
        let events = w.store.event_count();
        let effects = w.recorder.appended_effects().len();

        // A member, a stranger, and an administrator the import was not shared
        // with are refused like a missing material, and nothing is written.
        for who in [MEMBER, OUTSIDER, ADMIN] {
            assert_eq!(
                w.send(who, w.command(), delete(m)).await,
                Err(WorkbenchError::NotFound),
                "{channel:?}: {who}"
            );
        }
        assert_eq!(w.store.event_count(), events);
        assert_eq!(w.recorder.appended_effects().len(), effects);

        // Shared with the administrator, who can then read it: accepted. The
        // registrant's own later request is the same one.
        w.share(m, ADMIN).await;
        let events = w.store.event_count();
        let first = w.send(ADMIN, w.command(), delete(m)).await.unwrap();
        assert_eq!(w.store.event_count(), events + 1);
        assert_eq!(w.recorder.appended_effects().len(), effects + 1);
        assert_eq!(
            w.send(OWNER, w.command(), delete(m)).await.unwrap(),
            first,
            "{channel:?}: another key, the same result"
        );
        assert_eq!(w.store.event_count(), events + 1);
        assert_eq!(w.trace(m).await.targets().len(), 4);
    }
}

#[tokio::test]
async fn a_request_that_commits_while_a_refresh_is_fetching_wins_and_leaves_no_new_copy() {
    let w = World::new().await;
    let m = id(0x9700);
    w.seed(Channel::Web, m, "Design doc", "First version text")
        .await;
    w.stub.script(
        SEEDED_ADDRESS,
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: SEEDED_ADDRESS.into(),
            format: OnlineFormat::Markdown,
            bytes: b"# A newer remote\n".to_vec(),
            etag: Some("\"v2\"".into()),
        }),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let (store, recorder, topic) = (w.store.clone(), w.recorder.clone(), w.topic);
    w.stub.on_fetch(Box::new(move || {
        let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
        let (store, recorder) = (store.clone(), recorder.clone());
        Box::pin(async move {
            if !first {
                return;
            }
            let recording = RecordingCommitPort::new(store.clone(), recorder);
            let ids = FakeId::new(8_000_000, 8_000);
            let clock = FakeClock::new(NOW_MS);
            handle_workbench(
                WorkbenchCommandPorts {
                    commit: &recording,
                    reads: store.clone(),
                    access: store.clone(),
                    blobs: &MemoryBlobStore::new(),
                    content_store: store.as_ref(),
                    extraction: &StubExtractionPort::new(),
                    ids: &ids,
                    clock: &clock,
                },
                &person(OWNER),
                WorkbenchCommandWire {
                    command_id: id(0xBEEF_0001),
                    topic_id: topic,
                    action: delete(m),
                },
            )
            .await
            .unwrap();
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    }));

    assert_eq!(
        refresh_online_material(&w.ports(), &person(OWNER), w.refresh_request(m, 1)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(w.observations(m), 0, "no observation was recorded");
    let targets = w.trace(m).await;
    assert_eq!(
        targets
            .targets()
            .iter()
            .map(|target| target.kind)
            .collect::<Vec<_>>(),
        vec![RemovalKind::OnlineNormalizedText],
        "the text the fetch had already read left no stored copy"
    );
    // A second try is refused before it asks the host again.
    let fetches = w.stub.calls().len();
    unavailable(refresh_online_material(&w.ports(), &person(OWNER), w.refresh_request(m, 1)).await);
    assert_eq!(w.stub.calls().len(), fetches);
}

#[tokio::test]
async fn a_refresh_that_found_a_newer_text_before_the_request_leaves_a_copy_the_list_names() {
    let w = World::new().await;
    let m = id(0x9800);
    w.seed(Channel::Web, m, "Design doc", "First version text")
        .await;
    w.stub.script(
        SEEDED_ADDRESS,
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: SEEDED_ADDRESS.into(),
            format: OnlineFormat::Markdown,
            bytes: b"# Observed before the request\n".to_vec(),
            etag: Some("\"v2\"".into()),
        }),
    );
    let answer = refresh_online_material(&w.ports(), &person(OWNER), w.refresh_request(m, 1))
        .await
        .unwrap();
    assert_eq!(answer.version, 1);
    assert_eq!(w.observations(m), 1, "the pass recorded one observation");
    let fetches = w.stub.calls().len();
    assert!(fetches >= 1, "the refresh did ask the host");

    w.run(OWNER, delete(m)).await;
    let targets = w.trace(m).await;
    assert_eq!(
        targets
            .targets()
            .iter()
            .map(|target| (target.kind, target.material_version))
            .collect::<Vec<_>>(),
        vec![
            (RemovalKind::OnlineNormalizedText, 1),
            (RemovalKind::ObservedUpstreamText, 1)
        ]
    );
    let observed = &targets.targets()[1];
    assert_eq!(
        w.store.content(&observed.content[0]).as_deref(),
        Some("# Observed before the request\n"),
        "the listed content is the text the refresh stored"
    );
    w.every_new_copy_is_refused(m, 1).await;
    assert_eq!(w.stub.calls().len(), fetches, "the request fetched nothing");
}

#[tokio::test]
async fn observed_bodies_stay_the_registrants_even_for_a_recipient_who_can_read_the_import() {
    for channel in CHANNELS {
        let w = World::new().await;
        let m = id(0x9a00);
        w.seed(channel, m, "Design doc", "First version text").await;
        w.grow(m).await;
        w.share(m, MEMBER).await;
        w.run(OWNER, delete(m)).await;
        let targets = w.trace(m).await;
        let kinds = |viewer: u128| {
            targets
                .visible_to(id(viewer))
                .iter()
                .map(|target| target.kind)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            kinds(MEMBER),
            vec![
                RemovalKind::OnlineNormalizedText,
                RemovalKind::OnlineNormalizedText
            ],
            "{channel:?}: the recipient is told of the versions, never of an observation"
        );
        assert_eq!(
            kinds(OWNER),
            vec![
                RemovalKind::OnlineNormalizedText,
                RemovalKind::OnlineNormalizedText,
                RemovalKind::ObservedUpstreamText,
                RemovalKind::ObservedUpstreamText
            ],
            "{channel:?}"
        );
        assert!(kinds(ADMIN).is_empty());
    }
}

#[tokio::test]
async fn the_workbench_offers_the_request_on_an_import_and_then_shows_only_its_progress() {
    for channel in CHANNELS {
        let w = World::new().await;
        let (m, unrelated) = (id(0x9b00), id(0x9b01));
        w.seed(channel, m, "Design doc", "First version text").await;
        w.seed(channel, unrelated, "Other doc", "Other text").await;
        let row = |view: &TopicWorkbenchWire, material: Uuid| {
            view.materials
                .iter()
                .find(|row| row.material_id == material)
                .map(|row| row.can_request_deletion)
        };
        let before = w.service().read(id(OWNER), w.topic).await.unwrap();
        assert_eq!(row(&before, m), Some(true), "{channel:?}");
        assert!(before.pending_deletions.is_empty());

        w.run(OWNER, delete(m)).await;
        let after = w.service().read(id(OWNER), w.topic).await.unwrap();
        assert_eq!(row(&after, m), None, "{channel:?}: no row, no text");
        assert_eq!(
            after.pending_deletions,
            vec![PendingDeletionWire { material_id: m }]
        );
        assert_eq!(row(&after, unrelated), Some(true));
    }
}

#[tokio::test]
async fn a_member_who_may_not_refresh_gets_that_sentence_and_a_withdrawn_import_stays_withdrawn() {
    for channel in CHANNELS {
        // The import is shared with MEMBER, who is not its registrant: the
        // registrant sentence comes before the request is looked at.
        let w = World::new().await;
        let m = id(0x9c00);
        w.seed(channel, m, "Design doc", "First version text").await;
        w.grow(m).await;
        w.share(m, MEMBER).await;
        w.run(OWNER, delete(m)).await;
        let [refresh, adopt, import, compare] = w.attempts(MEMBER, m, 2).await;
        assert_eq!(refresh, Err(invalid(NOT_REGISTRANT_REFRESH)), "{channel:?}");
        assert_eq!(adopt, Err(invalid(NOT_REGISTRANT_ADOPT)), "{channel:?}");
        assert_eq!(
            import,
            Err(invalid(ONLINE_IMPORT_NOT_REGISTRANT)),
            "{channel:?}"
        );
        assert_eq!(compare, Err(invalid(NOT_REGISTRANT_COMPARE)), "{channel:?}");

        // A withdrawn import that was then requested still answers Withdrawn:
        // the withdrawal is judged before the request.
        let withdrawn = id(0x9c01);
        w.seed(channel, withdrawn, "Old doc", "Old text").await;
        w.grow(withdrawn).await;
        w.run(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: withdrawn,
                reason: "No longer needed".into(),
            },
        )
        .await;
        w.run(OWNER, delete(withdrawn)).await;
        for (name, answer) in ["refresh", "adopt", "import again", "compare"]
            .into_iter()
            .zip(w.attempts(OWNER, withdrawn, 2).await)
        {
            assert_eq!(answer, Err(invalid(WITHDRAWN)), "{channel:?}: {name}");
        }
    }
}

fn end(concept: u64) -> MeaningEnd {
    MeaningEnd {
        concept,
        meaning: 1,
        version: 1,
    }
}

async fn concept(w: &World, number: u64, sources: Vec<ConceptSource>) {
    let (term, write_term) = w.stored("Term");
    let (text, write_text) = w.stored("Meaning");
    w.append(
        id(0x500),
        OWNER,
        DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: w.topic,
            topic_version: 1,
            concept: number,
            meaning: 1,
            version: 1,
            term,
            text,
            author: id(OWNER),
            sources,
        })),
        vec![write_term, write_text],
    )
    .await;
}

/// Records one fact of every kind that cites or rests on `import` as fixtures
/// (a claim, a dispute from it, an objection on it, an objection citing the
/// import, a concept sourced from it with a relation and a meaning link, a
/// decision wording on it) and returns the ids it made. `number` names the
/// concept (its relation is `number + 10`, so no two kinds share an id),
/// `wording` the wording version.
async fn rest_on(w: &World, import: Uuid, s: u128, number: u64, wording: u64) -> Derivatives {
    let (claim, other) = (id(0xC000 + s), id(0xC001 + s));
    let (objection, cited_objection) = (id(0xC002 + s), id(0xC003 + s));
    let (link, decision) = (id(0xC004 + s), id(0xC005 + s));
    let citation = MaterialCitation {
        material_id: import,
        version: 1,
    };
    for (stream, evidence) in [(claim, vec![citation.clone()]), (other, Vec::new())] {
        let (body, write) = w.stored("A claim");
        w.append(
            stream,
            OWNER,
            DomainEvent::ClaimRecorded(ClaimRecorded {
                proposal_origin: None,
                schema_version: 1,
                claim_id: stream,
                topic_id: w.topic,
                body,
                form: ContributionForm::Claim,
                state: EpistemicState::Uncertainty,
                evidence,
                condition: None,
                scope: None,
                review_result: None,
                contributor: id(OWNER),
                interprets: None,
            }),
            vec![write],
        )
        .await;
    }
    w.append(
        claim,
        OWNER,
        DomainEvent::ClaimRelated(ClaimRelated {
            schema_version: 1,
            claim_id: claim,
            topic_id: w.topic,
            related_claim_id: other,
            kind: RelationKind::Disputes,
            recorded_by: id(OWNER),
        }),
        Vec::new(),
    )
    .await;
    for (stream, on, cited_evidence) in [
        (objection, claim, None),
        (cited_objection, other, Some(citation.clone())),
    ] {
        let (reason, write) = w.stored("Because");
        w.append(
            stream,
            OWNER,
            DomainEvent::ObjectionRaised(ObjectionRaised {
                schema_version: 1,
                objection_id: stream,
                topic_id: w.topic,
                claim_id: on,
                claim_version: 1,
                cited_evidence,
                reason,
                raised_by: id(OWNER),
            }),
            vec![write],
        )
        .await;
    }
    concept(
        w,
        number,
        vec![ConceptSource::Material {
            material_id: import,
            version: 1,
        }],
    )
    .await;
    w.append(
        id(0x500),
        OWNER,
        DomainEvent::Concept(ConceptEvent::RelationRecorded(RelationRecorded {
            topic_id: w.topic,
            topic_version: 1,
            relation: number + 10,
            version: 1,
            from: end(number),
            to: end(9),
            relation_type: RelationType::DependsOn,
            condition: None,
            author: id(OWNER),
            sources: Vec::new(),
        })),
        Vec::new(),
    )
    .await;
    w.append(
        id(0x500),
        OWNER,
        DomainEvent::Concept(ConceptEvent::MeaningLinkRecorded(MeaningLinkRecorded {
            topic_id: w.topic,
            topic_version: 1,
            link_id: link,
            version: 1,
            meaning: end(number),
            target: LinkTarget::Claim {
                claim_id: other,
                version: 1,
            },
            condition: None,
            author: id(OWNER),
            sources: Vec::new(),
        })),
        Vec::new(),
    )
    .await;
    let (text, write_text) = w.stored("Wording");
    let (reason, write_reason) = w.stored("Revised");
    let event = if wording == 1 {
        DomainEvent::DecisionProposed(ideapot_domain::agreement::DecisionProposed {
            schema_version: 1,
            decision_id: decision,
            topic_id: w.topic,
            topic_version: 1,
            wording: text,
            conditions: None,
            uncertainty: None,
            proposed_by: id(OWNER),
            premises: Some(vec![claim]),
        })
    } else {
        DomainEvent::DecisionRevised(ideapot_domain::agreement::DecisionRevised {
            schema_version: 1,
            decision_id: decision,
            topic_id: w.topic,
            topic_version: 1,
            wording_version: wording,
            wording: text,
            conditions: None,
            uncertainty: None,
            reason,
            revised_by: id(OWNER),
            premises: Some(vec![claim]),
        })
    };
    w.append(decision, OWNER, event, vec![write_text, write_reason])
        .await;
    Derivatives {
        claims: BTreeSet::from([claim]),
        objections: BTreeSet::from([objection, cited_objection]),
        disputes: BTreeSet::from([(claim, other)]),
        concepts: BTreeSet::from([number]),
        relations: BTreeSet::from([number + 10]),
        links: BTreeSet::from([link]),
        wordings: BTreeSet::from([wording]),
    }
}

#[tokio::test]
async fn every_kind_of_record_resting_on_the_import_is_listed_under_its_own_field_and_only_for_it()
{
    let w = World::new().await;
    let (m, u) = (id(0x9d00), id(0x9d01));
    w.seed(Channel::Web, m, "Design doc", "First version text")
        .await;
    w.seed(Channel::Web, u, "Other doc", "Other text").await;
    concept(&w, 9, Vec::new()).await;
    let mine = rest_on(&w, m, 0x100, 5, 1).await;
    let theirs = rest_on(&w, u, 0x200, 7, 2).await;
    w.run(OWNER, delete(m)).await;

    let targets = w.trace(m).await;
    let derived = targets.derivatives_visible_to(id(OWNER));
    assert_eq!(derived, &mine, "every field holds exactly M's ids");
    assert!(!derived.is_empty());
    assert!(derived.claims.is_disjoint(&theirs.claims));
    assert!(derived.objections.is_disjoint(&theirs.objections));
    assert!(derived.disputes.is_disjoint(&theirs.disputes));
    assert!(derived.concepts.is_disjoint(&theirs.concepts));
    assert!(derived.relations.is_disjoint(&theirs.relations));
    assert!(derived.links.is_disjoint(&theirs.links));
    assert!(derived.wordings.is_disjoint(&theirs.wordings));
    // Whoever cannot read the import is shown nothing of what rests on it.
    for who in [MEMBER, ADMIN, OUTSIDER] {
        assert!(
            targets.derivatives_visible_to(id(who)).is_empty(),
            "viewer {who}"
        );
    }
}
