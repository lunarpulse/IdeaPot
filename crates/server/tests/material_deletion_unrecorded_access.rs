// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A deployment without a verified recovery record refuses the deletion
//! request before anything is written, with the retryable refusal, and leaves
//! every other command as it was.
#![cfg(feature = "server")]

use ideapot_application::{
    handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    OpenTopicRequest, Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    workbench::submit_workbench,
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

#[tokio::test]
async fn without_a_recovery_record_the_request_is_refused_and_nothing_else_changes() {
    let owner = Uuid::from_u128(30);
    let outsider = Uuid::from_u128(31);
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Unrecorded topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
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
        connector: None,
    });
    let material = submit(
        owner,
        topic,
        WorkbenchActionWire::RegisterMaterial {
            filename: "memo.md".into(),
            title: "Unrecorded memo".into(),
            body: "# body".into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        },
    )
    .await
    .expect("other commands are unchanged")
    .target_id;
    let events = store.events().len();
    let request = WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    };
    let refused = submit(owner, topic, request.clone())
        .await
        .expect_err("no record, no request");
    assert!(refused.to_string().contains("unavailable"), "{refused}");
    assert_eq!(store.events().len(), events);
    // A caller with no standing learns nothing of the deployment's state.
    let stranger = submit(outsider, topic, request)
        .await
        .expect_err("not a member");
    assert!(!stranger.to_string().contains("unavailable"), "{stranger}");
    assert_eq!(store.events().len(), events);
}
