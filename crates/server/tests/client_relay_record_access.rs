// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-11 relays and no responses: any current member, related
//! or not, records that a question was relayed and that the client did not
//! respond; outsiders cannot tell a topic from a missing one; results carry
//! only numbers; a reason with control characters is refused before anything
//! is read or written, wherever the character stands; every member reads the
//! same identifier-free S-11 afterwards.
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
        pose_client_question, read_client_relay, record_client_no_response,
        record_client_question_relayed,
    },
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use ideapot_wire::{
    ClientChannelWire, ClientNoResponseResultWire, ClientQuestionRelayedResultWire,
    ClientQuestionStatusWire, ClientRelayWire, PoseClientQuestionWire, RecordClientNoResponseWire,
    RecordClientQuestionRelayedWire,
};
use std::sync::Arc;
use support::refusal::refusal;

const NOW: i64 = 1_762_214_400_000_000;
const DAY: i64 = 86_400_000_000;
const QUESTION: &str = "Which pilot boundary should the team confirm?";
const REASON: &str = "No reply after two reminders.";
const REASON_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientNoResponseReason,
};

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
fn shared(mut read: ClientRelayWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("client relay DTO")
}

fn relay_request(topic_id: Uuid) -> RecordClientQuestionRelayedWire {
    RecordClientQuestionRelayedWire {
        command_id: Uuid::now_v7(),
        topic_id,
        question: 1,
        channel: ClientChannelWire::Email,
        relayed_on_micros: NOW - DAY,
    }
}

fn no_response_request(topic_id: Uuid, reason: &str) -> RecordClientNoResponseWire {
    RecordClientNoResponseWire {
        command_id: Uuid::now_v7(),
        topic_id,
        question: 1,
        relay: 1,
        checked_on_micros: NOW,
        reason: reason.into(),
    }
}

async fn relay(
    who: Option<Uuid>,
    request: RecordClientQuestionRelayedWire,
) -> Result<ClientQuestionRelayedResultWire, String> {
    with_request_principal(who.map(actor), record_client_question_relayed(request))
        .await
        .map_err(|error| error.to_string())
}

async fn no_response(
    who: Option<Uuid>,
    request: RecordClientNoResponseWire,
) -> Result<ClientNoResponseResultWire, String> {
    with_request_principal(who.map(actor), record_client_no_response(request))
        .await
        .map_err(|error| error.to_string())
}

async fn read(who: Option<Uuid>, topic: Uuid) -> Result<ClientRelayWire, String> {
    with_request_principal(who.map(actor), read_client_relay(topic.to_string()))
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
async fn relays_and_no_responses_are_member_writable_hidden_from_outsiders_and_read_alike() {
    // A: the owner, related; B: related; C: a member, not related; E: a
    // member of another topic only.
    let owner = Uuid::from_u128(80);
    let related = Uuid::from_u128(81);
    let consultant = Uuid::from_u128(82);
    let outsider = Uuid::from_u128(83);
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
    for title in ["Client relay record topic", "Other topic"] {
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
    membership
        .apply(other, outsider, MembershipAction::Admit)
        .await;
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
    let posed = with_request_principal(
        Some(actor(consultant)),
        pose_client_question(PoseClientQuestionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            question: QUESTION.into(),
        }),
    )
    .await
    .expect("the consultant keeps question 1");
    assert_eq!((posed.question, posed.statement), (1, None));
    let start = shared(read(Some(owner), topic).await.unwrap());

    // Without a principal both commands are "not found"; an outsider's relay
    // and no response read exactly as for a random topic id; nothing is
    // written.
    let not_found = refusal(MessageCodeWire::NotFound);
    let before = store.event_count();
    assert_eq!(
        relay(None, relay_request(topic)).await,
        Err(not_found.clone())
    );
    assert_eq!(
        no_response(None, no_response_request(topic, REASON)).await,
        Err(not_found.clone())
    );
    let mut outsider_relays = Vec::new();
    let mut outsider_no_responses = Vec::new();
    for target in [topic, Uuid::now_v7()] {
        outsider_relays.push(relay(Some(outsider), relay_request(target)).await);
        outsider_no_responses
            .push(no_response(Some(outsider), no_response_request(target, REASON)).await);
    }
    assert_eq!(outsider_relays[0], outsider_relays[1]);
    assert_eq!(outsider_relays[0], Err(not_found.clone()));
    assert_eq!(outsider_no_responses[0], outsider_no_responses[1]);
    assert_eq!(outsider_no_responses[0], Err(not_found.clone()));
    assert_eq!(store.event_count(), before, "all refusals are read-only");
    assert_eq!(shared(read(Some(owner), topic).await.unwrap()), start);

    // The non-related member records the relay and the no response; each
    // result carries only numbers and the cursor.
    let request_relay = relay_request(topic);
    let relayed = relay(Some(consultant), request_relay.clone())
        .await
        .expect("a non-related member records a relay");
    assert_eq!(keys_of(&relayed), ["cursor", "question", "relay"]);
    assert_eq!((relayed.question, relayed.relay), (1, 1));
    assert!(!contains_uuid(&serde_json::to_string(&relayed).unwrap()));
    let request_no_response = no_response_request(topic, &format!("  {REASON}\n"));
    let recorded = no_response(Some(consultant), request_no_response.clone())
        .await
        .expect("a non-related member records no response");
    assert_eq!(keys_of(&recorded), ["cursor", "no_response", "question"]);
    assert_eq!((recorded.question, recorded.no_response), (1, 1));
    assert!(!contains_uuid(&serde_json::to_string(&recorded).unwrap()));

    // A, B and C read the same S-11 but its read time, with no identifier:
    // this topic has no claim or invariant, so nothing may be one.
    let mut reads = Vec::new();
    for who in [owner, related, consultant] {
        let value = read(Some(who), topic).await.expect("member read");
        assert_eq!(value.questions.len(), 1);
        let question = &value.questions[0];
        assert_eq!(
            keys_of(question),
            [
                "answers",
                "author",
                "no_responses",
                "posed_at_micros",
                "question",
                "relays",
                "status",
                "text",
                "topic_version"
            ]
        );
        assert_eq!(
            question.status,
            ClientQuestionStatusWire::NoResponseRecorded
        );
        assert!(question.answers.is_empty());
        assert_eq!(question.relays.len(), 1);
        let entry = &question.relays[0];
        assert_eq!(
            keys_of(entry),
            [
                "channel",
                "recorded_at_micros",
                "relay",
                "relayed_on_micros",
                "relayer",
                "topic_version"
            ]
        );
        assert_eq!(
            (
                entry.relay,
                entry.channel,
                entry.relayed_on_micros,
                entry.relayer.as_str()
            ),
            (1, ClientChannelWire::Email, NOW - DAY, "consultant")
        );
        assert_eq!(question.no_responses.len(), 1);
        let none = &question.no_responses[0];
        assert_eq!(
            keys_of(none),
            [
                "checked_on_micros",
                "no_response",
                "reason",
                "recorded_at_micros",
                "recorder",
                "relay",
                "topic_version"
            ]
        );
        assert_eq!(
            (
                none.no_response,
                none.relay,
                none.checked_on_micros,
                none.reason.as_str(),
                none.recorder.as_str()
            ),
            (1, 1, NOW, REASON, "consultant")
        );
        let json = shared(value);
        assert!(uuids(&json).is_empty(), "{json}");
        assert!(
            json.contains(r#""status":"no_response_recorded""#),
            "{json}"
        );
        reads.push(json);
    }
    for value in &reads[1..] {
        assert_eq!(value, &reads[0]);
    }

    // A reason with a control character is refused with its sentence, a
    // leading or trailing TAB as well as a BEL inside; nothing changes.
    let before = store.event_count();
    for reason in ["\tNo reply", "No reply\t", "Line\u{7}bell"] {
        assert_eq!(
            no_response(Some(consultant), no_response_request(topic, reason)).await,
            Err(refusal(REASON_CONTROL)),
            "{reason:?}"
        );
    }
    assert_eq!(store.event_count(), before);
    assert_eq!(shared(read(Some(owner), topic).await.unwrap()), reads[0]);

    // The same requests replay their results without a record.
    assert_eq!(
        relay(Some(consultant), request_relay.clone()).await,
        Ok(relayed)
    );
    assert_eq!(
        no_response(Some(consultant), request_no_response.clone()).await,
        Ok(recorded)
    );
    assert_eq!(store.event_count(), before, "replays add no records");

    // A removed member's retries are "not found" before any replay; the
    // records stay with "a former member".
    membership
        .apply(topic, consultant, MembershipAction::Remove)
        .await;
    let before = store.event_count();
    assert_eq!(
        relay(Some(consultant), request_relay).await,
        Err(not_found.clone())
    );
    assert_eq!(
        no_response(Some(consultant), request_no_response).await,
        Err(not_found)
    );
    assert_eq!(
        store.event_count(),
        before,
        "revocation precedes receipt replay"
    );
    let after = read(Some(owner), topic).await.unwrap();
    assert_eq!(after.questions[0].relays[0].relayer, "a former member");
    assert_eq!(
        after.questions[0].no_responses[0].recorder,
        "a former member"
    );
}
