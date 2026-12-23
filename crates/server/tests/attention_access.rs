// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-function boundary for the attention list and personal notification
//! settings: authenticated, viewer-scoped, existence-hiding, and read marks
//! and settings never change what the list contains; a home read that
//! outlasts its deadline is "unavailable" and gives back what it held.
#![cfg(feature = "server")]
mod support {
    pub mod job;
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    attention::{
        mark_attention_read, read_attention_reflected, read_notification_settings,
        set_notification_settings, HOME_READ_DEADLINE,
    },
    routes::{ask_topic_ai, open_topic_ai_session, request_expert_clarification},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionListWire,
    ExpertRequestCreateWire, MarkAttentionReadWire, NotificationDeliveryWire,
    NotificationSettingsWire, ReflectedReadWire, SetNotificationSettingsWire, WorkbenchActionWire,
    WorkbenchCommandWire,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, LazyLock},
    time::Duration,
};
use support::refusal::refusal;
use tokio::{
    sync::{Mutex, Semaphore},
    time::Instant,
};

use dioxus::prelude::ServerFnError;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

struct Model;
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["answer".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

/// Every topic the principal is a member of, titled from its opening event.
struct Topics(Arc<MemoryCommitPort>);
#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(
        &self,
        principal: Uuid,
    ) -> Result<
        (
            Vec<(TopicListItem, TopicAccessSnapshot)>,
            ideapot_kernel::LedgerPosition,
        ),
        PortError,
    > {
        let mut listed = Vec::new();
        let mut position = ideapot_kernel::LedgerPosition::ZERO;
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
            let title = self.0.get(&title).await?.unwrap_or_default();
            listed.push((
                TopicListItem {
                    topic_id,
                    title,
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, position))
    }
}

fn ready<T>(read: ReflectedReadWire<T>) -> T {
    match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    }
}

async fn list(who: Uuid, scope: Option<Uuid>) -> Result<AttentionListWire, ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        read_attention_reflected(scope.map(|id| id.to_string()), None),
    )
    .await
    .map(ready)
}

fn keys(list: &AttentionListWire) -> BTreeSet<String> {
    list.items
        .iter()
        .map(|item| item.item_key.clone())
        .collect()
}

fn item_with<'a>(list: &'a AttentionListWire, reason: &str) -> Option<&'a AttentionItemWire> {
    list.items.iter().find(|item| item.reason == reason)
}

/// Exactly the keys of one item's JSON (optional keys absent here).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemKeys {
    item_key: String,
    category: String,
    importance: String,
    topic_id: String,
    topic_title: String,
    reason: String,
    impact: String,
    action: String,
    links: Vec<LinkKeys>,
    since_micros: i64,
    read: bool,
    announce: bool,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkKeys {
    label: String,
    anchor: String,
}

fn create(session: &str, turn: &str, recipient: Uuid, question: &str) -> ExpertRequestCreateWire {
    ExpertRequestCreateWire {
        session_id: session.into(),
        command_id: Uuid::now_v7().to_string(),
        recipient_id: recipient.to_string(),
        source_turn_id: turn.into(),
        question: question.into(),
        reason: "because".into(),
    }
}

/// How the next snapshot of one topic is read.
#[derive(Clone, Copy)]
enum Pace {
    /// Answers after this long.
    Slow(Duration),
    /// Takes the one connection and never answers.
    Held,
    /// Fails as an unreachable store does.
    Fail,
}

/// The store's workbench reads, the next one of a topic paced as a test asks.
/// A held read keeps `connection` until the read is dropped.
struct PacedReads {
    store: Arc<MemoryCommitPort>,
    paces: std::sync::Mutex<BTreeMap<Uuid, Pace>>,
    connection: Semaphore,
}
#[async_trait]
impl WorkbenchReadPort for PacedReads {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let pace = self.paces.lock().expect("paces").remove(&topic_id);
        match pace {
            None => {}
            Some(Pace::Slow(by)) => tokio::time::sleep(by).await,
            Some(Pace::Held) => {
                let _connection = self.connection.acquire().await.expect("connection");
                std::future::pending::<()>().await;
            }
            Some(Pace::Fail) => return Err(PortError::Unavailable("paced".into())),
        }
        self.store.workbench_snapshot(topic_id).await
    }
}

impl PacedReads {
    fn pace(&self, paces: impl IntoIterator<Item = (Uuid, Pace)>) {
        self.paces.lock().expect("paces").extend(paces);
    }
}

/// One server state for every test of this binary; the tests take turns.
struct World {
    store: Arc<MemoryCommitPort>,
    clock: Arc<FakeClock>,
    reads: Arc<PacedReads>,
}

static SERIAL: Mutex<()> = Mutex::const_new(());
static WORLD: LazyLock<World> = LazyLock::new(|| {
    let store = Arc::new(MemoryCommitPort::default());
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let reads = Arc::new(PacedReads {
        store: store.clone(),
        paces: Default::default(),
        connection: Semaphore::new(1),
    });
    let (writer, ledger) = make_in_memory_ledger();
    drop(ledger);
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
        workbench_read: Some(reads.clone()),
        data_processing_read: None,
        ai_session_read: Some(store.clone()),
        ai_model: Some(Arc::new(Model)),
        ai_model_id: Some("test-model".into()),
        ai_question_limit: Some(2),
        ai_context_input_budget: Some(1500),
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(StubExtractionPort::new())),
        connector: None,
    });
    World {
        store,
        clock,
        reads,
    }
});

#[tokio::test]
async fn attention_functions_are_viewer_scoped_and_settings_and_reads_never_change_the_list() {
    let _serial = SERIAL.lock().await;
    let world = &*WORLD;
    let owner = Uuid::from_u128(1);
    let expert = Uuid::from_u128(2);
    let member = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(9);
    let store = world.store.clone();
    for (id, handle) in [(owner, "junho"), (expert, "jimin"), (member, "minseo")] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = world.clock.clone();
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Pilot evidence".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for (member_id, action) in [
        (expert, MembershipAction::Admit),
        (
            expert,
            MembershipAction::Relate {
                reason: "knows".into(),
            },
        ),
        (member, MembershipAction::Admit),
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
    approve_data_processing(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "test-model".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria: Default::default(),
            approved_topic_ids: vec![topic],
            approver_id: owner,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("approval");

    // Authentication comes first for every function.
    for error in [
        with_request_principal(None, read_attention_reflected(None, None))
            .await
            .map(|_| ())
            .expect_err("anonymous list"),
        with_request_principal(None, read_notification_settings())
            .await
            .map(|_| ())
            .expect_err("anonymous settings"),
        with_request_principal(
            None,
            set_notification_settings(SetNotificationSettingsWire {
                command_id: Uuid::now_v7(),
                expert_requests: NotificationDeliveryWire::Immediate,
                changes_affecting_me: NotificationDeliveryWire::Immediate,
            }),
        )
        .await
        .map(|_| ())
        .expect_err("anonymous save"),
        with_request_principal(
            None,
            mark_attention_read(MarkAttentionReadWire {
                command_id: Uuid::now_v7(),
                topic_id: None,
                item_keys: vec!["a".repeat(64)],
            }),
        )
        .await
        .expect_err("anonymous mark"),
    ] {
        assert!(
            error.to_string() == refusal(MessageCodeWire::Unauthenticated),
            "{error}"
        );
    }

    // An expert request to `expert`, a claim by the owner that `member`
    // objects to, left unresolved.
    let session =
        with_request_principal(Some(actor(owner)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("session");
    let answered = support::job::answered(
        with_request_principal(
            Some(actor(owner)),
            ask_topic_ai(ideapot_wire::AskTopicAiRequestWire {
                session_id: session.session_id.clone(),
                command_id: Uuid::now_v7().to_string(),
                question: "What is unclear?".into(),
                objection_id: None,
                facilitation_mode: None,
            }),
        )
        .await
        .expect("first answer"),
    )
    .await;
    let turn = answered.turns[0].turn_id.clone();
    let secret_question = "Which sensor drifted on Tuesday?";
    let request = with_request_principal(
        Some(actor(owner)),
        request_expert_clarification(create(&session.session_id, &turn, expert, secret_question)),
    )
    .await
    .expect("owner request");

    let blobs = MemoryBlobStore::new();
    let extractor = StubExtractionPort::new();
    let execute = |who: Uuid, action: WorkbenchActionWire| {
        let (store, blobs, extractor, ids, clock) = (&store, &blobs, &extractor, &ids, &clock);
        async move {
            handle_workbench(
                ideapot_application::WorkbenchCommandPorts {
                    commit: store.as_ref(),
                    reads: store.clone(),
                    access: store.clone(),
                    blobs,
                    content_store: store.as_ref(),
                    extraction: extractor,
                    ids,
                    clock: clock.as_ref(),
                },
                &actor(who),
                WorkbenchCommandWire {
                    command_id: Uuid::now_v7(),
                    topic_id: topic,
                    action,
                },
            )
            .await
            .expect("workbench command")
        }
    };
    let claim = execute(
        owner,
        WorkbenchActionWire::RecordClaim {
            body: "The drift is constant".into(),
            form: "Claim".into(),
            state: "Conditional assumption".into(),
            evidence: Vec::new(),
            condition: Some("Only while the heater stays on".into()),
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    )
    .await
    .target_id;
    let objection = execute(
        member,
        WorkbenchActionWire::RaiseObjection {
            claim_id: claim,
            version: 1,
            cited_evidence: None,
            reason: "Contradicts the Tuesday log".into(),
        },
    )
    .await
    .target_id;

    // The objection is under review: only the claim's contributor has it to act on.
    let owner_list = list(owner, None).await.expect("owner list");
    let reviewing = item_with(&owner_list, "minseo raised an objection to your claim.")
        .expect("the contributor's own item");
    assert_eq!(
        reviewing.category,
        AttentionCategoryWire::ChangesAffectingMe
    );
    assert_eq!(reviewing.importance, AttentionImportanceWire::Normal);
    assert!(
        reviewing.premise.is_some(),
        "a conditional claim keeps its premise"
    );
    for who in [expert, member] {
        let other = list(who, None).await.expect("list");
        assert!(
            item_with(&other, "minseo raised an objection to your claim.").is_none(),
            "{who}"
        );
    }

    execute(
        owner,
        WorkbenchActionWire::MaintainObjection {
            objection_id: objection,
            version: 1,
            known_reason: Some("It is repeatable".into()),
        },
    )
    .await;
    execute(
        expert,
        WorkbenchActionWire::ResolveObjection {
            objection_id: objection,
            version: 2,
            claim_version: 1,
            status: "Unresolved".into(),
            known_reason: Some("Needs a second measurement".into()),
            state: "Conditional assumption".into(),
            evidence: Vec::new(),
            condition: Some("Only while the heater stays on".into()),
            result: "Confirmed by reviewed observation".into(),
        },
    )
    .await;

    let owner_list = list(owner, None).await.expect("owner list");
    let expert_list = list(expert, None).await.expect("expert list");
    let member_list = list(member, None).await.expect("member list");
    let dissent = "An objection by minseo remains unresolved.";
    for (who, view) in [
        ("owner", &owner_list),
        ("expert", &expert_list),
        ("member", &member_list),
    ] {
        let item = item_with(view, dissent).unwrap_or_else(|| panic!("{who} sees the dissent"));
        assert_eq!(item.importance, AttentionImportanceWire::High, "{who}");
        assert_eq!(
            item.category,
            AttentionCategoryWire::DissentAndPremises,
            "{who}"
        );
        assert!(item.announce && !item.read, "{who}");
        assert_eq!(item.topic_title, "Pilot evidence", "{who}");
        assert_eq!(
            item.premise.as_ref().map(|premise| premise.state.as_str()),
            Some("Conditional assumption"),
            "{who}"
        );
        assert_eq!(view.scope_topic_id, None);
    }
    // Only the recipient has the request item; the others never see it.
    let incoming = "junho asked you a clarification question.";
    let expert_request = item_with(&expert_list, incoming).expect("the recipient's item");
    assert_eq!(
        expert_request.category,
        AttentionCategoryWire::ExpertRequests
    );
    assert_eq!(expert_request.importance, AttentionImportanceWire::Normal);
    assert!(expert_request.links[0]
        .anchor
        .starts_with("incoming-expert-question-"));
    for (who, view) in [("owner", &owner_list), ("member", &member_list)] {
        assert!(item_with(view, incoming).is_none(), "{who}");
    }
    assert!(
        keys(&expert_list).is_disjoint(
            &member_list
                .items
                .iter()
                .filter(|item| item.category == AttentionCategoryWire::ExpertRequests)
                .map(|item| item.item_key.clone())
                .collect()
        ),
        "the member holds none of the expert's request keys"
    );
    let member_json = serde_json::to_string(&member_list).expect("member json");
    for secret in [
        secret_question,
        &session.session_id,
        &request.request_id,
        "Contradicts the Tuesday log",
        "The drift is constant",
    ] {
        assert!(
            !member_json.contains(secret),
            "member response leaks {secret}"
        );
    }
    let expert_json = serde_json::to_string(&expert_list).expect("expert json");
    for secret in [
        secret_question,
        &session.session_id,
        "Contradicts the Tuesday log",
        "The drift is constant",
        &expert.to_string(),
        &owner.to_string(),
    ] {
        assert!(
            !expert_json.contains(secret),
            "expert response leaks {secret}"
        );
    }
    // Every item without a premise has exactly the documented keys.
    for item in &expert_list.items {
        if item.premise.is_some() || item.conditions.is_some() {
            continue;
        }
        let exact: ItemKeys =
            serde_json::from_str(&serde_json::to_string(item).expect("item json"))
                .expect("exact item keys");
        assert_eq!(
            (
                exact.item_key.as_str(),
                exact.topic_id,
                exact.topic_title.as_str(),
                exact.reason.as_str(),
                exact.impact.as_str(),
                exact.action.as_str(),
                exact.since_micros,
                exact.read,
                exact.announce,
                exact.links.len(),
                exact
                    .links
                    .iter()
                    .all(|link| !link.label.is_empty() && !link.anchor.is_empty()),
                exact.category.is_empty() || exact.importance.is_empty(),
            ),
            (
                item.item_key.as_str(),
                item.topic_id.to_string(),
                item.topic_title.as_str(),
                item.reason.as_str(),
                item.impact.as_str(),
                item.action.as_str(),
                item.since_micros,
                item.read,
                item.announce,
                item.links.len(),
                true,
                false,
            )
        );
    }

    // A non-member's scope is the same answer as a topic that does not exist.
    let hidden = list(outsider, Some(topic))
        .await
        .expect_err("outsider")
        .to_string();
    let missing = list(owner, Some(Uuid::from_u128(0xdead)))
        .await
        .expect_err("missing")
        .to_string();
    assert_eq!(hidden, missing);
    assert!(hidden == refusal(MessageCodeWire::NotFound), "{hidden}");
    let scoped = list(expert, Some(topic)).await.expect("scoped");
    assert_eq!(scoped.scope_topic_id, Some(topic));
    assert_eq!(keys(&scoped), keys(&expert_list));

    // Someone else's key is "not found" and writes nothing.
    let events = store.event_count();
    let foreign = expert_request.item_key.clone();
    for stranger_keys in [vec![foreign.clone()], vec!["f".repeat(64)]] {
        let error = with_request_principal(
            Some(actor(member)),
            mark_attention_read(MarkAttentionReadWire {
                command_id: Uuid::now_v7(),
                topic_id: None,
                item_keys: stranger_keys,
            }),
        )
        .await
        .expect_err("a key outside the viewer's list")
        .to_string();
        assert!(error == refusal(MessageCodeWire::NotFound), "{error}");
    }
    let invalid = with_request_principal(
        Some(actor(member)),
        mark_attention_read(MarkAttentionReadWire {
            command_id: Uuid::now_v7(),
            topic_id: None,
            item_keys: Vec::new(),
        }),
    )
    .await
    .expect_err("no keys")
    .to_string();
    assert!(
        (invalid
            == refusal(MessageCodeWire::Choose {
                field: ideapot_wire::RefusalFieldWire::AttentionItem
            })),
        "{invalid}"
    );
    assert_eq!(store.event_count(), events, "refused marks write nothing");

    // Settings: the expert batches expert requests; the list's keys are unchanged.
    let defaults = with_request_principal(Some(actor(expert)), read_notification_settings())
        .await
        .expect("defaults");
    assert_eq!(
        defaults,
        NotificationSettingsWire {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::Immediate,
        }
    );
    let saved = with_request_principal(
        Some(actor(expert)),
        set_notification_settings(SetNotificationSettingsWire {
            command_id: Uuid::now_v7(),
            expert_requests: NotificationDeliveryWire::DailySummary,
            changes_affecting_me: NotificationDeliveryWire::Immediate,
        }),
    )
    .await
    .expect("save");
    let saved_json = serde_json::to_string(&saved).expect("json");
    let saved_keys: BTreeSet<String> =
        serde_json::from_str::<std::collections::BTreeMap<String, String>>(&saved_json)
            .expect("flat object")
            .into_keys()
            .collect();
    assert_eq!(
        saved_keys,
        BTreeSet::from([
            "changes_affecting_me".to_string(),
            "expert_requests".to_string()
        ])
    );
    let batched = list(expert, None).await.expect("batched list");
    assert_eq!(
        keys(&batched),
        keys(&expert_list),
        "settings never change the list"
    );
    let request_item = item_with(&batched, incoming).expect("still listed");
    assert!(!request_item.announce, "batched, so not announced live");
    let dissent_item = item_with(&batched, dissent).expect("dissent");
    assert!(dissent_item.announce, "dissent is always announced");
    assert_eq!(
        list(owner, None).await.expect("owner list again").settings,
        defaults,
        "settings are personal"
    );

    // Marking read keeps the item, only for the person who marked it.
    with_request_principal(
        Some(actor(expert)),
        mark_attention_read(MarkAttentionReadWire {
            command_id: Uuid::now_v7(),
            topic_id: Some(topic),
            item_keys: vec![request_item.item_key.clone()],
        }),
    )
    .await
    .expect("mark");
    let marked = list(expert, None).await.expect("marked");
    assert_eq!(keys(&marked), keys(&expert_list));
    assert!(item_with(&marked, incoming).expect("kept").read);
    assert!(!item_with(&marked, dissent).expect("kept").read);
    assert!(
        item_with(&list(owner, None).await.expect("owner"), dissent).is_some_and(|item| !item.read)
    );
}

/// `count` topics opened by `who`, alone in each.
async fn own_topics(ids: &FakeId, who: Uuid, count: usize) -> Vec<Uuid> {
    let mut topics = Vec::new();
    for _ in 0..count {
        let opened = handle_open_topic(
            WORLD.store.as_ref(),
            ids,
            WORLD.clock.as_ref(),
            &actor(who),
            OpenTopicRequest {
                command_id: Uuid::now_v7(),
                title: "Deadline".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .expect("topic");
        topics.push(opened.topic_id);
    }
    topics
}

/// A home read that outlasts its deadline answers exactly what a failed store
/// answers, whatever the viewer's topics, and its dropped read gives back the
/// connection it held. The deadline bounds the whole read, not one topic's
/// part of it; a read that ends in time and one topic's read are untouched.
#[tokio::test]
async fn a_home_read_past_its_deadline_answers_unavailable() {
    let _serial = SERIAL.lock().await;
    let reads = &WORLD.reads;
    let ids = FakeId::new(500_000, 5_000_000);
    let (alone, busy) = (Uuid::from_u128(0x31), Uuid::from_u128(0x32));
    WORLD.store.set_handle(alone, "seoyeon");
    WORLD.store.set_handle(busy, "dohyun");
    let alone_topic = own_topics(&ids, alone, 1).await[0];
    let busy_topics = own_topics(&ids, busy, 3).await;
    tokio::time::pause();
    let second = Duration::from_secs(1);

    reads.pace([(alone_topic, Pace::Fail)]);
    let failed = list(alone, None)
        .await
        .expect_err("a failed store")
        .to_string();
    assert_eq!(failed, refusal(MessageCodeWire::Unavailable));

    // Ends just in time: ready.
    reads.pace([(alone_topic, Pace::Slow(HOME_READ_DEADLINE - second))]);
    let start = Instant::now();
    let listed = list(alone, None).await.expect("a read within its deadline");
    assert_eq!(listed.scope_topic_id, None);
    assert!(start.elapsed() >= HOME_READ_DEADLINE - second);

    // Never ends: the deadline answers, the same for one topic and three, and
    // the dropped read has given its connection back.
    for (viewer, held) in [(alone, alone_topic), (busy, busy_topics[2])] {
        reads.pace([(held, Pace::Held)]);
        let start = Instant::now();
        // Without a deadline the held read would never end; fail instead.
        let late = tokio::time::timeout(HOME_READ_DEADLINE * 2, list(viewer, None))
            .await
            .expect("the deadline ends a held read")
            .expect_err("a read past its deadline")
            .to_string();
        let waited = start.elapsed();
        assert!(
            waited >= HOME_READ_DEADLINE && waited < HOME_READ_DEADLINE + second,
            "{waited:?}"
        );
        assert_eq!(late, failed, "the same answer as a failed store");
        assert!(
            reads.paces.lock().expect("paces").is_empty(),
            "the held read ran"
        );
        assert_eq!(
            reads.connection.available_permits(),
            1,
            "the dropped read holds no connection"
        );
    }

    // Every topic in time, the whole read late: the deadline bounds the whole.
    let part = Duration::from_secs(8);
    reads.pace(busy_topics.iter().map(|topic| (*topic, Pace::Slow(part))));
    let start = Instant::now();
    let late = list(busy, None)
        .await
        .expect_err("a whole read past its deadline")
        .to_string();
    assert!(start.elapsed() < HOME_READ_DEADLINE + second);
    assert_eq!(late, failed);
    reads.paces.lock().expect("paces").clear();

    // One topic's read has no deadline.
    reads.pace([(alone_topic, Pace::Slow(HOME_READ_DEADLINE + part))]);
    let start = Instant::now();
    let scoped = list(alone, Some(alone_topic))
        .await
        .expect("one topic's read is not bounded");
    assert_eq!(scoped.scope_topic_id, Some(alone_topic));
    assert!(start.elapsed() >= HOME_READ_DEADLINE + part);
    tokio::time::resume();
}

/// The commit store read through the ledger port the server state holds.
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
        after_cursor: ideapot_kernel::LedgerPosition,
        scope: &ideapot_application::ports::realtime::EventScope,
    ) -> Result<ideapot_application::ports::realtime::ReplayBatch, PortError> {
        self.0.load_events_after_global(after_cursor, scope).await
    }
}
