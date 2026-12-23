// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a tracked Git document's versions look like to each reader: the exact
//! key sets of the registrant's `OnlineMaterialWire`, its Git block, the newer
//! commit and the refresh answer against a recipient's read of the same
//! shared material, that the newer text rides only in the registrant's detail
//! read, the one `not found` for anyone outside the topic, the fixed sentence
//! for a document registered at a tag, and that no identifier or secret
//! rides along.
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_share_items,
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
    ConnectorPorts, GitDocument, GitFetchOutcome, GitTrackOutcome, GitTracked, LedgerReaderPort,
    MembershipAction, MembershipRequest, OpenTopicRequest, PortError, Principal,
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
        GitDocumentPreviewRequestWire, GitDocumentRegisterWire, GitExpectationWire, GitRefKindWire,
        RefreshOnlineMaterialRequestWire, RefreshOnlineOutcomeWire, ReviewedAtSourceWire,
    },
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
};
use std::sync::Arc;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
    "api_base": "http://git.connector-fake.test:8092/api/v3",
    "repositories": ["team/handbook"], "auth": { "scheme": "none" } } ] }"#;
const REPO: &str = "team/handbook";
const GUIDE: &str = "docs/guide.md";
const PINNED: &str = "docs/pinned.md";
const V1: &str = "# Guide\nSECRET-BODY-LINE\n";
const V2: &str = "# Guide\nNEWER-SECRET-LINE\n";
const COMMITTED: i64 = 1_699_999_000_000_000;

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

fn document(commit: u64, text: &str) -> GitDocument {
    GitDocument {
        commit: stub_git_id(commit),
        blob: stub_git_id(commit + 1000),
        committed_at_micros: COMMITTED,
        bytes: text.as_bytes().to_vec(),
    }
}

fn tracked(commit: u64, text: &str, reviewed: ReviewedAtSource) -> GitTrackOutcome {
    GitTrackOutcome::Tracked(GitTracked {
        head: stub_git_id(9),
        latest: document(commit, text),
        reviewed,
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
async fn the_reviewed_and_latest_commits_stay_with_the_registrant_and_a_fixed_reference_is_refused()
{
    let owner = Uuid::from_u128(90);
    let observer = Uuid::from_u128(91);
    let outsider = Uuid::from_u128(99);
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
            title: "Git versions".into(),
            purpose: "Follow the handbook".into(),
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

    // One document registered on a branch and one at a tag.
    stub.script_git(
        REPO,
        GUIDE,
        "branch:main",
        GitFetchOutcome::Fetched(document(1, V1)),
    );
    stub.script_git(
        REPO,
        PINNED,
        "tag:v1",
        GitFetchOutcome::Fetched(document(2, V1)),
    );
    let register = |path: &'static str, ref_kind, reference: &'static str, commit: u64| {
        let ports = ports();
        let request = GitDocumentRegisterWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            connection: "fake-git".into(),
            repository: REPO.into(),
            path: path.into(),
            ref_kind,
            reference: reference.into(),
            title: "Guide".into(),
            expectation: GitExpectationWire::Fetched {
                sha256: sha(V1),
                commit: stub_git_id(commit).as_str().into(),
            },
        };
        async move {
            preview_git_document(
                &ports,
                &actor(owner),
                GitDocumentPreviewRequestWire {
                    topic_id: topic,
                    connection: "fake-git".into(),
                    repository: REPO.into(),
                    path: path.into(),
                    ref_kind,
                    reference: reference.into(),
                },
            )
            .await
            .expect("preview");
            register_git_document(&ports, &actor(owner), request)
                .await
                .expect("registered")
                .material_id
        }
    };
    let material = register(GUIDE, GitRefKindWire::Branch, "main", 1).await;
    let pinned = register(PINNED, GitRefKindWire::Tag, "v1", 2).await;
    let refresh = |who: Uuid, material_id: Uuid| {
        let request = RefreshOnlineMaterialRequestWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            material_id,
            expected_version: 1,
        };
        let ports = ports();
        async move { refresh_online_material(&ports, &actor(who), request).await }
    };
    let read_as = |who: Uuid| async move {
        with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
            .await
            .expect("read")
    };

    // The reviewed commit left the branch while the text stayed: the answer's
    // exact keys, one recorded status, the same status again recording nothing.
    stub.script_git_track(
        REPO,
        GUIDE,
        "main",
        tracked(1, V1, ReviewedAtSource::Unavailable),
    );
    let events = store.event_count();
    let answer = refresh(owner, material).await.expect("refresh");
    assert_eq!(
        answer.outcome,
        RefreshOnlineOutcomeWire::ReviewedUnavailable
    );
    assert!(!answer.newer);
    assert_eq!(
        keys(&json(&answer)),
        sorted(vec!["outcome", "newer", "version", "reason", "cursor"])
    );
    assert!(!contains_uuid(&json(&answer)));
    assert_eq!(store.event_count(), events + 1);
    let again = refresh(owner, material).await.expect("refresh again");
    assert_eq!(
        again.outcome,
        RefreshOnlineOutcomeWire::StillReviewedUnavailable
    );
    assert!(again.cursor.is_none());
    assert_eq!(store.event_count(), events + 1);
    let owners = read_as(owner).await;
    let online = owners
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .and_then(|row| row.online.as_ref())
        .expect("registrant's row");
    let git = online.git.as_ref().expect("git");
    assert_eq!(
        git.reviewed_at_source,
        Some(ReviewedAtSourceWire::Unavailable)
    );
    assert!(online.newer.is_none(), "the text did not change");

    // A newer commit that changed the document, the reviewed commit back on
    // the branch: one observation carrying both.
    stub.script_git_track(
        REPO,
        GUIDE,
        "main",
        tracked(3, V2, ReviewedAtSource::Reachable),
    );
    let events = store.event_count();
    let answer = refresh(owner, material).await.expect("refresh");
    // Both facts at once: the commit is back and a newer text waits.
    assert_eq!(answer.outcome, RefreshOnlineOutcomeWire::ReviewedAvailable);
    assert!(answer.newer);
    assert_eq!(store.event_count(), events + 1);
    let owners = read_as(owner).await;
    let online = owners
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .and_then(|row| row.online.as_ref())
        .expect("registrant's row");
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
            "newer",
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
    assert_eq!(
        online.git.as_ref().unwrap().reviewed_at_source,
        Some(ReviewedAtSourceWire::Reachable)
    );
    let newer = online.newer.as_ref().expect("newer");
    assert_eq!(
        keys(&json(newer)),
        sorted(vec![
            "observed_at_micros",
            "version_kind",
            "version",
            "revision",
            "sha256",
            "commit",
        ])
    );
    let commit = newer.commit.as_ref().expect("the newer commit");
    assert_eq!(commit.sha, stub_git_id(3).as_str());
    assert_eq!(
        keys(&json(commit)),
        sorted(vec!["sha", "committed_at_micros"])
    );
    assert!(!contains_uuid(&json(online)));
    // The newer text is in the registrant's detail read only, never the list.
    let listed = json(&owners);
    assert!(!listed.contains("NEWER-SECRET-LINE"), "{listed}");
    let detail = with_request_principal(
        Some(actor(owner)),
        read_workbench_material(topic.to_string(), material.to_string(), None),
    )
    .await
    .expect("registrant detail");
    assert_eq!(
        keys(&json(&detail)),
        sorted(vec!["material", "body", "newer_body"])
    );
    assert_eq!(detail.newer_body.as_deref(), Some(V2));

    // Shared with the observer: the stored copy without the Git block, the
    // newer commit or the reviewed state.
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
    let online = theirs
        .materials
        .iter()
        .find(|row| row.material_id == material)
        .and_then(|row| row.online.as_ref())
        .expect("shared with the recipient");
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
    assert!(!online.can_refresh);
    let their_detail = with_request_principal(
        Some(actor(observer)),
        read_workbench_material(topic.to_string(), material.to_string(), None),
    )
    .await
    .expect("recipient detail");
    assert_eq!(keys(&json(&their_detail)), sorted(vec!["material", "body"]));
    for surface in [json(&theirs), json(&their_detail)] {
        for hidden in [
            "NEWER-SECRET-LINE",
            "newer",
            "reviewed_at_source",
            "\"git\"",
            stub_git_id(3).as_str(),
            sha(V2).as_str(),
        ] {
            assert!(!surface.contains(hidden), "{hidden}: {surface}");
        }
    }

    // Everyone else is refused with the sentence of any unavailable material
    // or `not found`, before any read or write.
    let tracks = stub.git_track_calls().len();
    let events = store.event_count();
    assert_eq!(
        refresh(observer, material).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::OnlineNotRegistrant)
    );
    assert_eq!(
        refresh(outsider, material).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(
        refresh(outsider, pinned).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );

    // A document registered at a tag is not tracked: the registrant's row says
    // so and the refresh is refused before any read.
    let owners = read_as(owner).await;
    let online = owners
        .materials
        .iter()
        .find(|row| row.material_id == pinned)
        .and_then(|row| row.online.as_ref())
        .expect("the pinned row");
    assert!(!online.can_refresh);
    let git = online.git.as_ref().expect("git");
    assert!(!git.tracked && git.reviewed_at_source.is_none());
    assert!(!json(git).contains("reviewed_at_source"));
    assert_eq!(
        refresh(owner, pinned).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::GitFixedRef)
    );
    assert_eq!(stub.git_track_calls().len(), tracks);
    assert_eq!(store.event_count(), events);
}
