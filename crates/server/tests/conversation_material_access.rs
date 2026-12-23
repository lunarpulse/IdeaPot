// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Conversations as members read them through the server functions: the exact
//! key sets of the sources, the two previews, the receipt and the
//! registrant's `MaterialWire.online.conversation` against a recipient's read
//! of the same shared material, the one `not found` for anyone outside the
//! topic, the one refusal for every path that leaves the allowed sources, and
//! that no member id, provider identifier or secret rides along.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    connectors_config::ConnectorsConfig,
    conversation_sources, handle_membership, handle_open_topic, handle_share_items,
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    preview_conversation, refresh_online_material, register_conversation,
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        connector_stub::{open_admission, seed_channel_scope, StubConnectorFetch},
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys},
        render_stub::StubContentRenderPort,
    },
    ConnectorIssue, ConnectorPorts, ConversationFetchOutcome, ConversationScope,
    FetchedConversation, FetchedMessage, LedgerReaderPort, MembershipAction, MembershipRequest,
    OpenTopicRequest, PortError, Principal, RecordedDomainEvent, ShareItemsPorts, SharingService,
    SourceBoundary, SpeakerName,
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
        ConversationPreviewRequestWire, ConversationRegisterWire, ConversationUnitWire,
        OnlineExpectationWire, RefreshOnlineMaterialRequestWire, RefreshOnlineOutcomeWire,
    },
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
};
use std::sync::Arc;
use support::refusal::refusal;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-slack", "kind": "slack", "label": "Fake Slack", "network": "private",
    "api_origin": "http://slack.connector-fake.test:8093",
    "workspace_url": "https://fake-workspace.slack.test",
    "auth": { "scheme": "bearer", "secret_file": "fake-slack-token" },
    "allow_http_credentials": true } ] }"#;
const CHANNEL: &str = "C0ABCDEFGH";
const UNGRANTED: &str = "C0NOGRANT01";
const ROOT: &str = "1699999000.000100";
const BODY_LINE: &str = "SECRET-CONVERSATION-LINE";
const TOKEN: &str = "tok-secret-1";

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

fn thread() -> FetchedConversation {
    let message = |name: &str, at: i64, text: &str| FetchedMessage {
        speaker: SpeakerName::Member(name.into()),
        posted_at_micros: at,
        permalink: format!(
            "https://fake-workspace.slack.test/archives/{CHANNEL}/p{}{:06}",
            at / 1_000_000,
            at % 1_000_000
        ),
        text: text.into(),
        edited: false,
        deleted: false,
        reply_count: 0,
        files: 0,
    };
    FetchedConversation {
        channel_name: "design".into(),
        boundary: SourceBoundary::PrivateChannel,
        messages: vec![
            message("Mina", 1_699_999_000_000_100, BODY_LINE),
            message("Joon", 1_699_999_060_000_200, "I agree :+1:"),
        ],
        system_messages_omitted: 0,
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
async fn a_conversation_is_the_registrants_and_every_outsider_and_bypass_gets_one_answer() {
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
            title: "Slack topic".into(),
            purpose: "Read the channel".into(),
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
    seed_channel_scope(store.as_ref(), store.as_ref(), topic, "fake-slack", CHANNEL).await;
    let stub = Arc::new(StubConnectorFetch::new(
        ConnectorsConfig::parse(CONFIG).expect("config"),
    ));
    stub.set_secret("fake-slack-token", TOKEN);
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
    let scope = ConversationScope::Thread {
        channel: CHANNEL.into(),
        root: ROOT.into(),
    };
    stub.script_conversation(
        &scope.to_body(),
        ConversationFetchOutcome::Fetched(thread()),
    );
    let gone = ConversationScope::Thread {
        channel: CHANNEL.into(),
        root: "1699999500.000100".into(),
    };
    stub.script_conversation(
        &gone.to_body(),
        ConversationFetchOutcome::Failed(ConnectorIssue::AccessDenied),
    );
    let unit = |root: &str| ConversationUnitWire::Thread { link: root.into() };
    let preview_request = |channel: &str, root: &str| ConversationPreviewRequestWire {
        topic_id: topic,
        connection: "fake-slack".into(),
        channel: channel.into(),
        unit: unit(root),
    };

    // The sources: their exact keys and no identifier.
    let sources = conversation_sources(&ports(), &actor(observer), topic)
        .await
        .expect("sources");
    assert_eq!(keys(&json(&sources)), ["sources"]);
    assert_eq!(
        keys(&json(&sources.sources[0])),
        sorted(vec!["connection", "label", "provider", "channels"])
    );
    assert_eq!(sources.sources[0].channels, [CHANNEL]);
    assert!(!contains_uuid(&json(&sources)));

    // The two previews: their exact keys.
    let fetched = preview_conversation(&ports(), &actor(observer), preview_request(CHANNEL, ROOT))
        .await
        .expect("preview");
    assert_eq!(
        keys(&json(&fetched)),
        sorted(vec![
            "outcome",
            "source",
            "channel_name",
            "boundary",
            "scope_label",
            "collected_at_micros",
            "messages",
            "speakers",
            "first_at_micros",
            "last_at_micros",
            "sha256",
            "chars",
            "body",
        ])
    );
    assert!(!contains_uuid(&json(&fetched)));
    assert!(!json(&fetched).contains(TOKEN));
    let ideapot_wire::connector::ConversationPreviewWire::Fetched { sha256, .. } = fetched else {
        panic!("fetched preview");
    };
    let unconfirmed = preview_conversation(
        &ports(),
        &actor(observer),
        preview_request(CHANNEL, "1699999500.000100"),
    )
    .await
    .expect("unconfirmed preview");
    assert_eq!(
        keys(&json(&unconfirmed)),
        sorted(vec![
            "outcome",
            "source",
            "scope_label",
            "collected_at_micros",
            "reason",
        ])
    );
    assert!(!contains_uuid(&json(&unconfirmed)));

    // Everyone outside the topic gets `not found` and no read happens; so
    // does a missing topic.
    let reads = stub.conversation_calls().len();
    let events = store.event_count();
    let register = |who: Uuid, channel: &str, expectation| {
        let request = ConversationRegisterWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            connection: "fake-slack".into(),
            channel: channel.into(),
            unit: unit(ROOT),
            title: "Design thread".into(),
            expectation,
        };
        let ports = ports();
        async move { register_conversation(&ports, &actor(who), request).await }
    };
    let previewed = OnlineExpectationWire::Fetched {
        sha256: sha256.clone(),
    };
    assert_eq!(
        conversation_sources(&ports(), &actor(outsider), topic)
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(
        preview_conversation(&ports(), &actor(outsider), preview_request(UNGRANTED, ROOT))
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(
        register(outsider, CHANNEL, previewed.clone())
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );
    assert_eq!(
        conversation_sources(&ports(), &actor(owner), Uuid::from_u128(12345))
            .await
            .unwrap_err()
            .to_string(),
        ideapot_wire::refusal_token(MessageCodeWire::NotFound)
    );

    // Every path out of the allowed sources is the one sentence for a member,
    // whether or not the channel exists.
    for channel in [
        UNGRANTED,
        "D0DIRECT001",
        "c0abcdefgh",
        "C0ABCDEFGH ",
        "G0NOTGRANT1",
    ] {
        let preview = preview_conversation(&ports(), &actor(owner), preview_request(channel, ROOT))
            .await
            .unwrap_err()
            .to_string();
        let registered = register(owner, channel, previewed.clone())
            .await
            .unwrap_err()
            .to_string();
        assert_eq!(
            preview,
            ideapot_wire::refusal_token(MessageCodeWire::ConversationNotAllowed),
            "{channel}"
        );
        assert_eq!(
            registered,
            ideapot_wire::refusal_token(MessageCodeWire::ConversationNotAllowed),
            "{channel}"
        );
    }
    assert_eq!(
        stub.conversation_calls().len(),
        reads,
        "no bypass reached the port"
    );
    assert_eq!(store.event_count(), events);

    // Unknown fields are refused by the wire types.
    assert!(serde_json::from_str::<ConversationPreviewRequestWire>(&format!(
        r#"{{"topic_id":"{topic}","connection":"fake-slack","channel":"{CHANNEL}","unit":{{"kind":"thread","link":"{ROOT}"}},"member":"x"}}"#
    ))
    .is_err());
    assert!(serde_json::from_str::<ConversationRegisterWire>(&format!(
        r#"{{"topic_id":"{topic}","command_id":"{topic}","connection":"fake-slack","channel":"{CHANNEL}","unit":{{"kind":"thread","link":"{ROOT}"}},"title":"t","expectation":{{"kind":"unconfirmed"}},"audience":"all"}}"#
    ))
    .is_err());

    // The registration: the receipt's keys, then who reads what.
    let receipt = register(owner, CHANNEL, previewed)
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
            "conversation",
        ])
    );
    assert_eq!(
        keys(&json(online.conversation.as_ref().expect("conversation"))),
        sorted(vec![
            "provider",
            "unit",
            "scope_label",
            "messages",
            "speakers"
        ])
    );
    assert!(online.can_refresh);
    assert!(!contains_uuid(&json(online)));
    let detail = with_request_principal(
        Some(actor(owner)),
        read_workbench_material(topic.to_string(), material.to_string(), None),
    )
    .await
    .expect("registrant detail");
    assert_eq!(keys(&json(&detail)), sorted(vec!["material", "body"]));
    assert!(detail.body.contains(BODY_LINE));

    // Another member's workbench holds nothing of it.
    let others = read_as(observer).await;
    assert!(others.materials.is_empty());
    let other_json = json(&others);
    for hidden in [BODY_LINE, CHANNEL, "Fake Slack", "Mina", "Joon", TOKEN] {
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
    // conversation block.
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
    // The preview names the channel's boundary and what the copy covers, and
    // no conversation block with counts or speakers.
    let shared_metadata = json(preview.content[0].material_metadata.as_ref().unwrap());
    assert_eq!(
        keys(&shared_metadata),
        sorted(vec![
            "original_location",
            "source_revision",
            "authored_at_micros",
            "channel",
            "extraction",
            "extraction_reason",
            "unconfirmed",
            "offline",
            "online_boundary",
            "conversation_scope",
        ])
    );
    assert!(shared_metadata.contains("\"online_boundary\":\"private_channel\""));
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
    assert!(online.conversation.is_none() && !online.can_refresh);
    assert!(!json(&theirs).contains("\"conversation\""));
    let received = SharingService::new(store.clone(), store.clone(), store.clone())
        .received(observer, topic)
        .await
        .expect("received");
    let copy = json(received[0].content.material_metadata.as_ref().unwrap());
    assert!(copy.contains("\"conversation_scope\":") && !copy.contains("fake-slack"));

    // A channel that moved between public and private at the source records
    // nothing and answers with its own closed outcome.
    let mut public = thread();
    public.boundary = SourceBoundary::PublicChannel;
    stub.script_conversation(&scope.to_body(), ConversationFetchOutcome::Fetched(public));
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
    assert_eq!(refreshed.outcome, RefreshOnlineOutcomeWire::BoundaryChanged);
    assert_eq!(
        keys(&json(&refreshed)),
        sorted(vec!["outcome", "newer", "version", "reason", "cursor"])
    );
    assert!(json(&refreshed).contains("\"boundary_changed\""));
    assert_eq!(store.event_count(), events);
}
