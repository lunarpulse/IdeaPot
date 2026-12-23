// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped online material: who may list sources, preview and
//! register, the exact response key sets and the absence of member ids, the
//! single refusal sentence of every policy case, the replay rules and that
//! no other member's read carries the material.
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
        inspection::{contains_uuid, json_keys as keys},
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
    workbench::{read_topic_workbench, submit_workbench},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use ideapot_wire::{
    connector::*,
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
};
use std::sync::Arc;
use support::refusal::refusal;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] },
  { "id": "fake-public", "kind": "web", "label": "Fake public web", "boundary": "public_web",
    "network": "public", "auth": {"scheme": "none"}, "origins": ["http://public-web.connector-fake.test:8090"] } ] }"#;
const DOC: &str = "http://connector-fake:8090/docs/tracer.md";
const BODY: &str = "# Tracer\nSECRET-FETCHED-TEXT\n";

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

#[tokio::test]
async fn online_material_is_a_members_own_and_every_refusal_is_the_same_sentence() {
    let owner = Uuid::from_u128(60);
    let observer = Uuid::from_u128(61);
    let outsider = Uuid::from_u128(62);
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
            title: "Online topic".into(),
            purpose: "Fetch the document".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    let membership = |member: Uuid, action: MembershipAction| {
        let store = store.clone();
        let clock = clock.clone();
        let ids = FakeId::new(900, 9000);
        async move {
            handle_membership(
                store.as_ref(),
                store.clone(),
                &ids,
                clock.as_ref(),
                &actor(owner),
                MembershipRequest {
                    command_id: Uuid::now_v7(),
                    topic_id: topic,
                    member_id: member,
                    action,
                },
            )
            .await
            .expect("membership change");
        }
    };
    membership(observer, MembershipAction::Admit).await;
    let stub = Arc::new(StubConnectorFetch::new(
        ConnectorsConfig::parse(CONFIG).expect("config"),
    ));
    stub.script(
        DOC,
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: DOC.into(),
            format: OnlineFormat::Markdown,
            bytes: BODY.as_bytes().to_vec(),
            etag: Some("\"tracer-v1\"".into()),
        }),
    );
    // Both configured connections are granted whole: this test is about who
    // may fetch and what leaves the server, not about scopes.
    for (connection, origin) in [
        ("fake-docs", "http://connector-fake:8090"),
        ("fake-public", "http://public-web.connector-fake.test:8090"),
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
    let not_found = refusal(MessageCodeWire::NotFound);
    let as_member = |who: Uuid| Some(actor(who));
    let preview_request = |address: &str, connection: &str| OnlineMaterialPreviewRequestWire {
        topic_id: topic,
        connection: connection.into(),
        address: address.into(),
    };

    // Sources: the exact key set for a member; nothing for the rest.
    let sources = with_request_principal(as_member(observer), online_sources(topic.to_string()))
        .await
        .expect("sources");
    assert_eq!(keys(&json(&sources)), ["sources"]);
    let first = serde_json::to_string(&sources.sources[0]).unwrap();
    assert_eq!(
        keys(&first),
        sorted(vec!["connection", "label", "boundary", "allowed_prefixes"])
    );
    assert!(!contains_uuid(&json(&sources)));
    for (who, topic_id) in [
        (None, topic.to_string()),
        (as_member(outsider), topic.to_string()),
        (as_member(owner), Uuid::from_u128(1234).to_string()),
        (as_member(owner), "not-a-uuid".to_owned()),
    ] {
        assert_eq!(
            with_request_principal(who, online_sources(topic_id))
                .await
                .expect_err("not a source list")
                .to_string(),
            not_found
        );
    }

    // Unauthenticated, non-member and missing-topic previews and registrations
    // are the same `not found` and never fetch.
    let register_request =
        |command: Uuid, address: &str, title: &str, expect| OnlineMaterialRegisterWire {
            topic_id: topic,
            command_id: command,
            connection: "fake-docs".into(),
            address: address.into(),
            title: title.into(),
            expectation: expect,
        };
    let good_sha = sha(BODY);
    for who in [None, as_member(outsider)] {
        assert_eq!(
            with_request_principal(
                who.clone(),
                preview_online_material(preview_request(DOC, "fake-docs"))
            )
            .await
            .expect_err("not a preview")
            .to_string(),
            not_found
        );
        assert_eq!(
            with_request_principal(
                who,
                register_online_material(register_request(
                    Uuid::now_v7(),
                    DOC,
                    "Tracer",
                    OnlineExpectationWire::Fetched {
                        sha256: good_sha.clone()
                    }
                ))
            )
            .await
            .expect_err("not a registration")
            .to_string(),
            not_found
        );
    }
    let mut elsewhere = preview_request(DOC, "fake-docs");
    elsewhere.topic_id = Uuid::from_u128(1234);
    assert_eq!(
        with_request_principal(as_member(owner), preview_online_material(elsewhere))
            .await
            .expect_err("missing topic")
            .to_string(),
        not_found
    );
    assert!(
        stub.calls().is_empty(),
        "no refused request fetched anything"
    );

    // Requests carry no unknown field.
    assert!(
        serde_json::from_str::<OnlineMaterialPreviewRequestWire>(&format!(
            r#"{{"topic_id":"{topic}","connection":"fake-docs","address":"{DOC}","extra":1}}"#
        ))
        .is_err()
    );
    assert!(serde_json::from_str::<OnlineMaterialRegisterWire>(&format!(
        r#"{{"topic_id":"{topic}","command_id":"{}","connection":"c","address":"a","title":"t","expectation":{{"kind":"unconfirmed"}},"extra":1}}"#,
        Uuid::now_v7()
    ))
    .is_err());

    // The three policy refusals and the input refusals, by server function.
    let policy = refusal(MessageCodeWire::OnlineAddressNotAllowed);
    for (address, connection) in [
        ("http://other.test:8090/x", "fake-docs"),
        (DOC, "fake-public"),
        ("ftp://connector-fake:8090/x", "fake-docs"),
        (DOC, "missing"),
    ] {
        assert_eq!(
            with_request_principal(
                as_member(owner),
                preview_online_material(preview_request(address, connection))
            )
            .await
            .expect_err("refused")
            .to_string(),
            policy,
            "{connection} {address}"
        );
    }
    assert_eq!(
        with_request_principal(
            as_member(owner),
            preview_online_material(preview_request("", "fake-docs"))
        )
        .await
        .expect_err("empty")
        .to_string(),
        refusal(MessageCodeWire::Required {
            field: RefusalFieldWire::OnlineAddress
        })
    );
    assert!(stub.calls().is_empty());

    // A fetched preview: its exact key set, no member id, and nothing written.
    let events = store.event_count();
    let preview = with_request_principal(
        as_member(observer),
        preview_online_material(preview_request(DOC, "fake-docs")),
    )
    .await
    .expect("preview");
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
    assert!(!contains_uuid(&json(&preview)));
    assert_eq!(store.event_count(), events);
    // An unconfirmed preview's key set.
    stub.script(
        "http://connector-fake:8090/docs/blocked.md",
        WebFetchOutcome::Failed(ideapot_application::ConnectorIssue::AccessDenied),
    );
    let unconfirmed = with_request_principal(
        as_member(observer),
        preview_online_material(preview_request(
            "http://connector-fake:8090/docs/blocked.md",
            "fake-docs",
        )),
    )
    .await
    .expect("unconfirmed preview");
    assert_eq!(
        keys(&json(&unconfirmed)),
        sorted(vec![
            "outcome",
            "address",
            "source",
            "boundary",
            "collected_at_micros",
            "reason"
        ])
    );
    assert!(json(&unconfirmed).contains("The source denied access"));
    assert_eq!(store.event_count(), events);

    // Registration: the receipt, then the visibility of the material.
    let command = Uuid::now_v7();
    let request = register_request(
        command,
        DOC,
        "Tracer doc",
        OnlineExpectationWire::Fetched {
            sha256: good_sha.clone(),
        },
    );
    let receipt = with_request_principal(
        as_member(observer),
        register_online_material(request.clone()),
    )
    .await
    .expect("registered");
    assert_eq!(keys(&json(&receipt)), sorted(vec!["material_id", "cursor"]));
    let without_material = json(&receipt).replace(&receipt.material_id.to_string(), "");
    assert!(!contains_uuid(&without_material));
    let observers =
        with_request_principal(as_member(observer), read_topic_workbench(topic.to_string()))
            .await
            .expect("registrant read");
    let material = observers
        .materials
        .iter()
        .find(|m| m.material_id == receipt.material_id)
        .expect("registrant sees the material");
    assert_eq!(material.channel, "Online material");
    assert!(material.online.is_some());
    let material_json = json(material);
    assert!(material_json.contains("\"online\""));
    let online_keys = keys(&json(material.online.as_ref().unwrap()));
    assert_eq!(
        online_keys,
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
    // The owner, a member of the topic, finds nothing of it.
    let owners = with_request_principal(as_member(owner), read_topic_workbench(topic.to_string()))
        .await
        .expect("owner read");
    assert!(owners.materials.is_empty());
    let owners_json = json(&owners);
    for secret in [
        "Tracer doc",
        "connector-fake",
        "SECRET-FETCHED-TEXT",
        "\"online\"",
        "Fake team docs",
    ] {
        assert!(!owners_json.contains(secret), "{secret}");
    }
    assert!(!owners_json.contains(&receipt.material_id.to_string()));

    // A Markdown material keeps the key set it always had (no `online` key).
    let markdown = with_request_principal(
        as_member(owner),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: "Memo".into(),
                body: "Original".into(),
                audience: "Topic members".into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        }),
    )
    .await
    .expect("markdown material");
    let owners = with_request_principal(as_member(owner), read_topic_workbench(topic.to_string()))
        .await
        .expect("owner read");
    let memo = owners
        .materials
        .iter()
        .find(|m| m.material_id == markdown.target_id)
        .expect("memo");
    assert!(!keys(&json(memo)).contains(&"online".to_owned()));

    // Import again: an unconfirmed material of the observer, imported over the
    // server function. Nothing but fixed sentences and the answer's four keys
    // leave the server.
    let blocked = "http://connector-fake:8090/docs/blocked.md";
    let unconfirmed_receipt = with_request_principal(
        as_member(observer),
        register_online_material(register_request(
            Uuid::now_v7(),
            blocked,
            "Blocked doc",
            OnlineExpectationWire::Unconfirmed,
        )),
    )
    .await
    .expect("unconfirmed registration");
    let observers =
        with_request_principal(as_member(observer), read_topic_workbench(topic.to_string()))
            .await
            .expect("registrant read");
    let unconfirmed_material = observers
        .materials
        .iter()
        .find(|m| m.material_id == unconfirmed_receipt.material_id)
        .expect("unconfirmed material");
    assert!(
        unconfirmed_material
            .online
            .as_ref()
            .unwrap()
            .can_import_again
    );
    // A fetched version has the version keys it always had; the unconfirmed
    // one adds the reason.
    assert_eq!(
        keys(&json(&material.versions[0])),
        sorted(vec![
            "version",
            "recorded_by",
            "recorded_at_micros",
            "reason",
            "extraction",
            "extraction_reason",
            "has_original"
        ])
    );
    assert_eq!(
        keys(&json(&unconfirmed_material.versions[0])),
        sorted(vec![
            "version",
            "recorded_by",
            "recorded_at_micros",
            "reason",
            "extraction",
            "extraction_reason",
            "has_original",
            "online_issue"
        ])
    );
    let import_request = |command: Uuid, version: u64| ImportOnlineMaterialAgainRequestWire {
        topic_id: topic,
        command_id: command,
        material_id: unconfirmed_receipt.material_id,
        expected_version: version,
    };
    // Unauthenticated, non-member, missing topic: `not found`.
    let mut elsewhere = import_request(Uuid::now_v7(), 1);
    elsewhere.topic_id = Uuid::from_u128(1234);
    for (who, request) in [
        (None, import_request(Uuid::now_v7(), 1)),
        (as_member(outsider), import_request(Uuid::now_v7(), 1)),
        (as_member(owner), elsewhere),
    ] {
        assert_eq!(
            with_request_principal(who, import_online_material_again(request))
                .await
                .expect_err("refused")
                .to_string(),
            not_found
        );
    }
    // A member who did not register it learns nothing of it.
    assert_eq!(
        with_request_principal(
            as_member(owner),
            import_online_material_again(import_request(Uuid::now_v7(), 1))
        )
        .await
        .expect_err("not the registrant's")
        .to_string(),
        refusal(MessageCodeWire::OnlineMaterialUnavailable)
    );
    // An unknown field of the request is rejected by the wire type.
    let forged = serde_json::to_string(&import_request(Uuid::now_v7(), 1))
        .unwrap()
        .replace('}', r#","reason":"forged"}"#);
    assert!(serde_json::from_str::<ImportOnlineMaterialAgainRequestWire>(&forged).is_err());
    // Still failing: the reason sentence, no id, nothing written.
    let events = store.event_count();
    let still = with_request_principal(
        as_member(observer),
        import_online_material_again(import_request(Uuid::now_v7(), 1)),
    )
    .await
    .expect("failed import");
    assert_eq!(
        keys(&json(&still)),
        sorted(vec!["outcome", "version", "reason", "cursor"])
    );
    assert_eq!(
        json(&still),
        r#"{"outcome":"unconfirmed","version":null,"reason":"The source denied access","cursor":null}"#
    );
    assert_eq!(store.event_count(), events);
    // Recovered: version 2, replayed without a second fetch.
    stub.script(
        blocked,
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: blocked.into(),
            format: OnlineFormat::Markdown,
            bytes: b"# Recovered\nSECRET-RECOVERED-TEXT\n".to_vec(),
            etag: None,
        }),
    );
    let command = Uuid::now_v7();
    let imported = with_request_principal(
        as_member(observer),
        import_online_material_again(import_request(command, 1)),
    )
    .await
    .expect("import");
    assert_eq!(
        keys(&json(&imported)),
        sorted(vec!["outcome", "version", "reason", "cursor"])
    );
    assert_eq!(imported.version, Some(2));
    assert_eq!(imported.outcome, ImportOnlineOutcomeWire::Imported);
    assert!(!contains_uuid(&json(&imported)));
    assert_eq!(store.event_count(), events + 1);
    let fetches = stub.calls().len();
    assert_eq!(
        with_request_principal(
            as_member(observer),
            import_online_material_again(import_request(command, 1))
        )
        .await
        .expect("replay"),
        imported
    );
    assert_eq!(stub.calls().len(), fetches);
    // The owner's read still finds nothing of any of it.
    let owners = with_request_principal(as_member(owner), read_topic_workbench(topic.to_string()))
        .await
        .expect("owner read");
    let owners_json = json(&owners);
    for secret in ["SECRET-RECOVERED-TEXT", "Blocked doc", "blocked.md"] {
        assert!(!owners_json.contains(secret), "{secret}");
    }

    // Replay: same receipt without a new fetch; the removed registrant gets
    // `not found`, never the receipt.
    let fetches = stub.calls().len();
    assert_eq!(
        with_request_principal(
            as_member(observer),
            register_online_material(request.clone())
        )
        .await
        .expect("replay"),
        receipt
    );
    assert_eq!(stub.calls().len(), fetches);
    membership(observer, MembershipAction::Remove).await;
    assert_eq!(
        with_request_principal(as_member(observer), register_online_material(request))
            .await
            .expect_err("removed member replay")
            .to_string(),
        not_found
    );
    assert_eq!(stub.calls().len(), fetches);

    // The registration sentences reach the server function unchanged.
    for (request, sentence) in [
        (
            register_request(
                Uuid::now_v7(),
                DOC,
                "T",
                OnlineExpectationWire::Fetched {
                    sha256: "bad".into(),
                },
            ),
            MessageCodeWire::OnlinePreviewFirst,
        ),
        (
            register_request(
                Uuid::now_v7(),
                DOC,
                "T",
                OnlineExpectationWire::Fetched {
                    sha256: sha("other text"),
                },
            ),
            MessageCodeWire::OnlineChanged,
        ),
        (
            register_request(Uuid::now_v7(), DOC, "T", OnlineExpectationWire::Unconfirmed),
            MessageCodeWire::OnlineNowFetchable,
        ),
    ] {
        assert_eq!(
            with_request_principal(as_member(owner), register_online_material(request))
                .await
                .expect_err("refused registration")
                .to_string(),
            refusal(sentence)
        );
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
