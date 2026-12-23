// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-11 commands and reads: every current member can record,
//! all members read the same identifier-free records, and outsiders learn
//! nothing about whether a topic or question exists.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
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
        pose_client_question, read_client_relay, read_client_relay_reflected, record_client_answer,
    },
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use ideapot_wire::{
    ClientChannelWire, ClientQuestionStatusWire, ClientRelayResultWire, ClientRelayWire,
    PoseClientQuestionWire, RecordClientAnswerWire,
};
use std::{collections::BTreeSet, sync::Arc};
use support::refusal::refusal;

const NOW: i64 = 1_762_214_400_000_000;
const QUESTION: &str = "Which pilot boundary should the team confirm?";
const QUOTE: &str = "The first pilot covers the north region only.";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn keys_of<T: serde::Serialize>(value: &T) -> Vec<String> {
    keys(&serde_json::to_string(value).expect("DTO"))
}

fn shared(mut read: ClientRelayWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("client relay DTO")
}

/// The only identifiers S-11 may carry (epic 6 entry 4): the claims that
/// currently interpret a client statement, which every member reads on S-02.
fn cited_claims(read: &ClientRelayWire) -> BTreeSet<Uuid> {
    read.questions
        .iter()
        .flat_map(|question| &question.answers)
        .flat_map(|answer| &answer.interpretations)
        .chain(
            read.opinions
                .iter()
                .flat_map(|opinion| &opinion.interpretations),
        )
        .map(|interpretation| interpretation.claim_id)
        .collect()
}

fn question_request(topic_id: Uuid) -> PoseClientQuestionWire {
    PoseClientQuestionWire {
        command_id: Uuid::now_v7(),
        topic_id,
        question: QUESTION.into(),
    }
}

fn answer_request(topic_id: Uuid) -> RecordClientAnswerWire {
    RecordClientAnswerWire {
        command_id: Uuid::now_v7(),
        topic_id,
        question: 1,
        quote: QUOTE.into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: NOW - 86_400_000_000,
        changes: Vec::new(),
    }
}

async fn pose(
    who: Option<Uuid>,
    request: PoseClientQuestionWire,
) -> Result<ClientRelayResultWire, String> {
    with_request_principal(who.map(actor), pose_client_question(request))
        .await
        .map_err(|error| error.to_string())
}

async fn answer(
    who: Option<Uuid>,
    request: RecordClientAnswerWire,
) -> Result<ClientRelayResultWire, String> {
    with_request_principal(who.map(actor), record_client_answer(request))
        .await
        .map_err(|error| error.to_string())
}

async fn read(who: Option<Uuid>, topic: String) -> Result<ClientRelayWire, String> {
    with_request_principal(who.map(actor), read_client_relay(topic))
        .await
        .map_err(|error| error.to_string())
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
async fn client_relay_is_member_writable_shared_identifier_free_and_hidden_from_outsiders() {
    let owner = Uuid::from_u128(80);
    let related_a = Uuid::from_u128(81);
    let related_b = Uuid::from_u128(82);
    let consultant = Uuid::from_u128(83);
    let outsider = Uuid::from_u128(84);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (related_a, "jimin"),
        (related_b, "doyeon"),
        (consultant, "consultant"),
        (outsider, "outsider"),
    ] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(NOW / 1_000));
    let mut topics = Vec::new();
    for title in ["Client relay topic", "Other topic"] {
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
    for member in [related_a, related_b, consultant] {
        membership
            .apply(topic, member, MembershipAction::Admit)
            .await;
    }
    membership
        .apply(other, outsider, MembershipAction::Admit)
        .await;
    for member in [owner, related_a, related_b] {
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
    let not_found = refusal(MessageCodeWire::NotFound);
    let before = store.event_count();
    assert_eq!(
        pose(None, question_request(topic)).await,
        Err(not_found.clone())
    );
    assert_eq!(
        answer(None, answer_request(topic)).await,
        Err(not_found.clone())
    );
    assert_eq!(read(None, topic.to_string()).await, Err(not_found.clone()));
    assert_eq!(
        with_request_principal(None, read_client_relay_reflected(topic.to_string(), None))
            .await
            .map_err(|error| error.to_string()),
        Err(not_found.clone())
    );
    for target in [topic, Uuid::now_v7()] {
        assert_eq!(
            pose(Some(outsider), question_request(target)).await,
            Err(not_found.clone())
        );
        assert_eq!(
            answer(Some(outsider), answer_request(target)).await,
            Err(not_found.clone())
        );
        assert_eq!(
            read(Some(outsider), target.to_string()).await,
            Err(not_found.clone())
        );
    }
    for invalid in ["not-an-id", ""] {
        assert_eq!(
            read(Some(owner), invalid.into()).await,
            Err(not_found.clone())
        );
        assert_eq!(
            with_request_principal(
                Some(actor(owner)),
                read_client_relay_reflected(invalid.into(), None),
            )
            .await
            .map_err(|error| error.to_string()),
            Err(not_found.clone())
        );
    }
    assert_eq!(store.event_count(), before, "all refusals are read-only");
    let start = read(Some(owner), topic.to_string()).await.unwrap();
    assert!(start.questions.is_empty());
    let request = question_request(topic);
    let saved = pose(Some(consultant), request.clone())
        .await
        .expect("non-related member poses");
    assert_eq!(keys_of(&saved), ["cursor", "question", "statement"]);
    assert_eq!((saved.question, saved.statement), (1, None));
    assert!(!contains_uuid(&serde_json::to_string(&saved).unwrap()));
    let request_answer = answer_request(topic);
    let recorded = answer(Some(consultant), request_answer.clone())
        .await
        .expect("non-related member answers");
    assert_eq!(keys_of(&recorded), ["cursor", "question", "statement"]);
    assert_eq!((recorded.question, recorded.statement), (1, Some(1)));
    assert!(!contains_uuid(&serde_json::to_string(&recorded).unwrap()));

    let mut reads = Vec::new();
    for who in [owner, related_a, related_b, consultant] {
        let value = read(Some(who), topic.to_string())
            .await
            .expect("member read");
        assert_eq!(
            keys_of(&value),
            [
                "questions",
                "read_at_micros",
                "schema_version",
                "topic_version"
            ]
        );
        assert_eq!(
            (value.schema_version, value.topic_version),
            (1, start.topic_version)
        );
        assert_eq!(value.questions.len(), 1);
        let question = &value.questions[0];
        assert_eq!(
            keys_of(question),
            [
                "answers",
                "author",
                "posed_at_micros",
                "question",
                "status",
                "text",
                "topic_version"
            ]
        );
        assert_eq!(question.question, 1);
        assert_eq!(question.text, QUESTION);
        assert_eq!(question.author, "consultant");
        assert_eq!(question.status, ClientQuestionStatusWire::AnswerRecorded);
        assert_eq!(question.answers.len(), 1);
        let answer = &question.answers[0];
        assert_eq!(
            keys_of(answer),
            [
                "channel",
                "quote",
                "recorded_at_micros",
                "recorder",
                "source_time_micros",
                "speaker",
                "statement",
                "topic_version"
            ]
        );
        assert_eq!(answer.quote, QUOTE);
        assert_eq!(answer.recorder, "consultant");
        assert_eq!(answer.speaker, "Ms. Han, client PM");
        assert_eq!(answer.channel, ClientChannelWire::Email);
        let allowed = cited_claims(&value);
        let json = shared(value);
        assert_eq!(uuids(&json), allowed, "{json}");
        reads.push(json);
    }
    for value in &reads[1..] {
        assert_eq!(value, &reads[0]);
    }
    let reflected = with_request_principal(
        Some(actor(related_a)),
        read_client_relay_reflected(topic.to_string(), None),
    )
    .await
    .expect("reflected member read");
    let ideapot_wire::ReflectedReadWire::Ready { value, .. } = reflected else {
        panic!("reflected read is ready at its own position");
    };
    assert_eq!(shared(value), reads[0]);
    let before = store.event_count();
    let mut invalid = answer_request(topic);
    invalid.quote = "Line\u{7}bell".into();
    assert_eq!(
        answer(Some(consultant), invalid).await,
        Err(refusal(MessageCodeWire::ControlCharacters {
            field: RefusalFieldWire::ClientQuote
        }))
    );
    assert_eq!(store.event_count(), before);
    for source_time_micros in [1, -1, NOW + 1, i64::MIN, i64::MAX] {
        let mut invalid_date = request_answer.clone();
        invalid_date.source_time_micros = source_time_micros;
        assert_eq!(
            answer(Some(consultant), invalid_date).await,
            Err(refusal(MessageCodeWire::DateFormat {
                field: RefusalFieldWire::ClientSaidOn
            })),
            "an invalid date is refused before replay: {source_time_micros}"
        );
        assert_eq!(store.event_count(), before, "invalid dates write nothing");
    }
    assert_eq!(
        shared(read(Some(owner), topic.to_string()).await.unwrap()),
        reads[0]
    );
    assert_eq!(
        pose(Some(consultant), request.clone()).await.unwrap(),
        saved
    );
    assert_eq!(
        answer(Some(consultant), request_answer.clone())
            .await
            .unwrap(),
        recorded
    );
    assert_eq!(store.event_count(), before, "replays add no records");

    membership
        .apply(topic, consultant, MembershipAction::Remove)
        .await;
    let before = store.event_count();
    assert_eq!(
        pose(Some(consultant), request).await,
        Err(not_found.clone())
    );
    assert_eq!(
        answer(Some(consultant), request_answer).await,
        Err(not_found.clone())
    );
    assert_eq!(
        read(Some(consultant), topic.to_string()).await,
        Err(not_found)
    );
    assert_eq!(
        store.event_count(),
        before,
        "revocation precedes receipt replay"
    );
    let after = read(Some(owner), topic.to_string()).await.unwrap();
    assert_eq!(after.questions[0].author, "a former member");
    assert_eq!(after.questions[0].answers[0].recorder, "a former member");
    assert!(read(Some(outsider), other.to_string())
        .await
        .unwrap()
        .questions
        .is_empty());
}
