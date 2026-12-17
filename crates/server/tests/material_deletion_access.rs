// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The deletion request at the delivery boundary: session-bound authority,
//! the recovery record as a precondition, and what each caller can read back.
#![cfg(feature = "server")]

use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    routing::{get, post},
    Router,
};
use ideapot_application::RecoveryRecordPort;
use ideapot_application::{
    canonicalize, erase_requested, handle_membership, handle_open_topic,
    ports::{
        identity::{with_request_principal, RequestIdentity},
        RecoveryRecordError,
    },
    services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        connector_stub::seed_connector_material,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        recovery_memory::MemoryRecoveryRecord,
        render_stub::StubContentRenderPort,
    },
    AiSessionEvent, CommitBatch, CommitPort, ContentRef, ContentWrite, DomainEvent,
    ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, LedgerReaderPort, MaterialCitation,
    MembershipAction, MembershipRequest, ModelAnswer, OpenTopicRequest, Principal,
    RecordedDomainEvent, RecordingCommitPort, RemovalTargets, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Uuid,
};
use ideapot_server::attachments::{original, upload, ORIGINAL_PATH, UPLOAD_PATH};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::load_topic_ai,
    sharing::{preview_sharing, read_received_shares, share_selected_items},
    workbench::{
        read_topic_workbench, read_workbench_material, read_workbench_material_state,
        submit_workbench,
    },
};
use ideapot_wire::workbench::*;
use ideapot_wire::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use tower::ServiceExt;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

async fn submit(
    who: Uuid,
    command_id: Uuid,
    topic_id: Uuid,
    action: WorkbenchActionWire,
) -> Result<WorkbenchResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_workbench(WorkbenchCommandWire {
            command_id,
            topic_id,
            action,
        }),
    )
    .await
}

fn memo(title: &str, audience: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "memo.md".into(),
        title: title.into(),
        body: format!("# {title} body"),
        audience: audience.into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: None,
        interpretation: None,
        position: None,
        offline: None,
    }
}

fn delete(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    }
}

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj << /Type /Catalog >> endobj\ntrailer << >>\n%%EOF\n";

fn router() -> Router {
    Router::new()
        .route(UPLOAD_PATH, post(upload))
        .route(ORIGINAL_PATH, get(original))
}

async fn route(who: Option<Uuid>, request: Request<Body>) -> (StatusCode, Vec<u8>) {
    let response = with_request_principal(who.map(actor), router().oneshot(request))
        .await
        .expect("router is infallible");
    let (parts, body) = response.into_parts();
    (
        parts.status,
        to_bytes(body, usize::MAX).await.expect("body").to_vec(),
    )
}

async fn download(who: Uuid, topic: Uuid, material: Uuid) -> (StatusCode, Vec<u8>) {
    route(
        Some(who),
        Request::builder()
            .uri(format!("/api/topics/{topic}/materials/{material}/original"))
            .body(Body::empty())
            .expect("request"),
    )
    .await
}

static SEEDS: AtomicU64 = AtomicU64::new(1);

/// Commits `events` to `stream` as the ledger fixture of a read test.
async fn seed(
    store: &MemoryCommitPort,
    by: Uuid,
    stream: Uuid,
    events: Vec<DomainEvent>,
    writes: Vec<ContentWrite>,
) {
    let version = store.load_events(stream).await.expect("stream").len() as u64;
    let command = Uuid::from_u128(0x8300_0000 + u128::from(SEEDS.fetch_add(1, Ordering::SeqCst)));
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            events: events
                .into_iter()
                .enumerate()
                .map(|(index, event)| RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: Uuid::from_u128(command.as_u128() * 100 + index as u128),
                        causation_id: command,
                        correlation_id: command,
                        actor: actor(by).actor,
                        recorded_at: 1,
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                })
                .collect(),
            content_writes: writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: by,
                    command_type: "SeedFixture".into(),
                    scope_marker: stream.to_string(),
                    key: command,
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("seed");
}

fn reference(id: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    }
}

/// The stored body of a material's registration.
async fn body_ref(store: &MemoryCommitPort, material: Uuid) -> ContentRef {
    store
        .load_events(material)
        .await
        .expect("material stream")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event) => Some(event.body),
            _ => None,
        })
        .expect("registered")
}

fn model_answer(text: &str) -> String {
    let mut answer = ModelAnswer::withheld();
    answer.stale.clear();
    answer.evidence = vec![text.into()];
    serde_json::to_string(&answer).expect("encode answer")
}

fn used(recipient: Uuid, output: ContentRef, used_content: Vec<ContentRef>) -> DomainEvent {
    DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
        output_id: output,
        purpose: "deletion-test".into(),
        facilitation_mode: None,
        recipient_id: recipient,
        model_id: "fixture".into(),
        assembly_version: "fixture".into(),
        used_content,
        used_event_ids: Vec::new(),
        authorization_position: 0,
        excluded_count: 0,
        excluded_reason: String::new(),
    })
}

/// One answered question on `session`, recorded as used `content`.
fn turn(
    session: Uuid,
    who: Uuid,
    id: u128,
    content: ContentRef,
    text: &str,
) -> (Vec<DomainEvent>, Vec<ContentWrite>) {
    (
        vec![
            DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
                session_id: session,
                owner_id: who,
                question: reference(id),
                answer: reference(id + 1),
            }),
            used(who, reference(id + 1), vec![content]),
        ],
        vec![
            ContentWrite {
                reference: reference(id),
                body: format!("Question {id:x}"),
            },
            ContentWrite {
                reference: reference(id + 1),
                body: model_answer(text),
            },
        ],
    )
}

/// A summary of `turns` and one `material` version.
fn summary(
    session: Uuid,
    who: Uuid,
    id: u128,
    turns: Vec<ContentRef>,
    material: Uuid,
    text: &str,
) -> (Vec<DomainEvent>, Vec<ContentWrite>) {
    (
        vec![
            DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
                session_id: session,
                owner_id: who,
                summary_id: Uuid::from_u128(id),
                turns: turns.clone(),
                materials: vec![MaterialCitation {
                    material_id: material,
                    version: 1,
                }],
                output: reference(id + 1),
            }),
            used(who, reference(id + 1), turns),
        ],
        vec![ContentWrite {
            reference: reference(id + 1),
            body: model_answer(text),
        }],
    )
}

async fn open_session(
    store: &MemoryCommitPort,
    topic: Uuid,
    session: Uuid,
    who: Uuid,
    mut then: Vec<(Vec<DomainEvent>, Vec<ContentWrite>)>,
) {
    let (title, purpose) = store
        .load_events(topic)
        .await
        .expect("topic stream")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::TopicOpened(event) => Some((event.title, event.purpose)),
            _ => None,
        })
        .expect("topic opened");
    let mut events = vec![DomainEvent::AiSession(AiSessionEvent::SessionOpened {
        session_id: session,
        topic_id: topic,
        owner_id: who,
        title,
        purpose,
        question_limit: 10,
    })];
    let mut writes = Vec::new();
    for (more, content) in then.drain(..) {
        events.extend(more);
        writes.extend(content);
    }
    seed(store, who, session, events, writes).await;
}

/// What `who`'s own session read returns, as the bytes a browser gets.
async fn session_of(who: Uuid, topic: Uuid) -> ideapot_wire::AiSessionWire {
    with_request_principal(Some(actor(who)), load_topic_ai(topic.to_string()))
        .await
        .expect("session read")
        .3
        .expect("a session")
}

async fn shares_of(who: Uuid, topic: Uuid) -> Vec<ideapot_wire::SharedItemWire> {
    with_request_principal(Some(actor(who)), read_received_shares(topic))
        .await
        .expect("received shares")
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("encode")
}

#[tokio::test]
async fn the_request_is_judged_by_the_session_and_recorded_before_it_is_accepted() {
    let [owner, member, admin, outsider] = [20, 21, 22, 23].map(Uuid::from_u128);
    let store = Arc::new(MemoryCommitPort::default());
    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder.init(Uuid::from_u128(0x5002)).await.unwrap();
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Deletion topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    for who in [member, admin] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &actor(owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: who,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("admit");
    }
    designate_sharing_admin(
        SharingPolicyCommandPorts {
            commit: store.as_ref(),
            ledger: store.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        admin,
        true,
        Uuid::now_v7(),
    )
    .await
    .expect("designate administrator");
    let (writer, reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(reader),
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
        topic_commit: Some(Arc::new(RecordingCommitPort::new(
            store.clone(),
            recorder.clone(),
        ))),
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

    let target = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Target memo", "Topic members"),
    )
    .await
    .expect("target")
    .target_id;
    let control = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Control memo", "Topic members"),
    )
    .await
    .expect("control")
    .target_id;
    let hidden = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Hidden sentinel", "Only me"),
    )
    .await
    .expect("hidden")
    .target_id;
    let third = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Third memo", "Topic members"),
    )
    .await
    .expect("third")
    .target_id;

    // A reader, a stranger and an administrator who cannot see the material
    // are refused alike, and the refusal is the one a missing material gets.
    let events = store.events().len();
    let missing = submit(
        member,
        Uuid::now_v7(),
        topic,
        delete(Uuid::from_u128(0xdead)),
    )
    .await
    .expect_err("missing material")
    .to_string();
    for (who, material) in [
        (member, target),
        (outsider, target),
        (admin, hidden),
        (member, hidden),
    ] {
        let refused = submit(who, Uuid::now_v7(), topic, delete(material))
            .await
            .expect_err("refused")
            .to_string();
        assert_eq!(refused, missing);
        assert!(!refused.contains("Hidden sentinel"));
    }
    assert_eq!(store.events().len(), events);
    assert!(recorder.appended_effects().is_empty());

    // The registrant and the administrator are accepted; both are recorded.
    let key = Uuid::now_v7();
    let accepted = submit(owner, key, topic, delete(target))
        .await
        .expect("registrant request");
    assert_eq!(accepted.target_id, target);
    assert_eq!(
        submit(owner, key, topic, delete(target)).await.unwrap(),
        accepted,
        "a lost response is confirmed by the same request"
    );
    submit(admin, Uuid::now_v7(), topic, delete(control))
        .await
        .expect("administrator request");
    assert_eq!(recorder.appended_effects().len(), 2);

    // What each session reads back.
    let owner_view =
        with_request_principal(Some(actor(owner)), read_topic_workbench(topic.to_string()))
            .await
            .expect("owner view");
    assert_eq!(
        owner_view
            .pending_deletions
            .iter()
            .map(|row| row.material_id)
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from([target, control])
    );
    let reader_view =
        with_request_principal(Some(actor(member)), read_topic_workbench(topic.to_string()))
            .await
            .expect("member view");
    assert!(reader_view.pending_deletions.is_empty());
    let reader_json = serde_json::to_string(&reader_view).unwrap();
    for blocked in [target, control] {
        assert!(!reader_json.contains(&blocked.to_string()));
    }
    for (who, expected_pending) in [(owner, true), (admin, true), (member, false)] {
        let read = with_request_principal(
            Some(actor(who)),
            read_workbench_material_state(topic.to_string(), target.to_string(), None),
        )
        .await;
        if expected_pending {
            let pending = read.expect("progress");
            assert_eq!(
                pending,
                MaterialReadWire::Pending {
                    material_id: target
                }
            );
            assert!(!serde_json::to_string(&pending)
                .unwrap()
                .contains("Target memo"));
        } else {
            let error = read.expect_err("no text").to_string();
            assert!(!error.contains("Target memo"));
        }
        // The plain detail read never carries a blocked material's text.
        let plain = with_request_principal(
            Some(actor(who)),
            read_workbench_material(topic.to_string(), target.to_string(), Some(1)),
        )
        .await;
        assert!(plain.is_err());
    }

    // The recovery record failing: nothing is accepted and nothing is written;
    // the same command goes through once it recovers.
    let events = store.events().len();
    let effects = recorder.appended_effects().len();
    recorder.fail_next_appends(1, RecoveryRecordError::Unavailable("down".into()));
    let retry_key = Uuid::now_v7();
    let failed = submit(owner, retry_key, topic, delete(third))
        .await
        .expect_err("record down");
    assert!(!failed.to_string().contains("Third memo"));
    assert_eq!(store.events().len(), events);
    assert_eq!(recorder.appended_effects().len(), effects);
    submit(owner, retry_key, topic, delete(third))
        .await
        .expect("retry once the record is back");
    assert_eq!(recorder.appended_effects().len(), effects + 1);
    // Files and offline records: the registrant and an administrator are
    // accepted, the original is then unreadable, and everyone else is refused
    // as for text.
    let uploaded = {
        let (status, body) = route(
            Some(owner),
            Request::builder()
                .method("POST")
                .uri(format!("/api/topics/{topic}/attachments?filename=plan.pdf"))
                .body(Body::from(PDF.to_vec()))
                .expect("request"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        serde_json::from_slice::<MaterialAttachmentWire>(&body).expect("attachment wire")
    };
    let pdf = submit(
        owner,
        Uuid::now_v7(),
        topic,
        WorkbenchActionWire::RegisterMaterial {
            filename: "plan.pdf".into(),
            title: "Pdf plan".into(),
            body: String::new(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: Some(uploaded),
            interpretation: None,
            position: None,
            offline: None,
        },
    )
    .await
    .expect("pdf")
    .target_id;
    let offline = submit(
        owner,
        Uuid::now_v7(),
        topic,
        WorkbenchActionWire::RegisterMaterial {
            filename: String::new(),
            title: "Prep meeting".into(),
            body: String::new(),
            audience: "Topic members".into(),
            original_location: Some("Meeting room notebook".into()),
            source_revision: None,
            authored_at_micros: Some(1_698_000_000_000_000),
            attachment: None,
            interpretation: None,
            position: None,
            offline: Some(OfflineRecordWire {
                kind: "Record".into(),
                participation_context: "junho (owner), jimin (product)".into(),
                quote: Some("Offline sentinel quote".into()),
                interpretation: None,
                reason: None,
            }),
        },
    )
    .await
    .expect("offline")
    .target_id;
    for who in [owner, member] {
        let (status, body) = download(who, topic, pdf).await;
        assert_eq!((status, body.as_slice()), (StatusCode::OK, PDF));
    }
    let (missing_status, missing_body) = download(owner, topic, Uuid::now_v7()).await;
    assert_eq!(missing_status, StatusCode::NOT_FOUND);
    let events = store.event_count();
    let effects = recorder.appended_effects().len();
    for (who, material) in [
        (member, pdf),
        (outsider, pdf),
        (member, offline),
        (outsider, offline),
    ] {
        let refused = submit(who, Uuid::now_v7(), topic, delete(material))
            .await
            .expect_err("refused")
            .to_string();
        assert_eq!(refused, missing, "refused as for text");
    }
    assert_eq!(store.event_count(), events);
    assert_eq!(recorder.appended_effects().len(), effects);
    submit(owner, Uuid::now_v7(), topic, delete(pdf))
        .await
        .expect("the registrant asks to delete a file");
    submit(admin, Uuid::now_v7(), topic, delete(offline))
        .await
        .expect("an administrator asks to delete an offline record");
    assert_eq!(recorder.appended_effects().len(), effects + 2);
    for who in [owner, admin, member, outsider] {
        assert_eq!(
            download(who, topic, pdf).await,
            (missing_status, missing_body.clone()),
            "the original is refused like a missing one"
        );
    }
    assert_eq!(
        with_request_principal(
            Some(actor(owner)),
            read_workbench_material_state(topic.to_string(), offline.to_string(), None),
        )
        .await
        .expect("progress"),
        MaterialReadWire::Pending {
            material_id: offline
        }
    );
    let member_json = json(
        &with_request_principal(Some(actor(member)), read_topic_workbench(topic.to_string()))
            .await
            .expect("member view"),
    );
    for hidden in [
        pdf.to_string(),
        offline.to_string(),
        "Offline sentinel quote".to_owned(),
    ] {
        assert!(!member_json.contains(&hidden), "{hidden}");
    }
    let error = with_request_principal(
        Some(actor(member)),
        read_workbench_material_state(topic.to_string(), offline.to_string(), None),
    )
    .await
    .expect_err("no text")
    .to_string();
    assert!(!error.contains("Offline sentinel quote"));

    // A connector material is asked about like any other: its registrant is
    // accepted, while an administrator who cannot read it (the material is the
    // registrant's own) is refused like a missing one. Afterwards its text is
    // unreadable and only its progress is shown.
    let connector = Uuid::from_u128(0x8310);
    seed_connector_material(
        store.as_ref(),
        store.as_ref(),
        topic,
        connector,
        owner,
        "Design doc",
        "Stored design text",
    )
    .await;
    let events = store.event_count();
    let effects = recorder.appended_effects().len();
    for who in [admin, member, outsider] {
        assert_eq!(
            submit(who, Uuid::now_v7(), topic, delete(connector))
                .await
                .expect_err("connector")
                .to_string(),
            missing
        );
    }
    assert_eq!(store.event_count(), events);
    assert_eq!(recorder.appended_effects().len(), effects);
    submit(owner, Uuid::now_v7(), topic, delete(connector))
        .await
        .expect("the registrant asks to delete a connector material");
    assert_eq!(recorder.appended_effects().len(), effects + 1);
    assert_eq!(
        with_request_principal(
            Some(actor(owner)),
            read_workbench_material_state(topic.to_string(), connector.to_string(), None),
        )
        .await
        .expect("progress"),
        MaterialReadWire::Pending {
            material_id: connector
        }
    );
    for who in [admin, member] {
        let error = with_request_principal(
            Some(actor(who)),
            read_workbench_material_state(topic.to_string(), connector.to_string(), None),
        )
        .await
        .expect_err("not theirs to read")
        .to_string();
        assert!(!error.contains("Stored design text"));
    }
    let member_json = json(
        &with_request_principal(Some(actor(member)), read_topic_workbench(topic.to_string()))
            .await
            .expect("member view"),
    );
    assert!(!member_json.contains(&connector.to_string()));

    // Outputs that carry the text of a material: only another member's
    // Only-me copy rests on `private`, so the requester and a third member read
    // exactly what they read before.
    let [private, copied, plain] = ["Private memo", "Copied memo", "Plain memo"].map(|title| {
        let title = title.to_owned();
        async move {
            submit(owner, Uuid::now_v7(), topic, memo(&title, "Topic members"))
                .await
                .expect("memo")
                .target_id
        }
    });
    let (private, copied, plain) = (private.await, copied.await, plain.await);
    let (private_body, copied_body, plain_body) = (
        body_ref(&store, private).await,
        body_ref(&store, copied).await,
        body_ref(&store, plain).await,
    );
    let (owner_session, admin_session, member_session) = (
        Uuid::from_u128(0x8320),
        Uuid::from_u128(0x8321),
        Uuid::from_u128(0x8322),
    );
    let (kept, kept_summary) = (0x8330, 0x8340);
    open_session(
        &store,
        topic,
        owner_session,
        owner,
        vec![
            turn(
                owner_session,
                owner,
                kept,
                plain_body.clone(),
                "Plain answer",
            ),
            summary(
                owner_session,
                owner,
                kept_summary,
                vec![reference(kept + 1)],
                plain,
                "Plain summary",
            ),
        ],
    )
    .await;
    open_session(
        &store,
        topic,
        admin_session,
        admin,
        vec![turn(
            admin_session,
            admin,
            0x8350,
            plain_body,
            "Admin answer",
        )],
    )
    .await;
    open_session(
        &store,
        topic,
        member_session,
        member,
        vec![turn(
            member_session,
            member,
            0x8360,
            private_body,
            "Private answer from the memo",
        )],
    )
    .await;
    let owner_before = json(&session_of(owner, topic).await);
    let admin_before = json(&session_of(admin, topic).await);
    let admin_shares_before = json(&shares_of(admin, topic).await);
    assert!(json(&session_of(member, topic).await).contains("Private answer from the memo"));
    submit(owner, Uuid::now_v7(), topic, delete(private))
        .await
        .expect("request on the material under a private copy");
    assert_eq!(json(&session_of(owner, topic).await), owner_before);
    assert_eq!(json(&session_of(admin, topic).await), admin_before);
    assert_eq!(json(&shares_of(admin, topic).await), admin_shares_before);
    let own = session_of(member, topic).await;
    assert_eq!(
        own.turns[0].answer,
        ideapot_wire::AiAnswerWire::withheld(vec![
            ideapot_wire::AiStaleReasonWire::SourceDeletionRequested
        ])
    );
    assert!(!json(&own).contains("Private answer from the memo"));

    // The owner's answer and summary on `copied`, shared before the request.
    let (answer, answer_summary) = (0x8370, 0x8380);
    let (events, writes) = turn(
        owner_session,
        owner,
        answer,
        copied_body,
        "Answer from the copied memo",
    );
    let (more, more_writes) = summary(
        owner_session,
        owner,
        answer_summary,
        vec![reference(answer + 1)],
        copied,
        "Summary of the copied memo",
    );
    seed(
        &store,
        owner,
        owner_session,
        [events, more].concat(),
        [writes, more_writes].concat(),
    )
    .await;
    let items = vec![
        ShareSelectionWire::Turn {
            session_id: owner_session,
            turn_id: reference(answer + 1).content_id,
        },
        ShareSelectionWire::Summary {
            session_id: owner_session,
            summary_id: Uuid::from_u128(answer_summary),
        },
        ShareSelectionWire::Turn {
            session_id: owner_session,
            turn_id: reference(kept + 1).content_id,
        },
        ShareSelectionWire::Summary {
            session_id: owner_session,
            summary_id: Uuid::from_u128(kept_summary),
        },
    ];
    let preview = with_request_principal(
        Some(actor(owner)),
        preview_sharing(SharingPreviewRequestWire {
            topic_id: topic,
            items: items.clone(),
            recipients: vec![member],
        }),
    )
    .await
    .expect("preview before the request");
    with_request_principal(
        Some(actor(owner)),
        share_selected_items(ShareItemsWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            items,
            recipients: vec![member],
            expected_versions: preview.expected_versions,
        }),
    )
    .await
    .expect("share before the request");
    let received_before = shares_of(member, topic).await;
    assert_eq!(received_before.len(), 4);
    let owner_before = session_of(owner, topic).await;
    let admin_before = json(&session_of(admin, topic).await);
    submit(admin, Uuid::now_v7(), topic, delete(copied))
        .await
        .expect("an administrator asks about the copied material");

    let owner_after = session_of(owner, topic).await;
    let withheld = ideapot_wire::AiAnswerWire::withheld(vec![
        ideapot_wire::AiStaleReasonWire::SourceDeletionRequested,
    ]);
    let turn_at = |session: &ideapot_wire::AiSessionWire, id: u128| {
        session
            .turns
            .iter()
            .find(|turn| turn.turn_id == reference(id + 1).content_id.to_string())
            .cloned()
            .expect("turn")
    };
    let summary_at = |session: &ideapot_wire::AiSessionWire, id: u128| {
        session
            .summaries
            .iter()
            .find(|summary| summary.summary_id == Uuid::from_u128(id).to_string())
            .cloned()
            .expect("summary")
    };
    assert_eq!(turn_at(&owner_after, answer).answer, withheld);
    let summary_after = summary_at(&owner_after, answer_summary);
    assert_eq!(summary_after.answer, Some(withheld.clone()));
    assert_eq!(
        summary_after.stale,
        vec![ideapot_wire::AiStaleReasonWire::SourceDeletionRequested]
    );
    assert!(summary_after.inputs.is_empty());
    assert_eq!(
        json(&turn_at(&owner_after, kept)),
        json(&turn_at(&owner_before, kept)),
        "an unrelated output is unchanged byte for byte"
    );
    assert_eq!(
        json(&summary_at(&owner_after, kept_summary)),
        json(&summary_at(&owner_before, kept_summary))
    );
    let owner_text = json(&owner_after);
    for hidden in ["Answer from the copied memo", "Summary of the copied memo"] {
        assert!(!owner_text.contains(hidden), "{hidden}");
    }

    // The member who received them gets no text and the one reason; the
    // unrelated shares are the same bytes.
    let received_after = shares_of(member, topic).await;
    assert_eq!(received_after.len(), 4);
    for (before, after) in received_before.iter().zip(&received_after) {
        let copy = after.content.answer.as_ref() == Some(&withheld);
        let same = json(before) == json(after);
        assert_ne!(copy, same, "a share is either withheld or unchanged");
        if copy {
            assert_eq!(
                after.content.stale,
                vec![ideapot_wire::AiStaleReasonWire::SourceDeletionRequested]
            );
            assert!(after.content.inputs.is_empty());
        }
    }
    assert_eq!(
        received_after
            .iter()
            .filter(|item| item.content.answer.as_ref() == Some(&withheld))
            .count(),
        2
    );
    let received_text = json(&received_after);
    for hidden in [
        "Answer from the copied memo",
        "Summary of the copied memo",
        "Copied memo",
    ] {
        assert!(!received_text.contains(hidden), "{hidden}");
    }
    assert_eq!(json(&session_of(admin, topic).await), admin_before);

    // The copies are then taken out of the store. Every reader gets the same
    // bytes as before: the stored text they were already denied is gone, and
    // an unrelated output still reads.
    let cause = store
        .load_events(copied)
        .await
        .expect("material stream")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialDeletionRequested(_) => Some(recorded.header.event_id),
            _ => None,
        })
        .expect("the request is in the stream");
    let snapshot = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic");
    let trace = RemovalTargets::trace(&snapshot, store.as_ref(), cause)
        .await
        .expect("trace")
        .expect("the request is in the snapshot");
    let report = erase_requested(store.as_ref(), &trace).await;
    assert!(report.texts_removed(), "{report:?}");
    for output in [reference(answer + 1), reference(answer_summary + 1)] {
        assert_eq!(store.content(&output), None, "an erased output");
    }
    assert!(store.content(&reference(kept + 1)).is_some());
    assert_eq!(json(&session_of(owner, topic).await), json(&owner_after));
    assert_eq!(json(&shares_of(member, topic).await), json(&received_after));
    assert_eq!(json(&session_of(admin, topic).await), admin_before);
    assert!(json(&session_of(member, topic).await).contains("\"turns\""));
    let own_shares = with_request_principal(
        Some(actor(owner)),
        ideapot_web::sharing::read_own_shares(topic),
    )
    .await
    .expect("own shares");
    let own_text = json(&own_shares);
    assert!(!own_text.contains("Answer from the copied memo"));
}
