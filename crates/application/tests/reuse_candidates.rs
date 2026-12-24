// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-time answer reuse: conservative matching, current access, and no write effects.

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    services::{
        agreement::handle_agreement,
        ai_impact::AiImpact,
        reuse_candidates::normalize_question,
        understanding::{handle_understanding, UnderstandingReads},
    },
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    *,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire, StopSharingWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{
        MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    },
    ExpertAnswerCandidateWire, ExpertAnswerSourceWire, ReuseCandidateWire, ReuseContextChangeWire,
    ReuseSourceWire,
};

const QUESTION: &str = "What should we review?";

fn principal(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

#[derive(Default)]
struct Model(AtomicUsize);

#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["Review the accessible evidence with a person".into()],
            hypotheses: Vec::new(),
            unknowns: vec!["The decision remains the member's".into()],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    author: Uuid,
    asker: Uuid,
    third: Uuid,
    topic: Uuid,
    session: Uuid,
    model: Model,
}

impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(100, 1000);
        let clock = FakeClock::new(1_700_000_000_000);
        let author = Uuid::from_u128(1);
        let asker = Uuid::from_u128(2);
        let third = Uuid::from_u128(3);
        for (id, handle) in [(author, "author"), (asker, "asker"), (third, "third")] {
            store.set_handle(id, handle);
        }
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &principal(author),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Answer reuse topic".into(),
                purpose: "Keep access and personal understanding separate".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        for member_id in [asker, third] {
            handle_membership(
                store.as_ref(),
                store.clone(),
                &ids,
                &clock,
                &principal(author),
                MembershipRequest {
                    command_id: ids.next_uuid(),
                    topic_id: topic,
                    member_id,
                    action: MembershipAction::Admit,
                },
            )
            .await
            .unwrap();
        }
        for member_id in [author, asker, third] {
            handle_membership(
                store.as_ref(),
                store.clone(),
                &ids,
                &clock,
                &principal(author),
                MembershipRequest {
                    command_id: ids.next_uuid(),
                    topic_id: topic,
                    member_id,
                    action: MembershipAction::Relate {
                        reason: "Participates in this review".into(),
                    },
                },
            )
            .await
            .unwrap();
        }
        approve_data_processing(
            store.as_ref(),
            &ids,
            &clock,
            &principal(author),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: Vec::new(),
                approver_id: author,
                criteria: Default::default(),
                approved_topic_ids: vec![topic],
            },
            ids.next_uuid(),
        )
        .await
        .unwrap();
        let session = open_ai_session(
            store.as_ref(),
            store.as_ref(),
            &ids,
            &clock,
            &principal(author),
            topic,
            Some(10),
        )
        .await
        .unwrap()
        .session_id;
        Self {
            store,
            ids,
            clock,
            author,
            asker,
            third,
            topic,
            session,
            model: Model::default(),
        }
    }

    fn service(&self) -> ReuseCandidates<'_> {
        ReuseCandidates::new(
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
        )
    }

    async fn ask(&self, question: &str, mode: Option<&str>) -> SessionTurn {
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model: &self.model,
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.author),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session,
                command_id: self.ids.next_uuid(),
                question: question.into(),
                objection_id: None,
                facilitation_mode: mode.map(str::to_owned),
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        self.view().await.turns.pop().unwrap()
    }

    async fn view(&self) -> AiSessionView {
        self.store
            .session_content(self.session)
            .await
            .unwrap()
            .unwrap()
    }

    async fn find(&self, asker: Uuid, recipients: &[Uuid]) -> Vec<ReuseCandidateWire> {
        self.service()
            .find(asker, recipients, self.topic, QUESTION, None)
            .await
            .unwrap()
    }

    async fn share(&self, turn: &SessionTurn, recipients: Vec<Uuid>) -> Uuid {
        let items = vec![ShareSelectionWire::Turn {
            session_id: self.session,
            turn_id: turn.answer_ref.content_id,
        }];
        let preview =
            SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
                .preview(
                    self.author,
                    SharingPreviewRequestWire {
                        topic_id: self.topic,
                        items: items.clone(),
                        recipients: recipients.clone(),
                    },
                )
                .await
                .unwrap();
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.author),
            ShareItemsWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                items,
                recipients,
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .unwrap()[0]
    }

    async fn stop(&self, share_id: Uuid) {
        handle_stop_sharing(
            ideapot_application::StopSharingPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.author),
            StopSharingWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                share_id,
            },
        )
        .await
        .unwrap();
    }

    async fn execute(&self, action: WorkbenchActionWire) -> WorkbenchResultWire {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.author),
            WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .unwrap()
    }

    async fn material(&self, audience: &str) -> Uuid {
        self.execute(WorkbenchActionWire::RegisterMaterial {
            filename: "review.md".into(),
            title: format!("{audience} review material"),
            body: "Original review evidence".into(),
            audience: audience.into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        })
        .await
        .target_id
    }

    async fn revise(&self, material_id: Uuid) {
        self.execute(WorkbenchActionWire::ReviseMaterial {
            material_id,
            version: 1,
            filename: "review.md".into(),
            body: "Revised review evidence".into(),
            reason: "The source was corrected".into(),
            attachment: None,
            interpretation: None,
            position: None,
        })
        .await;
    }

    async fn claim(&self, material_id: Uuid) -> Uuid {
        self.execute(WorkbenchActionWire::RecordClaim {
            body: "This source supports a tentative conclusion".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![MaterialCitationWire {
                material_id,
                version: 1,
            }],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        })
        .await
        .target_id
    }

    async fn invariant(&self) -> Uuid {
        self.execute(WorkbenchActionWire::ProposeInvariant {
            statement: "A person must review the decision".into(),
            source: "Review policy".into(),
            applicability: "Every decision".into(),
        })
        .await
        .target_id
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }
}

#[test]
fn normalizes_nfkc_full_casefold_whitespace_and_only_terminal_punctuation() {
    for (input, expected) in [
        (
            "  ＷＨＡＴ\tshould\nwe review？！ 。!?  ",
            "what should we review",
        ),
        ("Straße?", "strasse"),
        ("STRASSE！", "strasse"),
        ("ΟΣ?", "οσ"),
        ("ος!", "οσ"),
        ("Cafe\u{301} ?", "café"),
        (
            "  What\u{00a0}\u{2003}should we review. ",
            "what should we review",
        ),
        ("What? should we review!", "what? should we review"),
        ("Review;", "review;"),
        (" . ?！ ", ""),
    ] {
        assert_eq!(normalize_question(input), expected, "input: {input:?}");
    }
}

#[tokio::test]
async fn offers_own_exact_normalized_question_but_not_paraphrases_or_short_questions() {
    let f = Fixture::new().await;
    let turn = f.ask(QUESTION, None).await;
    let candidates = f
        .service()
        .find(
            f.author,
            &[f.author],
            f.topic,
            " ＷＨＡＴ\nshould  we review？！",
            None,
        )
        .await
        .unwrap();
    assert_eq!(candidates.len(), 1);
    let candidate = &candidates[0];
    assert_eq!(candidate.source, ReuseSourceWire::Own);
    assert_eq!(candidate.author, "You");
    assert_eq!(candidate.session_id, f.session.to_string());
    assert_eq!(candidate.turn_id, turn.answer_ref.content_id.to_string());
    assert_eq!(candidate.question, QUESTION);
    assert_eq!(candidate.facilitation_mode, None);
    assert_eq!(
        candidate.answer.evidence,
        vec!["Review the accessible evidence with a person"]
    );
    assert!(candidate.changed_context.is_empty());
    assert!(f
        .service()
        .find(
            f.author,
            &[f.author],
            f.topic,
            "Which issues need our review?",
            None
        )
        .await
        .unwrap()
        .is_empty());

    for question in ["ＡＢ？", "猫犬", "猫犬鳥"] {
        f.ask(question, None).await;
        let candidates = f
            .service()
            .find(f.author, &[f.author], f.topic, question, None)
            .await
            .unwrap();
        assert_eq!(
            candidates.len(),
            usize::from(question == "猫犬鳥"),
            "{question}"
        );
    }
    assert!(f
        .service()
        .find(f.author, &[f.author], f.topic, " .？！ ", None)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn mode_equality_includes_none_and_topic_boundaries_apply_to_find_and_use() {
    let f = Fixture::new().await;
    let unselected = f.ask(QUESTION, None).await;
    let clarification = f.ask(QUESTION, Some("clarification")).await;
    let conflict = f.ask(QUESTION, Some("conflict_detection")).await;
    for (mode, expected) in [
        (None, &unselected),
        (Some("clarification"), &clarification),
        (Some("conflict_detection"), &conflict),
    ] {
        let found = f
            .service()
            .find(f.author, &[f.author], f.topic, QUESTION, mode)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].turn_id, expected.answer_ref.content_id.to_string());
        assert_eq!(found[0].facilitation_mode.as_deref(), mode);
    }
    assert!(f
        .service()
        .find(f.author, &[f.author], f.topic, QUESTION, Some("socratic"))
        .await
        .unwrap()
        .is_empty());
    let other_topic = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(f.author),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Isolated topic".into(),
            purpose: "Same wording does not bridge topics".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    assert!(f
        .service()
        .find(f.author, &[f.author], other_topic, QUESTION, None)
        .await
        .unwrap()
        .is_empty());
    assert!(f
        .service()
        .read(
            f.author,
            &[f.author],
            other_topic,
            f.session,
            unselected.answer_ref.content_id
        )
        .await
        .unwrap()
        .is_none());
}

/// Typed session projection for legacy or source-only lineage not produced by
/// the current assembler. Access, commands, content identities, and ledger are real.
struct SessionFixture {
    store: Arc<MemoryCommitPort>,
    view: AiSessionView,
}

#[async_trait]
impl AccessReadPort for SessionFixture {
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
impl AiSessionReadPort for SessionFixture {
    async fn session_content(&self, session: Uuid) -> Result<Option<AiSessionView>, PortError> {
        Ok((session == self.view.state.session_id).then(|| self.view.clone()))
    }
    async fn session_facts(
        &self,
        session: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.store.session_facts(session).await
    }
    async fn session_facts_for_topic(&self, topic: Uuid) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.store.session_facts_for_topic(topic).await
    }
    async fn topic_content(&self, topic: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.store.topic_content(topic).await
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        self.store
            .current_data_processing(topic_id, provider, purpose)
            .await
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

#[tokio::test]
async fn unknown_legacy_lineage_is_not_offered_or_available_through_use() {
    let f = Fixture::new().await;
    let turn = f.ask(QUESTION, None).await;
    assert_eq!(f.find(f.author, &[f.author]).await.len(), 1);
    f.share(&turn, vec![f.asker]).await;
    let mut view = f.view().await;
    for turn in &mut view.turns {
        turn.provenance = None;
    }
    let legacy = SessionFixture {
        store: f.store.clone(),
        view,
    };
    let service = ReuseCandidates::new(&legacy, f.store.as_ref(), f.store.as_ref());
    for who in [f.author, f.asker] {
        assert!(service
            .find(who, &[who], f.topic, QUESTION, None)
            .await
            .unwrap()
            .is_empty());
        assert!(service
            .read(who, &[who], f.topic, f.session, turn.answer_ref.content_id)
            .await
            .unwrap()
            .is_none());
    }
}

#[tokio::test]
async fn author_asker_and_third_need_current_answer_access_and_use_rechecks_revocation() {
    let f = Fixture::new().await;
    let turn = f.ask(QUESTION, None).await;
    assert_eq!(f.find(f.author, &[f.author]).await.len(), 1);
    assert!(f.find(f.asker, &[f.asker]).await.is_empty());
    assert!(f.find(f.third, &[f.third]).await.is_empty());
    assert!(f.find(f.author, &[f.asker]).await.is_empty());
    let share = f.share(&turn, vec![f.asker]).await;
    let found = f.find(f.asker, &[f.asker]).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source, ReuseSourceWire::Shared);
    assert_eq!(found[0].author, "author");
    assert!(f.find(f.third, &[f.third]).await.is_empty());
    assert!(f.find(f.asker, &[f.third]).await.is_empty());
    assert!(f
        .service()
        .read(
            f.asker,
            &[f.third],
            f.topic,
            f.session,
            turn.answer_ref.content_id
        )
        .await
        .unwrap()
        .is_none());
    let third_share = f.share(&turn, vec![f.third]).await;
    assert_eq!(f.find(f.asker, &[f.third]).await.len(), 1);
    assert_eq!(f.find(f.third, &[f.asker]).await.len(), 1);
    assert!(f
        .service()
        .read(
            f.asker,
            &[f.third],
            f.topic,
            f.session,
            turn.answer_ref.content_id
        )
        .await
        .unwrap()
        .is_some());
    f.stop(share).await;
    assert!(f.find(f.asker, &[f.asker]).await.is_empty());
    assert!(f.find(f.third, &[f.asker]).await.is_empty());
    assert!(f
        .service()
        .read(
            f.asker,
            &[f.asker],
            f.topic,
            f.session,
            turn.answer_ref.content_id
        )
        .await
        .unwrap()
        .is_none());
    assert_eq!(f.find(f.author, &[f.author]).await.len(), 1);
    assert_eq!(f.find(f.third, &[f.third]).await.len(), 1);
    f.stop(third_share).await;
    assert!(f.find(f.third, &[f.third]).await.is_empty());
}

#[tokio::test]
async fn shared_stored_stale_is_cleared_and_reuse_recomputes_it_for_the_recipient() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    f.claim(material).await;
    let turn = f.ask(QUESTION, None).await;
    f.share(&turn, vec![f.asker]).await;
    assert_eq!(f.find(f.asker, &[f.asker]).await.len(), 1);
    f.revise(material).await;
    let view = f.view().await;
    assert!(AiImpact::evaluate(f.asker, &f.snapshot().await, &view)
        .is_stale(turn.answer_ref.content_id));
    let received = SharingService::new(f.store.clone(), f.store.clone(), f.store.clone())
        .received(f.asker, f.topic)
        .await
        .unwrap();
    assert_eq!(received.len(), 1);
    let answer = received[0].content.answer.as_ref().unwrap();
    let stored: ideapot_wire::AiAnswerWire = serde_json::from_str(&turn.answer).unwrap();
    assert!(
        stored.stale.is_empty(),
        "stored presentation cannot authorize current staleness"
    );
    assert_eq!(
        answer.stale,
        vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised]
    );
    assert!(f.find(f.asker, &[f.asker]).await.is_empty());
    assert!(f
        .service()
        .read(
            f.asker,
            &[f.asker],
            f.topic,
            f.session,
            turn.answer_ref.content_id
        )
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn automatic_answer_ref_is_owner_only_exact_mode_none_and_draws_nothing() {
    let f = Fixture::new().await;
    let turn = f.ask(QUESTION, None).await;
    f.ask("A different review question?", None).await;
    f.ask(QUESTION, Some("clarification")).await;
    let model = f.model.0.load(Ordering::SeqCst);
    f.share(&turn, vec![f.asker]).await;
    let events = f.store.events();
    let current = |owner: Uuid, question: &str| {
        let service = f.service();
        let question = question.to_owned();
        async move {
            service
                .current_automatic_answer_ref(owner, f.topic, &question)
                .await
                .unwrap()
        }
    };
    assert_eq!(
        current(f.author, "  what SHOULD we review  ").await,
        Some(turn.answer_ref.clone())
    );
    assert!(current(f.author, "What else?").await.is_none());
    assert!(current(f.author, "ab").await.is_none());
    // Sharing never lets another member's draw cover the owner's candidate.
    assert!(current(f.asker, QUESTION).await.is_none());
    assert!(current(f.third, QUESTION).await.is_none());
    assert_eq!(f.store.events(), events, "lookup must append nothing");
    assert_eq!(f.model.0.load(Ordering::SeqCst), model);
}

#[tokio::test]
async fn automatic_answer_ref_never_covers_a_stale_or_revoked_candidate() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    f.claim(material).await;
    let turn = f.ask(QUESTION, None).await;
    assert_eq!(
        f.service()
            .current_automatic_answer_ref(f.author, f.topic, QUESTION)
            .await
            .unwrap(),
        Some(turn.answer_ref.clone())
    );
    f.revise(material).await;
    let stale = AiImpact::evaluate(f.author, &f.snapshot().await, &f.view().await)
        .is_stale(turn.answer_ref.content_id);
    let covered = f
        .service()
        .current_automatic_answer_ref(f.author, f.topic, QUESTION)
        .await
        .unwrap();
    assert_eq!(covered.is_none(), stale);
    // Same judgement as the visible candidate list; never more permissive.
    assert_eq!(covered.is_some(), !f.find(f.author, &[]).await.is_empty());
}

#[tokio::test]
async fn hidden_material_changes_leave_offer_and_reasons_identical_in_paired_worlds() {
    let f = Fixture::new().await;
    let private = f.material("Only me").await;
    f.claim(private).await;
    let turn = f.ask(QUESTION, None).await;
    f.share(&turn, vec![f.asker, f.third]).await;
    let before = f.find(f.asker, &[f.third]).await;
    assert_eq!(before.len(), 1);
    assert!(before[0].changed_context.is_empty());
    let used_before = f
        .service()
        .read(
            f.asker,
            &[f.third],
            f.topic,
            f.session,
            turn.answer_ref.content_id,
        )
        .await
        .unwrap();
    f.revise(private).await;
    assert!(f.snapshot().await.events.iter().any(|record| matches!(
        &record.event, DomainEvent::MaterialRevised(event) if event.material_id == private
    )));
    assert_eq!(f.find(f.asker, &[f.third]).await, before);
    assert_eq!(
        f.service()
            .read(
                f.asker,
                &[f.third],
                f.topic,
                f.session,
                turn.answer_ref.content_id
            )
            .await
            .unwrap(),
        used_before
    );
    assert!(
        f.find(f.author, &[f.author]).await.is_empty(),
        "the author's visible evidence really changed"
    );
}

#[tokio::test]
async fn distinct_recipient_uses_common_visible_evidence_not_either_individual_view() {
    let f = Fixture::new().await;
    let private = f.material("Only me").await;
    f.claim(private).await;
    let turn = f.ask(QUESTION, None).await;
    f.share(&turn, vec![f.asker]).await;
    let before = f.find(f.author, &[f.asker]).await;
    assert_eq!(before.len(), 1);
    let reverse_before = f.find(f.asker, &[f.author]).await;
    assert_eq!(reverse_before.len(), 1);
    f.revise(private).await;
    assert!(
        AiImpact::evaluate(f.author, &f.snapshot().await, &f.view().await)
            .is_stale(turn.answer_ref.content_id)
    );
    assert!(
        !AiImpact::evaluate(f.asker, &f.snapshot().await, &f.view().await)
            .is_stale(turn.answer_ref.content_id)
    );
    assert_eq!(f.find(f.author, &[f.asker]).await, before);
    assert_eq!(f.find(f.asker, &[f.author]).await, reverse_before);
    assert!(f
        .service()
        .read(
            f.author,
            &[f.asker],
            f.topic,
            f.session,
            turn.answer_ref.content_id
        )
        .await
        .unwrap()
        .is_some());
    assert!(f.find(f.author, &[f.author]).await.is_empty());
}

#[tokio::test]
async fn changed_context_reports_only_visible_kinds_after_the_exact_answer_cursor() {
    let f = Fixture::new().await;
    // These real events precede QuestionAnswered and must not become reasons.
    let prior_material = f.material("Topic members").await;
    f.claim(prior_material).await;
    f.invariant().await;
    f.ask(QUESTION, None).await;
    assert!(f.find(f.author, &[f.author]).await[0]
        .changed_context
        .is_empty());
    // All three kinds are new, not dependencies of the earlier answer.
    let later_material = f.material("Topic members").await;
    f.claim(later_material).await;
    f.invariant().await;
    let candidates = f.find(f.author, &[f.author]).await;
    assert_eq!(candidates.len(), 1);
    let reasons = &candidates[0].changed_context;
    assert_eq!(reasons.len(), 3);
    for kind in [
        ReuseContextChangeWire::Claim,
        ReuseContextChangeWire::Invariant,
        ReuseContextChangeWire::Material,
    ] {
        assert!(reasons.contains(&kind));
    }
    let hidden_fixture = Fixture::new().await;
    let turn = hidden_fixture.ask(QUESTION, None).await;
    hidden_fixture
        .share(&turn, vec![hidden_fixture.asker])
        .await;
    let before_hidden = hidden_fixture
        .find(hidden_fixture.asker, &[hidden_fixture.asker])
        .await;
    assert_eq!(before_hidden.len(), 1);
    assert!(before_hidden[0].changed_context.is_empty());
    let hidden = hidden_fixture.material("Only me").await;
    hidden_fixture.revise(hidden).await;
    let after_hidden = hidden_fixture
        .find(hidden_fixture.asker, &[hidden_fixture.asker])
        .await;
    assert!(after_hidden[0].changed_context.is_empty());
    assert_eq!(after_hidden, before_hidden);
}

/// Revoke after the initial workbench snapshot has been captured, before the
/// caller can return its contents. Subsequent snapshots see the real stop event.
struct StopAfterSnapshot<'a> {
    fixture: &'a Fixture,
    share: Uuid,
    calls: AtomicUsize,
}

#[async_trait]
impl AccessReadPort for StopAfterSnapshot<'_> {
    async fn topic_access_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.fixture.store.topic_access_snapshot(topic).await
    }
    async fn topic_access_snapshots(
        &self,
        who: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.fixture.store.topic_access_snapshots(who).await
    }
}

#[async_trait]
impl WorkbenchReadPort for StopAfterSnapshot<'_> {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let snapshot = self.fixture.store.workbench_snapshot(topic).await?;
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            self.fixture.stop(self.share).await;
        }
        Ok(snapshot)
    }
}

#[tokio::test]
async fn second_snapshot_revocation_removes_every_candidate_field_from_find_and_use() {
    for use_answer in [false, true] {
        let f = Fixture::new().await;
        let turn = f.ask(QUESTION, None).await;
        let share = f.share(&turn, vec![f.asker]).await;
        assert_eq!(f.find(f.asker, &[f.asker]).await.len(), 1);
        let reads = StopAfterSnapshot {
            fixture: &f,
            share,
            calls: AtomicUsize::new(0),
        };
        let service = ReuseCandidates::new(f.store.as_ref(), &reads, f.store.as_ref());
        if use_answer {
            assert_eq!(
                service
                    .read(
                        f.asker,
                        &[f.asker],
                        f.topic,
                        f.session,
                        turn.answer_ref.content_id
                    )
                    .await
                    .unwrap(),
                None
            );
        } else {
            let candidates = service
                .find(f.asker, &[f.asker], f.topic, QUESTION, None)
                .await
                .unwrap();
            assert!(
                candidates.is_empty(),
                "no author, question, mode, answer, or reasons may survive revocation"
            );
        }
        assert!(
            reads.calls.load(Ordering::SeqCst) >= 2,
            "reuse owns a second snapshot"
        );
    }
}

#[tokio::test]
async fn listing_and_use_leave_ledger_budget_and_model_calls_unchanged_but_asking_again_debits() {
    let f = Fixture::new().await;
    let turn = f.ask(QUESTION, None).await;
    f.share(&turn, vec![f.asker]).await;
    let events_before = f.store.events();
    let state_before = f.view().await.state;
    let model_before = f.model.0.load(Ordering::SeqCst);
    assert_eq!(model_before, 1);
    for who in [f.author, f.asker] {
        assert_eq!(f.find(who, &[who]).await.len(), 1);
        assert!(f
            .service()
            .read(who, &[who], f.topic, f.session, turn.answer_ref.content_id)
            .await
            .unwrap()
            .is_some());
    }
    assert_eq!(
        f.store.events(),
        events_before,
        "reads must not append any event, including personal-understanding events"
    );
    assert_eq!(f.view().await.state, state_before);
    assert_eq!(f.model.0.load(Ordering::SeqCst), model_before);
    f.ask(QUESTION, None).await;
    assert_eq!(
        f.view().await.state.questions_used,
        state_before.questions_used + 1
    );
    assert_eq!(f.model.0.load(Ordering::SeqCst), model_before + 1);
    assert_eq!(
        f.store
            .events()
            .iter()
            .filter(|record| matches!(
                record.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
            ))
            .count(),
        2
    );
}

#[tokio::test]
async fn real_alignment_stance_and_agreement_records_do_not_influence_reuse_output() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    let claim = f.claim(material).await;
    let question = handle_understanding(
        f.store.as_ref(),
        UnderstandingReads {
            reads: f.store.clone(),
            access: f.store.clone(),
            sessions: None,
        },
        &f.ids,
        &f.clock,
        &principal(f.author),
        UnderstandingCommandWire {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            action: UnderstandingActionWire::PoseKeyQuestion {
                question: "Who makes the final decision?".into(),
            },
        },
    )
    .await
    .unwrap()
    .target_id;
    let turn = f.ask(QUESTION, None).await;
    f.share(&turn, vec![f.asker]).await;
    let before = f.find(f.asker, &[f.asker]).await;
    assert_eq!(before.len(), 1);
    let topic_version = f.snapshot().await.access.facts.version;
    for who in [f.author, f.asker] {
        for action in [
            UnderstandingActionWire::RecordAlignment {
                topic_version,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: question,
                    answer: "A person, not an AI answer".into(),
                    meaning_unclear: false,
                }],
                reason: "My own explanation".into(),
                personal: None,
            },
            UnderstandingActionWire::RecordStance {
                topic_version,
                position: "Support".into(),
                reason: "My own position".into(),
                audience: "TopicMembers".into(),
            },
        ] {
            handle_understanding(
                f.store.as_ref(),
                UnderstandingReads {
                    reads: f.store.clone(),
                    access: f.store.clone(),
                    sessions: None,
                },
                &f.ids,
                &f.clock,
                &principal(who),
                UnderstandingCommandWire {
                    command_id: f.ids.next_uuid(),
                    topic_id: f.topic,
                    action,
                },
            )
            .await
            .unwrap();
        }
    }
    handle_agreement(
        f.store.as_ref(),
        f.store.clone(),
        f.store.clone(),
        &f.ids,
        &f.clock,
        &principal(f.author),
        AgreementCommandWire {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            action: AgreementActionWire::ProposeDecision {
                topic_version,
                wording: "Keep the person's decision separate".into(),
                conditions: String::new(),
                uncertainty: String::new(),
                premises: Vec::new(),
            },
        },
    )
    .await
    .unwrap();
    for who in [f.author, f.asker, f.third] {
        handle_agreement(
            f.store.as_ref(),
            f.store.clone(),
            f.store.clone(),
            &f.ids,
            &f.clock,
            &principal(who),
            AgreementCommandWire {
                command_id: f.ids.next_uuid(),
                topic_id: f.topic,
                action: AgreementActionWire::RecordDecisionStatement {
                    topic_version,
                    wording_version: 1,
                    position: if who == f.third { "Hold" } else { "Agree" }.into(),
                    reason: "An explicit personal decision".into(),
                    audience: "RelatedMembers".into(),
                },
            },
        )
        .await
        .unwrap();
    }
    let events = f.store.events();
    assert_eq!(
        events
            .iter()
            .filter(|r| matches!(r.event, DomainEvent::AlignmentRecorded(_)))
            .count(),
        2
    );
    assert_eq!(
        events
            .iter()
            .filter(|r| matches!(r.event, DomainEvent::StanceRecorded(_)))
            .count(),
        2
    );
    assert_eq!(
        events
            .iter()
            .filter(|r| matches!(r.event, DomainEvent::DecisionStatementRecorded(_)))
            .count(),
        3
    );
    assert_eq!(f.find(f.asker, &[f.asker]).await, before);
    assert_eq!(
        f.service()
            .read(
                f.asker,
                &[f.asker],
                f.topic,
                f.session,
                turn.answer_ref.content_id
            )
            .await
            .unwrap(),
        Some(before[0].clone())
    );
    assert_eq!(
        f.store.events(),
        events,
        "reuse must not turn another member's answer into personal records"
    );

    // A real correction creates AlignmentInvalidated as well as the ordinary
    // context cause. Remove only the ordinary cause to prove reuse does not
    // interpret personal alignment invalidation as dependency evidence.
    let objection = f
        .execute(WorkbenchActionWire::RaiseObjection {
            claim_id: claim,
            version: 1,
            cited_evidence: None,
            reason: "Correct the reviewed conclusion".into(),
        })
        .await
        .target_id;
    f.execute(WorkbenchActionWire::ResolveObjection {
        objection_id: objection,
        version: 1,
        claim_version: 1,
        status: "Accepted".into(),
        known_reason: None,
        state: "Uncertainty".into(),
        evidence: vec![MaterialCitationWire {
            material_id: material,
            version: 1,
        }],
        condition: None,
        result: "A corrected conclusion".into(),
    })
    .await;
    let mut personal_only_cause = f.snapshot().await;
    assert!(personal_only_cause
        .events
        .iter()
        .any(|r| matches!(r.event, DomainEvent::AlignmentInvalidated(_))));
    personal_only_cause
        .events
        .retain(|r| !matches!(r.event, DomainEvent::TopicContextAdvanced(_)));
    assert!(
        AiImpact::evaluate(f.asker, &personal_only_cause, &f.view().await)
            .is_stale(turn.answer_ref.content_id),
        "the unfiltered evaluator would interpret the actual alignment cause"
    );
    let mut no_personal_records = personal_only_cause.clone();
    no_personal_records.events.retain(|r| {
        !matches!(
            r.event,
            DomainEvent::AlignmentRecorded(_)
                | DomainEvent::AlignmentInvalidated(_)
                | DomainEvent::StanceRecorded(_)
                | DomainEvent::DecisionProposed(_)
                | DomainEvent::DecisionRevised(_)
                | DomainEvent::DecisionStatementRecorded(_)
        )
    });
    let personal = FixedSnapshot {
        store: f.store.clone(),
        snapshot: personal_only_cause,
    };
    let absent = FixedSnapshot {
        store: f.store.clone(),
        snapshot: no_personal_records,
    };
    let with_personal = ReuseCandidates::new(f.store.as_ref(), &personal, f.store.as_ref())
        .find(f.asker, &[f.asker], f.topic, QUESTION, None)
        .await
        .unwrap();
    let without_personal = ReuseCandidates::new(f.store.as_ref(), &absent, f.store.as_ref())
        .find(f.asker, &[f.asker], f.topic, QUESTION, None)
        .await
        .unwrap();
    assert_eq!(with_personal.len(), 1);
    assert_eq!(
        with_personal, without_personal,
        "personal records must not influence either candidate existence or metadata"
    );
}

#[tokio::test]
async fn revised_evidence_corrected_claims_and_revised_invariants_reject_direct_and_transitive_answers(
) {
    for change in ["material", "claim", "invariant"] {
        let f = Fixture::new().await;
        let material = f.material("Topic members").await;
        let claim = f.claim(material).await;
        let invariant = f.invariant().await;
        let direct = f.ask(QUESTION, None).await;
        let follow_up_question = "How should we proceed with that review?";
        let transitive = f.ask(follow_up_question, None).await;
        assert!(
            transitive
                .provenance
                .as_ref()
                .unwrap()
                .used_content
                .contains(&direct.answer_ref),
            "the follow-up must really depend on the earlier answer"
        );
        f.share(&direct, vec![f.asker]).await;
        f.share(&transitive, vec![f.asker]).await;
        match change {
            "material" => f.revise(material).await,
            "claim" => {
                let objection = f
                    .execute(WorkbenchActionWire::RaiseObjection {
                        claim_id: claim,
                        version: 1,
                        cited_evidence: None,
                        reason: "The earlier conclusion needs a correction".into(),
                    })
                    .await
                    .target_id;
                f.execute(WorkbenchActionWire::ResolveObjection {
                    objection_id: objection,
                    version: 1,
                    claim_version: 1,
                    status: "Accepted".into(),
                    known_reason: None,
                    state: "Uncertainty".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: material,
                        version: 1,
                    }],
                    condition: None,
                    result: "The reviewed conclusion is corrected".into(),
                })
                .await;
            }
            "invariant" => {
                f.execute(WorkbenchActionWire::ReviseInvariant {
                    invariant_id: invariant,
                    version: 1,
                    statement: "Two people must review the decision".into(),
                    source: "Revised review policy".into(),
                    applicability: "Every decision".into(),
                    reason: "The review requirements changed".into(),
                })
                .await;
            }
            _ => panic!("the test enumerates only supported context changes"),
        }
        let impact = AiImpact::evaluate(f.asker, &f.snapshot().await, &f.view().await);
        assert!(impact.is_stale(direct.answer_ref.content_id), "{change}");
        assert!(
            impact
                .stale(transitive.answer_ref.content_id)
                .contains(&ideapot_wire::AiStaleReasonWire::DependsOnStaleAnswer),
            "{change}"
        );
        for who in [f.author, f.asker] {
            assert!(f.find(who, &[who]).await.is_empty(), "{change}");
            assert!(
                f.service()
                    .find(who, &[who], f.topic, follow_up_question, None)
                    .await
                    .unwrap()
                    .is_empty(),
                "{change}"
            );
            for turn in [&direct, &transitive] {
                assert!(
                    f.service()
                        .read(who, &[who], f.topic, f.session, turn.answer_ref.content_id)
                        .await
                        .unwrap()
                        .is_none(),
                    "{change}"
                );
            }
        }
    }
}

/// A typed projection fixture for comparing worlds that differ only in
/// personal-record events; the session and ledger remain actual command output.
struct FixedSnapshot {
    store: Arc<MemoryCommitPort>,
    snapshot: WorkbenchSnapshot,
}

#[async_trait]
impl AccessReadPort for FixedSnapshot {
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
impl WorkbenchReadPort for FixedSnapshot {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        Ok((topic == self.snapshot.access.facts.topic_id).then(|| self.snapshot.clone()))
    }
}

#[tokio::test]
async fn unshared_prior_turn_is_unknown_lineage_before_and_after_a_source_change() {
    let f = Fixture::new().await;
    let material = f.material("Topic members").await;
    f.claim(material).await;
    let prior = f.ask("What does this source establish?", None).await;
    let later = f.ask(QUESTION, None).await;
    // The current assembler also includes the claim directly in later asks.
    // Represent a valid source-only turn with a typed provenance fixture so
    // the regression isolates the private intermediate answer, not the claim.
    let mut view = f.view().await;
    let provenance = view.turns.last_mut().unwrap().provenance.as_mut().unwrap();
    provenance.used_content = vec![prior.answer_ref.clone()];
    provenance.used_event_ids = vec![prior.event_id];
    let sessions = SessionFixture {
        store: f.store.clone(),
        view,
    };
    f.share(&later, vec![f.asker, f.third]).await;
    let service = ReuseCandidates::new(&sessions, f.store.as_ref(), f.store.as_ref());
    let before = service
        .find(f.asker, &[f.third], f.topic, QUESTION, None)
        .await
        .unwrap();
    assert!(
        before.is_empty(),
        "unreadable prior turns have unknown lineage before any revision"
    );
    let used_before = service
        .read(
            f.asker,
            &[f.third],
            f.topic,
            f.session,
            later.answer_ref.content_id,
        )
        .await
        .unwrap();
    assert!(used_before.is_none());
    assert!(
        service
            .read(
                f.asker,
                &[f.third],
                f.topic,
                f.session,
                prior.answer_ref.content_id,
            )
            .await
            .unwrap()
            .is_none(),
        "the intermediate answer is not shared"
    );

    f.revise(material).await;
    let snapshot = f.snapshot().await;
    let unfiltered = AiImpact::evaluate(f.asker, &snapshot, &sessions.view);
    assert!(unfiltered.is_stale(prior.answer_ref.content_id));
    assert!(
        unfiltered
            .stale(later.answer_ref.content_id)
            .contains(&ideapot_wire::AiStaleReasonWire::DependsOnStaleAnswer),
        "the full private session would suppress the later answer"
    );
    // Unknown lineage is excluded both before and after the revision, rather
    // than falsely treating an unreadable intermediate answer as a fresh leaf.
    assert_eq!(
        service
            .find(f.asker, &[f.third], f.topic, QUESTION, None)
            .await
            .unwrap(),
        before
    );
    assert_eq!(
        service
            .read(
                f.asker,
                &[f.third],
                f.topic,
                f.session,
                later.answer_ref.content_id,
            )
            .await
            .unwrap(),
        used_before
    );
    assert!(
        service
            .find(f.author, &[f.author], f.topic, QUESTION, None)
            .await
            .unwrap()
            .is_empty(),
        "the author can read the prior turn and therefore sees the transitive stale dependency"
    );
}

const EXPERT_ANSWER: &str = "Review the sampling plan before the results";

impl Fixture {
    async fn member(&self, member_id: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &principal(self.author),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                member_id,
                action,
            },
        )
        .await
        .unwrap();
    }

    /// The author asks `recipient` about `turn`; the request is sent at once.
    async fn expert_request(&self, turn: &SessionTurn, recipient: Uuid, question: &str) -> Uuid {
        let summary = request_expert_clarification(
            &ideapot_application::ExpertRequestPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(self.author),
            ideapot_application::ExpertClarificationRequest {
                session_id: self.session,
                command_id: self.ids.next_uuid(),
                recipient_id: recipient,
                source_turn_id: turn.event_id,
                question: question.into(),
                reason: "They ran the review".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(summary.status, ExpertRequestStatus::Pending);
        summary.request_id
    }

    async fn expert_answer(&self, responder: Uuid, request: Uuid) {
        answer_expert_request(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(responder),
            ideapot_application::ExpertAnswerRequest {
                topic_id: self.topic,
                request_id: request,
                command_id: self.ids.next_uuid(),
                answer: EXPERT_ANSWER.into(),
            },
        )
        .await
        .unwrap();
    }

    /// The asker's request to the related `asker` member, answered.
    async fn answered_expert_request(&self) -> Uuid {
        let turn = self.ask(QUESTION, Some("clarification")).await;
        let request = self.expert_request(&turn, self.asker, QUESTION).await;
        self.expert_answer(self.asker, request).await;
        request
    }

    async fn expert_find(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
    ) -> Vec<ExpertAnswerCandidateWire> {
        self.service()
            .find_expert_answers(asker, recipients, self.topic, QUESTION)
            .await
            .unwrap()
    }

    async fn expert_read(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        request: Uuid,
    ) -> Option<ExpertAnswerCandidateWire> {
        self.service()
            .read_expert_answer(asker, recipients, self.topic, request)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn an_expert_answer_is_offered_to_both_parties_for_the_same_normalized_question() {
    let f = Fixture::new().await;
    // The requester's turn was asked in a facilitation mode; the request has
    // none and matching never compares modes.
    let turn = f.ask(QUESTION, Some("clarification")).await;
    let turns_before = f
        .service()
        .find(
            f.author,
            &[f.author],
            f.topic,
            QUESTION,
            Some("clarification"),
        )
        .await
        .unwrap();
    assert_eq!(turns_before.len(), 1);
    let request = f.expert_request(&turn, f.asker, QUESTION).await;
    assert!(
        f.expert_find(f.author, &[f.author]).await.is_empty(),
        "an open request has no answer to offer"
    );
    let version = f.snapshot().await.access.facts.version;
    f.expert_answer(f.asker, request).await;

    let events = f.store.events();
    let model_calls = f.model.0.load(Ordering::SeqCst);
    let found = f
        .service()
        .find_expert_answers(
            f.author,
            &[f.author],
            f.topic,
            " ｗｈａｔ  SHOULD we review ?! ",
        )
        .await
        .unwrap();
    assert_eq!(
        found,
        vec![ExpertAnswerCandidateWire {
            request_id: request.to_string(),
            source: ExpertAnswerSourceWire::AnswerToYou,
            author: "asker".into(),
            requester: "You".into(),
            question: QUESTION.into(),
            answer: EXPERT_ANSWER.into(),
            context_topic_version: version,
            changed_context: Vec::new(),
        }]
    );
    // The responder sees their own answer to the author's request.
    let own = f.expert_find(f.asker, &[f.asker]).await;
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].source, ExpertAnswerSourceWire::YourAnswer);
    assert_eq!(
        (own[0].author.as_str(), own[0].requester.as_str()),
        ("You", "author")
    );
    assert_eq!(own[0].answer, EXPERT_ANSWER);
    // The composer pair (requester and the same expert) sees it too.
    assert_eq!(f.expert_find(f.author, &[f.author, f.asker]).await, found);
    assert_eq!(f.expert_find(f.asker, &[f.author]).await, own);
    assert_eq!(
        f.expert_read(f.author, &[f.author], request).await,
        Some(found[0].clone())
    );
    assert_eq!(
        f.expert_read(f.author, &[f.author, f.asker], request).await,
        Some(found[0].clone())
    );

    // A related third member never read it: no pair with them, and nothing
    // for them alone.
    for (asker, recipients) in [
        (f.author, vec![f.author, f.third]),
        (f.author, vec![f.third]),
        (f.asker, vec![f.third]),
        (f.third, vec![f.third]),
    ] {
        assert!(f.expert_find(asker, &recipients).await.is_empty());
        assert!(f.expert_read(asker, &recipients, request).await.is_none());
    }
    // Paraphrases and too-short questions are not the same question.
    for question in ["Which issues need our review?", "ab?"] {
        assert!(f
            .service()
            .find_expert_answers(f.author, &[f.author], f.topic, question)
            .await
            .unwrap()
            .is_empty());
    }

    assert_eq!(f.store.events(), events, "reads append nothing");
    assert_eq!(f.model.0.load(Ordering::SeqCst), model_calls);
    // The turn path is unaffected by the expert answer.
    assert_eq!(
        f.service()
            .find(
                f.author,
                &[f.author],
                f.topic,
                QUESTION,
                Some("clarification")
            )
            .await
            .unwrap(),
        turns_before
    );
    assert!(f.find(f.asker, &[f.asker]).await.is_empty());
}

#[tokio::test]
async fn withdrawn_declined_and_unreadable_answers_are_not_offered() {
    for case in [
        "withdrawn",
        "declined",
        "responder removed",
        "responder unrelated",
    ] {
        let f = Fixture::new().await;
        let turn = f.ask(QUESTION, None).await;
        let request = f.expert_request(&turn, f.asker, QUESTION).await;
        if case == "declined" {
            decline_expert_request(
                &ideapot_application::ExpertExchangePorts {
                    commit: f.store.as_ref(),
                    sessions: f.store.as_ref(),
                    workbench: f.store.as_ref(),
                    content: f.store.as_ref(),
                    ids: &f.ids,
                    clock: &f.clock,
                },
                &principal(f.asker),
                ideapot_application::ExpertDeclineRequest {
                    topic_id: f.topic,
                    request_id: request,
                    command_id: f.ids.next_uuid(),
                    note: Some("Not my area".into()),
                },
            )
            .await
            .unwrap();
        } else {
            f.expert_answer(f.asker, request).await;
            assert_eq!(
                f.expert_find(f.author, &[f.author]).await.len(),
                1,
                "{case}"
            );
            match case {
                "withdrawn" => {
                    withdraw_expert_answer(
                        &ideapot_application::ExpertExchangePorts {
                            commit: f.store.as_ref(),
                            sessions: f.store.as_ref(),
                            workbench: f.store.as_ref(),
                            content: f.store.as_ref(),
                            ids: &f.ids,
                            clock: &f.clock,
                        },
                        &principal(f.asker),
                        ideapot_application::ExpertAnswerWithdrawalRequest {
                            topic_id: f.topic,
                            request_id: request,
                            command_id: f.ids.next_uuid(),
                        },
                    )
                    .await
                    .unwrap();
                }
                "responder removed" => f.member(f.asker, MembershipAction::Remove).await,
                _ => {
                    f.member(f.asker, MembershipAction::Remove).await;
                    f.member(f.asker, MembershipAction::Admit).await;
                }
            }
        }
        for (asker, recipients) in [
            (f.author, vec![f.author]),
            (f.author, vec![f.author, f.asker]),
            (f.asker, vec![f.asker]),
        ] {
            // A responder who is no longer related stays a member, so the
            // requester alone still reads the answer (as on the sent list);
            // the responder can no longer read the request itself.
            let offered = case == "responder unrelated" && recipients == [f.author];
            assert_eq!(
                f.expert_find(asker, &recipients).await.len(),
                usize::from(offered),
                "{case}"
            );
            assert_eq!(
                f.expert_read(asker, &recipients, request).await.is_some(),
                offered,
                "{case}"
            );
        }
    }
}

#[tokio::test]
async fn expert_answer_reasons_are_common_visible_changes_after_the_answer() {
    let f = Fixture::new().await;
    // Context recorded before the answer is not a reason.
    let prior = f.material("Topic members").await;
    f.claim(prior).await;
    f.invariant().await;
    let request = f.answered_expert_request().await;
    for (asker, recipients) in [
        (f.author, vec![f.author]),
        (f.asker, vec![f.asker]),
        (f.author, vec![f.author, f.asker]),
    ] {
        assert!(f.expert_find(asker, &recipients).await[0]
            .changed_context
            .is_empty());
    }
    let later = f.material("Topic members").await;
    f.claim(later).await;
    f.invariant().await;
    for (asker, recipients) in [
        (f.author, vec![f.author]),
        (f.asker, vec![f.asker]),
        (f.author, vec![f.author, f.asker]),
    ] {
        let candidates = f.expert_find(asker, &recipients).await;
        assert_eq!(
            candidates.len(),
            1,
            "a change is a reason, not an exclusion"
        );
        let reasons = &candidates[0].changed_context;
        assert_eq!(reasons.len(), 3);
        for kind in [
            ReuseContextChangeWire::Claim,
            ReuseContextChangeWire::Invariant,
            ReuseContextChangeWire::Material,
        ] {
            assert!(reasons.contains(&kind));
        }
        assert_eq!(
            f.expert_read(asker, &recipients, request).await,
            Some(candidates[0].clone())
        );
    }
}

#[tokio::test]
async fn automatic_answer_ref_covers_a_current_expert_answer_only_until_context_changes() {
    let f = Fixture::new().await;
    let request = f.answered_expert_request().await;
    let events = f.store.events();
    let model = f.model.0.load(Ordering::SeqCst);
    let current = |owner: Uuid| {
        let service = f.service();
        async move {
            service
                .current_automatic_answer_ref(owner, f.topic, QUESTION)
                .await
                .unwrap()
        }
    };
    // The requester and the answering expert each cover their own question;
    // a third member sees nothing, and no event or model call is added.
    let requester = current(f.author).await;
    let expert = current(f.asker).await;
    assert!(requester.is_some());
    assert_eq!(requester, expert);
    assert!(current(f.third).await.is_none());
    assert!(f
        .expert_read(f.author, &[f.author], request)
        .await
        .is_some());
    assert_eq!(f.store.events(), events);
    assert_eq!(f.model.0.load(Ordering::SeqCst), model);
    // A later visible context change is a reason for the 4.3 display and an
    // exclusion for automation.
    let later = f.material("Topic members").await;
    f.claim(later).await;
    assert!(!f.expert_find(f.author, &[f.author]).await[0]
        .changed_context
        .is_empty());
    assert!(current(f.author).await.is_none());
    assert!(current(f.asker).await.is_none());
}

#[tokio::test]
async fn a_hidden_material_change_does_not_leak_into_expert_answer_reasons() {
    let f = Fixture::new().await;
    let request = f.answered_expert_request().await;
    let responder_before = f.expert_find(f.asker, &[f.asker]).await;
    let pair_before = f.expert_find(f.author, &[f.author, f.asker]).await;
    let read_before = f.expert_read(f.asker, &[f.asker], request).await;
    assert_eq!(responder_before.len(), 1);
    assert!(responder_before[0].changed_context.is_empty());
    assert_eq!(pair_before.len(), 1);
    assert!(pair_before[0].changed_context.is_empty());

    // Only the author can see this material and its revision.
    let hidden = f.material("Only me").await;
    f.revise(hidden).await;
    assert_eq!(f.expert_find(f.asker, &[f.asker]).await, responder_before);
    assert_eq!(
        f.expert_find(f.author, &[f.author, f.asker]).await,
        pair_before
    );
    assert_eq!(
        f.expert_read(f.asker, &[f.asker], request).await,
        read_before
    );
    assert_eq!(
        f.expert_find(f.author, &[f.author]).await[0].changed_context,
        vec![ReuseContextChangeWire::Material],
        "the author's own view really changed"
    );
}

#[tokio::test]
async fn an_expert_answer_does_not_cross_topics() {
    let f = Fixture::new().await;
    let request = f.answered_expert_request().await;
    let other_topic = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(f.author),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Isolated topic".into(),
            purpose: "Same wording does not bridge topics".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    assert!(f
        .service()
        .find_expert_answers(f.author, &[f.author], other_topic, QUESTION)
        .await
        .unwrap()
        .is_empty());
    assert!(f
        .service()
        .read_expert_answer(f.author, &[f.author], other_topic, request)
        .await
        .unwrap()
        .is_none());
    assert_eq!(f.expert_find(f.author, &[f.author]).await.len(), 1);
}

/// Removes the responder after the first workbench snapshot was captured.
struct RemoveAfterSnapshot<'a> {
    fixture: &'a Fixture,
    calls: AtomicUsize,
}

#[async_trait]
impl AccessReadPort for RemoveAfterSnapshot<'_> {
    async fn topic_access_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.fixture.store.topic_access_snapshot(topic).await
    }
    async fn topic_access_snapshots(
        &self,
        who: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.fixture.store.topic_access_snapshots(who).await
    }
}

#[async_trait]
impl WorkbenchReadPort for RemoveAfterSnapshot<'_> {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let snapshot = self.fixture.store.workbench_snapshot(topic).await?;
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            self.fixture
                .member(self.fixture.asker, MembershipAction::Remove)
                .await;
        }
        Ok(snapshot)
    }
}

#[tokio::test]
async fn a_responder_removed_after_the_first_snapshot_drops_the_expert_answer() {
    for use_answer in [false, true] {
        let f = Fixture::new().await;
        let request = f.answered_expert_request().await;
        assert_eq!(f.expert_find(f.author, &[f.author]).await.len(), 1);
        let reads = RemoveAfterSnapshot {
            fixture: &f,
            calls: AtomicUsize::new(0),
        };
        let service = ReuseCandidates::new(f.store.as_ref(), &reads, f.store.as_ref());
        if use_answer {
            assert_eq!(
                service
                    .read_expert_answer(f.author, &[f.author], f.topic, request)
                    .await
                    .unwrap(),
                None
            );
        } else {
            assert!(service
                .find_expert_answers(f.author, &[f.author], f.topic, QUESTION)
                .await
                .unwrap()
                .is_empty());
        }
        assert!(reads.calls.load(Ordering::SeqCst) >= 2);
    }
}
