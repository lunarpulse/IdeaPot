// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-08 identities, serialized privacy, and reflected-read delivery.
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    canonicalize, handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentRef, ContentStorePort,
    ContentWrite, DomainEvent, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord,
    MembershipAction, MembershipRequest, OpenTopicRequest, PortError, Principal,
    RecordedDomainEvent, TopicMemberRelated, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, read_topic_agreement_reflected, submit_agreement},
    app_state::{init_app_state, AppState},
};
use ideapot_wire::{agreement::*, workbench::WorkbenchResultWire, ReflectedReadWire};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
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
    action: AgreementActionWire,
) -> Result<WorkbenchResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_agreement(AgreementCommandWire {
            command_id: Uuid::now_v7(),
            topic_id,
            action,
        }),
    )
    .await
}

fn propose(version: u64, wording: &str) -> AgreementActionWire {
    AgreementActionWire::ProposeDecision {
        topic_version: version,
        wording: wording.into(),
        conditions: String::new(),
        uncertainty: String::new(),
        premises: Vec::new(),
    }
}
fn statement(
    version: u64,
    wording_version: u64,
    reason: &str,
    audience: &str,
) -> AgreementActionWire {
    AgreementActionWire::RecordDecisionStatement {
        topic_version: version,
        wording_version,
        position: "Hold".into(),
        reason: reason.into(),
        audience: audience.into(),
    }
}
async fn view(who: Uuid, topic: Uuid) -> TopicAgreementWire {
    with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string()))
        .await
        .expect("agreement view")
}
async fn relate(store: &MemoryCommitPort, owner: Uuid, topic: Uuid, member: Uuid) {
    let version = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .facts
        .version;
    let reference = ContentRef {
        content_id: Uuid::now_v7(),
        version: 1,
    };
    let event = DomainEvent::TopicMemberRelated(TopicMemberRelated {
        schema_version: 1,
        topic_id: topic,
        member_id: member,
        reason: reference.clone(),
    });
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: topic,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(9000 + u128::from(version)),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: actor(owner).actor,
                    recorded_at: 1_700_000_000_000,
                    stream_id: topic,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![ContentWrite {
                reference,
                body: "Decision participant".into(),
            }],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: owner,
                    command_type: "FixtureRelation".into(),
                    scope_marker: topic.to_string(),
                    key: Uuid::now_v7(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("relate fixture member");
}

#[tokio::test]
async fn agreement_delivery_preserves_serialized_privacy_pending_retry_and_revocation() {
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
            title: "Agreement topic".into(),
            purpose: "Compare wording".into(),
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

    use ideapot_application::ports::CursorTokenPort;
    let codec = ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32]);
    relate(store.as_ref(), owner, topic, owner).await;
    relate(store.as_ref(), owner, topic, member).await;
    let observer = Uuid::from_u128(23);
    store.set_handle(observer, "observer");
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        MembershipRequest {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            member_id: observer,
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("admit non-related observer");
    let initial = view(owner, topic).await;
    assert!(initial.decision.is_none());
    assert_eq!(
        initial.consensus.block_reason.as_deref(),
        Some("NoDecision")
    );
    with_request_principal(
        Some(actor(owner)),
        ideapot_web::understanding::submit_understanding(
            ideapot_wire::understanding::UnderstandingCommandWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                action: ideapot_wire::understanding::UnderstandingActionWire::PoseKeyQuestion {
                    question: "Which input comes first?".into(),
                },
            },
        ),
    )
    .await
    .expect("key question");
    let version = view(owner, topic).await.topic_version;
    with_request_principal(
        Some(actor(owner)),
        ideapot_web::understanding::submit_understanding(
            ideapot_wire::understanding::UnderstandingCommandWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                action: ideapot_wire::understanding::UnderstandingActionWire::RecordAlignment {
                    topic_version: version,
                    answers: vec![],
                    reason: "SECRET_ALIGNMENT_REASON".into(),
                    personal: None,
                },
            },
        ),
    )
    .await
    .expect("private held understanding");
    let proposal = AgreementCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: propose(version, "Use the reviewed decision"),
    };
    let before = store.event_count();
    let proposed = with_request_principal(Some(actor(owner)), submit_agreement(proposal.clone()))
        .await
        .expect("propose wording");
    assert_eq!(store.event_count(), before + 1);
    assert_eq!(
        with_request_principal(Some(actor(owner)), submit_agreement(proposal.clone()))
            .await
            .expect("proposal receipt"),
        proposed
    );
    assert_eq!(store.event_count(), before + 1);
    submit(
        owner,
        topic,
        statement(version, 1, "SECRET_ONLY_ME_REASON", "Holder"),
    )
    .await
    .expect("private statement");
    submit(
        member,
        topic,
        statement(version, 1, "Shared decision reason", "RelatedMembers"),
    )
    .await
    .expect("related-visible statement");
    // Re-statements retain history, whose reasons need the same filtering.
    submit(
        owner,
        topic,
        statement(version, 1, "SECRET_OLDER_REASON", "Holder"),
    )
    .await
    .expect("repeat private statement");
    let own = view(owner, topic).await;
    let own_json = serde_json::to_string(&own).expect("own DTO");
    assert!(own_json.contains("SECRET_ONLY_ME_REASON"));
    assert!(own_json.contains("SECRET_OLDER_REASON"));
    let observer_view = view(observer, topic).await;
    assert!(!observer_view.viewer_related);
    let observer_json = serde_json::to_string(&observer_view).expect("non-related member DTO");
    assert!(!observer_json.contains("SECRET_"));
    // A decision without premises in a topic without claims keeps the pre-premise keys.
    for json in [&own_json, &observer_json] {
        assert!(!json.contains("premise"), "{json}");
    }
    assert!(!observer_json.contains("Shared decision reason"));
    assert!(observer_view.related_members.iter().all(|row| row
        .statement
        .as_ref()
        .is_none_or(|statement| statement.reason.is_none())));
    let member_view = view(member, topic).await;
    let serialized = serde_json::to_string(&member_view).expect("member DTO");
    assert!(!serialized.contains("SECRET_"));
    assert!(serialized.contains("Shared decision reason"));
    assert!(!serialized.contains(&proposed.target_id.to_string()));
    // Without an official record the S-08 JSON keeps its earlier key set.
    assert!(member_view.official.is_none());
    assert!(!serialized.contains("\"official\""));
    let owner_row = member_view
        .related_members
        .iter()
        .find(|row| row.handle == "junho")
        .expect("owner row");
    assert_eq!(
        owner_row
            .statement
            .as_ref()
            .expect("public statement metadata")
            .position,
        "Hold"
    );
    assert!(owner_row
        .statement
        .as_ref()
        .expect("statement")
        .reason
        .is_none());
    assert_eq!(
        owner_row.understanding,
        DecisionUnderstandingWire::NotVisible
    );
    assert_eq!(member_view.consensus.hold, 2);
    assert_eq!(member_view.consensus.outcome, "NotConsensus");

    let reflected = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .authorization_position;
    let future = codec
        .encode(LedgerPosition(reflected.0 + 1))
        .expect("future cursor");
    let pending = with_request_principal(
        Some(actor(member)),
        read_topic_agreement_reflected(topic.to_string(), Some(future.clone())),
    )
    .await
    .expect("pending response");
    assert_eq!(
        serde_json::to_value(pending).expect("pending DTO"),
        serde_json::json!({"status":"pending"})
    );
    let ready = with_request_principal(
        Some(actor(member)),
        read_topic_agreement_reflected(
            topic.to_string(),
            Some(codec.encode(reflected).expect("cursor")),
        ),
    )
    .await
    .expect("ready response");
    let ReflectedReadWire::Ready { value, cursor } = ready else {
        panic!("ready read")
    };
    assert_eq!(value, member_view);
    assert_eq!(codec.decode(&cursor).expect("opaque cursor"), reflected);
    submit(
        owner,
        topic,
        statement(version, 1, "SECRET_CATCHUP_REASON", "Holder"),
    )
    .await
    .expect("advance reflection");
    let caught_up = with_request_principal(
        Some(actor(member)),
        read_topic_agreement_reflected(topic.to_string(), Some(future.clone())),
    )
    .await
    .expect("caught up");
    let ReflectedReadWire::Ready { value, .. } = caught_up else {
        panic!("minimum must become ready")
    };
    assert!(!serde_json::to_string(&value)
        .expect("caught-up DTO")
        .contains("SECRET_"));
    for token in [
        "invalid".to_owned(),
        codec
            .encode(LedgerPosition(0))
            .expect("cursor")
            .chars()
            .rev()
            .collect(),
        ideapot_adapters::cursor::ChaChaCursorToken::new([2; 32])
            .encode(reflected)
            .expect("foreign cursor"),
    ] {
        let error = with_request_principal(
            Some(actor(member)),
            read_topic_agreement_reflected(topic.to_string(), Some(token)),
        )
        .await
        .expect_err("invalid cursor");
        assert_eq!(
            error.to_string(),
            dioxus::prelude::ServerFnError::new("request failed").to_string()
        );
    }

    let missing = Uuid::now_v7();
    let not_found = dioxus::prelude::ServerFnError::new("not found").to_string();
    for target in [
        topic.to_string(),
        missing.to_string(),
        "malformed-topic-id".into(),
    ] {
        assert_eq!(
            with_request_principal(Some(actor(outsider)), read_topic_agreement(target.clone()))
                .await
                .expect_err("denied or missing")
                .to_string(),
            not_found
        );
        assert_eq!(
            with_request_principal(
                Some(actor(outsider)),
                read_topic_agreement_reflected(target, Some(future.clone()))
            )
            .await
            .expect_err("denial must precede pending")
            .to_string(),
            not_found
        );
    }
    let before = store.event_count();
    for action in [
        propose(version, "Forbidden proposal"),
        AgreementActionWire::ReviseDecision {
            topic_version: version,
            wording_version: 1,
            wording: "Forbidden revision".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            reason: "Forbidden reason".into(),
            premises: Vec::new(),
        },
        statement(version, 1, "Forbidden statement", "RelatedMembers"),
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

    // Every command kind recovers its original receipt before stale-version validation.
    let mut retry_requests = vec![proposal];
    retry_requests.push(AgreementCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: statement(version, 1, "Retryable statement", "Holder"),
    });
    retry_requests.push(AgreementCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: AgreementActionWire::ReviseDecision {
            topic_version: version,
            wording_version: 1,
            wording: "Revised decision".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            reason: "New evidence".into(),
            premises: Vec::new(),
        },
    });
    for request in retry_requests.iter().cloned() {
        let first = with_request_principal(Some(actor(owner)), submit_agreement(request.clone()))
            .await
            .expect("commit or recover");
        let before = store.event_count();
        assert_eq!(
            with_request_principal(Some(actor(owner)), submit_agreement(request.clone()))
                .await
                .expect("receipt"),
            first
        );
        assert_eq!(store.event_count(), before);
        let mut altered = request;
        match &mut altered.action {
            AgreementActionWire::ProposeDecision { wording, .. } => wording.push_str(" altered"),
            AgreementActionWire::ReviseDecision { reason, .. }
            | AgreementActionWire::RecordDecisionStatement { reason, .. } => {
                reason.push_str(" altered")
            }
        }
        assert_eq!(
            with_request_principal(Some(actor(owner)), submit_agreement(altered))
                .await
                .expect_err("different payload")
                .to_string(),
            dioxus::prelude::ServerFnError::new(
                "Context changed since you loaded it; reload to compare"
            )
            .to_string()
        );
        assert_eq!(store.event_count(), before);
    }
    assert_eq!(
        with_request_principal(
            Some(actor(owner)),
            submit_agreement(AgreementCommandWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                action: statement(version, 1, "Stale wording", "Holder")
            })
        )
        .await
        .expect_err("stale wording")
        .to_string(),
        dioxus::prelude::ServerFnError::new(
            "Context changed since you loaded it; reload to compare"
        )
        .to_string()
    );
    let before = store.event_count();
    for request in retry_requests {
        with_request_principal(Some(actor(owner)), submit_agreement(request))
            .await
            .expect("recover earlier command after wording advanced");
    }
    assert_eq!(store.event_count(), before);
    let uncertain = AgreementCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: statement(version, 2, "Committed despite lost reply", "Holder"),
    };
    let before = store.event_count();
    commit.lose_reply.store(true, Ordering::SeqCst);
    let _ = with_request_principal(Some(actor(owner)), submit_agreement(uncertain.clone()))
        .await
        .expect_err("lost acknowledgement");
    assert_eq!(store.event_count(), before + 1);
    submit(
        owner,
        topic,
        AgreementActionWire::ReviseDecision {
            topic_version: version,
            wording_version: 2,
            wording: "Third wording".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            reason: "Compare again".into(),
            premises: Vec::new(),
        },
    )
    .await
    .expect("advance wording after lost reply");
    let recovered = with_request_principal(Some(actor(owner)), submit_agreement(uncertain.clone()))
        .await
        .expect("recover lost reply");
    assert_eq!(
        with_request_principal(Some(actor(owner)), submit_agreement(uncertain.clone()))
            .await
            .expect("same receipt"),
        recovered
    );
    assert_eq!(store.event_count(), before + 2);

    // The content port pauses after initial authorization; revocation must discard the DTO.
    content.pause.store(true, Ordering::SeqCst);
    let pending_read = tokio::spawn(with_request_principal(
        Some(actor(member)),
        read_topic_agreement(topic.to_string()),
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
    .expect_err("discard revoked DTO");
    assert_eq!(revoked.to_string(), not_found);
    assert_eq!(
        with_request_principal(
            Some(actor(member)),
            read_topic_agreement_reflected(topic.to_string(), None)
        )
        .await
        .expect_err("former member")
        .to_string(),
        not_found
    );
}
