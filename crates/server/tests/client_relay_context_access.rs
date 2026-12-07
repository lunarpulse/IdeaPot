// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-11 answers that mark what the client's words change: any
//! current member may mark, the marked answer advances the topic and opens
//! reconsideration in one commit, foreign, wrong-kind and random targets are
//! refused alike, outsiders cannot tell a topic from a missing one, and every
//! member reads the same S-11 and S-09 apart from their own fields.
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
    client_relay::{pose_client_question, read_client_relay, record_client_answer},
    execution::register_execution,
    impact::read_impact_review,
    official::officialize_decision,
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficializeDecisionWire},
    execution::{ExecutionStateWire, RegisterExecutionWire, ReversibilityWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    ClientChannelWire, ClientContextMarkWire, ClientContextTargetKindWire, ClientContextTargetWire,
    ClientRelayResultWire, ClientRelayWire, ClientStatementKindWire, ImpactCauseKindWire,
    ImpactClaimRoleWire, ImpactReconsiderationWire, ImpactReviewWire, PoseClientQuestionWire,
    RecordClientAnswerWire,
};
use std::{collections::BTreeSet, sync::Arc};

const NOW: i64 = 1_762_214_400_000_000;
const DAY: i64 = 86_400_000_000;
const QUESTION: &str = "Which pilot boundary should the team confirm?";
const QUOTE: &str = "The pilot now covers the south region, not the north.";
const SPEAKER: &str = "Ms. Han, client PM";
const CLAIM_A: &str = "The pilot covers the north region";
const CLAIM_B: &str = "The pilot lasts two weeks";
const FOREIGN_CLAIM: &str = "Foreign pilot claim";
const INVARIANT: &str = "Never touch production data";
const WORDING: &str = "Run a bounded pilot";
const NO_SUCH_TARGET: &str =
    "Choose what the client's words change from this topic's claims, invariants and decision.";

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

/// The claims that currently interpret a client statement (epic 6 entry 4):
/// S-11 may carry their ids next to the context candidates.
fn cited_claims(read: &ClientRelayWire) -> BTreeSet<Uuid> {
    read.questions
        .iter()
        .flat_map(|question| &question.answers)
        .flat_map(|answer| &answer.interpretations)
        .chain(
            read.opinions
                .iter()
                .flat_map(|opinion| &opinion.interpretations),
        )
        .map(|interpretation| interpretation.claim_id)
        .collect()
}

/// The S-09 read without its clock and the viewer's own check and
/// permissions (the 5.7 viewer fields): what every member must read alike.
fn shared_impact(mut read: ImpactReviewWire) -> String {
    read.read_at_micros = 0;
    for change in &mut read.changes {
        change.my_understanding = None;
    }
    for reconsideration in &mut read.reconsiderations {
        reconsideration.viewer_may_confirm = false;
        reconsideration.viewer_confirmed = false;
    }
    read.scope.viewer_may_raise = false;
    read.scope.viewer_open_objection = None;
    for objection in &mut read.scope.objections {
        objection.viewer_may_judge = false;
    }
    serde_json::to_string(&read).expect("impact DTO")
}

fn answer_request(topic_id: Uuid, changes: Vec<ClientContextMarkWire>) -> RecordClientAnswerWire {
    RecordClientAnswerWire {
        command_id: Uuid::now_v7(),
        topic_id,
        question: 1,
        quote: QUOTE.into(),
        speaker: SPEAKER.into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: NOW - DAY,
        changes,
    }
}

fn claim_mark(claim_id: Uuid, version: u64) -> ClientContextMarkWire {
    ClientContextMarkWire::Claim { claim_id, version }
}

fn target(kind: ClientContextTargetKindWire, text: &str) -> ClientContextTargetWire {
    ClientContextTargetWire {
        kind,
        version: 1,
        text: text.into(),
    }
}

async fn answer(
    who: Option<Uuid>,
    request: RecordClientAnswerWire,
) -> Result<ClientRelayResultWire, String> {
    with_request_principal(who.map(actor), record_client_answer(request))
        .await
        .map_err(|error| error.to_string())
}

async fn relay(who: Uuid, topic: Uuid) -> ClientRelayWire {
    with_request_principal(Some(actor(who)), read_client_relay(topic.to_string()))
        .await
        .expect("client relay read")
}

async fn impact(who: Uuid, topic: Uuid) -> ImpactReviewWire {
    with_request_principal(Some(actor(who)), read_impact_review(topic.to_string()))
        .await
        .expect("impact review")
}

async fn version(who: Uuid, topic: Uuid) -> u64 {
    with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string()))
        .await
        .expect("agreement view")
        .topic_version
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

fn claim(body: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: "Uncertainty".into(),
        evidence: Vec::new(),
        condition: None,
        scope: None,
        review_result: None,
        interprets: Vec::new(),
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
async fn marked_client_answers_are_member_recorded_refused_alike_and_read_alike() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related (the recorder) and E is a member of another topic only.
    let owner = Uuid::from_u128(80);
    let related = Uuid::from_u128(81);
    let consultant = Uuid::from_u128(83);
    let outsider = Uuid::from_u128(84);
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
    for title in ["Client context topic", "Other topic"] {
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
    for member in [consultant, outsider] {
        membership
            .apply(other, member, MembershipAction::Admit)
            .await;
    }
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

    // Two claims and an invariant here, a claim C knows in the other topic.
    let claim_a = workbench(owner, topic, claim(CLAIM_A)).await;
    let claim_b = workbench(related, topic, claim(CLAIM_B)).await;
    let invariant = workbench(
        owner,
        topic,
        WorkbenchActionWire::ProposeInvariant {
            statement: INVARIANT.into(),
            source: "Security policy".into(),
            applicability: "Every pilot".into(),
        },
    )
    .await;
    let foreign = workbench(owner, other, claim(FOREIGN_CLAIM)).await;

    // Both related members check their understanding and agree; B
    // officializes version 1 and registers an irreversible execution.
    let key_question = understanding(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which region does the pilot cover?".into(),
        },
    )
    .await;
    let t0 = version(owner, topic).await;
    for who in [owner, related] {
        understanding(
            who,
            topic,
            UnderstandingActionWire::RecordAlignment {
                topic_version: t0,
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
            topic_version: t0,
            wording: WORDING.into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises: Vec::new(),
        },
    )
    .await;
    for (who, audience) in [(owner, "Holder"), (related, "RelatedMembers")] {
        agreement(
            who,
            topic,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: t0,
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
            topic_version: t0,
            wording_version: 1,
        }),
    )
    .await
    .expect("officialize");
    with_request_principal(
        Some(actor(related)),
        register_execution(RegisterExecutionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            official_version: 1,
            name: "Pilot rollout".into(),
            description: "Roll the pilot out to the north region".into(),
            assignee: "jimin".into(),
            reversibility: ReversibilityWire::Irreversible,
        }),
    )
    .await
    .expect("register execution");
    assert_eq!(version(owner, topic).await, t0);
    let posed = with_request_principal(
        Some(actor(consultant)),
        pose_client_question(PoseClientQuestionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            question: QUESTION.into(),
        }),
    )
    .await
    .expect("non-related member poses");
    assert_eq!(posed.question, 1);
    assert!(impact(owner, topic).await.changes.is_empty());

    let marks = vec![
        claim_mark(claim_a, 1),
        ClientContextMarkWire::Decision { wording_version: 1 },
    ];

    // A non-member's marked answer cannot tell this topic from a random one,
    // and an unauthenticated caller learns nothing either.
    let before = store.event_count();
    assert_eq!(
        answer(None, answer_request(topic, marks.clone())).await,
        Err(not_found.clone())
    );
    let mut outsider_answers = Vec::new();
    for target_topic in [topic, Uuid::now_v7()] {
        outsider_answers
            .push(answer(Some(outsider), answer_request(target_topic, marks.clone())).await);
    }
    assert_eq!(outsider_answers[0], outsider_answers[1]);
    assert_eq!(outsider_answers[0], Err(not_found.clone()));

    // Another topic's claim, a claim id that names an invariant, an invariant
    // id that names a claim, version 0 and a random id are refused alike.
    let random = answer(
        Some(consultant),
        answer_request(topic, vec![claim_mark(Uuid::now_v7(), 1)]),
    )
    .await;
    assert_eq!(random, Err(refusal(NO_SUCH_TARGET)));
    for changes in [
        vec![claim_mark(foreign, 1)],
        vec![claim_mark(invariant, 1)],
        vec![ClientContextMarkWire::Invariant {
            invariant_id: claim_a,
            version: 1,
        }],
        vec![claim_mark(claim_a, 0)],
    ] {
        let refused = answer(Some(consultant), answer_request(topic, changes.clone())).await;
        assert_eq!(refused, random, "{changes:?}");
        let text = refused.unwrap_err();
        for id in [foreign, invariant, claim_a] {
            assert!(!text.contains(&id.to_string()), "{text}");
        }
    }
    assert_eq!(
        answer(
            Some(consultant),
            answer_request(topic, vec![claim_mark(claim_a, 1); 9])
        )
        .await,
        Err(refusal("Mark at most 8 records the client's words change."))
    );
    assert_eq!(
        answer(
            Some(consultant),
            answer_request(topic, vec![claim_mark(claim_a, 1), claim_mark(claim_a, 1)])
        )
        .await,
        Err(refusal(
            "Mark each claim, invariant or the decision only once."
        ))
    );
    assert_eq!(store.event_count(), before, "every refusal writes nothing");
    assert_eq!(version(owner, topic).await, t0);

    // C marks claim A and the decision: the topic advances once and the
    // result carries the new topic version and no identifier.
    let request = answer_request(topic, marks);
    let recorded = answer(Some(consultant), request.clone())
        .await
        .expect("non-related member records a marked answer");
    let t = t0 + 1;
    assert_eq!(
        keys_of(&recorded),
        ["context_topic_version", "cursor", "question", "statement"]
    );
    assert_eq!(
        (
            recorded.question,
            recorded.statement,
            recorded.context_topic_version
        ),
        (1, Some(1), Some(t))
    );
    assert!(!contains_uuid(&serde_json::to_string(&recorded).unwrap()));
    assert_eq!(version(owner, topic).await, t);
    let committed = store.event_count();
    assert_eq!(
        answer(Some(consultant), request.clone()).await,
        Ok(recorded.clone()),
        "the retry replays the first receipt"
    );
    let mut changed = request.clone();
    changed.changes.push(ClientContextMarkWire::Invariant {
        invariant_id: invariant,
        version: 1,
    });
    assert_eq!(
        answer(Some(consultant), changed).await,
        Err(refusal(
            "Context changed since you loaded it; reload to compare"
        )),
        "the same command with other marks is a conflict"
    );
    assert_eq!(store.event_count(), committed);
    assert_eq!(version(owner, topic).await, t, "the topic advanced once");

    // Every member reads the same S-11: the candidates and the marked
    // targets, whose only identifiers are the candidate claim and invariant
    // ids every member already reads on S-02 (and the ids of claims that
    // interpret a statement, none here).
    let allowed_candidate_ids: BTreeSet<Uuid> = [claim_a, claim_b, invariant].into();
    let mut reads = Vec::new();
    for who in [owner, related, consultant] {
        let value = relay(who, topic).await;
        assert_eq!(
            keys_of(&value),
            [
                "context_targets",
                "official",
                "questions",
                "read_at_micros",
                "schema_version",
                "topic_version"
            ],
            "reader {who}"
        );
        assert_eq!(value.topic_version, t);
        let candidates = &value.context_targets;
        assert_eq!(
            keys_of(candidates),
            ["claims", "decision", "invariants"],
            "reader {who}"
        );
        assert_eq!(
            candidates
                .claims
                .iter()
                .map(|claim| (
                    claim.claim_id,
                    claim.version,
                    claim.text.as_str(),
                    claim.state.as_str()
                ))
                .collect::<Vec<_>>(),
            [
                (claim_a, 1, CLAIM_A, "Uncertainty"),
                (claim_b, 1, CLAIM_B, "Uncertainty"),
            ],
            "reader {who}"
        );
        assert_eq!(
            candidates
                .invariants
                .iter()
                .map(|candidate| (
                    candidate.invariant_id,
                    candidate.version,
                    candidate.text.as_str()
                ))
                .collect::<Vec<_>>(),
            [(invariant, 1, INVARIANT)],
            "reader {who}"
        );
        let decision = candidates.decision.as_ref().expect("decision candidate");
        assert_eq!(
            (decision.wording_version, decision.text.as_str()),
            (1, WORDING)
        );
        let [question] = value.questions.as_slice() else {
            panic!("reader {who}: one question");
        };
        let [marked] = question.answers.as_slice() else {
            panic!("reader {who}: one answer");
        };
        assert_eq!(
            keys_of(marked),
            [
                "channel",
                "context_change",
                "quote",
                "recorded_at_micros",
                "recorder",
                "source_time_micros",
                "speaker",
                "statement",
                "topic_version"
            ],
            "reader {who}"
        );
        assert_eq!(marked.recorder, "consultant");
        assert_eq!(marked.topic_version, t0);
        let change = marked.context_change.as_ref().expect("marked answer");
        assert_eq!(keys_of(change), ["targets", "topic_version"]);
        assert_eq!(change.topic_version, t);
        assert_eq!(
            change.targets,
            [
                target(ClientContextTargetKindWire::Claim, CLAIM_A),
                target(ClientContextTargetKindWire::Decision, WORDING),
            ]
        );
        assert_eq!(keys_of(&change.targets[0]), ["kind", "text", "version"]);
        let allowed: BTreeSet<Uuid> = allowed_candidate_ids
            .union(&cited_claims(&value))
            .copied()
            .collect();
        let json = shared_relay(value);
        let found = uuids(&json);
        assert_eq!(found, allowed, "reader {who}: {json}");
        for id in [owner, related, consultant, outsider, topic, other, foreign] {
            assert!(!json.contains(&id.to_string()), "reader {who}");
        }
        assert!(!json.contains(FOREIGN_CLAIM), "reader {who}");
        reads.push(json);
    }
    for value in &reads[1..] {
        assert_eq!(value, &reads[0]);
    }

    // Every member reads the same S-09 row apart from their own fields: the
    // client statement cause, the marked claim only, the reconsideration it
    // opened and the halted execution.
    let mut reviews = Vec::new();
    for who in [owner, related, consultant] {
        let review = impact(who, topic).await;
        assert_eq!(review.topic_version, t, "reader {who}");
        let [change] = review.changes.as_slice() else {
            panic!("reader {who}: one change");
        };
        assert!(
            keys_of(change).contains(&"client_statement".to_owned()),
            "reader {who}"
        );
        assert!(
            !keys_of(change).contains(&"scope_objection".to_owned()),
            "reader {who}"
        );
        assert_eq!(change.topic_version, t);
        assert_eq!(change.kinds, [ImpactCauseKindWire::ClientStatementRecorded]);
        assert_eq!(
            change.causes,
            ["Client statement 1 (an answer to question 1) changes the existing context."]
        );
        assert_eq!((&change.reason, &change.changed_by), (&None, &None));
        assert_eq!(change.material_id, None);
        assert_eq!(
            change
                .claims
                .iter()
                .map(|claim| (claim.claim_id, claim.role))
                .collect::<Vec<_>>(),
            [(claim_a, ImpactClaimRoleWire::ChangedByClientStatement)],
            "reader {who}: only the marked claim"
        );
        let statement = change.client_statement.as_ref().expect("client statement");
        assert_eq!(
            keys_of(statement),
            [
                "channel",
                "kind",
                "question",
                "quote",
                "recorded_at_micros",
                "recorder",
                "source_time_micros",
                "speaker",
                "statement",
                "targets",
                "topic_version"
            ]
        );
        assert_eq!(
            (statement.statement, statement.question, statement.kind),
            (1, Some(1), ClientStatementKindWire::Answer)
        );
        assert_eq!(
            (statement.quote.as_str(), statement.speaker.as_str()),
            (QUOTE, SPEAKER)
        );
        assert_eq!(statement.channel, ClientChannelWire::Meeting);
        assert_eq!(statement.source_time_micros, NOW - DAY);
        assert_eq!(statement.recorder, "consultant");
        assert_eq!(statement.topic_version, t0);
        assert_eq!(
            statement.targets,
            [
                target(ClientContextTargetKindWire::Claim, CLAIM_A),
                target(ClientContextTargetKindWire::Decision, WORDING),
            ]
        );
        assert!(
            !change.decision.as_ref().expect("decision").determined,
            "reader {who}"
        );
        let official = change.official.expect("official");
        assert_eq!(
            official.reconsideration,
            Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: true,
            }),
            "reader {who}"
        );
        assert_eq!(change.executions.len(), 1);
        assert_eq!(change.executions[0].state, ExecutionStateWire::Halted);
        let json = serde_json::to_string(&review).expect("impact DTO");
        let found = uuids(&json);
        assert!(
            found.is_subset(&[claim_a, claim_b].into()),
            "reader {who}: {json}"
        );
        assert!(found.contains(&claim_a));
        for id in [
            owner, related, consultant, outsider, topic, other, foreign, invariant,
        ] {
            assert!(!json.contains(&id.to_string()), "reader {who}");
        }
        assert!(!json.contains("SECRET_"), "reader {who}: {json}");
        reviews.push(shared_impact(review));
    }
    for value in &reviews[1..] {
        assert_eq!(value, &reviews[0]);
    }

    // An unmarked second answer keeps the entry 1 result keys and changes
    // neither the topic version nor S-09.
    let unmarked = answer(Some(consultant), answer_request(topic, Vec::new()))
        .await
        .expect("unmarked answer");
    assert_eq!(keys_of(&unmarked), ["cursor", "question", "statement"]);
    assert_eq!(
        (
            unmarked.question,
            unmarked.statement,
            unmarked.context_topic_version
        ),
        (1, Some(2), None)
    );
    assert_eq!(version(owner, topic).await, t);
    let review = impact(related, topic).await;
    assert_eq!(review.changes.len(), 1);
    let value = relay(related, topic).await;
    let answers = &value.questions[0].answers;
    assert_eq!(
        answers
            .iter()
            .map(|recorded| (recorded.statement, recorded.context_change.is_some()))
            .collect::<Vec<_>>(),
        [(1, true), (2, false)]
    );
    assert!(!keys_of(&answers[1]).contains(&"context_change".to_owned()));

    // The other topic is untouched.
    assert!(relay(consultant, other).await.questions.is_empty());
    assert!(impact(outsider, other).await.changes.is_empty());
}
