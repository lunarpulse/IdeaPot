// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-function boundary for private key questions: adoption is owner-only,
//! authenticated and existence-hiding; the proposals DTO carries no event id or
//! content ref; another member's S-07 is the same whether or not someone else
//! adopted a set and recorded private answers.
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
    routes::{
        adopt_key_questions, check_topic_breadth_depth, load_topic_ai_reflected,
        open_topic_ai_session,
    },
    understanding::{read_topic_understanding_reflected, submit_understanding},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    understanding::{
        AlignmentCheckWire, KeyQuestionAnswerInputWire, KeyQuestionWire, MisunderstandingMarkWire,
        PersonalAnswerInputWire, PersonalAnswersInputWire, PersonalSetStatusWire, StanceWire,
        TopicUnderstandingWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    AdoptKeyQuestionInputWire, AdoptKeyQuestionsWire, AreaImportanceWire,
    BreadthDepthCheckRequestWire, CheckAreaRequestWire, ProposalStatusWire, ReflectedReadWire,
};
use std::sync::{Arc, Mutex};
use support::refusal::refusal;

const P1: &str = "Proposed question one sentinel";
const P1_POINT: &str = "Point one of question one sentinel";
const P2: &str = "Proposed question two sentinel";
const P2_POINTS: [&str; 2] = [
    "Point one of question two sentinel",
    "Point two of question two sentinel",
];
const OWNER_EDIT: &str = "Owner edited question sentinel";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// A breadth and depth check answers with coverage for two requested areas
/// and two proposals; anything else gets a plain answer. Every request is
/// recorded so the test can count model calls.
#[derive(Default)]
struct ProposalModel {
    requests: Mutex<Vec<ModelRequest>>,
}

impl ProposalModel {
    fn calls(&self) -> usize {
        self.requests.lock().expect("model log").len()
    }
}

#[async_trait]
impl ModelPort for ProposalModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let check = request.purpose == BREADTH_DEPTH_CHECK_PURPOSE;
        self.requests.lock().expect("model log").push(request);
        let (coverage, key_questions) = if check {
            (
                vec![
                    CoverageFinding {
                        requested_area: Some(1),
                        label: String::new(),
                        level: CoverageLevel::Missing,
                        note: "Depth note for area 1".into(),
                    },
                    CoverageFinding {
                        requested_area: Some(2),
                        label: String::new(),
                        level: CoverageLevel::Shallow,
                        note: "Depth note for area 2".into(),
                    },
                ],
                vec![
                    ProposedKeyQuestion {
                        question: P1.into(),
                        misunderstandings: vec![P1_POINT.into()],
                    },
                    ProposedKeyQuestion {
                        question: P2.into(),
                        misunderstandings: P2_POINTS.iter().map(|point| (*point).into()).collect(),
                    },
                ],
            )
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["Check answer sentinel".into()],
            hypotheses: Vec::new(),
            unknowns: vec!["An uncertainty is not a point to mark".into()],
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
            coverage,
            key_questions,
            clarification: None,
        })
    }
}

fn ready<T>(read: ReflectedReadWire<T>) -> T {
    match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    }
}

/// Exactly the keys of the proposals of one check; every one must be present
/// except the optional adopted version.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposalKeys {
    #[serde(default)]
    adopted_for_topic_version: Option<u64>,
    questions: Vec<ProposalQuestionKeys>,
    replaces_current: bool,
    status: ProposalStatusWire,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposalQuestionKeys {
    proposal: u32,
    question: String,
    misunderstandings: Vec<String>,
}

/// Exactly the S-07 keys of a member without a private set.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct UnderstandingKeys {
    schema_version: u32,
    topic_id: Uuid,
    topic_version: u64,
    read_at_micros: i64,
    key_questions: Vec<KeyQuestionWire>,
    my_checks: Vec<CheckKeys>,
    my_stances: Vec<StanceWire>,
    shared_stances: Vec<StanceWire>,
}

/// Exactly the keys of a check recorded without private answers.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckKeys {
    alignment_id: Uuid,
    topic_version: u64,
    answers: Vec<ideapot_wire::understanding::KeyQuestionAnswerWire>,
    reason: String,
    outcome: String,
    recorded_at_micros: i64,
    invalidation: Option<ideapot_wire::understanding::AlignmentInvalidationWire>,
    context_changed: bool,
}

/// The serialized S-07 of a member without a private set has exactly the
/// pre-4.9 keys, every one carrying the read's value.
fn assert_legacy_keys(json: &str, value: &TopicUnderstandingWire) {
    let UnderstandingKeys {
        schema_version,
        topic_id,
        topic_version,
        read_at_micros,
        key_questions,
        my_checks,
        my_stances,
        shared_stances,
    } = serde_json::from_str(json).expect("exactly the pre-4.9 S-07 keys");
    assert_eq!(schema_version, value.schema_version);
    assert_eq!(topic_id, value.topic_id);
    assert_eq!(topic_version, value.topic_version);
    assert_eq!(read_at_micros, value.read_at_micros);
    assert_eq!(key_questions, value.key_questions);
    assert_eq!(my_stances, value.my_stances);
    assert_eq!(shared_stances, value.shared_stances);
    assert_eq!(my_checks.len(), value.my_checks.len());
    for (keys, check) in my_checks.into_iter().zip(&value.my_checks) {
        let CheckKeys {
            alignment_id,
            topic_version,
            answers,
            reason,
            outcome,
            recorded_at_micros,
            invalidation,
            context_changed,
        } = keys;
        assert_eq!(alignment_id, check.alignment_id);
        assert_eq!(topic_version, check.topic_version);
        assert_eq!(answers, check.answers);
        assert_eq!(reason, check.reason);
        assert_eq!(outcome, check.outcome);
        assert_eq!(recorded_at_micros, check.recorded_at_micros);
        assert_eq!(invalidation, check.invalidation);
        assert_eq!(context_changed, check.context_changed);
        assert!(check.personal_answers.is_empty());
    }
}

async fn understanding(who: Uuid, topic: Uuid) -> TopicUnderstandingWire {
    with_request_principal(
        Some(actor(who)),
        read_topic_understanding_reflected(topic.to_string(), None),
    )
    .await
    .map(ready)
    .expect("own S-07 read")
}

async fn submit(who: Uuid, topic: Uuid, action: UnderstandingActionWire) -> Uuid {
    with_request_principal(
        Some(actor(who)),
        submit_understanding(UnderstandingCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
    .expect("understanding command")
    .target_id
}

#[tokio::test]
async fn private_key_questions_are_owner_only_and_leave_no_trace_for_other_members() {
    let owner = Uuid::from_u128(1);
    let member = Uuid::from_u128(2);
    let outsider = Uuid::from_u128(9);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(member, "jimin");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Pilot rollout".into(),
            purpose: "Decide the pilot".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for action in [
        MembershipAction::Admit,
        MembershipAction::Relate {
            reason: "Reviews pilot evidence".into(),
        },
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
                member_id: member,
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
    let model = Arc::new(ProposalModel::default());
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
        ai_model: Some(model.clone()),
        ai_model_id: Some("test-model".into()),
        ai_question_limit: Some(5),
        ai_context_input_budget: Some(1500),
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });

    // A shared key question both members can answer; the member records a
    // plain check and opens their own session before the owner does anything.
    let shared = submit(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Shared key question sentinel".into(),
        },
    )
    .await;
    let version = understanding(member, topic).await.topic_version;
    let member_check = UnderstandingActionWire::RecordAlignment {
        topic_version: version,
        answers: vec![KeyQuestionAnswerInputWire {
            question_id: shared,
            answer: "Member shared answer".into(),
            meaning_unclear: false,
        }],
        reason: "Member reason".into(),
        personal: None,
    };
    let member_request = serde_json::to_string(&member_check).expect("request json");
    assert!(!member_request.contains("personal"), "{member_request}");
    submit(member, topic, member_check).await;
    let member_session = with_request_principal(
        Some(actor(member)),
        open_topic_ai_session(topic.to_string()),
    )
    .await
    .expect("member's own session");
    let member_before = understanding(member, topic).await;
    assert_eq!(member_before.my_key_questions, None);
    assert_eq!(member_before.my_checks.len(), 1);
    assert_eq!(member_before.my_checks[0].outcome, "Aligned");
    let member_before_json = serde_json::to_string(&member_before).expect("member S-07 json");
    assert_legacy_keys(&member_before_json, &member_before);

    // The owner's check proposes two questions; nothing adopted yet.
    let session =
        with_request_principal(Some(actor(owner)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("owner session");
    let session_id = Uuid::parse_str(&session.session_id).expect("session id");
    let checked = support::job::answered(
        with_request_principal(
            Some(actor(owner)),
            check_topic_breadth_depth(BreadthDepthCheckRequestWire {
                session_id: session.session_id.clone(),
                command_id: Uuid::now_v7().to_string(),
                areas: vec![
                    CheckAreaRequestWire {
                        label: "Pilot evidence sentinel".into(),
                        importance: AreaImportanceWire::High,
                    },
                    CheckAreaRequestWire {
                        label: "Rollout timeline sentinel".into(),
                        importance: AreaImportanceWire::Normal,
                    },
                ],
            }),
        )
        .await
        .expect("owner check"),
    )
    .await;
    assert_eq!(checked.breadth_depth_checks.len(), 1);
    let check = &checked.breadth_depth_checks[0];
    let check_id = check.check_id.clone();
    let proposed_json = serde_json::to_string(
        check
            .proposals
            .as_ref()
            .expect("the check proposed questions"),
    )
    .expect("proposals json");
    assert!(
        !proposed_json.contains("adopted_for_topic_version"),
        "{proposed_json}"
    );
    let proposed: ProposalKeys =
        serde_json::from_str(&proposed_json).expect("exact proposal keys before adoption");
    assert_eq!(proposed.status, ProposalStatusWire::Current);
    assert_eq!(proposed.adopted_for_topic_version, None);
    assert!(!proposed.replaces_current);
    assert_eq!(
        proposed
            .questions
            .iter()
            .map(|question| (
                question.proposal,
                question.question.as_str(),
                question.misunderstandings.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (1, P1, vec![P1_POINT.to_owned()]),
            (
                2,
                P2,
                P2_POINTS.iter().map(|point| (*point).to_owned()).collect()
            ),
        ]
    );

    let adopt = |session_id: String, check_id: String| AdoptKeyQuestionsWire {
        session_id,
        command_id: Uuid::now_v7().to_string(),
        check_id,
        questions: vec![
            AdoptKeyQuestionInputWire {
                proposal: 1,
                question: OWNER_EDIT.into(),
            },
            AdoptKeyQuestionInputWire {
                proposal: 2,
                question: P2.into(),
            },
        ],
    };
    let events = store.event_count();
    let calls = model.calls();

    // Anonymous callers are refused first.
    let anonymous = with_request_principal(
        None,
        adopt_key_questions(adopt(session.session_id.clone(), check_id.clone())),
    )
    .await
    .expect_err("anonymous adoption")
    .to_string();
    assert!(
        anonymous == refusal(MessageCodeWire::Unauthenticated),
        "{anonymous}"
    );
    // An unknown session, the owner's session and check used by another
    // member or an outsider, and the owner's check id through the member's
    // own session are all the same "not found".
    let unknown = with_request_principal(
        Some(actor(owner)),
        adopt_key_questions(adopt(
            Uuid::now_v7().to_string(),
            Uuid::now_v7().to_string(),
        )),
    )
    .await
    .expect_err("unknown session")
    .to_string();
    assert!(unknown == refusal(MessageCodeWire::NotFound), "{unknown}");
    for (who, session_id, check_id) in [
        (member, session.session_id.clone(), check_id.clone()),
        (outsider, session.session_id.clone(), check_id.clone()),
        (
            member,
            Uuid::now_v7().to_string(),
            Uuid::now_v7().to_string(),
        ),
        (member, member_session.session_id.clone(), check_id.clone()),
        (
            member,
            member_session.session_id.clone(),
            Uuid::now_v7().to_string(),
        ),
        (
            owner,
            session.session_id.clone(),
            Uuid::now_v7().to_string(),
        ),
    ] {
        let denied = with_request_principal(
            Some(actor(who)),
            adopt_key_questions(adopt(session_id.clone(), check_id.clone())),
        )
        .await
        .expect_err("refused adoption")
        .to_string();
        assert_eq!(denied, unknown, "{who} {session_id} {check_id}");
    }
    assert_eq!(
        store.event_count(),
        events,
        "refused adoptions write nothing"
    );
    assert_eq!(model.calls(), calls, "adoption never calls the model");

    // The owner adopts: one event, no model call, no debit.
    let adopted = with_request_principal(
        Some(actor(owner)),
        adopt_key_questions(adopt(session.session_id.clone(), check_id.clone())),
    )
    .await
    .expect("owner adoption");
    assert_eq!(store.event_count(), events + 1, "one KeyQuestionsAdopted");
    assert_eq!(model.calls(), calls);
    assert_eq!(adopted.remaining, checked.remaining);
    assert_eq!(adopted.questions_used, checked.questions_used);
    assert_eq!(adopted.breadth_depth_checks.len(), 1);
    let proposals_json = serde_json::to_string(
        adopted.breadth_depth_checks[0]
            .proposals
            .as_ref()
            .expect("proposals after adoption"),
    )
    .expect("proposals json");
    let keys: ProposalKeys =
        serde_json::from_str(&proposals_json).expect("exact proposal keys after adoption");
    assert_eq!(keys.status, ProposalStatusWire::Current);
    assert_eq!(keys.adopted_for_topic_version, Some(version));
    assert!(!keys.replaces_current);
    assert_eq!(keys.questions.len(), 2);
    // The proposals keep the AI's sentences; the owner's edit lives in the set.
    assert_eq!(keys.questions[0].question, P1);
    assert!(!proposals_json.contains(OWNER_EDIT), "{proposals_json}");

    // The owner's own S-07 shows the set; their private check records it.
    let own = understanding(owner, topic).await;
    assert_eq!(own.topic_version, version);
    let set = own.my_key_questions.clone().expect("owner's private set");
    assert_eq!(set.status, PersonalSetStatusWire::Current);
    assert_eq!(set.topic_version, version);
    assert_eq!(set.source_check, 1);
    assert!(!set.included_in_latest_check);
    assert_eq!(
        set.questions
            .iter()
            .map(|question| (
                question.question.as_str(),
                question.edited,
                question.misunderstandings.len()
            ))
            .collect::<Vec<_>>(),
        vec![(OWNER_EDIT, true, 1), (P2, false, 2)]
    );
    let personal = PersonalAnswersInputWire {
        set_id: set.set_id,
        answers: set
            .questions
            .iter()
            .enumerate()
            .map(|(index, question)| PersonalAnswerInputWire {
                question_id: question.question_id,
                answer: format!("Owner private answer {index}"),
                marks: (0..question.misunderstandings.len())
                    .map(|point| {
                        if index == 0 && point == 0 {
                            MisunderstandingMarkWire::Disagree
                        } else {
                            MisunderstandingMarkWire::Understood
                        }
                    })
                    .collect(),
            })
            .collect(),
    };
    let owner_check = submit(
        owner,
        topic,
        UnderstandingActionWire::RecordAlignment {
            topic_version: version,
            answers: vec![KeyQuestionAnswerInputWire {
                question_id: shared,
                answer: "Owner shared answer".into(),
                meaning_unclear: false,
            }],
            reason: "Owner private reason sentinel".into(),
            personal: Some(personal),
        },
    )
    .await;
    let own = understanding(owner, topic).await;
    let own_json = serde_json::to_string(&own).expect("owner S-07 json");
    assert!(own_json.contains("\"my_key_questions\""), "{own_json}");
    assert!(own_json.contains("\"personal_answers\""), "{own_json}");
    assert!(own_json.contains(OWNER_EDIT));
    let latest: &AlignmentCheckWire = own.my_checks.first().expect("owner's check");
    assert_eq!(latest.alignment_id, owner_check);
    assert_eq!(latest.outcome, "Aligned", "disagreement does not hold");
    assert_eq!(latest.personal_answers.len(), 2);
    assert_eq!(
        latest.personal_answers[0].question.as_deref(),
        Some(OWNER_EDIT)
    );
    assert_eq!(
        latest.personal_answers[0]
            .marks
            .iter()
            .map(|mark| mark.mark)
            .collect::<Vec<_>>(),
        vec![MisunderstandingMarkWire::Disagree]
    );
    assert!(
        own.my_key_questions
            .as_ref()
            .expect("set still shown")
            .included_in_latest_check
    );

    // The check and adoption recorded only AI-session events: no alignment,
    // stance, decision or objection was written for anyone by the AI path.
    let recorded = store.events();
    let mut set_ids = Vec::new();
    let mut private_ids = Vec::new();
    for event in &recorded {
        if event.header.stream_id == session_id {
            assert!(
                matches!(event.event, DomainEvent::AiSession(_)),
                "{:?}",
                event.event
            );
            private_ids.push(event.header.event_id.to_string());
        }
        if let DomainEvent::AiSession(AiSessionEvent::KeyQuestionsAdopted {
            set_id,
            questions,
            ..
        }) = &event.event
        {
            set_ids.push(*set_id);
            private_ids.push(set_id.to_string());
            for question in questions {
                private_ids.push(question.question_id.to_string());
                private_ids.push(question.question.content_id.to_string());
                private_ids.extend(
                    question
                        .misunderstandings
                        .iter()
                        .map(|reference| reference.content_id.to_string()),
                );
            }
        }
    }
    assert_eq!(set_ids, vec![set.set_id], "one adoption, one set");
    let alignments = recorded
        .iter()
        .filter(|event| matches!(event.event, DomainEvent::AlignmentRecorded(_)))
        .count();
    assert_eq!(alignments, 2, "only the two human checks");
    assert!(!recorded.iter().any(|event| matches!(
        event.event,
        DomainEvent::StanceRecorded(_) | DomainEvent::ObjectionRaised(_)
    )));

    // No event id, set id, question id or content ref of the set crosses the
    // session DTO.
    let session_json = serde_json::to_string(&adopted).expect("session json");
    for private in &private_ids {
        assert!(!session_json.contains(private.as_str()), "{private}");
    }

    // The other member's S-07 is exactly what it was before the owner's set
    // and private check existed.
    let member_after = understanding(member, topic).await;
    assert_eq!(member_after, member_before);
    let member_after_json = serde_json::to_string(&member_after).expect("member S-07 json");
    assert_eq!(member_after_json, member_before_json);
    assert_legacy_keys(&member_after_json, &member_after);
    for secret in [
        "my_key_questions",
        "personal_answers",
        OWNER_EDIT,
        P1,
        P1_POINT,
        P2,
        P2_POINTS[0],
        P2_POINTS[1],
        "Owner private answer",
        "Owner private reason sentinel",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain(private_ids.iter().cloned())
    .chain([owner_check.to_string(), set.set_id.to_string()])
    {
        assert!(
            !member_after_json.contains(&secret),
            "{secret}: {member_after_json}"
        );
    }
    // The member's S-03 panel carries their own session without any trace of it.
    let member_panel = with_request_principal(
        Some(actor(member)),
        load_topic_ai_reflected(topic.to_string(), None),
    )
    .await
    .map(ready)
    .expect("member panel");
    assert_eq!(
        member_panel
            .3
            .as_ref()
            .expect("member's own session in panel")
            .session_id,
        member_session.session_id
    );
    let member_panel_json = serde_json::to_string(&member_panel).expect("member panel json");
    for secret in [
        "breadth_depth_checks",
        "\"proposals\"",
        OWNER_EDIT,
        P1,
        P2,
        P1_POINT,
        check_id.as_str(),
        session.session_id.as_str(),
    ] {
        assert!(
            !member_panel_json.contains(secret),
            "{secret}: {member_panel_json}"
        );
    }
}
