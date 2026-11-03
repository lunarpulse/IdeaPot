// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped reconsideration: a recorded change opens it for every
//! member alike, only related members confirm that no change is needed,
//! outsiders cannot tell the topic from a random one, and no response carries
//! an identifier beyond the topic id or any private statement or alignment
//! text.
#![cfg(feature = "server")]

use ideapot_application::{
    handle_membership, handle_open_topic, official_stream_id,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    DomainEvent, MembershipAction, MembershipRequest, OpenTopicRequest, Principal,
    ReconsiderationEvent, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    official::{officialize_decision, read_official_content},
    reconsideration::confirm_no_change_needed,
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::*,
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
};
use serde::de::IgnoredAny;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const NOT_RELATED: &str = "Only related members can confirm that no change is needed.";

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

/// Every hyphenated UUID in a serialized response.
fn uuids(text: &str) -> BTreeSet<Uuid> {
    (0..text.len().saturating_sub(35))
        .filter_map(|start| text.get(start..start + 36))
        .filter_map(|window| Uuid::parse_str(window).ok())
        .collect()
}

/// The official read without its clock and the viewer's own confirmation
/// flags: what every member must read alike.
fn shared(mut content: OfficialContentWire) -> String {
    content.read_at_micros = 0;
    for reconsideration in &mut content.reconsiderations {
        reconsideration.viewer_may_confirm = false;
        reconsideration.viewer_confirmed = false;
    }
    serde_json::to_string(&content).expect("official DTO")
}

/// No private statement reason, alignment text or outsider handle.
fn assert_private_text_absent(json: &str, context: &str) {
    assert!(!json.contains("SECRET_"), "{context}: {json}");
    assert!(!json.to_lowercase().contains("align"), "{context}: {json}");
    assert!(!json.contains("outsider"), "{context}: {json}");
}

fn confirmation(
    command_id: Uuid,
    topic_id: Uuid,
    reconsideration: u64,
    topic_version: u64,
    reason: &str,
) -> ConfirmNoChangeNeededWire {
    ConfirmNoChangeNeededWire {
        command_id,
        topic_id,
        reconsideration,
        topic_version,
        reason: reason.into(),
    }
}

async fn confirm(
    who: Option<Uuid>,
    request: ConfirmNoChangeNeededWire,
) -> Result<NoChangeResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(who.map(actor), confirm_no_change_needed(request)).await
}

async fn workbench(who: Uuid, topic: Uuid, action: WorkbenchActionWire) -> Uuid {
    with_request_principal(
        Some(actor(who)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
    .expect("workbench command")
    .target_id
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

async fn decision(who: Uuid, topic: Uuid) -> TopicAgreementWire {
    with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string()))
        .await
        .expect("agreement view")
}

async fn official(who: Uuid, topic: Uuid) -> OfficialContentWire {
    with_request_principal(Some(actor(who)), read_official_content(topic.to_string()))
        .await
        .expect("official read")
}

/// The reconsideration events on the topic's official stream.
async fn reconsideration_events(
    store: &MemoryCommitPort,
    topic: Uuid,
) -> Vec<ReconsiderationEvent> {
    store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .events
        .into_iter()
        .filter_map(|recorded| match recorded.event {
            DomainEvent::Reconsideration(event) => {
                assert_eq!(recorded.header.stream_id, official_stream_id(topic));
                Some(event)
            }
            _ => None,
        })
        .collect()
}

struct Membership<'a> {
    store: &'a Arc<MemoryCommitPort>,
    ids: &'a FakeId,
    clock: &'a FakeClock,
    owner: Uuid,
    topic: Uuid,
}

impl Membership<'_> {
    async fn apply(&self, member: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            self.ids,
            self.clock,
            &actor(self.owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: self.topic,
                member_id: member,
                action,
            },
        )
        .await
        .expect("membership change");
    }
}

#[tokio::test]
async fn reconsideration_is_confirmed_by_related_members_and_read_alike_by_every_member() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related and D belongs to nothing.
    let owner = Uuid::from_u128(80);
    let related = Uuid::from_u128(81);
    let observer = Uuid::from_u128(82);
    let outsider = Uuid::from_u128(83);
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
            title: "Reconsideration topic".into(),
            purpose: "Record the agreed decision".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    let membership = Membership {
        store: &store,
        ids: &ids,
        clock: clock.as_ref(),
        owner,
        topic,
    };
    for member in [related, observer] {
        membership.apply(member, MembershipAction::Admit).await;
    }
    for member in [owner, related] {
        membership
            .apply(
                member,
                MembershipAction::Relate {
                    reason: "SECRET_RELATED_REASON".into(),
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
    let not_found = dioxus::prelude::ServerFnError::new("not found").to_string();

    // The non-related member registers the Topic members material; both
    // related members check their understanding, agree with private reasons
    // and B officializes version 1.
    let pilot_log = workbench(
        observer,
        topic,
        WorkbenchActionWire::RegisterMaterial {
            filename: "log.md".into(),
            title: "Pilot log".into(),
            body: "Day one notes".into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        },
    )
    .await;
    let question = understanding(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which teams join the pilot?".into(),
        },
    )
    .await;
    let agreed = decision(owner, topic).await.topic_version;
    for who in [owner, related] {
        understanding(
            who,
            topic,
            UnderstandingActionWire::RecordAlignment {
                topic_version: agreed,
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
            topic_version: agreed,
            wording: "Run a bounded pilot".into(),
            conditions: "Only reversible operations".into(),
            uncertainty: String::new(),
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
                topic_version: agreed,
                wording_version: 1,
                position: "Agree".into(),
                reason: reason.into(),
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

    // Current official content without reconsideration: the 5.1 key set.
    let content_keys = [
        "current",
        "current_wording_version",
        "past",
        "read_at_micros",
        "schema_version",
        "topic_version",
    ];
    let current = serde_json::to_string(&official(observer, topic).await).unwrap();
    assert_eq!(keys(&current), content_keys);
    assert!(decision(observer, topic).await.reconsideration.is_none());

    // The non-related member revises the material: reconsideration 1 opens in
    // the same commit.
    workbench(
        observer,
        topic,
        WorkbenchActionWire::ReviseMaterial {
            material_id: pilot_log,
            version: 1,
            filename: "log.md".into(),
            body: "Day two notes".into(),
            reason: "Log corrected".into(),
            attachment: None,
            interpretation: None,
            position: None,
        },
    )
    .await;
    let now = agreed + 1;
    assert_eq!(decision(owner, topic).await.topic_version, now);
    let opened = reconsideration_events(store.as_ref(), topic).await;
    assert!(matches!(
        opened.as_slice(),
        [ReconsiderationEvent::ReconsiderationOpened(event)]
            if event.reconsideration == 1
                && event.official_version == 1
                && event.agreed_topic_version == agreed
                && event.topic_version == now
    ));

    // Every member reads the open reconsideration alike; only related members
    // may confirm.
    let reconsideration_keys = [
        "agreed_topic_version",
        "causes",
        "closed_at_micros",
        "closed_topic_version",
        "confirmations",
        "confirmed",
        "official_version",
        "opened_at_micros",
        "opened_topic_version",
        "reconsideration",
        "reofficialized_as",
        "required",
        "status",
        "too_few",
        "viewer_confirmed",
        "viewer_may_confirm",
    ];
    let mut open_reads = Vec::new();
    for (who, may_confirm) in [(owner, true), (related, true), (observer, false)] {
        let content = official(who, topic).await;
        let json = serde_json::to_string(&content).unwrap();
        let mut open_keys = content_keys.to_vec();
        open_keys.extend(["agreement", "reconsiderations"]);
        open_keys.sort();
        assert_eq!(keys(&json), open_keys, "{who}");
        assert_eq!(
            content.agreement,
            Some(OfficialAgreementStateWire::UnderReconsideration {
                reconsideration: 1,
                since_topic_version: now,
            }),
            "{who}"
        );
        assert_eq!(content.reconsiderations.len(), 1, "{who}");
        let open = &content.reconsiderations[0];
        assert_eq!(
            keys(&serde_json::to_string(open).unwrap()),
            reconsideration_keys,
            "{who}"
        );
        assert_eq!(open.status, ReconsiderationStatusWire::Open);
        assert_eq!(open.reconsideration, 1);
        assert_eq!(open.official_version, 1);
        assert_eq!(open.agreed_topic_version, agreed);
        assert_eq!(open.opened_topic_version, now);
        assert_eq!(
            (
                open.closed_topic_version,
                open.closed_at_micros,
                open.reofficialized_as
            ),
            (None, None, None)
        );
        assert_eq!(open.causes.len(), 1);
        assert_eq!(open.causes[0].topic_version, now);
        assert!(open.causes[0].opened);
        assert!(
            open.causes[0].text.contains("Pilot log"),
            "{}",
            open.causes[0].text
        );
        assert!(open.confirmations.is_empty());
        assert_eq!((open.confirmed, open.required, open.too_few), (0, 2, false));
        assert_eq!(open.viewer_may_confirm, may_confirm, "{who}");
        assert!(!open.viewer_confirmed);
        // The official content itself stays.
        let record = content.current.as_ref().expect("current official version");
        assert_eq!(record.official_version, 1);
        assert_eq!(record.wording, "Run a bounded pilot");
        assert_private_text_absent(&json, "open official read");
        assert!(uuids(&json).is_subset(&[topic].into()), "{who}: {json}");
        let s08 = decision(who, topic).await;
        let s08_json = serde_json::to_string(&s08).unwrap();
        let panel = s08.reconsideration.expect("S-08 reconsideration");
        assert_eq!(panel.status, ReconsiderationStatusWire::Open);
        assert_eq!(panel.viewer_may_confirm, may_confirm, "{who}");
        assert_eq!(
            s08.official.as_ref().and_then(|status| status.agreement),
            Some(OfficialAgreementStateWire::UnderReconsideration {
                reconsideration: 1,
                since_topic_version: now,
            })
        );
        assert!(!s08_json.contains("SECRET_ALIGNMENT"), "{who}");
        assert_eq!(
            s08_json.contains("SECRET_HOLDER_REASON"),
            who == owner,
            "{who}"
        );
        assert!(!s08_json.contains("outsider"), "{who}");
        open_reads.push(shared(content));
    }
    assert_eq!(open_reads[0], open_reads[1]);
    assert_eq!(open_reads[0], open_reads[2]);

    // Unauthenticated callers get `not found`.
    assert_eq!(
        confirm(
            None,
            confirmation(Uuid::now_v7(), topic, 1, now, "No change")
        )
        .await
        .expect_err("anonymous confirmation")
        .to_string(),
        not_found
    );

    // The outsider cannot tell this topic from a random or malformed one.
    let missing = Uuid::now_v7();
    let before = store.event_count();
    let mut outsider_answers = Vec::new();
    for target in [topic, missing] {
        let command = confirm(
            Some(outsider),
            confirmation(Uuid::now_v7(), target, 1, now, "No change"),
        )
        .await
        .expect_err("outsider confirmation")
        .to_string();
        let s08 = with_request_principal(
            Some(actor(outsider)),
            read_topic_agreement(target.to_string()),
        )
        .await
        .expect_err("outsider S-08 read")
        .to_string();
        let content = with_request_principal(
            Some(actor(outsider)),
            read_official_content(target.to_string()),
        )
        .await
        .expect_err("outsider official read")
        .to_string();
        assert_eq!(store.event_count(), before);
        outsider_answers.push((command, s08, content));
    }
    assert_eq!(outsider_answers[0], outsider_answers[1]);
    assert_eq!(
        outsider_answers[0],
        (not_found.clone(), not_found.clone(), not_found.clone())
    );
    assert_eq!(
        with_request_principal(
            Some(actor(outsider)),
            read_official_content("malformed-topic-id".into())
        )
        .await
        .expect_err("malformed id")
        .to_string(),
        not_found
    );

    // The non-related member cannot confirm, and nothing is written.
    assert_eq!(
        confirm(
            Some(observer),
            confirmation(Uuid::now_v7(), topic, 1, now, "No change for me")
        )
        .await
        .expect_err("non-related confirmation")
        .to_string(),
        dioxus::prelude::ServerFnError::new(NOT_RELATED).to_string()
    );
    assert_eq!(store.event_count(), before);

    // A confirms: recorded, still open; the same command replays its result.
    let command = Uuid::now_v7();
    let first = confirm(
        Some(owner),
        confirmation(command, topic, 1, now, "The log is mirrored elsewhere"),
    )
    .await
    .expect("first confirmation");
    let first_json = serde_json::to_string(&first).unwrap();
    assert_eq!(keys(&first_json), ["closed", "cursor", "reconsideration"]);
    assert_eq!((first.reconsideration, first.closed), (1, false));
    assert!(!first.cursor.is_empty());
    assert!(uuids(&first_json).is_empty(), "{first_json}");
    assert_eq!(store.event_count(), before + 1);
    let replayed = confirm(
        Some(owner),
        confirmation(command, topic, 1, now, "The log is mirrored elsewhere"),
    )
    .await
    .expect("replayed confirmation");
    assert_eq!(serde_json::to_string(&replayed).unwrap(), first_json);
    assert_eq!(store.event_count(), before + 1);
    let tallied = official(observer, topic).await;
    let open = &tallied.reconsiderations[0];
    assert_eq!(open.status, ReconsiderationStatusWire::Open);
    assert_eq!((open.confirmed, open.required), (1, 2));
    assert_eq!(open.confirmations.len(), 1);
    assert_eq!(open.confirmations[0].member, "junho");
    assert_eq!(
        open.confirmations[0].reason,
        "The log is mirrored elsewhere"
    );
    assert_eq!(open.confirmations[0].topic_version, now);
    assert!(open.confirmations[0].counts);
    let mine = official(owner, topic).await;
    assert!(mine.reconsiderations[0].viewer_confirmed);
    assert!(!mine.reconsiderations[0].viewer_may_confirm);

    // B confirms: the second confirmation closes it in the same commit.
    let second = confirm(
        Some(related),
        confirmation(
            Uuid::now_v7(),
            topic,
            1,
            now,
            "Nothing in the decision moved",
        ),
    )
    .await
    .expect("closing confirmation");
    let second_json = serde_json::to_string(&second).unwrap();
    assert_eq!(keys(&second_json), ["closed", "cursor", "reconsideration"]);
    assert_eq!((second.reconsideration, second.closed), (1, true));
    assert!(uuids(&second_json).is_empty(), "{second_json}");
    assert_eq!(store.event_count(), before + 3);
    let closed_events = reconsideration_events(store.as_ref(), topic).await;
    assert!(matches!(
        closed_events.as_slice(),
        [
            ReconsiderationEvent::ReconsiderationOpened(_),
            ReconsiderationEvent::NoChangeConfirmed(_),
            ReconsiderationEvent::NoChangeConfirmed(_),
            ReconsiderationEvent::ReconsiderationClosed(closed),
        ] if closed.reconsideration == 1 && closed.topic_version == now
            && closed.confirmations.len() == 2
    ));

    // Every member reads the closed reconsideration alike: the official
    // version is current again, the closure is history with both reasons.
    let mut closed_reads = Vec::new();
    for who in [owner, related, observer] {
        let content = official(who, topic).await;
        let json = serde_json::to_string(&content).unwrap();
        let mut closed_keys = content_keys.to_vec();
        closed_keys.push("reconsiderations");
        closed_keys.sort();
        assert_eq!(keys(&json), closed_keys, "{who}");
        assert_eq!(content.agreement, None);
        let closed = &content.reconsiderations[0];
        assert_eq!(
            keys(&serde_json::to_string(closed).unwrap()),
            reconsideration_keys,
            "{who}"
        );
        assert_eq!(closed.status, ReconsiderationStatusWire::NoChangeNeeded);
        assert_eq!(closed.closed_topic_version, Some(now));
        assert!(closed.closed_at_micros.is_some());
        assert_eq!(closed.reofficialized_as, None);
        assert_eq!(
            closed
                .confirmations
                .iter()
                .map(|confirmation| (
                    confirmation.member.as_str(),
                    confirmation.reason.as_str(),
                    confirmation.counts
                ))
                .collect::<BTreeSet<_>>(),
            [
                ("jimin", "Nothing in the decision moved", true),
                ("junho", "The log is mirrored elsewhere", true),
            ]
            .into()
        );
        assert!(!closed.viewer_may_confirm);
        assert_eq!(closed.viewer_confirmed, who != observer, "{who}");
        assert_private_text_absent(&json, "closed official read");
        assert!(uuids(&json).is_subset(&[topic].into()), "{who}: {json}");
        let s08 = decision(who, topic).await;
        assert_eq!(
            s08.official.as_ref().and_then(|status| status.agreement),
            None
        );
        assert_eq!(
            s08.reconsideration.map(|panel| panel.status),
            Some(ReconsiderationStatusWire::NoChangeNeeded)
        );
        closed_reads.push(shared(content));
    }
    assert_eq!(closed_reads[0], closed_reads[1]);
    assert_eq!(closed_reads[0], closed_reads[2]);

    // With nothing open, a related member's confirmation writes nothing.
    assert_eq!(
        confirm(
            Some(owner),
            confirmation(Uuid::now_v7(), topic, 1, now, "Again")
        )
        .await
        .expect_err("nothing open")
        .to_string(),
        dioxus::prelude::ServerFnError::new("There is no open reconsideration to confirm.")
            .to_string()
    );
    assert_eq!(store.event_count(), before + 3);

    // The outsider still cannot tell the topic from a random one.
    for target in [topic, missing] {
        assert_eq!(
            confirm(
                Some(outsider),
                confirmation(Uuid::now_v7(), target, 1, now, "No change")
            )
            .await
            .expect_err("outsider confirmation after closure")
            .to_string(),
            not_found
        );
    }
    assert_eq!(store.event_count(), before + 3);
}
