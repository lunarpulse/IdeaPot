// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Sharing a connector material through the server functions: the exact key
//! set of what the registrant previews and the recipient reads, nothing of
//! the connector beyond the closed source boundary, no read for a member it
//! was not shared with or a stranger, and the scope revocation rules (a
//! stale preview writes nothing, an existing share stays readable, a new
//! share is refused).
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        connector_stub::seed_connector_material,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::json_keys as keys,
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    sharing::{preview_sharing, read_received_shares, share_selected_items},
};
use ideapot_wire::{
    ShareItemsWire, ShareSelectionWire, SharedItemWire, SharingPreviewRequestWire,
    SharingPreviewWire,
};
use std::sync::Arc;

const STORED: &str = "Stored design text";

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

fn sorted(mut names: Vec<&str>) -> Vec<String> {
    names.sort_unstable();
    names.into_iter().map(str::to_owned).collect()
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

async fn revoke(store: &MemoryCommitPort, topic: Uuid, grant: Uuid, by: Uuid) {
    let stream = connector_scope_stream_id(topic);
    let version = store.load_events(stream).await.unwrap().len() as u64;
    let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
        ConnectorScopeRevoked {
            topic_id: topic,
            grant_id: grant,
            revoked_by: by,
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
                    event_id: Uuid::from_u128(0xBEEF_0001),
                    causation_id: grant,
                    correlation_id: grant,
                    actor: actor(by).actor,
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
                    principal_id: by,
                    command_type: "RevokeFixture".into(),
                    scope_marker: topic.to_string(),
                    key: grant,
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("revoke");
}

#[tokio::test]
async fn a_connector_material_share_exposes_only_the_stored_copy_and_its_boundary() {
    let owner = Uuid::from_u128(70);
    let observer = Uuid::from_u128(71);
    let consultant = Uuid::from_u128(72);
    let outsider = Uuid::from_u128(79);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (observer, "jimin"),
        (consultant, "minseo"),
    ] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Shared topic".into(),
            purpose: "Share a fetched copy".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for member_id in [observer, consultant] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &actor(owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("member");
    }
    let (material, second) = (Uuid::from_u128(80), Uuid::from_u128(81));
    let grant = seed_connector_material(
        store.as_ref(),
        store.as_ref(),
        topic,
        material,
        owner,
        "Design doc",
        STORED,
    )
    .await;
    seed_connector_material(
        store.as_ref(),
        store.as_ref(),
        topic,
        second,
        owner,
        "Second doc",
        STORED,
    )
    .await;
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
        // Sharing never fetches: there is no connector to reach.
        connector: None,
    });
    let request = |material_id: Uuid, recipients: Vec<Uuid>| SharingPreviewRequestWire {
        topic_id: topic,
        items: vec![ShareSelectionWire::Material { material_id }],
        recipients,
    };
    let preview_of = |who: Uuid, request: SharingPreviewRequestWire| async move {
        with_request_principal(Some(actor(who)), preview_sharing(request))
            .await
            .map_err(|error| error.to_string())
    };
    let share_of = |who: Uuid, request: SharingPreviewRequestWire, preview: SharingPreviewWire| async move {
        with_request_principal(
            Some(actor(who)),
            share_selected_items(ShareItemsWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                items: request.items,
                recipients: request.recipients,
                expected_versions: preview.expected_versions,
            }),
        )
        .await
        .map_err(|error| error.to_string())
    };
    let received = |who: Option<Uuid>| async move {
        with_request_principal(who.map(actor), read_received_shares(topic))
            .await
            .map_err(|error| error.to_string())
    };
    let metadata_keys = sorted(vec![
        "original_location",
        "source_revision",
        "authored_at_micros",
        "channel",
        "extraction",
        "extraction_reason",
        "unconfirmed",
        "offline",
        "online_boundary",
    ]);

    // Only the registrant previews it: another member and a stranger get the
    // refusal of any unknown material.
    let not_found = refusal("not found");
    for who in [consultant, outsider] {
        assert_eq!(
            preview_of(who, request(material, vec![owner])).await,
            Err(not_found.clone()),
            "{who}"
        );
    }

    // The registrant's preview: the closed boundary and the stored copy.
    let ask = request(material, vec![observer]);
    let before = store.event_count();
    let preview = preview_of(owner, ask.clone()).await.expect("preview");
    assert_eq!(store.event_count(), before, "a preview writes nothing");
    let metadata =
        serde_json::to_string(preview.content[0].material_metadata.as_ref().unwrap()).unwrap();
    assert_eq!(keys(&metadata), metadata_keys);
    assert!(metadata.contains("\"online_boundary\":\"connection_internal\""));
    assert_eq!(preview.content[0].body, STORED);

    // The share, and what each reader gets.
    let shares = share_of(owner, ask.clone(), preview.clone())
        .await
        .expect("share");
    assert_eq!(shares.len(), 1);
    let read: Vec<SharedItemWire> = received(Some(observer)).await.expect("recipient");
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].content.body, STORED);
    assert_eq!(read[0].sharer, "junho");
    let json = serde_json::to_string(&read).unwrap();
    assert_eq!(
        keys(&serde_json::to_string(read[0].content.material_metadata.as_ref().unwrap()).unwrap()),
        metadata_keys
    );
    for hidden in [
        grant.to_string(),
        ContentDigest::of(STORED.as_bytes()).to_string(),
        "fake-docs".to_owned(),
        owner.to_string(),
        "Second doc".to_owned(),
    ] {
        assert!(!json.contains(&hidden), "{hidden}: {json}");
    }
    assert!(received(Some(consultant)).await.expect("member").is_empty());
    assert_eq!(received(Some(outsider)).await, Err(not_found.clone()));
    assert_eq!(received(None).await, Err(not_found.clone()));

    // A revocation between preview and commit is a stale preview: the
    // sentence of any stale preview, and nothing written.
    let second_ask = request(second, vec![observer]);
    let second_preview = preview_of(owner, second_ask.clone())
        .await
        .expect("second preview");
    revoke(store.as_ref(), topic, grant, owner).await;
    let written = store.event_count();
    assert_eq!(
        share_of(owner, second_ask.clone(), second_preview).await,
        Err(refusal("Sharing changed since the preview; review again."))
    );
    assert_eq!(store.event_count(), written);

    // The share made before the revocation stays readable; a new one is the
    // refusal of any material that cannot be selected.
    let read = received(Some(observer)).await.expect("still readable");
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].content.body, STORED);
    for item in [material, second] {
        // The registrant is told the scope was revoked; no one else is told
        // anything.
        assert_eq!(
            preview_of(owner, request(item, vec![consultant])).await,
            Err(refusal(
                ideapot_wire::connector::ONLINE_IMPORT_SCOPE_REVOKED
            )),
            "{item}"
        );
        assert_eq!(
            preview_of(consultant, request(item, vec![owner])).await,
            Err(not_found.clone()),
            "{item}"
        );
    }
    assert!(received(Some(consultant)).await.expect("member").is_empty());
}
