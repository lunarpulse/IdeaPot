// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 5.5 request-scoped refinement: only related members submit a new
//! wording version, outsiders cannot tell the topic from a random one, the
//! S-08 read keeps its key set and identifiers after a refinement, and
//! neither the agreed nor the refined wording can be officialized before
//! every related member states on the refinement.
#![cfg(feature = "server")]

use dioxus::prelude::ServerFnError;
use ideapot_application::{
    canonicalize, handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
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
    Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    official::{officialize_decision, read_official_content},
    understanding::submit_understanding,
};
use ideapot_wire::{
    agreement::*,
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    WorkbenchResultWire,
};
use serde::de::IgnoredAny;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const WORDING: &str = "Officialize a bounded pilot";
/// One letter differs from `WORDING`.
const TYPO_FIX: &str = "Officialise a bounded pilot";
const CONDITIONS: &str = "Only reversible operations";
const UNCERTAINTY: &str = "Pilot duration under review";
const NOT_RELATED: &str = "Only related members can propose wording or state on this decision.";
const CONFLICT: &str = "Context changed since you loaded it; reload to compare";
const NOT_CONSENSUS: &str = "Officializing requires explicit agreement from every related member on the current wording at the current topic version.";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn message(text: &str) -> String {
    ServerFnError::new(text).to_string()
}

/// The sorted top-level keys of one serialized JSON object.
fn keys(json: &str) -> Vec<String> {
    serde_json::from_str::<BTreeMap<String, IgnoredAny>>(json)
        .expect("JSON object")
        .into_keys()
        .collect()
}

#[derive(serde::Deserialize)]
struct DecisionKeys {
    decision: BTreeMap<String, IgnoredAny>,
}

#[derive(serde::Deserialize)]
struct EarlierKeys {
    decision: EarlierVersions,
}

#[derive(serde::Deserialize)]
struct EarlierVersions {
    earlier_versions: Vec<BTreeMap<String, IgnoredAny>>,
}

/// The sorted keys of the serialized `decision` object.
fn decision_keys(json: &str) -> Vec<String> {
    serde_json::from_str::<DecisionKeys>(json)
        .expect("decision object")
        .decision
        .into_keys()
        .collect()
}

/// The sorted keys of each serialized earlier wording version.
fn earlier_keys(json: &str) -> Vec<Vec<String>> {
    serde_json::from_str::<EarlierKeys>(json)
        .expect("earlier versions")
        .decision
        .earlier_versions
        .into_iter()
        .map(|version| version.into_keys().collect())
        .collect()
}

/// Every hyphenated UUID in `text`, whatever its version.
fn uuids(text: &str) -> BTreeSet<String> {
    text.as_bytes()
        .windows(36)
        .filter(|window| {
            window.iter().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    *byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            })
        })
        .map(|window| String::from_utf8_lossy(window).into_owned())
        .collect()
}

async fn submit(
    who: Uuid,
    topic: Uuid,
    action: AgreementActionWire,
) -> Result<WorkbenchResultWire, ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_agreement(AgreementCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
}

async fn view(who: Uuid, topic: Uuid) -> Result<TopicAgreementWire, ServerFnError> {
    with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string())).await
}

async fn officialize(
    who: Uuid,
    topic: Uuid,
    topic_version: u64,
    wording_version: u64,
) -> Result<OfficializationResultWire, ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        officialize_decision(OfficializeDecisionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            topic_version,
            wording_version,
        }),
    )
    .await
}

/// The one-letter refinement of wording v1 that a refinement editor submits.
fn typo_fix(topic_version: u64) -> AgreementActionWire {
    AgreementActionWire::ReviseDecision {
        topic_version,
        wording_version: 1,
        wording: TYPO_FIX.into(),
        conditions: CONDITIONS.into(),
        uncertainty: UNCERTAINTY.into(),
        reason: "Fix the spelling".into(),
        premises: Vec::new(),
    }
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
async fn refinement_is_a_related_members_revision_and_never_officializes_by_itself() {
    // The owner and `related` are related, `observer` is a non-related member
    // and `outsider` belongs to nothing.
    let owner = Uuid::from_u128(40);
    let related = Uuid::from_u128(41);
    let observer = Uuid::from_u128(42);
    let outsider = Uuid::from_u128(43);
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
            title: "Refinement topic".into(),
            purpose: "Refine the agreed decision".into(),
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
    relate(store.as_ref(), owner, topic, owner).await;
    relate(store.as_ref(), owner, topic, related).await;

    // Both related members check their understanding and agree on v1.
    let question = understanding(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which teams join the pilot?".into(),
        },
    )
    .await;
    let version = view(owner, topic)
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
    submit(
        owner,
        topic,
        AgreementActionWire::ProposeDecision {
            topic_version: version,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises: Vec::new(),
        },
    )
    .await
    .expect("proposal");
    for (who, reason, audience) in [
        (owner, "SECRET_HOLDER_REASON", "Holder"),
        (related, "SECRET_RELATED_REASON", "RelatedMembers"),
    ] {
        submit(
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
        .await
        .expect("agreement");
    }
    assert_eq!(
        view(owner, topic)
            .await
            .expect("agreement view")
            .consensus
            .outcome,
        "Consensus"
    );
    let mut shapes = Vec::new();
    for who in [owner, related, observer] {
        let json = serde_json::to_string(&view(who, topic).await.expect("agreement view"))
            .expect("agreement DTO");
        assert!(earlier_keys(&json).is_empty());
        shapes.push((keys(&json), decision_keys(&json)));
    }

    // The non-related member cannot submit a new wording version.
    let before = store.event_count();
    assert_eq!(
        submit(observer, topic, typo_fix(version))
            .await
            .expect_err("non-related refinement")
            .to_string(),
        message(NOT_RELATED)
    );
    assert_eq!(store.event_count(), before);

    // The outsider cannot tell this topic from a random one.
    let not_found = message("not found");
    let missing = Uuid::now_v7();
    let mut outsider_answers = Vec::new();
    for target in [topic, missing] {
        let revise = submit(outsider, target, typo_fix(version))
            .await
            .expect_err("outsider refinement")
            .to_string();
        let official = officialize(outsider, target, version, 1)
            .await
            .expect_err("outsider officialization")
            .to_string();
        let read = view(outsider, target)
            .await
            .expect_err("outsider read")
            .to_string();
        outsider_answers.push((revise, official, read));
    }
    assert_eq!(outsider_answers[0], outsider_answers[1]);
    assert_eq!(
        outsider_answers[0],
        (not_found.clone(), not_found.clone(), not_found)
    );
    assert_eq!(store.event_count(), before);

    // The related member who does not own the topic fixes one letter.
    submit(related, topic, typo_fix(version))
        .await
        .expect("refinement");
    assert_eq!(store.event_count(), before + 1);
    let earlier_version_keys = [
        "conditions",
        "recorded_at_micros",
        "recorded_by",
        "revision_reason",
        "topic_version",
        "uncertainty",
        "wording",
        "wording_version",
    ];
    for (who, (top, decision)) in [owner, related, observer].into_iter().zip(&shapes) {
        let refined = view(who, topic).await.expect("agreement view");
        let json = serde_json::to_string(&refined).expect("agreement DTO");
        // The same structure as before: no key marks a refinement.
        assert_eq!(&keys(&json), top, "{who}");
        assert_eq!(&decision_keys(&json), decision, "{who}");
        assert_eq!(earlier_keys(&json), [earlier_version_keys], "{who}");
        // The only identifier is the topic's own.
        assert_eq!(uuids(&json), BTreeSet::from([topic.to_string()]), "{who}");
        let current = refined.decision.expect("decision");
        assert_eq!(current.wording_version, 2);
        assert_eq!(current.wording, TYPO_FIX);
        assert_eq!(current.recorded_by, "jimin");
        assert_eq!(
            current.earlier_versions[0].wording.as_bytes(),
            WORDING.as_bytes()
        );
        assert_eq!(refined.consensus.outcome, "NotConsensus");
        assert_eq!(
            refined.consensus.block_reason.as_deref(),
            Some("AgreementMissing")
        );
        assert_eq!(refined.consensus.not_stated, 2);
    }

    // Neither the agreed nor the refined wording is officialized.
    let after = store.event_count();
    assert_eq!(
        officialize(owner, topic, version, 1)
            .await
            .expect_err("earlier wording")
            .to_string(),
        message(CONFLICT)
    );
    assert_eq!(
        officialize(owner, topic, version, 2)
            .await
            .expect_err("refinement before restatement")
            .to_string(),
        message(NOT_CONSENSUS)
    );
    assert_eq!(store.event_count(), after);
    let official =
        with_request_principal(Some(actor(owner)), read_official_content(topic.to_string()))
            .await
            .expect("official read");
    assert!(official.current.is_none());
    assert_eq!(official.current_wording_version, Some(2));
    assert!(serde_json::to_string(&official)
        .expect("official DTO")
        .contains("\"current\":null"));
}
