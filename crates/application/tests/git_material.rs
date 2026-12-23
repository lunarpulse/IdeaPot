// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Git documents against the in-memory ledger and the stub fetch port: the
//! allowed sources, the no-write preview, and the register command with its
//! re-read, pinned commit and SHA-256 equality, authorization before replay,
//! atomic commit, registrant-only audience, unconfirmed materials, every
//! refusal making no port call and no write, and the Git half of Import
//! again. Counts are events, content writes, receipts and stub calls.

use ideapot_wire::{ConnectorIssueWire, MessageCodeWire, RefusalFieldWire};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::connectors_config::ConnectorsConfig;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    connector_stub::{
        open_admission, seed_git_scope, stub_git_id, GitCall, Presented, StubConnectorFetch,
    },
    determinism_fakes::{FakeClock, FakeId},
    inspection::contains_uuid,
};
use ideapot_application::*;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::connector::{
    GitDocumentPreviewRequestWire, GitDocumentPreviewWire, GitDocumentRegisterWire,
    GitExpectationWire, GitRefKindWire, GitRepositoryWire, GitSourceWire, GitSourcesWire,
    ImportOnlineMaterialAgainRequestWire, ImportOnlineMaterialAgainWire, ImportOnlineOutcomeWire,
    OnlineMaterialReceiptWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const OBSERVER: u128 = 2;
const OUTSIDER: u128 = 99;
const NOW_MS: i64 = 1_700_000_000_000;
const COMMITTED_AT: i64 = 1_699_999_000_000_000;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
    "api_base": "http://git.connector-fake.test:8092/api/v3",
    "repositories": ["team/handbook", "team/locked", "team/ungranted"],
    "auth": { "scheme": "bearer", "secret_file": "fake-git-token" },
    "allow_http_credentials": true },
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] } ] }"#;

const REPO: &str = "team/handbook";
const GUIDE: &str = "docs/guide.md";
const LATER: &str = "docs/later.md";
const RAW: &[u8] = b"\xef\xbb\xbf# Guide\r\nSecond line\r\n";
/// `RAW` normalized: BOM removed, `\r\n` to `\n`.
const STORED: &str = "# Guide\nSecond line\n";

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

fn doc(commit: u64, bytes: &[u8]) -> GitFetchOutcome {
    GitFetchOutcome::Fetched(GitDocument {
        commit: stub_git_id(commit),
        blob: stub_git_id(commit + 1000),
        committed_at_micros: COMMITTED_AT,
        bytes: bytes.to_vec(),
    })
}

fn failed(issue: ConnectorIssue) -> GitFetchOutcome {
    GitFetchOutcome::Failed(issue)
}

fn fetched(commit: u64) -> GitExpectationWire {
    GitExpectationWire::Fetched {
        sha256: sha256_hex(STORED),
        commit: stub_git_id(commit).as_str().to_owned(),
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
/// Git grants for `team/handbook` under `/docs/` and all of `team/locked`.
struct World {
    store: Arc<MemoryCommitPort>,
    rec: Arc<Recording>,
    stub: Arc<StubConnectorFetch>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    next_command: AtomicUsize,
    admission: ConnectorAdmission,
    handbook_grant: Uuid,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        store.set_handle(id(OBSERVER), "mina");
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = Arc::new(FakeClock::new(NOW_MS));
        let opened = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Git".into(),
                purpose: "Read the handbook".into(),
            },
        )
        .await
        .expect("open topic");
        let handbook_grant = seed_git_scope(
            store.as_ref(),
            store.as_ref(),
            opened.topic_id,
            "fake-git",
            REPO,
            "/docs/",
        )
        .await;
        seed_git_scope(
            store.as_ref(),
            store.as_ref(),
            opened.topic_id,
            "fake-git",
            "team/locked",
            "/",
        )
        .await;
        let stub = Arc::new(StubConnectorFetch::new(
            ConnectorsConfig::parse(CONFIG).expect("config"),
        ));
        stub.set_secret("fake-git-token", "tok-1");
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
            handbook_grant,
        };
        world.membership(OBSERVER, MembershipAction::Admit).await;
        world.script_guide(1);
        world
    }

    fn script_guide(&self, commit: u64) {
        self.stub
            .script_git(REPO, GUIDE, "branch:main", doc(commit, RAW));
    }

    fn command(&self) -> Uuid {
        id(0xC0DE_0000 + self.next_command.fetch_add(1, Ordering::SeqCst) as u128)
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

    /// Reads that reached the Git port.
    fn reads(&self) -> usize {
        self.stub.git_calls().len()
    }

    fn batches(&self) -> Vec<CommitBatch> {
        self.rec.batches.lock().clone()
    }

    fn preview_request(
        &self,
        connection: &str,
        repository: &str,
        path: &str,
        ref_kind: GitRefKindWire,
        reference: &str,
    ) -> GitDocumentPreviewRequestWire {
        GitDocumentPreviewRequestWire {
            topic_id: self.topic,
            connection: connection.into(),
            repository: repository.into(),
            path: path.into(),
            ref_kind,
            reference: reference.into(),
        }
    }

    async fn preview(
        &self,
        who: Principal,
        path: &str,
    ) -> Result<GitDocumentPreviewWire, WorkbenchError> {
        preview_git_document(
            &self.ports(),
            &who,
            self.preview_request("fake-git", REPO, path, GitRefKindWire::Branch, "main"),
        )
        .await
    }

    fn request(
        &self,
        command_id: Uuid,
        path: &str,
        title: &str,
        expectation: GitExpectationWire,
    ) -> GitDocumentRegisterWire {
        GitDocumentRegisterWire {
            topic_id: self.topic,
            command_id,
            connection: "fake-git".into(),
            repository: REPO.into(),
            path: path.into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
            title: title.into(),
            expectation,
        }
    }

    async fn register(
        &self,
        who: Principal,
        request: GitDocumentRegisterWire,
    ) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
        register_git_document(&self.ports(), &who, request).await
    }

    async fn import_again(
        &self,
        who: Principal,
        material: Uuid,
        version: u64,
    ) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
        import_online_material_again(
            &self.ports(),
            &who,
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

    fn material_events(&self) -> Vec<MaterialRegistered> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    fn revisions(&self) -> Vec<MaterialRevised> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::MaterialRevised(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    /// Nothing was read, written or authenticated.
    fn assert_untouched(&self, events: usize) {
        assert_eq!(self.reads(), 0, "no read reached the port");
        assert_eq!(self.stub.git_commit_hits(), 0);
        assert_eq!(self.stub.git_content_hits(), 0);
        assert!(self.stub.credential_reads().is_empty());
        assert!(self.batches().is_empty());
        assert_eq!(self.store.event_count(), events);
    }
}

#[tokio::test]
async fn sources_list_only_granted_repositories_with_their_prefixes_to_members() {
    let w = World::new().await;
    for who in [OWNER, OBSERVER] {
        let listed = git_sources(&w.ports(), &human(who), w.topic).await.unwrap();
        assert_eq!(
            listed,
            GitSourcesWire {
                sources: vec![GitSourceWire {
                    connection: "fake-git".into(),
                    label: "Fake Git host".into(),
                    repositories: vec![
                        GitRepositoryWire {
                            repository: "team/handbook".into(),
                            allowed_prefixes: vec!["/docs/".into()],
                        },
                        GitRepositoryWire {
                            repository: "team/locked".into(),
                            allowed_prefixes: vec!["/".into()],
                        },
                    ],
                }]
            }
        );
        let json = serde_json::to_string(&listed).unwrap();
        assert!(!contains_uuid(&json) && !json.contains("ungranted"));
    }
    assert_eq!(
        git_sources(&w.ports(), &human(OUTSIDER), w.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        git_sources(&w.ports(), &human(OWNER), id(12345)).await,
        Err(WorkbenchError::NotFound)
    );
    let anonymous = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: "not-a-uuid".into(),
        },
    };
    assert_eq!(
        git_sources(&w.ports(), &anonymous, w.topic).await,
        Err(WorkbenchError::NotFound)
    );
    // A revoked grant leaves the list.
    revoke(&w.store, w.topic, w.handbook_grant).await;
    let listed = git_sources(&w.ports(), &human(OWNER), w.topic)
        .await
        .unwrap();
    assert_eq!(listed.sources[0].repositories.len(), 1);
    assert_eq!(listed.sources[0].repositories[0].repository, "team/locked");
    // A deployment without Git connections lists nothing.
    let empty = StubConnectorFetch::new(ConnectorsConfig::empty());
    let ports = ConnectorPorts {
        fetch: &empty,
        ..w.ports()
    };
    assert!(git_sources(&ports, &human(OWNER), w.topic)
        .await
        .unwrap()
        .sources
        .is_empty());
    assert_eq!(w.reads(), 0);
}

#[tokio::test]
async fn preview_shows_the_pinned_commit_and_writes_nothing() {
    let w = World::new().await;
    let events = w.store.event_count();
    let preview = w.preview(human(OBSERVER), GUIDE).await.unwrap();
    assert_eq!(
        preview,
        GitDocumentPreviewWire::Fetched {
            repository: REPO.into(),
            path: GUIDE.into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
            tracked: true,
            commit: stub_git_id(1).as_str().into(),
            committed_at_micros: COMMITTED_AT,
            blob: stub_git_id(1001).as_str().into(),
            source: "Fake Git host".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: NOW_MS * 1000,
            sha256: sha256_hex(STORED),
            format: "Markdown".into(),
            size_bytes: RAW.len() as u64,
            chars: STORED.chars().count() as u64,
            body: STORED.into(),
        }
    );
    assert_eq!(w.stub.git_commit_hits(), 1);
    assert_eq!(w.stub.git_content_hits(), 1);
    assert_eq!(
        w.stub.git_calls()[0],
        GitCall {
            repository: REPO.into(),
            path: GUIDE.into(),
            at: "branch:main".into(),
            reached_contents: true,
        }
    );
    // The secret the connection needs was presented, never anything else.
    assert_eq!(
        w.stub.presented(),
        [(Presented::Accepted, Some("tok-1".to_owned()))]
    );
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
    let json = serde_json::to_string(&preview).unwrap();
    assert!(!json.contains("tok-1") && !contains_uuid(&json));
}

#[tokio::test]
async fn a_tag_and_a_commit_preview_untracked() {
    let w = World::new().await;
    w.stub.script_git(REPO, GUIDE, "tag:v1", doc(7, RAW));
    let pinned = stub_git_id(8);
    w.stub.script_git(
        REPO,
        GUIDE,
        &format!("commit:{}", pinned.as_str()),
        doc(8, RAW),
    );
    for (kind, reference, commit) in [
        (GitRefKindWire::Tag, "v1".to_owned(), 7),
        (GitRefKindWire::Commit, pinned.as_str().to_uppercase(), 8),
    ] {
        let GitDocumentPreviewWire::Fetched {
            ref_kind,
            reference: shown,
            tracked,
            commit: found,
            ..
        } = preview_git_document(
            &w.ports(),
            &human(OWNER),
            w.preview_request("fake-git", REPO, GUIDE, kind, &reference),
        )
        .await
        .unwrap()
        else {
            panic!("fetched preview");
        };
        assert_eq!(ref_kind, kind);
        assert!(!tracked);
        assert_eq!(found, stub_git_id(commit).as_str());
        // A commit is shown as the lowercase id the port was asked for.
        assert_eq!(shown, reference.to_ascii_lowercase());
    }
}

#[tokio::test]
async fn a_failed_read_previews_as_unconfirmed_with_its_reason() {
    let w = World::new().await;
    for (issue, reason) in [
        (
            ConnectorIssue::NotAFile,
            "The path is not a regular file (a directory, symbolic link or submodule)",
        ),
        (
            ConnectorIssue::LfsPointer,
            "The document is stored in Git LFS, which is not supported",
        ),
        (
            ConnectorIssue::TooLarge,
            "The document exceeds the size limit",
        ),
        (
            ConnectorIssue::NotFound,
            "The source has no document at this address",
        ),
        (ConnectorIssue::AccessDenied, "The source denied access"),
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
    ] {
        w.stub.script_git(REPO, GUIDE, "branch:main", failed(issue));
        assert_eq!(
            w.preview(human(OWNER), GUIDE).await.unwrap(),
            GitDocumentPreviewWire::Unconfirmed {
                repository: REPO.into(),
                path: GUIDE.into(),
                ref_kind: GitRefKindWire::Branch,
                reference: "main".into(),
                source: "Fake Git host".into(),
                boundary: "Connection-internal document".into(),
                collected_at_micros: NOW_MS * 1000,
                reason: reason.into(),
            }
        );
    }
    // A document that cannot be normalized is an unconfirmed preview too,
    // never an empty or partial one.
    for (bytes, reason) in [
        (
            &b"\xff\xfe\x00"[..],
            "The source sent a response that could not be read",
        ),
        (b"", "The source sent a response that could not be read"),
        (b"a\x00b", "The document is not plain text or Markdown"),
    ] {
        w.stub.script_git(REPO, GUIDE, "branch:main", doc(1, bytes));
        let GitDocumentPreviewWire::Unconfirmed { reason: shown, .. } =
            w.preview(human(OWNER), GUIDE).await.unwrap()
        else {
            panic!("unconfirmed preview");
        };
        assert_eq!(shown, reason);
    }
    let long = "é".repeat(200_001);
    w.stub
        .script_git(REPO, GUIDE, "branch:main", doc(1, long.as_bytes()));
    let GitDocumentPreviewWire::Unconfirmed { reason, .. } =
        w.preview(human(OWNER), GUIDE).await.unwrap()
    else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, "The document exceeds the size limit");
    assert!(w.batches().is_empty());
}

#[tokio::test]
async fn a_format_the_extension_does_not_name_is_unsupported_before_any_request() {
    let w = World::new().await;
    for path in ["docs/diagram.png", "docs/Makefile", "docs/notes.rst"] {
        let GitDocumentPreviewWire::Unconfirmed { reason, .. } =
            w.preview(human(OWNER), path).await.unwrap()
        else {
            panic!("unconfirmed preview");
        };
        assert_eq!(
            reason, "The document is not plain text or Markdown",
            "{path}"
        );
    }
    // Extensions are case-insensitive and `.txt` is plain text.
    w.stub
        .script_git(REPO, "docs/README.MD", "branch:main", doc(1, RAW));
    w.stub
        .script_git(REPO, "docs/a.txt", "branch:main", doc(1, b"plain\n"));
    let format = |preview: GitDocumentPreviewWire| match preview {
        GitDocumentPreviewWire::Fetched { format, .. } => format,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        format(w.preview(human(OWNER), "docs/README.MD").await.unwrap()),
        "Markdown"
    );
    assert_eq!(
        format(w.preview(human(OWNER), "docs/a.txt").await.unwrap()),
        "Plain text"
    );
    assert_eq!(w.reads(), 2, "only the two named formats were requested");
    // The server-observed reason may be recorded as an unconfirmed material.
    let before = w.store.event_count();
    let receipt = w
        .register(
            human(OWNER),
            w.request(
                w.command(),
                "docs/diagram.png",
                "Diagram",
                GitExpectationWire::Unconfirmed,
            ),
        )
        .await
        .unwrap();
    assert_eq!(w.store.event_count(), before + 1);
    assert_eq!(w.reads(), 2);
    let event = &w.material_events()[0];
    assert_eq!(event.material_id, receipt.material_id);
    assert_eq!(
        event.connector.as_ref().unwrap().issue,
        Some(ConnectorIssue::UnsupportedFormat)
    );
}

fn refusal_cases() -> Vec<(&'static str, &'static str, String)> {
    vec![
        ("fake-git", REPO, "secret/keys.md".into()),
        ("fake-git", REPO, "docs/../secret/keys.md".into()),
        ("fake-git", REPO, "docs/%2e%2e/secret/keys.md".into()),
        ("fake-git", REPO, "docs/%2E%2E/secret/keys.md".into()),
        ("fake-git", REPO, "docs/..%2fsecret/keys.md".into()),
        ("fake-git", REPO, "docs\\x.md".into()),
        ("fake-git", REPO, "/docs/guide.md".into()),
        ("fake-git", REPO, "docs/".into()),
        ("fake-git", REPO, "docs//guide.md".into()),
        ("fake-git", REPO, "docs/./guide.md".into()),
        ("fake-git", REPO, "docs/guide.md?ref=x".into()),
        ("fake-git", REPO, "docs/guide.md#top".into()),
        ("fake-git", REPO, "docs/gu:ide.md".into()),
        ("fake-git", REPO, "docs/gu ide.md".into()),
        ("fake-git", REPO, "docsX/a.md".into()),
        ("fake-git", REPO, "README.md".into()),
        ("fake-git", "outside/repo", GUIDE.into()),
        ("fake-git", "team/ungranted", GUIDE.into()),
        ("fake-git", "Team/Handbook", GUIDE.into()),
        ("fake-git", "team", GUIDE.into()),
        ("fake-git", "team/handbook/extra", GUIDE.into()),
        ("fake-git", "team/hand book", GUIDE.into()),
        ("fake-git", "../handbook", GUIDE.into()),
        ("fake-git", "team/locked ", "x.md".into()),
        ("missing", REPO, GUIDE.into()),
        ("FAKE-GIT", REPO, GUIDE.into()),
        // A web connection's id is not a Git source.
        ("fake-docs", REPO, GUIDE.into()),
    ]
}

#[tokio::test]
async fn every_bypass_is_the_one_refusal_with_no_read_no_credential_and_no_write() {
    let w = World::new().await;
    w.stub
        .script_git(REPO, "secret/keys.md", "branch:main", doc(1, b"# Secret\n"));
    let events = w.store.event_count();
    for (connection, repository, path) in refusal_cases() {
        let shown = preview_git_document(
            &w.ports(),
            &human(OWNER),
            w.preview_request(
                connection,
                repository,
                &path,
                GitRefKindWire::Branch,
                "main",
            ),
        )
        .await
        .unwrap_err();
        assert_eq!(
            shown,
            invalid(MessageCodeWire::GitNotAllowed),
            "preview {connection} {repository} {path:?}"
        );
        for expectation in [GitExpectationWire::Unconfirmed, fetched(1)] {
            let registered = w
                .register(
                    human(OWNER),
                    GitDocumentRegisterWire {
                        connection: connection.into(),
                        repository: repository.into(),
                        ..w.request(w.command(), &path, "Title", expectation)
                    },
                )
                .await
                .unwrap_err();
            assert_eq!(
                registered,
                invalid(MessageCodeWire::GitNotAllowed),
                "register {connection} {repository} {path:?}"
            );
            assert_eq!(registered, shown);
            assert_eq!(registered.to_string(), shown.to_string());
        }
    }
    w.assert_untouched(events);
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn a_grant_that_is_gone_or_never_given_is_the_same_refusal() {
    let w = World::new().await;
    let events = w.store.event_count();
    // Another topic's grant does not help this one.
    let other = handle_open_topic(
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &human(OWNER),
        OpenTopicRequest {
            command_id: id(0xC0DE_9999),
            title: "Other".into(),
            purpose: "Elsewhere".into(),
        },
    )
    .await
    .unwrap();
    seed_git_scope(
        w.store.as_ref(),
        w.store.as_ref(),
        other.topic_id,
        "fake-git",
        "team/ungranted",
        "/",
    )
    .await;
    let events = events.max(w.store.event_count());
    assert_eq!(
        preview_git_document(
            &w.ports(),
            &human(OWNER),
            w.preview_request(
                "fake-git",
                "team/ungranted",
                GUIDE,
                GitRefKindWire::Branch,
                "main"
            ),
        )
        .await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
    // A revoked grant refuses what it allowed.
    revoke(&w.store, w.topic, w.handbook_grant).await;
    let events = events.max(w.store.event_count());
    assert_eq!(
        w.preview(human(OWNER), GUIDE).await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(w.command(), GUIDE, "Title", fetched(1))
        )
        .await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
    w.assert_untouched(events);
}

#[tokio::test]
async fn a_port_refusal_is_the_policy_sentence_and_never_unconfirmed() {
    let w = World::new().await;
    w.stub
        .script_git(REPO, GUIDE, "branch:main", GitFetchOutcome::Refused);
    assert_eq!(
        w.preview(human(OWNER), GUIDE).await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
    for expectation in [GitExpectationWire::Unconfirmed, fetched(1)] {
        assert_eq!(
            w.register(
                human(OWNER),
                w.request(w.command(), GUIDE, "Title", expectation)
            )
            .await,
            Err(invalid(MessageCodeWire::GitNotAllowed))
        );
    }
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn nobody_outside_the_topic_triggers_a_read() {
    let w = World::new().await;
    let events = w.store.event_count();
    let anonymous = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: "not-a-uuid".into(),
        },
    };
    for who in [human(OUTSIDER), anonymous] {
        assert_eq!(
            w.preview(who.clone(), GUIDE).await,
            Err(WorkbenchError::NotFound)
        );
        // Even a refused target says `not found` to a non-member.
        assert_eq!(
            preview_git_document(
                &w.ports(),
                &who,
                w.preview_request(
                    "fake-git",
                    "outside/repo",
                    "secret/keys.md",
                    GitRefKindWire::Branch,
                    "main"
                ),
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            w.register(who, w.request(w.command(), GUIDE, "Title", fetched(1)))
                .await,
            Err(WorkbenchError::NotFound)
        );
    }
    // A missing topic is the same `not found`.
    assert_eq!(
        preview_git_document(
            &w.ports(),
            &human(OWNER),
            GitDocumentPreviewRequestWire {
                topic_id: id(777),
                ..w.preview_request("fake-git", REPO, GUIDE, GitRefKindWire::Branch, "main")
            }
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        w.register(
            human(OWNER),
            GitDocumentRegisterWire {
                topic_id: id(777),
                ..w.request(w.command(), GUIDE, "Title", fetched(1))
            }
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.reads(), 0);
    assert!(w.stub.credential_reads().is_empty());
    assert!(w.batches().is_empty());
    assert_eq!(w.store.event_count(), events);
    // A non-person is refused before any port call.
    let calls = w.port_calls();
    let service = Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: id(OWNER).to_string(),
        },
    };
    assert_eq!(
        w.preview(service.clone(), GUIDE).await,
        Err(invalid(MessageCodeWire::PersonRequired))
    );
    assert_eq!(
        w.register(
            service.clone(),
            w.request(w.command(), GUIDE, "Title", fetched(1))
        )
        .await,
        Err(invalid(MessageCodeWire::PersonRequired))
    );
    assert_eq!(
        git_sources(&w.ports(), &service, w.topic).await,
        Err(invalid(MessageCodeWire::PersonRequired))
    );
    assert_eq!(w.port_calls(), calls);
    assert_eq!(w.reads(), 0);
}

#[tokio::test]
async fn invalid_inputs_make_no_port_call() {
    let w = World::new().await;
    let long_path = format!("docs/{}", "a".repeat(1020));
    let cases: Vec<(&str, &str, String, GitRefKindWire, String, MessageCodeWire)> = vec![
        (
            "",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::GitSource,
            },
        ),
        (
            "fake-git",
            "",
            GUIDE.into(),
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::GitRepository,
            },
        ),
        (
            "fake-git",
            "  ",
            GUIDE.into(),
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::GitRepository,
            },
        ),
        (
            "fake-git",
            REPO,
            String::new(),
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::GitPath,
            },
        ),
        (
            "fake-git",
            REPO,
            "   ".into(),
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::GitPath,
            },
        ),
        (
            "fake-git",
            REPO,
            "docs/a\u{7}.md".into(),
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::GitPath,
            },
        ),
        (
            "fake-git",
            REPO,
            format!(" {GUIDE}\n"),
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::GitPath,
            },
        ),
        (
            "fake-git",
            REPO,
            long_path,
            GitRefKindWire::Branch,
            "main".into(),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::GitPath,
                limit: 1024,
            },
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            String::new(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::GitRef,
            },
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Tag,
            "  ".into(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::GitRef,
            },
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "ma\u{7}in".into(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::GitRef,
            },
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            " main\n".into(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::GitRef,
            },
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "a..b".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "a//b".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "/main".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "main/".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            ".hidden".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "main.".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "x.lock".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "feature/./guide".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Tag,
            "v1/.hidden/x".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "a/b.lock/c".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Tag,
            "a b".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Tag,
            "v1@{0}".into(),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Branch,
            "a".repeat(256),
            MessageCodeWire::GitRefNameInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Commit,
            "abc1234".into(),
            MessageCodeWire::GitRefCommitInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Commit,
            "main".into(),
            MessageCodeWire::GitRefCommitInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Commit,
            "g".repeat(40),
            MessageCodeWire::GitRefCommitInvalid,
        ),
        (
            "fake-git",
            REPO,
            GUIDE.into(),
            GitRefKindWire::Commit,
            "a".repeat(41),
            MessageCodeWire::GitRefCommitInvalid,
        ),
    ];
    for (connection, repository, path, kind, reference, sentence) in cases {
        assert_eq!(
            preview_git_document(
                &w.ports(),
                &human(OWNER),
                w.preview_request(connection, repository, &path, kind, &reference),
            )
            .await,
            Err(invalid(sentence)),
            "preview {connection} {repository} {path:?} {reference:?}"
        );
        assert_eq!(
            w.register(
                human(OWNER),
                GitDocumentRegisterWire {
                    connection: connection.into(),
                    repository: repository.into(),
                    ref_kind: kind,
                    reference: reference.clone(),
                    ..w.request(w.command(), &path, "Title", fetched(1))
                }
            )
            .await,
            Err(invalid(sentence)),
            "register {connection} {repository} {path:?} {reference:?}"
        );
    }
    // Titles and expectations that cannot be what a preview produced.
    let long_title = "t".repeat(201);
    for (title, sentence) in [
        (
            "",
            MessageCodeWire::Required {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
        (
            "   ",
            MessageCodeWire::Required {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
        (
            "a\u{7}b",
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
        (
            long_title.as_str(),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::MaterialTitle,
                limit: 200,
            },
        ),
    ] {
        assert_eq!(
            w.register(
                human(OWNER),
                w.request(w.command(), GUIDE, title, fetched(1))
            )
            .await,
            Err(invalid(sentence)),
            "{title:?}"
        );
    }
    for expectation in [
        GitExpectationWire::Fetched {
            sha256: "nothex".into(),
            commit: stub_git_id(1).as_str().into(),
        },
        GitExpectationWire::Fetched {
            sha256: sha256_hex(STORED),
            commit: "abc1234".into(),
        },
        GitExpectationWire::Fetched {
            sha256: sha256_hex(STORED),
            commit: String::new(),
        },
    ] {
        assert_eq!(
            w.register(
                human(OWNER),
                w.request(w.command(), GUIDE, "Title", expectation)
            )
            .await,
            Err(invalid(MessageCodeWire::GitPreviewFirst))
        );
    }
    assert_eq!(w.port_calls(), 0);
    assert_eq!(w.reads(), 0);
    assert!(w.stub.credential_reads().is_empty());
}

#[tokio::test]
async fn registering_records_one_event_six_contents_and_one_receipt() {
    let w = World::new().await;
    let request = w.request(w.command(), GUIDE, "  Guide doc  ", fetched(1));
    let events = w.store.event_count();
    let receipt = w.register(human(OWNER), request).await.unwrap();
    assert!(!receipt.cursor.is_empty());
    // Exactly one event and one atomic batch.
    assert_eq!(w.store.event_count(), events + 1);
    let batches = w.batches();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.content_writes.len(), 6);
    assert!(batch.attachment_writes.is_empty());
    assert!(batch.topic_guard.is_none());
    assert_eq!(
        batch.expected_versions,
        [
            ExpectedStreamVersion {
                stream_id: w.topic,
                version: w
                    .store
                    .workbench_snapshot(w.topic)
                    .await
                    .unwrap()
                    .unwrap()
                    .access
                    .facts
                    .version
            },
            ExpectedStreamVersion {
                stream_id: connector_scope_stream_id(w.topic),
                version: 2
            },
            ExpectedStreamVersion {
                stream_id: receipt.material_id,
                version: 0
            }
        ]
    );
    let event = &w.material_events()[0];
    assert_eq!(event.material_id, receipt.material_id);
    assert_eq!(event.topic_id, w.topic);
    assert_eq!(event.registered_by, id(OWNER));
    assert_eq!(event.audience, MaterialAudience::Registrant);
    assert!(event.attachment.is_none() && event.offline.is_none());
    assert_eq!(event.authored_at_micros, None);
    let text = |reference: &ContentRef| w.store.content(reference).unwrap();
    assert_eq!(text(&event.title), "Guide doc");
    assert_eq!(text(&event.body), STORED);
    assert_eq!(
        text(event.original_location.as_ref().unwrap()),
        "team/handbook:docs/guide.md"
    );
    assert_eq!(
        text(event.source_revision.as_ref().unwrap()),
        stub_git_id(1).as_str()
    );
    let connector = event.connector.as_ref().unwrap();
    assert_eq!(text(&connector.provider), "Fake Git host");
    assert_eq!(connector.kind, ConnectorKind::Git);
    assert_eq!(connector.connection, "fake-git");
    assert_eq!(connector.boundary, SourceBoundary::ConnectionInternal);
    assert_eq!(connector.collected_at_micros, NOW_MS * 1000);
    assert_eq!(connector.version, Some(ConnectorVersion::GitCommit));
    assert_eq!(connector.format, Some(OnlineFormat::Markdown));
    assert_eq!(connector.issue, None);
    assert_eq!(connector.revision, None);
    assert_eq!(connector.grant, Some(w.handbook_grant));
    // The digest is the SHA-256 of the stored text, computed independently.
    assert_eq!(
        connector.body_sha256.map(|digest| digest.to_string()),
        Some(sha256_hex(STORED))
    );
    let git = connector.git.as_ref().unwrap();
    let GitReference::Branch(name) = &git.reference else {
        panic!("a branch reference");
    };
    assert_eq!(text(name), "main");
    assert_eq!(
        git.pin,
        Some(GitPin {
            commit: stub_git_id(1),
            blob: stub_git_id(1001),
            committed_at_micros: COMMITTED_AT,
        })
    );
    // The stored event is canonical and carries the git key.
    assert!(serde_json::to_string(event).unwrap().contains("\"git\""));
    assert_eq!(
        w.store.events().last().unwrap().header.payload,
        canonicalize(&DomainEvent::MaterialRegistered(event.clone()))
    );
    // The registrant's S-05.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let material = view
        .materials
        .iter()
        .find(|material| material.material_id == receipt.material_id)
        .unwrap();
    assert_eq!(material.channel, "Git document");
    assert_eq!(material.audience, "Only me");
    assert_eq!(material.title, "Guide doc");
    assert_eq!(material.original_location, "team/handbook:docs/guide.md");
    assert_eq!(material.source_revision, stub_git_id(1).as_str());
    assert!(material.can_share && !material.can_revise && !material.unconfirmed);
    assert!(!material.excluded);
    let online = material.online.as_ref().unwrap();
    assert_eq!(online.source, "Fake Git host");
    assert_eq!(online.boundary, "Connection-internal document");
    assert_eq!(online.version_kind.as_deref(), Some("Git commit"));
    assert!(online.can_refresh, "a branch document is tracked");
    let shown = online.git.as_ref().unwrap();
    assert_eq!(shown.repository, "team/handbook");
    assert_eq!(shown.path, "docs/guide.md");
    assert_eq!(shown.ref_kind, GitRefKindWire::Branch);
    assert_eq!(shown.reference, "main");
    assert!(shown.tracked);
    assert_eq!(shown.commit.as_deref(), Some(stub_git_id(1).as_str()));
    assert_eq!(shown.blob.as_deref(), Some(stub_git_id(1001).as_str()));
    assert_eq!(shown.committed_at_micros, Some(COMMITTED_AT));
    let detail = w
        .workbench()
        .material(id(OWNER), w.topic, receipt.material_id, None)
        .await
        .unwrap();
    assert_eq!(detail.body, STORED);
    // No other member sees the material: not its title, repository, path,
    // commit or body; and S-05 carries no member id.
    let other = w.workbench().read(id(OBSERVER), w.topic).await.unwrap();
    assert!(other.materials.is_empty());
    let other_json = serde_json::to_string(&other).unwrap();
    for secret in [
        "Guide doc",
        "team/handbook",
        "docs/guide.md",
        "Second line",
        "Fake Git host",
        stub_git_id(1).as_str(),
    ] {
        assert!(!other_json.contains(secret), "{secret}");
    }
    assert!(!other_json.contains(&receipt.material_id.to_string()));
    assert_eq!(
        w.workbench()
            .material(id(OBSERVER), w.topic, receipt.material_id, None)
            .await,
        Err(WorkbenchError::NotFound)
    );
    // The receipt itself carries only the registrant's own material id.
    let receipt_json = serde_json::to_string(&receipt).unwrap();
    assert!(!receipt_json.contains(&id(OWNER).to_string()));
    assert!(!contains_uuid(
        &receipt_json.replace(&receipt.material_id.to_string(), "")
    ));
    // One preview-equivalent read pair, one credential read.
    assert_eq!(w.reads(), 1);
    assert_eq!(w.stub.credential_reads(), ["fake-git-token"]);
}

#[tokio::test]
async fn a_tag_and_a_commit_registration_record_their_reference() {
    let w = World::new().await;
    w.stub.script_git(REPO, GUIDE, "tag:v1", doc(7, RAW));
    let pinned = stub_git_id(8);
    w.stub.script_git(
        REPO,
        GUIDE,
        &format!("commit:{}", pinned.as_str()),
        doc(8, RAW),
    );
    let tag = GitDocumentRegisterWire {
        ref_kind: GitRefKindWire::Tag,
        reference: "v1".into(),
        ..w.request(w.command(), GUIDE, "Tagged", fetched(7))
    };
    let at_commit = GitDocumentRegisterWire {
        ref_kind: GitRefKindWire::Commit,
        reference: pinned.as_str().to_uppercase(),
        ..w.request(w.command(), GUIDE, "Pinned", fetched(8))
    };
    let tagged = w.register(human(OWNER), tag).await.unwrap();
    let pinned_receipt = w.register(human(OWNER), at_commit).await.unwrap();
    let batches = w.batches();
    assert_eq!(batches[0].content_writes.len(), 6, "a tag has a name");
    assert_eq!(
        batches[1].content_writes.len(),
        5,
        "a commit has no name content"
    );
    let events = w.material_events();
    let by = |material: Uuid| {
        events
            .iter()
            .find(|event| event.material_id == material)
            .unwrap()
            .connector
            .clone()
            .unwrap()
            .git
            .unwrap()
    };
    let GitReference::Tag(name) = by(tagged.material_id).reference else {
        panic!("a tag reference");
    };
    assert_eq!(w.store.content(&name).as_deref(), Some("v1"));
    assert_eq!(
        by(pinned_receipt.material_id).reference,
        GitReference::Commit(pinned)
    );
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    for (material, kind) in [
        (tagged.material_id, GitRefKindWire::Tag),
        (pinned_receipt.material_id, GitRefKindWire::Commit),
    ] {
        let shown = view
            .materials
            .iter()
            .find(|item| item.material_id == material)
            .unwrap()
            .online
            .as_ref()
            .unwrap()
            .git
            .clone()
            .unwrap();
        assert_eq!(shown.ref_kind, kind);
        assert!(!shown.tracked);
    }
}

#[tokio::test]
async fn a_replay_is_authorized_first_and_reads_nothing() {
    let w = World::new().await;
    let request = w.request(w.command(), GUIDE, "Guide doc", fetched(1));
    let first = w.register(human(OWNER), request.clone()).await.unwrap();
    assert_eq!(w.reads(), 1);
    let reads_of_secret = w.stub.credential_reads().len();
    let again = w.register(human(OWNER), request.clone()).await.unwrap();
    assert_eq!(again, first);
    assert_eq!(w.reads(), 1, "a replay does not read again");
    assert_eq!(w.stub.credential_reads().len(), reads_of_secret);
    assert_eq!(w.batches().len(), 1);
    assert_eq!(w.material_events().len(), 1);
    // Another request under the same key conflicts.
    for changed in [
        GitDocumentRegisterWire {
            title: "Other title".into(),
            ..request.clone()
        },
        GitDocumentRegisterWire {
            path: "docs/other.md".into(),
            ..request.clone()
        },
        GitDocumentRegisterWire {
            repository: "team/locked".into(),
            ..request.clone()
        },
        GitDocumentRegisterWire {
            connection: "fake-docs".into(),
            ..request.clone()
        },
        GitDocumentRegisterWire {
            ref_kind: GitRefKindWire::Tag,
            ..request.clone()
        },
        GitDocumentRegisterWire {
            reference: "dev".into(),
            ..request.clone()
        },
        GitDocumentRegisterWire {
            expectation: GitExpectationWire::Unconfirmed,
            ..request.clone()
        },
        GitDocumentRegisterWire {
            expectation: fetched(2),
            ..request.clone()
        },
        GitDocumentRegisterWire {
            expectation: GitExpectationWire::Fetched {
                sha256: sha256_hex("other"),
                commit: stub_git_id(1).as_str().into(),
            },
            ..request.clone()
        },
    ] {
        assert_eq!(
            w.register(human(OWNER), changed).await,
            Err(WorkbenchError::Conflict)
        );
    }
    assert_eq!(w.material_events().len(), 1);
    // A person who was never a member cannot replay.
    assert_eq!(
        w.register(human(OUTSIDER), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.reads(), 1);
}

#[tokio::test]
async fn a_replay_is_served_after_the_grant_is_revoked_and_a_removed_member_gets_not_found() {
    let w = World::new().await;
    let request = w.request(w.command(), GUIDE, "Mina's doc", fetched(1));
    let receipt = w.register(human(OBSERVER), request.clone()).await.unwrap();
    // The scope is not judged again for a replay.
    revoke(&w.store, w.topic, w.handbook_grant).await;
    assert_eq!(
        w.register(human(OBSERVER), request.clone()).await.unwrap(),
        receipt
    );
    assert_eq!(w.reads(), 1);
    w.membership(OBSERVER, MembershipAction::Remove).await;
    assert_eq!(
        w.register(human(OBSERVER), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(w.reads(), 1);
    // The same command id from the owner is a different command (and the
    // revoked grant refuses it).
    assert_eq!(
        w.register(human(OWNER), request).await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
}

#[tokio::test]
async fn a_moved_branch_or_a_changed_text_is_refused_with_the_preview_sentence() {
    let w = World::new().await;
    let GitDocumentPreviewWire::Fetched { sha256, commit, .. } =
        w.preview(human(OWNER), GUIDE).await.unwrap()
    else {
        panic!("fetched preview");
    };
    let previewed = GitExpectationWire::Fetched {
        sha256: sha256.clone(),
        commit,
    };
    let events = w.store.event_count();
    // The branch gained a commit and the document is the same: still changed.
    w.script_guide(2);
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(w.command(), GUIDE, "Title", previewed.clone())
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineChanged))
    );
    // The same commit with another text.
    w.stub
        .script_git(REPO, GUIDE, "branch:main", doc(1, b"# Changed\n"));
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(w.command(), GUIDE, "Title", previewed.clone())
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineChanged))
    );
    assert_eq!(w.store.event_count(), events);
    assert!(w.batches().is_empty());
    // A failed re-read says why and writes nothing.
    for (issue, named) in [
        (ConnectorIssue::NotFound, ConnectorIssueWire::NotFound),
        (ConnectorIssue::NotAFile, ConnectorIssueWire::NotAFile),
    ] {
        w.stub.script_git(REPO, GUIDE, "branch:main", failed(issue));
        assert_eq!(
            w.register(
                human(OWNER),
                w.request(w.command(), GUIDE, "Title", previewed.clone())
            )
            .await,
            Err(invalid(MessageCodeWire::OnlineRefetchFailed {
                issue: named
            }))
        );
    }
    assert!(w.batches().is_empty());
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn an_unconfirmed_registration_records_the_observed_reason_and_is_refused_when_fetchable() {
    let w = World::new().await;
    for (n, issue) in [
        ConnectorIssue::NotFound,
        ConnectorIssue::NotAFile,
        ConnectorIssue::LfsPointer,
        ConnectorIssue::TooLarge,
        ConnectorIssue::AccessDenied,
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("docs/case-{n}.md");
        w.stub.script_git(REPO, &path, "branch:main", failed(issue));
        let receipt = w
            .register(
                human(OWNER),
                w.request(
                    w.command(),
                    &path,
                    "Blocked",
                    GitExpectationWire::Unconfirmed,
                ),
            )
            .await
            .unwrap();
        let batch = w.batches().pop().unwrap();
        assert_eq!(batch.events.len(), 1);
        assert_eq!(
            batch.content_writes.len(),
            5,
            "title, empty body, name, location, provider"
        );
        let event = w
            .material_events()
            .into_iter()
            .find(|event| event.material_id == receipt.material_id)
            .unwrap();
        assert_eq!(w.store.content(&event.body).as_deref(), Some(""));
        assert!(event.source_revision.is_none());
        assert_eq!(event.audience, MaterialAudience::Registrant);
        let connector = event.connector.as_ref().unwrap();
        assert_eq!(connector.issue, Some(issue));
        assert!(connector.version.is_none() && connector.format.is_none());
        assert!(connector.body_sha256.is_none());
        assert_eq!(connector.git.as_ref().unwrap().pin, None);
        assert!(event.is_unconfirmed());
    }
    // S-05: unconfirmed with the reason, never offered as evidence.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    for material in &view.materials {
        assert!(material.unconfirmed && material.excluded);
        assert_eq!(material.channel, "Git document");
        let online = material.online.as_ref().unwrap();
        assert!(online.issue.is_some());
        assert!(online.version_kind.is_none() && online.sha256.is_none());
        let git = online.git.as_ref().unwrap();
        assert!(git.commit.is_none() && git.blob.is_none() && git.committed_at_micros.is_none());
    }
    // A commit reference has no name content: four writes.
    let pinned = stub_git_id(5);
    w.stub.script_git(
        REPO,
        "docs/commit.md",
        &format!("commit:{}", pinned.as_str()),
        failed(ConnectorIssue::NotFound),
    );
    w.register(
        human(OWNER),
        GitDocumentRegisterWire {
            ref_kind: GitRefKindWire::Commit,
            reference: pinned.as_str().into(),
            ..w.request(
                w.command(),
                "docs/commit.md",
                "At a commit",
                GitExpectationWire::Unconfirmed,
            )
        },
    )
    .await
    .unwrap();
    assert_eq!(w.batches().pop().unwrap().content_writes.len(), 4);
    // It is refused once the document can be fetched.
    let before = w.store.event_count();
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(
                w.command(),
                GUIDE,
                "Fetchable",
                GitExpectationWire::Unconfirmed
            )
        )
        .await,
        Err(invalid(MessageCodeWire::OnlineNowFetchable))
    );
    assert_eq!(w.store.event_count(), before);
}

#[tokio::test]
async fn the_member_removed_while_the_document_is_read_conflicts_and_writes_nothing() {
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
    let result = w
        .register(
            human(OBSERVER),
            w.request(w.command(), GUIDE, "Late", fetched(1)),
        )
        .await;
    assert_eq!(result, Err(WorkbenchError::Conflict));
    assert_eq!(
        w.store.event_count(),
        before + 1,
        "only the removal was written"
    );
    assert!(w.material_events().is_empty());
}

#[tokio::test]
async fn a_grant_revoked_while_the_document_is_read_conflicts_and_a_preview_is_refused() {
    let w = World::new().await;
    let store = w.store.clone();
    let topic = w.topic;
    let grant = w.handbook_grant;
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        Box::pin(async move { revoke(&store, topic, grant).await })
    }));
    let before = w.store.event_count();
    assert_eq!(
        w.register(
            human(OWNER),
            w.request(w.command(), GUIDE, "Late", fetched(1))
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        w.store.event_count(),
        before + 1,
        "only the revocation was written"
    );
    assert!(w.material_events().is_empty());
    // The preview judges again before it returns anything: the grant is
    // already gone, so it is refused before any read.
    assert_eq!(
        w.preview(human(OWNER), GUIDE).await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
}

#[tokio::test]
async fn a_grant_revoked_during_a_preview_read_returns_no_body() {
    let w = World::new().await;
    let store = w.store.clone();
    let topic = w.topic;
    let grant = w.handbook_grant;
    w.stub.on_fetch(Box::new(move || {
        let store = store.clone();
        Box::pin(async move { revoke(&store, topic, grant).await })
    }));
    let result = w.preview(human(OWNER), GUIDE).await;
    assert_eq!(result, Err(invalid(MessageCodeWire::GitNotAllowed)));
    assert!(!format!("{result:?}").contains("Second line"));
    assert_eq!(w.reads(), 1);
}

#[tokio::test]
async fn credentials_are_presented_rotated_once_and_never_echoed() {
    // A missing secret file: no request, a recordable reason.
    let w = World::new().await;
    w.stub.remove_secret("fake-git-token");
    let GitDocumentPreviewWire::Unconfirmed { reason, .. } =
        w.preview(human(OWNER), GUIDE).await.unwrap()
    else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, ConnectorIssue::CredentialsMissing.describe());
    assert_eq!(w.reads(), 0);

    // A denied token is read once more; an unchanged value stays denied.
    let w = World::new().await;
    w.stub.accept_only(&["other"]);
    let GitDocumentPreviewWire::Unconfirmed { reason, .. } =
        w.preview(human(OWNER), GUIDE).await.unwrap()
    else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, ConnectorIssue::AccessDenied.describe());
    assert_eq!(w.reads(), 1);
    assert_eq!(w.stub.credential_reads().len(), 2);

    // A token the operator rotated meanwhile is tried once more.
    let w = World::new().await;
    w.stub.accept_only(&["tok-2"]);
    let stub = w.stub.clone();
    w.stub.on_fetch(Box::new(move || {
        let stub = stub.clone();
        Box::pin(async move { stub.set_secret("fake-git-token", "tok-2") })
    }));
    assert!(matches!(
        w.preview(human(OWNER), GUIDE).await.unwrap(),
        GitDocumentPreviewWire::Fetched { .. }
    ));
    assert_eq!(w.reads(), 2);
    assert_eq!(
        w.stub.presented(),
        [
            (Presented::Rejected, Some("tok-1".to_owned())),
            (Presented::Accepted, Some("tok-2".to_owned()))
        ]
    );
    // The retry's response is judged against the earlier value as well as
    // the new one.
    assert_eq!(
        w.stub.git_forbidden(),
        [
            vec!["tok-1".to_owned()],
            vec!["tok-1".to_owned(), "tok-2".to_owned()]
        ]
    );

    // A host that echoes the credential back sends no document.
    let w = World::new().await;
    w.stub.echo_secret(true);
    let GitDocumentPreviewWire::Unconfirmed { reason, .. } =
        w.preview(human(OWNER), GUIDE).await.unwrap()
    else {
        panic!("unconfirmed preview");
    };
    assert_eq!(reason, ConnectorIssue::InvalidResponse.describe());
    assert!(!reason.contains("tok-1"));
}

#[tokio::test]
async fn a_credential_inside_the_members_own_target_is_refused_before_any_request() {
    let w = World::new().await;
    w.stub.set_secret("fake-git-token", "docs");
    assert_eq!(
        w.preview(human(OWNER), GUIDE).await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
    assert_eq!(w.reads(), 0);
}

#[tokio::test]
async fn import_again_revises_an_unconfirmed_git_material_pinning_the_head_now() {
    let w = World::new().await;
    w.stub
        .script_git(REPO, LATER, "branch:main", failed(ConnectorIssue::NotFound));
    let receipt = w
        .register(
            human(OWNER),
            w.request(w.command(), LATER, "Later", GitExpectationWire::Unconfirmed),
        )
        .await
        .unwrap();
    let registered = w.material_events().remove(0);
    let original = registered.connector.clone().unwrap().git.unwrap();
    let events = w.store.event_count();
    // Still unavailable, or not a file: a closed reason and no write.
    for issue in [ConnectorIssue::NotFound, ConnectorIssue::NotAFile] {
        w.stub.script_git(REPO, LATER, "branch:main", failed(issue));
        let answer = w
            .import_again(human(OWNER), receipt.material_id, 1)
            .await
            .unwrap();
        assert_eq!(answer.outcome, ImportOnlineOutcomeWire::Unconfirmed);
        assert_eq!(answer.reason.as_deref(), Some(issue.describe()));
        assert_eq!(answer.version, None);
        assert_eq!(w.store.event_count(), events);
    }
    // It appears, at the branch's head now.
    w.stub.script_git(REPO, LATER, "branch:main", doc(9, RAW));
    let batches = w.batches().len();
    let answer = w
        .import_again(human(OWNER), receipt.material_id, 1)
        .await
        .unwrap();
    assert_eq!(answer.outcome, ImportOnlineOutcomeWire::Imported);
    assert_eq!(answer.version, Some(2));
    assert!(answer.cursor.is_some());
    assert_eq!(w.store.event_count(), events + 1);
    let revisions = w.revisions();
    assert_eq!(revisions.len(), 1);
    let revised = &revisions[0];
    assert_eq!(revised.version, 2);
    assert_eq!(w.store.content(&revised.body).as_deref(), Some(STORED));
    let connector = revised.connector.as_ref().unwrap();
    assert_eq!(connector.kind, ConnectorKind::Git);
    assert_eq!(connector.issue, None);
    assert_eq!(connector.version, Some(ConnectorVersion::GitCommit));
    assert_eq!(connector.grant, Some(w.handbook_grant));
    assert_eq!(
        connector.body_sha256.map(|digest| digest.to_string()),
        Some(sha256_hex(STORED))
    );
    assert_eq!(
        w.store
            .content(connector.revision.as_ref().unwrap())
            .as_deref(),
        Some(stub_git_id(9).as_str())
    );
    let git = connector.git.as_ref().unwrap();
    assert_eq!(git.reference, original.reference, "the same stored name");
    assert_eq!(git.pin.as_ref().unwrap().commit, stub_git_id(9));
    assert_eq!(git.pin.as_ref().unwrap().blob, stub_git_id(1009));
    assert_eq!(w.batches().len(), batches + 1);
    // S-05 now shows a confirmed Git document at the new commit.
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let material = view
        .materials
        .iter()
        .find(|item| item.material_id == receipt.material_id)
        .unwrap();
    assert!(!material.unconfirmed);
    assert_eq!(material.source_revision, stub_git_id(9).as_str());
    let shown = material.online.as_ref().unwrap().git.as_ref().unwrap();
    assert_eq!(shown.commit.as_deref(), Some(stub_git_id(9).as_str()));
    // A material that is no longer unconfirmed is not imported again.
    assert_eq!(
        w.import_again(human(OWNER), receipt.material_id, 2).await,
        Err(invalid(MessageCodeWire::OnlineNotUnconfirmed))
    );
}

/// Appends one revision of `material` (now at version 1) straight through the
/// commit port, as a stored history would hold it.
async fn store_revision(w: &World, event: MaterialRevised) {
    let material = event.material_id;
    let content_writes = [(&event.body, "revised"), (&event.reason, "because")]
        .into_iter()
        .map(|(reference, body)| ContentWrite {
            reference: reference.clone(),
            body: body.into(),
        })
        .collect();
    let event = DomainEvent::MaterialRevised(event);
    w.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: 1,
            }],
            events: vec![RecordedDomainEvent {
                header: ideapot_kernel::hashchain::EventHeader {
                    schema_version: 1,
                    event_id: w.ids.next_event_id(),
                    causation_id: id(0xdead),
                    correlation_id: id(0xdead),
                    actor: human(OWNER).actor,
                    recorded_at: 1,
                    stream_id: material,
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
                    scope_marker: material.to_string(),
                    key: w.ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("fixture revision");
}

#[tokio::test]
async fn a_stored_revision_that_changes_the_reference_makes_the_material_unavailable() {
    for (changed, readable) in [(false, true), (true, false)] {
        let w = World::new().await;
        let receipt = w
            .register(
                human(OWNER),
                w.request(w.command(), GUIDE, "Guide", fetched(1)),
            )
            .await
            .unwrap();
        let event = w.material_events().remove(0);
        let mut next = event.connector.clone().unwrap();
        // A stored revision is a fetched document's source with its own
        // marker; the first version keeps its marker on the event.
        next.revision = event.source_revision.clone();
        if changed {
            let git = next.git.as_mut().unwrap();
            let GitReference::Branch(name) = git.reference.clone() else {
                panic!("a branch registration");
            };
            git.reference = GitReference::Tag(name);
        }
        store_revision(
            &w,
            MaterialRevised {
                schema_version: 1,
                material_id: receipt.material_id,
                topic_id: w.topic,
                version: 2,
                body: ContentRef {
                    content_id: id(0x7001),
                    version: 1,
                },
                reason: ContentRef {
                    content_id: id(0x7002),
                    version: 1,
                },
                revised_by: id(OWNER),
                attachment: None,
                connector: Some(next),
            },
        )
        .await;
        let read = w.workbench().read(id(OWNER), w.topic).await;
        if readable {
            assert_eq!(read.unwrap().materials[0].version, 2);
        } else {
            assert_eq!(read.map(|_| ()), Err(WorkbenchError::Unavailable));
            assert_eq!(
                w.import_again(human(OWNER), receipt.material_id, 2).await,
                Err(WorkbenchError::Unavailable)
            );
        }
    }
}

#[tokio::test]
async fn import_again_judges_the_scope_the_connection_and_the_stored_location_first() {
    let w = World::new().await;
    w.stub
        .script_git(REPO, LATER, "branch:main", failed(ConnectorIssue::NotFound));
    let receipt = w
        .register(
            human(OWNER),
            w.request(w.command(), LATER, "Later", GitExpectationWire::Unconfirmed),
        )
        .await
        .unwrap();
    w.stub.script_git(REPO, LATER, "branch:main", doc(9, RAW));
    let reads = w.reads();
    // A connection gone from the configuration is a closed reason, no read.
    let none = StubConnectorFetch::new(ConnectorsConfig::empty());
    let ports = ConnectorPorts {
        fetch: &none,
        ..w.ports()
    };
    let gone = import_online_material_again(
        &ports,
        &human(OWNER),
        ImportOnlineMaterialAgainRequestWire {
            topic_id: w.topic,
            command_id: w.command(),
            material_id: receipt.material_id,
            expected_version: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(gone.outcome, ImportOnlineOutcomeWire::Unconfirmed);
    assert_eq!(
        gone.reason.as_deref(),
        Some(ConnectorIssue::ConnectionNotConfigured.describe())
    );
    // A repository the operator no longer lists is the one refusal.
    let narrowed = StubConnectorFetch::new(
        ConnectorsConfig::parse(
            &CONFIG.replace(r#""team/handbook", "team/locked""#, r#""team/locked""#),
        )
        .unwrap(),
    );
    let ports = ConnectorPorts {
        fetch: &narrowed,
        ..w.ports()
    };
    assert_eq!(
        import_online_material_again(
            &ports,
            &human(OWNER),
            ImportOnlineMaterialAgainRequestWire {
                topic_id: w.topic,
                command_id: w.command(),
                material_id: receipt.material_id,
                expected_version: 1,
            },
        )
        .await,
        Err(invalid(MessageCodeWire::GitNotAllowed))
    );
    assert_eq!(w.reads(), reads);
    assert_eq!(narrowed.git_calls().len(), 0);
    // A stale version is a conflict, a stranger finds nothing.
    assert_eq!(
        w.import_again(human(OWNER), receipt.material_id, 5).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        w.import_again(human(OBSERVER), receipt.material_id, 1)
            .await,
        Err(invalid(MessageCodeWire::OnlineMaterialUnavailable))
    );
    // A revoked grant ends it: no read, no write.
    revoke(&w.store, w.topic, w.handbook_grant).await;
    let events = w.store.event_count();
    assert_eq!(
        w.import_again(human(OWNER), receipt.material_id, 1).await,
        Err(invalid(MessageCodeWire::OnlineScopeRevoked))
    );
    assert_eq!(w.reads(), reads);
    assert_eq!(w.store.event_count(), events);
    assert!(w.revisions().is_empty());
}

#[tokio::test]
async fn a_git_material_is_registrant_only_and_unconfirmed_ones_are_never_shareable_evidence() {
    let w = World::new().await;
    let confirmed = w
        .register(
            human(OWNER),
            w.request(w.command(), GUIDE, "Guide", fetched(1)),
        )
        .await
        .unwrap();
    w.stub
        .script_git(REPO, LATER, "branch:main", failed(ConnectorIssue::NotFound));
    let unconfirmed = w
        .register(
            human(OWNER),
            w.request(w.command(), LATER, "Later", GitExpectationWire::Unconfirmed),
        )
        .await
        .unwrap();
    for event in w.material_events() {
        assert_eq!(event.audience, MaterialAudience::Registrant);
    }
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let find = |material: Uuid| {
        view.materials
            .iter()
            .find(|item| item.material_id == material)
            .unwrap()
    };
    assert!(find(confirmed.material_id).can_share);
    assert!(!find(confirmed.material_id).unconfirmed);
    assert!(find(unconfirmed.material_id).unconfirmed);
    assert!(find(unconfirmed.material_id).excluded);
    // Revoking the grant marks the confirmed copy and stops new evidence.
    revoke(&w.store, w.topic, w.handbook_grant).await;
    let view = w.workbench().read(id(OWNER), w.topic).await.unwrap();
    let online = view
        .materials
        .iter()
        .find(|item| item.material_id == confirmed.material_id)
        .unwrap()
        .online
        .as_ref()
        .unwrap();
    assert!(online.scope_revoked && !online.can_refresh);
}
