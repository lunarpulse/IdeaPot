// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The automation limit policy's server function against the real `AppState`:
//! a deployment value of 7 is read as 7 by a member, and a non-member is refused.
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
    identity_stub::DevStubIdentity,
    render_stub::StubContentRenderPort,
};
use ideapot_application::{handle_open_topic, OpenTopicRequest, Principal};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    automation_policy::read_automation_limit_policy,
};

fn human(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

async fn open_topic(
    store: &MemoryCommitPort,
    clock: &FakeClock,
    owner: Uuid,
    command: u128,
) -> Uuid {
    handle_open_topic(
        store,
        &FakeId::new(100 + command as u64, 1_000 + command as u64),
        clock,
        &human(owner),
        OpenTopicRequest {
            command_id: Uuid::from_u128(command),
            title: "Policy topic".into(),
            purpose: "Policy purpose".into(),
        },
    )
    .await
    .expect("open a topic")
    .topic_id
}

#[tokio::test]
async fn a_member_reads_the_deployment_value_and_a_nonmember_is_refused() {
    let member = Uuid::from_u128(30);
    let stranger = Uuid::from_u128(40);
    let store = Arc::new(MemoryCommitPort::default());
    let clock = Arc::new(FakeClock::new(1_700_000_000));
    let own = open_topic(&store, &clock, member, 31).await;
    let others = open_topic(&store, &clock, stranger, 41).await;
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(ledger_writer),
        ledger_reader: Box::new(ledger_reader),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "acquisition is not part of the policy read".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(200, 2_000)),
        clock_port: clock.clone(),
        identity: Box::new(DevStubIdentity::new(&member.to_string())),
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
        ai_model_id: None,
        ai_question_limit: Some(7),
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });
    let before = store.event_count();

    // A member reads the deployment's value.
    let policy = read_automation_limit_policy(own.to_string())
        .await
        .expect("a member reads the policy");
    assert_eq!(policy.question_limit, Some(7));
    assert_eq!(
        serde_json::to_value(policy).unwrap(),
        serde_json::json!({ "question_limit": 7 })
    );

    // Someone else's topic and a topic that does not exist are the same
    // refusal, and a malformed id says no more.
    let mut refusals = Vec::new();
    for topic in [
        others.to_string(),
        Uuid::from_u128(999).to_string(),
        "not-an-id".into(),
    ] {
        let refused = read_automation_limit_policy(topic)
            .await
            .expect_err("a non-member learns nothing");
        refusals.push(refused.to_string());
    }
    assert!(
        refusals
            .iter()
            .all(|text| *text == refusal(MessageCodeWire::NotFound)),
        "{refusals:?}"
    );
    assert!(
        refusals.windows(2).all(|pair| pair[0] == pair[1]),
        "{refusals:?}"
    );
    assert_eq!(store.event_count(), before, "the read writes nothing");
}
