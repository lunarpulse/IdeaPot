// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped officialization: who may record it, who may read it, and
//! that the official read carries no identifiers or private reasons.
#![cfg(feature = "server")]

use ideapot_application::{
    canonicalize, handle_membership, handle_open_topic, official_stream_id,
    ports::{
        identity::{with_request_principal, RequestIdentity},
        CursorTokenPort,
    },
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    CommitBatch, CommitPort, ContentRef, ContentWrite, DomainEvent, ExpectedStreamVersion,
    IdempotencyKey, IdempotencyRecord, MembershipAction, MembershipRequest, OpenTopicRequest,
    Principal, RecordedDomainEvent, TopicMemberRelated, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    official::{officialize_decision, read_official_content, read_official_content_reflected},
    understanding::submit_understanding,
};
use ideapot_wire::{
    agreement::*,
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    ReflectedReadWire,
};
use serde::de::IgnoredAny;
use std::{collections::BTreeMap, sync::Arc};

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// The sorted top-level keys of one serialized JSON object.
fn keys(json: &str) -> Vec<String> {
    serde_json::from_str::<BTreeMap<String, IgnoredAny>>(json)
        .expect("JSON object")
        .into_keys()
        .collect()
}

/// Any hyphenated UUID, whatever its version.
fn contains_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

/// The read with its clock normalized, so readers compare on content only.
fn normalized(mut content: OfficialContentWire) -> String {
    content.read_at_micros = 0;
    serde_json::to_string(&content).expect("official DTO")
}

fn request(
    command_id: Uuid,
    topic_id: Uuid,
    topic_version: u64,
    wording_version: u64,
) -> OfficializeDecisionWire {
    OfficializeDecisionWire {
        command_id,
        topic_id,
        topic_version,
        wording_version,
    }
}

async fn officialize(
    who: Option<Uuid>,
    request: OfficializeDecisionWire,
) -> Result<OfficializationResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(who.map(actor), officialize_decision(request)).await
}

async fn read(who: Uuid, topic: Uuid) -> OfficialContentWire {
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

async fn relate(store: &MemoryCommitPort, owner: Uuid, topic: Uuid, member: Uuid) {
    let version = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .facts
        .version;
    let reference = ContentRef {
        content_id: Uuid::now_v7(),
        version: 1,
    };
    let event = DomainEvent::TopicMemberRelated(TopicMemberRelated {
        schema_version: 1,
        topic_id: topic,
        member_id: member,
        reason: reference.clone(),
    });
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: topic,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(9000 + u128::from(version)),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: actor(owner).actor,
                    recorded_at: 1_700_000_000_000,
                    stream_id: topic,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![ContentWrite {
                reference,
                body: "Decision participant".into(),
            }],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: owner,
                    command_type: "FixtureRelation".into(),
                    scope_marker: topic.to_string(),
                    key: Uuid::now_v7(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("relate fixture member");
}

#[tokio::test]
async fn officialization_is_recorded_by_related_members_and_read_alike_by_every_member() {
    // A owns the topic and is related, B is related, C is a non-related
    // member and D belongs to nothing.
    let owner = Uuid::from_u128(30);
    let related = Uuid::from_u128(31);
    let observer = Uuid::from_u128(32);
    let outsider = Uuid::from_u128(33);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(related, "jimin");
    store.set_handle(observer, "observer");
    store.set_handle(outsider, "outsider");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Officialization topic".into(),
            purpose: "Record the agreed decision".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    for member in [related, observer] {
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
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("admit member");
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
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
    });
    let codec = ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32]);
    relate(store.as_ref(), owner, topic, owner).await;
    relate(store.as_ref(), owner, topic, related).await;

    // Both related members check their understanding with private answers and
    // reasons, then agree on the proposed wording with private reasons.
    let question = understanding(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which teams join the pilot?".into(),
        },
    )
    .await;
    let version =
        with_request_principal(Some(actor(owner)), read_topic_agreement(topic.to_string()))
            .await
            .expect("agreement view")
            .topic_version;
    for who in [owner, related] {
        understanding(
            who,
            topic,
            UnderstandingActionWire::RecordAlignment {
                topic_version: version,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: question,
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
            topic_version: version,
            wording: "Run a bounded pilot".into(),
            conditions: "Only reversible operations".into(),
            uncertainty: "Adoption rate is unknown".into(),
            premises: Vec::new(),
        },
    )
    .await;
    for (who, reason, audience) in [
        (owner, "SECRET_HOLDER_REASON", "Holder"),
        (related, "SECRET_RELATED_REASON", "RelatedMembers"),
    ] {
        agreement(
            who,
            topic,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: version,
                wording_version: 1,
                position: "Agree".into(),
                reason: reason.into(),
                audience: audience.into(),
            },
        )
        .await;
    }
    assert_eq!(
        with_request_principal(Some(actor(owner)), read_topic_agreement(topic.to_string()))
            .await
            .expect("agreement view")
            .consensus
            .outcome,
        "Consensus"
    );

    // Before officialization every member reads the empty official content,
    // with `current` always serialized.
    let content_keys = [
        "current",
        "current_wording_version",
        "past",
        "read_at_micros",
        "schema_version",
        "topic_version",
    ];
    let empty = read(observer, topic).await;
    assert!(empty.current.is_none());
    assert!(empty.past.is_empty());
    assert_eq!(empty.current_wording_version, Some(1));
    let empty_json = serde_json::to_string(&empty).expect("empty DTO");
    assert_eq!(keys(&empty_json), content_keys);
    assert!(empty_json.contains("\"current\":null"));

    // Unauthenticated callers get the same `not found` from both functions.
    let not_found = dioxus::prelude::ServerFnError::new("not found").to_string();
    let missing = Uuid::now_v7();
    assert_eq!(
        officialize(None, request(Uuid::now_v7(), topic, version, 1))
            .await
            .expect_err("anonymous command")
            .to_string(),
        not_found
    );
    assert_eq!(
        with_request_principal(
            None,
            read_official_content_reflected(topic.to_string(), None)
        )
        .await
        .expect_err("anonymous reflected read")
        .to_string(),
        not_found
    );
    assert_eq!(
        with_request_principal(None, read_official_content(topic.to_string()))
            .await
            .expect_err("anonymous read")
            .to_string(),
        not_found
    );

    // The outsider cannot tell this topic from a random one: same answers,
    // no writes, and denial precedes a pending reflected read.
    let position = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .authorization_position;
    let future = codec
        .encode(LedgerPosition(position.0 + 10))
        .expect("future cursor");
    let before = store.event_count();
    let mut outsider_answers = Vec::new();
    for target in [topic, missing] {
        let command = officialize(Some(outsider), request(Uuid::now_v7(), target, version, 1))
            .await
            .expect_err("outsider command")
            .to_string();
        let plain = with_request_principal(
            Some(actor(outsider)),
            read_official_content(target.to_string()),
        )
        .await
        .expect_err("outsider read")
        .to_string();
        let reflected = with_request_principal(
            Some(actor(outsider)),
            read_official_content_reflected(target.to_string(), Some(future.clone())),
        )
        .await
        .expect_err("outsider reflected read")
        .to_string();
        assert_eq!(store.event_count(), before);
        outsider_answers.push((command, plain, reflected));
    }
    assert_eq!(outsider_answers[0], outsider_answers[1]);
    assert_eq!(
        outsider_answers[0],
        (not_found.clone(), not_found.clone(), not_found.clone())
    );
    assert_eq!(
        with_request_principal(
            Some(actor(outsider)),
            read_official_content_reflected("malformed-topic-id".into(), None)
        )
        .await
        .expect_err("malformed id")
        .to_string(),
        not_found
    );

    // The non-related member reads but cannot officialize, and nothing is written.
    assert_eq!(
        officialize(Some(observer), request(Uuid::now_v7(), topic, version, 1))
            .await
            .expect_err("non-related command")
            .to_string(),
        dioxus::prelude::ServerFnError::new("Only related members can officialize this decision.")
            .to_string()
    );
    assert_eq!(store.event_count(), before);

    // The related member who does not own the topic officializes; the result
    // carries exactly the official version and an opaque cursor.
    let command_id = Uuid::now_v7();
    let result = officialize(Some(related), request(command_id, topic, version, 1))
        .await
        .expect("related member officializes");
    assert_eq!(store.event_count(), before + 1);
    let result_json = serde_json::to_string(&result).expect("result DTO");
    assert_eq!(keys(&result_json), ["cursor", "official_version"]);
    assert_eq!(result.official_version, 1);
    assert!(!result.cursor.is_empty());
    assert!(!contains_uuid(&result_json));
    let replayed = officialize(Some(related), request(command_id, topic, version, 1))
        .await
        .expect("same command replays its receipt");
    assert_eq!(
        serde_json::to_string(&replayed).expect("replayed DTO"),
        result_json
    );
    assert_eq!(store.event_count(), before + 1);
    let snapshot = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic");
    let recorded: Vec<_> = snapshot
        .events
        .iter()
        .filter(|event| matches!(event.event, DomainEvent::DecisionOfficialized(_)))
        .collect();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].header.stream_id, official_stream_id(topic));

    // Every current member, related or not, reads the same official content
    // apart from the read time.
    let record_keys = [
        "agreed_by",
        "conditions",
        "official_version",
        "officialized_at_micros",
        "officialized_by",
        "topic_version",
        "uncertainty",
        "wording",
        "wording_version",
    ];
    let mut reads = Vec::new();
    for who in [owner, related, observer] {
        let content = read(who, topic).await;
        let json = serde_json::to_string(&content).expect("official DTO");
        assert_eq!(keys(&json), content_keys, "{who}");
        #[derive(serde::Deserialize)]
        struct Records {
            current: BTreeMap<String, IgnoredAny>,
            past: Vec<BTreeMap<String, IgnoredAny>>,
        }
        let records: Records = serde_json::from_str(&json).expect("current record");
        assert_eq!(
            records.current.into_keys().collect::<Vec<_>>(),
            record_keys,
            "{who}"
        );
        assert!(records.past.is_empty());
        assert!(!contains_uuid(&json), "{who}: {json}");
        assert!(!json.contains("SECRET_"), "{who}");
        assert!(!json.to_lowercase().contains("align"), "{who}");
        assert!(!json.contains("outsider"), "{who}");
        reads.push(content);
    }
    let current = reads[0].current.as_ref().expect("current official version");
    assert_eq!(reads[0].schema_version, 1);
    assert_eq!(reads[0].topic_version, version);
    assert_eq!(reads[0].current_wording_version, Some(1));
    assert_eq!(current.official_version, 1);
    assert_eq!(current.wording_version, 1);
    assert_eq!(current.topic_version, version);
    assert_eq!(current.wording, "Run a bounded pilot");
    assert_eq!(
        current.conditions.as_deref(),
        Some("Only reversible operations")
    );
    assert_eq!(
        current.uncertainty.as_deref(),
        Some("Adoption rate is unknown")
    );
    assert_eq!(current.agreed_by, ["jimin", "junho"]);
    assert_eq!(current.officialized_by, "jimin");
    let normalized_reads: Vec<String> = reads.into_iter().map(normalized).collect();
    assert_eq!(normalized_reads[0], normalized_reads[1]);
    assert_eq!(normalized_reads[0], normalized_reads[2]);

    // The reflected read at the authorization position is the same content.
    let position = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .authorization_position;
    let ready = with_request_principal(
        Some(actor(observer)),
        read_official_content_reflected(
            topic.to_string(),
            Some(codec.encode(position).expect("cursor")),
        ),
    )
    .await
    .expect("reflected read");
    let ReflectedReadWire::Ready { value, cursor } = ready else {
        panic!("reflected read must be ready at its own position")
    };
    assert_eq!(codec.decode(&cursor).expect("opaque cursor"), position);
    assert_eq!(normalized(value), normalized_reads[0]);

    // The outsider still cannot tell the officialized topic from a random one.
    for target in [topic, missing] {
        assert_eq!(
            with_request_principal(
                Some(actor(outsider)),
                read_official_content(target.to_string())
            )
            .await
            .expect_err("outsider read after officialization")
            .to_string(),
            not_found
        );
        assert_eq!(
            officialize(Some(outsider), request(Uuid::now_v7(), target, version, 1))
                .await
                .expect_err("outsider command after officialization")
                .to_string(),
            not_found
        );
    }
    assert_eq!(store.event_count(), before + 1);
}
