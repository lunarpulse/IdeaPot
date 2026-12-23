// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Slack conversations against the in-memory ledger and the stub fetch port:
//! the allowed sources, the no-write preview, the register command with its
//! re-read and SHA-256 equality, authorization before replay, atomic commit,
//! registrant-only audience, unconfirmed materials that assume the stricter
//! boundary, every refusal making no port call and no write, nothing cut off
//! when a conversation is too large, and Import again, refresh, adoption,
//! access loss and boundary changes. Counts are events, content writes,
//! receipts and stub calls.

use ideapot_wire::{ConnectorIssueWire, MessageCodeWire, RefusalFieldWire};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::connectors_config::ConnectorsConfig;
use ideapot_application::input_budget::ConversationBudget;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    connector_stub::{
        open_admission, seed_channel_scope, seed_slack_material_in, ConversationHits, Presented,
        StubConnectorFetch, SEED_SLACK_CHANNEL, SEED_SLACK_THREAD_ROOT,
    },
    determinism_fakes::{FakeClock, FakeId},
    inspection::contains_uuid,
};
use ideapot_application::*;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::connector::{
    AdoptOnlineVersionRequestWire, ConversationPreviewRequestWire, ConversationPreviewWire,
    ConversationRegisterWire, ConversationSourceWire, ConversationSourcesWire,
    ConversationUnitKindWire, ConversationUnitWire, ImportOnlineMaterialAgainRequestWire,
    ImportOnlineOutcomeWire, OnlineExpectationWire, OnlineMaterialReceiptWire,
    RefreshOnlineMaterialRequestWire, RefreshOnlineMaterialWire, RefreshOnlineOutcomeWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const OBSERVER: u128 = 2;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;

const WORKSPACE: &str = "https://fake-workspace.slack.test";
/// A private channel, granted.
const PRIVATE: &str = "C0ABCDEFGH";
/// A public channel, granted.
const PUBLIC: &str = "C0PUBLIC01";
/// A channel the fake workspace reports as a group direct message, granted.
const GROUP_DM: &str = "G0MPIMPIM1";
/// Never granted for this topic.
const UNGRANTED: &str = "C0NOGRANT01";
/// Granted for another topic only.
const OTHER_TOPIC: &str = "C0OTHERTOP1";

const ROOT: &str = "1699999000.000100";
const ROOT_MICROS: i64 = 1_699_999_000_000_100;
/// 2023-11-14 20:00 UTC and 22:00 UTC.
const FROM_MICROS: i64 = 1_699_992_000_000_000;
const TO_MICROS: i64 = 1_699_999_200_000_000;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-slack", "kind": "slack", "label": "Fake Slack", "network": "private",
    "api_origin": "http://slack.connector-fake.test:8093",
    "workspace_url": "https://fake-workspace.slack.test",
    "auth": { "scheme": "bearer", "secret_file": "fake-slack-token" },
    "allow_http_credentials": true },
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] } ] }"#;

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

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

/// SHA-256 hex computed here, independent of the application's digest code.
fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn budget() -> ConversationBudget {
    ConversationBudget {
        max_messages: 200,
        max_window_days: 7,
        max_chars: 200_000,
        max_response_bytes: 1_048_576,
        timeout_ms: 5000,
        max_requests: 24,
    }
}

/// The permalink of the message posted at `micros`, written out by hand.
fn link(channel: &str, micros: i64) -> String {
    format!(
        "{WORKSPACE}/archives/{channel}/p{}{:06}",
        micros / 1_000_000,
        micros % 1_000_000
    )
}

fn message(speaker: SpeakerName, channel: &str, at: i64, text: &str) -> FetchedMessage {
    FetchedMessage {
        speaker,
        posted_at_micros: at,
        permalink: link(channel, at),
        text: text.into(),
        edited: false,
        deleted: false,
        reply_count: 0,
        files: 0,
    }
}

fn member(name: &str) -> SpeakerName {
    SpeakerName::Member(name.into())
}

/// Four messages from three speakers, the way a fake workspace answers a
/// thread read in `PRIVATE`: agreeing words, an emoji shortcode, an edit and a
/// file.
fn thread() -> FetchedConversation {
    let at = |seconds: i64, micros: i64| (1_699_999_000 + seconds) * 1_000_000 + micros;
    let mut root = message(
        member("Mina"),
        PRIVATE,
        ROOT_MICROS,
        "Shall we go with option A?",
    );
    root.files = 1;
    let mut reply = message(member("Joon"), PRIVATE, at(60, 200), "I agree :+1:");
    reply.edited = true;
    reply.permalink = format!("{}?thread_ts={ROOT}&cid={PRIVATE}", reply.permalink);
    FetchedConversation {
        channel_name: "design".into(),
        boundary: SourceBoundary::PrivateChannel,
        messages: vec![
            root,
            reply,
            message(member("Ana"), PRIVATE, at(120, 300), "동의합니다"),
            message(member("Mina"), PRIVATE, at(180, 400), "LGTM :+1:"),
        ],
        system_messages_omitted: 0,
    }
}

/// `thread()` rendered by hand.
fn thread_body() -> String {
    [
        "Slack conversation in #design".to_owned(),
        "Thread started 2023-11-14 21:56 UTC".to_owned(),
        String::new(),
        format!("> Mina · 2023-11-14 21:56 UTC · {WORKSPACE}/archives/{PRIVATE}/p1699999000000100"),
        "> Shall we go with option A?".to_owned(),
        "> (1 file is not included.)".to_owned(),
        String::new(),
        format!(
            "> Joon · 2023-11-14 21:57 UTC · edited · {WORKSPACE}/archives/{PRIVATE}/p1699999060000200?thread_ts={ROOT}&cid={PRIVATE}"
        ),
        "> I agree :+1:".to_owned(),
        String::new(),
        format!("> Ana · 2023-11-14 21:58 UTC · {WORKSPACE}/archives/{PRIVATE}/p1699999120000300"),
        "> 동의합니다".to_owned(),
        String::new(),
        format!("> Mina · 2023-11-14 21:59 UTC · {WORKSPACE}/archives/{PRIVATE}/p1699999180000400"),
        "> LGTM :+1:".to_owned(),
    ]
    .join("\n")
}

/// Two top-level messages of `PUBLIC`, one with two replies, and two system
/// messages left out.
fn window() -> FetchedConversation {
    let mut first = message(
        member("Mina"),
        PUBLIC,
        1_699_993_800_000_000,
        "Standup notes",
    );
    first.reply_count = 2;
    FetchedConversation {
        channel_name: "general".into(),
        boundary: SourceBoundary::PublicChannel,
        messages: vec![
            first,
            message(member("Joon"), PUBLIC, 1_699_996_200_000_000, "Thanks"),
        ],
        system_messages_omitted: 2,
    }
}

fn window_body() -> String {
    [
        "Slack conversation in #general".to_owned(),
        "Messages from 2023-11-14 20:00 UTC to 2023-11-14 22:00 UTC".to_owned(),
        String::new(),
        format!("> Mina · 2023-11-14 20:30 UTC · {WORKSPACE}/archives/{PUBLIC}/p1699993800000000"),
        "> Standup notes".to_owned(),
        "> (2 replies in its thread are not included.)".to_owned(),
        String::new(),
        format!("> Joon · 2023-11-14 21:10 UTC · {WORKSPACE}/archives/{PUBLIC}/p1699996200000000"),
        "> Thanks".to_owned(),
        String::new(),
        "(2 system messages are not included.)".to_owned(),
    ]
    .join("\n")
}

fn thread_scope(channel: &str) -> ConversationScope {
    ConversationScope::Thread {
        channel: channel.into(),
        root: ROOT.into(),
    }
}

fn window_scope(channel: &str) -> ConversationScope {
    ConversationScope::Window {
        channel: channel.into(),
        from_micros: FROM_MICROS,
        to_micros: TO_MICROS,
    }
}

fn thread_unit() -> ConversationUnitWire {
    ConversationUnitWire::Thread {
        link: link(PRIVATE, ROOT_MICROS),
    }
}

fn window_unit() -> ConversationUnitWire {
    ConversationUnitWire::Window {
        from_utc: "2023-11-14 20:00".into(),
        to_utc: "2023-11-14 22:00".into(),
    }
}

fn fetched(conversation: FetchedConversation) -> ConversationFetchOutcome {
    ConversationFetchOutcome::Fetched(conversation)
}

fn failed(issue: ConnectorIssue) -> ConversationFetchOutcome {
    ConversationFetchOutcome::Failed(issue)
}

fn expecting(text: &str) -> OnlineExpectationWire {
    OnlineExpectationWire::Fetched {
        sha256: sha256_hex(text),
    }
}

/// Delegates to the store, counting every port call and keeping each batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
}

#[async_trait]
impl CommitPort for Recording {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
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
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.batches.lock().push(batch.clone());
        self.store.commit(batch).await
    }
}

#[async_trait]
impl WorkbenchReadPort for Recording {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Recording {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshots(principal).await
    }
}

/// Withdraws one grant straight through the commit port.
async fn revoke(store: &MemoryCommitPort, topic: Uuid, grant: Uuid) {
    let stream = connector_scope_stream_id(topic);
    let version = store.load_events(stream).await.unwrap().len() as u64;
    let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
        ConnectorScopeRevoked {
            topic_id: topic,
            grant_id: grant,
            revoked_by: id(OWNER),
        },
    ));
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(0xBEEF_0001 + version as u128),
                    causation_id: grant,
                    correlation_id: grant,
                    actor: human(OWNER).actor,
                    recorded_at: 1,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "RevokeFixture".into(),
                    scope_marker: topic.to_string(),
                    key: Uuid::from_u128(0xBEEF_1000 + version as u128),
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("revoke");
}

/// The owner's topic with the observer admitted, the outsider unknown, and
/// channel grants for `PRIVATE`, `PUBLIC` and `GROUP_DM`; `OTHER_TOPIC` is
/// granted for a second topic only.
struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    stub: Arc<StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    next_command: AtomicUsize,
    admission: ConnectorAdmission,
    private_grant: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tally {
    events: usize,
    content: usize,
    receipts: usize,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        store.set_handle(id(OBSERVER), "mina");
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let owner = human(OWNER);
        let open = |n: u128, title: &str| {
            handle_open_topic(
                store.as_ref(),
                &ids,
                clock.as_ref(),
                &owner,
                OpenTopicRequest {
                    command_id: id(0xC0DE_0000 + n),
                    title: title.into(),
                    purpose: "Read the channel".into(),
                },
            )
        };
        let opened = open(0, "Slack").await.expect("open topic");
        let other = open(500, "Other").await.expect("open other topic");
        let private_grant = seed_channel_scope(
            store.as_ref(),
            store.as_ref(),
            opened.topic_id,
            "fake-slack",
            PRIVATE,
        )
        .await;
        for channel in [PUBLIC, GROUP_DM] {
            seed_channel_scope(
                store.as_ref(),
                store.as_ref(),
                opened.topic_id,
                "fake-slack",
                channel,
            )
            .await;
        }
        seed_channel_scope(
            store.as_ref(),
            store.as_ref(),
            other.topic_id,
            "fake-slack",
            OTHER_TOPIC,
        )
        .await;
        let stub = Arc::new(StubConnectorFetch::new(
            ConnectorsConfig::parse(CONFIG).expect("config"),
        ));
        stub.set_secret("fake-slack-token", "tok-1");
        let world = Self {
            rec: Arc::new(Recording {
                store: store.clone(),
                calls: AtomicUsize::new(0),
                batches: Mutex::new(Vec::new()),
            }),
            stub,
            store,
            ids,
            clock,
            topic: opened.topic_id,
            next_command: AtomicUsize::new(1),
            admission: open_admission(),
            private_grant,
        };
        world.membership(OBSERVER, MembershipAction::Admit).await;
        world
            .stub
            .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(thread()));
        world
            .stub
            .script_conversation(&window_scope(PUBLIC).to_body(), fetched(window()));
        world
    }

    fn command(&self) -> Uuid {
        id(0xC0DE_1000 + self.next_command.fetch_add(1, Ordering::SeqCst) as u128)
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

    fn ports(&self) -> ConnectorPorts<'_> {
        ConnectorPorts {
            commit: self.rec.as_ref(),
            reads: self.rec.as_ref(),
            access: self.rec.as_ref(),
            fetch: self.stub.as_ref(),
            ids: &self.ids,
            content: self.store.as_ref(),
            ledger: self.store.as_ref(),
            admission: &self.admission,
            clock: self.clock.as_ref(),
        }
    }

    fn port_calls(&self) -> usize {
        self.rec.calls.load(Ordering::SeqCst)
    }

    fn batches(&self) -> Vec<CommitBatch> {
        self.rec.batches.lock().clone()
    }

    fn tally(&self) -> Tally {
        let batches = self.rec.batches.lock();
        Tally {
            events: self.store.event_count(),
            content: batches.iter().map(|batch| batch.content_writes.len()).sum(),
            receipts: batches.len(),
        }
    }

    fn preview_request(
        &self,
        connection: &str,
        channel: &str,
        unit: ConversationUnitWire,
    ) -> ConversationPreviewRequestWire {
        ConversationPreviewRequestWire {
            topic_id: self.topic,
            connection: connection.into(),
            channel: channel.into(),
            unit,
        }
    }

    async fn preview_unit(
        &self,
        who: u128,
        channel: &str,
        unit: ConversationUnitWire,
    ) -> Result<ConversationPreviewWire, WorkbenchError> {
        preview_conversation(
            &self.ports(),
            &human(who),
            self.preview_request("fake-slack", channel, unit),
        )
        .await
    }

    async fn preview(&self) -> Result<ConversationPreviewWire, WorkbenchError> {
        self.preview_unit(OWNER, PRIVATE, thread_unit()).await
    }

    fn request(
        &self,
        command_id: Uuid,
        channel: &str,
        unit: ConversationUnitWire,
        title: &str,
        expectation: OnlineExpectationWire,
    ) -> ConversationRegisterWire {
        ConversationRegisterWire {
            topic_id: self.topic,
            command_id,
            connection: "fake-slack".into(),
            channel: channel.into(),
            unit,
            title: title.into(),
            expectation,
        }
    }

    async fn register(
        &self,
        who: u128,
        request: ConversationRegisterWire,
    ) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
        register_conversation(&self.ports(), &human(who), request).await
    }

    /// Registers the thread as the owner, as previewed.
    async fn register_thread(&self) -> Uuid {
        self.register(
            OWNER,
            self.request(
                self.command(),
                PRIVATE,
                thread_unit(),
                "Design thread",
                expecting(&thread_body()),
            ),
        )
        .await
        .expect("register")
        .material_id
    }

    /// Registers the thread unconfirmed while its read fails.
    async fn register_unconfirmed(&self, issue: ConnectorIssue) -> Uuid {
        self.stub
            .script_conversation(&thread_scope(PRIVATE).to_body(), failed(issue));
        let material = self
            .register(
                OWNER,
                self.request(
                    self.command(),
                    PRIVATE,
                    thread_unit(),
                    "Design thread",
                    OnlineExpectationWire::Unconfirmed,
                ),
            )
            .await
            .expect("register unconfirmed")
            .material_id;
        self.stub
            .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(thread()));
        material
    }

    async fn refresh(
        &self,
        material: Uuid,
        version: u64,
    ) -> Result<RefreshOnlineMaterialWire, WorkbenchError> {
        refresh_online_material(
            &self.ports(),
            &human(OWNER),
            RefreshOnlineMaterialRequestWire {
                topic_id: self.topic,
                command_id: self.command(),
                material_id: material,
                expected_version: version,
            },
        )
        .await
    }

    async fn adopt(
        &self,
        material: Uuid,
        version: u64,
        sha256: &str,
    ) -> Result<ideapot_wire::connector::AdoptOnlineVersionWire, WorkbenchError> {
        adopt_online_material_version(
            &self.ports(),
            &human(OWNER),
            AdoptOnlineVersionRequestWire {
                topic_id: self.topic,
                command_id: self.command(),
                material_id: material,
                expected_version: version,
                sha256: sha256.into(),
            },
        )
        .await
    }

    async fn import_again(
        &self,
        material: Uuid,
        version: u64,
    ) -> Result<ideapot_wire::connector::ImportOnlineMaterialAgainWire, WorkbenchError> {
        import_online_material_again(
            &self.ports(),
            &human(OWNER),
            ImportOnlineMaterialAgainRequestWire {
                topic_id: self.topic,
                command_id: self.command(),
                material_id: material,
                expected_version: version,
            },
        )
        .await
    }

    fn workbench(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    fn events(&self) -> Vec<DomainEvent> {
        self.store
            .events()
            .into_iter()
            .map(|recorded| recorded.event)
            .collect()
    }

    fn events_since(&self, from: usize) -> Vec<DomainEvent> {
        self.events().into_iter().skip(from).collect()
    }

    fn registered(&self) -> Vec<MaterialRegistered> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                DomainEvent::MaterialRegistered(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    fn text(&self, reference: &ContentRef) -> String {
        self.store.content(reference).expect("stored content")
    }

    /// Nothing was fetched, authenticated or written.
    fn assert_untouched(&self, events: usize) {
        assert!(self.stub.conversation_calls().is_empty(), "no fetch");
        assert_eq!(self.stub.conversation_hits(), ConversationHits::default());
        assert!(self.stub.credential_reads().is_empty());
        assert!(self.batches().is_empty());
        assert_eq!(self.store.event_count(), events);
    }
}

/// The material kinds a conversation command may write.
fn material_kinds(events: &[DomainEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|event| match event {
            DomainEvent::MaterialRegistered(_) => "registered",
            DomainEvent::MaterialRevised(_) => "revised",
            DomainEvent::MaterialUpstreamChanged(_) => "upstream_changed",
            DomainEvent::MaterialAccessLost(_) => "access_lost",
            DomainEvent::MaterialAccessRestored(_) => "access_restored",
            other => panic!("not a material event: {other:?}"),
        })
        .collect()
}

#[tokio::test]
async fn sources_list_only_granted_channels_to_members() {
    let w = World::new().await;
    for who in [OWNER, OBSERVER] {
        let listed = conversation_sources(&w.ports(), &human(who), w.topic)
            .await
            .unwrap();
        assert_eq!(
            listed,
            ConversationSourcesWire {
                sources: vec![ConversationSourceWire {
                    connection: "fake-slack".into(),
                    label: "Fake Slack".into(),
                    provider: "Slack".into(),
                    channels: vec![PRIVATE.into(), PUBLIC.into(), GROUP_DM.into()],
                }]
            }
        );
        let json = serde_json::to_string(&listed).unwrap();
        assert!(!contains_uuid(&json) && !json.contains(OTHER_TOPIC));
    }
    assert_eq!(
        conversation_sources(&w.ports(), &human(OUTSIDER), w.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        conversation_sources(&w.ports(), &human(OWNER), id(12345)).await,
        Err(WorkbenchError::NotFound)
    );
    revoke(&w.store, w.topic, w.private_grant).await;
    let listed = conversation_sources(&w.ports(), &human(OWNER), w.topic)
        .await
        .unwrap();
    assert_eq!(listed.sources[0].channels, [PUBLIC, GROUP_DM]);
    let empty = StubConnectorFetch::new(ConnectorsConfig::empty());
    let ports = ConnectorPorts {
        fetch: &empty,
        ..w.ports()
    };
    assert!(conversation_sources(&ports, &human(OWNER), w.topic)
        .await
        .unwrap()
        .sources
        .is_empty());
    assert!(w.stub.conversation_calls().is_empty());
}

#[tokio::test]
async fn a_thread_preview_shows_the_transcript_and_writes_nothing() {
    let w = World::new().await;
    let events = w.store.event_count();
    let preview = w.preview().await.unwrap();
    assert_eq!(
        preview,
        ConversationPreviewWire::Fetched {
            source: "Fake Slack".into(),
            channel_name: "design".into(),
            boundary: "Private channel".into(),
            scope_label: "Thread started 2023-11-14 21:56 UTC".into(),
            collected_at_micros: NOW_MS * 1000,
            messages: 4,
            speakers: 3,
            first_at_micros: ROOT_MICROS,
            last_at_micros: 1_699_999_180_000_400,
            sha256: sha256_hex(&thread_body()),
            chars: thread_body().chars().count() as u64,
            body: thread_body(),
        }
    );
    // One channel read, the thread, and one lookup per named speaker.
    assert_eq!(
        w.stub.conversation_hits(),
        ConversationHits {
            info: 1,
            replies: 1,
            history: 0,
            users: 3
        }
    );
    assert_eq!(
        w.stub.presented(),
        [(Presented::Accepted, Some("tok-1".to_owned()))]
    );
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty() && w.registered().is_empty());
    let json = serde_json::to_string(&preview).unwrap();
    assert!(!json.contains("tok-1") && !contains_uuid(&json));
    // Another member of the topic may preview too, and the same words agree
    // with nobody: the preview is the same text.
    assert_eq!(
        w.preview_unit(OBSERVER, PRIVATE, thread_unit())
            .await
            .unwrap(),
        preview
    );
    // The same thread named by its timestamp is the same preview.
    assert_eq!(
        w.preview_unit(
            OWNER,
            PRIVATE,
            ConversationUnitWire::Thread { link: ROOT.into() }
        )
        .await
        .unwrap(),
        preview
    );
}

#[tokio::test]
async fn a_thread_registers_as_one_material_event_with_seven_contents() {
    let w = World::new().await;
    let before = w.tally();
    let kinds_before = w.events().len();
    let command = w.command();
    let request = w.request(
        command,
        PRIVATE,
        thread_unit(),
        "  Design thread  ",
        expecting(&thread_body()),
    );
    let receipt = w.register(OWNER, request.clone()).await.unwrap();
    let after = w.tally();
    assert_eq!(after.events, before.events + 1);
    assert_eq!(after.content, before.content + 7);
    assert_eq!(after.receipts, before.receipts + 1);
    assert_eq!(
        material_kinds(&w.events_since(kinds_before)),
        ["registered"],
        "the one event is the material; no claim, stance, decision or alignment"
    );
    let batch = w.batches().pop().unwrap();
    assert_eq!(batch.events.len(), 1);
    assert!(batch.topic_guard.is_none());
    let streams: Vec<_> = batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert!(streams.contains(&(receipt.material_id, 0)));
    assert!(streams
        .iter()
        .any(|(stream, version)| *stream == connector_scope_stream_id(w.topic) && *version == 3));
    let event = w.registered().pop().unwrap();
    assert_eq!(event.material_id, receipt.material_id);
    assert_eq!(event.audience, MaterialAudience::Registrant);
    assert_eq!(event.registered_by, id(OWNER));
    assert_eq!(w.text(&event.title), "Design thread");
    assert_eq!(w.text(&event.body), thread_body());
    assert_eq!(
        w.text(event.original_location.as_ref().unwrap()),
        format!("{WORKSPACE}/archives/{PRIVATE}/p1699999000000100")
    );
    let source = event.connector.as_ref().unwrap();
    assert_eq!(source.kind, ConnectorKind::Slack);
    assert_eq!(source.connection, "fake-slack");
    assert_eq!(w.text(&source.provider), "Fake Slack");
    assert_eq!(source.boundary, SourceBoundary::PrivateChannel);
    assert_eq!(source.version, Some(ConnectorVersion::ContentDigest));
    assert_eq!(source.format, Some(OnlineFormat::Conversation));
    assert_eq!(source.issue, None);
    assert_eq!(source.grant, Some(w.private_grant));
    // The stored digest is the independent oracle's.
    assert_eq!(
        source.body_sha256.unwrap().to_string(),
        sha256_hex(&thread_body())
    );
    assert_eq!(
        w.text(event.source_revision.as_ref().unwrap()),
        format!("sha256:{}", sha256_hex(&thread_body()))
    );
    let conversation = source.conversation.as_ref().unwrap();
    assert_eq!(conversation.unit, ConversationUnit::Thread);
    assert_eq!((conversation.messages, conversation.speakers), (4, 3));
    assert_eq!(
        w.text(&conversation.scope),
        format!("slack-thread-v1\n{PRIVATE}\n{ROOT}")
    );
    assert_eq!(
        w.text(&conversation.label),
        "Thread started 2023-11-14 21:56 UTC"
    );
    // The receipt carries only the registrant's own material id.
    let json = serde_json::to_string(&receipt).unwrap();
    assert!(!contains_uuid(
        &json.replace(&receipt.material_id.to_string(), "")
    ));
    // The registrant's S-05.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let material = view
        .materials
        .iter()
        .find(|material| material.material_id == receipt.material_id)
        .unwrap();
    assert_eq!(material.channel, "Slack conversation");
    assert_eq!(material.audience, "Only me");
    let online = material.online.as_ref().unwrap();
    assert_eq!(online.boundary, "Private channel");
    assert_eq!(online.version_kind.as_deref(), Some("content digest"));
    let shown = online.conversation.as_ref().unwrap();
    assert_eq!(shown.provider, "Slack");
    assert_eq!(shown.unit, ConversationUnitKindWire::Thread);
    assert_eq!(shown.scope_label, "Thread started 2023-11-14 21:56 UTC");
    assert_eq!((shown.messages, shown.speakers), (4, 3));
    // Nobody else sees it: not the title, the words, the channel or a speaker.
    let other = w.workbench().read(id(OBSERVER), w.topic).await.unwrap();
    assert!(other.materials.is_empty());
    let other_json = serde_json::to_string(&other).unwrap();
    for secret in ["Design thread", "Mina", "option A", PRIVATE, "Fake Slack"] {
        assert!(!other_json.contains(secret), "{secret}");
    }
    assert_eq!(
        w.workbench()
            .material(id(OBSERVER), w.topic, receipt.material_id, None)
            .await,
        Err(WorkbenchError::NotFound)
    );
    // Replaying the same request returns the same receipt and fetches nothing.
    let fetches = w.stub.conversation_calls().len();
    assert_eq!(w.register(OWNER, request).await.unwrap(), receipt);
    assert_eq!(w.stub.conversation_calls().len(), fetches);
    assert_eq!(w.registered().len(), 1);
}

#[tokio::test]
async fn a_window_registers_with_its_reply_and_system_message_lines() {
    let w = World::new().await;
    let preview = w.preview_unit(OWNER, PUBLIC, window_unit()).await.unwrap();
    let ConversationPreviewWire::Fetched {
        boundary,
        scope_label,
        messages,
        speakers,
        body,
        sha256,
        ..
    } = preview
    else {
        panic!("fetched preview");
    };
    assert_eq!(boundary, "Public channel");
    assert_eq!(
        scope_label,
        "Messages from 2023-11-14 20:00 UTC to 2023-11-14 22:00 UTC"
    );
    assert_eq!((messages, speakers), (2, 2));
    assert_eq!(body, window_body());
    assert_eq!(sha256, sha256_hex(&window_body()));
    // A window reads the channel's history once, never a thread.
    assert_eq!(
        w.stub.conversation_hits(),
        ConversationHits {
            info: 1,
            replies: 0,
            history: 1,
            users: 2
        }
    );
    let receipt = w
        .register(
            OWNER,
            w.request(
                w.command(),
                PUBLIC,
                window_unit(),
                "Standup",
                expecting(&window_body()),
            ),
        )
        .await
        .unwrap();
    let event = w.registered().pop().unwrap();
    assert_eq!(event.material_id, receipt.material_id);
    let source = event.connector.as_ref().unwrap();
    assert_eq!(source.boundary, SourceBoundary::PublicChannel);
    let conversation = source.conversation.as_ref().unwrap();
    assert_eq!(conversation.unit, ConversationUnit::Window);
    assert_eq!(
        w.text(&conversation.scope),
        format!("slack-window-v1\n{PUBLIC}\n{FROM_MICROS}\n{TO_MICROS}")
    );
    assert_eq!(
        w.text(event.original_location.as_ref().unwrap()),
        format!("{WORKSPACE}/archives/{PUBLIC}")
    );
    assert_eq!(w.text(&event.body), window_body());
}

#[tokio::test]
async fn every_scope_refusal_is_one_sentence_with_no_fetch_credential_or_write() {
    let w = World::new().await;
    let events = w.store.event_count();
    revoke(&w.store, w.topic, {
        // A revoked grant: PUBLIC's is the second one granted.
        let loaded = w
            .store
            .load_events(connector_scope_stream_id(w.topic))
            .await
            .unwrap();
        match &loaded[1].event {
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(granted)) => {
                granted.grant_id
            }
            other => panic!("{other:?}"),
        }
    })
    .await;
    let events = events + 1;
    let channels = [
        UNGRANTED,
        OTHER_TOPIC,
        PUBLIC,
        "D0DIRECT001",
        "c0abcdefgh",
        "C0ABCDEFGH ",
        "X0ABCDEFGH",
        "C0ABCDEFGHJKLMNOPQRSTUVWXYZ",
    ];
    for channel in channels {
        for unit in [
            ConversationUnitWire::Thread { link: ROOT.into() },
            window_unit(),
        ] {
            let sentence = || Err::<(), _>(invalid(MessageCodeWire::ConversationNotAllowed));
            assert_eq!(
                w.preview_unit(OWNER, channel, unit.clone())
                    .await
                    .map(|_| ()),
                sentence(),
                "{channel}"
            );
            for expectation in [
                expecting(&thread_body()),
                OnlineExpectationWire::Unconfirmed,
            ] {
                assert_eq!(
                    w.register(
                        OWNER,
                        w.request(w.command(), channel, unit.clone(), "Title", expectation)
                    )
                    .await
                    .map(|_| ()),
                    sentence(),
                    "{channel}"
                );
            }
        }
    }
    // A connection that is not configured, or is not a Slack connection.
    for connection in ["missing", "fake-docs", "FAKE-SLACK"] {
        assert_eq!(
            preview_conversation(
                &w.ports(),
                &human(OWNER),
                w.preview_request(connection, PRIVATE, thread_unit())
            )
            .await,
            Err(invalid(MessageCodeWire::ConversationNotAllowed)),
            "{connection}"
        );
    }
    w.assert_untouched(events);
}

#[tokio::test]
async fn raw_input_is_refused_with_its_own_sentence_before_any_port_is_used() {
    let w = World::new().await;
    let calls = w.port_calls();
    let preview = |channel: &'static str, connection: &'static str, unit: ConversationUnitWire| {
        let w = &w;
        async move {
            preview_conversation(
                &w.ports(),
                &human(OWNER),
                w.preview_request(connection, channel, unit),
            )
            .await
        }
    };
    assert_eq!(
        preview(PRIVATE, "", thread_unit()).await,
        Err(invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::ConversationSource
        }))
    );
    assert_eq!(
        preview("", "fake-slack", thread_unit()).await,
        Err(invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::ConversationChannel
        }))
    );
    let archive = format!("{WORKSPACE}/archives/{PRIVATE}");
    for link in ["", "hello", "1762765920", archive.as_str()] {
        assert_eq!(
            preview(
                PRIVATE,
                "fake-slack",
                ConversationUnitWire::Thread { link: link.into() }
            )
            .await,
            Err(invalid(MessageCodeWire::ConversationLinkInvalid)),
            "{link:?}"
        );
    }
    assert_eq!(
        preview(
            PRIVATE,
            "fake-slack",
            ConversationUnitWire::Thread {
                link: link(PUBLIC, ROOT_MICROS)
            }
        )
        .await,
        Err(invalid(MessageCodeWire::ConversationLinkOtherChannel))
    );
    assert_eq!(
        preview(
            PRIVATE,
            "fake-slack",
            ConversationUnitWire::Thread {
                link: format!(
                    "{}?thread_ts={ROOT}&cid={PRIVATE}",
                    link(PRIVATE, 1_699_999_060_000_200)
                )
            }
        )
        .await,
        Err(invalid(MessageCodeWire::ConversationLinkIsReply))
    );
    let window = |from: &str, to: &str| ConversationUnitWire::Window {
        from_utc: from.into(),
        to_utc: to.into(),
    };
    for (from, to, sentence) in [
        (
            "yesterday",
            "2023-11-14 22:00",
            MessageCodeWire::ConversationWindowFormat,
        ),
        (
            "2023-11-14 20:00",
            "2023-11-14 22:00:00",
            MessageCodeWire::ConversationWindowFormat,
        ),
        (
            "2023-11-14 22:00",
            "2023-11-14 22:00",
            MessageCodeWire::ConversationWindowOrder,
        ),
        (
            "2023-11-14 22:00",
            "2023-11-14 21:00",
            MessageCodeWire::ConversationWindowOrder,
        ),
        // "Now" is 22:13: an end in the future.
        (
            "2023-11-14 21:00",
            "2023-11-14 22:14",
            MessageCodeWire::ConversationWindowFuture,
        ),
    ] {
        assert_eq!(
            preview(PRIVATE, "fake-slack", window(from, to)).await,
            Err(invalid(sentence)),
            "{from} {to}"
        );
    }
    assert_eq!(
        preview(
            PRIVATE,
            "fake-slack",
            window("2023-11-07 22:12", "2023-11-14 22:13")
        )
        .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::ConversationWindowTooLong { days: 7 }
        ))
    );
    // A bad title and a bad expectation are judged before any port too.
    for (title, sentence) in [(
        "   ",
        MessageCodeWire::Required {
            field: RefusalFieldWire::MaterialTitle,
        },
    )] {
        assert_eq!(
            w.register(
                OWNER,
                w.request(w.command(), PRIVATE, thread_unit(), title, expecting("x"))
            )
            .await,
            Err(invalid(sentence))
        );
    }
    let zs = "z".repeat(64);
    for bad in ["", "abc", zs.as_str()] {
        assert_eq!(
            w.register(
                OWNER,
                w.request(
                    w.command(),
                    PRIVATE,
                    thread_unit(),
                    "Title",
                    OnlineExpectationWire::Fetched { sha256: bad.into() }
                )
            )
            .await,
            Err(invalid(MessageCodeWire::ConversationPreviewFirst)),
            "{bad:?}"
        );
    }
    assert_eq!(w.port_calls(), calls);
    assert_eq!(
        register_conversation(
            &w.ports(),
            &Principal {
                actor: Actor {
                    kind: ActorKind::Agent,
                    id: id(OWNER).to_string()
                }
            },
            w.request(w.command(), PRIVATE, thread_unit(), "T", expecting("x"))
        )
        .await,
        Err(invalid(MessageCodeWire::PersonRequired))
    );
    assert_eq!(
        w.register(
            OUTSIDER,
            w.request(w.command(), PRIVATE, thread_unit(), "T", expecting("x"))
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert!(w.stub.conversation_calls().is_empty());
    assert!(w.batches().is_empty());
}

#[tokio::test]
async fn a_reply_is_not_a_thread_start_even_when_the_provider_answers() {
    let w = World::new().await;
    // The provider answers a reply's timestamp with the thread it belongs to,
    // whose first message is not the one asked for.
    let reply_ts = "1699999060.000200";
    let scope = ConversationScope::Thread {
        channel: PRIVATE.into(),
        root: reply_ts.into(),
    };
    w.stub
        .script_conversation(&scope.to_body(), fetched(thread()));
    let unit = ConversationUnitWire::Thread {
        link: reply_ts.into(),
    };
    let events = w.store.event_count();
    assert_eq!(
        w.preview_unit(OWNER, PRIVATE, unit.clone()).await,
        Err(invalid(MessageCodeWire::ConversationLinkIsReply))
    );
    assert_eq!(
        w.register(
            OWNER,
            w.request(
                w.command(),
                PRIVATE,
                unit,
                "Reply",
                expecting(&thread_body())
            )
        )
        .await,
        Err(invalid(MessageCodeWire::ConversationLinkIsReply))
    );
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty());
}

#[tokio::test]
async fn a_failed_read_previews_as_unconfirmed_with_its_reason() {
    let w = World::new().await;
    for (issue, reason) in [
        (ConnectorIssue::AccessDenied, "The source denied access"),
        (
            ConnectorIssue::NotFound,
            "The source has no document at this address",
        ),
        (ConnectorIssue::RateLimited, "The source asked to slow down"),
        (
            ConnectorIssue::ProviderError,
            "The source could not be reached or reported an error",
        ),
        (
            ConnectorIssue::TimedOut,
            "The source did not answer in time",
        ),
        (
            ConnectorIssue::InvalidResponse,
            "The source sent a response that could not be read",
        ),
        (
            ConnectorIssue::TooLarge,
            "The document exceeds the size limit",
        ),
        (
            ConnectorIssue::DirectConversation,
            "The conversation is a direct message",
        ),
    ] {
        w.stub
            .script_conversation(&thread_scope(PRIVATE).to_body(), failed(issue));
        assert_eq!(
            w.preview().await.unwrap(),
            ConversationPreviewWire::Unconfirmed {
                source: "Fake Slack".into(),
                scope_label: "Thread started 2023-11-14 21:56 UTC".into(),
                collected_at_micros: NOW_MS * 1000,
                reason: reason.into(),
            }
        );
    }
    // A conversation the budget cannot hold is never cut off.
    let mut big = thread();
    big.messages = (0..201)
        .map(|n| message(member("Mina"), PRIVATE, ROOT_MICROS + n, "x"))
        .collect();
    w.stub
        .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(big));
    let ConversationPreviewWire::Unconfirmed { reason, .. } = w.preview().await.unwrap() else {
        panic!("too large");
    };
    assert_eq!(reason, "The document exceeds the size limit");
    assert!(w.batches().is_empty());
}

#[tokio::test]
async fn a_conversation_the_provider_marks_direct_is_never_recorded() {
    let w = World::new().await;
    w.stub.script_conversation(
        &thread_scope(GROUP_DM).to_body(),
        failed(ConnectorIssue::DirectConversation),
    );
    let unit = ConversationUnitWire::Thread { link: ROOT.into() };
    let events = w.store.event_count();
    let ConversationPreviewWire::Unconfirmed { reason, .. } =
        w.preview_unit(OWNER, GROUP_DM, unit.clone()).await.unwrap()
    else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, "The conversation is a direct message");
    // Only the channel read happened: nothing after it was requested.
    assert_eq!(
        w.stub.conversation_hits(),
        ConversationHits {
            info: 1,
            ..ConversationHits::default()
        }
    );
    assert_eq!(
        w.register(
            OWNER,
            w.request(
                w.command(),
                GROUP_DM,
                unit.clone(),
                "DM",
                OnlineExpectationWire::Unconfirmed
            )
        )
        .await,
        Err(invalid(MessageCodeWire::ConversationDirectRefused))
    );
    assert_eq!(
        w.register(
            OWNER,
            w.request(w.command(), GROUP_DM, unit, "DM", expecting(&thread_body()))
        )
        .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::ConversationRefetchFailed {
                issue: ConnectorIssueWire::DirectConversation
            }
        ))
    );
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty());
}

#[tokio::test]
async fn an_unconfirmed_registration_assumes_the_stricter_boundary() {
    let w = World::new().await;
    w.stub.script_conversation(
        &window_scope(PUBLIC).to_body(),
        failed(ConnectorIssue::ProviderError),
    );
    let before = w.tally();
    let receipt = w
        .register(
            OWNER,
            w.request(
                w.command(),
                PUBLIC,
                window_unit(),
                "Standup",
                OnlineExpectationWire::Unconfirmed,
            ),
        )
        .await
        .unwrap();
    let after = w.tally();
    assert_eq!(after.events, before.events + 1);
    assert_eq!(after.content, before.content + 6);
    let event = w.registered().pop().unwrap();
    assert_eq!(event.material_id, receipt.material_id);
    assert_eq!(w.text(&event.body), "");
    assert!(event.source_revision.is_none());
    let source = event.connector.as_ref().unwrap();
    assert_eq!(source.issue, Some(ConnectorIssue::ProviderError));
    // The channel is public, but nothing was read to say so.
    assert_eq!(source.boundary, SourceBoundary::PrivateChannel);
    assert_eq!(
        (source.version, source.format, source.body_sha256),
        (None, None, None)
    );
    let conversation = source.conversation.as_ref().unwrap();
    assert_eq!((conversation.messages, conversation.speakers), (0, 0));
    assert_eq!(
        w.text(&conversation.scope),
        format!("slack-window-v1\n{PUBLIC}\n{FROM_MICROS}\n{TO_MICROS}")
    );
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let material = &view.materials[0];
    assert!(material.unconfirmed);
    let online = material.online.as_ref().unwrap();
    assert_eq!(online.boundary, "Private channel");
    assert_eq!(
        online.issue.as_deref(),
        Some("The source could not be reached or reported an error")
    );
    assert!(online.can_import_again && !online.can_refresh);
    // The read works now: an unconfirmed registration is no longer allowed.
    w.stub
        .script_conversation(&window_scope(PUBLIC).to_body(), fetched(window()));
    assert_eq!(
        w.register(
            OWNER,
            w.request(
                w.command(),
                PUBLIC,
                window_unit(),
                "Standup 2",
                OnlineExpectationWire::Unconfirmed
            )
        )
        .await,
        Err(invalid(MessageCodeWire::ConversationNowFetchable))
    );
    assert_eq!(w.registered().len(), 1);
}

#[tokio::test]
async fn registration_records_only_what_the_member_previewed() {
    let w = World::new().await;
    let events = w.store.event_count();
    // The conversation changed after the preview.
    let mut edited = thread();
    edited.messages[1].text = "I disagree".into();
    w.stub
        .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(edited));
    assert_eq!(
        w.register(
            OWNER,
            w.request(
                w.command(),
                PRIVATE,
                thread_unit(),
                "Title",
                expecting(&thread_body())
            )
        )
        .await,
        Err(invalid(MessageCodeWire::ConversationChanged))
    );
    // It cannot be read at all now.
    w.stub.script_conversation(
        &thread_scope(PRIVATE).to_body(),
        failed(ConnectorIssue::AccessDenied),
    );
    assert_eq!(
        w.register(
            OWNER,
            w.request(
                w.command(),
                PRIVATE,
                thread_unit(),
                "Title",
                expecting(&thread_body())
            )
        )
        .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::ConversationRefetchFailed {
                issue: ConnectorIssueWire::AccessDenied
            }
        ))
    );
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty());
}

#[tokio::test]
async fn nothing_is_cut_off_and_unresolved_notation_is_never_stored() {
    let scope = thread_scope(PRIVATE);
    let mut many = thread();
    many.messages = (0..200)
        .map(|n| message(member("Mina"), PRIVATE, ROOT_MICROS + n, "x"))
        .collect();
    assert!(render_conversation("Slack", &scope, &many, &budget()).is_ok());
    many.messages
        .push(message(member("Mina"), PRIVATE, ROOT_MICROS + 200, "x"));
    assert_eq!(
        render_conversation("Slack", &scope, &many, &budget()),
        Err(ConnectorIssue::TooLarge)
    );
    let small = ConversationBudget {
        max_chars: thread_body().chars().count() as u64,
        ..budget()
    };
    assert!(render_conversation("Slack", &scope, &thread(), &small).is_ok());
    let smaller = ConversationBudget {
        max_chars: small.max_chars - 1,
        ..small
    };
    assert_eq!(
        render_conversation("Slack", &scope, &thread(), &smaller),
        Err(ConnectorIssue::TooLarge)
    );
    for text in ["hello <@U0ABCDEFG>", "see <#C0ABCDEFG|x>", "<!here> now"] {
        let mut leaked = thread();
        leaked.messages[0].text = text.into();
        assert_eq!(
            render_conversation("Slack", &scope, &leaked, &budget()),
            Err(ConnectorIssue::InvalidResponse),
            "{text}"
        );
    }
    let mut none = thread();
    none.messages.clear();
    assert_eq!(
        render_conversation("Slack", &scope, &none, &budget()),
        Err(ConnectorIssue::InvalidResponse)
    );
}

#[tokio::test]
async fn the_transcript_is_deterministic_and_leaves_the_words_alone() {
    let scope = thread_scope(PRIVATE);
    let rendered = render_conversation("Slack", &scope, &thread(), &budget()).unwrap();
    assert_eq!(rendered.body, thread_body());
    assert_eq!(rendered.scope_label, "Thread started 2023-11-14 21:56 UTC");
    assert_eq!((rendered.messages, rendered.speakers), (4, 3));
    // The provider's order does not matter and nothing time-dependent is in it.
    let mut shuffled = thread();
    shuffled.messages.reverse();
    assert_eq!(
        render_conversation("Slack", &scope, &shuffled, &budget()).unwrap(),
        rendered
    );
    // Names, controls, line endings, empty text, tombstones, apps and unknown
    // members.
    let mut odd = thread();
    odd.channel_name = "de\nsign".into();
    odd.messages = vec![
        message(
            member("  Mi\u{7}na  "),
            PRIVATE,
            ROOT_MICROS,
            "a \r\nb\u{0}\tc  \r\n\r\n d",
        ),
        message(
            SpeakerName::App("Deploy bot".into()),
            PRIVATE,
            ROOT_MICROS + 60_000_000,
            "  ",
        ),
        message(
            SpeakerName::Unknown,
            PRIVATE,
            ROOT_MICROS + 120_000_000,
            "&lt; stays",
        ),
        {
            let mut gone = message(member("Joon"), PRIVATE, ROOT_MICROS + 180_000_000, "secret");
            gone.deleted = true;
            gone.edited = true;
            gone.files = 2;
            gone
        },
    ];
    odd.system_messages_omitted = 1;
    let body = render_conversation("Slack", &scope, &odd, &budget()).unwrap();
    let lines: Vec<&str> = body.body.lines().collect();
    assert_eq!(lines[0], "Slack conversation in #de sign");
    assert_eq!(
        lines[3],
        format!(
            "> Mi\u{fffd}na · 2023-11-14 21:56 UTC · {}",
            link(PRIVATE, ROOT_MICROS)
        )
    );
    assert_eq!(&lines[4..8], ["> a", "> b\u{fffd}\tc", ">", ">  d"]);
    assert!(body
        .body
        .contains("> Deploy bot (app) · 2023-11-14 21:57 UTC"));
    assert!(body.body.contains("> (No text content.)"));
    assert!(body
        .body
        .contains("> Unknown member · 2023-11-14 21:58 UTC"));
    assert!(body.body.contains("> &lt; stays"));
    assert!(body
        .body
        .contains("> Deleted message · 2023-11-14 21:59 UTC"));
    assert!(body
        .body
        .contains("> (This message was deleted at the source.)"));
    assert!(!body.body.contains("secret") && !body.body.contains("Joon"));
    assert!(body
        .body
        .ends_with("\n\n(1 system message is not included.)"));
    assert!(body.body.contains("> (2 files are not included.)"));
    // Three speakers read a message: the member, the app, the unknown one.
    assert_eq!((body.messages, body.speakers), (4, 3));
    let long = "é".repeat(120);
    let mut named = thread();
    named.messages[0].speaker = member(&long);
    let body = render_conversation("Slack", &scope, &named, &budget()).unwrap();
    assert!(body.body.contains(&format!("> {}… · ", "é".repeat(79))));
}

#[tokio::test]
async fn only_material_events_may_be_committed_by_a_conversation_command() {
    let w = World::new().await;
    w.register_thread().await;
    let events = w.events();
    // The ledger mixes topic, membership, scope and material events.
    assert!(!conversation_events_only(&events));
    let registered: Vec<DomainEvent> = events
        .iter()
        .filter(|event| matches!(event, DomainEvent::MaterialRegistered(_)))
        .cloned()
        .collect();
    assert_eq!(registered.len(), 1);
    assert!(conversation_events_only(&registered));
    for other in events
        .iter()
        .filter(|event| !matches!(event, DomainEvent::MaterialRegistered(_)))
    {
        assert!(
            !conversation_events_only(std::slice::from_ref(other)),
            "{other:?}"
        );
        let mut mixed = registered.clone();
        mixed.push(other.clone());
        assert!(!conversation_events_only(&mixed));
    }
}

#[tokio::test]
async fn replays_conflicts_and_removed_members_are_judged_before_any_fetch() {
    let w = World::new().await;
    let command = w.command();
    let request = w.request(
        command,
        PRIVATE,
        thread_unit(),
        "Design thread",
        expecting(&thread_body()),
    );
    let receipt = w.register(OWNER, request.clone()).await.unwrap();
    let fetches = w.stub.conversation_calls().len();
    // Two spellings of the same thread are the same request.
    assert_eq!(
        w.register(
            OWNER,
            ConversationRegisterWire {
                unit: ConversationUnitWire::Thread { link: ROOT.into() },
                ..request.clone()
            }
        )
        .await
        .unwrap(),
        receipt
    );
    for changed in [
        ConversationRegisterWire {
            title: "Other".into(),
            ..request.clone()
        },
        ConversationRegisterWire {
            channel: PUBLIC.into(),
            unit: window_unit(),
            ..request.clone()
        },
        ConversationRegisterWire {
            unit: ConversationUnitWire::Thread {
                link: "1699999000.000200".into(),
            },
            ..request.clone()
        },
        ConversationRegisterWire {
            expectation: OnlineExpectationWire::Unconfirmed,
            ..request.clone()
        },
        ConversationRegisterWire {
            expectation: expecting("other"),
            ..request.clone()
        },
    ] {
        assert_eq!(
            w.register(OWNER, changed).await,
            Err(WorkbenchError::Conflict)
        );
    }
    assert_eq!(w.registered().len(), 1);
    assert_eq!(w.stub.conversation_calls().len(), fetches);
    // A person who was never a member cannot replay; a removed one cannot.
    assert_eq!(
        w.register(OUTSIDER, request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    w.membership(OBSERVER, MembershipAction::Remove).await;
    assert_eq!(
        w.register(OBSERVER, request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.stub.conversation_calls().len(), fetches);
}

#[tokio::test]
async fn a_member_removed_or_a_grant_revoked_while_reading_conflicts() {
    let w = World::new().await;
    let store = w.store.clone();
    let clock = w.clock.clone();
    let topic = w.topic;
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        let clock = clock.clone();
        Box::pin(async move {
            handle_membership(
                store.as_ref(),
                store.clone(),
                &FakeId::new(5_000_000, 5_000),
                clock.as_ref(),
                &human(OWNER),
                MembershipRequest {
                    command_id: id(0xBEEF),
                    topic_id: topic,
                    member_id: id(OBSERVER),
                    action: MembershipAction::Remove,
                },
            )
            .await
            .expect("remove");
        })
    }));
    let before = w.store.event_count();
    assert_eq!(
        w.register(
            OBSERVER,
            w.request(
                w.command(),
                PRIVATE,
                thread_unit(),
                "Late",
                expecting(&thread_body())
            )
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(w.store.event_count(), before + 1, "only the removal");
    assert!(w.registered().is_empty());

    let w = World::new().await;
    let store = w.store.clone();
    let topic = w.topic;
    let grant = w.private_grant;
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        Box::pin(async move { revoke(&store, topic, grant).await })
    }));
    let before = w.store.event_count();
    assert_eq!(
        w.register(
            OWNER,
            w.request(
                w.command(),
                PRIVATE,
                thread_unit(),
                "Late",
                expecting(&thread_body())
            )
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(w.store.event_count(), before + 1, "only the revocation");
    assert!(w.registered().is_empty());
    // The grant is gone: a preview is refused before any read.
    assert_eq!(
        w.preview().await,
        Err(invalid(MessageCodeWire::ConversationNotAllowed))
    );
}

#[tokio::test]
async fn a_grant_revoked_during_a_preview_returns_no_transcript() {
    let w = World::new().await;
    let store = w.store.clone();
    let topic = w.topic;
    let grant = w.private_grant;
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        Box::pin(async move { revoke(&store, topic, grant).await })
    }));
    let result = w.preview().await;
    assert_eq!(
        result,
        Err(invalid(MessageCodeWire::ConversationNotAllowed))
    );
    assert!(!format!("{result:?}").contains("option A"));
    assert_eq!(w.stub.conversation_calls().len(), 1);
}

#[tokio::test]
async fn credentials_are_presented_rotated_once_and_never_echoed() {
    let w = World::new().await;
    w.stub.remove_secret("fake-slack-token");
    let ConversationPreviewWire::Unconfirmed { reason, .. } = w.preview().await.unwrap() else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, ConnectorIssue::CredentialsMissing.describe());
    assert!(w.stub.conversation_calls().is_empty());

    let w = World::new().await;
    w.stub.accept_only(&["tok-2"]);
    let stub = w.stub.clone();
    w.stub.on_fetch(Box::new(move || {
        let stub = stub.clone();
        Box::pin(async move { stub.set_secret("fake-slack-token", "tok-2") })
    }));
    assert!(matches!(
        w.preview().await.unwrap(),
        ConversationPreviewWire::Fetched { .. }
    ));
    assert_eq!(
        w.stub.presented(),
        [
            (Presented::Rejected, Some("tok-1".to_owned())),
            (Presented::Accepted, Some("tok-2".to_owned()))
        ]
    );
    assert_eq!(
        w.stub.conversation_forbidden(),
        [
            vec!["tok-1".to_owned()],
            vec!["tok-1".to_owned(), "tok-2".to_owned()]
        ]
    );

    // A host that echoes the credential back sends no conversation.
    let w = World::new().await;
    w.stub.echo_secret(true);
    let ConversationPreviewWire::Unconfirmed { reason, .. } = w.preview().await.unwrap() else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, ConnectorIssue::InvalidResponse.describe());
    assert!(!reason.contains("tok-1"));

    // A credential inside the member's own range is refused before a request.
    let w = World::new().await;
    w.stub.set_secret("fake-slack-token", "ABCDEFGH");
    assert_eq!(
        w.preview().await,
        Err(invalid(MessageCodeWire::ConversationNotAllowed))
    );
    assert!(w.stub.conversation_calls().is_empty());
}

fn refreshed(
    outcome: RefreshOnlineOutcomeWire,
    newer: bool,
    version: u64,
) -> RefreshOnlineMaterialWire {
    RefreshOnlineMaterialWire {
        outcome,
        newer,
        version,
        reason: None,
        cursor: None,
    }
}

fn bare(mut answer: RefreshOnlineMaterialWire) -> RefreshOnlineMaterialWire {
    answer.cursor = None;
    answer
}

#[tokio::test]
async fn refresh_observes_an_edit_without_changing_the_topic_and_adoption_revises() {
    let w = World::new().await;
    let material = w.register_thread().await;
    let base = w.store.event_count();
    // A refresh with nothing new records nothing.
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 1)
    );
    assert_eq!(w.store.event_count(), base);
    // A reply is edited at the source.
    let mut edited = thread();
    edited.messages[1].text = "I agree, with one change".into();
    w.stub
        .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(edited.clone()));
    let kinds_before = w.events().len();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::NewerVersion, true, 1)
    );
    let recorded = w.events_since(kinds_before);
    assert_eq!(material_kinds(&recorded), ["upstream_changed"]);
    let DomainEvent::MaterialUpstreamChanged(observed) = &recorded[0] else {
        unreachable!()
    };
    let new_body = thread_body().replace("I agree :+1:", "I agree, with one change");
    assert_eq!(w.text(&observed.body), new_body);
    let source = &observed.connector;
    assert_eq!(source.kind, ConnectorKind::Slack);
    assert_eq!(
        source.body_sha256.unwrap().to_string(),
        sha256_hex(&new_body)
    );
    assert_eq!(source.grant, Some(w.private_grant));
    assert_eq!(source.boundary, SourceBoundary::PrivateChannel);
    let registered = w.registered().pop().unwrap();
    let kept = registered.connector.unwrap().conversation.unwrap();
    let seen = source.conversation.as_ref().unwrap();
    assert_eq!(
        (&seen.scope, &seen.label, seen.unit),
        (&kept.scope, &kept.label, kept.unit)
    );
    assert_eq!((seen.messages, seen.speakers), (4, 3));
    assert_eq!(
        w.text(source.revision.as_ref().unwrap()),
        format!("sha256:{}", sha256_hex(&new_body))
    );
    // The same finding again records nothing.
    let after_observe = w.store.event_count();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::StillNewer, true, 1)
    );
    assert_eq!(w.store.event_count(), after_observe);
    // Adoption is the registrant's own revision of the material.
    let adopted = w.adopt(material, 1, &sha256_hex(&new_body)).await.unwrap();
    assert_eq!(adopted.version, 2);
    let tail = w.events_since(after_observe);
    assert!(
        tail.iter()
            .any(|event| matches!(event, DomainEvent::MaterialRevised(_))),
        "{tail:?}"
    );
    assert!(conversation_events_only(
        &tail
            .iter()
            .filter(|event| matches!(event, DomainEvent::MaterialRevised(_)))
            .cloned()
            .collect::<Vec<_>>()
    ));
    assert_eq!(
        bare(w.refresh(material, 2).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 2)
    );
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, material, None)
        .await
        .unwrap();
    assert_eq!(detail.body, new_body);
}

#[tokio::test]
async fn a_first_message_deleted_without_replies_is_an_access_loss_then_restored() {
    let w = World::new().await;
    let material = w.register_thread().await;
    let scope = thread_scope(PRIVATE).to_body();
    w.stub
        .script_conversation(&scope, failed(ConnectorIssue::NotFound));
    let kinds_before = w.events().len();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::AccessLost, false, 1)
    );
    assert_eq!(
        material_kinds(&w.events_since(kinds_before)),
        ["access_lost"]
    );
    let after = w.store.event_count();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::StillUnavailable, false, 1)
    );
    assert_eq!(w.store.event_count(), after);
    // A transient failure records nothing.
    w.stub
        .script_conversation(&scope, failed(ConnectorIssue::ProviderError));
    let answer = w.refresh(material, 1).await.unwrap();
    assert_eq!(answer.outcome, RefreshOnlineOutcomeWire::Unchanged);
    assert_eq!(
        answer.reason.as_deref(),
        Some("The source could not be reached or reported an error")
    );
    assert_eq!(w.store.event_count(), after);
    // The channel answers again.
    w.stub.script_conversation(&scope, fetched(thread()));
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::AccessRestored, false, 1)
    );
    assert_eq!(material_kinds(&w.events_since(after)), ["access_restored"]);
}

#[tokio::test]
async fn a_deleted_first_message_with_replies_is_a_change_not_a_loss() {
    let w = World::new().await;
    let material = w.register_thread().await;
    let mut tombstone = thread();
    tombstone.messages[0].deleted = true;
    tombstone.messages[0].files = 0;
    w.stub
        .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(tombstone));
    let before = w.events().len();
    assert_eq!(
        bare(w.refresh(material, 1).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::NewerVersion, true, 1)
    );
    let recorded = w.events_since(before);
    assert_eq!(material_kinds(&recorded), ["upstream_changed"]);
    let DomainEvent::MaterialUpstreamChanged(observed) = &recorded[0] else {
        unreachable!()
    };
    let text = w.text(&observed.body);
    assert!(text.contains("> Deleted message · 2023-11-14 21:56 UTC"));
    assert!(text.contains("> (This message was deleted at the source.)"));
    assert!(!text.contains("option A"));
    assert_eq!(
        observed.connector.conversation.as_ref().unwrap().speakers,
        3
    );
}

#[tokio::test]
async fn a_boundary_that_moved_records_nothing() {
    let w = World::new().await;
    let material = w.register_thread().await;
    let mut public = thread();
    public.boundary = SourceBoundary::PublicChannel;
    w.stub
        .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(public));
    let tally = w.tally();
    for _ in 0..2 {
        assert_eq!(
            bare(w.refresh(material, 1).await.unwrap()),
            refreshed(RefreshOnlineOutcomeWire::BoundaryChanged, false, 1)
        );
    }
    assert_eq!(w.tally().events, tally.events);
    assert_eq!(w.tally().content, tally.content);
    assert_eq!(w.tally().receipts, tally.receipts);
    // The material still says what it was registered with.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    assert_eq!(
        view.materials[0].online.as_ref().unwrap().boundary,
        "Private channel"
    );
}

#[tokio::test]
async fn import_again_records_the_observed_boundary_and_keeps_the_scope() {
    let w = World::new().await;
    // Registered while the channel could not be read: the boundary is assumed.
    let material = w.register_unconfirmed(ConnectorIssue::ProviderError).await;
    let registered = w.registered().pop().unwrap();
    let scope_ref = registered
        .connector
        .as_ref()
        .unwrap()
        .conversation
        .as_ref()
        .unwrap()
        .scope
        .clone();
    // Still failing: nothing is written.
    w.stub.script_conversation(
        &thread_scope(PRIVATE).to_body(),
        failed(ConnectorIssue::RateLimited),
    );
    let before = w.tally();
    let answer = w.import_again(material, 1).await.unwrap();
    assert_eq!(answer.outcome, ImportOnlineOutcomeWire::Unconfirmed);
    assert_eq!(
        answer.reason.as_deref(),
        Some("The source asked to slow down")
    );
    assert_eq!(w.tally().events, before.events);
    // It reads now, and as a public channel.
    let mut public = thread();
    public.boundary = SourceBoundary::PublicChannel;
    w.stub
        .script_conversation(&thread_scope(PRIVATE).to_body(), fetched(public));
    let events = w.events().len();
    let answer = w.import_again(material, 1).await.unwrap();
    assert_eq!(answer.outcome, ImportOnlineOutcomeWire::Imported);
    assert_eq!(answer.version, Some(2));
    let recorded = w.events_since(events);
    let revised: Vec<&MaterialRevised> = recorded
        .iter()
        .filter_map(|event| match event {
            DomainEvent::MaterialRevised(revised) => Some(revised),
            _ => None,
        })
        .collect();
    assert_eq!(revised.len(), 1);
    let source = revised[0].connector.as_ref().unwrap();
    assert_eq!(source.boundary, SourceBoundary::PublicChannel);
    assert_eq!(source.issue, None);
    assert_eq!(
        source.body_sha256.unwrap().to_string(),
        sha256_hex(&thread_body())
    );
    let conversation = source.conversation.as_ref().unwrap();
    assert_eq!(conversation.scope, scope_ref);
    assert_eq!((conversation.messages, conversation.speakers), (4, 3));
    assert_eq!(w.text(&revised[0].body), thread_body());
    // It is confirmed now, so it can be refreshed.
    assert_eq!(
        bare(w.refresh(material, 2).await.unwrap()),
        refreshed(RefreshOnlineOutcomeWire::UpToDate, false, 2)
    );
}

#[tokio::test]
async fn a_revoked_grant_stops_refresh_and_import_again() {
    let w = World::new().await;
    let material = w.register_thread().await;
    revoke(&w.store, w.topic, w.private_grant).await;
    let fetches = w.stub.conversation_calls().len();
    let revoked = || invalid(MessageCodeWire::OnlineScopeRevoked);
    assert_eq!(w.refresh(material, 1).await, Err(revoked()));
    assert_eq!(
        w.import_again(material, 1).await.map(|_| ()),
        Err(revoked())
    );
    assert_eq!(w.stub.conversation_calls().len(), fetches);
}

#[tokio::test]
async fn a_reply_the_provider_names_is_refused_for_preview_and_registration_alike() {
    let w = World::new().await;
    let scope = thread_scope(PRIVATE);
    // The adapter found that the timestamp asked for belongs to a reply: not
    // a failure to store as unconfirmed, a link to correct.
    w.stub
        .script_conversation(&scope.to_body(), ConversationFetchOutcome::NotFirstMessage);
    let events = w.store.event_count();
    assert_eq!(
        w.preview().await,
        Err(invalid(MessageCodeWire::ConversationLinkIsReply))
    );
    for expectation in [
        OnlineExpectationWire::Unconfirmed,
        expecting(&thread_body()),
    ] {
        assert_eq!(
            w.register(
                OWNER,
                w.request(w.command(), PRIVATE, thread_unit(), "Reply", expectation)
            )
            .await,
            Err(invalid(MessageCodeWire::ConversationLinkIsReply))
        );
    }
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty());
}

impl World {
    async fn open_topic(&self, n: u128) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000 + n),
                title: "Seeded".into(),
                purpose: "Read the channel".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id
    }

    async fn refresh_in(
        &self,
        topic: Uuid,
        material: Uuid,
    ) -> Result<RefreshOnlineMaterialWire, WorkbenchError> {
        refresh_online_material(
            &self.ports(),
            &human(OWNER),
            RefreshOnlineMaterialRequestWire {
                topic_id: topic,
                command_id: self.command(),
                material_id: material,
                expected_version: 1,
            },
        )
        .await
    }
}

#[tokio::test]
async fn a_reread_is_bound_to_the_channel_its_recorded_grant_names() {
    let w = World::new().await;
    // The stored range names the public channel, which the topic also
    // grants, while the material's own grant names the private one.
    let skewed_topic = w.open_topic(700).await;
    let skewed = id(0x0005_eed1);
    seed_slack_material_in(
        w.store.as_ref(),
        w.store.as_ref(),
        skewed_topic,
        skewed,
        id(OWNER),
        ("Skewed", thread_body().as_str()),
        PUBLIC,
    )
    .await;
    seed_channel_scope(
        w.store.as_ref(),
        w.store.as_ref(),
        skewed_topic,
        "fake-slack",
        PUBLIC,
    )
    .await;
    let skewed_scope = ConversationScope::Thread {
        channel: PUBLIC.into(),
        root: SEED_SLACK_THREAD_ROOT.into(),
    };
    w.stub
        .script_conversation(&skewed_scope.to_body(), fetched(thread()));
    assert_eq!(
        w.refresh_in(skewed_topic, skewed).await,
        Err(WorkbenchError::Unavailable)
    );
    assert!(w.stub.conversation_calls().is_empty(), "no fetch");
    assert!(w.stub.credential_reads().is_empty(), "no credential");

    // Control: the same record with a range its grant names is read.
    let sound_topic = w.open_topic(701).await;
    let sound = id(0x0005_eed2);
    seed_slack_material_in(
        w.store.as_ref(),
        w.store.as_ref(),
        sound_topic,
        sound,
        id(OWNER),
        ("Sound", thread_body().as_str()),
        SEED_SLACK_CHANNEL,
    )
    .await;
    assert!(w.refresh_in(sound_topic, sound).await.is_ok());
    assert_eq!(w.stub.conversation_calls().len(), 1);
}

#[tokio::test]
async fn an_import_again_that_fails_is_conflict_when_the_topic_moved_during_the_read() {
    let w = World::new().await;
    let material = w.register_unconfirmed(ConnectorIssue::ProviderError).await;
    w.stub.script_conversation(
        &thread_scope(PRIVATE).to_body(),
        failed(ConnectorIssue::RateLimited),
    );
    let store = w.store.clone();
    let clock = w.clock.clone();
    let topic = w.topic;
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        let clock = clock.clone();
        Box::pin(async move {
            handle_membership(
                store.as_ref(),
                store.clone(),
                &FakeId::new(5_000_000, 5_000),
                clock.as_ref(),
                &human(OWNER),
                MembershipRequest {
                    command_id: id(0xBEEF),
                    topic_id: topic,
                    member_id: id(OBSERVER),
                    action: MembershipAction::Remove,
                },
            )
            .await
            .expect("remove");
        })
    }));
    let before = w.store.event_count();
    assert_eq!(
        w.import_again(material, 1).await.map(|_| ()),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(w.store.event_count(), before + 1, "only the removal");
}
