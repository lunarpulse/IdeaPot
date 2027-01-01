// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A server without a configured context input budget must not open AI sessions.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use ideapot_wire::MessageCodeWire;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use support::refusal::refusal;

use async_trait::async_trait;
use ideapot_application::testkit::{
    acquisition_stub::AcquisitionStub,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    fakes::make_in_memory_ledger,
    identity_stub::DevStubIdentity,
    render_stub::StubContentRenderPort,
};
use ideapot_application::{
    handle_open_topic,
    ports::{ModelError, ModelPort, ModelRequest},
    ModelAnswer, OpenTopicRequest, Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::open_topic_ai_session,
};

struct CountingModel(AtomicUsize);

#[async_trait]
impl ModelPort for CountingModel {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(ModelError::Unavailable)
    }
}

#[tokio::test]
async fn missing_input_budget_denies_session_opening_without_commit_or_model_call() {
    let owner = Uuid::from_u128(30);
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let store = Arc::new(MemoryCommitPort::default());
    let clock = Arc::new(FakeClock::new(1_700_000_000));
    let opened = handle_open_topic(
        store.as_ref(),
        &FakeId::new(100, 1_000),
        clock.as_ref(),
        &principal,
        OpenTopicRequest {
            command_id: Uuid::from_u128(31),
            title: "Budgeted topic".into(),
            purpose: "Budgeted purpose".into(),
        },
    )
    .await
    .expect("open the owner's topic");
    let model = Arc::new(CountingModel(AtomicUsize::new(0)));
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(ledger_writer),
        ledger_reader: Box::new(ledger_reader),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "acquisition is not part of session opening".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(200, 2_000)),
        clock_port: clock.clone(),
        identity: Box::new(DevStubIdentity::new(&owner.to_string())),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(store.clone()),
        topic_content: None,
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: None,
        ai_model: Some(model.clone()),
        ai_model_id: Some("gpt-6-luna".into()),
        ai_question_limit: Some(10),
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });
    let before = store.event_count();
    let denied = open_topic_ai_session(opened.topic_id.to_string())
        .await
        .expect_err("an unset input budget must deny session opening");
    assert_eq!(
        denied.to_string(),
        refusal(MessageCodeWire::AiNotConfigured)
    );
    assert_eq!(store.event_count(), before);
    assert_eq!(model.0.load(Ordering::SeqCst), 0);
}
