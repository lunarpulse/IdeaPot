// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The stored receipt of an AI command that answers (a private question, a
//! share summary), through the real commands over each backend's ports. A
//! receipt keeps the identity of the command (session, cursor, budget, the
//! output it committed) but never the text of the answer: that text lives in
//! the content table alone, so deleting the material an answer was made from
//! takes the answer out of every stored column. A receipt of an earlier
//! release that still holds the text is converted when the database starts,
//! and a copy that reappears after a removal blocks its completion until the
//! same removal runs again.

use super::material_deletion::{
    append, delete, evidence_used, human, model_answer, reference, register, request_event, Rig,
    TOPIC,
};
use super::*;
use crate::recovery_erasure::RestoredErasurePorts;
use crate::recovery_replay::ReplayPorts;
use crate::testkit::{
    determinism_fakes::{FakeClock, FakeId},
    panic_adapters::PanicId,
    recovery_memory::MemoryRecoveryRecord,
};
use crate::{
    approve_data_processing, ask_question, assess, compose_summary, erase_requested,
    AiSessionEvent, AiSessionModelPorts, AiSessionResult, ApproveDataProcessing,
    AskQuestionRequest, Blocker, ComposeSummaryRequest, DeletionStatus, ErasureReport,
    MaterialAudience, RemovalTargets, MODEL_PROVIDER, MODEL_PURPOSE,
};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The original whose deletion is requested.
const MATERIAL: Uuid = Uuid::from_u128(0x8a010);
const OWNER_SESSION: Uuid = Uuid::from_u128(0x8a100);
const READER_SESSION: Uuid = Uuid::from_u128(0x8a200);
/// The command ids of the three AI commands and of the deletion request.
const ASK: u128 = 0x8a301;
const SUMMARY: u128 = 0x8a302;
const UNRELATED_ASK: u128 = 0x8a303;
const DELETE_COMMAND: u128 = 0x8a600;
const MODEL: &str = "gpt-6-luna";
const QUESTION: &str = "What does the memo conclude?";
const UNRELATED_QUESTION: &str = "Which team should we ask next?";
/// One distinct marker per model call: the owner's question (derived from the
/// material), the summary that selects the material and that turn, and the
/// reader's question (derived from nothing that is deleted).
const M1: &str = "receipt-marker-m1-4f1c7d2a";
const M2: &str = "receipt-marker-m2-b83e51c0";
const M3: &str = "receipt-marker-m3-92ad06e7";
const M4: &str = "receipt-marker-m4-5d17e8b3";

/// Answers each call with the next marker and counts the calls.
struct MarkedModel {
    markers: [&'static str; 3],
    calls: AtomicUsize,
}

#[async_trait]
impl ModelPort for MarkedModel {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        let marker = self.markers.get(call).ok_or(ModelError::Unavailable)?;
        let mut answer = ModelAnswer::withheld();
        answer.stale.clear();
        answer.evidence = vec![format!("Finding {marker}")];
        Ok(answer)
    }
}

/// Counts the commits' content writes, so a replay that stored a new body
/// shows.
struct CountingCommit {
    inner: Arc<dyn CommitPort>,
    writes: AtomicUsize,
}

#[async_trait]
impl CommitPort for CountingCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&crate::TopicSnapshotGuard>,
        expected_versions: &[crate::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, crate::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }
    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.writes
            .fetch_add(batch.content_writes.len(), Ordering::SeqCst);
        self.inner.commit(batch).await
    }
}

fn ask_request(session: Uuid, command: u128, question: &str) -> AskQuestionRequest<'static> {
    AskQuestionRequest {
        answer_language: crate::AnswerLanguage::English,
        session_id: session,
        command_id: fixture_uuid(command),
        question: question.into(),
        objection_id: None,
        facilitation_mode: None,
        model_id: MODEL,
        input_budget: Some(12_000),
    }
}

fn summary_request(turn: Uuid) -> ComposeSummaryRequest<'static> {
    ComposeSummaryRequest {
        answer_language: crate::AnswerLanguage::English,
        session_id: OWNER_SESSION,
        command_id: fixture_uuid(SUMMARY),
        turn_ids: vec![turn],
        material_ids: vec![MATERIAL],
        model_id: MODEL,
        input_budget: Some(12_000),
    }
}

/// Sends the question, the summary and the reader's question again with the
/// command ids of the first run.
async fn resend(
    ports: &AiSessionModelPorts<'_>,
    owner: Uuid,
    reader: Uuid,
    turn: Uuid,
    stage: &str,
) -> (AiSessionResult, AiSessionResult, AiSessionResult) {
    let ask = ask_question(
        ports,
        &human(owner),
        ask_request(OWNER_SESSION, ASK, QUESTION),
    )
    .await
    .unwrap_or_else(|error| panic!("ai_receipt: {stage}: the question is sent again: {error:?}"));
    let summary = compose_summary(ports, &human(owner), summary_request(turn))
        .await
        .unwrap_or_else(|error| {
            panic!("ai_receipt: {stage}: the summary is sent again: {error:?}")
        });
    let unrelated = ask_question(
        ports,
        &human(reader),
        ask_request(READER_SESSION, UNRELATED_ASK, UNRELATED_QUESTION),
    )
    .await
    .unwrap_or_else(|error| {
        panic!("ai_receipt: {stage}: the unrelated question is sent again: {error:?}")
    });
    (ask, summary, unrelated)
}

/// Whether the encoded result carries `marker` anywhere.
fn carries(result: &AiSessionResult, marker: &str) -> bool {
    serde_json::to_string(result)
        .expect("ai_receipt: encode result")
        .contains(marker)
}

fn holds(bytes: &[u8], marker: &str) -> bool {
    String::from_utf8_lossy(bytes).contains(marker)
}

/// The stored receipts of the answering commands by command id, with their
/// command type.
async fn stored_receipts(h: &impl PersistenceHarness) -> BTreeMap<Uuid, (String, Vec<u8>)> {
    h.answer_receipts()
        .await
        .into_iter()
        .map(|(key, command_type, bytes)| (key, (command_type, bytes)))
        .collect()
}

fn receipt_of<'a>(
    stored: &'a BTreeMap<Uuid, (String, Vec<u8>)>,
    command: u128,
    command_type: &str,
    stage: &str,
) -> &'a [u8] {
    let (stored_type, bytes) = stored
        .get(&fixture_uuid(command))
        .unwrap_or_else(|| panic!("ai_receipt: {stage}: no stored {command_type} receipt"));
    assert_eq!(
        stored_type, command_type,
        "ai_receipt: {stage}: command type"
    );
    bytes
}

/// The receipt an earlier release stored: the whole result, answer text
/// included.
fn legacy_receipt(result: &AiSessionResult) -> Vec<u8> {
    let mut receipt = serde_json::json!({
        "session_id": result.session_id,
        "topic_id": result.topic_id,
        "remaining": result.remaining,
        "answer": result.answer,
        "cursor": "",
    });
    if let Some(mode) = &result.facilitation_mode {
        receipt["facilitation_mode"] = serde_json::json!(mode);
    }
    serde_json::to_vec(&receipt).expect("ai_receipt: encode legacy receipt")
}

/// Model calls, ledger events and content bodies written by the commands.
async fn counts(
    p: &PersistencePorts,
    model: &MarkedModel,
    commit: &CountingCommit,
) -> (usize, usize, usize) {
    (
        model.calls.load(Ordering::SeqCst),
        replay(p, "ai_receipt: counts").await.events.len(),
        commit.writes.load(Ordering::SeqCst),
    )
}

/// One removal pass as a retry runs it: a fresh read of the snapshot and the
/// sessions, the trace of the request, then the removal.
async fn removal_pass(
    p: &PersistencePorts,
    store: &dyn ContentEraserPort,
    cause: Uuid,
) -> ErasureReport {
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .expect("ai_receipt: snapshot")
        .expect("ai_receipt: topic");
    let trace = RemovalTargets::trace(&snapshot, p.sessions.as_ref(), cause)
        .await
        .expect("ai_receipt: trace read")
        .expect("ai_receipt: the request is in the snapshot");
    erase_requested(store, &trace).await
}

/// The derived completion of the request, with every port read only.
async fn status_of(
    h: &impl PersistenceHarness,
    p: &PersistencePorts,
    cause: Uuid,
) -> DeletionStatus {
    let eraser = h.content_eraser().await;
    let tracker = h.retention_tracker().await;
    let clock = FakeClock::new(88);
    assess(
        RestoredErasurePorts {
            replay: ReplayPorts {
                commit: p.commit.as_ref(),
                ledger: p.reader.as_ref(),
                approvals: p.data_processing.as_ref(),
                ids: &PanicId,
                clock: &clock,
            },
            workbench: p.workbench.as_ref(),
            sessions: p.sessions.as_ref(),
            text: eraser.as_ref(),
            blobs: None,
        },
        tracker.as_ref(),
        None,
        TOPIC,
        cause,
    )
    .await
    .expect("ai_receipt: assess")
}

/// What a reader whose original was asked to be deleted gets back of a
/// replayed command: the identity of the first run and no text.
fn assert_withheld(
    result: &AiSessionResult,
    first: &AiSessionResult,
    markers: &[&str],
    stage: &str,
) {
    assert_eq!(
        (
            result.session_id,
            result.topic_id,
            result.remaining,
            &result.facilitation_mode,
            &result.cursor
        ),
        (
            first.session_id,
            first.topic_id,
            first.remaining,
            &first.facilitation_mode,
            &first.cursor
        ),
        "ai_receipt: {stage}: the identity of the command"
    );
    assert_eq!(
        result.answer,
        Some(ModelAnswer::withheld()),
        "ai_receipt: {stage}: the answer is withheld"
    );
    for marker in markers {
        assert!(
            !carries(result, marker),
            "ai_receipt: {stage}: the result carries {marker}"
        );
    }
}

async fn ai_receipt(
    h: &impl PersistenceHarness,
    owner: Uuid,
    reader: Uuid,
    transcript: &mut String,
) {
    let p = h.fresh().await;
    let (title, purpose) = (reference(0x8af10, 1), reference(0x8af11, 1));
    // Fixture: a topic of two members, one original of the owner, the owner's
    // session with one earlier turn that was made from that original, and the
    // reader's empty session.
    append(
        &p,
        owner,
        0x8a001,
        TOPIC,
        0,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: TOPIC,
                owner_id: owner,
                title: title.clone(),
                purpose: purpose.clone(),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: reader,
            }),
        ],
        vec![
            ContentWrite {
                reference: title.clone(),
                body: "Topic".into(),
            },
            ContentWrite {
                reference: purpose.clone(),
                body: "Purpose".into(),
            },
        ],
    )
    .await;
    register(&p, owner, 0x8a002, MATERIAL, MaterialAudience::TopicMembers).await;
    let opened = |session: Uuid, who: Uuid| {
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            session_id: session,
            topic_id: TOPIC,
            owner_id: who,
            title: title.clone(),
            purpose: purpose.clone(),
            question_limit: 10,
        })
    };
    let seed_question = reference(0x8a401, 1);
    let seed_answer = reference(0x8a402, 1);
    let material_body = reference(MATERIAL.as_u128() * 16 + 2, 1);
    append(
        &p,
        owner,
        0x8a400,
        OWNER_SESSION,
        0,
        vec![
            opened(OWNER_SESSION, owner),
            DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
                session_id: OWNER_SESSION,
                owner_id: owner,
                question: seed_question.clone(),
                answer: seed_answer.clone(),
            }),
            evidence_used(owner, seed_answer.clone(), vec![material_body], vec![]),
        ],
        vec![
            ContentWrite {
                reference: seed_question,
                body: "Seed question".into(),
            },
            ContentWrite {
                reference: seed_answer,
                body: model_answer("Seed answer from the memo"),
            },
        ],
    )
    .await;
    append(
        &p,
        reader,
        0x8a500,
        READER_SESSION,
        0,
        vec![opened(READER_SESSION, reader)],
        vec![],
    )
    .await;

    let ids = FakeId::new(0x8a_5000, 0x8a_5000);
    let clock = FakeClock::new(86);
    approve_data_processing(
        p.commit.as_ref(),
        &ids,
        &clock,
        &human(owner),
        ApproveDataProcessing {
            provider: MODEL_PROVIDER.into(),
            model_id: MODEL.into(),
            purpose: MODEL_PURPOSE.into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: owner,
            criteria: Default::default(),
            approved_topic_ids: vec![TOPIC],
        },
        fixture_uuid(0x8a300),
    )
    .await
    .expect("ai_receipt: approve the processing");
    let model = MarkedModel {
        markers: [M1, M2, M3],
        calls: AtomicUsize::new(0),
    };
    let commit = CountingCommit {
        inner: p.commit.clone(),
        writes: AtomicUsize::new(0),
    };
    let ports = AiSessionModelPorts {
        commit: &commit,
        reader: p.sessions.as_ref(),
        workbench: p.workbench.as_ref(),
        content: p.content.as_ref(),
        model: &model,
        ids: &ids,
        clock: &clock,
    };

    // The real commands: the owner's question carries the earlier turn, so it
    // derives from the original (M1); the summary selects the original and
    // that turn (M2); the reader's question derives from nothing (M3).
    let first_ask = ask_question(
        &ports,
        &human(owner),
        ask_request(OWNER_SESSION, ASK, QUESTION),
    )
    .await
    .expect("ai_receipt: the private question");
    let owner_view = p
        .sessions
        .session_content(OWNER_SESSION)
        .await
        .expect("ai_receipt: session read")
        .expect("ai_receipt: session");
    let turn = owner_view
        .turns
        .iter()
        .find(|candidate| {
            candidate
                .provenance
                .as_ref()
                .is_some_and(|provenance| provenance.command_id == fixture_uuid(ASK))
        })
        .expect("ai_receipt: the answered turn")
        .answer_ref
        .content_id;
    let first_summary = compose_summary(&ports, &human(owner), summary_request(turn))
        .await
        .expect("ai_receipt: the share summary");
    let first_unrelated = ask_question(
        &ports,
        &human(reader),
        ask_request(READER_SESSION, UNRELATED_ASK, UNRELATED_QUESTION),
    )
    .await
    .expect("ai_receipt: the unrelated question");
    assert!(
        carries(&first_ask, M1) && carries(&first_summary, M2) && carries(&first_unrelated, M3),
        "ai_receipt: each command answered with its own marker"
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 3);
    let first = (
        first_ask.clone(),
        first_summary.clone(),
        first_unrelated.clone(),
    );

    // (1) A new receipt holds the reference of the output, not its text.
    let stored = stored_receipts(h).await;
    let ask_receipt = receipt_of(&stored, ASK, "AskQuestion", "(1)").to_vec();
    let summary_receipt = receipt_of(&stored, SUMMARY, "ComposeSummary", "(1)").to_vec();
    let unrelated_receipt = receipt_of(&stored, UNRELATED_ASK, "AskQuestion", "(1)").to_vec();
    for (label, bytes) in [
        ("AskQuestion", &ask_receipt),
        ("ComposeSummary", &summary_receipt),
    ] {
        for marker in [M1, M2] {
            assert!(
                !holds(bytes, marker),
                "ai_receipt: (1) the {label} receipt holds the answer text {marker}"
            );
        }
        let keys: std::collections::BTreeMap<String, serde::de::IgnoredAny> =
            serde_json::from_slice(bytes)
                .unwrap_or_else(|error| panic!("ai_receipt: (1) the {label} receipt: {error}"));
        assert!(
            keys.contains_key("output"),
            "ai_receipt: (1) the {label} receipt names its output"
        );
        assert!(
            !keys.contains_key("answer"),
            "ai_receipt: (1) the {label} receipt has an answer key"
        );
        let named: crate::services::answer_receipt::AnswerReceipt = serde_json::from_slice(bytes)
            .unwrap_or_else(|error| panic!("ai_receipt: (1) the {label} receipt: {error}"));
        assert!(
            named.output.is_some() && named.answer.is_none(),
            "ai_receipt: (1) the {label} receipt is the reference-only form"
        );
    }
    transcript.push_str("ai_receipt_new: ask summary output_reference_only\n");

    // (2) The same commands again give the same results and write nothing.
    let before = counts(&p, &model, &commit).await;
    let again = resend(&ports, owner, reader, turn, "(2)").await;
    assert_eq!(
        again, first,
        "ai_receipt: (2) a replay returns the first results"
    );
    assert_eq!(
        counts(&p, &model, &commit).await,
        before,
        "ai_receipt: (2) a replay calls no model and writes no event or body"
    );
    assert_eq!(
        stored_receipts(h).await,
        stored,
        "ai_receipt: (2) a replay leaves the receipts as they were"
    );
    transcript.push_str("ai_receipt_replay: same model=0 events=0 bodies=0\n");

    // (3) Receipts of an earlier release hold the text. They replay the same
    // before the conversion, and the start-up conversion turns them into the
    // reference-only form without touching an unrelated receipt.
    h.overwrite_receipt(fixture_uuid(ASK), legacy_receipt(&first_ask))
        .await;
    h.overwrite_receipt(fixture_uuid(SUMMARY), legacy_receipt(&first_summary))
        .await;
    let legacy = stored_receipts(h).await;
    assert!(
        holds(receipt_of(&legacy, ASK, "AskQuestion", "(3)"), M1)
            && holds(receipt_of(&legacy, SUMMARY, "ComposeSummary", "(3)"), M2),
        "ai_receipt: (3) the fixture receipts hold the answers"
    );
    let before = counts(&p, &model, &commit).await;
    assert_eq!(
        resend(&ports, owner, reader, turn, "(3) before").await,
        first,
        "ai_receipt: (3) a legacy receipt replays the same result before the conversion"
    );
    h.upgrade_stored_receipts().await;
    let converted = stored_receipts(h).await;
    for (label, command, command_type, reference_form) in [
        ("AskQuestion", ASK, "AskQuestion", &ask_receipt),
        (
            "ComposeSummary",
            SUMMARY,
            "ComposeSummary",
            &summary_receipt,
        ),
    ] {
        let bytes = receipt_of(&converted, command, command_type, "(3) after");
        for marker in [M1, M2] {
            assert!(
                !holds(bytes, marker),
                "ai_receipt: (3) the converted {label} receipt holds {marker}"
            );
        }
        assert_eq!(
            bytes,
            reference_form.as_slice(),
            "ai_receipt: (3) the converted {label} receipt is the reference-only form"
        );
    }
    assert_eq!(
        receipt_of(&converted, UNRELATED_ASK, "AskQuestion", "(3) after"),
        unrelated_receipt.as_slice(),
        "ai_receipt: (3) the conversion leaves the unrelated receipt as it was"
    );
    assert_eq!(
        resend(&ports, owner, reader, turn, "(3) after").await,
        first,
        "ai_receipt: (3) a converted receipt replays the same result"
    );
    assert_eq!(
        counts(&p, &model, &commit).await,
        before,
        "ai_receipt: (3) neither replay calls a model or writes an event or body"
    );
    transcript
        .push_str("ai_receipt_legacy: replay_same converted reference_only unrelated_unchanged\n");

    // (4) After the request, the same commands give withheld answers.
    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder
        .init(Uuid::from_u128(0x8a01))
        .await
        .expect("ai_receipt: record genesis");
    let rig = Rig {
        commit: p.commit.clone(),
        workbench: p.workbench.clone(),
        access: p.access.clone(),
        content: p.content.clone(),
        recorder,
        ids: Arc::new(FakeId::new(0x8a_7000, 0x8a_7000)),
    };
    rig.send(owner, DELETE_COMMAND, delete(MATERIAL))
        .await
        .expect("ai_receipt: the registrant asks for the deletion");
    let (cause, _) = request_event(&p, MATERIAL)
        .await
        .expect("ai_receipt: the request is in the stream");
    let before = counts(&p, &model, &commit).await;
    let (ask, summary, unrelated) = resend(&ports, owner, reader, turn, "(4)").await;
    assert_withheld(&ask, &first_ask, &[M1, M2], "(4) the question");
    assert_withheld(&summary, &first_summary, &[M1, M2], "(4) the summary");
    assert_eq!(
        unrelated, first_unrelated,
        "ai_receipt: (4) the unrelated command is not withheld"
    );
    assert_eq!(
        counts(&p, &model, &commit).await,
        before,
        "ai_receipt: (4) a replay after the request calls no model and writes no event or body"
    );
    transcript.push_str(
        "ai_receipt_requested: ask summary withheld unrelated_same model=0 events=0 bodies=0\n",
    );

    // (5) After the removal pass no stored column holds either answer, and
    // the unrelated receipt and its replay are as they were.
    let eraser = h.content_eraser().await;
    let report = removal_pass(&p, eraser.as_ref(), cause).await;
    assert!(
        report.texts_removed(),
        "ai_receipt: (5) the removal pass confirmed the texts"
    );
    for marker in [M1, M2] {
        assert_eq!(
            h.holders_of(marker).await,
            Vec::<String>::new(),
            "ai_receipt: (5) {marker} is still stored"
        );
    }
    let after_erase = stored_receipts(h).await;
    for (command, command_type) in [(ASK, "AskQuestion"), (SUMMARY, "ComposeSummary")] {
        let bytes = receipt_of(&after_erase, command, command_type, "(5)");
        assert!(
            !holds(bytes, M1) && !holds(bytes, M2),
            "ai_receipt: (5) the {command_type} receipt holds an answer"
        );
    }
    assert_eq!(
        receipt_of(&after_erase, UNRELATED_ASK, "AskQuestion", "(5)"),
        unrelated_receipt.as_slice(),
        "ai_receipt: (5) the unrelated receipt is as it was"
    );
    let before = counts(&p, &model, &commit).await;
    let (ask, summary, unrelated) = resend(&ports, owner, reader, turn, "(5)").await;
    assert_withheld(&ask, &first_ask, &[M1, M2], "(5) the question");
    assert_withheld(&summary, &first_summary, &[M1, M2], "(5) the summary");
    assert_eq!(
        unrelated, first_unrelated,
        "ai_receipt: (5) the unrelated replay is as it was"
    );
    assert_eq!(
        counts(&p, &model, &commit).await,
        before,
        "ai_receipt: (5) a replay after the removal calls no model and writes no event or body"
    );
    transcript.push_str("ai_receipt_erased: holders=none unrelated_unchanged replay_withheld\n");

    // (6) A receipt that holds the text again after the removal (a release
    // that does not know the form wrote it) is not a removal: completion
    // reports it, and the same pass takes it out.
    h.overwrite_receipt(fixture_uuid(ASK), legacy_receipt(&first_ask))
        .await;
    let planted = stored_receipts(h).await;
    assert!(
        holds(receipt_of(&planted, ASK, "AskQuestion", "(6)"), M1),
        "ai_receipt: (6) the planted receipt holds the answer"
    );
    let blocked = status_of(h, &p, cause).await;
    assert!(
        blocked.blockers.contains(&Blocker::TextsNotRemoved) && !blocked.texts_removed,
        "ai_receipt: (6) the planted receipt is reported as a text not removed: {:?}",
        blocked.blockers
    );
    assert!(
        !blocked.complete(),
        "ai_receipt: (6) the request is not complete with a receipt that holds the text"
    );
    let retry = removal_pass(&p, eraser.as_ref(), cause).await;
    assert!(
        retry.texts_removed(),
        "ai_receipt: (6) the retried pass confirmed the texts"
    );
    let cleaned = stored_receipts(h).await;
    assert!(
        !holds(receipt_of(&cleaned, ASK, "AskQuestion", "(6) retry"), M1),
        "ai_receipt: (6) the planted receipt still holds the answer after the retry"
    );
    assert_eq!(
        h.holders_of(M1).await,
        Vec::<String>::new(),
        "ai_receipt: (6) {M1} is still stored after the retry"
    );
    let cleared = status_of(h, &p, cause).await;
    assert!(
        !cleared.blockers.contains(&Blocker::TextsNotRemoved) && cleared.texts_removed,
        "ai_receipt: (6) the retried pass still leaves a text not removed: {:?}",
        cleared.blockers
    );
    assert_eq!(
        receipt_of(&cleaned, UNRELATED_ASK, "AskQuestion", "(6) retry"),
        unrelated_receipt.as_slice(),
        "ai_receipt: (6) the unrelated receipt is as it was"
    );
    transcript.push_str("ai_receipt_resurrected: texts_not_removed retry_converted blocker_gone\n");

    // (6b) The conversion in the removal is limited to the receipts of the
    // erased outputs: an unrelated receipt that holds its answer inline keeps
    // its bytes through the same pass, and is not a text the request left.
    let erased_output = owner_view
        .turns
        .iter()
        .find(|candidate| candidate.answer_ref.content_id == turn)
        .expect("ai_receipt: (6b) the erased turn")
        .answer_ref
        .clone();
    let unrelated_legacy = legacy_receipt(&first_unrelated);
    h.overwrite_receipt(fixture_uuid(UNRELATED_ASK), unrelated_legacy.clone())
        .await;
    let again_pass = removal_pass(&p, eraser.as_ref(), cause).await;
    assert!(
        again_pass.texts_removed(),
        "ai_receipt: (6b) the pass confirmed the texts beside an unrelated inline receipt"
    );
    let beside = stored_receipts(h).await;
    let unrelated_now = receipt_of(&beside, UNRELATED_ASK, "AskQuestion", "(6b)");
    assert_eq!(
        unrelated_now,
        unrelated_legacy.as_slice(),
        "ai_receipt: (6b) the pass rewrote a receipt of an output it did not erase"
    );
    assert!(
        holds(unrelated_now, M3),
        "ai_receipt: (6b) the unrelated receipt lost its answer"
    );
    assert_eq!(
        eraser
            .answer_receipt_bodies(&[erased_output])
            .await
            .expect("ai_receipt: (6b) the receipts are read"),
        Vec::<ContentRef>::new(),
        "ai_receipt: (6b) a receipt still holds an erased answer"
    );
    h.overwrite_receipt(fixture_uuid(UNRELATED_ASK), unrelated_receipt.clone())
        .await;
    transcript.push_str("ai_receipt_scoped: unrelated_inline_kept erased_outputs_clear\n");

    // (7) A receipt that holds an answer but whose commit recorded no output
    // cannot be attributed: the removal and the check fail on it, and neither
    // changes anything. A probe body committed with it shows the removal did
    // not run for the references it was asked about.
    let probe = reference(0x8a7f0, 1);
    let probe_body = "a body that carries no marker";
    let unattributed_key = fixture_uuid(0x8a304);
    let mut unattributed_answer = ModelAnswer::withheld();
    unattributed_answer.stale.clear();
    unattributed_answer.evidence = vec![format!("Finding {M4}")];
    let unattributed_bytes = legacy_receipt(&AiSessionResult {
        session_id: OWNER_SESSION,
        topic_id: TOPIC,
        remaining: 1,
        answer: Some(unattributed_answer),
        facilitation_mode: None,
        cursor: String::new(),
    });
    let mut unattributed = batch(owner, 0x8a700, &[(Uuid::from_u128(0x8a701), 0, 1)]);
    unattributed.content_writes = vec![ContentWrite {
        reference: probe.clone(),
        body: probe_body.into(),
    }];
    unattributed.idempotency.key = IdempotencyKey {
        principal_id: owner,
        command_type: "AskQuestion".into(),
        scope_marker: "ai-receipt-unattributed".into(),
        key: unattributed_key,
    };
    unattributed.idempotency.result_bytes = unattributed_bytes.clone();
    p.commit
        .commit(unattributed)
        .await
        .expect("ai_receipt: (7) the unattributable receipt is committed");
    let before_probe = stored_receipts(h).await;
    assert!(
        holds(
            receipt_of(&before_probe, 0x8a304, "AskQuestion", "(7) fixture"),
            M4
        ),
        "ai_receipt: (7) the fixture receipt holds its answer"
    );
    assert!(
        eraser
            .erase(cause, std::slice::from_ref(&probe))
            .await
            .is_err(),
        "ai_receipt: (7) erase succeeded with a receipt it cannot attribute"
    );
    assert_eq!(
        p.content
            .get(&probe)
            .await
            .expect("ai_receipt: (7) probe read"),
        Some(probe_body.to_owned()),
        "ai_receipt: (7) the failed erase removed the probe body"
    );
    assert!(
        eraser
            .erased(std::slice::from_ref(&probe))
            .await
            .expect("ai_receipt: (7) erasure records read")
            .is_empty(),
        "ai_receipt: (7) the failed erase left an erasure record"
    );
    assert!(
        eraser.answer_receipt_bodies(&[probe]).await.is_err(),
        "ai_receipt: (7) the check answered with a receipt it cannot attribute"
    );
    let after_probe = stored_receipts(h).await;
    assert_eq!(
        receipt_of(&after_probe, 0x8a304, "AskQuestion", "(7) after"),
        unattributed_bytes.as_slice(),
        "ai_receipt: (7) the unattributable receipt changed"
    );
    for (key, stored_before) in &before_probe {
        assert_eq!(
            after_probe.get(key),
            Some(stored_before),
            "ai_receipt: (7) another receipt changed ({})",
            stored_before.0
        );
    }
    assert_eq!(
        after_probe.len(),
        before_probe.len(),
        "ai_receipt: (7) a receipt appeared or disappeared"
    );
    assert_eq!(
        receipt_of(&after_probe, UNRELATED_ASK, "AskQuestion", "(7) after"),
        unrelated_receipt.as_slice(),
        "ai_receipt: (7) the unrelated receipt is as it was"
    );
    for (key, stored_cleaned) in &cleaned {
        assert_eq!(
            after_probe.get(key),
            Some(stored_cleaned),
            "ai_receipt: (7) a cleaned receipt changed ({})",
            stored_cleaned.0
        );
    }
    transcript.push_str("ai_receipt_unattributed: erase_refused check_refused nothing_changed\n");
}

/// Independently runnable contract of the receipts of the AI commands that
/// answer: reference only, converted on start, and removed with the answer.
/// Run on its own like the deletion contract, for the same stack-size reason.
pub async fn run_ai_receipt(h: &impl PersistenceHarness) -> String {
    let accounts = h.fixture_principals();
    let owner = accounts[0];
    let reader = accounts
        .iter()
        .copied()
        .find(|account| *account != owner)
        .unwrap_or(Uuid::from_u128(0x8af02));
    let mut transcript = String::new();
    Box::pin(ai_receipt(h, owner, reader, &mut transcript)).await;
    transcript
}
