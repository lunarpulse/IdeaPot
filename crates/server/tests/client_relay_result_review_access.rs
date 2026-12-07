// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-11 result review relays: any current member, related or
//! not, records that the current official result was relayed to the client;
//! nothing can be relayed before the decision is officialized; outsiders
//! cannot tell a topic from a missing one; the result carries only numbers;
//! every member reads the same identifier-free S-11 and the same S-02 official
//! view line data afterwards.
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
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    client_relay::{read_client_relay, record_result_review_relay},
    official::{officialize_decision, read_official_content},
    understanding::submit_understanding,
};
use ideapot_wire::{
    agreement::{
        AgreementActionWire, AgreementCommandWire, OfficialContentWire, OfficializeDecisionWire,
    },
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    ClientChannelWire, ClientRelayWire, RecordResultReviewRelayWire, ResultRelayCurrencyWire,
    ResultReviewRelayResultWire,
};
use std::sync::Arc;

const NOW: i64 = 1_762_214_400_000_000;
const WORDING: &str = "Run a bounded pilot";
const CONDITIONS: &str = "Only reversible operations";
const UNCERTAINTY: &str = "Adoption rate is unknown";
const NO_OFFICIAL_CONTENT: &str = "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.";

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

fn keys_of<T: serde::Serialize>(value: &T) -> Vec<String> {
    keys(&serde_json::to_string(value).expect("DTO"))
}

/// The S-11 read without its clock: what every member must read alike.
fn shared_relay(mut read: ClientRelayWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("client relay DTO")
}

/// The official view read without its clock: what every member must read alike.
fn shared_official(mut read: OfficialContentWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("official DTO")
}

/// A relay of official version 1 as the preview showed it: current, by email, today.
fn relay_request(topic_id: Uuid) -> RecordResultReviewRelayWire {
    RecordResultReviewRelayWire {
        command_id: Uuid::now_v7(),
        topic_id,
        official_version: 1,
        agreement: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: NOW,
    }
}

async fn relay(
    who: Option<Uuid>,
    request: RecordResultReviewRelayWire,
) -> Result<ResultReviewRelayResultWire, String> {
    with_request_principal(who.map(actor), record_result_review_relay(request))
        .await
        .map_err(|error| error.to_string())
}

async fn read(who: Uuid, topic: Uuid) -> ClientRelayWire {
    with_request_principal(Some(actor(who)), read_client_relay(topic.to_string()))
        .await
        .expect("client relay read")
}

async fn official(who: Uuid, topic: Uuid) -> OfficialContentWire {
    with_request_principal(Some(actor(who)), read_official_content(topic.to_string()))
        .await
        .expect("official read")
}

async fn understanding(who: Uuid, topic: Uuid, action: UnderstandingActionWire) -> Uuid {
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

async fn agreement(who: Uuid, topic: Uuid, action: AgreementActionWire) {
    with_request_principal(
        Some(actor(who)),
        submit_agreement(AgreementCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
    .expect("agreement command");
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
async fn result_relays_are_member_recorded_hidden_from_outsiders_and_read_alike() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related (the relayer) and E is a member of another topic only.
    let owner = Uuid::from_u128(90);
    let related = Uuid::from_u128(91);
    let consultant = Uuid::from_u128(92);
    let outsider = Uuid::from_u128(93);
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
    for title in ["Client result review topic", "Other topic"] {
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
    let not_found = refusal("not found");

    // Both related members check their understanding and agree on the
    // proposed wording with private answers and reasons.
    let key_question = understanding(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which region does the pilot cover?".into(),
        },
    )
    .await;
    let agreed =
        with_request_principal(Some(actor(owner)), read_topic_agreement(topic.to_string()))
            .await
            .expect("agreement view")
            .topic_version;
    for who in [owner, related] {
        understanding(
            who,
            topic,
            UnderstandingActionWire::RecordAlignment {
                topic_version: agreed,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: key_question,
                    answer: "SECRET_ALIGNMENT_ANSWER".into(),
                    meaning_unclear: false,
                }],
                reason: "SECRET_ALIGNMENT_REASON".into(),
                personal: None,
            },
        )
        .await;
    }
    agreement(
        owner,
        topic,
        AgreementActionWire::ProposeDecision {
            topic_version: agreed,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises: Vec::new(),
        },
    )
    .await;
    for (who, audience) in [(owner, "Holder"), (related, "RelatedMembers")] {
        agreement(
            who,
            topic,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: agreed,
                wording_version: 1,
                position: "Agree".into(),
                reason: "SECRET_STATEMENT_REASON".into(),
                audience: audience.into(),
            },
        )
        .await;
    }

    // Before officialization a member's relay is refused with its sentence
    // and writes nothing; S-11 carries neither official content nor relays.
    let before = store.event_count();
    assert_eq!(
        relay(Some(consultant), relay_request(topic)).await,
        Err(refusal(NO_OFFICIAL_CONTENT))
    );
    assert_eq!(store.event_count(), before);
    let unofficial = keys_of(&read(consultant, topic).await);
    assert!(
        !unofficial.iter().any(|key| key == "official"),
        "{unofficial:?}"
    );
    assert!(
        !unofficial.iter().any(|key| key == "result_relays"),
        "{unofficial:?}"
    );

    // B officializes version 1.
    with_request_principal(
        Some(actor(related)),
        officialize_decision(OfficializeDecisionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            topic_version: agreed,
            wording_version: 1,
        }),
    )
    .await
    .expect("officialize");

    // Without a principal the relay is "not found"; an outsider's relay reads
    // exactly as one for a random topic id; nothing is written.
    let before = store.event_count();
    assert_eq!(
        relay(None, relay_request(topic)).await,
        Err(not_found.clone())
    );
    let mut outsider_relays = Vec::new();
    for target in [topic, Uuid::now_v7()] {
        outsider_relays.push(relay(Some(outsider), relay_request(target)).await);
    }
    assert_eq!(outsider_relays[0], outsider_relays[1]);
    assert_eq!(outsider_relays[0], Err(not_found.clone()));
    assert_eq!(store.event_count(), before, "all refusals are read-only");

    // The non-related member records the relay; the result carries exactly
    // the numbers and the cursor, and the same command replays it.
    let request = relay_request(topic);
    let relayed = relay(Some(consultant), request.clone())
        .await
        .expect("a non-related member records a result relay");
    assert_eq!(
        keys_of(&relayed),
        ["cursor", "official_version", "result_relay"]
    );
    assert_eq!((relayed.result_relay, relayed.official_version), (1, 1));
    assert!(!relayed.cursor.is_empty());
    assert!(!contains_uuid(&serde_json::to_string(&relayed).unwrap()));
    assert_eq!(store.event_count(), before + 1);
    assert_eq!(relay(Some(consultant), request).await, Ok(relayed));
    assert_eq!(store.event_count(), before + 1, "a replay adds no record");

    // A, B and C read the same S-11 but its read time: the current official
    // content and the relay by handle, with no identifier at all (this topic
    // has no claim or invariant a candidate could name).
    let mut reads = Vec::new();
    for who in [owner, related, consultant] {
        let value = read(who, topic).await;
        let top = keys_of(&value);
        assert!(
            top.iter().any(|key| key == "official"),
            "reader {who}: {top:?}"
        );
        assert!(
            top.iter().any(|key| key == "result_relays"),
            "reader {who}: {top:?}"
        );
        let content = value.official.as_ref().expect("official content");
        assert_eq!(
            keys_of(content),
            [
                "agreement",
                "conditions",
                "official_version",
                "officialized_at_micros",
                "topic_version",
                "uncertainty",
                "wording",
                "wording_version"
            ],
            "reader {who}"
        );
        assert_eq!(
            (
                content.official_version,
                content.wording_version,
                content.topic_version,
                content.wording.as_str(),
                content.conditions.as_deref(),
                content.uncertainty.as_deref(),
                content.agreement.is_none()
            ),
            (
                1,
                1,
                agreed,
                WORDING,
                Some(CONDITIONS),
                Some(UNCERTAINTY),
                true
            ),
            "reader {who}"
        );
        assert_eq!(value.result_relays.len(), 1, "reader {who}");
        let entry = &value.result_relays[0];
        assert_eq!(
            keys_of(entry),
            [
                "agreement",
                "channel",
                "conditions",
                "currency",
                "official_topic_version",
                "official_version",
                "recorded_at_micros",
                "relayed_on_micros",
                "relayer",
                "result_relay",
                "topic_version",
                "uncertainty",
                "wording",
                "wording_version"
            ],
            "reader {who}"
        );
        assert_eq!(
            (
                entry.result_relay,
                entry.official_version,
                entry.wording_version,
                entry.official_topic_version,
                entry.agreement.is_none(),
                entry.channel,
                entry.relayed_on_micros,
                entry.relayer.as_str(),
                entry.wording.as_str()
            ),
            (
                1,
                1,
                1,
                agreed,
                true,
                ClientChannelWire::Email,
                NOW,
                "consultant",
                WORDING
            ),
            "reader {who}"
        );
        assert_eq!(
            entry.currency,
            ResultRelayCurrencyWire::Current,
            "reader {who}"
        );
        let json = shared_relay(value);
        assert!(uuids(&json).is_empty(), "reader {who}: {json}");
        for id in [owner, related, consultant, outsider, topic, other] {
            assert!(!json.contains(&id.to_string()), "reader {who}");
        }
        assert!(!json.contains("SECRET_"), "reader {who}");
        reads.push(json);
    }
    for value in &reads[1..] {
        assert_eq!(value, &reads[0]);
    }

    // A, B and C read the same S-02 official view; its latest client relay
    // carries exactly the numbers, the date and the standing.
    let mut views = Vec::new();
    for who in [owner, related, consultant] {
        let content = official(who, topic).await;
        let latest = content
            .latest_client_relay
            .as_ref()
            .expect("latest client relay");
        assert_eq!(
            keys_of(latest),
            [
                "agreement",
                "currency",
                "official_version",
                "relayed_on_micros",
                "result_relay"
            ],
            "reader {who}"
        );
        assert_eq!(
            (
                latest.result_relay,
                latest.official_version,
                latest.relayed_on_micros,
                latest.agreement.is_none()
            ),
            (1, 1, NOW, true),
            "reader {who}"
        );
        assert_eq!(
            latest.currency,
            ResultRelayCurrencyWire::Current,
            "reader {who}"
        );
        let json = shared_official(content);
        assert!(!contains_uuid(&json), "reader {who}: {json}");
        views.push(json);
    }
    for value in &views[1..] {
        assert_eq!(value, &views[0]);
    }

    // The outsider still cannot tell the topic from a random one.
    let before = store.event_count();
    let mut outsider_relays = Vec::new();
    for target in [topic, Uuid::now_v7()] {
        outsider_relays.push(relay(Some(outsider), relay_request(target)).await);
    }
    assert_eq!(outsider_relays[0], outsider_relays[1]);
    assert_eq!(outsider_relays[0], Err(not_found));
    assert_eq!(store.event_count(), before);
}
