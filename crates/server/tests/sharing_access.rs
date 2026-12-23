// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped delivery checks: selected-only DTOs, command replay and revocation races.
#![cfg(feature = "server")]
mod support {
    pub mod job;
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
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
    routes::{ask_topic_ai, find_reuse_candidates, open_topic_ai_session, read_reuse_candidate},
    sharing::{
        generate_sharing_summary, preview_sharing, read_own_shares, read_received_shares,
        save_private_insight, share_selected_items, stop_selected_share,
    },
    workbench::submit_workbench,
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use support::refusal::refusal;
use tokio::sync::Notify;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}
struct Reader {
    store: Arc<MemoryCommitPort>,
}
#[async_trait]
impl AccessReadPort for Reader {
    async fn topic_access_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshot(topic).await
    }
    async fn topic_access_snapshots(
        &self,
        who: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(who).await
    }
}
#[async_trait]
impl AiSessionReadPort for Reader {
    async fn session_facts(
        &self,
        session: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        let mut state: Option<AiSessionState> = None;
        let mut version = 0;
        for recorded in self
            .store
            .events()
            .iter()
            .filter(|event| event.header.stream_id == session)
        {
            version += 1;
            if let DomainEvent::AiSession(event) = &recorded.event {
                match event {
                    AiSessionEvent::SessionOpened {
                        session_id,
                        topic_id,
                        owner_id,
                        title,
                        purpose,
                        question_limit,
                    } => {
                        state = Some(AiSessionState {
                            session_id: *session_id,
                            topic_id: *topic_id,
                            owner_id: *owner_id,
                            title: title.clone(),
                            purpose: purpose.clone(),
                            question_limit: *question_limit,
                            questions_used: 0,
                            exhausted: false,
                            resumed: false,
                        })
                    }
                    AiSessionEvent::QuestionBudgetDebited { used, .. } => {
                        if let Some(state) = &mut state {
                            state.questions_used = *used;
                        }
                    }
                    AiSessionEvent::ModelCallAdmitted(_) => {
                        if let Some(state) = &mut state {
                            state.questions_used += 1;
                        }
                    }
                    AiSessionEvent::QuestionBudgetExhausted { .. } => {
                        if let Some(state) = &mut state {
                            state.exhausted = true;
                        }
                    }
                    AiSessionEvent::QuestionLimitRaised { new_limit, .. } => {
                        if let Some(state) = &mut state {
                            state.question_limit = *new_limit;
                        }
                    }
                    AiSessionEvent::AiSessionResumed { .. } => {
                        if let Some(state) = &mut state {
                            state.resumed = true;
                            state.exhausted = false;
                        }
                    }
                    AiSessionEvent::QuestionAnswered { .. }
                    | AiSessionEvent::EvidenceUsed { .. }
                    | AiSessionEvent::InsightRecorded { .. }
                    | AiSessionEvent::SummaryComposed { .. }
                    | AiSessionEvent::ExpertRequestRecorded { .. }
                    | AiSessionEvent::ExpertRequestDispatched { .. }
                    | AiSessionEvent::KeyQuestionsAdopted { .. }
                    | AiSessionEvent::ModelCallOutputRecorded { .. }
                    | AiSessionEvent::AutomaticRun(_) => {}
                }
            }
        }
        Ok(state.map(|state| (state, version)))
    }
    async fn session_content(&self, session: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.store.session_content(session).await
    }
    async fn session_facts_for_topic(&self, topic: Uuid) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        Ok(self
            .store
            .events()
            .iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                    session_id,
                    topic_id,
                    owner_id,
                    ..
                }) if *topic_id == topic => Some((*session_id, *owner_id)),
                _ => None,
            })
            .collect())
    }
    async fn topic_content(&self, topic: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        let mut refs = None;
        for recorded in self
            .store
            .events()
            .iter()
            .filter(|event| event.header.stream_id == topic)
        {
            match &recorded.event {
                DomainEvent::TopicOpened(event) => {
                    refs = Some((event.title.clone(), event.purpose.clone()))
                }
                DomainEvent::TopicPurposeRevised(event) => {
                    if let Some((_, purpose)) = &mut refs {
                        *purpose = event.purpose.clone();
                    }
                }
                _ => {}
            }
        }
        let Some((title, purpose)) = refs else {
            return Ok(None);
        };
        Ok(Some(TopicAiContext {
            topic_id: topic,
            reflected_position: self
                .store
                .topic_access_snapshot(topic)
                .await?
                .ok_or(PortError::NotFound)?
                .authorization_position,
            title_text: self.store.get(&title).await?.ok_or(PortError::NotFound)?,
            purpose_text: self.store.get(&purpose).await?.ok_or(PortError::NotFound)?,
            title,
            purpose,
        }))
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        let mut book = ideapot_application::ApprovalBook::default();
        for (index, recorded) in self.store.events().iter().enumerate() {
            book.apply(&recorded.event, LedgerPosition(index as u64 + 1));
        }
        Ok(book
            .key(topic_id, provider, purpose)
            .and_then(|key| key.current())
            .map(|approval| {
                (
                    approval.clone(),
                    LedgerPosition(self.store.event_count() as u64),
                )
            }))
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.store
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.store.expert_exchanges_for(topic_id, recipient).await
    }
}
struct Model;
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let evidence = if request.data.contains("Selected second question sentinel") {
            "Selected second answer sentinel"
        } else {
            "Private answer sentinel"
        };
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec![evidence.into()],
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
async fn share(
    who: Uuid,
    topic: Uuid,
    items: Vec<ShareSelectionWire>,
    recipients: Vec<Uuid>,
) -> Vec<Uuid> {
    let preview = with_request_principal(
        Some(actor(who)),
        preview_sharing(SharingPreviewRequestWire {
            topic_id: topic,
            items: items.clone(),
            recipients: recipients.clone(),
        }),
    )
    .await
    .expect("preview");
    with_request_principal(
        Some(actor(who)),
        share_selected_items(ShareItemsWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            items,
            recipients,
            expected_versions: preview.expected_versions,
        }),
    )
    .await
    .expect("share")
}

#[tokio::test]
async fn sharing_delivery_is_selected_only_idempotent_denies_bypass_and_rechecks_stopped_inputs() {
    let owner = Uuid::from_u128(1);
    let observer = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (observer, "jimin"),
        (consultant, "minseo"),
    ] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Shared topic".into(),
            purpose: "Selected disclosure".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for member_id in [observer, consultant] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &actor(owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("member");
    }
    approve_data_processing(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "test-model".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria: Default::default(),
            approved_topic_ids: vec![topic],
            approver_id: owner,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("approval");
    let reader = Arc::new(Reader {
        store: store.clone(),
    });
    let content = Arc::new(PausedContent {
        store: store.clone(),
        pause: AtomicBool::new(false),
        entered: Notify::new(),
        release: Notify::new(),
    });
    let (writer, ledger) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(ledger),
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
        topic_content: Some(content.clone()),
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: Some(reader.clone()),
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
    let material = with_request_principal(
        Some(actor(consultant)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: "Hidden memo title".into(),
                body: "Hidden memo body".into(),
                audience: "Only me".into(),
                original_location: Some("https://hidden.example/memo".into()),
                source_revision: Some("Hidden source revision".into()),
                authored_at_micros: Some(1_650_000_000_000_000),
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        }),
    )
    .await
    .expect("material")
    .target_id;
    let material_preview = with_request_principal(
        Some(actor(consultant)),
        preview_sharing(SharingPreviewRequestWire {
            topic_id: topic,
            items: vec![ShareSelectionWire::Material {
                material_id: material,
            }],
            recipients: vec![owner],
        }),
    )
    .await
    .expect("material metadata preview");
    assert_eq!(
        material_preview.content[0].material_metadata,
        Some(SharingMaterialMetadataWire {
            original_location: "https://hidden.example/memo".into(),
            source_revision: "Hidden source revision".into(),
            authored_at_micros: Some(1_650_000_000_000_000),
            channel: "Markdown".into(),
            extraction: None,
            extraction_reason: None,
            unconfirmed: false,
            offline: None,
            online_boundary: None,
            conversation_scope: None,
        })
    );
    let source_share = share(
        consultant,
        topic,
        vec![ShareSelectionWire::Material {
            material_id: material,
        }],
        vec![owner],
    )
    .await[0];
    let material_delivery = with_request_principal(Some(actor(owner)), read_received_shares(topic))
        .await
        .expect("material delivery");
    assert_eq!(material_delivery.len(), 1);
    assert_eq!(material_delivery[0].content, material_preview.content[0]);
    let session =
        with_request_principal(Some(actor(owner)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("session");
    let session_id = Uuid::parse_str(&session.session_id).expect("session id");
    let turn = support::job::answered(
        with_request_principal(
            Some(actor(owner)),
            ask_topic_ai(ideapot_wire::AskTopicAiRequestWire {
                session_id: session.session_id.clone(),
                command_id: Uuid::now_v7().to_string(),
                question: "Private question sentinel".into(),
                objection_id: None,
                facilitation_mode: None,
            }),
        )
        .await
        .expect("question"),
    )
    .await;
    let mut session = support::job::answered(
        with_request_principal(
            Some(actor(owner)),
            ask_topic_ai(ideapot_wire::AskTopicAiRequestWire {
                session_id: turn.session_id.clone(),
                command_id: Uuid::now_v7().to_string(),
                question: "Selected second question sentinel".into(),
                objection_id: None,
                facilitation_mode: Some("clarification".into()),
            }),
        )
        .await
        .expect("second question"),
    )
    .await;
    assert_eq!(session.turns.len(), 2);
    assert_eq!(session.turns[0].facilitation_mode, None);
    assert_eq!(
        session.turns[1].facilitation_mode.as_deref(),
        Some("clarification")
    );
    let reopened =
        with_request_principal(Some(actor(owner)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("reopened session");
    assert_eq!(reopened.turns, session.turns);
    assert_ne!(session.turns[0].answer, session.turns[1].answer);
    for body in ["Selected insight", "Unselected insight sentinel"] {
        session = with_request_principal(
            Some(actor(owner)),
            save_private_insight(
                session.session_id.clone(),
                Uuid::now_v7().to_string(),
                body.into(),
            ),
        )
        .await
        .expect("insight");
    }
    session = support::job::answered(
        with_request_principal(
            Some(actor(owner)),
            generate_sharing_summary(
                session.session_id.clone(),
                Uuid::now_v7().to_string(),
                vec![session.turns[0].turn_id.clone()],
                vec![material],
            ),
        )
        .await
        .expect("summary"),
    )
    .await;
    let selected = ShareSelectionWire::Insight {
        session_id,
        insight_id: session.insights[0].insight_id.parse().expect("insight id"),
    };
    let preview = with_request_principal(
        Some(actor(owner)),
        preview_sharing(SharingPreviewRequestWire {
            topic_id: topic,
            items: vec![selected.clone()],
            recipients: vec![observer],
        }),
    )
    .await
    .expect("insight preview");
    let before_mutations = store.event_count();
    for (items, recipients) in [
        (
            vec![ShareSelectionWire::Insight {
                session_id,
                insight_id: session.insights[1]
                    .insight_id
                    .parse()
                    .expect("other insight id"),
            }],
            vec![observer],
        ),
        (vec![selected.clone()], vec![consultant]),
    ] {
        let error = with_request_principal(
            Some(actor(owner)),
            share_selected_items(ShareItemsWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                items,
                recipients,
                expected_versions: preview.expected_versions.clone(),
            }),
        )
        .await
        .expect_err("preview must bind the exact selection and recipients");
        assert_eq!(error.to_string(), refusal(MessageCodeWire::SharingChanged));
    }
    for token_index in 0..2 {
        let mut tokens = preview.expected_versions.clone();
        let replacement = if tokens[token_index].token.starts_with('0') {
            "1"
        } else {
            "0"
        };
        tokens[token_index].token.replace_range(..1, replacement);
        let error = with_request_principal(
            Some(actor(owner)),
            share_selected_items(ShareItemsWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                items: vec![selected.clone()],
                recipients: vec![observer],
                expected_versions: tokens,
            }),
        )
        .await
        .expect_err("mutated commitment");
        assert_eq!(error.to_string(), refusal(MessageCodeWire::SharingChanged));
    }
    assert_eq!(store.event_count(), before_mutations);
    let request = ShareItemsWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        items: vec![selected],
        recipients: vec![observer],
        expected_versions: preview.expected_versions,
    };
    let shares = with_request_principal(Some(actor(owner)), share_selected_items(request.clone()))
        .await
        .expect("share insight");
    let count = store.event_count();
    assert_eq!(
        with_request_principal(Some(actor(owner)), share_selected_items(request))
            .await
            .expect("retry"),
        shares
    );
    assert_eq!(store.event_count(), count);
    let received = with_request_principal(Some(actor(observer)), read_received_shares(topic))
        .await
        .expect("received");
    assert_eq!(received.len(), 1);
    let json = serde_json::to_string(&received).expect("serialize received");
    assert!(json.contains("Selected insight"));
    for secret in [
        "Unselected insight sentinel",
        "Private question sentinel",
        "Private answer sentinel",
        "Hidden memo title",
        "Hidden memo body",
        "https://hidden.example/memo",
        "Hidden source revision",
        "Selected second question sentinel",
        "Selected second answer sentinel",
        &session.session_id,
        &material.to_string(),
        &session.summaries[0].summary_id,
    ] {
        assert!(
            !json.contains(secret),
            "denied metadata must not cross delivery boundary"
        );
    }
    // Direct original Q&A sharing must resolve the selected non-first turn,
    // not the first turn or a whole private session.
    let original = ShareSelectionWire::Turn {
        session_id,
        turn_id: session.turns[1].turn_id.parse().expect("second turn id"),
    };
    let original_preview = with_request_principal(
        Some(actor(owner)),
        preview_sharing(SharingPreviewRequestWire {
            topic_id: topic,
            items: vec![original.clone()],
            recipients: vec![observer],
        }),
    )
    .await
    .expect("original preview");
    assert_eq!(original_preview.content.len(), 1);
    assert_eq!(original_preview.content[0].title, "Q&A 2");
    assert_eq!(
        original_preview.content[0].question.as_deref(),
        Some(session.turns[1].question.as_str())
    );
    assert_eq!(
        original_preview.content[0].answer.as_ref(),
        Some(&session.turns[1].answer)
    );
    assert!(
        !serde_json::to_string(&original_preview.content)
            .expect("serialize original preview")
            .contains("facilitation_mode"),
        "owner facilitation mode must not enter a shared preview"
    );
    let original_share = with_request_principal(
        Some(actor(owner)),
        share_selected_items(ShareItemsWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            items: vec![original],
            recipients: vec![observer],
            expected_versions: original_preview.expected_versions,
        }),
    )
    .await
    .expect("share original")[0];
    // Reuse authenticates the request rather than accepting a viewer identity,
    // and an active S-04 grant exposes only the selected turn.
    let question = session.turns[1].question.clone();
    assert!(with_request_principal(
        Some(actor(observer)),
        find_reuse_candidates(
            topic.to_string(),
            question.clone(),
            Some("clarification".into())
        ),
    )
    .await
    .expect("unknown intermediate lineage")
    .is_empty());
    let lineage_share = share(
        owner,
        topic,
        vec![ShareSelectionWire::Turn {
            session_id,
            turn_id: session.turns[0].turn_id.parse().expect("first turn id"),
        }],
        vec![observer],
    )
    .await[0];
    let before_reuse = store.event_count();
    let offered = with_request_principal(
        Some(actor(observer)),
        find_reuse_candidates(
            topic.to_string(),
            question.clone(),
            Some("clarification".into()),
        ),
    )
    .await
    .expect("recipient reuse candidates");
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].source, ReuseSourceWire::Shared);
    assert_eq!(offered[0].turn_id, session.turns[1].turn_id);
    assert_eq!(offered[0].question, question);
    let reused = with_request_principal(
        Some(actor(observer)),
        read_reuse_candidate(
            topic.to_string(),
            offered[0].session_id.clone(),
            offered[0].turn_id.clone(),
        ),
    )
    .await
    .expect("fresh recipient reuse read");
    assert_eq!(reused, Some(offered[0].clone()));
    assert!(with_request_principal(
        Some(actor(consultant)),
        find_reuse_candidates(
            topic.to_string(),
            question.clone(),
            Some("clarification".into())
        ),
    )
    .await
    .expect("third member read")
    .is_empty());
    assert!(with_request_principal(
        Some(actor(consultant)),
        read_reuse_candidate(
            topic.to_string(),
            offered[0].session_id.clone(),
            offered[0].turn_id.clone(),
        ),
    )
    .await
    .expect("third member direct read")
    .is_none());
    assert!(with_request_principal(
        None,
        find_reuse_candidates(
            topic.to_string(),
            question.clone(),
            Some("clarification".into())
        ),
    )
    .await
    .is_err());
    assert_eq!(store.event_count(), before_reuse);
    with_request_principal(
        Some(actor(owner)),
        stop_selected_share(StopSharingWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            share_id: lineage_share,
        }),
    )
    .await
    .expect("stop intermediate lineage grant");
    let received = with_request_principal(Some(actor(observer)), read_received_shares(topic))
        .await
        .expect("received original");
    assert_eq!(received.len(), 2);
    let original = received
        .iter()
        .find(|item| item.share_id == original_share)
        .unwrap();
    assert_eq!(
        original.content.question.as_deref(),
        Some(session.turns[1].question.as_str())
    );
    assert_eq!(
        original.content.answer.as_ref(),
        Some(&session.turns[1].answer)
    );
    let json = serde_json::to_string(&received).expect("serialize original delivery");
    assert!(
        !json.contains("facilitation_mode"),
        "owner facilitation mode must not enter recipient delivery"
    );
    for secret in [
        "Private question sentinel",
        "Private answer sentinel",
        "Unselected insight sentinel",
        &session.session_id,
        &session.turns[0].turn_id,
        &session.turns[1].turn_id,
        &material.to_string(),
    ] {
        assert!(
            !json.contains(secret),
            "original sharing must remain selected-only"
        );
    }
    with_request_principal(
        Some(actor(owner)),
        stop_selected_share(StopSharingWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            share_id: original_share,
        }),
    )
    .await
    .expect("stop original share");
    let after_revoke = store.event_count();
    assert!(with_request_principal(
        Some(actor(observer)),
        read_reuse_candidate(
            topic.to_string(),
            offered[0].session_id.clone(),
            offered[0].turn_id.clone(),
        ),
    )
    .await
    .expect("revoked reuse read")
    .is_none());
    assert!(with_request_principal(
        Some(actor(observer)),
        find_reuse_candidates(topic.to_string(), question, Some("clarification".into())),
    )
    .await
    .expect("revoked reuse listing")
    .is_empty());
    assert_eq!(store.event_count(), after_revoke);
    let summary = ShareSelectionWire::Summary {
        session_id,
        summary_id: session.summaries[0].summary_id.parse().expect("summary id"),
    };
    let preview = with_request_principal(
        Some(actor(owner)),
        preview_sharing(SharingPreviewRequestWire {
            topic_id: topic,
            items: vec![summary.clone()],
            recipients: vec![observer],
        }),
    )
    .await
    .expect("blocked preview");
    assert!(!preview.blocks.is_empty());
    let count = store.event_count();
    let bypass = with_request_principal(
        Some(actor(owner)),
        share_selected_items(ShareItemsWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            items: vec![summary.clone()],
            recipients: vec![observer],
            expected_versions: preview.expected_versions,
        }),
    )
    .await
    .expect_err("forged share must be denied");
    assert_eq!(
        bypass.to_string(),
        refusal(MessageCodeWire::SharingRecipientCannot)
    );
    assert_eq!(store.event_count(), count);
    // A separate observer grant permits the derivative without exposing private Q&A.
    let observer_source = share(
        consultant,
        topic,
        vec![ShareSelectionWire::Material {
            material_id: material,
        }],
        vec![observer],
    )
    .await[0];
    share(owner, topic, vec![summary], vec![observer]).await;
    assert_eq!(
        with_request_principal(Some(actor(observer)), read_received_shares(topic))
            .await
            .expect("visible summary")
            .iter()
            .filter(|item| item.content.kind == "AI summary")
            .count(),
        1
    );
    content.pause.store(true, Ordering::SeqCst);
    let inflight = tokio::spawn(with_request_principal(
        Some(actor(observer)),
        read_received_shares(topic),
    ));
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        content.entered.notified().await;
        with_request_principal(
            Some(actor(consultant)),
            stop_selected_share(StopSharingWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                share_id: observer_source,
            }),
        )
        .await
        .expect("stop input share");
        content.release.notify_one();
    })
    .await
    .expect("controlled read does not hang");
    let result = inflight.await.expect("read task").expect("rechecked read");
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].content.kind, "Insight");
    let stop = StopSharingWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        share_id: shares[0],
    };
    content.pause.store(true, Ordering::SeqCst);
    let inflight = tokio::spawn(with_request_principal(
        Some(actor(observer)),
        read_received_shares(topic),
    ));
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        content.entered.notified().await;
        with_request_principal(Some(actor(owner)), stop_selected_share(stop.clone()))
            .await
            .expect("stop insight during read");
        content.release.notify_one();
    })
    .await
    .expect("direct-share race does not hang");
    assert!(inflight
        .await
        .expect("read task")
        .expect("rechecked direct share")
        .is_empty());
    let count = store.event_count();
    with_request_principal(Some(actor(owner)), stop_selected_share(stop))
        .await
        .expect("stop retry");
    assert_eq!(store.event_count(), count);
    assert!(
        with_request_principal(Some(actor(observer)), read_received_shares(topic))
            .await
            .expect("withdrawn")
            .is_empty()
    );
    assert!(
        with_request_principal(Some(actor(owner)), read_own_shares(topic))
            .await
            .expect("own shares")
            .iter()
            .all(|share| share.share_id != shares[0])
    );
    // Losing the owner's material input also hides their private derived output.
    with_request_principal(
        Some(actor(consultant)),
        stop_selected_share(StopSharingWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            share_id: source_share,
        }),
    )
    .await
    .expect("stop owner input");
    let private = with_request_principal(
        Some(actor(owner)),
        ideapot_web::routes::load_topic_ai(topic.to_string()),
    )
    .await
    .expect("owner read")
    .3
    .expect("session");
    assert!(!private.summaries[0].available);
    assert!(private.summaries[0].answer.is_none());
    assert!(private.summaries[0].inputs.is_empty());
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
            action: MembershipAction::Remove,
        },
    )
    .await
    .expect("remove recipient");
    let denied = with_request_principal(Some(actor(observer)), read_received_shares(topic))
        .await
        .expect_err("removed member");
    let missing =
        with_request_principal(Some(actor(observer)), read_received_shares(Uuid::now_v7()))
            .await
            .expect_err("missing topic");
    assert_eq!(denied.to_string(), missing.to_string());
}
