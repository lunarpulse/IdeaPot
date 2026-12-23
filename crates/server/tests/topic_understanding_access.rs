// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-07 identities, serialized privacy, and reflected-read delivery.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentRef, ContentStorePort,
    IdempotencyKey, MembershipAction, MembershipRequest, OpenTopicRequest, PortError, Principal,
    WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    understanding::{
        read_topic_understanding, read_topic_understanding_reflected, submit_understanding,
    },
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{understanding::*, workbench::WorkbenchResultWire, ReflectedReadWire};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use support::refusal::refusal;
use tokio::sync::Notify;

struct PausedContent {
    store: Arc<MemoryCommitPort>,
    pause: AtomicBool,
    entered: Notify,
    release: Notify,
}
#[async_trait]
impl ContentStorePort for PausedContent {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if self.pause.swap(false, Ordering::SeqCst) {
            self.entered.notify_one();
            self.release.notified().await;
        }
        self.store.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
}
// Model a committed transaction whose delivery acknowledgement was lost. The
// retry must find its receipt before consulting the now-stale topic version.
struct LostReplyCommit {
    store: Arc<MemoryCommitPort>,
    lose_reply: AtomicBool,
}
#[async_trait]
impl CommitPort for LostReplyCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.store.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.store
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.store.lookup_idempotent(key, digest).await
    }
    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let receipt = self.store.commit(batch).await?;
        if self.lose_reply.swap(false, Ordering::SeqCst) {
            return Err(PortError::Unavailable(
                "delivery acknowledgement lost".into(),
            ));
        }
        Ok(receipt)
    }
}
fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}
async fn submit(
    who: Uuid,
    topic_id: Uuid,
    action: UnderstandingActionWire,
) -> Result<WorkbenchResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_understanding(UnderstandingCommandWire {
            command_id: Uuid::now_v7(),
            topic_id,
            action,
        }),
    )
    .await
}
fn answer(question_id: Uuid, text: &str) -> KeyQuestionAnswerInputWire {
    KeyQuestionAnswerInputWire {
        question_id,
        answer: text.into(),
        meaning_unclear: false,
    }
}
fn check(
    version: u64,
    answers: Vec<KeyQuestionAnswerInputWire>,
    reason: &str,
) -> UnderstandingActionWire {
    UnderstandingActionWire::RecordAlignment {
        topic_version: version,
        answers,
        reason: reason.into(),
        personal: None,
    }
}
fn stance(version: u64, position: &str, reason: &str, audience: &str) -> UnderstandingActionWire {
    UnderstandingActionWire::RecordStance {
        topic_version: version,
        position: position.into(),
        reason: reason.into(),
        audience: audience.into(),
    }
}

#[tokio::test]
async fn understanding_delivery_preserves_serialized_privacy_identity_pending_retry_and_revocation()
{
    let owner = Uuid::from_u128(20);
    let member = Uuid::from_u128(21);
    let outsider = Uuid::from_u128(22);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(member, "jimin");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Understanding topic".into(),
            purpose: "Compare interpretations".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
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
    let content = Arc::new(PausedContent {
        store: store.clone(),
        pause: AtomicBool::new(false),
        entered: Notify::new(),
        release: Notify::new(),
    });
    let commit = Arc::new(LostReplyCommit {
        store: store.clone(),
        lose_reply: AtomicBool::new(false),
    });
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
        topic_commit: Some(commit.clone()),
        topic_content: Some(content.clone()),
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
    use ideapot_application::ports::CursorTokenPort;
    let codec = ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32]);
    let empty = with_request_principal(
        Some(actor(owner)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("empty understanding");
    assert!(empty.key_questions.is_empty());
    assert!(empty.my_checks.is_empty());
    assert!(empty.my_stances.is_empty());
    assert!(empty.shared_stances.is_empty());
    let initial_version = empty.topic_version;
    let first = submit(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "First visible question".into(),
        },
    )
    .await
    .expect("first question")
    .target_id;
    let second = submit(
        member,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Second visible question".into(),
        },
    )
    .await
    .expect("second question")
    .target_id;
    let version = initial_version + 2;
    let held = submit(
        owner,
        topic,
        check(
            version,
            vec![answer(first, "SECRET_HELD_ANSWER")],
            "SECRET_HELD_REASON",
        ),
    )
    .await
    .expect("held check")
    .target_id;
    let aligned = submit(
        owner,
        topic,
        check(
            version,
            vec![
                answer(second, "SECRET_SECOND_ANSWER"),
                answer(first, "SECRET_FIRST_ANSWER"),
            ],
            "SECRET_ALIGNED_REASON",
        ),
    )
    .await
    .expect("aligned check")
    .target_id;
    let shared = submit(
        owner,
        topic,
        stance(
            version,
            "Oppose",
            "Visible shared stance reason",
            "TopicMembers",
        ),
    )
    .await
    .expect("shared stance")
    .target_id;
    let private = submit(
        owner,
        topic,
        stance(
            version,
            "Undecided",
            "SECRET_PRIVATE_STANCE_REASON",
            "Holder",
        ),
    )
    .await
    .expect("private stance")
    .target_id;
    let owner_view = with_request_principal(
        Some(actor(owner)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("owner view");
    assert_eq!(owner_view.schema_version, 1);
    assert_eq!(owner_view.topic_version, version);
    assert_eq!(
        owner_view
            .my_checks
            .iter()
            .map(|c| c.alignment_id)
            .collect::<Vec<_>>(),
        vec![aligned, held]
    );
    assert_eq!(owner_view.my_checks[0].outcome, "Aligned");
    assert_eq!(owner_view.my_checks[1].outcome, "Held");
    assert_eq!(owner_view.my_checks[1].answers[1].answer, None);
    assert_eq!(
        owner_view
            .my_stances
            .iter()
            .map(|s| s.stance_id)
            .collect::<Vec<_>>(),
        vec![private, shared]
    );
    assert_eq!(owner_view.my_stances[0].position, "Undecided");
    assert!(owner_view.shared_stances.is_empty());
    let member_view = with_request_principal(
        Some(actor(member)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("member view");
    assert_eq!(
        member_view
            .key_questions
            .iter()
            .map(|q| q.posed_by.as_str())
            .collect::<Vec<_>>(),
        vec!["junho", "jimin"]
    );
    assert!(member_view.my_checks.is_empty());
    assert!(member_view.my_stances.is_empty());
    assert_eq!(member_view.shared_stances.len(), 1);
    let visible = &member_view.shared_stances[0];
    assert_eq!(visible.stance_id, shared);
    assert_eq!(visible.member, "junho");
    assert_eq!(visible.position, "Oppose");
    assert_eq!(visible.reason, "Visible shared stance reason");
    assert_eq!(visible.topic_version, version);
    assert_eq!(visible.recorded_at_micros, 1_700_000_000_000_000);
    let serialized = serde_json::to_string(&member_view).expect("authorized DTO serializes");
    for forbidden in [
        held.to_string(),
        aligned.to_string(),
        private.to_string(),
        "SECRET_HELD_ANSWER".into(),
        "SECRET_HELD_REASON".into(),
        "SECRET_FIRST_ANSWER".into(),
        "SECRET_SECOND_ANSWER".into(),
        "SECRET_ALIGNED_REASON".into(),
        "SECRET_PRIVATE_STANCE_REASON".into(),
        "Undecided".into(),
        "Aligned".into(),
        "Held".into(),
        "alignment_count".into(),
        "private_stance_count".into(),
    ] {
        assert!(
            !serialized.contains(&forbidden),
            "private metadata crossed the DTO boundary: {forbidden}"
        );
    }
    let value = serde_json::to_value(&member_view).expect("wire object");
    assert_eq!(
        value.as_object().expect("object").len(),
        8,
        "no private counts or owner metadata fields"
    );
    assert_eq!(value["my_checks"], serde_json::json!([]));
    assert_eq!(value["my_stances"], serde_json::json!([]));

    let reflected = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .authorization_position;
    let pending = with_request_principal(
        Some(actor(member)),
        read_topic_understanding_reflected(
            topic.to_string(),
            Some(
                codec
                    .encode(LedgerPosition(reflected.0 + 1))
                    .expect("future cursor"),
            ),
        ),
    )
    .await
    .expect("pending response");
    assert_eq!(
        serde_json::to_value(pending).expect("pending serialization"),
        serde_json::json!({"status": "pending"})
    );
    let ready = with_request_principal(
        Some(actor(member)),
        read_topic_understanding_reflected(
            topic.to_string(),
            Some(codec.encode(reflected).expect("reflected cursor")),
        ),
    )
    .await
    .expect("ready response");
    let ReflectedReadWire::Ready { value, cursor } = ready else {
        panic!("caught-up read must be ready")
    };
    assert_eq!(value, member_view);
    assert_eq!(codec.decode(&cursor).expect("opaque cursor"), reflected);
    let ready_json = serde_json::to_string(&value).expect("ready wire");
    assert!(!ready_json.contains("SECRET_"));
    let catch_up = submit(
        owner,
        topic,
        stance(version, "Undecided", "SECRET_REFLECTION_STANCE", "Holder"),
    )
    .await
    .expect("advance the reflected position");
    let caught_up = with_request_principal(
        Some(actor(member)),
        read_topic_understanding_reflected(
            topic.to_string(),
            Some(
                codec
                    .encode(LedgerPosition(reflected.0 + 1))
                    .expect("same future cursor"),
            ),
        ),
    )
    .await
    .expect("previously pending position is now reflected");
    let ReflectedReadWire::Ready { value, cursor } = caught_up else {
        panic!("a newly reflected minimum must stop returning pending")
    };
    assert_eq!(
        codec.decode(&cursor).expect("caught-up cursor"),
        LedgerPosition(reflected.0 + 1)
    );
    let serialized = serde_json::to_string(&value).expect("caught-up wire");
    assert!(!serialized.contains("SECRET_"));
    assert!(!serialized.contains(&catch_up.target_id.to_string()));
    for token in [
        "1".to_owned(),
        "invalid".to_owned(),
        ideapot_adapters::cursor::ChaChaCursorToken::new([2; 32])
            .encode(reflected)
            .expect("foreign cursor"),
    ] {
        let error = with_request_principal(
            Some(actor(member)),
            read_topic_understanding_reflected(topic.to_string(), Some(token)),
        )
        .await
        .expect_err("invalid cursor rejected");
        assert_eq!(error.to_string(), refusal(MessageCodeWire::Unavailable));
        assert!(!error.to_string().contains("SECRET_"));
    }

    let missing = Uuid::now_v7();
    let not_found = with_request_principal(
        Some(actor(outsider)),
        read_topic_understanding(missing.to_string()),
    )
    .await
    .expect_err("missing topic")
    .to_string();
    assert_eq!(not_found, refusal(MessageCodeWire::NotFound));
    for topic_id in [
        topic.to_string(),
        missing.to_string(),
        "malformed-topic-id".into(),
    ] {
        assert_eq!(
            with_request_principal(
                Some(actor(outsider)),
                read_topic_understanding(topic_id.clone())
            )
            .await
            .expect_err("denied or missing read")
            .to_string(),
            not_found
        );
        assert_eq!(
            with_request_principal(
                Some(actor(outsider)),
                read_topic_understanding_reflected(
                    topic_id,
                    Some(
                        codec
                            .encode(LedgerPosition(reflected.0 + 1))
                            .expect("future cursor")
                    ),
                )
            )
            .await
            .expect_err("denial must not become pending")
            .to_string(),
            not_found
        );
    }
    let before = store.event_count();
    for action in [
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Forbidden question".into(),
        },
        check(version, vec![], "Forbidden check"),
        stance(version, "Support", "Forbidden stance", "TopicMembers"),
    ] {
        for target in [topic, missing] {
            assert_eq!(
                submit(outsider, target, action.clone())
                    .await
                    .expect_err("denied or missing write")
                    .to_string(),
                not_found
            );
            assert_eq!(store.event_count(), before);
        }
    }
    for action in [
        UnderstandingActionWire::PoseKeyQuestion {
            question: " \n ".into(),
        },
        check(version, vec![answer(first, "Answer")], " "),
        stance(version, "", "Missing position", "Holder"),
        stance(version, "Support", "Missing audience", ""),
        stance(version, "Support", " ", "Holder"),
    ] {
        let error = submit(owner, topic, action)
            .await
            .expect_err("invalid input rejected");
        assert_ne!(error.to_string(), not_found);
        assert_eq!(store.event_count(), before);
    }
    let unknown = submit(
        owner,
        topic,
        check(
            version,
            vec![answer(Uuid::now_v7(), "Secret forged answer")],
            "Forged check",
        ),
    )
    .await
    .expect_err("unknown question")
    .to_string();
    let duplicate = submit(
        owner,
        topic,
        check(
            version,
            vec![answer(first, "One"), answer(first, "Two")],
            "Duplicate check",
        ),
    )
    .await
    .expect_err("duplicate answer")
    .to_string();
    assert_eq!(unknown, duplicate);
    assert!(!unknown.contains("Secret forged answer"));
    assert_eq!(store.event_count(), before);

    // Extra client-supplied identity and outcome fields cannot impersonate the owner
    // or force the result. A valid command still uses only the request identity.
    let mut forged = serde_json::to_value(UnderstandingCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: check(version, vec![], "Member's own held check"),
    })
    .expect("request serialization");
    forged["member"] = serde_json::json!(owner);
    forged["outcome"] = serde_json::json!("Aligned");
    forged["action"]["RecordAlignment"]["member"] = serde_json::json!(owner);
    forged["action"]["RecordAlignment"]["outcome"] = serde_json::json!("Aligned");
    let forged: UnderstandingCommandWire =
        serde_json::from_value(forged).expect("extra fields confer no authority");
    let member_check = with_request_principal(Some(actor(member)), submit_understanding(forged))
        .await
        .expect("member check")
        .target_id;
    let member_own = with_request_principal(
        Some(actor(member)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("member's own view");
    assert_eq!(member_own.my_checks.len(), 1);
    assert_eq!(member_own.my_checks[0].alignment_id, member_check);
    assert_eq!(member_own.my_checks[0].outcome, "Held");
    assert_eq!(
        with_request_principal(
            Some(actor(owner)),
            read_topic_understanding(topic.to_string())
        )
        .await
        .expect("owner view unchanged")
        .my_checks,
        owner_view.my_checks
    );

    // Each command kind retries its exact receipt even after a topic version change.
    for command in 0..3 {
        let current = with_request_principal(
            Some(actor(owner)),
            read_topic_understanding(topic.to_string()),
        )
        .await
        .expect("current version")
        .topic_version;
        let action = match command {
            0 => UnderstandingActionWire::PoseKeyQuestion {
                question: "Retryable question".into(),
            },
            1 => check(current, vec![answer(first, "Retry answer")], "Retry check"),
            _ => stance(current, "Support", "Retry stance", "Holder"),
        };
        let request = UnderstandingCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        };
        let before = store.event_count();
        let first_result =
            with_request_principal(Some(actor(owner)), submit_understanding(request.clone()))
                .await
                .expect("first commit");
        assert_eq!(store.event_count(), before + 1);
        submit(
            member,
            topic,
            UnderstandingActionWire::PoseKeyQuestion {
                question: "Concurrent question".into(),
            },
        )
        .await
        .expect("concurrent context change");
        assert_eq!(
            with_request_principal(Some(actor(owner)), submit_understanding(request.clone()))
                .await
                .expect("retry receipt"),
            first_result
        );
        assert_eq!(store.event_count(), before + 2);
        let mut altered = request;
        match &mut altered.action {
            UnderstandingActionWire::PoseKeyQuestion { question } => question.push_str(" altered"),
            UnderstandingActionWire::RecordAlignment { reason, .. }
            | UnderstandingActionWire::RecordStance { reason, .. } => reason.push_str(" altered"),
        }
        let conflict = with_request_principal(Some(actor(owner)), submit_understanding(altered))
            .await
            .expect_err("same ID different request");
        assert_eq!(
            conflict.to_string(),
            refusal(MessageCodeWire::ContextChanged)
        );
        assert_eq!(store.event_count(), before + 2);
    }
    for action in [
        check(version, vec![], "Stale check draft"),
        stance(version, "Oppose", "Stale stance draft", "Holder"),
    ] {
        let before = store.event_count();
        let conflict = submit(owner, topic, action).await.expect_err("stale draft");
        assert_eq!(
            conflict.to_string(),
            refusal(MessageCodeWire::ContextChanged)
        );
        assert_eq!(store.event_count(), before);
    }
    let current = with_request_principal(
        Some(actor(owner)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("current snapshot")
    .topic_version;
    let uncertain = UnderstandingCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: stance(
            current,
            "Undecided",
            "Committed despite lost reply",
            "Holder",
        ),
    };
    let before = store.event_count();
    commit.lose_reply.store(true, Ordering::SeqCst);
    let unavailable =
        with_request_principal(Some(actor(owner)), submit_understanding(uncertain.clone()))
            .await
            .expect_err("lost acknowledgement");
    assert_eq!(
        unavailable.to_string(),
        refusal(MessageCodeWire::Unavailable)
    );
    assert_eq!(
        store.event_count(),
        before + 1,
        "the outcome really was committed"
    );
    submit(
        member,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Question after lost reply".into(),
        },
    )
    .await
    .expect("advance context after lost reply");
    let recovered =
        with_request_principal(Some(actor(owner)), submit_understanding(uncertain.clone()))
            .await
            .expect("same request recovers receipt");
    assert_eq!(
        with_request_principal(Some(actor(owner)), submit_understanding(uncertain))
            .await
            .expect("repeat recovered receipt"),
        recovered
    );
    assert_eq!(store.event_count(), before + 2);
    let after_recovery = with_request_principal(
        Some(actor(owner)),
        read_topic_understanding(topic.to_string()),
    )
    .await
    .expect("recovered own stance");
    assert_eq!(after_recovery.my_stances[0].stance_id, recovered.target_id);
    assert_eq!(
        after_recovery.my_stances[0].reason,
        "Committed despite lost reply"
    );

    content.pause.store(true, Ordering::SeqCst);
    let stale_read = tokio::spawn(with_request_principal(
        Some(actor(member)),
        read_topic_understanding(topic.to_string()),
    ));
    let conflict = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        content.entered.notified().await;
        submit(
            owner,
            topic,
            UnderstandingActionWire::PoseKeyQuestion {
                question: "Context changed during the read".into(),
            },
        )
        .await
        .expect("advance context while assembling a DTO");
        content.release.notify_one();
        stale_read.await.expect("join stale read")
    })
    .await
    .expect("stale read finishes")
    .expect_err("discard a mixed-version DTO");
    assert_eq!(
        conflict.to_string(),
        refusal(MessageCodeWire::ContextChanged),
    );

    // Initial authorization is insufficient if a content read overlaps revocation.
    content.pause.store(true, Ordering::SeqCst);
    let pending_read = tokio::spawn(with_request_principal(
        Some(actor(member)),
        read_topic_understanding(topic.to_string()),
    ));
    let revoked = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        content.entered.notified().await;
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
                action: MembershipAction::Remove,
            },
        )
        .await
        .expect("remove during content read");
        content.release.notify_one();
        pending_read.await.expect("join read")
    })
    .await
    .expect("revoked read finishes")
    .expect_err("discard authorized-then-revoked DTO");
    assert_eq!(revoked.to_string(), not_found);
    let removed = with_request_principal(
        Some(actor(member)),
        read_topic_understanding_reflected(topic.to_string(), None),
    )
    .await
    .expect_err("former holder cannot read own private history");
    assert_eq!(removed.to_string(), not_found);
}
