// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Who may read the difference between an online document's versions and what
//! it carries: the exact key sets (a Git side names its commit, a web side
//! does not), the rows as the only place the texts appear, the registrant's
//! sentence for a recipient of a share, the one `not found` for everyone
//! outside the topic, and that no identifier, address or secret rides along.
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_share_items,
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    refresh_online_material, register_git_document, register_online_material,
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        connector_stub::{
            open_admission, seed_connector_scope, seed_git_scope, stub_git_id, StubConnectorFetch,
        },
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys},
        render_stub::StubContentRenderPort,
    },
    ConnectorFetchPort, ConnectorPorts, FetchedBody, GitDocument, GitFetchOutcome, GitTrackOutcome,
    GitTracked, LedgerReaderPort, MembershipAction, MembershipRequest, OnlineFormat,
    OpenTopicRequest, PortError, Principal, RecordedDomainEvent, ReviewedAtSource, ShareItemsPorts,
    SharingService, WebFetchOutcome,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    online_material::online_version_diff,
};
use ideapot_wire::{
    connector::{
        GitDocumentRegisterWire, GitExpectationWire, GitRefKindWire, OnlineExpectationWire,
        OnlineMaterialRegisterWire, OnlineVersionDiffRequestWire, RefreshOnlineMaterialRequestWire,
        RefreshOnlineOutcomeWire, ONLINE_COMPARE_NOT_REGISTRANT, ONLINE_COMPARE_NO_NEWER,
    },
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
};
use std::sync::Arc;

const CONFIG: &str = r#"{ "version": 3, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] },
  { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
    "api_base": "http://git.connector-fake.test:8092/api/v3",
    "repositories": ["team/handbook"], "auth": { "scheme": "none" } } ] }"#;
const DOC: &str = "http://connector-fake:8090/docs/plan.md";
const REPO: &str = "team/handbook";
const GUIDE: &str = "docs/guide.md";
const OLD: &str = "# Plan\nREVIEWED-LINE\nshared\n";
const NEW: &str = "# Plan\nNEWER-LINE <b>raw</b>\nshared\n";
const COMMITTED: i64 = 1_699_999_000_000_000;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn refusal(message: &str) -> String {
    dioxus::prelude::ServerFnError::new(message).to_string()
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

fn page(body: &str, etag: &str) -> WebFetchOutcome {
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: DOC.into(),
        format: OnlineFormat::Markdown,
        bytes: body.as_bytes().to_vec(),
        etag: Some(etag.into()),
    })
}

fn document(commit: u64, text: &str) -> GitDocument {
    GitDocument {
        commit: stub_git_id(commit),
        blob: stub_git_id(commit + 1000),
        committed_at_micros: COMMITTED,
        bytes: text.as_bytes().to_vec(),
    }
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
async fn the_difference_is_the_registrants_and_carries_only_rows_and_version_names() {
    let owner = Uuid::from_u128(70);
    let observer = Uuid::from_u128(71);
    let outsider = Uuid::from_u128(79);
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
            title: "Compare".into(),
            purpose: "See what changed".into(),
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
    let connector: Arc<dyn ConnectorFetchPort> = stub.clone();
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
        connector: Some(connector),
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

    // A web document and a Git document, each with a newer version waiting.
    stub.script(DOC, page(OLD, "\"v1\""));
    let web = register_online_material(
        &ports(),
        &actor(owner),
        OnlineMaterialRegisterWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            connection: "fake-docs".into(),
            address: DOC.into(),
            title: "Plan".into(),
            expectation: OnlineExpectationWire::Fetched { sha256: sha(OLD) },
        },
    )
    .await
    .expect("web")
    .material_id;
    stub.script_git(
        REPO,
        GUIDE,
        "branch:main",
        GitFetchOutcome::Fetched(document(1, OLD)),
    );
    let git = register_git_document(
        &ports(),
        &actor(owner),
        GitDocumentRegisterWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            connection: "fake-git".into(),
            repository: REPO.into(),
            path: GUIDE.into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
            title: "Guide".into(),
            expectation: GitExpectationWire::Fetched {
                sha256: sha(OLD),
                commit: stub_git_id(1).as_str().into(),
            },
        },
    )
    .await
    .expect("git")
    .material_id;
    stub.script(DOC, page(NEW, "\"v2\""));
    stub.script_git_track(
        REPO,
        GUIDE,
        "main",
        GitTrackOutcome::Tracked(GitTracked {
            head: stub_git_id(2),
            latest: document(2, NEW),
            reviewed: ReviewedAtSource::Reachable,
        }),
    );
    for material_id in [web, git] {
        let answer = refresh_online_material(
            &ports(),
            &actor(owner),
            RefreshOnlineMaterialRequestWire {
                topic_id: topic,
                command_id: Uuid::now_v7(),
                material_id,
                expected_version: 1,
            },
        )
        .await
        .expect("refresh");
        assert_eq!(answer.outcome, RefreshOnlineOutcomeWire::NewerVersion);
    }
    let ask = |who: Option<Uuid>, material_id: Uuid| {
        let request = OnlineVersionDiffRequestWire {
            topic_id: topic,
            material_id,
        };
        async move { with_request_principal(who.map(actor), online_version_diff(request)).await }
    };

    // The registrant's answer: exact key sets, the rows, no identifier.
    let answer = ask(Some(owner), git).await.expect("git difference");
    let text = json(&answer);
    assert_eq!(
        keys(&text),
        sorted(vec!["reviewed", "latest", "comparison"])
    );
    assert_eq!(
        keys(&json(&answer.reviewed)),
        sorted(vec!["version", "sha256", "lines", "commit"])
    );
    assert_eq!(
        keys(&json(&answer.latest)),
        sorted(vec!["version", "sha256", "lines", "commit"])
    );
    assert_eq!(
        keys(&json(
            answer.latest.commit.as_ref().expect("the newer commit")
        )),
        sorted(vec!["sha", "committed_at_micros"])
    );
    assert_eq!(
        keys(&json(&answer.comparison)),
        sorted(vec!["kind", "added", "removed", "changed", "rows"])
    );
    assert!(text.contains("\"kind\":\"lines\""), "{text}");
    assert_eq!(answer.latest.version, None);
    assert_eq!(answer.reviewed.version, Some(1));
    assert_eq!(answer.latest.sha256, sha(NEW));
    // The texts are in the rows, as written, and nowhere else.
    assert!(text.contains("REVIEWED-LINE") && text.contains("NEWER-LINE <b>raw</b>"));
    assert_eq!(text.matches("NEWER-LINE").count(), 1, "{text}");
    for hidden in [REPO, GUIDE, DOC, "connector-fake", "fake-git", "fake-docs"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    assert!(!contains_uuid(&text));

    let web_answer = ask(Some(owner), web).await.expect("web difference");
    let web_json = json(&web_answer);
    assert_eq!(
        keys(&json(&web_answer.reviewed)),
        sorted(vec!["version", "sha256", "lines"])
    );
    assert_eq!(
        keys(&json(&web_answer.latest)),
        sorted(vec!["version", "sha256", "lines"])
    );
    assert!(!contains_uuid(&web_json));

    // Shared with the observer: the registrant's sentence, not the rows, with
    // or without a newer version waiting.
    let request = SharingPreviewRequestWire {
        topic_id: topic,
        items: vec![ShareSelectionWire::Material { material_id: web }],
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
    assert_eq!(
        ask(Some(observer), web).await.unwrap_err().to_string(),
        refusal(ONLINE_COMPARE_NOT_REGISTRANT)
    );
    // A member the material was not shared with and the outsider, a person who
    // is not signed in and a topic that does not exist are all alike.
    let not_found = refusal("not found");
    assert_eq!(
        ask(Some(outsider), web).await.unwrap_err().to_string(),
        not_found
    );
    assert_eq!(ask(None, web).await.unwrap_err().to_string(), not_found);
    let elsewhere = OnlineVersionDiffRequestWire {
        topic_id: Uuid::from_u128(1234),
        material_id: web,
    };
    assert_eq!(
        with_request_principal(Some(actor(owner)), online_version_diff(elsewhere))
            .await
            .unwrap_err()
            .to_string(),
        not_found
    );
    // A material that is not there reads as one the member cannot see.
    let unseen = ask(Some(owner), Uuid::from_u128(555))
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(
        unseen,
        refusal(ideapot_wire::connector::ONLINE_MATERIAL_UNAVAILABLE)
    );
    assert_ne!(unseen, refusal(ONLINE_COMPARE_NO_NEWER));

    // The request takes exactly its two identifiers.
    let extra = format!(r#"{{"topic_id":"{topic}","material_id":"{web}","from_version":1}}"#);
    assert!(serde_json::from_str::<OnlineVersionDiffRequestWire>(&extra).is_err());
    assert_eq!(
        keys(&json(&OnlineVersionDiffRequestWire {
            topic_id: topic,
            material_id: web,
        })),
        sorted(vec!["topic_id", "material_id"])
    );
}
