// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-11 corrections and later statements: only the member who
//! recorded a statement corrects it, any member records what the client said
//! later, unknown numbers, 0 and another topic's numbers are refused alike
//! without an identifier, outsiders cannot tell a topic from a missing one, a
//! removed recorder's retry is "not found", results carry only numbers and
//! versions, and every member reads the same S-11 and S-02 afterwards.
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
        correct_client_statement, pose_client_question, read_client_relay, record_client_answer,
        record_client_opinion, supersede_client_statement,
    },
    workbench::{read_topic_workbench, submit_workbench},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use ideapot_wire::{
    workbench::{
        ClaimReviewNeedWire, TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire,
    },
    ClientChannelWire, ClientCorrectionResultWire, ClientRelayWire, ClientStatementCitationWire,
    ClientSupersessionResultWire, CorrectClientStatementWire, PoseClientQuestionWire,
    RecordClientAnswerWire, RecordClientOpinionWire, SupersedeClientStatementWire,
};
use std::{collections::BTreeSet, sync::Arc};
use support::refusal::refusal;

const NOW: i64 = 1_762_214_400_000_000;
const DAY: i64 = 86_400_000_000;
const QUESTION: &str = "Which pilot boundary should the team confirm?";
const ANSWER: &str = "The pilot covers the north region only.";
const CORRECTED: &str = "The pilot covers the north and east regions.";
const LATER: &str = "The pilot now covers every region.";
const OPINION: &str = "We would rather see weekly summaries than a dashboard.";
const SPEAKER: &str = "Ms. Han, client PM";
const REASON: &str = "I wrote down only the first region the client named.";
const CLAIM_P: &str = "The pilot boundary is the north region";
const NOT_RECORDER: MessageCodeWire = MessageCodeWire::NotStatementRecorder;
const NO_SUCH_STATEMENT: MessageCodeWire = MessageCodeWire::NoSuchClientStatement;
const ALREADY_SUPERSEDED: MessageCodeWire = MessageCodeWire::StatementSuperseded;
const REASON_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientCorrectionReason,
};
const QUOTE_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientQuote,
};
const CONFLICT: MessageCodeWire = MessageCodeWire::ContextChanged;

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

/// The S-11 read without its clock: what every member must read alike.
fn shared_relay(mut read: ClientRelayWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("client relay DTO")
}

/// The S-02 read without its clock.
fn shared_workbench(mut read: TopicWorkbenchWire) -> TopicWorkbenchWire {
    read.read_at_micros = 0;
    read
}

fn correction(
    topic_id: Uuid,
    statement: u64,
    version: u64,
    quote: &str,
    reason: &str,
) -> CorrectClientStatementWire {
    CorrectClientStatementWire {
        command_id: Uuid::now_v7(),
        topic_id,
        statement,
        version,
        quote: quote.into(),
        speaker: SPEAKER.into(),
        channel: ClientChannelWire::Email,
        source_time_micros: NOW - DAY,
        reason: reason.into(),
    }
}

fn later(topic_id: Uuid, supersedes: u64, quote: &str) -> SupersedeClientStatementWire {
    SupersedeClientStatementWire {
        command_id: Uuid::now_v7(),
        topic_id,
        supersedes,
        quote: quote.into(),
        speaker: SPEAKER.into(),
        channel: ClientChannelWire::Call,
        source_time_micros: NOW - DAY,
        changes: Vec::new(),
    }
}

async fn correct(
    who: Option<Uuid>,
    request: CorrectClientStatementWire,
) -> Result<ClientCorrectionResultWire, String> {
    with_request_principal(who.map(actor), correct_client_statement(request))
        .await
        .map_err(|error| error.to_string())
}

async fn supersede(
    who: Option<Uuid>,
    request: SupersedeClientStatementWire,
) -> Result<ClientSupersessionResultWire, String> {
    with_request_principal(who.map(actor), supersede_client_statement(request))
        .await
        .map_err(|error| error.to_string())
}

async fn relay(who: Uuid, topic: Uuid) -> ClientRelayWire {
    with_request_principal(Some(actor(who)), read_client_relay(topic.to_string()))
        .await
        .expect("client relay read")
}

async fn workbench(who: Uuid, topic: Uuid) -> TopicWorkbenchWire {
    with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
        .await
        .expect("workbench read")
}

/// A correction or a later statement's numbers and versions, without the
/// cursor a replay may move.
fn corrected(result: &ClientCorrectionResultWire) -> (u64, u64, Option<u64>) {
    (
        result.statement,
        result.version,
        result.context_topic_version,
    )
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
async fn corrections_and_later_statements_are_authorized_refused_alike_and_read_alike() {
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
    for title in ["Client correction topic", "Other topic"] {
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
    let not_found = refusal(MessageCodeWire::NotFound);

    // C keeps question 1, records the client's answer (statement 1) and an
    // opinion (statement 2); the other topic holds three opinions, so
    // number 3 exists only there.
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
    for (target_topic, quotes) in [
        (topic, vec![OPINION]),
        (other, vec!["Other one", "Other two", "Other three"]),
    ] {
        for quote in quotes {
            with_request_principal(
                Some(actor(consultant)),
                record_client_opinion(RecordClientOpinionWire {
                    command_id: Uuid::now_v7(),
                    topic_id: target_topic,
                    quote: quote.into(),
                    speaker: SPEAKER.into(),
                    channel: ClientChannelWire::Meeting,
                    source_time_micros: NOW - DAY,
                    changes: Vec::new(),
                }),
            )
            .await
            .expect("opinion");
        }
    }

    // A records claim P interpreting statement 1 at wording 1.
    let claim_p = with_request_principal(
        Some(actor(owner)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RecordClaim {
                body: CLAIM_P.into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                interprets: vec![ClientStatementCitationWire {
                    statement: 1,
                    version: 1,
                }],
            },
        }),
    )
    .await
    .expect("citing claim")
    .target_id;
    let t = relay(owner, topic).await.topic_version;

    // Refusals write nothing and carry no identifier.
    let before = store.event_count();
    // The owner is not the recorder.
    let not_recorder = correct(Some(owner), correction(topic, 1, 1, CORRECTED, REASON)).await;
    assert_eq!(
        not_recorder.as_ref().map(corrected),
        Err(&refusal(NOT_RECORDER))
    );
    assert!(!contains_uuid(&not_recorder.unwrap_err()));
    // An unknown number, 0 and another topic's number are refused alike.
    let mut unknown = Vec::new();
    for statement in [999, 0, 3] {
        unknown.push(
            correct(
                Some(consultant),
                correction(topic, statement, 1, CORRECTED, REASON),
            )
            .await
            .map(|result| corrected(&result)),
        );
        unknown.push(
            supersede(Some(related), later(topic, statement, LATER))
                .await
                .map(|result| (result.statement, result.supersedes, None)),
        );
    }
    for refused in &unknown {
        assert_eq!(refused, &Err(refusal(NO_SUCH_STATEMENT)));
        assert!(!contains_uuid(refused.as_ref().unwrap_err()));
    }
    // Controls in the original text are refused before anything is read.
    assert_eq!(
        correct(
            Some(consultant),
            correction(topic, 1, 1, CORRECTED, "Typo\u{85}")
        )
        .await
        .map(|result| corrected(&result)),
        Err(refusal(REASON_CONTROL))
    );
    assert_eq!(
        correct(
            Some(consultant),
            correction(topic, 1, 1, &format!("\u{85}{CORRECTED}"), REASON)
        )
        .await
        .map(|result| corrected(&result)),
        Err(refusal(QUOTE_CONTROL))
    );
    // A non-member cannot tell this topic from a random one, and an
    // unauthenticated caller learns nothing either.
    assert_eq!(
        correct(None, correction(topic, 1, 1, CORRECTED, REASON))
            .await
            .map(|result| corrected(&result)),
        Err(not_found.clone())
    );
    let mut outside = Vec::new();
    for target_topic in [topic, Uuid::now_v7()] {
        outside.push(
            correct(
                Some(outsider),
                correction(target_topic, 1, 1, CORRECTED, REASON),
            )
            .await
            .map(|result| corrected(&result)),
        );
        outside.push(
            supersede(Some(outsider), later(target_topic, 1, LATER))
                .await
                .map(|result| (result.statement, result.supersedes, None)),
        );
    }
    for refused in &outside {
        assert_eq!(refused, &Err(not_found.clone()));
    }
    assert_eq!(store.event_count(), before, "every refusal writes nothing");

    // C corrects statement 1, which P interprets: the same commit advances
    // the context, and the result names only numbers and versions.
    let request = correction(topic, 1, 1, CORRECTED, REASON);
    let first = correct(Some(consultant), request.clone())
        .await
        .expect("the recorder corrects");
    assert_eq!(
        keys_of(&first),
        ["context_topic_version", "cursor", "statement", "version"]
    );
    assert_eq!(corrected(&first), (1, 2, Some(t + 1)));
    assert!(!contains_uuid(&serde_json::to_string(&first).unwrap()));
    // The same request is answered with the first receipt, although the
    // statement is at wording 2 now; the same command with other input and
    // a new command at the old wording conflict.
    let after = store.event_count();
    let replayed = correct(Some(consultant), request.clone())
        .await
        .expect("replay");
    assert_eq!(corrected(&replayed), corrected(&first));
    let mut changed = request.clone();
    changed.reason = "Another reason.".into();
    assert_eq!(
        correct(Some(consultant), changed)
            .await
            .map(|result| corrected(&result)),
        Err(refusal(CONFLICT))
    );
    assert_eq!(
        correct(
            Some(consultant),
            correction(topic, 1, 1, "Yet another wording.", REASON)
        )
        .await
        .map(|result| corrected(&result)),
        Err(refusal(CONFLICT))
    );
    assert_eq!(
        store.event_count(),
        after,
        "a replay and conflicts write nothing"
    );

    // Correcting the uncited, unmarked opinion leaves the topic version.
    let quiet = correct(
        Some(consultant),
        correction(topic, 2, 1, "We would rather see weekly summaries.", REASON),
    )
    .await
    .expect("the recorder corrects the opinion");
    assert_eq!(keys_of(&quiet), ["cursor", "statement", "version"]);
    assert_eq!(corrected(&quiet), (2, 2, None));
    assert_eq!(relay(owner, topic).await.topic_version, t + 1);

    // B, who did not record it, records what the client said later instead
    // of statement 1; recording it again against statement 1 is refused.
    let superseding = supersede(Some(related), later(topic, 1, LATER))
        .await
        .expect("any member records what the client said later");
    assert_eq!(
        keys_of(&superseding),
        ["context_topic_version", "cursor", "statement", "supersedes"]
    );
    assert_eq!(
        (
            superseding.statement,
            superseding.supersedes,
            superseding.context_topic_version
        ),
        (3, 1, Some(t + 2))
    );
    assert!(!contains_uuid(
        &serde_json::to_string(&superseding).unwrap()
    ));
    let before = store.event_count();
    let again = supersede(Some(owner), later(topic, 1, "Something else again."))
        .await
        .map(|result| result.statement);
    assert_eq!(again, Err(refusal(ALREADY_SUPERSEDED)));
    assert!(!contains_uuid(&again.unwrap_err()));
    assert_eq!(store.event_count(), before);

    // Every member reads the same S-11: the current wording, the correction
    // with the earlier wording, both supersession links and P citing the
    // earlier wording; the only identifier is P's.
    let allowed: BTreeSet<Uuid> = [claim_p].into();
    let mut reads = Vec::new();
    for who in [owner, related, consultant] {
        let value = relay(who, topic).await;
        let [question] = value.questions.as_slice() else {
            panic!("reader {who}: one question");
        };
        let [answer, later_answer] = question.answers.as_slice() else {
            panic!("reader {who}: the answer and what the client said later");
        };
        assert_eq!(
            (answer.statement, answer.version(), answer.quote.as_str()),
            (1, 2, CORRECTED),
            "reader {who}"
        );
        let [fixed] = answer.corrections.as_slice() else {
            panic!("reader {who}: one correction");
        };
        assert_eq!(
            (
                fixed.version,
                fixed.reason.as_str(),
                fixed.corrected_by.as_str(),
                fixed.context_topic_version,
                fixed.previous.version,
                fixed.previous.quote.as_str()
            ),
            (2, REASON, "consultant", Some(t + 1), 1, ANSWER),
            "reader {who}"
        );
        assert_eq!(answer.superseded_by, Some(3), "reader {who}");
        assert_eq!(
            (
                later_answer.statement,
                later_answer.supersedes.map(|earlier| earlier.statement),
                later_answer.quote.as_str()
            ),
            (3, Some(1), LATER),
            "reader {who}"
        );
        let [interpretation] = answer.interpretations.as_slice() else {
            panic!("reader {who}: P interprets statement 1");
        };
        assert_eq!(
            (interpretation.claim_id, interpretation.cited_version),
            (claim_p, Some(1)),
            "reader {who}"
        );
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

    // Every member reads the same S-02 candidates, and P needs review for
    // the changed statement it interprets.
    let mut workbenches = Vec::new();
    for who in [owner, related, consultant] {
        let read = shared_workbench(workbench(who, topic).await);
        let candidates = read
            .client_statements
            .iter()
            .map(|candidate| {
                (
                    candidate.statement,
                    candidate.version,
                    candidate.superseded_by,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            candidates,
            [(1, 2, Some(3)), (2, 2, None), (3, 1, None)],
            "reader {who}"
        );
        let json = serde_json::to_string(&read.client_statements).expect("candidates");
        assert!(!contains_uuid(&json), "reader {who}: {json}");
        let p = read
            .claims
            .iter()
            .find(|claim| claim.claim_id == claim_p)
            .expect("P on S-02");
        assert_eq!(
            read.claim_review_need(p),
            Some(ClaimReviewNeedWire::CitedClientStatementChanged),
            "reader {who}"
        );
        workbenches.push(read.client_statements);
    }
    for value in &workbenches[1..] {
        assert_eq!(value, &workbenches[0]);
    }

    // The other topic is untouched.
    let other_read = relay(consultant, other).await;
    assert!(other_read
        .opinions
        .iter()
        .all(|said| said.corrections.is_empty() && said.superseded_by.is_none()));

    // Once C is removed, C's retry of the confirmed correction is "not
    // found" like any other request of C's, and writes nothing.
    membership
        .apply(topic, consultant, MembershipAction::Remove)
        .await;
    let before = store.event_count();
    assert_eq!(
        correct(Some(consultant), request)
            .await
            .map(|result| corrected(&result)),
        Err(not_found.clone())
    );
    assert_eq!(
        correct(
            Some(consultant),
            correction(topic, 3, 1, "Every region.", REASON)
        )
        .await
        .map(|result| corrected(&result)),
        Err(not_found)
    );
    assert_eq!(store.event_count(), before);
}
