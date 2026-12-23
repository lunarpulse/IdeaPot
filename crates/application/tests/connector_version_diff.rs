// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The registrant's difference view of an online document (epic 11, entry 8)
//! against the in-memory ledger and the stub ports: the rows of hand-worked
//! cases, the versions the answer names, the budget's exact edges, who may ask,
//! and that a comparison reads one snapshot and the two stored texts and
//! nothing else (no fetch, no event, no content write, no receipt).

use ideapot_wire::MessageCodeWire;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    adopt_online_material_version, compare_online_versions,
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_share_items, handle_workbench,
    input_budget::input_budget,
    refresh_online_material, register_git_document, register_online_material,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::{
            open_admission, seed_connector_scope, seed_git_scope, stub_git_id, StubConnectorFetch,
        },
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    AccessReadPort, Actor, ActorKind, AttachmentReservation, BlobKey, CommandExecutionGuard,
    CommitBatch, CommitPort, CommitReceipt, ConnectorAdmission, ConnectorPorts, ContentDigest,
    ContentRef, ContentStorePort, FetchedBody, GitDocument, GitFetchOutcome, GitTrackOutcome,
    GitTracked, IdempotencyKey, MaterialAttachment, MembershipAction, MembershipRequest,
    OnlineFormat, OpenTopicRequest, PortError, Principal, ReviewedAtSource, ShareItemsPorts,
    SharingService, TopicAccessSnapshot, Uuid, WebFetchOutcome, WorkbenchCommandPorts,
    WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    connector::{
        AdoptOnlineVersionRequestWire, DiffComparisonWire, DiffRowWire, GitDocumentRegisterWire,
        GitExpectationWire, GitRefKindWire, OnlineExpectationWire, OnlineMaterialRegisterWire,
        OnlineVersionDiffRequestWire, OnlineVersionDiffWire, RefreshOnlineMaterialRequestWire,
        RefreshOnlineOutcomeWire,
    },
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const RECIPIENT: u128 = 3;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;
const COMMITTED_AT: i64 = 1_699_999_000_000_000;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "origins": ["http://connector-fake:8090"],
    "auth": {"scheme": "none"} },
  { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
    "api_base": "http://git.connector-fake.test:8092/api/v3",
    "repositories": ["team/handbook"],
    "auth": { "scheme": "bearer", "secret_file": "fake-git-token" },
    "allow_http_credentials": true } ] }"#;

const DOC: &str = "http://connector-fake:8090/docs/plan.md";
const REPO: &str = "team/handbook";
const GUIDE: &str = "docs/guide.md";

// The fixed sentences, written out here independently of the service.
const NOT_REGISTRANT: MessageCodeWire = MessageCodeWire::OnlineNotRegistrant;
const NO_NEWER: MessageCodeWire = MessageCodeWire::OnlineNoNewer;
const NOT_HUMAN: MessageCodeWire = MessageCodeWire::PersonRequired;
const WITHDRAWN: MessageCodeWire = MessageCodeWire::MaterialWithdrawn;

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

fn sha(text: &str) -> String {
    ContentDigest::of(text.as_bytes()).to_string()
}

fn page(body: &str, etag: &str) -> WebFetchOutcome {
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: DOC.into(),
        format: OnlineFormat::Markdown,
        bytes: body.as_bytes().to_vec(),
        etag: Some(etag.into()),
    })
}

fn document(commit: u64, bytes: &[u8]) -> GitDocument {
    GitDocument {
        commit: stub_git_id(commit),
        blob: stub_git_id(commit + 1000),
        committed_at_micros: COMMITTED_AT + commit as i64,
        bytes: bytes.to_vec(),
    }
}

fn same(left: u32, right: u32, text: &str) -> DiffRowWire {
    DiffRowWire::Same {
        left,
        right,
        text: text.into(),
    }
}

fn changed(left: u32, left_text: &str, right: u32, right_text: &str) -> DiffRowWire {
    DiffRowWire::Changed {
        left,
        left_text: left_text.into(),
        right,
        right_text: right_text.into(),
    }
}

fn removed(left: u32, text: &str) -> DiffRowWire {
    DiffRowWire::Removed {
        left,
        text: text.into(),
    }
}

fn added(right: u32, text: &str) -> DiffRowWire {
    DiffRowWire::Added {
        right,
        text: text.into(),
    }
}

fn rows_of(answer: &OnlineVersionDiffWire) -> &[DiffRowWire] {
    match &answer.comparison {
        DiffComparisonWire::Lines { rows, .. } => rows,
        other => panic!("{other:?}"),
    }
}

fn counts_of(answer: &OnlineVersionDiffWire) -> (u32, u32, u32) {
    match &answer.comparison {
        DiffComparisonWire::Lines {
            added,
            removed,
            changed,
            ..
        } => (*added, *removed, *changed),
        other => panic!("{other:?}"),
    }
}

struct Recording {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
    snapshots: AtomicUsize,
}

#[async_trait]
impl CommitPort for Recording {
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
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Recording {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

/// The content store, counting reads and able to serve a text that is not
/// what was recorded.
struct Counting {
    store: Arc<MemoryCommitPort>,
    gets: AtomicUsize,
    tampered: AtomicBool,
}

#[async_trait]
impl ContentStorePort for Counting {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.gets.fetch_add(1, Ordering::SeqCst);
        let text = self.store.get(reference).await?;
        Ok(text.map(|text| {
            if self.tampered.load(Ordering::SeqCst) {
                format!("{text}tampered")
            } else {
                text
            }
        }))
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
}

/// What a command wrote or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tally {
    events: usize,
    content: usize,
    receipts: usize,
    fetches: usize,
    reads: usize,
}

struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    content: Arc<Counting>,
    stub: Arc<StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    next_command: AtomicUsize,
    admission: ConnectorAdmission,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        store.set_handle(id(MEMBER), "mina");
        store.set_handle(id(RECIPIENT), "rae");
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Compare".into(),
                purpose: "See what changed".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        seed_connector_scope(
            store.as_ref(),
            store.as_ref(),
            topic,
            "fake-docs",
            "http://connector-fake:8090",
            "/",
        )
        .await;
        seed_git_scope(
            store.as_ref(),
            store.as_ref(),
            topic,
            "fake-git",
            REPO,
            "/docs/",
        )
        .await;
        let stub = Arc::new(StubConnectorFetch::new(
            ConnectorsConfig::parse(CONFIG).expect("config"),
        ));
        stub.set_secret("fake-git-token", "tok-1");
        let world = Self {
            rec: Arc::new(Recording {
                store: store.clone(),
                batches: Mutex::new(Vec::new()),
                snapshots: AtomicUsize::new(0),
            }),
            content: Arc::new(Counting {
                store: store.clone(),
                gets: AtomicUsize::new(0),
                tampered: AtomicBool::new(false),
            }),
            stub,
            store,
            ids,
            clock,
            topic,
            next_command: AtomicUsize::new(1),
            admission: open_admission(),
        };
        world.membership(MEMBER, MembershipAction::Admit).await;
        world.membership(RECIPIENT, MembershipAction::Admit).await;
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
            content: self.content.as_ref(),
            ledger: self.store.as_ref(),
            admission: &self.admission,
            clock: self.clock.as_ref(),
        }
    }

    fn tally(&self) -> Tally {
        let batches = self.rec.batches.lock();
        Tally {
            events: self.store.event_count(),
            content: batches.iter().map(|batch| batch.content_writes.len()).sum(),
            receipts: batches.len(),
            fetches: self.stub.calls().len()
                + self.stub.git_track_calls().len()
                + self.stub.git_calls().len(),
            reads: self.stub.credential_reads().len(),
        }
    }

    fn snapshots(&self) -> usize {
        self.rec.snapshots.load(Ordering::SeqCst)
    }

    fn gets(&self) -> usize {
        self.content.gets.load(Ordering::SeqCst)
    }

    async fn register_web(&self, body: &str) -> Uuid {
        self.stub.script(DOC, page(body, "\"v1\""));
        register_online_material(
            &self.ports(),
            &human(OWNER),
            OnlineMaterialRegisterWire {
                topic_id: self.topic,
                command_id: self.command(),
                connection: "fake-docs".into(),
                address: DOC.into(),
                title: "Plan".into(),
                expectation: OnlineExpectationWire::Fetched { sha256: sha(body) },
            },
        )
        .await
        .expect("register")
        .material_id
    }

    /// Registers `GUIDE` on `main` as it is at commit 1.
    async fn register_git(&self, body: &str) -> Uuid {
        self.stub.script_git(
            REPO,
            GUIDE,
            "branch:main",
            GitFetchOutcome::Fetched(document(1, body.as_bytes())),
        );
        register_git_document(
            &self.ports(),
            &human(OWNER),
            GitDocumentRegisterWire {
                topic_id: self.topic,
                command_id: self.command(),
                connection: "fake-git".into(),
                repository: REPO.into(),
                path: GUIDE.into(),
                ref_kind: GitRefKindWire::Branch,
                reference: "main".into(),
                title: "Guide".into(),
                expectation: GitExpectationWire::Fetched {
                    sha256: sha(body),
                    commit: stub_git_id(1).as_str().to_owned(),
                },
            },
        )
        .await
        .expect("register git")
        .material_id
    }

    async fn refresh(&self, material: Uuid, version: u64) -> RefreshOnlineOutcomeWire {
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
        .expect("refresh")
        .outcome
    }

    /// A web document registered as `old` that the source now serves as `new`,
    /// refreshed once: the registrant has a newer version to compare.
    async fn web_newer(&self, old: &str, new: &str) -> Uuid {
        let material = self.register_web(old).await;
        self.stub.script(DOC, page(new, "\"v2\""));
        let outcome = self.refresh(material, 1).await;
        assert_eq!(outcome, RefreshOnlineOutcomeWire::NewerVersion);
        material
    }

    /// A Git document registered as `old` whose branch now has `new` at commit 2.
    async fn git_newer(&self, old: &str, new: &[u8]) -> Uuid {
        let material = self.register_git(old).await;
        self.stub.script_git_track(
            REPO,
            GUIDE,
            "main",
            GitTrackOutcome::Tracked(GitTracked {
                head: stub_git_id(2),
                latest: document(2, new),
                reviewed: ReviewedAtSource::Reachable,
            }),
        );
        let outcome = self.refresh(material, 1).await;
        assert_eq!(outcome, RefreshOnlineOutcomeWire::NewerVersion);
        material
    }

    async fn compare_as(
        &self,
        who: u128,
        material: Uuid,
    ) -> Result<OnlineVersionDiffWire, WorkbenchError> {
        compare_online_versions(
            &self.ports(),
            &human(who),
            OnlineVersionDiffRequestWire {
                topic_id: self.topic,
                material_id: material,
            },
        )
        .await
    }

    async fn compare(&self, material: Uuid) -> Result<OnlineVersionDiffWire, WorkbenchError> {
        self.compare_as(OWNER, material).await
    }

    async fn execute(&self, action: WorkbenchActionWire) {
        handle_workbench(
            WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            WorkbenchCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("workbench command");
    }

    async fn share(&self, material: Uuid, recipient: u128) {
        let request = SharingPreviewRequestWire {
            topic_id: self.topic,
            items: vec![ShareSelectionWire::Material {
                material_id: material,
            }],
            recipients: vec![id(recipient)],
        };
        let sharing =
            SharingService::new(self.store.clone(), self.store.clone(), self.store.clone());
        let preview = sharing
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
        .expect("share");
    }
}

#[tokio::test]
async fn a_git_comparison_names_both_versions_and_gives_the_hand_worked_rows() {
    let w = World::new().await;
    let old = "# Guide\nfirst\n";
    let new = "# Guide\nsecond\nextra\n";
    let material = w.git_newer(old, new.as_bytes()).await;
    let (tally, snapshots, gets) = (w.tally(), w.snapshots(), w.gets());
    let answer = w.compare(material).await.expect("compare");
    assert_eq!(
        rows_of(&answer),
        [
            same(1, 1, "# Guide"),
            changed(2, "first", 2, "second"),
            added(3, "extra"),
            same(3, 4, ""),
        ]
    );
    assert_eq!(counts_of(&answer), (1, 0, 1));
    assert_eq!(answer.reviewed.version, Some(1));
    assert_eq!(answer.reviewed.sha256, sha(old));
    assert_eq!(answer.reviewed.lines, 3);
    let reviewed = answer.reviewed.commit.as_ref().expect("reviewed commit");
    assert_eq!(reviewed.sha, stub_git_id(1).as_str());
    assert_eq!(reviewed.committed_at_micros, COMMITTED_AT + 1);
    // The newer version is not adopted: no version, the digest the page
    // watches and its own commit.
    assert_eq!(answer.latest.version, None);
    assert_eq!(answer.latest.sha256, sha(new));
    assert_eq!(answer.latest.lines, 4);
    let latest = answer.latest.commit.as_ref().expect("latest commit");
    assert_eq!(latest.sha, stub_git_id(2).as_str());
    assert_eq!(latest.committed_at_micros, COMMITTED_AT + 2);
    // One snapshot and the two stored texts; no fetch, event, write, receipt
    // or credential read.
    assert_eq!(w.tally(), tally);
    assert_eq!(w.snapshots(), snapshots + 1);
    assert_eq!(w.gets(), gets + 2);
    // Replay-free and deterministic: asking again gives the same answer and
    // leaves the same traces.
    assert_eq!(w.compare(material).await.expect("again"), answer);
    assert_eq!(w.tally(), tally);
}

#[tokio::test]
async fn a_web_comparison_has_no_commits_and_the_same_rows() {
    let w = World::new().await;
    let material = w
        .web_newer("# Plan\nversion one\n", "# Plan\nversion two\n")
        .await;
    let answer = w.compare(material).await.expect("compare");
    assert_eq!(
        rows_of(&answer),
        [
            same(1, 1, "# Plan"),
            changed(2, "version one", 2, "version two"),
            same(3, 3, ""),
        ]
    );
    assert_eq!(counts_of(&answer), (0, 0, 1));
    assert_eq!(answer.reviewed.commit, None);
    assert_eq!(answer.latest.commit, None);
    assert_eq!(answer.reviewed.version, Some(1));
    assert_eq!(answer.latest.version, None);
}

/// A named pair of texts and the rows and counts (added, removed, changed) of
/// their difference.
struct Case(
    &'static str,
    &'static str,
    &'static str,
    Vec<DiffRowWire>,
    (u32, u32, u32),
);

#[tokio::test]
async fn the_hand_worked_cases_of_added_removed_replaced_and_trailing_line_feeds() {
    let cases = [
        Case(
            "a line added at the end",
            "a\nb\n",
            "a\nb\nc\n",
            vec![
                same(1, 1, "a"),
                same(2, 2, "b"),
                added(3, "c"),
                same(3, 4, ""),
            ],
            (1, 0, 0),
        ),
        Case(
            "a line removed at the end",
            "a\nb\nc\n",
            "a\nb\n",
            vec![
                same(1, 1, "a"),
                same(2, 2, "b"),
                removed(3, "c"),
                same(4, 3, ""),
            ],
            (0, 1, 0),
        ),
        Case(
            "a line replaced",
            "a\nb\n",
            "a\nc\n",
            vec![same(1, 1, "a"), changed(2, "b", 2, "c"), same(3, 3, "")],
            (0, 0, 1),
        ),
        Case(
            "the final line feed gained",
            "a",
            "a\n",
            vec![same(1, 1, "a"), added(2, "")],
            (1, 0, 0),
        ),
        Case(
            "the final line feed lost",
            "a\n",
            "a",
            vec![same(1, 1, "a"), removed(2, "")],
            (0, 1, 0),
        ),
        Case(
            "carriage returns are not part of the stored text",
            "a\nb\n",
            "a\r\nc\r\n",
            vec![same(1, 1, "a"), changed(2, "b", 2, "c"), same(3, 3, "")],
            (0, 0, 1),
        ),
        Case(
            "text passed through as written",
            "# 계획\n안녕\n",
            "# 계획\n안녕 👨\u{200d}👩\u{200d}👧\n\t<b>raw</b> & <script>x</script> e\u{301}\n",
            vec![
                same(1, 1, "# 계획"),
                changed(2, "안녕", 2, "안녕 👨\u{200d}👩\u{200d}👧"),
                added(3, "\t<b>raw</b> & <script>x</script> e\u{301}"),
                same(3, 4, ""),
            ],
            (1, 0, 1),
        ),
    ];
    for Case(name, old, new, rows, counts) in cases {
        let w = World::new().await;
        let material = w.web_newer(old, new).await;
        let answer = w.compare(material).await.expect(name);
        assert_eq!(rows_of(&answer), rows, "{name}");
        assert_eq!(counts_of(&answer), counts, "{name}");
        assert!(
            !serde_json::to_string(&answer).unwrap().contains("\\r"),
            "{name}"
        );
    }
}

#[tokio::test]
async fn a_moved_block_is_removed_in_one_place_and_added_in_another() {
    let w = World::new().await;
    let old = "a\nb\nc\nd\ne\n";
    let new = "a\nd\ne\nb\nc\n";
    let material = w.web_newer(old, new).await;
    let answer = w.compare(material).await.expect("compare");
    assert_eq!(counts_of(&answer), (2, 2, 0));
    // Reading the rows as a patch gives each text back.
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for row in rows_of(&answer) {
        match row {
            DiffRowWire::Same { text, .. } => {
                before.push(text.as_str());
                after.push(text.as_str());
            }
            DiffRowWire::Removed { text, .. } => before.push(text),
            DiffRowWire::Added { text, .. } => after.push(text),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(before.join("\n"), old);
    assert_eq!(after.join("\n"), new);
}

#[tokio::test]
async fn text_the_source_only_re_encoded_leaves_nothing_to_compare() {
    let w = World::new().await;
    let material = w.register_web("a\nb\n").await;
    w.stub.script(DOC, page("a\r\nb\r\n", "\"v2\""));
    assert_eq!(
        w.refresh(material, 1).await,
        RefreshOnlineOutcomeWire::UpToDate
    );
    assert_eq!(w.compare(material).await, Err(invalid(NO_NEWER)));
}

fn numbered(count: usize, changed_lines: usize) -> String {
    (0..count)
        .map(|n| {
            if n < changed_lines {
                format!("changed {n}")
            } else {
                format!("line {n}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn the_line_budget_allows_exactly_its_limit_and_refuses_one_more_without_rows() {
    let budget = input_budget().version_diff;
    assert_eq!(budget.max_lines, 5000, "the fixture budget");
    let limit = budget.max_lines as usize;
    let w = World::new().await;
    let material = w.web_newer(&numbered(limit, 0), &numbered(limit, 1)).await;
    let answer = w.compare(material).await.expect("at the limit");
    assert_eq!(counts_of(&answer), (0, 0, 1));
    for (name, old, new) in [
        ("newer one line longer", limit, limit + 1),
        ("reviewed one line longer", limit + 1, limit),
    ] {
        let w = World::new().await;
        let material = w.web_newer(&numbered(old, 0), &numbered(new, 1)).await;
        let answer = w.compare(material).await.expect(name);
        assert_eq!(
            answer.comparison,
            DiffComparisonWire::TooLong {
                max_lines: budget.max_lines
            },
            "{name}"
        );
        assert_eq!(answer.reviewed.lines as usize, old, "{name}");
        assert_eq!(answer.latest.lines as usize, new, "{name}");
    }
}

#[tokio::test]
async fn the_changed_line_budget_allows_exactly_its_limit_and_refuses_one_more_without_rows() {
    let budget = input_budget().version_diff;
    assert_eq!(budget.max_changed_lines, 1000, "the fixture budget");
    // 500 replaced lines are 500 removed and 500 added: exactly the limit.
    let w = World::new().await;
    let material = w.web_newer(&numbered(1200, 0), &numbered(1200, 500)).await;
    let answer = w.compare(material).await.expect("at the limit");
    assert_eq!(counts_of(&answer), (0, 0, 500));
    // One more added line is one over.
    let w = World::new().await;
    let old = numbered(1200, 0);
    let new = format!("{}\nextra", numbered(1200, 500));
    let material = w.web_newer(&old, &new).await;
    let answer = w.compare(material).await.expect("over the limit");
    assert_eq!(
        answer.comparison,
        DiffComparisonWire::TooDifferent {
            max_changed_lines: budget.max_changed_lines
        }
    );
    // The refusal still names the versions, so the page can tell them apart.
    assert_eq!(answer.reviewed.sha256, sha(&old));
    assert_eq!(answer.latest.sha256, sha(&new));
}

#[tokio::test]
async fn one_huge_line_is_compared_as_one_line() {
    let w = World::new().await;
    let old = "x".repeat(150_000);
    let new = format!("{old}y");
    let material = w.web_newer(&old, &new).await;
    let answer = w.compare(material).await.expect("compare");
    assert_eq!(counts_of(&answer), (0, 0, 1));
    assert_eq!(rows_of(&answer), [changed(1, &old, 1, &new)]);
    assert_eq!((answer.reviewed.lines, answer.latest.lines), (1, 1));
}

#[tokio::test]
async fn only_the_registrant_compares_and_nothing_is_read_for_anyone_else() {
    let w = World::new().await;
    let material = w.web_newer("a\n", "b\n").await;
    // Not a member of the topic: the same answer as for a topic that does not exist.
    let gets = w.gets();
    assert_eq!(
        w.compare_as(OUTSIDER, material).await,
        Err(WorkbenchError::NotFound)
    );
    let unknown = ideapot_wire::connector::OnlineVersionDiffRequestWire {
        topic_id: id(0xDEAD),
        material_id: material,
    };
    assert_eq!(
        compare_online_versions(&w.ports(), &human(OUTSIDER), unknown).await,
        Err(WorkbenchError::NotFound)
    );
    // A member who cannot see the material gets the uniform unavailable sentence.
    assert_eq!(
        w.compare_as(MEMBER, material).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(
        w.compare(id(0xBEEF)).await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    assert_eq!(w.gets(), gets);
    // A recipient of a share gets the registrant sentence, whether or not a
    // newer version is waiting.
    w.share(material, RECIPIENT).await;
    let quiet = w.web_newer_material_without_pending().await;
    w.share(quiet, RECIPIENT).await;
    let gets = w.gets();
    assert_eq!(
        w.compare_as(RECIPIENT, material).await,
        Err(invalid(NOT_REGISTRANT))
    );
    assert_eq!(
        w.compare_as(RECIPIENT, quiet).await,
        Err(invalid(NOT_REGISTRANT))
    );
    assert_eq!(w.gets(), gets);
    // Not a person.
    let agent = Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: id(OWNER).to_string(),
        },
    };
    assert_eq!(
        compare_online_versions(
            &w.ports(),
            &agent,
            OnlineVersionDiffRequestWire {
                topic_id: w.topic,
                material_id: material,
            },
        )
        .await,
        Err(invalid(NOT_HUMAN))
    );
    assert_eq!(w.gets(), gets);
}

impl World {
    /// An online material the registrant has not refreshed: nothing is waiting.
    async fn web_newer_material_without_pending(&self) -> Uuid {
        self.stub.script(DOC, page("quiet\n", "\"q1\""));
        register_online_material(
            &self.ports(),
            &human(OWNER),
            OnlineMaterialRegisterWire {
                topic_id: self.topic,
                command_id: self.command(),
                connection: "fake-docs".into(),
                address: DOC.into(),
                title: "Quiet".into(),
                expectation: OnlineExpectationWire::Fetched {
                    sha256: sha("quiet\n"),
                },
            },
        )
        .await
        .expect("register quiet")
        .material_id
    }
}

#[tokio::test]
async fn without_a_newer_version_after_adoption_or_withdrawal_there_is_nothing_to_compare() {
    let w = World::new().await;
    let quiet = w.web_newer_material_without_pending().await;
    let gets = w.gets();
    assert_eq!(w.compare(quiet).await, Err(invalid(NO_NEWER)));
    assert_eq!(w.gets(), gets);

    let material = w.web_newer("a\n", "b\n").await;
    assert!(w.compare(material).await.is_ok());
    let newer_sha = sha("b\n");
    adopt_online_material_version(
        &w.ports(),
        &human(OWNER),
        AdoptOnlineVersionRequestWire {
            topic_id: w.topic,
            command_id: w.command(),
            material_id: material,
            expected_version: 1,
            sha256: newer_sha,
        },
    )
    .await
    .expect("adopt");
    assert_eq!(w.compare(material).await, Err(invalid(NO_NEWER)));

    let withdrawn = w.web_newer("c\n", "d\n").await;
    w.execute(WorkbenchActionWire::WithdrawMaterial {
        material_id: withdrawn,
        reason: "Not needed".into(),
    })
    .await;
    assert_eq!(w.compare(withdrawn).await, Err(invalid(WITHDRAWN)));
}

#[tokio::test]
async fn a_stored_text_that_is_not_what_was_recorded_is_unavailable_not_an_empty_difference() {
    let w = World::new().await;
    let material = w.web_newer("a\n", "b\n").await;
    w.content.tampered.store(true, Ordering::SeqCst);
    assert_eq!(w.compare(material).await, Err(WorkbenchError::Unavailable));
    w.content.tampered.store(false, Ordering::SeqCst);
    assert!(w.compare(material).await.is_ok());
}

#[tokio::test]
async fn the_answer_holds_no_member_or_material_identity_or_source_address() {
    let w = World::new().await;
    let material = w.web_newer("a\n", "b\n").await;
    let answer = w.compare(material).await.expect("compare");
    let text = serde_json::to_string(&answer).unwrap();
    for secret in [
        id(OWNER).to_string(),
        id(MEMBER).to_string(),
        material.to_string(),
        w.topic.to_string(),
        DOC.to_owned(),
        "connector-fake".to_owned(),
        "tok-1".to_owned(),
    ] {
        assert!(!text.contains(&secret), "{secret} in {text}");
    }
}
