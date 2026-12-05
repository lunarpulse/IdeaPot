// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Model-call admission under the approval-only topic guard.

use super::*;
use ideapot_domain::ai_session::{AdmittedModelCall, AiSessionEvent, ModelCallKind};

const LIMIT: u32 = 5;

fn with_events(mut candidate: CommitBatch, events: Vec<DomainEvent>) -> CommitBatch {
    assert_eq!(candidate.events.len(), events.len());
    for (recorded, event) in candidate.events.iter_mut().zip(events) {
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
    candidate.content_writes.clear();
    candidate
}

fn approval(owner: Uuid, topic: Uuid) -> DomainEvent {
    DomainEvent::DataProcessingApproved(crate::DataProcessingApproved {
        provider: "fixture".into(),
        model_id: "fixture".into(),
        purpose: "private-question".into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: owner,
        approved_topic_ids: vec![topic],
    })
}

/// A prepared admission built from an already observed approval: one
/// `ModelCallAdmitted` debit on the session stream guarded by that approval
/// position only. Approvals committed on any other stream after the observed
/// position conflict; unrelated commands do not. A conflict leaves no debit,
/// event or receipt; a retry that observed the newer approval, a replay and a
/// success report the exact remaining budget and ledger position on every
/// backend. The historical debit stays counted.
pub(super) async fn model_admission_guard(
    h: &impl PersistenceHarness,
    owner: Uuid,
    transcript: &mut String,
) {
    let session = Uuid::from_u128(0x7D000);
    let topic = Uuid::from_u128(0x7D001);
    let approval_a_stream = Uuid::from_u128(0x7D002);
    let approval_b_stream = Uuid::from_u128(0x7D003);
    let unrelated_stream = Uuid::from_u128(0x7D004);

    let admission = |identity: u128, used: u32, guard_position: LedgerPosition| {
        let admitted = AdmittedModelCall {
            session_id: session,
            call_id: fixture_uuid(identity + 5000),
            command_id: fixture_uuid(identity),
            kind: ModelCallKind::AutomaticQuestions,
            run_id: None,
            used,
        };
        let mut candidate = with_events(
            batch(owner, identity, &[(session, 2, 1)]),
            vec![DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(
                admitted,
            ))],
        );
        candidate.topic_guard = Some(TopicSnapshotGuard::approval_only(topic, guard_position));
        candidate.idempotency.result_bytes = serde_json::to_vec(&admitted).unwrap();
        candidate
    };

    for scenario in ["unrelated_command", "newer_approval"] {
        let p = h.fresh().await;
        let seeded = with_events(
            batch(owner, 0x7D10, &[(session, 0, 2)]),
            vec![
                DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                    session_id: session,
                    topic_id: topic,
                    owner_id: owner,
                    title: ContentRef {
                        content_id: Uuid::from_u128(0x7D005),
                        version: 1,
                    },
                    purpose: ContentRef {
                        content_id: Uuid::from_u128(0x7D005),
                        version: 1,
                    },
                    question_limit: LIMIT,
                }),
                // Historical legacy debit: still counted, never rewritten.
                DomainEvent::AiSession(AiSessionEvent::QuestionBudgetDebited {
                    session_id: session,
                    used: 1,
                }),
            ],
        );
        p.commit.commit(seeded).await.expect(scenario);
        let observed = p
            .commit
            .commit(with_events(
                batch(owner, 0x7D11, &[(approval_a_stream, 0, 1)]),
                vec![approval(owner, topic)],
            ))
            .await
            .expect(scenario)
            .sequence_numbers[0];
        // Prepared after observing approval A, before anything below.
        let prepared = admission(0x7D20, 2, observed);

        if scenario == "unrelated_command" {
            p.commit
                .commit(batch(owner, 0x7D12, &[(unrelated_stream, 0, 1)]))
                .await
                .expect(scenario);
        } else {
            p.commit
                .commit(with_events(
                    batch(owner, 0x7D13, &[(approval_b_stream, 0, 1)]),
                    vec![approval(owner, topic)],
                ))
                .await
                .expect(scenario);
        }
        let before = replay(&p, scenario).await;
        let session_events_before = p.reader.load_events(session).await.unwrap();
        assert_eq!(session_events_before.len(), 2, "{scenario}");
        let facts = p.sessions.session_facts(session).await.unwrap().unwrap();
        assert_eq!((facts.0.questions_used, facts.1), (1, 2), "{scenario}");

        let result = p.commit.commit(prepared.clone()).await;
        if scenario == "unrelated_command" {
            let receipt = result.expect(scenario);
            assert_eq!(
                receipt.sequence_numbers,
                vec![LedgerPosition(before.watermark.0 + 1)],
                "{scenario}: ledger position"
            );
            assert_eq!(receipt.result_bytes, prepared.idempotency.result_bytes);
            let facts = p.sessions.session_facts(session).await.unwrap().unwrap();
            assert_eq!(
                (
                    facts.0.questions_used,
                    LIMIT - facts.0.questions_used,
                    facts.1
                ),
                (2, 3, 3),
                "{scenario}: exact remaining"
            );
            // Replay returns the stored receipt and writes nothing.
            assert_eq!(
                p.commit.commit(prepared.clone()).await,
                Ok(receipt.clone()),
                "{scenario}: replay receipt"
            );
            assert_eq!(
                p.commit
                    .lookup_idempotent(
                        &prepared.idempotency.key,
                        prepared.idempotency.request_digest
                    )
                    .await
                    .unwrap(),
                Some(receipt),
                "{scenario}: stored receipt"
            );
            let after = replay(&p, scenario).await;
            assert_eq!(after.events.len(), before.events.len() + 1, "{scenario}");
            assert_eq!(after.watermark.0, before.watermark.0 + 1, "{scenario}");
            let facts = p.sessions.session_facts(session).await.unwrap().unwrap();
            assert_eq!(
                (facts.0.questions_used, facts.1),
                (2, 3),
                "{scenario}: replay debit"
            );
        } else {
            assert_eq!(result, Err(PortError::Conflict), "{scenario}");
            let after = replay(&p, scenario).await;
            assert_eq!(after.events, before.events, "{scenario}: atomic ledger");
            assert_eq!(after.watermark, before.watermark, "{scenario}: watermark");
            assert_eq!(
                p.reader.load_events(session).await.unwrap(),
                session_events_before,
                "{scenario}: no debit event"
            );
            let facts = p.sessions.session_facts(session).await.unwrap().unwrap();
            assert_eq!(
                (
                    facts.0.questions_used,
                    LIMIT - facts.0.questions_used,
                    facts.1
                ),
                (1, 4, 2),
                "{scenario}: no debit"
            );
            assert!(
                p.commit
                    .lookup_idempotent(
                        &prepared.idempotency.key,
                        prepared.idempotency.request_digest
                    )
                    .await
                    .unwrap()
                    .is_none(),
                "{scenario}: no receipt"
            );
            // A retry that observed approval B (the newest) is admitted.
            let observed_b = LedgerPosition(before.watermark.0);
            let retry = admission(0x7D21, 2, observed_b);
            let receipt = p.commit.commit(retry.clone()).await.expect(scenario);
            assert_eq!(
                receipt.sequence_numbers,
                vec![LedgerPosition(before.watermark.0 + 1)],
                "{scenario}: retry position"
            );
            let facts = p.sessions.session_facts(session).await.unwrap().unwrap();
            assert_eq!(
                (
                    facts.0.questions_used,
                    LIMIT - facts.0.questions_used,
                    facts.1
                ),
                (2, 3, 3),
                "{scenario}: retry remaining"
            );
            assert_eq!(
                p.commit.commit(retry).await,
                Ok(receipt),
                "{scenario}: retry replay"
            );
            let facts = p.sessions.session_facts(session).await.unwrap().unwrap();
            assert_eq!(facts.0.questions_used, 2, "{scenario}: retry replay debit");
        }
        replay(&p, scenario).await.validate_gap_free().unwrap();
        transcript.push_str(&format!(
            "model_admission_guard_{scenario}: {} gap_free\n",
            if scenario == "unrelated_command" {
                "admitted remaining=3 replay_stable"
            } else {
                "conflict atomic retry_admitted remaining=3"
            },
        ));
    }
    automatic_run_read(h, owner, transcript).await;
}

/// The last-slot automatic run: admission and `Started` commit together, the
/// private output, its evidence, call link, proposal and `Exhausted` end commit
/// together, and a later human answer clears the pending question. The owner
/// read shows the run overlay; ordinary turns never carry the output, and the
/// run never changes the debit.
async fn automatic_run_read(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    use ideapot_domain::ai_session::AUTOMATIC_QUESTION_PURPOSE;
    use ideapot_domain::automatic_questions::{
        AutomaticAnswer, AutomaticRunEnd, AutomaticRunEvent, AutomaticRunStatus,
    };

    let scenario = "automatic_run_read";
    let p = h.fresh().await;
    let session = Uuid::from_u128(0x7E000);
    let topic = Uuid::from_u128(0x7E001);
    let run_id = Uuid::from_u128(0x7E002);
    let question_id = Uuid::from_u128(0x7E003);
    let reference = |id: u128| ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    };
    let (question_ref, reason_ref, answer_ref) =
        (reference(0x7E010), reference(0x7E011), reference(0x7E012));
    let write = |reference: &ContentRef, body: &str| ContentWrite {
        reference: reference.clone(),
        body: body.into(),
    };
    let ai = |event| DomainEvent::AiSession(event);
    let run = |event| DomainEvent::AiSession(AiSessionEvent::AutomaticRun(event));

    let opened = with_events(
        batch(owner, 0x7E20, &[(topic, 0, 1)]),
        vec![DomainEvent::TopicOpened(crate::decide_open_topic(
            crate::OpenTopic {
                topic_id: topic,
                owner_id: owner,
                title: reference(0x7E013),
                purpose: reference(0x7E013),
            },
        ))],
    );
    let mut opened = opened;
    opened.content_writes = vec![write(&reference(0x7E013), "Topic")];
    p.commit.commit(opened).await.expect(scenario);
    p.commit
        .commit(with_events(
            batch(owner, 0x7E21, &[(session, 0, 1)]),
            vec![ai(AiSessionEvent::SessionOpened {
                session_id: session,
                topic_id: topic,
                owner_id: owner,
                title: reference(0x7E013),
                purpose: reference(0x7E013),
                question_limit: 1,
            })],
        ))
        .await
        .expect(scenario);

    // Positive last-slot admission and run start commit as one batch.
    let call_id = fixture_uuid(0x7E5000);
    let admitted = AdmittedModelCall {
        session_id: session,
        call_id,
        command_id: fixture_uuid(0x7E22),
        kind: ModelCallKind::AutomaticQuestions,
        run_id: Some(run_id),
        used: 1,
    };
    let mut admission = with_events(
        batch(owner, 0x7E22, &[(session, 1, 3)]),
        vec![
            ai(AiSessionEvent::ModelCallAdmitted(admitted)),
            ai(AiSessionEvent::QuestionBudgetExhausted {
                session_id: session,
            }),
            run(AutomaticRunEvent::Started {
                session_id: session,
                run_id,
                owner_id: owner,
                topic_id: topic,
                topic_version: 1,
            }),
        ],
    );
    admission.idempotency.result_bytes = serde_json::to_vec(&admitted).unwrap();
    p.commit.commit(admission).await.expect(scenario);
    let (state, version) = p.sessions.session_facts(session).await.unwrap().unwrap();
    assert_eq!(
        (
            state.questions_used,
            state.question_limit,
            state.exhausted,
            version
        ),
        (1, 1, true, 4),
        "{scenario}: last slot debited"
    );

    // Private output: question text, reason text, evidence, call link,
    // proposal and the Exhausted end in one ledger-ordered batch.
    let mut output = with_events(
        batch(owner, 0x7E23, &[(session, 4, 5)]),
        vec![
            ai(AiSessionEvent::QuestionAnswered {
                session_id: session,
                owner_id: owner,
                question: question_ref.clone(),
                answer: reason_ref.clone(),
            }),
            ai(AiSessionEvent::EvidenceUsed {
                output_id: reason_ref.clone(),
                purpose: AUTOMATIC_QUESTION_PURPOSE.into(),
                facilitation_mode: None,
                recipient_id: owner,
                model_id: "fixture".into(),
                assembly_version: "fixture".into(),
                used_content: vec![],
                used_event_ids: vec![],
                authorization_position: 0,
                excluded_count: 0,
                excluded_reason: String::new(),
            }),
            ai(AiSessionEvent::ModelCallOutputRecorded {
                session_id: session,
                call_id,
                output_id: reason_ref.clone(),
            }),
            run(AutomaticRunEvent::QuestionProposed {
                session_id: session,
                run_id,
                question_id,
                call_id,
                question: question_ref.clone(),
                reason: reason_ref.clone(),
            }),
            run(AutomaticRunEvent::Ended {
                session_id: session,
                run_id,
                status: AutomaticRunEnd::Exhausted,
            }),
        ],
    );
    output.content_writes = vec![
        write(&question_ref, "What is the rollout scope?"),
        write(&reason_ref, "The scope is undefined."),
    ];
    let receipt = p.commit.commit(output.clone()).await.expect(scenario);
    assert_eq!(
        p.commit.commit(output).await,
        Ok(receipt),
        "{scenario}: replay receipt"
    );
    let (state, version) = p.sessions.session_facts(session).await.unwrap().unwrap();
    assert_eq!(
        (state.questions_used, version),
        (1, 9),
        "{scenario}: no extra debit"
    );

    let pending = p.sessions.session_content(session).await.unwrap().unwrap();
    assert!(pending.turns.is_empty(), "{scenario}: overlay in turns");
    assert_eq!(pending.automatic_question_outputs.len(), 1, "{scenario}");
    let turn = &pending.automatic_question_outputs[0];
    assert_eq!(
        (turn.question_ref.clone(), turn.answer_ref.clone()),
        (question_ref.clone(), reason_ref.clone()),
        "{scenario}: output refs"
    );
    assert_eq!(
        turn.provenance.as_ref().map(|p| p.purpose.as_str()),
        Some(AUTOMATIC_QUESTION_PURPOSE),
        "{scenario}: provenance purpose"
    );
    assert_eq!(pending.automatic_runs.len(), 1, "{scenario}");
    let view = &pending.automatic_runs[0];
    assert_eq!(view.state.status, AutomaticRunStatus::Exhausted);
    assert_eq!(view.state.run_id, run_id);
    assert_eq!(view.state.owner_id, owner);
    assert!(view.state.pending().is_some(), "{scenario}: pending");
    assert_eq!(view.questions.len(), 1);
    let item = &view.questions[0];
    assert_eq!(item.question_id, question_id);
    assert_eq!(item.question.as_deref(), Some("What is the rollout scope?"));
    assert_eq!(item.reason.as_deref(), Some("The scope is undefined."));
    assert_eq!((item.answer.clone(), item.reused), (None, false));

    // A later human answer is read back; the exhausted run stays exhausted.
    let mut answered = with_events(
        batch(owner, 0x7E24, &[(session, 9, 1)]),
        vec![run(AutomaticRunEvent::AnswerRecorded {
            session_id: session,
            run_id,
            question_id,
            answer: answer_ref.clone(),
        })],
    );
    answered.content_writes = vec![write(&answer_ref, "Only the pilot team.")];
    p.commit.commit(answered).await.expect(scenario);
    let done = p.sessions.session_content(session).await.unwrap().unwrap();
    assert!(done.turns.is_empty(), "{scenario}: overlay in turns");
    assert_eq!(
        done.automatic_question_outputs,
        pending.automatic_question_outputs
    );
    let view = &done.automatic_runs[0];
    assert_eq!(view.state.status, AutomaticRunStatus::Exhausted);
    assert_eq!(view.state.pending(), None, "{scenario}: answered");
    assert_eq!(
        view.state.questions[0].answer,
        Some(AutomaticAnswer::Recorded(answer_ref))
    );
    assert_eq!(
        (
            view.questions[0].answer.as_deref(),
            view.questions[0].reused
        ),
        (Some("Only the pilot team."), false)
    );
    assert_eq!(done.state.questions_used, 1, "{scenario}: debit unchanged");
    assert_eq!(
        p.sessions.session_content(session).await.unwrap().unwrap(),
        done,
        "{scenario}: rebuild"
    );
    replay(&p, scenario).await.validate_gap_free().unwrap();
    transcript.push_str("automatic_run_read: last_slot overlay_private answered gap_free\n");
}
