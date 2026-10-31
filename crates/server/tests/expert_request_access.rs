// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-function boundary for expert clarification requests: owner-only,
//! authenticated, and exhausted sessions keep requests unresolved.
#![cfg(feature = "server")]
use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::{
        ask_topic_ai, list_expert_requests, open_topic_ai_session, request_expert_clarification,
        send_expert_request,
    },
};
use ideapot_wire::{ExpertRequestBlockWire, ExpertRequestCreateWire, ExpertRequestStatusWire};
use std::sync::Arc;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

struct Model;
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        Ok(ModelAnswer {
            evidence: vec!["answer".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
        })
    }
}

fn create(session: &str, turn: &str, recipient: Uuid, question: &str) -> ExpertRequestCreateWire {
    ExpertRequestCreateWire {
        session_id: session.into(),
        command_id: Uuid::now_v7().to_string(),
        recipient_id: recipient.to_string(),
        source_turn_id: turn.into(),
        question: question.into(),
        reason: "because".into(),
    }
}

#[tokio::test]
async fn expert_request_functions_are_owner_only_and_exhaustion_leaves_requests_unresolved() {
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let bystander = Uuid::from_u128(3);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (recipient, "jimin"),
        (bystander, "minseo"),
    ] {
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
            title: "Topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for (member_id, action) in [
        (recipient, MembershipAction::Admit),
        (
            recipient,
            MembershipAction::Relate {
                reason: "knows".into(),
            },
        ),
        (bystander, MembershipAction::Admit),
    ] {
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
                action,
            },
        )
        .await
        .expect("membership");
    }
    approve_data_processing(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "test-model".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            approved_topic_ids: vec![topic],
            approver_id: owner,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("approval");
    let (writer, ledger) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(ledger),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(10_000, 100_000)),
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
        ai_session_read: Some(store.clone()),
        ai_model: Some(Arc::new(Model)),
        ai_model_id: Some("test-model".into()),
        ai_question_limit: Some(2),
        ai_context_input_budget: Some(1500),
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
    });
    let session =
        with_request_principal(Some(actor(owner)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("session");
    let answered = with_request_principal(
        Some(actor(owner)),
        ask_topic_ai(ideapot_wire::AskTopicAiRequestWire {
            session_id: session.session_id.clone(),
            command_id: Uuid::now_v7().to_string(),
            question: "What is unclear?".into(),
            objection_id: None,
            facilitation_mode: None,
        }),
    )
    .await
    .expect("first answer");
    let turn = answered.turns[0].turn_id.clone();
    let events = store.event_count();

    let anonymous = with_request_principal(
        None,
        request_expert_clarification(create(&session.session_id, &turn, recipient, "Q")),
    )
    .await
    .expect_err("anonymous");
    assert!(anonymous.to_string().contains("unauthenticated"));
    for who in [recipient, bystander] {
        let denied = |error: String| assert!(error.contains("not found"), "{error}");
        denied(
            with_request_principal(
                Some(actor(who)),
                request_expert_clarification(create(&session.session_id, &turn, recipient, "Q")),
            )
            .await
            .expect_err("non-owner request")
            .to_string(),
        );
        denied(
            with_request_principal(
                Some(actor(who)),
                list_expert_requests(session.session_id.clone()),
            )
            .await
            .expect_err("non-owner list")
            .to_string(),
        );
        denied(
            with_request_principal(
                Some(actor(who)),
                send_expert_request(
                    session.session_id.clone(),
                    Uuid::now_v7().to_string(),
                    Uuid::now_v7().to_string(),
                ),
            )
            .await
            .expect_err("non-owner send")
            .to_string(),
        );
    }
    assert_eq!(store.event_count(), events, "denied calls write nothing");

    let sent = with_request_principal(
        Some(actor(owner)),
        request_expert_clarification(create(&session.session_id, &turn, recipient, "First?")),
    )
    .await
    .expect("owner request");
    assert_eq!(
        (sent.status, sent.blocked_by, sent.remaining),
        (ExpertRequestStatusWire::Pending, None, 0)
    );
    assert_eq!(
        (sent.question.as_str(), sent.source_turn_id.as_str()),
        ("First?", turn.as_str())
    );
    let waiting = with_request_principal(
        Some(actor(owner)),
        request_expert_clarification(create(&session.session_id, &turn, recipient, "Second?")),
    )
    .await
    .expect("exhausted request is recorded");
    assert_eq!(
        (waiting.status, waiting.blocked_by),
        (
            ExpertRequestStatusWire::Unresolved,
            Some(ExpertRequestBlockWire::QuestionLimit)
        )
    );
    let listed = with_request_principal(
        Some(actor(owner)),
        list_expert_requests(session.session_id.clone()),
    )
    .await
    .expect("owner list");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0], sent);
    assert_eq!(listed[1], waiting);
    let refused = with_request_principal(
        Some(actor(owner)),
        send_expert_request(
            session.session_id.clone(),
            waiting.request_id.clone(),
            Uuid::now_v7().to_string(),
        ),
    )
    .await
    .expect_err("blocked send");
    assert!(refused.to_string().contains("question budget exhausted"));
}
