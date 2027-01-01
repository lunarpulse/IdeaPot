// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A server without an AI model says that it is not set up, to members of the
//! topic only.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use ideapot_wire::MessageCodeWire;
use std::sync::Arc;
use support::refusal::refusal;

use ideapot_application::testkit::{
    acquisition_stub::AcquisitionStub,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    fakes::make_in_memory_ledger,
    render_stub::StubContentRenderPort,
};
use ideapot_application::{
    handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    OpenTopicRequest, Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::open_topic_ai_session,
};

fn human(id: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: Uuid::from_u128(id).to_string(),
        },
    }
}

#[tokio::test]
async fn a_server_without_a_model_tells_only_members_that_ai_is_not_set_up() {
    let owner = human(30);
    let store = Arc::new(MemoryCommitPort::default());
    let clock = Arc::new(FakeClock::new(1_700_000_000));
    let opened = handle_open_topic(
        store.as_ref(),
        &FakeId::new(100, 1_000),
        clock.as_ref(),
        &owner,
        OpenTopicRequest {
            command_id: Uuid::from_u128(31),
            title: "Unconfigured topic".into(),
            purpose: "Unconfigured purpose".into(),
        },
    )
    .await
    .expect("open the owner's topic");
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    // Everything else is set, so the missing model alone is the reason.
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
        identity: Box::new(RequestIdentity),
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
        ai_model: None,
        ai_model_id: Some("gpt-6-luna".into()),
        ai_question_limit: Some(10),
        ai_context_input_budget: Some(1_000),
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });
    let before = store.event_count();
    let topic = opened.topic_id.to_string();
    for (who, topic, code) in [
        (
            owner.clone(),
            topic.clone(),
            MessageCodeWire::AiNotConfigured,
        ),
        (human(40), topic, MessageCodeWire::Denied),
        (
            owner.clone(),
            Uuid::from_u128(41).to_string(),
            MessageCodeWire::Denied,
        ),
        (owner, "not-a-topic".into(), MessageCodeWire::Denied),
    ] {
        let refused = with_request_principal(Some(who), open_topic_ai_session(topic))
            .await
            .expect_err("no model, no session");
        assert_eq!(refused.to_string(), refusal(code));
    }
    assert_eq!(store.event_count(), before);
}
