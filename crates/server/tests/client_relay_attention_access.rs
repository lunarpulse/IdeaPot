// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped summary and relay attention: shared member reads, author and
//! related-member routing, and identical refusals without disclosure.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys},
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    attention::read_attention_reflected,
    client_relay::{
        pose_client_question, read_client_relay_summary_reflected, record_client_answer,
    },
    workbench::submit_workbench,
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    AttentionListWire, AttentionScreenWire, ClientChannelWire, ClientContextMarkWire,
    ClientRelaySummaryWire, PoseClientQuestionWire, RecordClientAnswerWire, ReflectedReadWire,
    WorkbenchActionWire, WorkbenchCommandWire,
};
use std::sync::Arc;
use support::refusal::refusal;

const QUESTION: &str = "Which client boundary is still uncertain?";
const QUOTE: &str = "The client now requires a southern pilot only.";
const SPEAKER: &str = "Private client speaker";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}
fn ready<T>(read: ReflectedReadWire<T>) -> T {
    match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("read without a minimum must be ready"),
    }
}
async fn summary(who: Option<Uuid>, topic: String) -> Result<ClientRelaySummaryWire, String> {
    with_request_principal(
        who.map(actor),
        read_client_relay_summary_reflected(topic, None),
    )
    .await
    .map(ready)
    .map_err(|error| error.to_string())
}
async fn attention(who: Uuid, topic: String) -> Result<AttentionListWire, String> {
    with_request_principal(
        Some(actor(who)),
        read_attention_reflected(Some(topic), None),
    )
    .await
    .map(ready)
    .map_err(|error| error.to_string())
}

// The same ledger adapter used by the existing attention server boundary tests.
struct StoreLedger(Arc<MemoryCommitPort>);
#[async_trait]
impl LedgerReaderPort for StoreLedger {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.0.load_events(stream_id).await
    }
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.0.load_events_from(stream_id, after_version).await
    }
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        self.0.load_events_after_global(after_cursor, scope).await
    }
}
struct Topics(Arc<MemoryCommitPort>);
#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(
        &self,
        principal: Uuid,
    ) -> Result<(Vec<(TopicListItem, TopicAccessSnapshot)>, LedgerPosition), PortError> {
        let mut listed = Vec::new();
        let mut position = LedgerPosition::ZERO;
        for snapshot in self.0.topic_access_snapshots(principal).await? {
            position = position.max(snapshot.authorization_position);
            let topic_id = snapshot.facts.topic_id;
            let Some(read) = self.0.workbench_snapshot(topic_id).await? else {
                continue;
            };
            let title = read.events.iter().find_map(|record| match &record.event {
                DomainEvent::TopicOpened(opened) => Some(opened.title.clone()),
                _ => None,
            });
            let Some(title) = title else { continue };
            listed.push((
                TopicListItem {
                    topic_id,
                    title: self.0.get(&title).await?.unwrap_or_default(),
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, position))
    }
}

#[tokio::test]
async fn summary_is_shared_and_hidden_while_attention_routes_only_to_related_members_and_the_author(
) {
    let owner = Uuid::from_u128(0x6a901);
    let related = Uuid::from_u128(0x6a902);
    let consultant = Uuid::from_u128(0x6a903);
    let outsider = Uuid::from_u128(0x6a904);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "owner"),
        (related, "related"),
        (consultant, "consultant"),
        (outsider, "outsider"),
    ] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_762_214_400_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Relay attention boundary".into(),
            purpose: "Decide the pilot boundary".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    for (member_id, action) in [
        (related, MembershipAction::Admit),
        (consultant, MembershipAction::Admit),
        (
            owner,
            MembershipAction::Relate {
                reason: "Owns pilot".into(),
            },
        ),
        (
            related,
            MembershipAction::Relate {
                reason: "Reviews pilot".into(),
            },
        ),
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
                member_id,
                action,
            },
        )
        .await
        .expect("membership");
    }
    let (writer, _) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(StoreLedger(store.clone())),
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
        blob_store: Some(Arc::new(MemoryBlobStore::new())),
        topic_access: Some(store.clone()),
        topic_list: Some(Arc::new(Topics(store.clone()))),
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(StubExtractionPort::new())),
        connector: None,
    });
    let refused = refusal(MessageCodeWire::NotFound);
    assert_eq!(
        summary(None, topic.to_string())
            .await
            .expect_err("anonymous"),
        refused
    );
    for target in [
        topic.to_string(),
        Uuid::now_v7().to_string(),
        "not-a-uuid".into(),
    ] {
        assert_eq!(
            summary(Some(outsider), target.clone())
                .await
                .expect_err("hidden summary"),
            refused
        );
        assert_eq!(
            attention(outsider, target)
                .await
                .expect_err("hidden attention"),
            refused
        );
    }
    let claim = with_request_principal(
        Some(actor(owner)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RecordClaim {
                body: "The pilot covers the north".into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        }),
    )
    .await
    .expect("claim")
    .target_id;
    with_request_principal(
        Some(actor(owner)),
        pose_client_question(PoseClientQuestionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            question: QUESTION.into(),
        }),
    )
    .await
    .expect("question");
    let result = with_request_principal(
        Some(actor(consultant)),
        record_client_answer(RecordClientAnswerWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            question: 1,
            quote: QUOTE.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 1_762_128_000_000_000,
            changes: vec![ClientContextMarkWire::Claim {
                claim_id: claim,
                version: 1,
            }],
        }),
    )
    .await
    .expect("marked answer");
    let t = result.context_topic_version.expect("context advanced");
    let mut shared = Vec::new();
    for who in [owner, related, consultant] {
        let mut value = summary(Some(who), topic.to_string())
            .await
            .expect("member summary");
        assert_eq!(
            (
                value.questions,
                value.unconfirmed_questions,
                value.no_response_questions,
                value.statements
            ),
            (1, 0, 0, 1)
        );
        assert!(value.official.is_none());
        value.read_at_micros = 0;
        let json = serde_json::to_string(&value).expect("summary JSON");
        assert_eq!(
            json_keys(&json),
            [
                "no_response_questions",
                "official",
                "questions",
                "read_at_micros",
                "schema_version",
                "statements",
                "topic_version",
                "unconfirmed_questions"
            ]
        );
        assert!(!contains_uuid(&json));
        for secret in [QUESTION, QUOTE, SPEAKER] {
            assert!(!json.contains(secret));
        }
        shared.push(json);
    }
    assert_eq!(shared[0], shared[1]);
    assert_eq!(shared[0], shared[2]);
    let k1 = format!(
        "Client statement 1 recorded by consultant changed the existing context at Topic v{t}."
    );
    let k3 = "consultant recorded the client's answer to your question 1 as client statement 1.";
    for (who, expected) in [
        (owner, vec![k1.as_str(), k3]),
        (related, vec![k1.as_str()]),
        (consultant, vec![]),
    ] {
        let list = attention(who, topic.to_string())
            .await
            .expect("member attention");
        let relay: Vec<_> = list
            .items
            .iter()
            .filter(|item| {
                item.links
                    .iter()
                    .any(|link| link.screen == AttentionScreenWire::ClientRelay)
            })
            .collect();
        let mut actual: Vec<_> = relay.iter().map(|item| item.reason.as_str()).collect();
        actual.sort_unstable();
        let mut expected = expected;
        expected.sort_unstable();
        assert_eq!(actual, expected);
        for item in relay {
            assert_eq!(
                item.category,
                ideapot_wire::AttentionCategoryWire::ChangesAffectingMe
            );
            assert_eq!(
                item.importance,
                ideapot_wire::AttentionImportanceWire::Normal
            );
            let json = serde_json::to_string(item)
                .expect("attention JSON")
                .replace(&topic.to_string(), "");
            assert!(!contains_uuid(&json));
            for secret in [QUESTION, QUOTE, SPEAKER] {
                assert!(!json.contains(secret));
            }
            let statement = item
                .links
                .iter()
                .find(|link| link.screen == AttentionScreenWire::ClientRelay)
                .expect("statement link");
            assert_eq!(statement.anchor, "client-statement-1");
            assert!(serde_json::to_string(statement)
                .expect("link JSON")
                .contains("\"screen\":\"client_relay\""));
        }
    }
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        MembershipRequest {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            member_id: consultant,
            action: MembershipAction::Remove,
        },
    )
    .await
    .expect("remove member");
    assert_eq!(
        summary(Some(consultant), topic.to_string())
            .await
            .expect_err("removed summary"),
        refused
    );
    assert_eq!(
        attention(consultant, topic.to_string())
            .await
            .expect_err("removed attention"),
        refused
    );
}
