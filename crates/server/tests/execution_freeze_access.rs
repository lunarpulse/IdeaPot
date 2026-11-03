// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped execution freeze: a reconsideration that opens on a recorded
//! change halts the irreversible execution and asks a judgment on the
//! reversible one in the same commit; every member reads the same request,
//! permissions are judged before the halt, only the required judges get the
//! attention item, outsiders cannot tell the topic from a random one, and no
//! response carries an identifier beyond the topic id.
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    execution_stream_id, handle_membership, handle_open_topic,
    ports::{
        identity::{with_request_principal, RequestIdentity},
        realtime::{EventScope, ReplayBatch},
    },
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    AccessReadPort, ContentStorePort, DomainEvent, ExecutionEvent, JudgmentRequestEffect,
    LedgerReaderPort, MembershipAction, MembershipRequest, OpenTopicRequest, PortError, Principal,
    ReconsiderationEvent, RecordedDomainEvent, TopicAccessSnapshot, TopicListItem, TopicListPort,
    WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    attention::read_attention_reflected,
    execution::{
        read_executions, read_executions_reflected, record_execution_progress, register_execution,
        state_execution_judgment,
    },
    official::officialize_decision,
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficializeDecisionWire},
    execution::*,
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    AttentionCategoryWire, AttentionItemWire, AttentionListWire, ReflectedReadWire,
};
use serde::de::IgnoredAny;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const HALTED: &str = "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.";
const NOT_RECORDER: &str = "Only related members and the assignee can record progress.";
const HALTED_ITEM: &str =
    "Execution 1 is halted pending a joint judgment after reconsideration 1 of official version 1 opened.";
const NEEDED_ITEM: &str =
    "Execution 2 needs a joint judgment after reconsideration 1 of official version 1 opened.";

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

/// The server function's error text for `message`.
fn refusal(message: &str) -> String {
    dioxus::prelude::ServerFnError::new(message).to_string()
}

/// The read without the read time and the viewer's own permissions, so
/// members compare on the records they all see.
fn shared(mut read: ExecutionsWire) -> String {
    read.read_at_micros = 0;
    read.viewer_may_register = false;
    read.assignable.clear();
    for execution in &mut read.executions {
        execution.viewer_may_record_progress = false;
        execution.allowed_judgments.clear();
    }
    serde_json::to_string(&read).expect("executions DTO")
}

fn register(
    topic_id: Uuid,
    name: &str,
    assignee: &str,
    reversibility: ReversibilityWire,
) -> RegisterExecutionWire {
    RegisterExecutionWire {
        command_id: Uuid::now_v7(),
        topic_id,
        official_version: 1,
        name: name.into(),
        description: "Roll the pilot out to two teams".into(),
        assignee: assignee.into(),
        reversibility,
    }
}

fn progress(topic_id: Uuid, number: u64, version: u64) -> RecordExecutionProgressWire {
    RecordExecutionProgressWire {
        command_id: Uuid::now_v7(),
        topic_id,
        number,
        version,
        note: "Second team onboarded".into(),
        completes: false,
    }
}

fn resume(topic_id: Uuid, number: u64, version: u64) -> StateExecutionJudgmentWire {
    StateExecutionJudgmentWire {
        command_id: Uuid::now_v7(),
        topic_id,
        number,
        version,
        judgment: ExecutionJudgmentWire::Resume,
        reason: "The revised log does not touch the rollout".into(),
        conditions: Some("Only the two pilot teams".into()),
        review_condition: "When the reconsideration closes".into(),
    }
}

async fn read(who: Uuid, topic: Uuid) -> Result<ExecutionsWire, dioxus::prelude::ServerFnError> {
    with_request_principal(Some(actor(who)), read_executions(topic.to_string())).await
}

async fn attention(
    who: Uuid,
    scope: Option<Uuid>,
) -> Result<AttentionListWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        read_attention_reflected(scope.map(|id| id.to_string()), None),
    )
    .await
    .map(|read| match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    })
}

/// The viewer's execution judgment items, by reason.
fn execution_items(list: &AttentionListWire) -> BTreeMap<String, AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| item.reason == HALTED_ITEM || item.reason == NEEDED_ITEM)
        .map(|item| (item.reason.clone(), item.clone()))
        .collect()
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

/// Every topic the principal is a member of, titled from its opening event.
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
            let title = self.0.get(&title).await?.unwrap_or_default();
            listed.push((
                TopicListItem {
                    topic_id,
                    title,
                    version: snapshot.facts.version,
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, position))
    }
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
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        self.0.load_events_after_global(after_cursor, scope).await
    }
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
async fn execution_freeze_is_read_alike_judged_by_permission_first_and_asked_of_judges_only() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related and D belongs to nothing.
    let owner = Uuid::from_u128(90);
    let related = Uuid::from_u128(91);
    let observer = Uuid::from_u128(92);
    let outsider = Uuid::from_u128(93);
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
            title: "Execution freeze topic".into(),
            purpose: "Halt what the reconsideration may change".into(),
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
        id_port: Box::new(FakeId::new(500, 5000)),
        clock_port: clock.clone(),
        identity: Box::new(RequestIdentity),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(store.clone()),
        topic_content: Some(store.clone()),
        blob_store: Some(Arc::new(MemoryBlobStore::new())),
        topic_access: Some(store.clone()),
        topic_list: Some(Arc::new(Topics(store.clone()))),
        workbench_read: Some(store.clone()),
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(StubExtractionPort::new())),
    });
    let not_found = refusal("not found");

    // C registers the Topic members material; both related members check
    // their understanding, agree with private reasons and B officializes
    // version 1.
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
    .expect("officialize version 1");

    // B registers an irreversible execution assigned to B and a reversible
    // one assigned to A, both under official version 1.
    for (name, assignee, reversibility) in [
        ("Vendor contract", "jimin", ReversibilityWire::Irreversible),
        ("Pilot dashboard", "junho", ReversibilityWire::Reversible),
    ] {
        let registered = with_request_principal(
            Some(actor(related)),
            register_execution(register(topic, name, assignee, reversibility)),
        )
        .await
        .expect("related member registers");
        assert_eq!((registered.version, registered.held), (1, None));
    }
    let no_request = read(observer, topic).await.expect("read before opening");
    assert!(no_request
        .executions
        .iter()
        .all(|execution| execution.judgment_request.is_none()));
    assert!(!serde_json::to_string(&no_request)
        .expect("executions DTO")
        .contains("judgment_request"));

    // C revises the material: reconsideration 1 opens and both executions get
    // their judgment request in the same commit, after the opening.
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
    let snapshot = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic");
    assert_eq!(snapshot.access.facts.version, now);
    let opened = snapshot
        .events
        .iter()
        .position(|recorded| {
            matches!(
                &recorded.event,
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(event))
                    if event.reconsideration == 1 && event.official_version == 1
                        && event.topic_version == now
            )
        })
        .expect("reconsideration 1 opened");
    let batch = &snapshot.events[opened..];
    assert_eq!(batch.len(), 3, "the requests end the opening commit");
    let mut effects = Vec::new();
    for recorded in &batch[1..] {
        assert_eq!(recorded.header.stream_id, execution_stream_id(topic));
        assert_eq!(
            (recorded.header.causation_id, recorded.header.correlation_id),
            (batch[0].header.causation_id, batch[0].header.correlation_id),
            "the requests share the opening's cause and command"
        );
        let DomainEvent::Execution(ExecutionEvent::JudgmentRequested(request)) = &recorded.event
        else {
            panic!("a judgment request in the opening commit");
        };
        assert_eq!(
            (
                request.topic_id,
                request.topic_version,
                request.round,
                request.reconsideration,
                request.official_version
            ),
            (topic, now, 1, 1, 1)
        );
        effects.push(request.effect);
    }
    assert_eq!(
        effects,
        [
            JudgmentRequestEffect::Halted,
            JudgmentRequestEffect::JudgmentNeeded
        ]
    );

    // Unauthenticated callers get the same `not found` from every function.
    for answer in [
        with_request_principal(None, read_executions(topic.to_string()))
            .await
            .map(|_| ())
            .expect_err("anonymous read"),
        with_request_principal(None, read_executions_reflected(topic.to_string(), None))
            .await
            .map(|_| ())
            .expect_err("anonymous reflected read"),
        with_request_principal(None, record_execution_progress(progress(topic, 1, 2)))
            .await
            .map(|_| ())
            .expect_err("anonymous progress"),
        with_request_principal(None, state_execution_judgment(resume(topic, 1, 2)))
            .await
            .map(|_| ())
            .expect_err("anonymous judgment"),
    ] {
        assert_eq!(answer.to_string(), not_found);
    }

    // D cannot tell this topic from a random one, and nothing is written.
    let missing = Uuid::now_v7();
    let before = store.event_count();
    let mut outsider_answers = Vec::new();
    for target in [topic, missing] {
        let answers = [
            read(outsider, target)
                .await
                .map(|_| ())
                .expect_err("outsider read"),
            with_request_principal(
                Some(actor(outsider)),
                read_executions_reflected(target.to_string(), None),
            )
            .await
            .map(|_| ())
            .expect_err("outsider reflected read"),
            with_request_principal(
                Some(actor(outsider)),
                record_execution_progress(progress(target, 1, 2)),
            )
            .await
            .map(|_| ())
            .expect_err("outsider progress"),
            with_request_principal(
                Some(actor(outsider)),
                state_execution_judgment(resume(target, 1, 2)),
            )
            .await
            .map(|_| ())
            .expect_err("outsider judgment"),
            attention(outsider, Some(target))
                .await
                .map(|_| ())
                .expect_err("outsider attention"),
        ]
        .map(|error| error.to_string());
        assert_eq!(store.event_count(), before);
        outsider_answers.push(answers);
    }
    assert_eq!(outsider_answers[0], outsider_answers[1]);
    assert!(outsider_answers[0][..4]
        .iter()
        .all(|answer| *answer == not_found));
    assert!(
        outsider_answers[0][4].contains("not found"),
        "{}",
        outsider_answers[0][4]
    );

    // Every current member reads the same halted and judgment-needed records;
    // only the read time and the viewer's own permissions differ.
    let execution_keys: BTreeSet<&str> = [
        "allowed_judgments",
        "assignee",
        "completed",
        "description",
        "held",
        "judges",
        "name",
        "number",
        "official_version",
        "pending_reason",
        "progress",
        "registered_at_micros",
        "registered_by",
        "reversibility",
        "round",
        "round_status",
        "state",
        "treated_as_irreversible",
        "version",
        "viewer_may_record_progress",
        "judgment_request",
    ]
    .into();
    let request_keys = [
        "effect",
        "official_version",
        "reconsideration",
        "reconsideration_open",
        "requested_at_micros",
        "topic_version",
    ];
    #[derive(serde::Deserialize)]
    struct Listed {
        executions: Vec<BTreeMap<String, IgnoredAny>>,
    }
    let expected = [("halted", "halted"), ("not_judged", "judgment_needed")];
    let mut reads = Vec::new();
    for who in [owner, related, observer] {
        let content = read(who, topic).await.expect("member read");
        let json = serde_json::to_string(&content).expect("executions DTO");
        let listed: Listed = serde_json::from_str(&json).expect("execution list");
        assert_eq!(listed.executions.len(), 2, "{who}");
        for execution in &listed.executions {
            assert_eq!(
                execution
                    .keys()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>(),
                execution_keys,
                "{who}"
            );
        }
        for (execution, (state, effect)) in content.executions.iter().zip(expected) {
            let request =
                serde_json::to_string(&execution.judgment_request.expect("an open request"))
                    .expect("request DTO");
            assert_eq!(keys(&request), request_keys, "{who}");
            assert!(
                request.contains(&format!("\"effect\":\"{effect}\"")),
                "{who}: {request}"
            );
            assert_eq!(
                serde_json::to_string(&execution.state).expect("state DTO"),
                format!("\"{state}\""),
                "{who}"
            );
        }
        assert!(uuids(&json).is_subset(&[topic].into()), "{who}: {json}");
        assert!(!json.contains("SECRET_"), "{who}");
        assert!(!json.contains("outsider"), "{who}");
        reads.push(content);
    }
    let [owner_read, related_read, observer_read] =
        <[ExecutionsWire; 3]>::try_from(reads).unwrap_or_else(|_| panic!("three reads"));
    for (execution, (number, effect)) in observer_read.executions.iter().zip([
        (1, JudgmentRequestEffectWire::Halted),
        (2, JudgmentRequestEffectWire::JudgmentNeeded),
    ]) {
        assert_eq!(
            (execution.number, execution.version, execution.round),
            (number, 2, 2)
        );
        assert_eq!(execution.round_status, RoundStatusWire::NotStated);
        let request = execution.judgment_request.expect("an open request");
        assert_eq!(
            (
                request.reconsideration,
                request.official_version,
                request.effect,
                request.topic_version,
                request.reconsideration_open
            ),
            (1, 1, effect, now, true)
        );
        assert!(request.requested_at_micros > 0);
    }
    assert_eq!(
        observer_read.executions[0].state,
        ExecutionStateWire::Halted
    );
    assert!(observer_read.executions[0].treated_as_irreversible);
    assert_eq!(
        observer_read.executions[1].state,
        ExecutionStateWire::NotJudged
    );
    assert!(!observer_read.executions[1].treated_as_irreversible);
    for judge in [&owner_read, &related_read] {
        assert_eq!(
            judge.executions[0].allowed_judgments,
            [ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume]
        );
        assert!(!judge.executions[1].allowed_judgments.is_empty());
    }
    assert!(observer_read
        .executions
        .iter()
        .all(|execution| execution.allowed_judgments.is_empty()
            && !execution.viewer_may_record_progress));
    let normalized = shared(observer_read);
    assert_eq!(shared(owner_read), normalized);
    assert_eq!(shared(related_read), normalized);

    // Permission is judged before the halt: C, neither related nor the
    // assignee, gets the 5.3 permission refusal; B, related and the
    // assignee, gets the halt. Neither writes anything.
    let before = store.event_count();
    for (who, expected) in [(observer, NOT_RECORDER), (related, HALTED)] {
        for completes in [false, true] {
            let error = with_request_principal(
                Some(actor(who)),
                record_execution_progress(RecordExecutionProgressWire {
                    completes,
                    ..progress(topic, 1, 2)
                }),
            )
            .await
            .expect_err("halted execution refuses progress")
            .to_string();
            assert_eq!(error, refusal(expected), "{who}, completes {completes}");
            assert!(uuids(&error).is_empty(), "{error}");
        }
    }
    assert_eq!(store.event_count(), before);

    // Only the two required judges have an item for each request; C and D
    // have none.
    let mut judge_items = Vec::new();
    for who in [owner, related] {
        let list = attention(who, Some(topic)).await.expect("judge attention");
        let json = serde_json::to_string(&list).expect("attention DTO");
        assert!(uuids(&json).is_subset(&[topic].into()), "{who}: {json}");
        assert!(!json.contains("SECRET_"), "{who}");
        let items = execution_items(&list);
        assert_eq!(
            items.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            [HALTED_ITEM, NEEDED_ITEM].into(),
            "{who}"
        );
        for (reason, number) in [(HALTED_ITEM, 1), (NEEDED_ITEM, 2)] {
            let item = &items[reason];
            assert_eq!(item.category, AttentionCategoryWire::ChangesAffectingMe);
            assert_eq!(item.topic_id, topic);
            assert_eq!(
                item.action,
                format!("State your judgment on Execution {number}.")
            );
            assert!(item.impact.ends_with("Silence is not a judgment."));
            assert_eq!(item.links[0].label, "Open execution");
            assert_eq!(item.links[0].anchor, format!("execution-{number}"));
        }
        judge_items.push(items);
    }
    for (reason, number) in [(HALTED_ITEM, 1), (NEEDED_ITEM, 2)] {
        // The same request has the same stable key; each viewer's read and
        // delivery preferences are stored on their own notification stream.
        let (first, second) = (&judge_items[0][reason], &judge_items[1][reason]);
        assert_eq!(first.since_micros, second.since_micros);
        assert_eq!(
            first.since_micros,
            request_time(&store, topic, number).await
        );
        assert_eq!(first.item_key, second.item_key);
    }
    for list in [
        attention(observer, Some(topic))
            .await
            .expect("non-judge attention"),
        attention(observer, None).await.expect("non-judge overview"),
        attention(outsider, None).await.expect("outsider overview"),
    ] {
        assert!(execution_items(&list).is_empty());
        let json = serde_json::to_string(&list).expect("attention DTO");
        assert!(!json.contains("Execution 1"), "{json}");
        assert!(uuids(&json).is_subset(&[topic].into()), "{json}");
    }

    // The reversible execution continues: its assignee records progress.
    let continued = with_request_principal(
        Some(actor(owner)),
        record_execution_progress(progress(topic, 2, 2)),
    )
    .await
    .expect("reversible execution continues");
    assert_eq!((continued.number, continued.version), (2, 3));

    // A states Resume on the halted execution: A's item is gone, B's stays,
    // and the execution stays halted until B states the same judgment.
    let stated = with_request_principal(
        Some(actor(owner)),
        state_execution_judgment(resume(topic, 1, 2)),
    )
    .await
    .expect("owner states Resume");
    assert_eq!((stated.version, stated.held), (3, None));
    let owner_items = execution_items(&attention(owner, Some(topic)).await.expect("owner"));
    assert_eq!(
        owner_items.keys().map(String::as_str).collect::<Vec<_>>(),
        [NEEDED_ITEM]
    );
    let related_items = execution_items(&attention(related, Some(topic)).await.expect("related"));
    assert_eq!(related_items.len(), 2);
    assert_eq!(
        read(observer, topic).await.expect("read").executions[0].state,
        ExecutionStateWire::Halted
    );
    assert_eq!(
        with_request_principal(
            Some(actor(related)),
            record_execution_progress(progress(topic, 1, 3))
        )
        .await
        .expect_err("still halted")
        .to_string(),
        refusal(HALTED)
    );
}

/// The header time of execution `number`'s judgment request.
async fn request_time(store: &MemoryCommitPort, topic: Uuid, number: u64) -> i64 {
    let snapshot = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic");
    let registered: BTreeMap<Uuid, u64> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(event)) => {
                Some((event.execution_id, event.number))
            }
            _ => None,
        })
        .collect();
    snapshot
        .events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(request))
                if registered.get(&request.execution_id) == Some(&number) =>
            {
                Some(recorded.header.recorded_at)
            }
            _ => None,
        })
        .expect("a judgment request")
}
