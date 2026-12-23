// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Refresh from source as members read it through the server functions: the
//! exact key sets of the registrant's read, of the answers and of a
//! recipient's read of the same shared material, and that the newer version
//! (its text, marker and digest) and the commands' outcomes never reach a
//! member who is not the registrant.
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    adopt_online_material_version,
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic, handle_share_items,
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    refresh_online_material, register_online_material,
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        connector_stub::{open_admission, seed_connector_scope, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys},
        render_stub::StubContentRenderPort,
    },
    ConnectorIssue, ConnectorPorts, FetchedBody, LedgerReaderPort, MembershipAction,
    MembershipRequest, OnlineFormat, OpenTopicRequest, PortError, Principal, RecordedDomainEvent,
    ShareItemsPorts, SharingService, WebFetchOutcome,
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
        AdoptOnlineVersionRequestWire, OnlineExpectationWire, OnlineMaterialRegisterWire,
        RefreshOnlineMaterialRequestWire, RefreshOnlineOutcomeWire,
    },
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
};
use std::sync::Arc;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] } ] }"#;
const DOC: &str = "http://connector-fake:8090/docs/plan.md";
const V1: &str = "# Plan\nversion one\n";
const V2: &str = "# Plan\nSECRET-NEWER-TEXT\n";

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

fn page(body: &str, etag: &str) -> WebFetchOutcome {
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: DOC.into(),
        format: OnlineFormat::Markdown,
        bytes: body.as_bytes().to_vec(),
        etag: Some(etag.into()),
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
async fn the_newer_version_and_every_outcome_stay_with_the_registrant() {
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
            title: "Refresh topic".into(),
            purpose: "Keep the source current".into(),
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
    stub.script(DOC, page(V1, "\"v1\""));
    let material = register_online_material(
        &ports(),
        &actor(owner),
        OnlineMaterialRegisterWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            connection: "fake-docs".into(),
            address: DOC.into(),
            title: "Plan".into(),
            expectation: OnlineExpectationWire::Fetched { sha256: sha(V1) },
        },
    )
    .await
    .expect("registered")
    .material_id;

    // Shared with the observer, who is then a reader of the same material.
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
        .expect("preview");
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

    // The answer of a refresh: its exact keys, no identifier.
    stub.script(DOC, page(V2, "\"v2\""));
    let answer = refresh(owner, material).await.expect("refresh");
    assert_eq!(answer.outcome, RefreshOnlineOutcomeWire::NewerVersion);
    assert_eq!(
        keys(&json(&answer)),
        sorted(vec!["outcome", "newer", "version", "reason", "cursor"])
    );
    assert!(!contains_uuid(&json(&answer)));

    // The registrant's read: the newer version's exact keys and its text.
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
            "newer",
        ])
    );
    assert_eq!(
        keys(&json(online.newer.as_ref().expect("newer"))),
        sorted(vec![
            "observed_at_micros",
            "version_kind",
            "version",
            "revision",
            "sha256",
        ])
    );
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

    // The recipient's read of the same material: no `newer`, no text of it.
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
    assert!(!online.can_refresh);
    let their_detail = with_request_principal(
        Some(actor(observer)),
        read_workbench_material(topic.to_string(), material.to_string(), None),
    )
    .await
    .expect("recipient detail");
    assert_eq!(keys(&json(&their_detail)), sorted(vec!["material", "body"]));
    let surfaces = [json(&theirs), json(&their_detail)];
    for surface in &surfaces {
        for hidden in ["SECRET-NEWER-TEXT", "newer", "v2", sha(V2).as_str()] {
            assert!(!surface.contains(hidden), "{hidden}: {surface}");
        }
    }

    // The commands refuse everyone else with the sentences of any other
    // unavailable material, and write nothing.
    let events = store.event_count();
    let fetches = stub.calls().len();
    assert_eq!(
        refresh(observer, material).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::OnlineNotRegistrant)
    );
    assert_eq!(
        refresh(owner, Uuid::from_u128(12345))
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::OnlineMaterialUnavailable)
    );
    assert_eq!(
        refresh(outsider, material).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    let adopt = |who: Uuid| {
        let request = AdoptOnlineVersionRequestWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            material_id: material,
            expected_version: 1,
            sha256: sha(V2),
        };
        let ports = ports();
        async move { adopt_online_material_version(&ports, &actor(who), request).await }
    };
    assert_eq!(
        adopt(observer).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::OnlineNotRegistrant)
    );
    assert_eq!(
        adopt(outsider).await.unwrap_err().to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(store.event_count(), events);
    assert_eq!(stub.calls().len(), fetches);

    // A loss and its restoration: the recipient sees handles and the fixed
    // lines only.
    stub.script(DOC, WebFetchOutcome::Failed(ConnectorIssue::NotFound));
    assert_eq!(
        refresh(owner, material).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::AccessLost
    );
    stub.script(DOC, page(V1, "\"v1\""));
    assert_eq!(
        refresh(owner, material).await.unwrap().outcome,
        RefreshOnlineOutcomeWire::AccessRestored
    );
    let theirs = read_as(observer).await;
    let online = theirs.materials[0].online.as_ref().unwrap();
    assert_eq!(online.access_restored.len(), 1);
    assert_eq!(
        keys(&json(&online.access_restored[0])),
        sorted(vec!["reason", "changed_by", "changed_at_micros"])
    );
    assert!(!contains_uuid(&json(online)));
}
