// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Exercise the delivery boundary with request-scoped identities and real commits.
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::{
        identity::{with_request_principal, RequestIdentity},
        workbench::WorkbenchReadPort,
    },
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    ContentRef, ContentStorePort, MembershipAction, MembershipRequest, OpenTopicRequest, PortError,
    Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    workbench::{read_topic_workbench, read_workbench_material, submit_workbench},
};
use ideapot_wire::workbench::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::sync::Notify;

struct PausedContent {
    store: Arc<MemoryCommitPort>,
    pause: AtomicBool,
    entered: Notify,
    release: Notify,
}
#[async_trait]
impl ContentStorePort for PausedContent {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if self.pause.swap(false, Ordering::SeqCst) {
            self.entered.notify_one();
            self.release.notified().await;
        }
        self.store.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
}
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
fn material(title: &str, audience: &str) -> WorkbenchActionWire {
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

#[tokio::test]
async fn workbench_delivery_preserves_private_boundaries_validation_and_retry() {
    let owner = Uuid::from_u128(20);
    let member = Uuid::from_u128(21);
    let outsider = Uuid::from_u128(22);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(member, "jimin");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let opened = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Workbench topic".into(),
            purpose: "Original purpose".into(),
        },
    )
    .await
    .expect("open topic");
    let topic = opened.topic_id;
    let other = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Other topic".into(),
            purpose: "Other purpose".into(),
        },
    )
    .await
    .expect("open other topic")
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
            member_id: member,
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("admit member");
    let content = Arc::new(PausedContent {
        store: store.clone(),
        pause: AtomicBool::new(false),
        entered: Notify::new(),
        release: Notify::new(),
    });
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
        topic_commit: Some(store.clone()),
        topic_content: Some(content.clone()),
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
        connector: None,
    });
    use ideapot_application::ports::CursorTokenPort;
    use ideapot_wire::ReflectedReadWire;
    let codec = ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32]);
    let reflected = store
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap()
        .access
        .authorization_position;
    let pending_token = codec
        .encode(ideapot_kernel::LedgerPosition(reflected.0 + 1))
        .unwrap();
    let pending = with_request_principal(
        Some(actor(owner)),
        ideapot_web::workbench::read_topic_workbench_reflected(
            topic.to_string(),
            Some(pending_token),
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        serde_json::to_value(pending).unwrap(),
        serde_json::json!({"status": "pending"})
    );
    let ready = with_request_principal(
        Some(actor(owner)),
        ideapot_web::workbench::read_topic_workbench_reflected(
            topic.to_string(),
            Some(codec.encode(reflected).unwrap()),
        ),
    )
    .await
    .unwrap();
    let ReflectedReadWire::Ready { value, cursor } = ready else {
        panic!("caught-up snapshot must return data")
    };
    assert_eq!(value.title, "Workbench topic");
    assert_eq!(codec.decode(&cursor).unwrap(), reflected);
    for token in [
        "1".to_owned(),
        "invalid".to_owned(),
        ideapot_adapters::cursor::ChaChaCursorToken::new([2; 32])
            .encode(reflected)
            .unwrap(),
    ] {
        let error = with_request_principal(
            Some(actor(owner)),
            ideapot_web::workbench::read_topic_workbench_reflected(topic.to_string(), Some(token)),
        )
        .await
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            dioxus::prelude::ServerFnError::new("request failed").to_string()
        );
        assert!(!error.to_string().contains("Workbench topic"));
    }
    let shared = submit(owner, topic, material("Shared memo", "Topic members"))
        .await
        .expect("shared material")
        .target_id;
    let private = submit(owner, topic, material("Secret title sentinel", "Only me"))
        .await
        .expect("private material")
        .target_id;
    let unreferenced = submit(owner, topic, material("Unreferenced secret", "Only me"))
        .await
        .expect("unreferenced material")
        .target_id;
    let unrelated = submit(owner, other, material("Other material", "Topic members"))
        .await
        .expect("other material")
        .target_id;
    let claim = submit(
        owner,
        topic,
        WorkbenchActionWire::RecordClaim {
            body: "A visible conditional judgment".into(),
            form: "Claim".into(),
            state: "Conditional assumption".into(),
            evidence: vec![MaterialCitationWire {
                material_id: private,
                version: 1,
            }],
            condition: Some("Run a pilot".into()),
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    )
    .await
    .expect("cite own private material")
    .target_id;
    let visible =
        with_request_principal(Some(actor(member)), read_topic_workbench(topic.to_string()))
            .await
            .expect("member view");
    assert_eq!(visible.materials.len(), 1);
    assert_eq!(visible.materials[0].material_id, shared);
    assert_eq!(visible.claims[0].inaccessible_evidence_count, 1);
    assert!(visible.claims[0].evidence.is_empty());
    let serialized = serde_json::to_string(&visible).expect("serialize authorized wire");
    for secret in [
        "Secret title sentinel".to_string(),
        "Unreferenced secret".into(),
        private.to_string(),
        unreferenced.to_string(),
        unrelated.to_string(),
    ] {
        assert!(
            !serialized.contains(&secret),
            "denied metadata must not cross the wire"
        );
    }
    let shared_detail = with_request_principal(
        Some(actor(member)),
        read_workbench_material(topic.to_string(), shared.to_string(), None),
    )
    .await
    .expect("shared detail");
    assert_eq!(shared_detail.material.original_location, "Unknown");
    assert_eq!(shared_detail.material.source_revision, "Unknown");
    let missing_material = with_request_principal(
        Some(actor(member)),
        read_workbench_material(topic.to_string(), Uuid::now_v7().to_string(), None),
    )
    .await
    .expect_err("missing detail")
    .to_string();
    for target in [private, unrelated] {
        let denied = with_request_principal(
            Some(actor(member)),
            read_workbench_material(topic.to_string(), target.to_string(), None),
        )
        .await
        .expect_err("denied detail");
        assert_eq!(denied.to_string(), missing_material);
    }
    let missing_topic = Uuid::now_v7();
    let denied_read = with_request_principal(
        Some(actor(outsider)),
        read_topic_workbench(topic.to_string()),
    )
    .await
    .expect_err("nonmember read")
    .to_string();
    assert_eq!(
        denied_read,
        with_request_principal(
            Some(actor(outsider)),
            read_topic_workbench(missing_topic.to_string())
        )
        .await
        .expect_err("missing topic")
        .to_string()
    );
    let actions = vec![
        WorkbenchActionWire::RevisePurpose {
            purpose_version: 1,
            purpose: "New purpose".into(),
            reason: "Clarify".into(),
        },
        WorkbenchActionWire::ProposeInvariant {
            statement: "Keep provenance".into(),
            source: "Team".into(),
            applicability: "All".into(),
        },
        WorkbenchActionWire::ReviseInvariant {
            invariant_id: Uuid::now_v7(),
            version: 1,
            statement: "Keep provenance".into(),
            source: "Team".into(),
            applicability: "All".into(),
            reason: "Clarify".into(),
        },
        material("Denied material", "Topic members"),
        WorkbenchActionWire::RecordClaim {
            body: "Denied claim".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
        WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: 1,
            condition: None,
            state: "Uncertainty".into(),
            evidence: vec![],
            result: "Review".into(),
            interprets: None,
        },
        WorkbenchActionWire::RelateClaim {
            claim_id: claim,
            related_claim_id: Uuid::now_v7(),
            kind: "Depends on".into(),
        },
    ];
    // The workbench command refuses a topic the caller cannot reach with the
    // read's message and the coded `TopicUnavailable` refusal on top of it.
    let denied_write = dioxus::prelude::ServerFnError::ServerError {
        message: "not found".into(),
        code: 500,
        details: Some(ideapot_wire::refusal_details(
            ideapot_wire::MessageCodeWire::TopicUnavailable,
        )),
    }
    .to_string();
    for action in actions {
        let denied = submit(outsider, topic, action.clone())
            .await
            .expect_err("nonmember write");
        let missing = submit(outsider, missing_topic, action)
            .await
            .expect_err("missing write");
        assert_eq!(denied.to_string(), missing.to_string());
        assert_eq!(denied.to_string(), denied_write);
    }
    for denied_evidence in [private, unrelated, Uuid::now_v7()] {
        let error = submit(
            member,
            topic,
            WorkbenchActionWire::RecordClaim {
                body: "Cannot cite this".into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence: vec![MaterialCitationWire {
                    material_id: denied_evidence,
                    version: 1,
                }],
                condition: None,
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
        .expect_err("denied citation");
        // The same `not found` as an unreachable topic, coded like it.
        assert_eq!(error.to_string(), denied_write);
    }
    let foreign_claim = submit(
        owner,
        other,
        WorkbenchActionWire::RecordClaim {
            body: "Foreign claim".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    )
    .await
    .expect("foreign claim")
    .target_id;
    for related_claim_id in [foreign_claim, Uuid::now_v7()] {
        let error = submit(
            owner,
            topic,
            WorkbenchActionWire::RelateClaim {
                claim_id: claim,
                related_claim_id,
                kind: "Depends on".into(),
            },
        )
        .await
        .expect_err("unrelated or missing relation target");
        assert_eq!(error.to_string(), denied_write);
    }
    for action in [
        WorkbenchActionWire::RegisterMaterial {
            filename: "bad.txt".into(),
            title: "Invalid".into(),
            body: "Body".into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        },
        WorkbenchActionWire::RegisterMaterial {
            filename: "empty.md".into(),
            title: "Invalid".into(),
            body: "  ".into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        },
        material("Missing audience", ""),
        WorkbenchActionWire::RevisePurpose {
            purpose_version: 1,
            purpose: "Invalid purpose".into(),
            reason: "".into(),
        },
        WorkbenchActionWire::RecordClaim {
            body: "Not verified".into(),
            form: "Claim".into(),
            state: "Verified fact".into(),
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    ] {
        let before = store
            .workbench_snapshot(topic)
            .await
            .expect("snapshot")
            .expect("topic")
            .events
            .len();
        submit(owner, topic, action)
            .await
            .expect_err("server validation rejects input");
        assert_eq!(
            store
                .workbench_snapshot(topic)
                .await
                .expect("snapshot")
                .expect("topic")
                .events
                .len(),
            before
        );
    }
    let retry = WorkbenchCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: WorkbenchActionWire::RevisePurpose {
            purpose_version: 1,
            purpose: "Current purpose".into(),
            reason: "Clarified scope".into(),
        },
    };
    let first = with_request_principal(Some(actor(owner)), submit_workbench(retry.clone()))
        .await
        .expect("commit");
    let before = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .events
        .len();
    assert_eq!(
        with_request_principal(Some(actor(owner)), submit_workbench(retry))
            .await
            .expect("retry"),
        first
    );
    assert_eq!(
        store
            .workbench_snapshot(topic)
            .await
            .expect("snapshot")
            .expect("topic")
            .events
            .len(),
        before
    );

    // A successful initial authorization cannot authorize a response after removal.
    content.pause.store(true, Ordering::SeqCst);
    let task = tokio::spawn(with_request_principal(
        Some(actor(member)),
        read_workbench_material(topic.to_string(), shared.to_string(), None),
    ));
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        content.entered.notified().await;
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
                action: MembershipAction::Remove,
            },
        )
        .await
        .expect("remove during body read");
        content.release.notify_one();
        task.await.expect("join read")
    })
    .await
    .expect("read finishes")
    .expect_err("discard revoked detail");
    assert_eq!(result.to_string(), missing_material);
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
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("readmit for snapshot race");
    content.pause.store(true, Ordering::SeqCst);
    let task = tokio::spawn(with_request_principal(
        Some(actor(member)),
        read_topic_workbench(topic.to_string()),
    ));
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        content.entered.notified().await;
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
                action: MembershipAction::Remove,
            },
        )
        .await
        .expect("remove during workbench read");
        content.release.notify_one();
        task.await.expect("join snapshot read")
    })
    .await
    .expect("snapshot finishes")
    .expect_err("discard revoked workbench");
    assert_eq!(result.to_string(), denied_read);
}
