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
    expert_request::{list_expert_candidates, read_incoming_expert_requests_reflected},
    routes::{
        ask_topic_ai, list_expert_requests, open_topic_ai_session, request_expert_clarification,
        send_expert_request,
    },
};
use ideapot_wire::{
    ExpertRequestBlockWire, ExpertRequestCreateWire, ExpertRequestStatusWire,
    IncomingExpertRequestWire, ReflectedReadWire,
};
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
    let colleague = Uuid::from_u128(4);
    let outsider = Uuid::from_u128(9);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (recipient, "jimin"),
        (bystander, "minseo"),
        (colleague, "dana"),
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
        (colleague, MembershipAction::Admit),
        (
            colleague,
            MembershipAction::Relate {
                reason: "ran the survey".into(),
            },
        ),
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

    // Candidates: the owner alone sees the related members, nothing is written.
    let anonymous_candidates =
        with_request_principal(None, list_expert_candidates(session.session_id.clone()))
            .await
            .expect_err("anonymous candidates");
    assert!(anonymous_candidates.to_string().contains("unauthenticated"));
    for who in [recipient, bystander, colleague, outsider] {
        let error = with_request_principal(
            Some(actor(who)),
            list_expert_candidates(session.session_id.clone()),
        )
        .await
        .expect_err("non-owner candidates")
        .to_string();
        assert!(error.contains("not found"), "{error}");
    }
    let candidates = with_request_principal(
        Some(actor(owner)),
        list_expert_candidates(session.session_id.clone()),
    )
    .await
    .expect("owner candidates");
    assert_eq!(
        candidates
            .iter()
            .map(|candidate| {
                (
                    candidate.handle.as_str(),
                    candidate.reason.as_str(),
                    candidate.member_id.as_str(),
                )
            })
            .collect::<Vec<_>>(),
        vec![
            ("dana", "ran the survey", colleague.to_string().as_str()),
            ("jimin", "knows", recipient.to_string().as_str()),
        ]
    );
    assert_eq!(store.event_count(), events, "suggesting writes nothing");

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

    // The recipient reads exactly the dispatched request; the unresolved one
    // stays invisible, and nobody else can tell either exists.
    let incoming = |who: Option<Uuid>| {
        let topic = topic.to_string();
        async move {
            with_request_principal(
                who.map(actor),
                read_incoming_expert_requests_reflected(topic, None),
            )
            .await
        }
    };
    let ReflectedReadWire::Ready {
        value: received, ..
    } = incoming(Some(recipient)).await.expect("recipient read")
    else {
        panic!("a read without a minimum is ready");
    };
    assert_eq!(received.len(), 1);
    let item = &received[0];
    assert_eq!(item.request_id, sent.request_id);
    assert_eq!(
        (item.requester.as_str(), item.question.as_str()),
        ("junho", "First?")
    );
    assert_eq!(item.context_topic_version, sent.context_topic_version);
    assert_eq!(Some(item.sent_at_micros), sent.sent_at_micros);
    // The recipient's DTO has exactly these keys and none of the private
    // session's identifiers.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ExactKeys {
        request_id: String,
        requester: String,
        question: String,
        reason: String,
        context_topic_version: u64,
        sent_at_micros: i64,
    }
    let text = serde_json::to_string(item).expect("recipient item json");
    let keys: ExactKeys = serde_json::from_str(&text).expect("exact recipient keys");
    assert_eq!(
        (
            keys.request_id.as_str(),
            keys.requester.as_str(),
            keys.question.as_str()
        ),
        (sent.request_id.as_str(), "junho", "First?")
    );
    assert_eq!(
        (
            keys.reason.as_str(),
            keys.context_topic_version,
            keys.sent_at_micros
        ),
        (
            sent.reason.as_str(),
            sent.context_topic_version,
            item.sent_at_micros
        )
    );
    for private in [session.session_id.as_str(), turn.as_str()] {
        assert!(!text.contains(private), "{text}");
    }
    let nothing_for_related = incoming(Some(colleague)).await.expect("related, none sent");
    let nothing_for_bystander = incoming(Some(bystander)).await.expect("unrelated member");
    let nothing_for_owner = incoming(Some(owner)).await.expect("requester");
    // Cursor tokens are freshly sealed per read, so compare what was returned.
    let values = |read: ReflectedReadWire<Vec<IncomingExpertRequestWire>>| match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    };
    let nothing_for_related = values(nothing_for_related);
    assert!(nothing_for_related.is_empty());
    assert_eq!(nothing_for_related, values(nothing_for_bystander));
    assert_eq!(nothing_for_related, values(nothing_for_owner));
    for who in [Some(outsider), None] {
        let error = incoming(who).await.expect_err("not a member").to_string();
        assert!(error.contains("not found"), "{error}");
    }
    assert_eq!(
        (
            listed[0].recipient_handle.as_deref(),
            listed[0].recipient_can_see
        ),
        (Some("jimin"), true)
    );
    assert_eq!(
        (listed[1].recipient_can_see, listed[1].sent_at_micros),
        (false, None),
        "an unresolved request is not visible to its recipient"
    );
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

    // Revoking the recipient hides the request; the owner sees why.
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        MembershipRequest {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            member_id: recipient,
            action: MembershipAction::Remove,
        },
    )
    .await
    .expect("remove recipient");
    let error = incoming(Some(recipient))
        .await
        .expect_err("removed recipient")
        .to_string();
    assert!(error.contains("not found"), "{error}");
    let after = with_request_principal(
        Some(actor(owner)),
        list_expert_requests(session.session_id.clone()),
    )
    .await
    .expect("owner list after removal");
    assert_eq!(
        (
            after[0].status,
            after[0].recipient_handle.clone(),
            after[0].recipient_can_see
        ),
        (ExpertRequestStatusWire::Pending, None, false)
    );
}
