// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Real revision commands through request-scoped delivery and recipient-filtered SSE.
#![cfg(feature = "server")]

use axum::{
    http::{HeaderMap, HeaderValue},
    response::IntoResponse,
    Extension,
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
use ideapot_server::sse::{subscribe, SseHub, SseState};
use ideapot_web::{
    agreement::read_topic_agreement,
    app_state::{init_app_state, AppState},
    understanding::{read_topic_understanding, submit_understanding},
    workbench::{read_topic_workbench, read_workbench_material, submit_workbench},
};
use ideapot_wire::{
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire},
    ChangeKind, ChangeNotificationWire,
};
use std::{sync::Arc, time::Duration};
use tokio_stream::StreamExt;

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
// Inspect the raw JSON shape before decoding the notification DTO.
#[allow(clippy::disallowed_types)]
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
    let value: serde_json::Value = serde_json::from_str(data).expect("notification JSON");
    assert_eq!(value.as_object().expect("notification object").len(), 4);
    let wire: ChangeNotificationWire = serde_json::from_value(value).expect("notification DTO");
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
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
    });
    let shared = workbench(
        owner,
        topic,
        material("Public memo", "# Original public evidence", "Topic members"),
    )
    .await
    .expect("shared material")
    .target_id;
    let private = workbench(
        owner,
        topic,
        material("PRIVATE_TITLE", "PRIVATE_BODY", "Only me"),
    )
    .await
    .expect("private material")
    .target_id;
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
    let response = serde_json::to_value(&result).expect("serialized result");
    let object = response.as_object().unwrap();
    assert_eq!(
        object.len(),
        2,
        "revision receipt cannot reveal invalidation counts or targets"
    );
    assert_eq!(object["target_id"], serde_json::json!(shared));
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
    workbench(owner, topic, revision(private))
        .await
        .expect_err("Only me revision denied");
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
}

#[tokio::test]
async fn context_notification_schema_has_no_recipient_or_invalidation_payload() {
    // Pin the transport shape independently of the records returned by authorized reads.
    let wire = ChangeNotificationWire {
        schema_version: 1,
        kind: ChangeKind::Understanding,
        topic_id: Some(Uuid::from_u128(100)),
        cursor: "opaque-authenticated-cursor".into(),
    };
    assert_eq!(
        serde_json::to_value(wire).unwrap(),
        serde_json::json!({
            "schema_version": 1,
            "kind": "understanding",
            "topic_id": Uuid::from_u128(100),
            "cursor": "opaque-authenticated-cursor",
        })
    );
}
