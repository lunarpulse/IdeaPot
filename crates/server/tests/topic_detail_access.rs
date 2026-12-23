// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A membership removal during a detail read must discard the protected response.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use dioxus::prelude::ServerFnError;
use ideapot_wire::MessageCodeWire;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use support::refusal::refusal;

use async_trait::async_trait;
use ideapot_application::testkit::{
    acquisition_stub::AcquisitionStub,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    fakes::make_in_memory_ledger,
    identity_stub::DevStubIdentity,
    render_stub::StubContentRenderPort,
};
use ideapot_application::{
    handle_membership, handle_open_topic, AccessReadPort, AiSessionReadPort, AiSessionState,
    AiSessionView, DataProcessingApprovalSet, MembershipAction, MembershipRequest, ModelAnswer,
    OpenTopicRequest, PortError, Principal, SessionTurn, TopicAccessSnapshot, TopicAiContext,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::load_topic_ai,
};
use tokio::sync::Notify;

struct PausedDetailReader {
    access: Arc<MemoryCommitPort>,
    topic: TopicAiContext,
    session: AiSessionView,
    pause_next_read: AtomicBool,
    entered: Notify,
    release: Notify,
}

#[async_trait]
impl AccessReadPort for PausedDetailReader {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.access.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.access.topic_access_snapshots(principal).await
    }
}

#[async_trait]
impl AiSessionReadPort for PausedDetailReader {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        Ok((session_id == self.session.state.session_id).then(|| self.session.clone()))
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        Ok(if topic_id == self.topic.topic_id {
            vec![(self.session.state.session_id, self.session.state.owner_id)]
        } else {
            Vec::new()
        })
    }

    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        Ok((session_id == self.session.state.session_id)
            .then(|| (self.session.state.clone(), self.session.version)))
    }

    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        if topic_id != self.topic.topic_id {
            return Ok(None);
        }
        if self.pause_next_read.swap(false, Ordering::SeqCst) {
            self.entered.notify_one();
            self.release.notified().await;
        }
        Ok(Some(self.topic.clone()))
    }

    async fn current_data_processing(
        &self,
        _topic_id: Uuid,
        _provider: &str,
        _purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        Ok(None)
    }
    async fn expert_request_recipient(&self, _: Uuid, _: Uuid) -> Result<Option<Uuid>, PortError> {
        Ok(None)
    }
    async fn expert_exchanges_for(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        Ok(ideapot_application::ParticipantExpertExchanges {
            entries: Vec::new(),
            position: Default::default(),
        })
    }
}

#[tokio::test]
async fn detail_read_removed_during_content_await_matches_missing_topic() {
    let owner = Uuid::from_u128(30);
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let access = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(100, 1_000);
    let clock = Arc::new(FakeClock::new(1_700_000_000));
    let opened = handle_open_topic(
        access.as_ref(),
        &ids,
        clock.as_ref(),
        &principal,
        OpenTopicRequest {
            command_id: Uuid::from_u128(31),
            title: "Protected detail title".into(),
            purpose: "Protected detail purpose".into(),
        },
    )
    .await
    .expect("open the protected fixture topic");
    let answer = ModelAnswer {
        claim_draft: None,
        automatic_question: None,
        automatic_review: None,
        automatic_context_check: None,
        expert_suggestion: None,
        evidence: vec!["Protected private answer".into()],
        hypotheses: vec![],
        unknowns: vec![],
        inaccessible_evidence_count: 0,
        follow_up: None,
        partial_perspective: Default::default(),
        stale: Vec::new(),
        coverage: Vec::new(),
        key_questions: Vec::new(),
        clarification: None,
    };
    let reader = Arc::new(PausedDetailReader {
        access: access.clone(),
        topic: TopicAiContext {
            topic_id: opened.topic_id,
            reflected_position: Default::default(),
            title: opened.title.clone(),
            purpose: opened.purpose.clone(),
            title_text: "Protected detail title".into(),
            purpose_text: "Protected detail purpose".into(),
        },
        session: AiSessionView {
            claim_drafts: Vec::new(),
            automatic_question_outputs: Vec::new(),
            automatic_step_outputs: Vec::new(),
            automatic_runs: Vec::new(),
            state: AiSessionState {
                session_id: Uuid::from_u128(40),
                topic_id: opened.topic_id,
                owner_id: owner,
                title: opened.title.clone(),
                purpose: opened.purpose.clone(),
                question_limit: 10,
                questions_used: 1,
                exhausted: false,
                resumed: false,
            },
            version: 4,
            authorization_position: ideapot_kernel::LedgerPosition(1),
            turns: vec![SessionTurn {
                question: "Protected private question".into(),
                answer: serde_json::to_string(&answer).expect("serialize fixture answer"),
                question_ref: opened.title,
                answer_ref: opened.purpose,
                event_id: Uuid::from_u128(41),
                provenance: None,
            }],
            breadth_depth_checks: Vec::new(),
            wording_clarifications: Vec::new(),
            insights: Vec::new(),
            summaries: Vec::new(),
            expert_requests: Vec::new(),
            key_question_sets: Vec::new(),
        },
        pause_next_read: AtomicBool::new(false),
        entered: Notify::new(),
        release: Notify::new(),
    });
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(ledger_writer),
        ledger_reader: Box::new(ledger_reader),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "acquisition is not part of a detail read".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(200, 2_000)),
        clock_port: clock.clone(),
        identity: Box::new(DevStubIdentity::new(&owner.to_string())),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(access.clone()),
        topic_content: None,
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(access.clone()),
        topic_list: None,
        workbench_read: Some(access.clone()),
        data_processing_read: None,
        ai_session_read: Some(reader.clone()),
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
    let visible = load_topic_ai(opened.topic_id.to_string())
        .await
        .expect("a member can read the protected fixture before removal");
    assert_eq!(visible.1, "Protected detail title");
    assert_eq!(visible.2, "Protected detail purpose");
    assert_eq!(
        visible.3.expect("private session is visible").turns[0]
            .answer
            .evidence,
        vec!["Protected private answer"]
    );

    reader.pause_next_read.store(true, Ordering::SeqCst);
    let request = tokio::spawn(load_topic_ai(opened.topic_id.to_string()));
    let denied = tokio::time::timeout(Duration::from_secs(5), async {
        // Reaching topic_content proves the initial policy decision allowed the read.
        reader.entered.notified().await;
        handle_membership(
            access.as_ref(),
            access.clone(),
            &ids,
            clock.as_ref(),
            &principal,
            MembershipRequest {
                command_id: Uuid::from_u128(32),
                topic_id: opened.topic_id,
                member_id: owner,
                action: MembershipAction::Remove,
            },
        )
        .await
        .expect("commit membership removal while protected content is in flight");
        reader.release.notify_one();
        request.await.expect("detail task completes")
    })
    .await
    .expect("controlled detail read must not hang")
    .expect_err("membership removal must discard the protected response");
    let missing = load_topic_ai(Uuid::from_u128(99).to_string())
        .await
        .expect_err("missing topic has no protected response");
    assert_eq!(denied.to_string(), missing.to_string());
    assert_eq!(
        denied.to_string(),
        refusal(MessageCodeWire::TopicUnavailable)
    );

    // Removed member, missing topic and a malformed id are the same coded refusal:
    // status, message and `data` are identical, so no refusal reveals which it was.
    let malformed = load_topic_ai("not-a-topic".to_owned())
        .await
        .expect_err("a malformed id has no protected response");
    assert_eq!(denied.to_string(), malformed.to_string());
    let mut codes = Vec::new();
    let mut shapes = Vec::new();
    for refusal in [&denied, &missing, &malformed] {
        let ServerFnError::ServerError {
            message,
            code,
            details,
        } = refusal
        else {
            panic!("a refusal is a server error: {refusal:?}");
        };
        assert_eq!(message, "TopicUnavailable");
        assert_eq!(*code, 500);
        let details = details.as_ref().expect("a refusal carries its code");
        codes.push(ideapot_wire::refusal_code(details));
        shapes.push(details.to_string());
    }
    assert_eq!(
        codes,
        vec![Some(ideapot_wire::MessageCodeWire::TopicUnavailable); 3]
    );
    assert_eq!(shapes[0], shapes[1]);
    assert_eq!(shapes[1], shapes[2]);
}
