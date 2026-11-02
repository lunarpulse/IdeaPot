// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped execution records: who may register, record progress and
//! state judgments, who may read them, and that the reads and results carry
//! no identifiers and differ between members only in their own permissions.
#![cfg(feature = "server")]

use ideapot_application::{
    execution_stream_id, handle_membership, handle_open_topic,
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
    DomainEvent, MembershipAction, MembershipRequest, OpenTopicRequest, Principal,
    WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    execution::{
        read_executions, read_executions_reflected, record_execution_progress, register_execution,
        state_execution_judgment,
    },
    official::officialize_decision,
    understanding::submit_understanding,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficializeDecisionWire},
    execution::*,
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

fn register(command_id: Uuid, topic_id: Uuid, assignee: &str) -> RegisterExecutionWire {
    RegisterExecutionWire {
        command_id,
        topic_id,
        official_version: 1,
        name: "Pilot rollout".into(),
        description: "Roll the pilot out to two teams".into(),
        assignee: assignee.into(),
        reversibility: ReversibilityWire::Unclassified,
    }
}

fn progress(topic_id: Uuid, version: u64) -> RecordExecutionProgressWire {
    RecordExecutionProgressWire {
        command_id: Uuid::now_v7(),
        topic_id,
        number: 1,
        version,
        note: "First team onboarded".into(),
        completes: false,
    }
}

fn stop(topic_id: Uuid, version: u64, reason: &str) -> StateExecutionJudgmentWire {
    StateExecutionJudgmentWire {
        command_id: Uuid::now_v7(),
        topic_id,
        number: 1,
        version,
        judgment: ExecutionJudgmentWire::Stop,
        reason: reason.into(),
        conditions: None,
        review_condition: "When the contract is signed".into(),
    }
}

async fn read(who: Uuid, topic: Uuid) -> Result<ExecutionsWire, dioxus::prelude::ServerFnError> {
    with_request_principal(Some(actor(who)), read_executions(topic.to_string())).await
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
async fn executions_are_recorded_by_related_members_and_read_alike_by_every_member() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related and D belongs to nothing.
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
            title: "Execution topic".into(),
            purpose: "Record the team's work on the decision".into(),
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
                    reason: "Decision participant".into(),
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
    let codec = ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32]);
    let not_found = refusal("not found");

    // Before the decision is official, a related member cannot register.
    let before_official = store.event_count();
    assert_eq!(
        with_request_principal(
            Some(actor(related)),
            register_execution(register(Uuid::now_v7(), topic, "junho"))
        )
        .await
        .expect_err("registration before officialization")
        .to_string(),
        refusal("Register executions after the decision is official.")
    );
    assert_eq!(store.event_count(), before_official);

    // Both related members align and agree, and B officializes version 1.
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
    with_request_principal(
        Some(actor(related)),
        officialize_decision(OfficializeDecisionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            topic_version: version,
            wording_version: 1,
        }),
    )
    .await
    .expect("officialize version 1");

    // Unauthenticated callers get the same `not found` from every function.
    assert_eq!(
        with_request_principal(None, read_executions(topic.to_string()))
            .await
            .expect_err("anonymous read")
            .to_string(),
        not_found
    );
    assert_eq!(
        with_request_principal(None, read_executions_reflected(topic.to_string(), None))
            .await
            .expect_err("anonymous reflected read")
            .to_string(),
        not_found
    );
    assert_eq!(
        with_request_principal(
            None,
            register_execution(register(Uuid::now_v7(), topic, "junho"))
        )
        .await
        .expect_err("anonymous registration")
        .to_string(),
        not_found
    );
    assert_eq!(
        with_request_principal(None, record_execution_progress(progress(topic, 1)))
            .await
            .expect_err("anonymous progress")
            .to_string(),
        not_found
    );
    assert_eq!(
        with_request_principal(None, state_execution_judgment(stop(topic, 1, "Unsigned")))
            .await
            .expect_err("anonymous judgment")
            .to_string(),
        not_found
    );

    // A person is required before anything is read or written.
    let before = store.event_count();
    let agent = Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: related.to_string(),
        },
    };
    assert_eq!(
        with_request_principal(
            Some(agent),
            register_execution(register(Uuid::now_v7(), topic, "junho"))
        )
        .await
        .expect_err("agent registration")
        .to_string(),
        refusal("Only a person can record executions.")
    );
    assert_eq!(store.event_count(), before);

    // The non-related member is refused registration without a write.
    assert_eq!(
        with_request_principal(
            Some(actor(observer)),
            register_execution(register(Uuid::now_v7(), topic, "junho"))
        )
        .await
        .expect_err("non-related registration")
        .to_string(),
        refusal("Only related members can register executions.")
    );
    assert_eq!(store.event_count(), before);

    // B registers execution 1 with B as assignee; the result is exactly the
    // number, the version, whether a judgment holds and an opaque cursor.
    let command_id = Uuid::now_v7();
    let registered = with_request_principal(
        Some(actor(related)),
        register_execution(register(command_id, topic, "jimin")),
    )
    .await
    .expect("related member registers");
    assert_eq!(store.event_count(), before + 1);
    let registered_json = serde_json::to_string(&registered).expect("result DTO");
    assert_eq!(
        keys(&registered_json),
        ["cursor", "held", "number", "version"]
    );
    assert_eq!((registered.number, registered.version), (1, 1));
    assert_eq!(registered.held, None);
    assert!(registered_json.contains("\"held\":null"));
    assert!(!registered.cursor.is_empty());
    assert!(!contains_uuid(&registered_json));
    let replayed = with_request_principal(
        Some(actor(related)),
        register_execution(register(command_id, topic, "jimin")),
    )
    .await
    .expect("same command replays its receipt");
    assert_eq!(
        serde_json::to_string(&replayed).expect("replayed DTO"),
        registered_json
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
        .filter(|event| matches!(event.event, DomainEvent::Execution(_)))
        .collect();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].header.stream_id, execution_stream_id(topic));

    // The non-related member is neither a recorder nor a judge, and nothing is written.
    let before = store.event_count();
    assert_eq!(
        with_request_principal(
            Some(actor(observer)),
            record_execution_progress(progress(topic, 1))
        )
        .await
        .expect_err("non-related progress")
        .to_string(),
        refusal("Only related members and the assignee can record progress.")
    );
    assert_eq!(
        with_request_principal(
            Some(actor(observer)),
            state_execution_judgment(stop(topic, 1, "Observer stops"))
        )
        .await
        .expect_err("non-related judgment")
        .to_string(),
        refusal("Only the topic owner and related members can state a judgment on an execution.")
    );
    assert_eq!(store.event_count(), before);

    // The assignee records progress; then both required judges stop the
    // execution and the second statement's commit records that it holds.
    let progressed = with_request_principal(
        Some(actor(related)),
        record_execution_progress(progress(topic, 1)),
    )
    .await
    .expect("assignee records progress");
    assert_eq!(
        (progressed.number, progressed.version, progressed.held),
        (1, 2, None)
    );
    let first = with_request_principal(
        Some(actor(owner)),
        state_execution_judgment(stop(topic, 2, "Vendor contract unsigned")),
    )
    .await
    .expect("owner states Stop");
    assert_eq!((first.version, first.held), (3, None));
    let held = with_request_principal(
        Some(actor(related)),
        state_execution_judgment(stop(topic, 3, "Legal review pending")),
    )
    .await
    .expect("related member states Stop");
    assert_eq!(held.held, Some(ExecutionJudgmentWire::Stop));
    assert_eq!(held.version, 5);
    assert_eq!(store.event_count(), before + 4);
    assert_eq!(
        with_request_principal(
            Some(actor(related)),
            record_execution_progress(progress(topic, 5))
        )
            .await
            .expect_err("progress while stopped")
            .to_string(),
        refusal("This execution is stopped. Progress and completion are recorded again only after every required judge states Resume.")
    );
    assert_eq!(store.event_count(), before + 4);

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
    let missing = Uuid::now_v7();
    let before = store.event_count();
    let mut outsider_answers = Vec::new();
    for target in [topic, missing] {
        let mut answers = Vec::new();
        answers.push(
            read(outsider, target)
                .await
                .expect_err("outsider read")
                .to_string(),
        );
        answers.push(
            with_request_principal(
                Some(actor(outsider)),
                read_executions_reflected(target.to_string(), Some(future.clone())),
            )
            .await
            .expect_err("outsider reflected read")
            .to_string(),
        );
        answers.push(
            with_request_principal(
                Some(actor(outsider)),
                register_execution(register(Uuid::now_v7(), target, "junho")),
            )
            .await
            .expect_err("outsider registration")
            .to_string(),
        );
        answers.push(
            with_request_principal(
                Some(actor(outsider)),
                record_execution_progress(progress(target, 5)),
            )
            .await
            .expect_err("outsider progress")
            .to_string(),
        );
        answers.push(
            with_request_principal(
                Some(actor(outsider)),
                state_execution_judgment(stop(target, 5, "Outsider stops")),
            )
            .await
            .expect_err("outsider judgment")
            .to_string(),
        );
        assert_eq!(store.event_count(), before);
        outsider_answers.push(answers);
    }
    assert_eq!(outsider_answers[0], outsider_answers[1]);
    assert_eq!(outsider_answers[0], vec![not_found.clone(); 5]);
    assert_eq!(
        with_request_principal(
            Some(actor(outsider)),
            read_executions_reflected("malformed-topic-id".into(), None)
        )
        .await
        .expect_err("malformed id")
        .to_string(),
        not_found
    );

    // Every current member reads the same executions, judges and reasons by
    // handle; only the read time and the viewer's own permissions differ.
    let read_keys = [
        "assignable",
        "current_official_version",
        "executions",
        "read_at_micros",
        "schema_version",
        "topic_version",
        "viewer_may_register",
    ];
    let execution_keys = [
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
    ];
    #[derive(serde::Deserialize)]
    struct Listed {
        executions: Vec<BTreeMap<String, IgnoredAny>>,
    }
    let mut reads = Vec::new();
    for who in [owner, related, observer] {
        let content = read(who, topic).await.expect("member read");
        let json = serde_json::to_string(&content).expect("executions DTO");
        assert_eq!(keys(&json), read_keys, "{who}");
        let listed: Listed = serde_json::from_str(&json).expect("execution list");
        assert_eq!(listed.executions.len(), 1, "{who}");
        assert_eq!(
            listed.executions[0].keys().collect::<Vec<_>>(),
            execution_keys,
            "{who}"
        );
        assert!(json.contains("\"pending_reason\":null"), "{who}");
        assert!(!contains_uuid(&json), "{who}: {json}");
        assert!(!json.contains("SECRET_"), "{who}");
        assert!(!json.contains("outsider"), "{who}");
        reads.push(content);
    }
    let [owner_read, related_read, observer_read] =
        <[ExecutionsWire; 3]>::try_from(reads).unwrap_or_else(|_| panic!("three reads"));
    for related_member in [&owner_read, &related_read] {
        assert!(related_member.viewer_may_register);
        assert_eq!(related_member.assignable, ["jimin", "junho"]);
        let execution = &related_member.executions[0];
        assert!(execution.viewer_may_record_progress);
        assert_eq!(execution.allowed_judgments.len(), 2);
        assert!(execution
            .allowed_judgments
            .contains(&ExecutionJudgmentWire::Stop));
        assert!(execution
            .allowed_judgments
            .contains(&ExecutionJudgmentWire::Resume));
    }
    assert!(!observer_read.viewer_may_register);
    assert!(observer_read.assignable.is_empty());
    assert!(!observer_read.executions[0].viewer_may_record_progress);
    assert!(observer_read.executions[0].allowed_judgments.is_empty());
    assert_eq!(observer_read.schema_version, 1);
    assert_eq!(observer_read.current_official_version, Some(1));
    let execution = &observer_read.executions[0];
    assert_eq!(
        (
            execution.number,
            execution.version,
            execution.official_version
        ),
        (1, 5, 1)
    );
    assert_eq!(
        (execution.name.as_str(), execution.description.as_str()),
        ("Pilot rollout", "Roll the pilot out to two teams")
    );
    assert_eq!(
        (
            execution.assignee.as_str(),
            execution.registered_by.as_str()
        ),
        ("jimin", "jimin")
    );
    assert_eq!(execution.reversibility, ReversibilityWire::Unclassified);
    assert!(execution.treated_as_irreversible);
    assert_eq!(execution.state, ExecutionStateWire::Stopped);
    assert!(!execution.completed);
    assert_eq!(execution.progress.len(), 1);
    assert_eq!(execution.progress[0].recorded_by, "jimin");
    assert_eq!(execution.round, 2);
    assert_eq!(execution.round_status, RoundStatusWire::NotStated);
    assert_eq!(
        execution
            .judges
            .iter()
            .map(|judge| (judge.handle.as_str(), judge.owner, judge.related))
            .collect::<Vec<_>>(),
        [("junho", true, true), ("jimin", false, true)]
    );
    assert_eq!(execution.held.len(), 1);
    assert_eq!(execution.held[0].round, 1);
    assert_eq!(execution.held[0].judgment, ExecutionJudgmentWire::Stop);
    let mut held_by: Vec<_> = execution.held[0]
        .statements
        .iter()
        .map(|statement| (statement.judge.as_str(), statement.reason.as_str()))
        .collect();
    held_by.sort_unstable();
    assert_eq!(
        held_by,
        [
            ("jimin", "Legal review pending"),
            ("junho", "Vendor contract unsigned")
        ]
    );
    let normalized = shared(observer_read.clone());
    assert_eq!(shared(owner_read), normalized);
    assert_eq!(shared(related_read), normalized);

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
        read_executions_reflected(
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
    assert_eq!(shared(value), normalized);

    // Once B is removed, B's retry of the successful registration is not
    // replayed, B reads nothing, and the records name B as a former member.
    membership.apply(related, MembershipAction::Remove).await;
    let before = store.event_count();
    assert_eq!(
        with_request_principal(
            Some(actor(related)),
            register_execution(register(command_id, topic, "jimin"))
        )
        .await
        .expect_err("removed member's retry")
        .to_string(),
        not_found
    );
    assert_eq!(
        read(related, topic)
            .await
            .expect_err("removed member's read")
            .to_string(),
        not_found
    );
    assert_eq!(store.event_count(), before);
    let after = read(owner, topic).await.expect("owner read after removal");
    let json = serde_json::to_string(&after).expect("executions DTO");
    assert!(!contains_uuid(&json), "{json}");
    assert!(!json.contains("jimin"), "{json}");
    let execution = &after.executions[0];
    assert_eq!(execution.assignee, "a former member");
    assert_eq!(execution.registered_by, "a former member");
    assert_eq!(execution.progress[0].recorded_by, "a former member");
    assert_eq!(
        execution
            .judges
            .iter()
            .map(|judge| judge.handle.as_str())
            .collect::<Vec<_>>(),
        ["junho"]
    );
    assert_eq!(execution.state, ExecutionStateWire::Stopped);
    assert!(execution.held[0]
        .statements
        .iter()
        .any(|statement| statement.judge == "a former member"));
    assert!(after.viewer_may_register);
    assert_eq!(after.assignable, ["junho"]);
}
