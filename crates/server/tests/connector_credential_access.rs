// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Credentialed online material through the server functions: every response
//! and error body of a preview, a registration, an unconfirmed registration
//! and the member's read (for a good secret, a missing file, a revoked
//! secret and a reflecting provider) and every log and span captured at
//! TRACE hold no form of the planted secret, while each surface holds the
//! content it should (so the absence is not vacuous). The wire key sets of
//! entry 1 are unchanged and a non-member's refusal reads no secret file.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    connectors_config::ConnectorsConfig,
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        connector_stub::{seed_connector_scope, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{assert_secret_absent, json_keys as keys},
        log_capture::LogCapture,
        render_stub::StubContentRenderPort,
    },
    ConnectorFetchPort, FetchedBody, LedgerReaderPort, MembershipAction, MembershipRequest,
    OnlineFormat, OpenTopicRequest, PortError, Principal, RecordedDomainEvent, WebFetchOutcome,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    online_material::{
        import_online_material_again, online_sources, preview_online_material,
        register_online_material,
    },
    workbench::read_topic_workbench,
};
use ideapot_wire::connector::*;
use ideapot_wire::MessageCodeWire;
use std::sync::Arc;
use support::refusal::refusal;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "origins": ["http://connector-fake:8090"], "auth": {"scheme": "none"} },
  { "id": "fake-auth-docs", "kind": "web", "label": "Fake authenticated docs",
    "boundary": "connection_internal", "network": "private",
    "origins": ["http://auth-docs.connector-fake.test:8090"],
    "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
    "allow_http_credentials": true } ] }"#;
const FILE: &str = "fake-auth-docs-token";
const DOC: &str = "http://auth-docs.connector-fake.test:8090/docs/secret.md";
const BODY: &str = "# Secret doc\nVisible text\n";
const CREDENTIALS_MISSING: &str = "The connection has no usable credentials";
const ACCESS_DENIED: &str = "The source denied access";
const INVALID_RESPONSE: &str = "The source sent a response that could not be read";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("wire DTO")
}

fn sorted(mut names: Vec<&str>) -> Vec<String> {
    names.sort_unstable();
    names.into_iter().map(str::to_owned).collect()
}

fn sha(text: &str) -> String {
    ideapot_application::ContentDigest::of(text.as_bytes()).to_string()
}

fn keep(shown: &mut Vec<(String, Vec<u8>)>, place: &str, text: String) {
    shown.push((place.to_owned(), text.into_bytes()));
}

fn page(bytes: &[u8]) -> WebFetchOutcome {
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: DOC.into(),
        format: OnlineFormat::Markdown,
        bytes: bytes.to_vec(),
        etag: Some("\"secret-v1\"".into()),
    })
}

#[tokio::test(flavor = "current_thread")]
async fn a_planted_secret_reaches_no_response_error_log_or_span_on_any_server_path() {
    let capture = LogCapture::start();
    let owner = Uuid::from_u128(70);
    let observer = Uuid::from_u128(71);
    let outsider = Uuid::from_u128(72);
    let secret = format!("ideapot-planted-{}", Uuid::new_v4().simple());
    let rotated = format!("ideapot-planted-{}", Uuid::new_v4().simple());
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(observer, "observer");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Credentials topic".into(),
            purpose: "Keep the secret".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &FakeId::new(900, 9000),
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
    .expect("admit");
    let stub = Arc::new(StubConnectorFetch::new(
        ConnectorsConfig::parse(CONFIG).expect("config"),
    ));
    stub.script(DOC, page(BODY.as_bytes()));
    stub.accept_only(&[&secret, &rotated]);
    stub.set_secret(FILE, &secret);
    // Both configured connections are granted whole: this test is about the
    // secret, not about scopes.
    for (connection, origin) in [
        ("fake-docs", "http://connector-fake:8090"),
        (
            "fake-auth-docs",
            "http://auth-docs.connector-fake.test:8090",
        ),
    ] {
        seed_connector_scope(
            store.as_ref(),
            store.as_ref(),
            topic,
            connection,
            origin,
            "/",
        )
        .await;
    }
    let connector: Arc<dyn ConnectorFetchPort> = stub.clone();
    let (writer, _) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        // The scope stream is read from the same store the commits go to.
        ledger_reader: Box::new(StoreLedger(store.clone())),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(500, 5000)),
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
        ai_session_read: None,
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
    let as_member = |who: Uuid| Some(actor(who));
    let preview_request = |connection: &str| OnlineMaterialPreviewRequestWire {
        topic_id: topic,
        connection: connection.into(),
        address: DOC.into(),
    };
    let register_request = |expectation| OnlineMaterialRegisterWire {
        topic_id: topic,
        command_id: Uuid::now_v7(),
        connection: "fake-auth-docs".into(),
        address: DOC.into(),
        title: "Secret doc".into(),
        expectation,
    };
    let mut shown: Vec<(String, Vec<u8>)> = Vec::new();

    // The sources list and the member's read keep entry 1's key sets.
    let sources = with_request_principal(as_member(observer), online_sources(topic.to_string()))
        .await
        .expect("sources");
    let first = serde_json::to_string(&sources.sources[1]).unwrap();
    assert!(first.contains("fake-auth-docs"));
    assert_eq!(
        keys(&first),
        sorted(vec!["connection", "label", "boundary", "allowed_prefixes"])
    );
    assert!(!json(&sources).contains(FILE));
    keep(&mut shown, "sources", json(&sources));

    // A good secret: preview, then registration, then the member's read.
    let preview = with_request_principal(
        as_member(observer),
        preview_online_material(preview_request("fake-auth-docs")),
    )
    .await
    .expect("preview");
    assert!(json(&preview).contains("Visible text"));
    assert_eq!(
        keys(&json(&preview)),
        sorted(vec![
            "outcome",
            "address",
            "final_address",
            "source",
            "boundary",
            "collected_at_micros",
            "version_kind",
            "version",
            "sha256",
            "format",
            "size_bytes",
            "chars",
            "body"
        ])
    );
    keep(&mut shown, "preview", json(&preview));
    let receipt = with_request_principal(
        as_member(observer),
        register_online_material(register_request(OnlineExpectationWire::Fetched {
            sha256: sha(BODY),
        })),
    )
    .await
    .expect("registered");
    keep(&mut shown, "receipt", json(&receipt));
    let read = with_request_principal(as_member(observer), read_topic_workbench(topic.to_string()))
        .await
        .expect("registrant read");
    let material = read
        .materials
        .iter()
        .find(|m| m.material_id == receipt.material_id)
        .expect("the material");
    assert_eq!(
        keys(&json(material.online.as_ref().unwrap())),
        sorted(vec![
            "source",
            "boundary",
            "collected_at_micros",
            "version_kind",
            "sha256",
            "issue",
            "can_import_again",
            "scope_revoked",
            "can_refresh"
        ])
    );
    keep(&mut shown, "read after success", json(&read));

    // A revoked secret: denied, recorded as unconfirmed, shown to the
    // registrant; then the operator rotates the file and the import works.
    stub.accept_only(&[&rotated]);
    let denied = with_request_principal(
        as_member(observer),
        preview_online_material(preview_request("fake-auth-docs")),
    )
    .await
    .expect("denied preview");
    assert!(json(&denied).contains(ACCESS_DENIED));
    keep(&mut shown, "denied preview", json(&denied));
    let unconfirmed = with_request_principal(
        as_member(observer),
        register_online_material(register_request(OnlineExpectationWire::Unconfirmed)),
    )
    .await
    .expect("unconfirmed registration");
    keep(&mut shown, "unconfirmed receipt", json(&unconfirmed));
    let read = with_request_principal(as_member(observer), read_topic_workbench(topic.to_string()))
        .await
        .expect("registrant read");
    let denied_material = read
        .materials
        .iter()
        .find(|m| m.material_id == unconfirmed.material_id)
        .expect("unconfirmed material");
    assert_eq!(
        denied_material.online.as_ref().unwrap().issue.as_deref(),
        Some(ACCESS_DENIED)
    );
    keep(&mut shown, "read after denial", json(&read));
    stub.set_secret(FILE, &rotated);
    let imported = with_request_principal(
        as_member(observer),
        import_online_material_again(ImportOnlineMaterialAgainRequestWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            material_id: unconfirmed.material_id,
            expected_version: 1,
        }),
    )
    .await
    .expect("import after rotation");
    assert_eq!(imported.outcome, ImportOnlineOutcomeWire::Imported);
    keep(&mut shown, "import", json(&imported));

    // A missing file: the fixed sentence, a recorded unconfirmed material.
    stub.remove_secret(FILE);
    let reads = stub.credential_reads().len();
    let missing = with_request_principal(
        as_member(observer),
        preview_online_material(preview_request("fake-auth-docs")),
    )
    .await
    .expect("missing preview");
    assert!(json(&missing).contains(CREDENTIALS_MISSING));
    keep(&mut shown, "missing preview", json(&missing));
    let recorded = with_request_principal(
        as_member(observer),
        register_online_material(register_request(OnlineExpectationWire::Unconfirmed)),
    )
    .await
    .expect("credentials-missing registration");
    keep(&mut shown, "missing receipt", json(&recorded));
    let read = with_request_principal(as_member(observer), read_topic_workbench(topic.to_string()))
        .await
        .expect("registrant read");
    let missing_material = read
        .materials
        .iter()
        .find(|m| m.material_id == recorded.material_id)
        .expect("credentials-missing material");
    assert_eq!(
        missing_material.online.as_ref().unwrap().issue.as_deref(),
        Some(CREDENTIALS_MISSING)
    );
    keep(&mut shown, "read after missing", json(&read));

    // A reflecting provider: invalid response, nothing stored.
    stub.set_secret(FILE, &rotated);
    stub.echo_secret(true);
    let echoed = with_request_principal(
        as_member(observer),
        preview_online_material(preview_request("fake-auth-docs")),
    )
    .await
    .expect("echo preview");
    assert!(json(&echoed).contains(INVALID_RESPONSE));
    keep(&mut shown, "echo preview", json(&echoed));
    let events = store.event_count();
    let refused = with_request_principal(
        as_member(observer),
        register_online_material(register_request(OnlineExpectationWire::Fetched {
            sha256: sha(BODY),
        })),
    )
    .await
    .expect_err("an echoing document is not registered");
    assert_eq!(
        refused.to_string(),
        refusal(MessageCodeWire::OnlineRefetchFailed {
            issue: ideapot_wire::ConnectorIssueWire::InvalidResponse
        })
    );
    keep(&mut shown, "echo refusal", refused.to_string());
    assert_eq!(store.event_count(), events);
    stub.echo_secret(false);

    // A non-member and an unauthenticated caller read no secret.
    let reads_before = stub.credential_reads().len();
    assert!(reads_before > reads);
    for who in [None, as_member(outsider)] {
        for error in [
            with_request_principal(
                who.clone(),
                preview_online_material(preview_request("fake-auth-docs")),
            )
            .await
            .expect_err("preview")
            .to_string(),
            with_request_principal(
                who,
                register_online_material(register_request(OnlineExpectationWire::Unconfirmed)),
            )
            .await
            .expect_err("registration")
            .to_string(),
        ] {
            assert_eq!(error, refusal(MessageCodeWire::NotFound));
            keep(&mut shown, "refusal", error);
        }
    }
    assert_eq!(stub.credential_reads().len(), reads_before);

    // Another member's read finds nothing of the material or its reason.
    let owners = with_request_principal(as_member(owner), read_topic_workbench(topic.to_string()))
        .await
        .expect("owner read");
    assert!(owners.materials.is_empty());
    assert!(!json(&owners).contains(CREDENTIALS_MISSING));
    keep(&mut shown, "owner read", json(&owners));

    // The commands logged their closed labels: the capture is live.
    let logs = capture.text();
    assert!(logs.contains("PreviewOnlineMaterial"), "{logs}");
    assert!(logs.contains("RegisterOnlineMaterial"), "{logs}");
    assert!(logs.contains("ImportOnlineMaterialAgain"), "{logs}");
    keep(&mut shown, "log and span", logs);
    // The provider really saw both values (the test is not vacuous).
    let values: Vec<_> = stub
        .presented()
        .into_iter()
        .filter_map(|(_, v)| v)
        .collect();
    assert!(values.contains(&secret) && values.contains(&rotated));
    assert_secret_absent(&[&secret, &rotated], &shown);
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
