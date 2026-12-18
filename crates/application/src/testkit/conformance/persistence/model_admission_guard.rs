// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Model-call admission under the approval-only topic guard.

use super::*;
use ideapot_domain::ai_session::{
    decide_admit_model_call, decide_automatic_answer_review_output,
    decide_automatic_context_check_output, decide_automatic_question_output, decide_raise_limit,
    decide_resume, evolve, AiSessionState, AskQuestion, RaiseQuestionLimit, ResumeAiSession,
    AUTOMATIC_ANSWER_REVIEW_PURPOSE, AUTOMATIC_CONTEXT_CHECK_PURPOSE,
};
use ideapot_domain::ai_session::{AdmittedModelCall, AiSessionEvent, ModelCallKind};
use ideapot_domain::automatic_questions::{
    decide_continue, decide_end, decide_propose_question, decide_record_answer,
    decide_record_check_target, decide_record_step, decide_start, AutomaticRunEnd,
    AutomaticRunEvent, AutomaticRunStatus, AutomaticRunsState, CheckStep, CheckTarget,
};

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

const APPROVAL_PROVIDER: &str = "fixture";
const APPROVAL_PURPOSE: &str = "private-question";

fn approval(owner: Uuid, topic: Uuid, purpose: &str) -> DomainEvent {
    DomainEvent::DataProcessingApprovalSet(crate::DataProcessingApprovalSet {
        topic_id: topic,
        provider: APPROVAL_PROVIDER.into(),
        model_id: "fixture".into(),
        purpose: purpose.into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: owner,
        criteria: Default::default(),
    })
}

fn revocation(owner: Uuid, topic: Uuid) -> DomainEvent {
    DomainEvent::DataProcessingApprovalRevoked(crate::DataProcessingApprovalRevoked {
        topic_id: topic,
        provider: APPROVAL_PROVIDER.into(),
        purpose: APPROVAL_PURPOSE.into(),
        revoked_by: owner,
    })
}

/// A prepared admission built from an already observed approval: one
/// `ModelCallAdmitted` debit on the session stream guarded by that approval
/// position of one approval key only. An approval or withdrawal of that same
/// key committed on any other stream after the observed position conflicts;
/// unrelated commands and approvals of another topic or purpose do not. A conflict leaves no debit,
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
    let other_topic = Uuid::from_u128(0x7D006);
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
        candidate.topic_guard = Some(TopicSnapshotGuard::approval_only(
            topic,
            APPROVAL_PROVIDER,
            APPROVAL_PURPOSE,
            guard_position,
        ));
        candidate.idempotency.result_bytes = serde_json::to_vec(&admitted).unwrap();
        candidate
    };

    for scenario in [
        "unrelated_command",
        "other_topic_approval",
        "other_purpose_approval",
        "newer_approval",
        "revocation",
    ] {
        let admitted_after = matches!(
            scenario,
            "unrelated_command" | "other_topic_approval" | "other_purpose_approval"
        );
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
                vec![approval(owner, topic, APPROVAL_PURPOSE)],
            ))
            .await
            .expect(scenario)
            .sequence_numbers[0];
        // Prepared after observing approval A, before anything below.
        let prepared = admission(0x7D20, 2, observed);

        let interleaved = match scenario {
            "unrelated_command" => batch(owner, 0x7D12, &[(unrelated_stream, 0, 1)]),
            "other_topic_approval" => with_events(
                batch(owner, 0x7D13, &[(approval_b_stream, 0, 1)]),
                vec![approval(owner, other_topic, APPROVAL_PURPOSE)],
            ),
            "other_purpose_approval" => with_events(
                batch(owner, 0x7D13, &[(approval_b_stream, 0, 1)]),
                vec![approval(owner, topic, "another-purpose")],
            ),
            "newer_approval" => with_events(
                batch(owner, 0x7D13, &[(approval_b_stream, 0, 1)]),
                vec![approval(owner, topic, APPROVAL_PURPOSE)],
            ),
            _ => with_events(
                batch(owner, 0x7D13, &[(approval_b_stream, 0, 1)]),
                vec![revocation(owner, topic)],
            ),
        };
        p.commit.commit(interleaved).await.expect(scenario);
        let before = replay(&p, scenario).await;
        let session_events_before = p.reader.load_events(session).await.unwrap();
        assert_eq!(session_events_before.len(), 2, "{scenario}");
        let facts = p.sessions.session_facts(session).await.unwrap().unwrap();
        assert_eq!((facts.0.questions_used, facts.1), (1, 2), "{scenario}");

        let result = p.commit.commit(prepared.clone()).await;
        if admitted_after {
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
            if admitted_after {
                "admitted remaining=3 replay_stable"
            } else {
                "conflict atomic retry_admitted remaining=3"
            },
        ));
    }
    automatic_run_read(h, owner, transcript).await;
    automatic_run_steps(h, owner, transcript).await;
    // Boxed: the combined future of this contract is already near the stack
    // margin the Turso runner leaves.
    Box::pin(data_processing_keys(h, owner, transcript)).await;
    Box::pin(deletion_root_fence(h, owner, transcript)).await;
}

fn deletion_request(owner: Uuid, topic: Uuid, material: Uuid) -> DomainEvent {
    DomainEvent::MaterialDeletionRequested(crate::MaterialDeletionRequested {
        schema_version: 1,
        topic_id: topic,
        material_id: material,
        material_version: 1,
        requested_by: owner,
    })
}

/// Commits `event` (a plain comment when `None`) on a stream of its own and
/// returns the ledger position it landed at.
async fn fence_commit(
    p: &PersistencePorts,
    owner: Uuid,
    identity: u128,
    event: Option<DomainEvent>,
) -> LedgerPosition {
    let stream = Uuid::from_u128(0x7F300 + identity);
    let candidate = batch(owner, identity, &[(stream, 0, 1)]);
    let candidate = match event {
        Some(event) => with_events(candidate, vec![event]),
        None => candidate,
    };
    p.commit
        .commit(candidate)
        .await
        .expect("deletion_root_fence: commit")
        .sequence_numbers[0]
}

/// The deletion-root fence of the topic guard: a prepared batch whose guard
/// names deletion roots at an observed position conflicts, atomically and
/// without a debit, event or receipt, when a `MaterialDeletionRequested` of
/// one of those roots in the guard's topic was committed after that position,
/// on any stream. A request at or before the position, a request of another
/// material, a request of the same material in another topic, and a guard
/// with no roots (which is the guard it was before) never trip it. A retry
/// that observed the newer position is admitted. Every scenario runs for the
/// approval-only guard and for the guard of a question that selects an
/// objection (material grants, approval and roots), which no grant of the
/// watched material has touched. Every backend decides alike.
async fn deletion_root_fence(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    let topic = Uuid::from_u128(0x7F100);
    let other_topic = Uuid::from_u128(0x7F101);
    let root = Uuid::from_u128(0x7F102);
    let second = Uuid::from_u128(0x7F103);
    let unrelated = Uuid::from_u128(0x7F104);
    let guarded = Uuid::from_u128(0x7F105);

    let grant_material = Uuid::from_u128(0x7F106);

    for (base, grants) in [
        "request_after_position",
        "second_root_request_after_position",
        "request_at_position",
        "request_before_position",
        "unrelated_material_request",
        "request_in_another_topic",
        "empty_roots",
    ]
    .into_iter()
    .flat_map(|base| [(base, false), (base, true)])
    {
        let label = if grants {
            format!("{base}_with_grants")
        } else {
            base.to_owned()
        };
        let scenario = label.as_str();
        let tripped = matches!(
            base,
            "request_after_position" | "second_root_request_after_position"
        );
        let p = h.fresh().await;
        let observed = match base {
            "request_at_position" => {
                fence_commit(
                    &p,
                    owner,
                    0x7F10,
                    Some(deletion_request(owner, topic, root)),
                )
                .await
            }
            "request_before_position" => {
                fence_commit(
                    &p,
                    owner,
                    0x7F10,
                    Some(deletion_request(owner, topic, root)),
                )
                .await;
                fence_commit(&p, owner, 0x7F11, None).await
            }
            _ => fence_commit(&p, owner, 0x7F10, None).await,
        };
        let interleaved = match base {
            "request_after_position" | "empty_roots" => Some(deletion_request(owner, topic, root)),
            "second_root_request_after_position" => Some(deletion_request(owner, topic, second)),
            "unrelated_material_request" => Some(deletion_request(owner, topic, unrelated)),
            "request_in_another_topic" => Some(deletion_request(owner, other_topic, root)),
            _ => None,
        };
        if let Some(event) = interleaved {
            fence_commit(&p, owner, 0x7F12, Some(event)).await;
        }
        let roots: std::collections::BTreeSet<Uuid> = match base {
            "empty_roots" => std::collections::BTreeSet::new(),
            "second_root_request_after_position" => [root, second].into(),
            _ => [root].into(),
        };
        let watched = if grants {
            TopicSnapshotGuard::material_grants(topic, observed, owner, [grant_material].into())
                .with_approval(APPROVAL_PROVIDER, APPROVAL_PURPOSE, observed)
        } else {
            TopicSnapshotGuard::approval_only(topic, APPROVAL_PROVIDER, APPROVAL_PURPOSE, observed)
        };
        let guard = watched.clone().with_deletion_roots(observed, roots.clone());
        if roots.is_empty() {
            assert_eq!(guard, watched, "{scenario}: no roots, same guard");
            assert_eq!(guard.deletion_position, None, "{scenario}");
        } else {
            assert_eq!(guard.deletion_position, Some(observed), "{scenario}");
            assert_eq!(guard.deletion_roots, roots, "{scenario}");
        }
        if base == "request_after_position" {
            assert!(
                guard.matches_deletion_request(&deletion_request(owner, topic, root)),
                "{scenario}: a request of a root matches"
            );
            for other in [
                deletion_request(owner, topic, unrelated),
                deletion_request(owner, other_topic, root),
                batch(owner, 0x7F30, &[(guarded, 0, 1)]).events[0]
                    .event
                    .clone(),
            ] {
                assert!(
                    !guard.matches_deletion_request(&other),
                    "{scenario}: only a request of a root of this topic matches"
                );
            }
        }

        let mut prepared = batch(owner, 0x7F20, &[(guarded, 0, 1)]);
        prepared.topic_guard = Some(guard);
        let before = replay(&p, scenario).await;
        let result = p.commit.commit(prepared.clone()).await;
        if tripped {
            assert_eq!(result, Err(PortError::Conflict), "{scenario}");
            let after = replay(&p, scenario).await;
            assert_eq!(after.events, before.events, "{scenario}: atomic ledger");
            assert_eq!(after.watermark, before.watermark, "{scenario}: watermark");
            assert!(
                p.reader.load_events(guarded).await.unwrap().is_empty(),
                "{scenario}: no event"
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
            // A retry that observed the request is admitted.
            let mut retry = batch(owner, 0x7F21, &[(guarded, 0, 1)]);
            retry.topic_guard = Some(watched.clone().with_deletion_roots(before.watermark, roots));
            let receipt = p.commit.commit(retry).await.expect(scenario);
            assert_eq!(
                receipt.sequence_numbers,
                vec![LedgerPosition(before.watermark.0 + 1)],
                "{scenario}: retry position"
            );
        } else {
            let receipt = result.expect(scenario);
            assert_eq!(
                receipt.sequence_numbers,
                vec![LedgerPosition(before.watermark.0 + 1)],
                "{scenario}: ledger position"
            );
        }
        replay(&p, scenario).await.validate_gap_free().unwrap();
        transcript.push_str(&format!(
            "deletion_root_fence_{scenario}: {} gap_free\n",
            if tripped {
                "conflict atomic retry_admitted"
            } else {
                "admitted"
            },
        ));
    }
}

fn keyed_approval(
    owner: Uuid,
    topic: Uuid,
    provider: &str,
    purpose: &str,
    model_id: &str,
) -> crate::DataProcessingApprovalSet {
    crate::DataProcessingApprovalSet {
        topic_id: topic,
        provider: provider.into(),
        model_id: model_id.into(),
        purpose: purpose.into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: owner,
        criteria: Default::default(),
    }
}

/// Keyed approvals: a key's approval replaces that key as a whole and raises
/// its version, other topics, providers and purposes stay untouched, a
/// withdrawal blocks only its key, history stays in the ledger, and only the
/// latest list-shaped (earlier) approval seeds the keys. Every backend reads
/// the same versions, positions and settings.
async fn data_processing_keys(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    let topic_a = Uuid::from_u128(0x7E001);
    let topic_b = Uuid::from_u128(0x7E002);
    let topic_c = Uuid::from_u128(0x7E003);
    let p = h.fresh().await;
    let mut next = 0x7E100_u128;
    let mut commit = |event: DomainEvent| {
        next += 1;
        let stream = Uuid::from_u128(next);
        let batch = with_events(batch(owner, next, &[(stream, 0, 1)]), vec![event]);
        let p = &p;
        async move {
            p.commit
                .commit(batch)
                .await
                .expect("data_processing_keys: commit")
                .sequence_numbers[0]
        }
    };

    let empty = p
        .data_processing
        .data_processing_keys(topic_a)
        .await
        .unwrap();
    assert!(empty.keys.is_empty(), "data_processing_keys: empty");
    assert!(
        p.sessions
            .current_data_processing(topic_a, APPROVAL_PROVIDER, APPROVAL_PURPOSE)
            .await
            .unwrap()
            .is_none(),
        "data_processing_keys: nothing approved"
    );

    let first = commit(DomainEvent::DataProcessingApprovalSet(keyed_approval(
        owner,
        topic_a,
        APPROVAL_PROVIDER,
        APPROVAL_PURPOSE,
        "model-1",
    )))
    .await;
    let other_topic = commit(DomainEvent::DataProcessingApprovalSet(keyed_approval(
        owner,
        topic_b,
        APPROVAL_PROVIDER,
        APPROVAL_PURPOSE,
        "model-b",
    )))
    .await;
    let other_purpose = commit(DomainEvent::DataProcessingApprovalSet(keyed_approval(
        owner,
        topic_a,
        APPROVAL_PROVIDER,
        "another-purpose",
        "model-p",
    )))
    .await;
    let current = |topic: Uuid, purpose: &'static str| {
        let sessions = p.sessions.clone();
        async move {
            sessions
                .current_data_processing(topic, APPROVAL_PROVIDER, purpose)
                .await
                .unwrap()
                .map(|(approval, _)| approval.model_id)
        }
    };
    let state = |topic: Uuid, purpose: &'static str| {
        let reads = p.data_processing.clone();
        async move {
            reads
                .data_processing_keys(topic)
                .await
                .unwrap()
                .keys
                .into_iter()
                .find(|key| key.approval.purpose == purpose)
                .map(|key| (key.version, key.revoked_by, key.position))
        }
    };
    assert_eq!(
        current(topic_a, APPROVAL_PURPOSE).await.as_deref(),
        Some("model-1"),
        "data_processing_keys: first approval"
    );
    assert_eq!(
        state(topic_a, APPROVAL_PURPOSE).await,
        Some((1, None, first)),
        "data_processing_keys: first version"
    );

    // A replacement of one key replaces its settings and nothing else.
    let replaced = commit(DomainEvent::DataProcessingApprovalSet(keyed_approval(
        owner,
        topic_a,
        APPROVAL_PROVIDER,
        APPROVAL_PURPOSE,
        "model-2",
    )))
    .await;
    assert_eq!(
        current(topic_a, APPROVAL_PURPOSE).await.as_deref(),
        Some("model-2"),
        "data_processing_keys: replaced"
    );
    assert_eq!(
        state(topic_a, APPROVAL_PURPOSE).await,
        Some((2, None, replaced)),
        "data_processing_keys: replaced version"
    );
    assert_eq!(
        current(topic_b, APPROVAL_PURPOSE).await.as_deref(),
        Some("model-b"),
        "data_processing_keys: other topic untouched"
    );
    assert_eq!(
        state(topic_b, APPROVAL_PURPOSE).await,
        Some((1, None, other_topic)),
        "data_processing_keys: other topic version"
    );
    assert_eq!(
        state(topic_a, "another-purpose").await,
        Some((1, None, other_purpose)),
        "data_processing_keys: other purpose version"
    );
    assert_eq!(
        p.data_processing
            .data_processing_keys(topic_a)
            .await
            .unwrap()
            .keys
            .iter()
            .map(|key| key.approval.purpose.as_str())
            .collect::<Vec<_>>(),
        vec!["another-purpose", APPROVAL_PURPOSE],
        "data_processing_keys: keys ordered by provider and purpose"
    );

    // A withdrawal blocks its key only; the replaced settings stay readable.
    let revoked = commit(revocation(owner, topic_a)).await;
    assert_eq!(
        current(topic_a, APPROVAL_PURPOSE).await,
        None,
        "data_processing_keys: withdrawn"
    );
    assert_eq!(
        state(topic_a, APPROVAL_PURPOSE).await,
        Some((3, Some(owner), revoked)),
        "data_processing_keys: withdrawn version"
    );
    assert_eq!(
        current(topic_a, "another-purpose").await.as_deref(),
        Some("model-p"),
        "data_processing_keys: other purpose survives withdrawal"
    );
    assert_eq!(
        current(topic_b, APPROVAL_PURPOSE).await.as_deref(),
        Some("model-b"),
        "data_processing_keys: other topic survives withdrawal"
    );
    // A withdrawal of a key nobody approved changes nothing.
    commit(DomainEvent::DataProcessingApprovalRevoked(
        crate::DataProcessingApprovalRevoked {
            topic_id: topic_c,
            provider: APPROVAL_PROVIDER.into(),
            purpose: APPROVAL_PURPOSE.into(),
            revoked_by: owner,
        },
    ))
    .await;
    assert!(
        p.data_processing
            .data_processing_keys(topic_c)
            .await
            .unwrap()
            .keys
            .is_empty(),
        "data_processing_keys: nothing to withdraw"
    );

    // Approving again after a withdrawal raises the version again.
    let again = commit(DomainEvent::DataProcessingApprovalSet(keyed_approval(
        owner,
        topic_a,
        APPROVAL_PROVIDER,
        APPROVAL_PURPOSE,
        "model-3",
    )))
    .await;
    assert_eq!(
        state(topic_a, APPROVAL_PURPOSE).await,
        Some((4, None, again)),
        "data_processing_keys: approved again"
    );
    assert_eq!(
        current(topic_a, APPROVAL_PURPOSE).await.as_deref(),
        Some("model-3"),
        "data_processing_keys: approved again settings"
    );
    let history = p
        .data_processing
        .data_processing_history(topic_a, APPROVAL_PROVIDER, APPROVAL_PURPOSE)
        .await
        .unwrap();
    assert_eq!(
        history
            .iter()
            .map(|recorded| match &recorded.event {
                DomainEvent::DataProcessingApprovalSet(set) => set.model_id.as_str(),
                DomainEvent::DataProcessingApprovalRevoked(_) => "revoked",
                _ => "unexpected",
            })
            .collect::<Vec<_>>(),
        vec!["model-1", "model-2", "revoked", "model-3"],
        "data_processing_keys: history keeps every change"
    );

    // Cutover: only the latest earlier list-shaped approval seeds the keys.
    let p = h.fresh().await;
    let legacy = |topics: Vec<Uuid>, model_id: &str| {
        DomainEvent::DataProcessingApproved(crate::DataProcessingApproved {
            provider: APPROVAL_PROVIDER.into(),
            model_id: model_id.into(),
            purpose: APPROVAL_PURPOSE.into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: owner,
            approved_topic_ids: topics,
        })
    };
    for (identity, event) in [
        (0x7E201_u128, legacy(vec![topic_a, topic_b], "legacy-1")),
        (0x7E202, legacy(vec![topic_b], "legacy-2")),
    ] {
        let stream = Uuid::from_u128(identity);
        p.commit
            .commit(with_events(
                batch(owner, identity, &[(stream, 0, 1)]),
                vec![event],
            ))
            .await
            .expect("data_processing_keys: legacy commit");
    }
    let seeded_a = p
        .data_processing
        .data_processing_keys(topic_a)
        .await
        .unwrap();
    assert!(
        seeded_a.keys.is_empty(),
        "data_processing_keys: earlier list is history only"
    );
    let seeded_b = p
        .data_processing
        .data_processing_keys(topic_b)
        .await
        .unwrap();
    assert_eq!(
        seeded_b
            .keys
            .iter()
            .map(|key| (key.version, key.approval.model_id.as_str()))
            .collect::<Vec<_>>(),
        vec![(1, "legacy-2")],
        "data_processing_keys: latest list seeds version 1"
    );
    assert!(
        p.sessions
            .current_data_processing(topic_b, APPROVAL_PROVIDER, APPROVAL_PURPOSE)
            .await
            .unwrap()
            .is_some_and(|(approval, _)| approval.model_id == "legacy-2"),
        "data_processing_keys: seeded key is in force"
    );
    assert!(
        p.sessions
            .current_data_processing(topic_a, APPROVAL_PROVIDER, APPROVAL_PURPOSE)
            .await
            .unwrap()
            .is_none(),
        "data_processing_keys: topic of an earlier list has no approval"
    );
    transcript.push_str(
        "data_processing_keys: versions replace independent withdrawn history cutover_latest_list\n",
    );
}

const STEPS_SESSION: Uuid = Uuid::from_u128(0x7F000);
const STEPS_TOPIC: Uuid = Uuid::from_u128(0x7F001);
const STEPS_RUN: Uuid = Uuid::from_u128(0x7F002);
const STEPS_NEW_RUN: Uuid = Uuid::from_u128(0x7F003);
const STEPS_Q1: Uuid = Uuid::from_u128(0x7F004);
const STEPS_Q2: Uuid = Uuid::from_u128(0x7F005);
const STEPS_LIMIT: u32 = 5;

fn steps_ref(id: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    }
}

fn steps_write(reference: &ContentRef, body: &str) -> ContentWrite {
    ContentWrite {
        reference: reference.clone(),
        body: body.into(),
    }
}

/// The session and run folds the scenario drives the domain deciders with,
/// plus the session stream version after every event built so far. A model
/// is advanced when a batch is built; the scenario clones it before building
/// a batch that may not commit.
#[derive(Clone)]
struct StepsModel {
    owner: Uuid,
    session: Option<AiSessionState>,
    runs: AutomaticRunsState,
    version: u64,
}

impl StepsModel {
    fn state(&self) -> &AiSessionState {
        self.session.as_ref().expect("automatic_run_steps: session")
    }

    fn push_session(&mut self, events: Vec<AiSessionEvent>, out: &mut Vec<DomainEvent>) {
        for event in events {
            evolve(&mut self.session, &event);
            out.push(DomainEvent::AiSession(event));
        }
    }

    fn push_run(&mut self, events: Vec<AutomaticRunEvent>, out: &mut Vec<DomainEvent>) {
        for event in events {
            self.runs
                .apply(&event)
                .expect("automatic_run_steps: run fold");
            out.push(DomainEvent::AiSession(AiSessionEvent::AutomaticRun(event)));
        }
    }

    /// The admission events of one model call: the debit and, on the last
    /// unit, the exhaustion.
    fn admit(
        &mut self,
        identity: u128,
        kind: ModelCallKind,
        run_id: Option<Uuid>,
        out: &mut Vec<DomainEvent>,
    ) -> AdmittedModelCall {
        let events = decide_admit_model_call(
            self.state(),
            self.owner,
            fixture_uuid(identity + 5000),
            fixture_uuid(identity),
            kind,
            run_id,
        )
        .expect("automatic_run_steps: admission");
        let admitted = AdmittedModelCall::from_events(&events).expect("automatic_run_steps");
        self.push_session(events, out);
        admitted
    }

    /// The output events of an admitted call: answer, evidence, call link.
    fn output(
        &mut self,
        kind: ModelCallKind,
        admitted: &AdmittedModelCall,
        question: &ContentRef,
        answer: &ContentRef,
        out: &mut Vec<DomainEvent>,
    ) {
        let command = AskQuestion {
            session_id: STEPS_SESSION,
            owner_id: self.owner,
            question: question.clone(),
            answer: answer.clone(),
            used_content: vec![],
            used_event_ids: vec![],
            model_id: "fixture".into(),
            assembly_version: "fixture".into(),
            authorization_position: 0,
            excluded_count: 0,
            excluded_reason: String::new(),
            facilitation_mode: None,
        };
        let state = self.state();
        let events = match kind {
            ModelCallKind::AutomaticQuestions => {
                decide_automatic_question_output(state, command, admitted)
            }
            ModelCallKind::AutomaticAnswerReview => {
                decide_automatic_answer_review_output(state, command, admitted)
            }
            ModelCallKind::AutomaticContextCheck => {
                decide_automatic_context_check_output(state, command, admitted)
            }
            other => panic!("automatic_run_steps: no output decision for {other:?}"),
        }
        .expect("automatic_run_steps: output");
        self.push_session(events, out);
    }

    /// One batch on the session stream at the version built so far.
    fn seal(
        &mut self,
        identity: u128,
        events: Vec<DomainEvent>,
        writes: Vec<ContentWrite>,
    ) -> CommitBatch {
        let expected = self.version;
        self.version += events.len() as u64;
        let mut candidate = with_events(
            batch(
                self.owner,
                identity,
                &[(STEPS_SESSION, expected, events.len())],
            ),
            events,
        );
        candidate.content_writes = writes;
        candidate
    }

    fn seal_admission(
        &mut self,
        identity: u128,
        events: Vec<DomainEvent>,
        admitted: &AdmittedModelCall,
    ) -> CommitBatch {
        let mut candidate = self.seal(identity, events, vec![]);
        candidate.idempotency.result_bytes = serde_json::to_vec(admitted).unwrap();
        candidate
    }
}

/// Commit `candidate`, check the session stream against the model (debit and
/// version) and replay it: the same receipt, nothing new.
async fn commit_step(
    p: &PersistencePorts,
    model: &StepsModel,
    candidate: CommitBatch,
    case: &str,
    label: &str,
) -> CommitReceipt {
    let receipt = p
        .commit
        .commit(candidate.clone())
        .await
        .unwrap_or_else(|error| panic!("{case}: {label}: {error:?}"));
    let (state, version) = p
        .sessions
        .session_facts(STEPS_SESSION)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (state.questions_used, version),
        (model.state().questions_used, model.version),
        "{case}: {label}: used and version"
    );
    assert_eq!(
        p.commit.commit(candidate).await,
        Ok(receipt.clone()),
        "{case}: {label}: replay receipt"
    );
    let (state, replayed) = p
        .sessions
        .session_facts(STEPS_SESSION)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (state.questions_used, replayed),
        (model.state().questions_used, version),
        "{case}: {label}: replay changed the stream"
    );
    receipt
}

/// The number of model calls admitted on the session stream.
async fn admitted_calls(p: &PersistencePorts, case: &str) -> u32 {
    let admitted = p
        .reader
        .load_events(STEPS_SESSION)
        .await
        .expect(case)
        .iter()
        .filter(|recorded| {
            matches!(
                recorded.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
            )
        })
        .count();
    u32::try_from(admitted).unwrap()
}

/// Session of limit 5 and one run, up to the owner's answer of its second
/// question, with one unit left. Session stream version before and after each
/// batch: open 0 to 1; start admission and `Started` 1 to 3; question 1
/// output 3 to 7; its answer 7 to 8; review admission 8 to 9, output 9 to 13;
/// context check admission 13 to 14, output 14 to 18; next-question admission
/// 18 to 19, output with question 2 19 to 23; answer of question 2 23 to 24.
async fn steps_until_last_unit(p: &PersistencePorts, owner: Uuid, case: &str) -> StepsModel {
    let mut model = StepsModel {
        owner,
        session: None,
        runs: AutomaticRunsState::default(),
        version: 0,
    };
    let (topic_title, q1, reason1, answer1) = (
        steps_ref(0x7F010),
        steps_ref(0x7F011),
        steps_ref(0x7F012),
        steps_ref(0x7F013),
    );
    let (review1, check1) = (steps_ref(0x7F014), steps_ref(0x7F015));
    let (q2, reason2, answer2) = (steps_ref(0x7F016), steps_ref(0x7F017), steps_ref(0x7F018));

    let mut opened = with_events(
        batch(owner, 0x7F20, &[(STEPS_TOPIC, 0, 1)]),
        vec![DomainEvent::TopicOpened(crate::decide_open_topic(
            crate::OpenTopic {
                topic_id: STEPS_TOPIC,
                owner_id: owner,
                title: topic_title.clone(),
                purpose: topic_title.clone(),
            },
        ))],
    );
    opened.content_writes = vec![steps_write(&topic_title, "Topic")];
    p.commit.commit(opened).await.expect(case);

    let mut out = vec![];
    model.push_session(
        vec![AiSessionEvent::SessionOpened {
            session_id: STEPS_SESSION,
            topic_id: STEPS_TOPIC,
            owner_id: owner,
            title: topic_title.clone(),
            purpose: topic_title.clone(),
            question_limit: STEPS_LIMIT,
        }],
        &mut out,
    );
    let sealed = model.seal(0x7F21, out, vec![]);
    commit_step(p, &model, sealed, case, "session opened").await;

    // Start: admission and `Started` together.
    let mut out = vec![];
    let admitted = model.admit(
        0x7F22,
        ModelCallKind::AutomaticQuestions,
        Some(STEPS_RUN),
        &mut out,
    );
    let events =
        decide_start(&model.runs, STEPS_SESSION, STEPS_RUN, owner, STEPS_TOPIC, 1).expect(case);
    model.push_run(events, &mut out);
    let sealed = model.seal_admission(0x7F22, out, &admitted);
    commit_step(p, &model, sealed, case, "start admission").await;

    // Question 1 output and proposal.
    let mut out = vec![];
    model.output(
        ModelCallKind::AutomaticQuestions,
        &admitted,
        &q1,
        &reason1,
        &mut out,
    );
    let events = decide_propose_question(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner,
        1,
        STEPS_Q1,
        admitted.call_id,
        q1.clone(),
        reason1.clone(),
    )
    .expect(case);
    model.push_run(events, &mut out);
    let sealed = model.seal(
        0x7F23,
        out,
        vec![
            steps_write(&q1, "What is the rollout scope?"),
            steps_write(&reason1, "The scope is undefined."),
        ],
    );
    commit_step(p, &model, sealed, case, "question 1 output").await;

    // The owner's answer.
    let mut out = vec![];
    let events = decide_record_answer(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner,
        1,
        STEPS_Q1,
        answer1.clone(),
    )
    .expect(case);
    model.push_run(events, &mut out);
    let sealed = model.seal(
        0x7F24,
        out,
        vec![steps_write(&answer1, "Only the pilot team.")],
    );
    commit_step(p, &model, sealed, case, "answer 1").await;

    // Answer review: admission, then output with `StepRecorded`.
    let mut out = vec![];
    let admitted = model.admit(
        0x7F25,
        ModelCallKind::AutomaticAnswerReview,
        Some(STEPS_RUN),
        &mut out,
    );
    let sealed = model.seal_admission(0x7F25, out, &admitted);
    commit_step(p, &model, sealed, case, "review admission").await;
    let mut out = vec![];
    model.output(
        ModelCallKind::AutomaticAnswerReview,
        &admitted,
        &q1,
        &review1,
        &mut out,
    );
    let events = decide_record_step(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner,
        1,
        STEPS_Q1,
        CheckStep::AnswerReview,
        admitted.call_id,
        review1.clone(),
    )
    .expect(case);
    model.push_run(events, &mut out);
    let sealed = model.seal(
        0x7F26,
        out,
        vec![steps_write(&review1, "Open: pilot scope.")],
    );
    commit_step(p, &model, sealed, case, "review output").await;

    // Context check: the review opened a scope.
    let mut out = vec![];
    let admitted = model.admit(
        0x7F27,
        ModelCallKind::AutomaticContextCheck,
        Some(STEPS_RUN),
        &mut out,
    );
    let sealed = model.seal_admission(0x7F27, out, &admitted);
    commit_step(p, &model, sealed, case, "context check admission").await;
    let mut out = vec![];
    model.output(
        ModelCallKind::AutomaticContextCheck,
        &admitted,
        &q1,
        &check1,
        &mut out,
    );
    let events = decide_record_step(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner,
        1,
        STEPS_Q1,
        CheckStep::ContextCheck,
        admitted.call_id,
        check1.clone(),
    )
    .expect(case);
    model.push_run(events, &mut out);
    let sealed = model.seal(0x7F28, out, vec![steps_write(&check1, "Scope found.")]);
    commit_step(p, &model, sealed, case, "context check output").await;

    // Next question.
    let mut out = vec![];
    let admitted = model.admit(
        0x7F29,
        ModelCallKind::AutomaticQuestions,
        Some(STEPS_RUN),
        &mut out,
    );
    let sealed = model.seal_admission(0x7F29, out, &admitted);
    commit_step(p, &model, sealed, case, "next question admission").await;
    let mut out = vec![];
    model.output(
        ModelCallKind::AutomaticQuestions,
        &admitted,
        &q2,
        &reason2,
        &mut out,
    );
    let events = decide_propose_question(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner,
        1,
        STEPS_Q2,
        admitted.call_id,
        q2.clone(),
        reason2.clone(),
    )
    .expect(case);
    model.push_run(events, &mut out);
    let sealed = model.seal(
        0x7F2A,
        out,
        vec![
            steps_write(&q2, "Who signs off the pilot?"),
            steps_write(&reason2, "No approver is named."),
        ],
    );
    commit_step(p, &model, sealed, case, "question 2 output").await;

    let mut out = vec![];
    let events = decide_record_answer(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner,
        1,
        STEPS_Q2,
        answer2.clone(),
    )
    .expect(case);
    model.push_run(events, &mut out);
    let sealed = model.seal(0x7F2B, out, vec![steps_write(&answer2, "The pilot lead.")]);
    commit_step(p, &model, sealed, case, "answer 2").await;

    assert_eq!(
        admitted_calls(p, case).await,
        model.state().questions_used,
        "{case}: debit equals admitted calls"
    );
    assert_eq!(
        (model.state().questions_used, model.version),
        (4, 24),
        "{case}: one unit left"
    );
    model
}

/// Steps of one automatic run under one session limit. Every admitted call,
/// automatic or manual, takes exactly one unit: the debit equals the admitted
/// calls. With one unit left a manual and an automatic-step admission race on
/// the same session version and exactly one commits; the other conflicts
/// without an event, receipt or debit (both orders, fresh stores). The step
/// the budget did not allow is recorded with the exhausted end; raising the
/// limit and resuming leave the run ended; a new run continues from the
/// recorded target. Session stream versions are stated at
/// `steps_until_last_unit`, and: race admissions 24 to 26; second review
/// output 26 to 30; check target and end 30 to 32; limit raise 32 to 33;
/// resume 33 to 34; new run admission, `Started` and `Continued` 34 to 37.
async fn automatic_run_steps(h: &impl PersistenceHarness, owner: Uuid, transcript: &mut String) {
    let scenario = "automatic_run_steps";
    let mut survivor = None;
    for order in ["manual_first", "automatic_first"] {
        let case = format!("{scenario}/{order}");
        let p = h.fresh().await;
        let mut model = steps_until_last_unit(&p, owner, &case).await;

        // Both admissions are prepared on the version 24 the session was read at.
        let mut manual_model = model.clone();
        let mut out = vec![];
        let manual_admitted =
            manual_model.admit(0x7F30, ModelCallKind::PrivateQuestion, None, &mut out);
        let manual = manual_model.seal_admission(0x7F30, out, &manual_admitted);
        let mut out = vec![];
        let review_admitted = model.admit(
            0x7F31,
            ModelCallKind::AutomaticAnswerReview,
            Some(STEPS_RUN),
            &mut out,
        );
        let automatic = model.seal_admission(0x7F31, out, &review_admitted);
        assert_eq!(
            (
                manual.expected_versions.clone(),
                automatic.expected_versions.clone()
            ),
            (
                vec![ExpectedStreamVersion {
                    stream_id: STEPS_SESSION,
                    version: 24
                }],
                vec![ExpectedStreamVersion {
                    stream_id: STEPS_SESSION,
                    version: 24
                }]
            ),
            "{case}: same expected version"
        );

        let (winner, loser) = if order == "manual_first" {
            (manual, automatic)
        } else {
            (automatic, manual)
        };
        let before = replay(&p, &case).await;
        p.commit.commit(winner).await.expect(&case);
        let won = replay(&p, &case).await;
        assert_eq!(won.events.len(), before.events.len() + 2, "{case}: winner");
        assert_eq!(
            p.commit.commit(loser.clone()).await,
            Err(PortError::Conflict),
            "{case}: loser conflicts"
        );
        assert_eq!(replay(&p, &case).await, won, "{case}: loser left an event");
        assert!(
            p.commit
                .lookup_idempotent(&loser.idempotency.key, loser.idempotency.request_digest)
                .await
                .expect(&case)
                .is_none(),
            "{case}: loser left a receipt"
        );
        let (state, version) = p
            .sessions
            .session_facts(STEPS_SESSION)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (state.questions_used, state.exhausted, version),
            (STEPS_LIMIT, true, 26),
            "{case}: exactly one debit"
        );
        assert_eq!(
            admitted_calls(&p, &case).await,
            STEPS_LIMIT,
            "{case}: debit equals admitted calls"
        );
        replay(&p, &case).await.validate_gap_free().unwrap();
        if order == "automatic_first" {
            survivor = Some((p, model, review_admitted));
        }
    }
    let (p, mut model, review_admitted) = survivor.expect(scenario);
    let owner_model = model.owner;
    let (q2, answer2) = (steps_ref(0x7F016), steps_ref(0x7F018));
    let review2 = steps_ref(0x7F019);

    // The second question's review output; the budget is gone.
    let mut out = vec![];
    model.output(
        ModelCallKind::AutomaticAnswerReview,
        &review_admitted,
        &q2,
        &review2,
        &mut out,
    );
    let events = decide_record_step(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner_model,
        1,
        STEPS_Q2,
        CheckStep::AnswerReview,
        review_admitted.call_id,
        review2.clone(),
    )
    .expect(scenario);
    model.push_run(events, &mut out);
    let sealed = model.seal(0x7F32, out, vec![steps_write(&review2, "Settled.")]);
    commit_step(&p, &model, sealed, scenario, "review 2 output").await;

    // The unaffordable next question is the check target; the run ends.
    let mut out = vec![];
    let events = decide_record_check_target(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner_model,
        1,
        STEPS_Q2,
        CheckStep::NextQuestion,
    )
    .expect(scenario);
    model.push_run(events, &mut out);
    let events = decide_end(
        &model.runs,
        STEPS_SESSION,
        STEPS_RUN,
        owner_model,
        AutomaticRunEnd::Exhausted,
    )
    .expect(scenario);
    model.push_run(events, &mut out);
    let sealed = model.seal(0x7F33, out, vec![]);
    commit_step(&p, &model, sealed, scenario, "check target and end").await;

    let target = CheckTarget {
        question_id: STEPS_Q2,
        step: CheckStep::NextQuestion,
    };
    let exhausted = p
        .sessions
        .session_content(STEPS_SESSION)
        .await
        .unwrap()
        .unwrap();
    assert!(exhausted.turns.is_empty(), "{scenario}: overlay in turns");
    assert_eq!(exhausted.automatic_question_outputs.len(), 2, "{scenario}");
    let purposes: Vec<_> = exhausted
        .automatic_step_outputs
        .iter()
        .map(|turn| turn.provenance.as_ref().map(|p| p.purpose.as_str()))
        .collect();
    assert_eq!(
        purposes,
        vec![
            Some(AUTOMATIC_ANSWER_REVIEW_PURPOSE),
            Some(AUTOMATIC_CONTEXT_CHECK_PURPOSE),
            Some(AUTOMATIC_ANSWER_REVIEW_PURPOSE)
        ],
        "{scenario}: step output purposes"
    );
    assert_eq!(exhausted.automatic_runs.len(), 1, "{scenario}");
    let run = &exhausted.automatic_runs[0].state;
    assert_eq!(run.status, AutomaticRunStatus::Exhausted, "{scenario}");
    assert_eq!(run.next_check, Some(target), "{scenario}: next check");
    assert_eq!(
        run.questions
            .iter()
            .map(|question| question.steps.clone())
            .collect::<Vec<_>>(),
        vec![
            vec![
                CheckStep::AnswerReview,
                CheckStep::ContextCheck,
                CheckStep::NextQuestion
            ],
            vec![CheckStep::AnswerReview]
        ],
        "{scenario}: finished steps"
    );

    // Raising the limit and resuming leave the run ended and call nothing.
    let mut out = vec![];
    let events = decide_raise_limit(
        model.state(),
        RaiseQuestionLimit {
            session_id: STEPS_SESSION,
            new_limit: 8,
        },
    )
    .expect(scenario);
    model.push_session(events, &mut out);
    let sealed = model.seal(0x7F34, out, vec![]);
    commit_step(&p, &model, sealed, scenario, "limit raised").await;
    let mut out = vec![];
    let events = decide_resume(
        model.state(),
        ResumeAiSession {
            session_id: STEPS_SESSION,
            owner_id: owner_model,
        },
    )
    .expect(scenario);
    model.push_session(events, &mut out);
    let sealed = model.seal(0x7F35, out, vec![]);
    commit_step(&p, &model, sealed, scenario, "resumed").await;
    let resumed = p
        .sessions
        .session_content(STEPS_SESSION)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            resumed.state.question_limit,
            resumed.state.questions_used,
            resumed.state.exhausted,
            resumed.state.resumed
        ),
        (8, 5, false, true),
        "{scenario}: resumed session"
    );
    assert_eq!(
        resumed.automatic_runs, exhausted.automatic_runs,
        "{scenario}: resume left the run as it was"
    );
    assert_eq!(
        resumed.automatic_step_outputs, exhausted.automatic_step_outputs,
        "{scenario}: resume left the step outputs"
    );

    // A new explicit start continues from the recorded target.
    let mut out = vec![];
    let admitted = model.admit(
        0x7F36,
        ModelCallKind::AutomaticQuestions,
        Some(STEPS_NEW_RUN),
        &mut out,
    );
    let events = decide_start(
        &model.runs,
        STEPS_SESSION,
        STEPS_NEW_RUN,
        owner_model,
        STEPS_TOPIC,
        1,
    )
    .expect(scenario);
    model.push_run(events, &mut out);
    let events = decide_continue(
        &model.runs,
        STEPS_SESSION,
        STEPS_NEW_RUN,
        owner_model,
        STEPS_RUN,
        STEPS_Q2,
        CheckStep::NextQuestion,
    )
    .expect(scenario);
    model.push_run(events, &mut out);
    let sealed = model.seal_admission(0x7F36, out, &admitted);
    commit_step(&p, &model, sealed, scenario, "continued start").await;
    assert_eq!(
        (admitted_calls(&p, scenario).await, model.version),
        (6, 37),
        "{scenario}: debit equals admitted calls"
    );

    let continued = p
        .sessions
        .session_content(STEPS_SESSION)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(continued.state.questions_used, 6, "{scenario}");
    assert_eq!(continued.automatic_runs.len(), 2, "{scenario}");
    let old = continued
        .automatic_runs
        .iter()
        .find(|view| view.state.run_id == STEPS_RUN)
        .expect(scenario);
    assert_eq!(
        old, &exhausted.automatic_runs[0],
        "{scenario}: old run kept"
    );
    let new = continued
        .automatic_runs
        .iter()
        .find(|view| view.state.run_id == STEPS_NEW_RUN)
        .expect(scenario);
    assert_eq!(
        new.state.status,
        AutomaticRunStatus::Generating,
        "{scenario}"
    );
    assert!(new.state.questions.is_empty(), "{scenario}: carried only");
    assert_eq!(new.state.next_check, None, "{scenario}");
    let carried = new.state.continued.as_ref().expect(scenario);
    assert_eq!(
        (
            carried.previous_run_id,
            carried.question_id,
            carried.question.clone(),
            carried.answer.clone(),
            carried.step,
            carried.steps.clone()
        ),
        (
            STEPS_RUN,
            STEPS_Q2,
            q2,
            answer2,
            CheckStep::NextQuestion,
            vec![CheckStep::AnswerReview]
        ),
        "{scenario}: continued target"
    );

    assert_eq!(
        p.sessions
            .session_content(STEPS_SESSION)
            .await
            .unwrap()
            .unwrap(),
        continued,
        "{scenario}: rebuild"
    );
    replay(&p, scenario).await.validate_gap_free().unwrap();
    transcript.push_str(
        "automatic_run_steps: debit_equals_admitted one_winner_last_unit target_kept_after_resume continued gap_free\n",
    );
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
