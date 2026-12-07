// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-11 client opinions and S-02 team interpretations: a
//! member who is not related records an opinion, members cite client
//! statements by S-11 number, another topic's numbers, unknown numbers and
//! version 0 are refused alike without an identifier, outsiders cannot tell a
//! topic from a missing one, and every member reads the same S-11 and the
//! same S-02 statement candidates.
#![cfg(feature = "server")]

use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys, uuids},
        render_stub::StubContentRenderPort,
    },
    MembershipAction, MembershipRequest, OpenTopicRequest, Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    client_relay::{
        pose_client_question, read_client_relay, record_client_answer, record_client_opinion,
    },
    workbench::{read_topic_workbench, submit_workbench},
};
use ideapot_wire::{
    workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire},
    ClientChannelWire, ClientInterpretationWire, ClientOpinionResultWire, ClientRelayWire,
    ClientStatementCandidateWire, ClientStatementCitationWire, ClientStatementKindWire,
    PoseClientQuestionWire, RecordClientAnswerWire, RecordClientOpinionWire,
};
use std::{collections::BTreeSet, sync::Arc};

const NOW: i64 = 1_762_214_400_000_000;
const DAY: i64 = 86_400_000_000;
const QUESTION: &str = "Which pilot boundary should the team confirm?";
const ANSWER: &str = "The pilot covers the north region only.";
const OPINION: &str = "We would rather see weekly summaries than a dashboard.";
const SPEAKER: &str = "Ms. Han, client PM";
const CLAIM_P: &str = "The pilot boundary is the north region";
const CLAIM_Q: &str = "The client prefers written weekly summaries";
const NO_SUCH_STATEMENT: &str = "Choose client statements recorded in this topic's client relay.";
const NO_EVIDENCE: &str = "verified facts require at least one readable evidence item";
const CONFLICT: &str = "Context changed since you loaded it; reload to compare";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn refusal(message: &str) -> String {
    dioxus::prelude::ServerFnError::new(message).to_string()
}

/// The coded refusal of a topic the caller cannot reach, as the workbench
/// command answers it: the same message and a `TopicUnavailable` code.
fn topic_unavailable(message: &str) -> String {
    dioxus::prelude::ServerFnError::ServerError {
        message: message.into(),
        code: 500,
        details: Some(ideapot_wire::refusal_details(
            ideapot_wire::MessageCodeWire::TopicUnavailable,
        )),
    }
    .to_string()
}

fn keys_of<T: serde::Serialize>(value: &T) -> Vec<String> {
    keys(&serde_json::to_string(value).expect("DTO"))
}

/// The S-11 read without its clock: what every member must read alike.
fn shared_relay(mut read: ClientRelayWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("client relay DTO")
}

fn opinion_request(topic_id: Uuid, quote: &str) -> RecordClientOpinionWire {
    RecordClientOpinionWire {
        command_id: Uuid::now_v7(),
        topic_id,
        quote: quote.into(),
        speaker: SPEAKER.into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: NOW - DAY,
        changes: Vec::new(),
    }
}

async fn opinion(
    who: Option<Uuid>,
    request: RecordClientOpinionWire,
) -> Result<ClientOpinionResultWire, String> {
    with_request_principal(who.map(actor), record_client_opinion(request))
        .await
        .map_err(|error| error.to_string())
}

async fn relay(who: Uuid, topic: Uuid) -> ClientRelayWire {
    with_request_principal(Some(actor(who)), read_client_relay(topic.to_string()))
        .await
        .expect("client relay read")
}

async fn statements(who: Uuid, topic: Uuid) -> Vec<ClientStatementCandidateWire> {
    with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
        .await
        .expect("workbench read")
        .client_statements
}

async fn citations(who: Uuid, topic: Uuid, claim: Uuid) -> Vec<ClientStatementCitationWire> {
    with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
        .await
        .expect("workbench read")
        .claims
        .into_iter()
        .find(|candidate| candidate.claim_id == claim)
        .expect("claim on S-02")
        .interprets
}

async fn submit(
    who: Option<Uuid>,
    topic: Uuid,
    action: WorkbenchActionWire,
) -> Result<WorkbenchResultWire, String> {
    with_request_principal(
        who.map(actor),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
    .map_err(|error| error.to_string())
}

fn cite(pairs: &[(u64, u64)]) -> Vec<ClientStatementCitationWire> {
    pairs
        .iter()
        .map(|&(statement, version)| ClientStatementCitationWire { statement, version })
        .collect()
}

fn claim(body: &str, interprets: Vec<ClientStatementCitationWire>) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: "Uncertainty".into(),
        evidence: Vec::new(),
        condition: None,
        scope: None,
        review_result: None,
        interprets,
    }
}

struct Membership<'a> {
    store: &'a Arc<MemoryCommitPort>,
    ids: &'a FakeId,
    clock: &'a FakeClock,
    owner: Uuid,
}

impl Membership<'_> {
    async fn apply(&self, topic: Uuid, member: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            self.ids,
            self.clock,
            &actor(self.owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: member,
                action,
            },
        )
        .await
        .expect("membership change");
    }
}

#[tokio::test]
async fn client_opinions_and_interpretations_are_member_recorded_refused_alike_and_read_alike() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related (the recorder) and E is a member of another topic only.
    let owner = Uuid::from_u128(90);
    let related = Uuid::from_u128(91);
    let consultant = Uuid::from_u128(93);
    let outsider = Uuid::from_u128(94);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (related, "jimin"),
        (consultant, "consultant"),
        (outsider, "outsider"),
    ] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(NOW / 1_000));
    let mut topics = Vec::new();
    for title in ["Client interpretation topic", "Other topic"] {
        topics.push(
            handle_open_topic(
                store.as_ref(),
                &ids,
                clock.as_ref(),
                &actor(owner),
                OpenTopicRequest {
                    command_id: Uuid::now_v7(),
                    title: title.into(),
                    purpose: "Decide the pilot boundary".into(),
                },
            )
            .await
            .expect("open topic")
            .topic_id,
        );
    }
    let topic = topics[0];
    let other = topics[1];
    let membership = Membership {
        store: &store,
        ids: &ids,
        clock: clock.as_ref(),
        owner,
    };
    for member in [related, consultant] {
        membership
            .apply(topic, member, MembershipAction::Admit)
            .await;
    }
    for member in [consultant, outsider] {
        membership
            .apply(other, member, MembershipAction::Admit)
            .await;
    }
    for member in [owner, related] {
        membership
            .apply(
                topic,
                member,
                MembershipAction::Relate {
                    reason: "Owns the pilot boundary".into(),
                },
            )
            .await;
    }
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
    let not_found = refusal("not found");
    let t = with_request_principal(Some(actor(owner)), read_client_relay(topic.to_string()))
        .await
        .expect("client relay read")
        .topic_version;

    // C keeps question 1 and records the client's answer (statement 1).
    with_request_principal(
        Some(actor(consultant)),
        pose_client_question(PoseClientQuestionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            question: QUESTION.into(),
        }),
    )
    .await
    .expect("non-related member poses");
    let answered = with_request_principal(
        Some(actor(consultant)),
        record_client_answer(RecordClientAnswerWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            question: 1,
            quote: ANSWER.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannelWire::Email,
            source_time_micros: NOW - DAY,
            changes: Vec::new(),
        }),
    )
    .await
    .expect("non-related member answers");
    assert_eq!(answered.statement, Some(1));

    // A non-member's opinion cannot tell this topic from a random one, and
    // an unauthenticated caller learns nothing either.
    let before = store.event_count();
    assert_eq!(
        opinion(None, opinion_request(topic, OPINION)).await,
        Err(not_found.clone())
    );
    let mut outsider_opinions = Vec::new();
    for target_topic in [topic, Uuid::now_v7()] {
        outsider_opinions
            .push(opinion(Some(outsider), opinion_request(target_topic, OPINION)).await);
    }
    assert_eq!(outsider_opinions[0], outsider_opinions[1]);
    assert_eq!(outsider_opinions[0], Err(not_found.clone()));
    assert_eq!(
        store.event_count(),
        before,
        "a refused opinion writes nothing"
    );

    // C records the client's opinion (statement 2): the result names only
    // the statement number and the topic version is unchanged.
    let recorded = opinion(Some(consultant), opinion_request(topic, OPINION))
        .await
        .expect("non-related member records an opinion");
    assert_eq!(keys_of(&recorded), ["cursor", "statement"]);
    assert_eq!(
        (recorded.statement, recorded.context_topic_version),
        (2, None)
    );
    assert!(!contains_uuid(&serde_json::to_string(&recorded).unwrap()));
    assert_eq!(relay(owner, topic).await.topic_version, t);

    // The other topic holds three opinions, so number 3 exists only there.
    for quote in ["Other one", "Other two", "Other three"] {
        opinion(Some(consultant), opinion_request(other, quote))
            .await
            .expect("opinion in the other topic");
    }

    // A cites the answer, B cites the opinion and the answer (normalized to
    // number order); neither changes the topic version.
    let claim_p = submit(Some(owner), topic, claim(CLAIM_P, cite(&[(1, 1)])))
        .await
        .expect("citing claim")
        .target_id;
    let claim_q = submit(
        Some(related),
        topic,
        claim(CLAIM_Q, cite(&[(2, 1), (1, 1)])),
    )
    .await
    .expect("citing claim")
    .target_id;
    assert_eq!(citations(consultant, topic, claim_p).await, cite(&[(1, 1)]));
    assert_eq!(
        citations(consultant, topic, claim_q).await,
        cite(&[(1, 1), (2, 1)])
    );
    assert_eq!(relay(owner, topic).await.topic_version, t);

    // Another topic's number, an unknown number and version 0 are refused
    // alike with no identifier; a stale version conflicts; too many or
    // duplicate citations and a verified fact backed only by citations are
    // refused; none of them writes.
    let before = store.event_count();
    let unknown = submit(Some(owner), topic, claim("Unknown", cite(&[(999, 1)]))).await;
    assert_eq!(
        unknown.as_ref().map(|result| result.target_id),
        Err(&refusal(NO_SUCH_STATEMENT))
    );
    for interprets in [cite(&[(3, 1)]), cite(&[(1, 0)])] {
        let refused = submit(Some(owner), topic, claim("Unknown", interprets.clone())).await;
        assert_eq!(refused, unknown, "{interprets:?}");
        let text = refused.unwrap_err();
        assert!(!contains_uuid(&text), "{text}");
    }
    assert_eq!(
        submit(Some(owner), topic, claim("Stale", cite(&[(1, 2)])))
            .await
            .map(|result| result.target_id),
        Err(refusal(CONFLICT))
    );
    let nine = (1..=9).map(|statement| (statement, 1)).collect::<Vec<_>>();
    assert_eq!(
        submit(Some(owner), topic, claim("Many", cite(&nine)))
            .await
            .map(|result| result.target_id),
        Err(refusal("Cite at most 8 client statements."))
    );
    assert_eq!(
        submit(Some(owner), topic, claim("Twice", cite(&[(1, 1), (1, 1)])))
            .await
            .map(|result| result.target_id),
        Err(refusal("Cite each client statement only once."))
    );
    assert_eq!(
        submit(
            Some(owner),
            topic,
            WorkbenchActionWire::RecordClaim {
                body: "The client confirmed the north boundary".into(),
                form: "Claim".into(),
                state: "Verified fact".into(),
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: Some("Checked with the client".into()),
                interprets: cite(&[(1, 1)]),
            },
        )
        .await
        .map(|result| result.target_id),
        Err(refusal(NO_EVIDENCE))
    );

    // A non-member's citing claim reads like a random topic's.
    let mut outsider_claims = Vec::new();
    for target_topic in [topic, Uuid::now_v7()] {
        outsider_claims.push(
            submit(
                Some(outsider),
                target_topic,
                claim("Outside", cite(&[(1, 1)])),
            )
            .await
            .map(|result| result.target_id),
        );
    }
    assert_eq!(outsider_claims[0], outsider_claims[1]);
    // `submit_workbench` refuses a missing or inaccessible topic with the same
    // coded `TopicUnavailable` refusal the reads give (the message is unchanged).
    assert_eq!(outsider_claims[0], Err(topic_unavailable("not found")));
    assert_eq!(store.event_count(), before, "every refusal writes nothing");

    // Every member reads the same S-11: the opinion apart from the answers,
    // each statement with the claims citing it in record order, and no
    // identifier but those claims' ids.
    let allowed: BTreeSet<Uuid> = [claim_p, claim_q].into();
    let p_line = ClientInterpretationWire {
        claim_id: claim_p,
        version: 1,
        text: CLAIM_P.into(),
        state: "Uncertainty".into(),
        author: "junho".into(),
        cited_version: None,
    };
    let q_line = ClientInterpretationWire {
        claim_id: claim_q,
        version: 1,
        text: CLAIM_Q.into(),
        state: "Uncertainty".into(),
        author: "jimin".into(),
        cited_version: None,
    };
    let mut reads = Vec::new();
    for who in [owner, related, consultant] {
        let value = relay(who, topic).await;
        assert!(
            keys_of(&value).contains(&"opinions".to_owned()),
            "reader {who}"
        );
        let [recorded_opinion] = value.opinions.as_slice() else {
            panic!("reader {who}: one opinion");
        };
        assert_eq!(
            keys_of(recorded_opinion),
            [
                "channel",
                "interpretations",
                "quote",
                "recorded_at_micros",
                "recorder",
                "source_time_micros",
                "speaker",
                "statement",
                "topic_version"
            ],
            "reader {who}"
        );
        assert_eq!(
            (
                recorded_opinion.statement,
                recorded_opinion.quote.as_str(),
                recorded_opinion.speaker.as_str(),
                recorded_opinion.recorder.as_str(),
                recorded_opinion.topic_version
            ),
            (2, OPINION, SPEAKER, "consultant", t)
        );
        assert_eq!(
            recorded_opinion.interpretations.as_slice(),
            std::slice::from_ref(&q_line)
        );
        assert_eq!(
            keys_of(&recorded_opinion.interpretations[0]),
            ["author", "claim_id", "state", "text", "version"]
        );
        let [question] = value.questions.as_slice() else {
            panic!("reader {who}: one question");
        };
        let [answer] = question.answers.as_slice() else {
            panic!("reader {who}: one answer");
        };
        assert_eq!(answer.statement, 1);
        assert_eq!(answer.interpretations, [p_line.clone(), q_line.clone()]);
        let json = shared_relay(value);
        assert_eq!(uuids(&json), allowed, "reader {who}: {json}");
        for id in [owner, related, consultant, outsider, topic, other] {
            assert!(!json.contains(&id.to_string()), "reader {who}");
        }
        reads.push(json);
    }
    for value in &reads[1..] {
        assert_eq!(value, &reads[0]);
    }

    // Every member reads the same S-02 statement candidates: numbers, kinds,
    // question numbers, dates and the recorder's handle, no identifier.
    let expected = vec![
        ClientStatementCandidateWire {
            statement: 1,
            version: 1,
            kind: ClientStatementKindWire::Answer,
            question: Some(1),
            recorder: "consultant".into(),
            source_time_micros: NOW - DAY,
            superseded_by: None,
        },
        ClientStatementCandidateWire {
            statement: 2,
            version: 1,
            kind: ClientStatementKindWire::Opinion,
            question: None,
            recorder: "consultant".into(),
            source_time_micros: NOW - DAY,
            superseded_by: None,
        },
    ];
    for who in [owner, related, consultant] {
        let candidates = statements(who, topic).await;
        assert_eq!(candidates, expected, "reader {who}");
        assert_eq!(
            keys_of(&candidates[1]),
            [
                "kind",
                "question",
                "recorder",
                "source_time_micros",
                "statement",
                "version"
            ]
        );
        let json = serde_json::to_string(&candidates).expect("candidates");
        assert!(!contains_uuid(&json), "reader {who}: {json}");
        assert!(!json.contains(OPINION) && !json.contains(ANSWER));
    }

    // The other topic is untouched by this topic's citations.
    let other_read = relay(consultant, other).await;
    assert_eq!(other_read.opinions.len(), 3);
    assert!(other_read
        .opinions
        .iter()
        .all(|recorded| recorded.interpretations.is_empty()));
    assert_eq!(
        statements(outsider, other)
            .await
            .iter()
            .map(|candidate| (candidate.statement, candidate.kind, candidate.question))
            .collect::<Vec<_>>(),
        [
            (1, ClientStatementKindWire::Opinion, None),
            (2, ClientStatementKindWire::Opinion, None),
            (3, ClientStatementKindWire::Opinion, None),
        ]
    );
}
