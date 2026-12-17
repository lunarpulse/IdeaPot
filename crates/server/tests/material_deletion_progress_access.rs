// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The requester's view of a deletion at the delivery boundary (8.9): the
//! server removes once when the request is accepted, the stage is read by the
//! session that may ask, "check again" repeats the removal, and everyone else
//! gets what a missing material gets with nothing written.
#![cfg(feature = "server")]

use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        recovery_memory::MemoryRecoveryRecord,
        render_stub::StubContentRenderPort,
        retention_memory::MemoryRetention,
    },
    ContentRef, ContentStorePort, DomainEvent, LedgerReaderPort, MembershipAction,
    MembershipRequest, OpenTopicRequest, Principal, RecordingCommitPort, RecoveryRecordPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, init_deletion_runtime, AppState, DeletionRuntime},
    workbench::{read_workbench_deletion_progress, retry_workbench_deletion, submit_workbench},
};
use ideapot_wire::workbench::*;
use std::sync::Arc;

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

fn memo(title: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "memo.md".into(),
        title: title.into(),
        body: format!("# {title} body"),
        audience: "Topic members".into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: None,
        interpretation: None,
        position: None,
        offline: None,
    }
}

async fn progress(
    who: Uuid,
    topic: Uuid,
    material: Uuid,
) -> Result<DeletionProgressWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        read_workbench_deletion_progress(topic.to_string(), material.to_string()),
    )
    .await
}

async fn check(
    who: Uuid,
    topic: Uuid,
    material: Uuid,
) -> Result<DeletionProgressWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        retry_workbench_deletion(topic.to_string(), material.to_string()),
    )
    .await
}

/// The stored body reference of a material's registration.
async fn body_of(store: &MemoryCommitPort, material: Uuid) -> ContentRef {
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

#[tokio::test]
async fn the_requester_reads_and_repeats_the_removal_and_nobody_else_does() {
    let [owner, member, admin, outsider] = [30, 31, 32, 33].map(Uuid::from_u128);
    let store = Arc::new(MemoryCommitPort::default());
    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder.init(Uuid::from_u128(0x5003)).await.unwrap();
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Progress topic".into(),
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
    init_deletion_runtime(DeletionRuntime {
        eraser: store.clone(),
        blobs: None,
        retention: Arc::new(MemoryRetention::new()),
        record: Some(recorder.clone()),
        ledger: store.clone() as Arc<dyn LedgerReaderPort>,
        approvals: store.clone(),
    });

    let target = submit(owner, topic, memo("Target memo"))
        .await
        .expect("target")
        .target_id;
    let control = submit(owner, topic, memo("Control memo"))
        .await
        .expect("control")
        .target_id;
    let target_body = body_of(&store, target).await;
    let control_body = body_of(&store, control).await;

    // A material nobody asked to delete answers like a missing one.
    let missing = progress(member, topic, Uuid::from_u128(0xdead))
        .await
        .expect_err("missing material")
        .to_string();
    for who in [owner, member, outsider] {
        assert_eq!(
            progress(who, topic, target)
                .await
                .expect_err("no request yet")
                .to_string(),
            missing
        );
    }

    // Accepting the request removes the stored text once, on the server: the
    // first read already finds the removal confirmed and only the operator's
    // statements open.
    submit(
        owner,
        topic,
        WorkbenchActionWire::RequestMaterialDeletion {
            material_id: target,
        },
    )
    .await
    .expect("registrant request");
    assert_eq!(store.get(&target_body).await.unwrap(), None);
    assert!(store.get(&control_body).await.unwrap().is_some());
    let read = progress(owner, topic, target).await.expect("progress");
    assert_eq!(
        read,
        DeletionProgressWire {
            material_id: target,
            stage: DeletionStageWire::Remaining,
            reasons: vec![DeletionReasonWire::InventoryUnattested],
            outside_copy: false,
            remote_original: false,
        }
    );
    // Checking again repeats the same removal and reads the same judgment,
    // and the topic's administrator, who may ask too, reads it alike.
    assert_eq!(check(owner, topic, target).await.unwrap(), read);
    assert_eq!(check(owner, topic, target).await.unwrap(), read);
    assert_eq!(progress(admin, topic, target).await.unwrap(), read);
    let text = serde_json::to_string(&read).unwrap();
    for leaked in ["Target memo", "Control memo", "body"] {
        assert!(!text.contains(leaked), "{text}");
    }

    // A reader, a stranger and a material nobody requested: the same refusal
    // as a missing material, for the read and for the check, and nothing is
    // written or removed.
    let events = store.events().len();
    let effects = recorder.appended_effects().len();
    for who in [member, outsider] {
        for material in [target, control] {
            assert_eq!(
                progress(who, topic, material)
                    .await
                    .expect_err("refused")
                    .to_string(),
                missing
            );
            assert_eq!(
                check(who, topic, material)
                    .await
                    .expect_err("refused")
                    .to_string(),
                missing
            );
        }
    }
    assert_eq!(
        check(owner, topic, control)
            .await
            .expect_err("no request")
            .to_string(),
        missing
    );
    assert!(store.get(&control_body).await.unwrap().is_some());
    assert_eq!(store.events().len(), events);
    assert_eq!(recorder.appended_effects().len(), effects);
}
