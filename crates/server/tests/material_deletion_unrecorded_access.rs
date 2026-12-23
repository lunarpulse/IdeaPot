// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A deployment without a verified recovery record refuses the deletion
//! request before anything is written, with the retryable refusal, and leaves
//! every other command as it was.
#![cfg(feature = "server")]
mod support {
    pub mod refusal;
    pub mod workbench;
}

use ideapot_application::{
    handle_open_topic,
    ports::identity::RequestIdentity,
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    OpenTopicRequest,
};
use ideapot_kernel::Uuid;
use ideapot_web::app_state::{init_app_state, AppState};
use ideapot_wire::workbench::*;
use ideapot_wire::MessageCodeWire;
use std::sync::Arc;
use support::refusal::refusal;
use support::workbench::{actor, memo, submit};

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
        Uuid::now_v7(),
        topic,
        memo("Unrecorded memo", "Topic members"),
    )
    .await
    .expect("other commands are unchanged")
    .target_id;
    let events = store.events().len();
    let request = WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    };
    let refused = submit(owner, Uuid::now_v7(), topic, request.clone())
        .await
        .expect_err("no record, no request");
    assert_eq!(refused.to_string(), refusal(MessageCodeWire::Unavailable));
    assert_eq!(store.events().len(), events);
    // A caller with no standing learns nothing of the deployment's state.
    let stranger = submit(outsider, Uuid::now_v7(), topic, request)
        .await
        .expect_err("not a member");
    assert_ne!(stranger.to_string(), refusal(MessageCodeWire::Unavailable));
    assert_eq!(store.events().len(), events);
}
