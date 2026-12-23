// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-function boundary for expert clarification requests and their
//! responses: owner-only and party-only, authenticated, existence-hiding, and
//! exhausted sessions keep requests unresolved.
#![cfg(feature = "server")]
mod support {
    pub mod job;
    pub mod refusal;
}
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
    expert_request::{
        answer_expert_request, decline_expert_request, find_expert_answer_candidates,
        list_expert_candidates, read_expert_answer_candidate,
        read_incoming_expert_requests_reflected, read_sent_expert_requests_reflected,
        withdraw_expert_answer, withdraw_expert_request,
    },
    routes::{
        ask_topic_ai, open_topic_ai_session, request_expert_clarification, send_expert_request,
    },
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    ExpertAnswerSourceWire, ExpertAnswerWire, ExpertDeclineWire, ExpertExchangeCommandWire,
    ExpertRequestBlockWire, ExpertRequestCreateWire, ExpertRequestStatusWire, ExpertRequestWire,
    ExpertResponseStateWire, ReflectedReadWire,
};
use std::sync::Arc;
use support::refusal::refusal;

use dioxus::prelude::ServerFnError;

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
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["answer".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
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

fn ready<T>(read: ReflectedReadWire<T>) -> T {
    match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    }
}

async fn sent_list(who: Uuid, session_id: &str) -> Result<Vec<ExpertRequestWire>, ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        read_sent_expert_requests_reflected(session_id.to_owned(), None),
    )
    .await
    .map(ready)
}

/// Exactly the keys of an answered response DTO; every one must be present.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AnsweredResponseKeys {
    state: String,
    answer: String,
    available: bool,
    context_topic_version: u64,
    responded_at_micros: i64,
}

fn answered_keys<T: serde::Serialize>(response: &T) -> AnsweredResponseKeys {
    let text = serde_json::to_string(response).expect("response json");
    serde_json::from_str(&text).expect("exact answered response keys")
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
            criteria: Default::default(),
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
        data_processing_read: None,
        ai_session_read: Some(store.clone()),
        ai_model: Some(Arc::new(Model)),
        ai_model_id: Some("test-model".into()),
        ai_question_limit: Some(2),
        ai_context_input_budget: Some(1500),
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });
    let session =
        with_request_principal(Some(actor(owner)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("session");
    let answered = support::job::answered(
        with_request_principal(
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
        .expect("first answer"),
    )
    .await;
    let turn = answered.turns[0].turn_id.clone();
    let events = store.event_count();

    // Candidates: the owner alone sees the related members, nothing is written.
    let anonymous_candidates =
        with_request_principal(None, list_expert_candidates(session.session_id.clone()))
            .await
            .expect_err("anonymous candidates");
    assert!(anonymous_candidates.to_string() == refusal(MessageCodeWire::Unauthenticated));
    for who in [recipient, bystander, colleague, outsider] {
        let error = with_request_principal(
            Some(actor(who)),
            list_expert_candidates(session.session_id.clone()),
        )
        .await
        .expect_err("non-owner candidates")
        .to_string();
        assert!(error == refusal(MessageCodeWire::NotFound), "{error}");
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
    assert!(anonymous.to_string() == refusal(MessageCodeWire::Unauthenticated));
    for who in [recipient, bystander] {
        let denied =
            |error: String| assert!(error == refusal(MessageCodeWire::NotFound), "{error}");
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
            sent_list(who, &session.session_id)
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
    let listed = sent_list(owner, &session.session_id)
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
    let nothing_for_related = ready(nothing_for_related);
    assert!(nothing_for_related.is_empty());
    assert_eq!(nothing_for_related, ready(nothing_for_bystander));
    assert_eq!(nothing_for_related, ready(nothing_for_owner));
    for who in [Some(outsider), None] {
        let error = incoming(who).await.expect_err("not a member").to_string();
        assert!(error == refusal(MessageCodeWire::NotFound), "{error}");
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
    assert_eq!(
        refused.to_string(),
        refusal(MessageCodeWire::BudgetExhausted)
    );

    // Responses: every new function rejects an anonymous caller.
    let answer_of = |request_id: &str, command_id: &str, answer: &str| ExpertAnswerWire {
        topic_id: topic.to_string(),
        request_id: request_id.into(),
        command_id: command_id.into(),
        answer: answer.into(),
    };
    let decline_of = |request_id: &str, note: Option<&str>| ExpertDeclineWire {
        topic_id: topic.to_string(),
        request_id: request_id.into(),
        command_id: Uuid::now_v7().to_string(),
        note: note.map(Into::into),
    };
    let command_of = |request_id: &str| ExpertExchangeCommandWire {
        topic_id: topic.to_string(),
        request_id: request_id.into(),
        command_id: Uuid::now_v7().to_string(),
    };
    let events = store.event_count();
    let fresh = || Uuid::now_v7().to_string();
    let anonymous = [
        with_request_principal(
            None,
            answer_expert_request(answer_of(&sent.request_id, &fresh(), "A")),
        )
        .await
        .map(drop),
        with_request_principal(
            None,
            decline_expert_request(decline_of(&sent.request_id, None)),
        )
        .await
        .map(drop),
        with_request_principal(None, withdraw_expert_answer(command_of(&sent.request_id)))
            .await
            .map(drop),
        with_request_principal(
            None,
            withdraw_expert_request(session.session_id.clone(), sent.request_id.clone(), fresh()),
        )
        .await
        .map(drop),
        with_request_principal(
            None,
            read_sent_expert_requests_reflected(session.session_id.clone(), None),
        )
        .await
        .map(drop),
        with_request_principal(
            None,
            find_expert_answer_candidates(topic.to_string(), "First?".into(), None),
        )
        .await
        .map(drop),
        with_request_principal(
            None,
            read_expert_answer_candidate(topic.to_string(), sent.request_id.clone(), None),
        )
        .await
        .map(drop),
    ];
    for result in anonymous {
        let error = result.expect_err("anonymous").to_string();
        assert!(
            error == refusal(MessageCodeWire::Unauthenticated),
            "{error}"
        );
    }

    // Nobody but the eligible recipient can respond, and nobody can tell a
    // request exists: a party with nothing addressed to them gets the very
    // same "not found" as a bystander, the requester or an outsider.
    let unknown = with_request_principal(
        Some(actor(recipient)),
        answer_expert_request(answer_of(&fresh(), &fresh(), "A")),
    )
    .await
    .expect_err("nothing addressed")
    .to_string();
    assert!(unknown == refusal(MessageCodeWire::NotFound), "{unknown}");
    for who in [owner, bystander, colleague, outsider] {
        let answered = with_request_principal(
            Some(actor(who)),
            answer_expert_request(answer_of(&sent.request_id, &fresh(), "A")),
        )
        .await
        .expect_err("not the recipient")
        .to_string();
        assert_eq!(answered, unknown);
        let declined = with_request_principal(
            Some(actor(who)),
            decline_expert_request(decline_of(&sent.request_id, Some("N"))),
        )
        .await
        .expect_err("not the recipient")
        .to_string();
        assert_eq!(declined, unknown);
        let withdrawn = with_request_principal(
            Some(actor(who)),
            withdraw_expert_answer(command_of(&sent.request_id)),
        )
        .await
        .expect_err("not the responder")
        .to_string();
        assert_eq!(withdrawn, unknown);
    }
    // Only the session owner may withdraw a request.
    for who in [recipient, bystander, colleague, outsider] {
        let error = with_request_principal(
            Some(actor(who)),
            withdraw_expert_request(session.session_id.clone(), sent.request_id.clone(), fresh()),
        )
        .await
        .expect_err("non-owner withdrawal")
        .to_string();
        assert!(error == refusal(MessageCodeWire::NotFound), "{error}");
    }
    assert_eq!(store.event_count(), events, "refused calls write nothing");

    // The recipient answers; a retry of the same command is not a second answer.
    let command = fresh();
    let answered = with_request_principal(
        Some(actor(recipient)),
        answer_expert_request(answer_of(&sent.request_id, &command, "Use cohort B.")),
    )
    .await
    .expect("recipient answers");
    let retried = with_request_principal(
        Some(actor(recipient)),
        answer_expert_request(answer_of(&sent.request_id, &command, "Use cohort B.")),
    )
    .await
    .expect("same command replays");
    assert_eq!(retried, answered);
    assert_eq!(store.event_count(), events + 1, "one answer event");
    let response = answered.response.as_ref().expect("answered response");
    assert_eq!(response.state, ExpertResponseStateWire::Answered);
    let keys = answered_keys(response);
    assert_eq!(
        (keys.state.as_str(), keys.answer.as_str(), keys.available),
        ("answered", "Use cohort B.", true)
    );
    assert_eq!(keys.context_topic_version, sent.context_topic_version);
    assert!(keys.responded_at_micros > 0);
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct IncomingKeys {
        request_id: String,
        requester: String,
        question: String,
        reason: String,
        context_topic_version: u64,
        sent_at_micros: i64,
        response: AnsweredResponseKeys,
    }
    let text = serde_json::to_string(&answered).expect("answered json");
    let item: IncomingKeys = serde_json::from_str(&text).expect("exact answered keys");
    assert_eq!(
        (
            item.request_id.as_str(),
            item.requester.as_str(),
            item.question.as_str(),
            item.reason.as_str()
        ),
        (sent.request_id.as_str(), "junho", "First?", "because")
    );
    assert_eq!(
        (item.context_topic_version, Some(item.sent_at_micros)),
        (sent.context_topic_version, sent.sent_at_micros)
    );
    assert_eq!(item.response.answer, "Use cohort B.");
    for private in [session.session_id.as_str(), turn.as_str()] {
        assert!(!text.contains(private), "{text}");
    }
    let twice = with_request_principal(
        Some(actor(recipient)),
        answer_expert_request(answer_of(&sent.request_id, &fresh(), "Again")),
    )
    .await
    .expect_err("one response per request")
    .to_string();
    assert!(
        twice == refusal(MessageCodeWire::ExchangeNotOpen),
        "{twice}"
    );
    let late = with_request_principal(
        Some(actor(owner)),
        withdraw_expert_request(session.session_id.clone(), sent.request_id.clone(), fresh()),
    )
    .await
    .expect_err("an answered request stays")
    .to_string();
    assert!(late == refusal(MessageCodeWire::ExchangeNotOpen), "{late}");
    assert_eq!(store.event_count(), events + 1);

    // The requester reads the answer, attributed and with the same exact keys.
    let owner_view = sent_list(owner, &session.session_id)
        .await
        .expect("owner list with answer");
    let with_answer = owner_view
        .iter()
        .find(|request| request.request_id == sent.request_id)
        .expect("answered request");
    let keys = answered_keys(with_answer.response.as_ref().expect("owner sees response"));
    assert_eq!(
        (keys.state.as_str(), keys.answer.as_str(), keys.available),
        ("answered", "Use cohort B.", true)
    );

    // Scoped reuse: only the two parties, together or alone, see the answer.
    let find = |who: Uuid, question: &str, with: Option<Uuid>| {
        let (topic, question) = (topic.to_string(), question.to_owned());
        async move {
            with_request_principal(
                Some(actor(who)),
                find_expert_answer_candidates(topic, question, with.map(|id| id.to_string())),
            )
            .await
            .expect("candidate lookup")
        }
    };
    let found = find(owner, "first", None).await;
    assert_eq!(found.len(), 1);
    assert_eq!(
        (
            found[0].request_id.as_str(),
            found[0].source,
            found[0].author.as_str(),
            found[0].requester.as_str(),
            found[0].answer.as_str()
        ),
        (
            sent.request_id.as_str(),
            ExpertAnswerSourceWire::AnswerToYou,
            "jimin",
            "You",
            "Use cohort B."
        )
    );
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct CandidateKeys {
        request_id: String,
        source: String,
        author: String,
        requester: String,
        question: String,
        answer: String,
        context_topic_version: u64,
        changed_context: Vec<String>,
    }
    let text = serde_json::to_string(&found[0]).expect("candidate json");
    let keys: CandidateKeys = serde_json::from_str(&text).expect("exact candidate keys");
    assert_eq!(
        (
            keys.request_id.as_str(),
            keys.source.as_str(),
            keys.author.as_str(),
            keys.requester.as_str(),
            keys.question.as_str(),
            keys.answer.as_str()
        ),
        (
            sent.request_id.as_str(),
            "answer_to_you",
            "jimin",
            "You",
            "First?",
            "Use cohort B."
        )
    );
    assert_eq!(keys.context_topic_version, sent.context_topic_version);
    assert!(keys.changed_context.is_empty());
    for private in [session.session_id.as_str(), turn.as_str()] {
        assert!(!text.contains(private), "{text}");
    }
    assert_eq!(find(owner, "FIRST?", Some(recipient)).await, found);
    let own = find(recipient, "First", Some(owner)).await;
    assert_eq!(
        (own.len(), own[0].source, own[0].author.as_str()),
        (1, ExpertAnswerSourceWire::YourAnswer, "You")
    );
    for (who, with) in [
        (owner, Some(bystander)),
        (owner, Some(colleague)),
        (recipient, Some(colleague)),
        (bystander, None),
        (bystander, Some(owner)),
        (colleague, Some(recipient)),
        (outsider, None),
    ] {
        assert!(find(who, "First?", with).await.is_empty(), "{who} {with:?}");
    }
    let read = |who: Uuid, with: Option<Uuid>| {
        let (topic, request) = (topic.to_string(), sent.request_id.clone());
        async move {
            with_request_principal(
                Some(actor(who)),
                read_expert_answer_candidate(topic, request, with.map(|id| id.to_string())),
            )
            .await
            .expect("candidate read")
        }
    };
    assert_eq!(read(owner, None).await.as_ref(), found.first());
    assert_eq!(read(owner, Some(colleague)).await, None);
    assert_eq!(read(bystander, None).await, None);
    assert_eq!(store.event_count(), events + 1, "reuse writes nothing");

    // Raise the limit so the blocked request and one more can be sent.
    let parsed_session = Uuid::parse_str(&session.session_id).expect("session id");
    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: store.as_ref(),
            reader: store.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        ideapot_application::RaiseQuestionLimitRequest {
            session_id: parsed_session,
            new_limit: 6,
            command_id: Uuid::now_v7(),
        },
    )
    .await
    .expect("raise limit");
    resume_ai_session(
        store.as_ref(),
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        parsed_session,
        Uuid::now_v7(),
    )
    .await
    .expect("resume");
    with_request_principal(
        Some(actor(owner)),
        send_expert_request(
            session.session_id.clone(),
            waiting.request_id.clone(),
            fresh(),
        ),
    )
    .await
    .expect("send the blocked request");
    let third = with_request_principal(
        Some(actor(owner)),
        request_expert_clarification(create(&session.session_id, &turn, recipient, "Third?")),
    )
    .await
    .expect("third request");
    assert_eq!(third.status, ExpertRequestStatusWire::Pending);
    let remaining = third.remaining;

    // Cannot answer, with a note; the requester withdraws the third request.
    let declined = with_request_principal(
        Some(actor(recipient)),
        decline_expert_request(decline_of(&waiting.request_id, Some("Not my area"))),
    )
    .await
    .expect("decline");
    let response = declined.response.expect("declined response");
    assert_eq!(
        (response.state, response.note.as_deref(), response.answer),
        (ExpertResponseStateWire::Declined, Some("Not my area"), None)
    );
    let withdrawn = with_request_principal(
        Some(actor(owner)),
        withdraw_expert_request(
            session.session_id.clone(),
            third.request_id.clone(),
            fresh(),
        ),
    )
    .await
    .expect("owner withdraws");
    assert_eq!(
        withdrawn.response.map(|response| response.state),
        Some(ExpertResponseStateWire::RequestWithdrawn)
    );
    assert_eq!(
        withdrawn.remaining, remaining,
        "the question is not returned"
    );
    let after_withdrawal = ready(incoming(Some(recipient)).await.expect("recipient list"));
    assert!(after_withdrawal
        .iter()
        .all(|request| request.request_id != third.request_id));
    assert_eq!(after_withdrawal.len(), 2);

    // The responder withdraws the answer: its body is gone everywhere.
    let taken_back = with_request_principal(
        Some(actor(recipient)),
        withdraw_expert_answer(command_of(&sent.request_id)),
    )
    .await
    .expect("withdraw answer");
    let response = taken_back.response.expect("withdrawn response");
    assert_eq!(
        (response.state, response.answer),
        (ExpertResponseStateWire::AnswerWithdrawn, None)
    );
    let again = with_request_principal(
        Some(actor(recipient)),
        withdraw_expert_answer(command_of(&sent.request_id)),
    )
    .await
    .expect_err("nothing left to withdraw")
    .to_string();
    assert!(
        again == refusal(MessageCodeWire::NoAnswerToWithdraw),
        "{again}"
    );
    assert!(find(owner, "First?", None).await.is_empty());
    assert_eq!(read(owner, None).await, None);
    let owner_view = sent_list(owner, &session.session_id)
        .await
        .expect("owner list after responses");
    let state_of = |request_id: &str| {
        owner_view
            .iter()
            .find(|request| request.request_id == request_id)
            .and_then(|request| request.response.clone())
    };
    let first = state_of(&sent.request_id).expect("first response");
    assert_eq!(
        (first.state, first.answer),
        (ExpertResponseStateWire::AnswerWithdrawn, None)
    );
    let second = state_of(&waiting.request_id).expect("second response");
    assert_eq!(
        (second.state, second.note.as_deref(), second.available),
        (ExpertResponseStateWire::Declined, Some("Not my area"), true)
    );
    assert_eq!(
        state_of(&third.request_id).map(|response| response.state),
        Some(ExpertResponseStateWire::RequestWithdrawn)
    );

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
    assert!(error == refusal(MessageCodeWire::NotFound), "{error}");
    let after = sent_list(owner, &session.session_id)
        .await
        .expect("owner list after removal");
    let first = after
        .iter()
        .find(|request| request.request_id == sent.request_id)
        .expect("first request");
    assert_eq!(
        (
            first.status,
            first.recipient_handle.clone(),
            first.recipient_can_see
        ),
        (ExpertRequestStatusWire::Pending, None, false)
    );
    // A removed responder's note is no longer provided to the requester.
    let declined = after
        .iter()
        .find(|request| request.request_id == waiting.request_id)
        .and_then(|request| request.response.clone())
        .expect("declined response");
    assert_eq!(
        (declined.state, declined.note, declined.available),
        (ExpertResponseStateWire::Declined, None, false)
    );
}
