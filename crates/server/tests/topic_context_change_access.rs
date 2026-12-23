// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Real revision commands through request-scoped delivery and recipient-filtered SSE.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use axum::{
    body::{to_bytes, Body},
    http::{HeaderMap, HeaderValue, Request, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Extension, Router,
};
use ideapot_adapters::cursor::ChaChaCursorToken;
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::{
        identity::{with_request_principal, RequestIdentity},
        CursorTokenPort,
    },
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        identity_stub::DevStubIdentity,
        render_stub::StubContentRenderPort,
    },
    MembershipAction, MembershipRequest, OpenTopicRequest, Principal, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_server::{
    attachments::{original, upload, ORIGINAL_PATH, UPLOAD_PATH},
    sse::{subscribe, SseHub, SseState},
};
use ideapot_web::{
    agreement::read_topic_agreement,
    app_state::{init_app_state, AppState},
    sharing::{preview_sharing, read_received_shares, share_selected_items, stop_selected_share},
    understanding::{read_topic_understanding, submit_understanding},
    workbench::{read_topic_workbench, read_workbench_material, submit_workbench},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire, StopSharingWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{
        MaterialAttachmentWire, MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire,
        WorkbenchResultWire,
    },
    ChangeKind, ChangeNotificationWire,
};
use std::{sync::Arc, time::Duration};
use support::refusal::refusal;
use tokio_stream::StreamExt;
use tower::ServiceExt;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}
async fn workbench(
    who: Uuid,
    topic_id: Uuid,
    action: WorkbenchActionWire,
) -> Result<WorkbenchResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id,
            action,
        }),
    )
    .await
}
async fn understanding(
    who: Uuid,
    topic_id: Uuid,
    action: UnderstandingActionWire,
) -> WorkbenchResultWire {
    with_request_principal(
        Some(actor(who)),
        submit_understanding(UnderstandingCommandWire {
            command_id: Uuid::now_v7(),
            topic_id,
            action,
        }),
    )
    .await
    .expect("understanding command")
}
fn material(title: &str, body: &str, audience: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "memo.md".into(),
        title: title.into(),
        body: body.into(),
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
fn revision(material_id: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseMaterial {
        material_id,
        version: 1,
        filename: "memo.md".into(),
        body: "# Revised public evidence".into(),
        reason: "Public revision reason".into(),
        attachment: None,
        interpretation: None,
        position: None,
    }
}

async fn attachment_request(who: Uuid, request: Request<Body>) -> (StatusCode, Vec<u8>) {
    let response = with_request_principal(
        Some(actor(who)),
        Router::new()
            .route(UPLOAD_PATH, post(upload))
            .route(ORIGINAL_PATH, get(original))
            .oneshot(request),
    )
    .await
    .expect("attachment route");
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("attachment response")
        .to_vec();
    (status, body)
}

async fn upload_private_pdf(
    who: Uuid,
    topic: Uuid,
    bytes: &'static [u8],
) -> MaterialAttachmentWire {
    let (status, body) = attachment_request(
        who,
        Request::builder()
            .method("POST")
            .uri(format!(
                "/api/topics/{topic}/attachments?filename=private.pdf"
            ))
            .body(Body::from(bytes))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    serde_json::from_slice(&body).expect("uploaded private PDF")
}

async fn original_version(
    who: Uuid,
    topic: Uuid,
    material: Uuid,
    version: Option<u64>,
) -> (StatusCode, Vec<u8>) {
    let query = version.map(|v| format!("?version={v}")).unwrap_or_default();
    attachment_request(
        who,
        Request::builder()
            .uri(format!(
                "/api/topics/{topic}/materials/{material}/original{query}"
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await
}

async fn share_private(owner: Uuid, member: Uuid, topic: Uuid, material: Uuid) -> Uuid {
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = with_request_principal(
        Some(actor(owner)),
        preview_sharing(SharingPreviewRequestWire {
            topic_id: topic,
            items: items.clone(),
            recipients: vec![member],
        }),
    )
    .await
    .expect("private material sharing preview");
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
    .expect("share private material")[0]
}

async fn stop_private(owner: Uuid, topic: Uuid, share: Uuid) {
    with_request_principal(
        Some(actor(owner)),
        stop_selected_share(StopSharingWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            share_id: share,
        }),
    )
    .await
    .expect("stop private material share");
}

async fn serialized_records(who: Uuid, topic: Uuid) -> String {
    let workbench =
        with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
            .await
            .expect("workbench records");
    let understanding = with_request_principal(
        Some(actor(who)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("understanding records");
    let agreement =
        with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string()))
            .await
            .expect("agreement records");
    serde_json::to_string(&(workbench, understanding, agreement)).unwrap()
}
// Inspect the raw JSON shape before decoding the notification DTO.
// Decode only keys for the shape assertion; never use an untyped JSON value.
async fn notification(body: &mut axum::body::BodyDataStream) -> ChangeNotificationWire {
    let bytes = tokio::time::timeout(Duration::from_secs(1), body.next())
        .await
        .expect("SSE delivery deadline")
        .expect("open SSE stream")
        .expect("SSE bytes");
    let text = std::str::from_utf8(&bytes).expect("UTF-8 SSE");
    assert!(text.contains("event: change\n"), "{text}");
    let id = text
        .lines()
        .find_map(|line| line.strip_prefix("id: "))
        .expect("event ID");
    let data = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .expect("event data");
    let fields: std::collections::BTreeMap<String, serde::de::IgnoredAny> =
        serde_json::from_str(data).expect("notification JSON object");
    assert_eq!(
        fields.keys().map(String::as_str).collect::<Vec<_>>(),
        ["cursor", "kind", "schema_version", "topic_id"]
    );
    let wire: ChangeNotificationWire = serde_json::from_str(data).expect("notification DTO");
    assert_eq!(id, wire.cursor);
    assert!(
        id.parse::<u64>().is_err(),
        "ledger positions must remain opaque"
    );
    for protected in [
        "PRIVATE_",
        "Public revision reason",
        "Revised public evidence",
        "alignment_id",
        "material_id",
    ] {
        assert!(!data.contains(protected), "notification leaked {protected}");
    }
    wire
}

#[tokio::test]
async fn revision_delivery_filters_serialized_records_errors_and_sse_per_recipient() {
    let owner = Uuid::from_u128(20);
    let member = Uuid::from_u128(21);
    let peer = Uuid::from_u128(22);
    let outsider = Uuid::from_u128(23);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [(owner, "junho"), (member, "jimin"), (peer, "minseo")] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let extraction = Arc::new(
        ideapot_application::testkit::extraction_stub::StubExtractionPort::with_outcome(
            ideapot_application::ports::extraction::ExtractionOutcome::Extracted {
                text: "PRIVATE_BODY".into(),
            },
        ),
    );
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Context revision".into(),
            purpose: "Review changed evidence".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    for member_id in [member, peer] {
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
        .expect("admit member");
    }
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
        cursor: Arc::new(ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(store.clone()),
        topic_content: Some(store.clone()),
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: Some(Arc::new(
            ideapot_application::testkit::notification_reads::NotificationReads::default(),
        )),
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(extraction.clone()),
        connector: None,
    });
    let shared = workbench(
        owner,
        topic,
        material("Public memo", "# Original public evidence", "Topic members"),
    )
    .await
    .expect("shared material")
    .target_id;
    const PRIVATE_V1: &[u8] = b"%PDF-1.7\nPRIVATE_ORIGINAL_V1\n%%EOF\n";
    const PRIVATE_V2: &[u8] = b"%PDF-1.7\nPRIVATE_ORIGINAL_V2\n%%EOF\n";
    let attachment = upload_private_pdf(owner, topic, PRIVATE_V1).await;
    let private = workbench(
        owner,
        topic,
        WorkbenchActionWire::RegisterMaterial {
            filename: "private.pdf".into(),
            title: "PRIVATE_TITLE".into(),
            body: String::new(),
            audience: "Only me".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: Some(attachment),
            interpretation: None,
            position: None,
            offline: None,
        },
    )
    .await
    .expect("private material")
    .target_id;
    let mut cited_claims = Vec::new();
    let share = share_private(owner, member, topic, private).await;
    for who in [owner, member] {
        cited_claims.push(
            workbench(
                who,
                topic,
                WorkbenchActionWire::RecordClaim {
                    body: "A judgment citing private evidence".into(),
                    form: "Claim".into(),
                    state: "Uncertainty".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: private,
                        version: 1,
                    }],
                    condition: None,
                    scope: None,
                    review_result: None,
                    interprets: Vec::new(),
                },
            )
            .await
            .expect("claim citing accessible private material")
            .target_id,
        );
    }
    stop_private(owner, topic, share).await;
    let question = understanding(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "What changed?".into(),
        },
    )
    .await
    .target_id;
    let version = with_request_principal(
        Some(actor(member)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("topic version")
    .topic_version;
    let mut checks = Vec::new();
    for (who, answer, reason) in [
        (member, "PRIVATE_MEMBER_ANSWER", "PRIVATE_MEMBER_REASON"),
        (peer, "PRIVATE_PEER_ANSWER", "PRIVATE_PEER_REASON"),
    ] {
        checks.push(
            understanding(
                who,
                topic,
                UnderstandingActionWire::RecordAlignment {
                    topic_version: version,
                    answers: vec![KeyQuestionAnswerInputWire {
                        question_id: question,
                        answer: answer.into(),
                        meaning_unclear: false,
                    }],
                    reason: reason.into(),
                    personal: None,
                },
            )
            .await
            .target_id,
        );
    }
    let before = store
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap()
        .access
        .authorization_position;
    let result = workbench(owner, topic, revision(shared))
        .await
        .expect("revision");
    let response = serde_json::to_string(&result).expect("serialized result");
    let object: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&response).expect("receipt contains opaque string fields only");
    assert_eq!(
        object.len(),
        2,
        "revision receipt cannot reveal invalidation counts or targets"
    );
    assert_eq!(object["target_id"], shared.to_string());
    assert!(object.contains_key("cursor"));
    for (who, own, other) in [(member, checks[0], checks[1]), (peer, checks[1], checks[0])] {
        let view = with_request_principal(
            Some(actor(who)),
            read_topic_understanding(topic.to_string()),
        )
        .await
        .expect("own understanding");
        assert_eq!(view.my_checks.len(), 1);
        assert_eq!(view.my_checks[0].alignment_id, own);
        let invalidation = view.my_checks[0]
            .invalidation
            .as_ref()
            .expect("own invalidation");
        assert_eq!(invalidation.topic_version, version + 1);
        assert_eq!(invalidation.material_id, shared);
        assert_eq!(invalidation.material_title, "Public memo");
        assert_eq!(
            (invalidation.previous_version, invalidation.version),
            (1, 2)
        );
        assert_eq!(invalidation.reason, "Public revision reason");
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains(&other.to_string()));
        assert!(!json.contains(if who == member {
            "PRIVATE_PEER"
        } else {
            "PRIVATE_MEMBER"
        }));
    }
    for who in [owner, member, peer] {
        let workbench =
            with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
                .await
                .expect("workbench view");
        let material = workbench
            .materials
            .iter()
            .find(|m| m.material_id == shared)
            .expect("public material");
        assert_eq!(material.version, 2);
        assert_eq!(material.can_revise, who == owner);
        assert_eq!(material.versions.len(), 2);
        assert_eq!(material.versions[0].reason, None);
        assert_eq!(
            material.versions[1].reason.as_deref(),
            Some("Public revision reason")
        );
        let understanding = with_request_principal(
            Some(actor(who)),
            read_topic_understanding(topic.to_string()),
        )
        .await
        .expect("understanding view");
        let agreement =
            with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string()))
                .await
                .expect("agreement view");
        let json = serde_json::to_string(&(workbench, understanding, agreement)).unwrap();
        if who != owner {
            for secret in ["PRIVATE_TITLE", "PRIVATE_BODY", &private.to_string()] {
                assert!(!json.contains(secret));
            }
        } else {
            for secret in [
                "PRIVATE_MEMBER",
                "PRIVATE_PEER",
                &checks[0].to_string(),
                &checks[1].to_string(),
            ] {
                assert!(
                    !json.contains(secret),
                    "registrant cannot see another member's invalidation"
                );
            }
        }
    }
    for (requested, expected_body) in [
        (Some(1), "# Original public evidence"),
        (Some(2), "# Revised public evidence"),
        (None, "# Revised public evidence"),
    ] {
        let detail = with_request_principal(
            Some(actor(member)),
            read_workbench_material(topic.to_string(), shared.to_string(), requested),
        )
        .await
        .expect("authorized version detail");
        assert!(serde_json::to_string(&detail)
            .unwrap()
            .contains(expected_body));
    }
    // Existing-but-denied and absent resources have exactly the same public error.
    for requested in [None, Some(1), Some(2)] {
        let denied = with_request_principal(
            Some(actor(member)),
            read_workbench_material(topic.to_string(), private.to_string(), requested),
        )
        .await
        .expect_err("private material denied")
        .to_string();
        let missing = with_request_principal(
            Some(actor(member)),
            read_workbench_material(topic.to_string(), Uuid::now_v7().to_string(), requested),
        )
        .await
        .expect_err("absent material")
        .to_string();
        assert_eq!(denied, missing);
    }
    let count = store.event_count();
    let denied = workbench(outsider, topic, revision(shared))
        .await
        .expect_err("nonmember denied")
        .to_string();
    let missing = workbench(outsider, Uuid::now_v7(), revision(shared))
        .await
        .expect_err("absent topic")
        .to_string();
    assert_eq!(denied, missing);
    for material_id in [shared, private] {
        workbench(member, topic, revision(material_id))
            .await
            .expect_err("nonregistrant denied");
    }
    assert_eq!(store.event_count(), count, "denied commands never commit");

    // Replay the actual committed batch through the production SSE delivery loop.
    // The registrant has no alignment: seeing the topic does not authorize private Understanding notices.
    let codec = Arc::new(ChaChaCursorToken::new([1; 32]));
    let notification_reads =
        Arc::new(ideapot_application::testkit::notification_reads::NotificationReads::default());
    let notification_snapshot = store.workbench_snapshot(topic).await.unwrap().unwrap();
    notification_reads
        .topics
        .lock()
        .insert(topic, notification_snapshot);
    for (who, kinds) in [
        (owner, vec![ChangeKind::Material, ChangeKind::Topic]),
        (
            member,
            vec![
                ChangeKind::Material,
                ChangeKind::Topic,
                ChangeKind::Understanding,
            ],
        ),
        (
            peer,
            vec![
                ChangeKind::Material,
                ChangeKind::Topic,
                ChangeKind::Understanding,
            ],
        ),
        (outsider, vec![]),
    ] {
        let state = Arc::new(SseState::new(
            Arc::new(SseHub::default()),
            store.clone(),
            Arc::new(DevStubIdentity::new(&who.to_string())),
            notification_reads.clone(),
            codec.clone(),
        ));
        let mut headers = HeaderMap::new();
        headers.insert(
            "last-event-id",
            HeaderValue::from_str(&codec.encode(before).unwrap()).unwrap(),
        );
        let mut body = subscribe(Extension(state), headers)
            .await
            .expect("SSE subscription")
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = notification(&mut body).await;
        assert_eq!(recheck.kind, ChangeKind::AccessRecheck);
        assert_eq!(recheck.topic_id, None);
        let mut last = before;
        for kind in kinds {
            let event = notification(&mut body).await;
            assert_eq!(event.kind, kind);
            assert_eq!(event.topic_id, Some(topic));
            let position: LedgerPosition = codec.decode(&event.cursor).unwrap();
            assert!(position > last);
            last = position;
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(30), body.next())
                .await
                .is_err(),
            "recipient received an extra event (including another member's invalidation)"
        );
    }

    // An unshared Only-me revision changes the owner's source record only.
    let member_before = serialized_records(member, topic).await;
    let peer_before = serialized_records(peer, topic).await;
    let owner_before = serialized_records(owner, topic).await;
    let owner_view =
        with_request_principal(Some(actor(owner)), read_topic_workbench(topic.to_string()))
            .await
            .unwrap();
    assert!(
        owner_view
            .materials
            .iter()
            .find(|material| material.material_id == private)
            .unwrap()
            .can_revise
    );
    let understanding_before = with_request_principal(
        Some(actor(owner)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .unwrap();
    let agreement_before =
        with_request_principal(Some(actor(owner)), read_topic_agreement(topic.to_string()))
            .await
            .unwrap();
    let private_before = store
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap()
        .access
        .authorization_position;
    let count = store.event_count();
    let attachment = upload_private_pdf(owner, topic, PRIVATE_V2).await;
    extraction.set_outcome(
        ideapot_application::ports::extraction::ExtractionOutcome::Extracted {
            text: "PRIVATE_REVISED_BODY".into(),
        },
    );
    let request = WorkbenchCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: WorkbenchActionWire::ReviseMaterial {
            material_id: private,
            version: 1,
            filename: "private.pdf".into(),
            body: String::new(),
            reason: "PRIVATE_REVISION_REASON".into(),
            attachment: Some(attachment),
            interpretation: None,
            position: None,
        },
    };
    let receipt = with_request_principal(Some(actor(owner)), submit_workbench(request.clone()))
        .await
        .expect("Only-me owner revision");
    let replayed = with_request_principal(Some(actor(owner)), submit_workbench(request))
        .await
        .expect("Only-me revision replay before stale-version validation");
    assert_eq!(receipt, replayed);
    assert_eq!(
        store.event_count(),
        count + 1,
        "one source event, including replay"
    );
    let events = store.events();
    let revision_event = events.last().unwrap();
    assert_eq!(revision_event.header.stream_id, private);
    assert!(matches!(
        &revision_event.event,
        ideapot_application::DomainEvent::MaterialRevised(event)
            if event.material_id == private && event.version == 2
    ));
    let private_revision_id = revision_event.header.event_id;
    assert_eq!(serialized_records(member, topic).await, member_before);
    assert_eq!(serialized_records(peer, topic).await, peer_before);
    assert!(!member_before.contains("private_material_revisions"));
    assert!(!peer_before.contains("private_material_revisions"));
    assert_ne!(serialized_records(owner, topic).await, owner_before);
    let owner_after =
        with_request_principal(Some(actor(owner)), read_topic_workbench(topic.to_string()))
            .await
            .unwrap();
    assert_eq!(owner_after.topic_version, owner_view.topic_version);
    for id in &cited_claims {
        let before = owner_view
            .claims
            .iter()
            .find(|claim| claim.claim_id == *id)
            .unwrap();
        let after = owner_after
            .claims
            .iter()
            .find(|claim| claim.claim_id == *id)
            .unwrap();
        assert_eq!(after.state, before.state, "revision is not a rebuttal");
        assert_eq!(after.review_history, before.review_history);
        assert_eq!(after.evidence, before.evidence, "citations remain pinned");
        assert!(before.private_material_revisions.is_empty());
        assert_eq!(after.private_material_revisions.len(), 1);
        let impact = &after.private_material_revisions[0];
        assert_eq!((impact.previous_version, impact.current_version), (1, 2));
        assert_eq!(impact.cause.kind, "MaterialRevised");
        assert_eq!(impact.cause.event_id, private_revision_id);
        assert_eq!(
            impact.cause.target,
            ideapot_wire::workbench::ChangeTargetWire::Material { id: private }
        );
    }
    let material = owner_after
        .materials
        .iter()
        .find(|material| material.material_id == private)
        .unwrap();
    assert_eq!(material.version, 2);
    assert_eq!(material.versions.len(), 2);
    assert_eq!(material.versions[0].reason, None);
    assert_eq!(
        material.versions[1].reason.as_deref(),
        Some("PRIVATE_REVISION_REASON")
    );
    let understanding_after = with_request_principal(
        Some(actor(owner)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .unwrap();
    let agreement_after =
        with_request_principal(Some(actor(owner)), read_topic_agreement(topic.to_string()))
            .await
            .unwrap();
    assert_eq!(
        serde_json::to_string(&(understanding_before, agreement_before)).unwrap(),
        serde_json::to_string(&(understanding_after, agreement_after)).unwrap()
    );
    for (version, body, original) in [
        (Some(1), "PRIVATE_BODY", PRIVATE_V1),
        (Some(2), "PRIVATE_REVISED_BODY", PRIVATE_V2),
        (None, "PRIVATE_REVISED_BODY", PRIVATE_V2),
    ] {
        let detail = with_request_principal(
            Some(actor(owner)),
            read_workbench_material(topic.to_string(), private.to_string(), version),
        )
        .await
        .expect("owner version detail");
        assert_eq!(detail.body, body);
        assert_eq!(
            original_version(owner, topic, private, version).await,
            (StatusCode::OK, original.to_vec())
        );
        for who in [member, peer, outsider] {
            let denied = with_request_principal(
                Some(actor(who)),
                read_workbench_material(topic.to_string(), private.to_string(), version),
            )
            .await
            .expect_err("hidden version detail")
            .to_string();
            let absent = with_request_principal(
                Some(actor(who)),
                read_workbench_material(topic.to_string(), Uuid::now_v7().to_string(), version),
            )
            .await
            .expect_err("absent version detail")
            .to_string();
            assert_eq!(denied, absent);
            let denied = original_version(who, topic, private, version).await;
            let absent = original_version(who, topic, Uuid::now_v7(), version).await;
            assert_eq!(denied.0, StatusCode::NOT_FOUND);
            assert_eq!(
                denied, absent,
                "original version cannot reveal hidden revision"
            );
        }
    }
    let notification_snapshot = store.workbench_snapshot(topic).await.unwrap().unwrap();
    notification_reads
        .topics
        .lock()
        .insert(topic, notification_snapshot);
    for who in [owner, member, peer, outsider] {
        let state = Arc::new(SseState::new(
            Arc::new(SseHub::default()),
            store.clone(),
            Arc::new(DevStubIdentity::new(&who.to_string())),
            notification_reads.clone(),
            codec.clone(),
        ));
        let mut headers = HeaderMap::new();
        headers.insert(
            "last-event-id",
            HeaderValue::from_str(&codec.encode(private_before).unwrap()).unwrap(),
        );
        let mut body = subscribe(Extension(state), headers)
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        assert_eq!(
            notification(&mut body).await.kind,
            ChangeKind::AccessRecheck
        );
        if who == owner {
            let event = notification(&mut body).await;
            assert_eq!(event.kind, ChangeKind::Material);
            assert_eq!(event.topic_id, Some(topic));
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(30), body.next())
                .await
                .is_err(),
            "Only-me revision must not notify another member or advance topic/understanding"
        );
    }

    // A later explicit share opens current history, never retroactive revision notices.
    let share = share_private(owner, member, topic, private).await;
    let peer_share = share_private(owner, peer, topic, private).await;
    let received = with_request_principal(Some(actor(member)), read_received_shares(topic))
        .await
        .expect("later explicit share delivery");
    let delivered = received.iter().find(|item| item.share_id == share).unwrap();
    assert_eq!(delivered.content.body, "PRIVATE_REVISED_BODY");
    let notification_snapshot = store.workbench_snapshot(topic).await.unwrap().unwrap();
    notification_reads
        .topics
        .lock()
        .insert(topic, notification_snapshot);
    let access: ideapot_application::services::access::AccessService<
        dyn ideapot_application::ports::access::NotificationReadPort,
    > = ideapot_application::services::access::AccessService::new(notification_reads.clone());
    let (page, decisions) = ideapot_server::sse::read_notification_page(
        store.as_ref(),
        &access,
        member,
        private_before,
    )
    .await
    .expect("replay with later share");
    let index = page
        .events
        .iter()
        .position(|event| event.recorded.header.event_id == private_revision_id)
        .expect("earlier Only-me revision in replay");
    assert_eq!(
        decisions[index], None,
        "late shares never notify old private revisions"
    );
    let recipient_before = serialized_records(member, topic).await;
    for (version, expected_original) in [
        (Some(1), PRIVATE_V1),
        (Some(2), PRIVATE_V2),
        (None, PRIVATE_V2),
    ] {
        let detail = with_request_principal(
            Some(actor(member)),
            read_workbench_material(topic.to_string(), private.to_string(), version),
        )
        .await
        .expect("explicit later share grants history");
        assert_eq!(detail.material.versions.len(), 2);
        assert_eq!(
            original_version(member, topic, private, version).await,
            (StatusCode::OK, expected_original.to_vec())
        );
    }
    let attachment = upload_private_pdf(owner, topic, PRIVATE_V2).await;
    let next = WorkbenchActionWire::ReviseMaterial {
        material_id: private,
        version: 2,
        filename: "private.pdf".into(),
        body: String::new(),
        reason: "PRIVATE_THIRD_REASON".into(),
        attachment: Some(attachment),
        interpretation: None,
        position: None,
    };
    let count = store.event_count();
    let error = workbench(owner, topic, next.clone())
        .await
        .expect_err("active direct shares block revision")
        .to_string();
    assert!(
        (error == refusal(MessageCodeWire::StopSharingFirst)),
        "{error}"
    );
    assert_eq!(store.event_count(), count);
    assert_eq!(serialized_records(member, topic).await, recipient_before);
    stop_private(owner, topic, share).await;
    let count = store.event_count();
    workbench(owner, topic, next.clone())
        .await
        .expect_err("all direct shares must stop");
    assert_eq!(store.event_count(), count);
    stop_private(owner, topic, peer_share).await;
    let member_before = serialized_records(member, topic).await;
    let peer_before = serialized_records(peer, topic).await;
    let count = store.event_count();
    workbench(owner, topic, next)
        .await
        .expect("revision succeeds after every direct share stops");
    assert_eq!(store.event_count(), count + 1);
    assert_eq!(serialized_records(member, topic).await, member_before);
    assert_eq!(serialized_records(peer, topic).await, peer_before);
}

#[tokio::test]
async fn context_notification_schema_has_no_recipient_or_invalidation_payload() {
    // Pin the transport shape independently of the records returned by authorized reads.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NotificationSchema {
        schema_version: u32,
        kind: String,
        topic_id: Option<Uuid>,
        cursor: String,
    }
    let wire = ChangeNotificationWire {
        schema_version: 1,
        kind: ChangeKind::Understanding,
        topic_id: Some(Uuid::from_u128(100)),
        cursor: "opaque-authenticated-cursor".into(),
    };
    let encoded = serde_json::to_string(&wire).unwrap();
    let decoded: NotificationSchema = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.schema_version, 1);
    assert_eq!(decoded.kind, "understanding");
    assert_eq!(decoded.topic_id, Some(Uuid::from_u128(100)));
    assert_eq!(decoded.cursor, "opaque-authenticated-cursor");
}
