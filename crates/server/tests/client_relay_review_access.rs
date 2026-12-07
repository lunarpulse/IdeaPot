// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-11 client review responses: any current member, related
//! or not, records the client's explicit review response to a result relay;
//! outsiders cannot tell a topic from a missing one; evidence nobody else can
//! see is refused exactly like an unknown material; the result carries only
//! numbers; every member reads the same S-11 responses and the same S-02
//! client review status, with no identifier but a topic-members material's.
#![cfg(feature = "server")]

use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{json_keys as keys, uuids},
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
    client_relay::{read_client_relay, record_client_review, record_result_review_relay},
    official::{officialize_decision, read_official_content},
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::{
        AgreementActionWire, AgreementCommandWire, OfficialContentWire, OfficializeDecisionWire,
    },
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
    ClientChannelWire, ClientContextMarkWire, ClientRelayWire, ClientReviewOutcomeWire,
    ClientReviewReplacesRequestWire, ClientReviewResultWire, RecordClientReviewWire,
    RecordResultReviewRelayWire, ResultRelayCurrencyWire,
};
use std::{collections::BTreeSet, sync::Arc};

const NOW: i64 = 1_762_214_400_000_000;
const WORDING: &str = "Run a bounded pilot";
const EVIDENCE_TITLE: &str = "Client acceptance mail";
const PRIVATE_TITLE: &str = "SECRET_PRIVATE_NOTES";
const QUOTE: &str = "We accept the pilot as written.";
const NO_SUCH_EVIDENCE: &str =
    "Choose evidence from this topic's materials that every topic member can see.";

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

/// The client's acceptance of relay 1, said today in a meeting.
fn review_request(topic_id: Uuid) -> RecordClientReviewWire {
    RecordClientReviewWire {
        command_id: Uuid::now_v7(),
        topic_id,
        result_relay: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        conditions: None,
        quote: QUOTE.into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: NOW,
        evidence: None,
        replaces: None,
        changes: Vec::new(),
    }
}

async fn review(
    who: Option<Uuid>,
    request: RecordClientReviewWire,
) -> Result<ClientReviewResultWire, String> {
    with_request_principal(who.map(actor), record_client_review(request))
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

async fn material(who: Uuid, topic: Uuid, audience: &str, title: &str) -> Uuid {
    with_request_principal(
        Some(actor(who)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RegisterMaterial {
                filename: "mail.md".into(),
                title: title.into(),
                body: "The client wrote back.".into(),
                audience: audience.into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        }),
    )
    .await
    .expect("material registered")
    .target_id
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
async fn client_reviews_are_member_recorded_hidden_from_outsiders_and_read_alike() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related (the recorder) and E is a member of another topic only.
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
    for title in ["Client review topic", "Other topic"] {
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

    // A registers a topic-members material; B keeps one for themself.
    let evidence = material(owner, topic, "Topic members", EVIDENCE_TITLE).await;
    let private = material(related, topic, "Only me", PRIVATE_TITLE).await;

    // Both related members agree on the proposed wording, B officializes
    // version 1 and C relays it today.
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
            conditions: "Only reversible operations".into(),
            uncertainty: "Adoption rate is unknown".into(),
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
    with_request_principal(
        Some(actor(consultant)),
        record_result_review_relay(RecordResultReviewRelayWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            official_version: 1,
            agreement: None,
            channel: ClientChannelWire::Email,
            relayed_on_micros: NOW,
        }),
    )
    .await
    .expect("result relay");

    // Before any response: no client review status anywhere.
    for who in [owner, related, consultant] {
        let value = read(who, topic).await;
        assert!(
            !keys_of(&value).contains(&"latest_client_review".to_string()),
            "reader {who}"
        );
        assert!(official(who, topic).await.latest_client_review.is_none());
    }

    // Without a principal the response is "not found"; an outsider's
    // response reads exactly as one for a random topic id; nothing is
    // written.
    let before = store.event_count();
    assert_eq!(
        review(None, review_request(topic)).await,
        Err(not_found.clone())
    );
    let mut outsider_reviews = Vec::new();
    for target in [topic, Uuid::now_v7()] {
        outsider_reviews.push(review(Some(outsider), review_request(target)).await);
    }
    assert_eq!(outsider_reviews[0], outsider_reviews[1]);
    assert_eq!(outsider_reviews[0], Err(not_found.clone()));

    // B's only-me material cited by C is refused exactly like a random id.
    let mut cited = Vec::new();
    for material_id in [private, Uuid::now_v7()] {
        cited.push(
            review(
                Some(consultant),
                RecordClientReviewWire {
                    evidence: Some(MaterialCitationWire {
                        material_id,
                        version: 1,
                    }),
                    ..review_request(topic)
                },
            )
            .await,
        );
    }
    assert_eq!(cited[0], cited[1]);
    assert_eq!(cited[0], Err(refusal(NO_SUCH_EVIDENCE)));
    assert!(!cited[0].as_ref().unwrap_err().contains(PRIVATE_TITLE));
    assert_eq!(store.event_count(), before, "all refusals are read-only");

    // The non-related member records the acceptance citing the topic-members
    // material; the result carries exactly the numbers and the cursor.
    let request = RecordClientReviewWire {
        evidence: Some(MaterialCitationWire {
            material_id: evidence,
            version: 1,
        }),
        ..review_request(topic)
    };
    let recorded = review(Some(consultant), request.clone())
        .await
        .expect("a non-related member records a client response");
    assert_eq!(
        keys_of(&recorded),
        ["cursor", "official_version", "result_relay", "review"]
    );
    assert_eq!(
        (
            recorded.review,
            recorded.result_relay,
            recorded.official_version
        ),
        (1, 1, 1)
    );
    assert!(uuids(&serde_json::to_string(&recorded).unwrap()).is_empty());
    assert_eq!(review(Some(consultant), request).await, Ok(recorded));

    // A, B and C read the same S-11 but its read time; the only id is the
    // topic-members material a response may cite.
    let mut reads = Vec::new();
    for who in [owner, related, consultant] {
        let value = read(who, topic).await;
        let review = &value.result_relays[0].reviews[0];
        assert_eq!(
            (review.review, review.outcome, review.recorder.as_str()),
            (1, ClientReviewOutcomeWire::Accepted, "consultant"),
            "reader {who}"
        );
        assert_eq!(
            review
                .evidence
                .as_ref()
                .map(|evidence| evidence.title.as_str()),
            Some(EVIDENCE_TITLE)
        );
        assert_eq!(
            value
                .review_evidence_candidates
                .iter()
                .map(|candidate| candidate.material_id)
                .collect::<Vec<_>>(),
            [evidence]
        );
        let json = shared_relay(value);
        assert_eq!(
            uuids(&json),
            BTreeSet::from([evidence]),
            "reader {who}: {json}"
        );
        for id in [owner, related, consultant, outsider, topic, other, private] {
            assert!(!json.contains(&id.to_string()), "reader {who}");
        }
        assert!(!json.contains("SECRET_"), "reader {who}");
        reads.push(json);
    }
    for value in &reads[1..] {
        assert_eq!(value, &reads[0]);
    }

    // A, B and C read the same S-02 client review status.
    for who in [owner, related, consultant] {
        let latest = official(who, topic)
            .await
            .latest_client_review
            .expect("the client review status");
        assert_eq!(
            keys_of(&latest),
            [
                "currency",
                "official_version",
                "outcome",
                "result_relay",
                "review",
                "source_time_micros"
            ],
            "reader {who}"
        );
        assert_eq!(
            (
                latest.review,
                latest.outcome,
                latest.official_version,
                latest.currency
            ),
            (
                1,
                ClientReviewOutcomeWire::Accepted,
                1,
                ResultRelayCurrencyWire::Current
            ),
            "reader {who}"
        );
    }

    // B records the client's later change request marking the decision: the
    // result adds the topic version the context advanced to.
    let marked = review(
        Some(related),
        RecordClientReviewWire {
            outcome: ClientReviewOutcomeWire::ChangeRequested,
            replaces: Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 }),
            changes: vec![ClientContextMarkWire::Decision { wording_version: 1 }],
            ..review_request(topic)
        },
    )
    .await
    .expect("a marked change request");
    assert_eq!(
        keys_of(&marked),
        [
            "context_topic_version",
            "cursor",
            "official_version",
            "result_relay",
            "review"
        ]
    );
    assert_eq!(marked.review, 2);

    // The outsider still cannot tell the topic from a random one.
    let before = store.event_count();
    let mut outsider_reviews = Vec::new();
    for target in [topic, Uuid::now_v7()] {
        outsider_reviews.push(review(Some(outsider), review_request(target)).await);
    }
    assert_eq!(outsider_reviews[0], outsider_reviews[1]);
    assert_eq!(outsider_reviews[0], Err(not_found));
    assert_eq!(store.event_count(), before);
}
