// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The model data-processing approvals' server functions against the real
//! `AppState`: only a shared administrator who is a member of the topic may
//! preview or change an approval, the recorded approver is the authenticated
//! actor whatever the request claims, a stale preview records nothing, and a
//! withdrawn or replaced approval stops the model call at once.
#![cfg(feature = "server")]
// The shared job helpers serve every access test; this one reads refusals as well as answers, so it uses only `body` and `settled`.
#[allow(dead_code)]
mod support {
    pub mod job;
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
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
    data_processing_policy::{
        apply_data_processing_change, preview_data_processing_change, read_data_processing_policy,
    },
    routes::{ask_topic_ai, open_topic_ai_session},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    ApprovalCriteriaWire, ApprovalSettingsWire, AskTopicAiRequestWire,
    DataProcessingChangeKindWire, DataProcessingChangeWire, JobFailureWire,
};
use std::sync::Arc;
use support::refusal::refusal;

const OWNER: u128 = 1;
const ADMIN: u128 = 2;
const MEMBER: u128 = 3;
const OUTSIDER: u128 = 4;

fn id(account: u128) -> Uuid {
    Uuid::from_u128(account)
}

fn actor(account: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(account).to_string(),
        },
    }
}

/// The ledger the server functions read the shared administrators from: the
/// same store the commits land in.
struct Ledger(Arc<MemoryCommitPort>);

#[async_trait]
impl LedgerReaderPort for Ledger {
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
            evidence: vec!["Approved answer".into()],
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

fn settings(model: &str) -> ApprovalSettingsWire {
    ApprovalSettingsWire {
        model_id: model.into(),
        store_responses: false,
        hosted_tools: Vec::new(),
        criteria: ApprovalCriteriaWire {
            training_use_excluded: Some(true),
            abuse_log_retention_accepted: Some(true),
            abuse_log_note: Some("Legal holds only.".into()),
            subprocessors_reviewed_on: Some("2026-12-07".into()),
        },
    }
}

fn change(
    topic: Uuid,
    settings: Option<ApprovalSettingsWire>,
    expected_version: u64,
) -> DataProcessingChangeWire {
    DataProcessingChangeWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        provider: ideapot_application::MODEL_PROVIDER.into(),
        purpose: ideapot_application::MODEL_PURPOSE.into(),
        settings,
        expected_version,
    }
}

async fn ask(who: u128, session_id: &str) -> Result<ideapot_wire::AiSessionWire, JobFailureWire> {
    let stream = with_request_principal(
        Some(actor(who)),
        ask_topic_ai(AskTopicAiRequestWire {
            session_id: session_id.into(),
            command_id: Uuid::now_v7().to_string(),
            question: "Which cohort?".into(),
            objection_id: None,
            facilitation_mode: None,
        }),
    )
    .await
    .expect("the job starts");
    support::job::settled(&support::job::body(stream).await).map_err(|(_, code)| code)
}

#[tokio::test]
async fn only_a_shared_administrator_member_changes_approvals_and_the_model_call_follows_them() {
    let store = Arc::new(MemoryCommitPort::default());
    for (account, handle) in [(OWNER, "junho"), (ADMIN, "jimin"), (MEMBER, "minseo")] {
        store.set_handle(id(account), handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(OWNER),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Approved topic".into(),
            purpose: "Model data processing".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for member in [ADMIN, MEMBER] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &actor(OWNER),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: id(member),
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("member");
    }
    designate_sharing_admin(
        SharingPolicyCommandPorts {
            commit: store.as_ref(),
            ledger: store.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(OWNER),
        id(ADMIN),
        true,
        Uuid::now_v7(),
    )
    .await
    .expect("designate");
    let (writer, _) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(Ledger(store.clone())),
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
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: Some(store.clone()),
        ai_session_read: Some(store.clone()),
        ai_model: Some(Arc::new(Model)),
        ai_model_id: Some("test-model".into()),
        ai_question_limit: Some(10),
        ai_context_input_budget: Some(1500),
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });

    // Reads: a member sees the (empty) approvals and whether the controls
    // are offered; an owner is no administrator; a non-member and an unknown
    // topic are the same refusal.
    let admin_read = with_request_principal(
        Some(actor(ADMIN)),
        read_data_processing_policy(topic.to_string()),
    )
    .await
    .expect("administrator read");
    assert!(admin_read.can_edit && admin_read.keys.is_empty());
    for (who, can_edit) in [(MEMBER, false), (OWNER, false)] {
        let read = with_request_principal(
            Some(actor(who)),
            read_data_processing_policy(topic.to_string()),
        )
        .await
        .expect("member read");
        assert_eq!(read.can_edit, can_edit, "{who}");
    }
    let mut refusals = Vec::new();
    for (who, topic) in [
        (OUTSIDER, topic),
        (ADMIN, Uuid::from_u128(999)),
        (OUTSIDER, Uuid::from_u128(999)),
    ] {
        refusals.push(
            with_request_principal(
                Some(actor(who)),
                read_data_processing_policy(topic.to_string()),
            )
            .await
            .expect_err("a non-member learns nothing")
            .to_string(),
        );
    }
    assert!(refusals
        .iter()
        .all(|text| *text == refusal(MessageCodeWire::NotFound)));
    assert!(
        refusals.windows(2).all(|pair| pair[0] == pair[1]),
        "{refusals:?}"
    );

    // Nobody but a shared administrator of the topic previews or writes, and
    // every refusal reads like an unknown topic; nothing is recorded.
    let before = store.event_count();
    let mut refusals = Vec::new();
    for who in [OWNER, MEMBER, OUTSIDER] {
        let preview = with_request_principal(
            Some(actor(who)),
            preview_data_processing_change(change(topic, Some(settings("test-model")), 0)),
        )
        .await
        .expect_err("no preview without authority");
        let write = with_request_principal(
            Some(actor(who)),
            apply_data_processing_change(change(topic, Some(settings("test-model")), 0)),
        )
        .await
        .expect_err("no write without authority");
        refusals.extend([preview.to_string(), write.to_string()]);
    }
    let unknown = with_request_principal(
        Some(actor(ADMIN)),
        apply_data_processing_change(change(
            Uuid::from_u128(999),
            Some(settings("test-model")),
            0,
        )),
    )
    .await
    .expect_err("an unknown topic")
    .to_string();
    assert!(
        refusals.iter().all(|text| *text == unknown),
        "{refusals:?} {unknown}"
    );
    assert_eq!(store.event_count(), before, "a refusal records nothing");

    // A first approval: the preview shows nothing before and the model after,
    // and records nothing. A request that names another approver is read as
    // the actor's own: the field is not part of the request.
    let preview = with_request_principal(
        Some(actor(ADMIN)),
        preview_data_processing_change(change(topic, Some(settings("test-model")), 0)),
    )
    .await
    .expect("preview");
    assert_eq!(preview.version, 0);
    assert!(preview.before.is_none());
    assert_eq!(
        preview.after.as_ref().map(|after| after.model_id.as_str()),
        Some("test-model")
    );
    assert_eq!(store.event_count(), before, "a preview records nothing");
    let mut forged = serde_json::to_value(change(topic, Some(settings("test-model")), 0)).unwrap();
    forged["approver_id"] = serde_json::json!(id(OWNER).to_string());
    forged["settings"]["approver_id"] = serde_json::json!(id(OWNER).to_string());
    let forged: DataProcessingChangeWire = serde_json::from_value(forged).unwrap();
    with_request_principal(Some(actor(ADMIN)), apply_data_processing_change(forged))
        .await
        .expect("the administrator approves");
    let (approval, _) = store
        .current_data_processing(topic, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .expect("read")
        .expect("approved");
    assert_eq!(approval.approver_id, id(ADMIN), "the approver is the actor");
    assert_eq!(approval.model_id, "test-model");

    // A member reads the approval with its approver's handle, version and
    // the criteria; no account id reaches the wire.
    let read = with_request_principal(
        Some(actor(MEMBER)),
        read_data_processing_policy(topic.to_string()),
    )
    .await
    .expect("member read");
    assert!(!read.can_edit);
    assert_eq!(read.keys.len(), 1);
    let key = &read.keys[0];
    assert_eq!((key.version, key.withdrawn), (1, false));
    assert_eq!(key.approver_handle.as_deref(), Some("jimin"));
    assert_eq!(
        key.last_change.as_ref().map(|line| line.kind),
        Some(DataProcessingChangeKindWire::Approved)
    );
    assert_eq!(
        key.approval.criteria.abuse_log_note.as_deref(),
        Some("Legal holds only.")
    );
    let json = serde_json::to_string(&read).unwrap();
    for account in [OWNER, ADMIN, MEMBER, OUTSIDER] {
        assert!(!json.contains(&id(account).to_string()), "{json}");
    }

    // The approved model call goes through.
    let session =
        with_request_principal(Some(actor(OWNER)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("session");
    ask(OWNER, &session.session_id)
        .await
        .expect("the approved model is called");

    // A stale preview is a conflict and records nothing.
    let events = store.event_count();
    let stale = with_request_principal(
        Some(actor(ADMIN)),
        apply_data_processing_change(change(topic, Some(settings("other-model")), 0)),
    )
    .await
    .expect_err("the key moved on");
    assert_eq!(
        stale.to_string(),
        refusal(MessageCodeWire::DataApprovalConflict)
    );
    assert_eq!(store.event_count(), events);

    // A replacement by a different model stops the call at once; approving
    // the first model again brings it back.
    with_request_principal(
        Some(actor(ADMIN)),
        apply_data_processing_change(change(topic, Some(settings("other-model")), 1)),
    )
    .await
    .expect("replacement");
    let events = store.event_count();
    assert_eq!(
        ask(OWNER, &session.session_id).await.map(|_| ()),
        Err(JobFailureWire::Denied)
    );
    assert_eq!(store.event_count(), events, "a denied call records nothing");
    with_request_principal(
        Some(actor(ADMIN)),
        apply_data_processing_change(change(topic, Some(settings("test-model")), 2)),
    )
    .await
    .expect("approval of the first model again");
    ask(OWNER, &session.session_id)
        .await
        .expect("the approved model is called again");

    // A withdrawal: the preview says nothing is left, the commit records one
    // more version, the panel's read says withdrawn, and the call is denied.
    let preview = with_request_principal(
        Some(actor(ADMIN)),
        preview_data_processing_change(change(topic, None, 0)),
    )
    .await
    .expect("withdrawal preview");
    assert_eq!(preview.version, 3);
    assert!(preview.before.is_some() && preview.after.is_none());
    with_request_principal(
        Some(actor(ADMIN)),
        apply_data_processing_change(change(topic, None, preview.version)),
    )
    .await
    .expect("withdrawal");
    let read = with_request_principal(
        Some(actor(ADMIN)),
        read_data_processing_policy(topic.to_string()),
    )
    .await
    .expect("read after withdrawal");
    let key = &read.keys[0];
    assert_eq!((key.version, key.withdrawn), (4, true));
    assert_eq!(
        key.last_change
            .as_ref()
            .map(|line| (line.kind, line.by_handle.clone())),
        Some((
            DataProcessingChangeKindWire::Withdrawn,
            Some("jimin".to_owned())
        ))
    );
    assert!(store
        .current_data_processing(topic, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .expect("read")
        .is_none());
    let events = store.event_count();
    assert_eq!(
        ask(OWNER, &session.session_id).await.map(|_| ()),
        Err(JobFailureWire::Denied)
    );
    assert_eq!(store.event_count(), events);
    // There is nothing left to withdraw.
    let nothing = with_request_principal(
        Some(actor(ADMIN)),
        apply_data_processing_change(change(topic, None, 4)),
    )
    .await
    .expect_err("nothing in force");
    assert_eq!(
        nothing.to_string(),
        refusal(MessageCodeWire::NoApprovalToWithdraw)
    );
    assert_eq!(store.event_count(), events);
}
