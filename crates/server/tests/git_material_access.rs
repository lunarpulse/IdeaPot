// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Git documents as members read them through the server functions: the exact
//! key sets of the sources, the two previews, the receipt and the
//! registrant's `MaterialWire.online.git` against a recipient's read of the
//! same shared material, the one `not found` for anyone outside the topic,
//! the one refusal for every path that leaves the allowed sources, and that
//! no identifier or secret rides along.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    adopt_online_material_version,
    connectors_config::ConnectorsConfig,
    git_sources, handle_membership, handle_open_topic, handle_share_items,
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    preview_git_document, refresh_online_material, register_git_document,
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        connector_stub::{open_admission, seed_git_scope, stub_git_id, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys},
        render_stub::StubContentRenderPort,
    },
    ConnectorIssue, ConnectorPorts, GitDocument, GitFetchOutcome, GitTrackOutcome, GitTracked,
    LedgerReaderPort, MembershipAction, MembershipRequest, OpenTopicRequest, PortError, Principal,
    RecordedDomainEvent, ReviewedAtSource, ShareItemsPorts, SharingService,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    workbench::{read_topic_workbench, read_workbench_material},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    connector::{
        AdoptOnlineVersionRequestWire, GitDocumentPreviewRequestWire, GitDocumentRegisterWire,
        GitExpectationWire, GitRefKindWire, RefreshOnlineMaterialRequestWire,
        RefreshOnlineOutcomeWire,
    },
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
};
use std::sync::Arc;
use support::refusal::refusal;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
    "api_base": "http://git.connector-fake.test:8092/api/v3",
    "repositories": ["team/handbook", "team/ungranted"], "auth": { "scheme": "none" } } ] }"#;
const REPO: &str = "team/handbook";
const GUIDE: &str = "docs/guide.md";
const RAW: &str = "# Guide\r\nSECRET-BODY-LINE\r\n";
const STORED: &str = "# Guide\nSECRET-BODY-LINE\n";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn sha(text: &str) -> String {
    ideapot_application::ContentDigest::of(text.as_bytes()).to_string()
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("wire DTO")
}

fn sorted(mut names: Vec<&str>) -> Vec<String> {
    names.sort_unstable();
    names.into_iter().map(str::to_owned).collect()
}

fn document(commit: u64) -> GitFetchOutcome {
    GitFetchOutcome::Fetched(GitDocument {
        commit: stub_git_id(commit),
        blob: stub_git_id(commit + 1000),
        committed_at_micros: 1_699_999_000_000_000,
        bytes: RAW.as_bytes().to_vec(),
    })
}

/// The ledger the commits went to, so the scope stream the service reads is
/// the one the grants were recorded in.
struct StoreLedger(Arc<MemoryCommitPort>);

#[async_trait]
impl LedgerReaderPort for StoreLedger {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.0.load_events(stream_id).await
    }
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.0.load_events_from(stream_id, after_version).await
    }
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        self.0.load_events_after_global(after_cursor, scope).await
    }
}

#[tokio::test]
async fn a_git_document_is_the_registrants_and_every_outsider_and_bypass_gets_one_answer() {
    let owner = Uuid::from_u128(80);
    let observer = Uuid::from_u128(81);
    let outsider = Uuid::from_u128(89);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(observer, "jimin");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Git topic".into(),
            purpose: "Read the handbook".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        MembershipRequest {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            member_id: observer,
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("member");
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
    let (writer, _) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(StoreLedger(store.clone())),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(10_000, 100_000)),
        clock_port: clock.clone(),
        identity: Box::new(RequestIdentity),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(store.clone()),
        topic_content: Some(store.clone()),
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: Some(store.clone()),
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });
    let command_ids = FakeId::new(500_000, 5_000);
    let admission = open_admission();
    let ports = || ConnectorPorts {
        commit: store.as_ref(),
        reads: store.as_ref(),
        access: store.as_ref(),
        fetch: stub.as_ref(),
        ids: &command_ids,
        content: store.as_ref(),
        ledger: store.as_ref(),
        admission: &admission,
        clock: clock.as_ref(),
    };
    stub.script_git(REPO, GUIDE, "branch:main", document(1));
    stub.script_git(
        REPO,
        "docs/gone.md",
        "branch:main",
        GitFetchOutcome::Failed(ConnectorIssue::NotAFile),
    );
    let preview_request = |path: &str| GitDocumentPreviewRequestWire {
        topic_id: topic,
        connection: "fake-git".into(),
        repository: REPO.into(),
        path: path.into(),
        ref_kind: GitRefKindWire::Branch,
        reference: "main".into(),
    };

    // The sources: their exact keys and no identifier.
    let sources = git_sources(&ports(), &actor(observer), topic)
        .await
        .expect("sources");
    assert_eq!(keys(&json(&sources)), ["sources"]);
    assert_eq!(
        keys(&json(&sources.sources[0])),
        sorted(vec!["connection", "label", "repositories"])
    );
    assert_eq!(
        keys(&json(&sources.sources[0].repositories[0])),
        sorted(vec!["repository", "allowed_prefixes"])
    );
    assert_eq!(sources.sources[0].repositories.len(), 1);
    assert!(!contains_uuid(&json(&sources)) && !json(&sources).contains("ungranted"));

    // The two previews: their exact keys.
    let fetched = preview_git_document(&ports(), &actor(observer), preview_request(GUIDE))
        .await
        .expect("preview");
    assert_eq!(
        keys(&json(&fetched)),
        sorted(vec![
            "outcome",
            "repository",
            "path",
            "ref_kind",
            "reference",
            "tracked",
            "commit",
            "committed_at_micros",
            "blob",
            "source",
            "boundary",
            "collected_at_micros",
            "sha256",
            "format",
            "size_bytes",
            "chars",
            "body",
        ])
    );
    assert!(!contains_uuid(&json(&fetched)));
    let unconfirmed =
        preview_git_document(&ports(), &actor(observer), preview_request("docs/gone.md"))
            .await
            .expect("unconfirmed preview");
    assert_eq!(
        keys(&json(&unconfirmed)),
        sorted(vec![
            "outcome",
            "repository",
            "path",
            "ref_kind",
            "reference",
            "source",
            "boundary",
            "collected_at_micros",
            "reason",
        ])
    );
    assert!(!contains_uuid(&json(&unconfirmed)));

    // Everyone outside the topic gets `not found` and no read happens; so
    // does a missing topic.
    let reads = stub.git_calls().len();
    let events = store.event_count();
    let register = |who: Uuid, path: &str, repository: &str, expectation| {
        let request = GitDocumentRegisterWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            connection: "fake-git".into(),
            repository: repository.into(),
            path: path.into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
            title: "Guide".into(),
            expectation,
        };
        let ports = ports();
        async move { register_git_document(&ports, &actor(who), request).await }
    };
    let previewed = GitExpectationWire::Fetched {
        sha256: sha(STORED),
        commit: stub_git_id(1).as_str().into(),
    };
    assert_eq!(
        git_sources(&ports(), &actor(outsider), topic)
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(
        preview_git_document(
            &ports(),
            &actor(outsider),
            preview_request("secret/keys.md")
        )
        .await
        .unwrap_err()
        .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(
        register(outsider, GUIDE, REPO, previewed.clone())
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(
        git_sources(&ports(), &actor(owner), Uuid::from_u128(12345))
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );

    // Every path out of the allowed sources is the one sentence, for a
    // member, whether or not the target exists.
    let bypasses = [
        ("secret/keys.md", REPO),
        ("docs/../secret/keys.md", REPO),
        ("docs/%2e%2e/secret/keys.md", REPO),
        ("docs\\x.md", REPO),
        ("/docs/guide.md", REPO),
        ("docsX/a.md", REPO),
        ("docs/guide.md", "team/ungranted"),
        ("docs/guide.md", "outside/repo"),
        ("docs/guide.md", "Team/Handbook"),
    ];
    for (path, repository) in bypasses {
        let preview = preview_git_document(
            &ports(),
            &actor(owner),
            GitDocumentPreviewRequestWire {
                repository: repository.into(),
                ..preview_request(path)
            },
        )
        .await
        .unwrap_err()
        .to_string();
        let registered = register(owner, path, repository, previewed.clone())
            .await
            .unwrap_err()
            .to_string();
        assert_eq!(
            preview,
            ideapot_wire::refusal_token(MessageCodeWire::GitNotAllowed),
            "{path} {repository}"
        );
        assert_eq!(
            registered,
            ideapot_wire::refusal_token(MessageCodeWire::GitNotAllowed),
            "{path} {repository}"
        );
    }
    assert_eq!(stub.git_calls().len(), reads, "no bypass reached the port");
    assert_eq!(store.event_count(), events);

    // Unknown fields are refused by the wire types.
    assert!(serde_json::from_str::<GitDocumentPreviewRequestWire>(&format!(
        r#"{{"topic_id":"{topic}","connection":"fake-git","repository":"{REPO}","path":"{GUIDE}","ref_kind":"branch","reference":"main","member":"x"}}"#
    ))
    .is_err());
    assert!(serde_json::from_str::<GitDocumentRegisterWire>(&format!(
        r#"{{"topic_id":"{topic}","command_id":"{topic}","connection":"fake-git","repository":"{REPO}","path":"{GUIDE}","ref_kind":"branch","reference":"main","title":"t","expectation":{{"kind":"unconfirmed"}},"audience":"all"}}"#
    ))
    .is_err());

    // The registration: the receipt's keys, then who reads what.
    let receipt = register(owner, GUIDE, REPO, previewed)
        .await
        .expect("registered");
    assert_eq!(keys(&json(&receipt)), sorted(vec!["material_id", "cursor"]));
    assert!(!contains_uuid(
        &json(&receipt).replace(&receipt.material_id.to_string(), "")
    ));
    let material = receipt.material_id;
    let read_as = |who: Uuid| async move {
        with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
            .await
            .expect("read")
    };
    let owners = read_as(owner).await;
    let row = owners
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .expect("registrant's row");
    let online = row.online.as_ref().expect("online");
    assert_eq!(
        keys(&json(online)),
        sorted(vec![
            "source",
            "boundary",
            "collected_at_micros",
            "version_kind",
            "sha256",
            "issue",
            "can_import_again",
            "scope_revoked",
            "can_refresh",
            "git",
        ])
    );
    assert_eq!(
        keys(&json(online.git.as_ref().expect("git"))),
        sorted(vec![
            "repository",
            "path",
            "ref_kind",
            "reference",
            "tracked",
            "commit",
            "committed_at_micros",
            "blob",
            "reviewed_at_source",
        ])
    );
    assert!(online.can_refresh, "a branch document is tracked");
    assert!(!contains_uuid(&json(online)));
    let detail = with_request_principal(
        Some(actor(owner)),
        read_workbench_material(topic.to_string(), material.to_string(), None),
    )
    .await
    .expect("registrant detail");
    assert_eq!(keys(&json(&detail)), sorted(vec!["material", "body"]));
    assert_eq!(detail.body, STORED);

    // Another member's workbench holds nothing of it.
    let others = read_as(observer).await;
    assert!(others.materials.is_empty());
    let other_json = json(&others);
    for hidden in [
        "SECRET-BODY-LINE",
        "team/handbook",
        "docs/guide.md",
        "Fake Git host",
        stub_git_id(1).as_str(),
    ] {
        assert!(!other_json.contains(hidden), "{hidden}");
    }
    assert!(!other_json.contains(&material.to_string()));
    assert_eq!(
        with_request_principal(
            Some(actor(observer)),
            read_workbench_material(topic.to_string(), material.to_string(), None),
        )
        .await
        .unwrap_err()
        .to_string(),
        refusal(MessageCodeWire::NotFound)
    );

    // Shared with the observer, who then reads the stored copy without the
    // Git source.
    let request = SharingPreviewRequestWire {
        topic_id: topic,
        items: vec![ShareSelectionWire::Material {
            material_id: material,
        }],
        recipients: vec![observer],
    };
    let preview = SharingService::new(store.clone(), store.clone(), store.clone())
        .preview(owner, request.clone())
        .await
        .expect("share preview");
    handle_share_items(
        ShareItemsPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            sessions: store.clone(),
            content: store.clone(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        ShareItemsWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            items: request.items,
            recipients: request.recipients,
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("share");
    let theirs = read_as(observer).await;
    let row = theirs
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .expect("shared with the recipient");
    let online = row.online.as_ref().expect("online");
    assert_eq!(
        keys(&json(online)),
        sorted(vec![
            "source",
            "boundary",
            "collected_at_micros",
            "version_kind",
            "sha256",
            "issue",
            "can_import_again",
            "scope_revoked",
            "can_refresh",
        ])
    );
    assert!(online.git.is_none() && !online.can_refresh);
    // The stored copy carries its location to the people it was shared with,
    // but never the Git source block or the ref, which stay the registrant's.
    let shared = json(&theirs);
    assert!(!shared.contains("\"git\""), "{shared}");

    // A document registered on a branch is refreshed through one tracking
    // read; the same text is up to date and writes nothing. Adoption keeps the
    // share rule of every revision.
    stub.script_git_track(
        REPO,
        GUIDE,
        "main",
        GitTrackOutcome::Tracked(GitTracked {
            head: stub_git_id(1),
            latest: GitDocument {
                commit: stub_git_id(1),
                blob: stub_git_id(1001),
                committed_at_micros: 1_699_999_000_000_000,
                bytes: RAW.as_bytes().to_vec(),
            },
            reviewed: ReviewedAtSource::Reachable,
        }),
    );
    let tracks = stub.git_track_calls().len();
    let events = store.event_count();
    let refreshed = refresh_online_material(
        &ports(),
        &actor(owner),
        RefreshOnlineMaterialRequestWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            material_id: material,
            expected_version: 1,
        },
    )
    .await
    .expect("refresh");
    assert_eq!(refreshed.outcome, RefreshOnlineOutcomeWire::UpToDate);
    assert_eq!(stub.git_track_calls().len(), tracks + 1);
    assert_eq!(store.event_count(), events);
    assert_eq!(
        adopt_online_material_version(
            &ports(),
            &actor(owner),
            AdoptOnlineVersionRequestWire {
                topic_id: topic,
                command_id: Uuid::now_v7(),
                material_id: material,
                expected_version: 1,
                sha256: sha(STORED),
            },
        )
        .await
        .unwrap_err()
        .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::StopSharingFirst)
    );
    assert_eq!(stub.git_track_calls().len(), tracks + 1);
    assert_eq!(store.event_count(), events);
}
