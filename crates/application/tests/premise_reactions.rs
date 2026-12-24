// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Premise-change reactions of workbench commands against the in-memory
//! ledger (story 5.4): a review that changes a chain claim's state or
//! condition, an accepted correction of a chain claim and a change of a Topic
//! members material the chain cites advance the topic context with a
//! `PremiseChanged` cause in the same batch; unlinked claims, evidence-only
//! reviews and Only-me materials never do. Every trigger-capable command
//! declares the decision stream and the target chain's claim streams whether
//! or not it triggers, and the recorded change reads back with its exact,
//! viewer-scoped sentence.

use ideapot_wire::MessageCodeWire;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    agreement::decision_stream_id,
    approve_data_processing, ask_question, handle_agreement, handle_membership, handle_open_topic,
    handle_share_items, handle_understanding, handle_workbench, open_ai_session,
    services::{
        ai_impact::AiImpact,
        premise::{change_text, changes_wire, recorded_changes},
    },
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        notification_reads::NotificationReads,
    },
    Actor, ActorKind, AiSessionModelPorts, AiSessionReadPort, ApproveDataProcessing,
    AskQuestionRequest, ChangeCause, ChangeCauseKind, ChangeTarget, CommandExecutionGuard,
    CommitBatch, CommitPort, CommitReceipt, DomainEvent, EpistemicState, IdempotencyKey,
    MembershipAction, MembershipRequest, ModelAnswer, ModelError, ModelPort, ModelRequest,
    OpenTopicRequest, PartialPerspective, PortError, PremiseSourceKind, Principal, ShareItemsPorts,
    SharingService, TopicSnapshotGuard, UnderstandingReads, Uuid, WorkbenchCommandPorts,
    WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
    AiStaleReasonWire,
};
use parking_lot::Mutex;

/// A model that answers every question with one recorded hypothesis.
#[derive(Default)]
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
            evidence: Vec::new(),
            hypotheses: vec!["Recorded hypothesis".into()],
            unknowns: Vec::new(),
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

/// Topic owner; records the claims and the Topic members memo.
const OWNER: u128 = 1;
/// Related member who proposes and aligns.
const A: u128 = 2;
/// Related member.
const B: u128 = 3;
/// Member who is not related.
const C: u128 = 4;
const OUTSIDER: u128 = 99;

const P: &str = "Most decisions are written down";
const Q: &str = "Teams keep meeting notes";
const U: &str = "Lunch moved to noon";
const Q_CONDITION: &str = "Check three team folders";
const MEMO: &str = "Pilot memo";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn human(n: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(n).to_string(),
        },
    }
}

fn cite(material_id: Uuid, version: u64) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id,
        version,
    }
}

fn expected(batch: &CommitBatch) -> BTreeMap<Uuid, u64> {
    batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect()
}

/// Delegates to the store and keeps every committed batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
}

#[async_trait]
impl CommitPort for Recording {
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
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.batches.lock().push(batch.clone());
        self.store.commit(batch).await
    }
}

/// Serves one fixed snapshot: the command judges on s1 while later commits land.
struct Frozen(WorkbenchSnapshot);

#[async_trait]
impl WorkbenchReadPort for Frozen {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
    }
}

/// Owner, related members A and B, unrelated member C; the owner's Topic
/// members memo; claims P (citing the memo), Q and U, all conditional
/// assumptions; `P DependsOn Q`; and A's key question.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    memo: Uuid,
    p: Uuid,
    q: Uuid,
    u: Uuid,
    question: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for (member, handle) in [(OWNER, "owner"), (A, "zara"), (B, "mina"), (C, "yuna")] {
            store.set_handle(id(member), handle);
        }
        let mut f = Self {
            store,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            topic: Uuid::nil(),
            memo: Uuid::nil(),
            p: Uuid::nil(),
            q: Uuid::nil(),
            u: Uuid::nil(),
            question: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = handle_open_topic(
            f.store.as_ref(),
            &f.ids,
            f.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: f.command(),
                title: "Written decisions".into(),
                purpose: "Decide the written-decision pilot".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        for member in [A, B, C] {
            f.member(member, MembershipAction::Admit).await;
        }
        for (member, reason) in [(A, "Runs the pilot"), (B, "Reviews the pilot")] {
            f.member(
                member,
                MembershipAction::Relate {
                    reason: reason.into(),
                },
            )
            .await;
        }
        f.memo = f.material(OWNER, MEMO, "Topic members").await;
        f.p = f
            .claim(
                P,
                "Confirm with the decision log audit",
                vec![cite(f.memo, 1)],
            )
            .await;
        f.q = f.claim(Q, Q_CONDITION, Vec::new()).await;
        f.u = f.claim(U, "Ask the canteen", Vec::new()).await;
        f.relate(f.p, f.q).await;
        f.question = f
            .understand(
                A,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the pilot change?".into(),
                },
            )
            .await;
        f
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn member(&self, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: self.command(),
                topic_id: self.topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    /// Runs one workbench command on `reads`, returning its result and the
    /// batch it committed, if any.
    async fn run_on(
        &self,
        who: u128,
        action: WorkbenchActionWire,
        reads: Arc<dyn WorkbenchReadPort>,
    ) -> (Result<Uuid, WorkbenchError>, Option<CommitBatch>) {
        let recording = Recording {
            store: self.store.clone(),
            batches: Mutex::new(Vec::new()),
        };
        let result = handle_workbench(
            WorkbenchCommandPorts {
                commit: &recording,
                reads,
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            WorkbenchCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .map(|result| result.target_id);
        let batch = recording.batches.lock().pop();
        (result, batch)
    }

    /// Runs one workbench command that must succeed, returning its batch.
    async fn run(&self, who: u128, action: WorkbenchActionWire) -> CommitBatch {
        let (result, batch) = self.run_on(who, action, self.store.clone()).await;
        result.expect("workbench command");
        batch.expect("committed batch")
    }

    async fn target(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        let (result, _) = self.run_on(who, action, self.store.clone()).await;
        result.expect("workbench command")
    }

    async fn material(&self, who: u128, title: &str, audience: &str) -> Uuid {
        self.target(
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: title.into(),
                body: "Original".into(),
                audience: audience.into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        )
        .await
    }

    async fn claim(
        &self,
        body: &str,
        condition: &str,
        evidence: Vec<MaterialCitationWire>,
    ) -> Uuid {
        self.target(
            OWNER,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: "Conditional assumption".into(),
                evidence,
                condition: Some(condition.into()),
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
    }

    async fn relate(&self, claim_id: Uuid, related_claim_id: Uuid) {
        self.target(
            OWNER,
            WorkbenchActionWire::RelateClaim {
                claim_id,
                related_claim_id,
                kind: "Depends on".into(),
            },
        )
        .await;
    }

    /// A review of `claim` at its current claim version.
    fn review(
        &self,
        claim: Uuid,
        state: &str,
        condition: Option<&str>,
        evidence: Vec<MaterialCitationWire>,
    ) -> WorkbenchActionWire {
        WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: self.claim_version(claim),
            condition: condition.map(Into::into),
            state: state.into(),
            evidence,
            result: "Reviewed against the pilot log".into(),
            interprets: None,
        }
    }

    async fn understand(&self, who: u128, action: UnderstandingActionWire) -> Uuid {
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            UnderstandingCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("understanding record")
        .target_id
    }

    /// A's aligned understanding check at the current topic version.
    async fn align(&self) -> Uuid {
        self.understand(
            A,
            UnderstandingActionWire::RecordAlignment {
                topic_version: self.version().await,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: self.question,
                    answer: "It writes decisions down".into(),
                    meaning_unclear: false,
                }],
                reason: "I follow the pilot".into(),
                personal: None,
            },
        )
        .await
    }

    /// A proposes wording v1 linking `premises`.
    async fn propose(&self, premises: Vec<Uuid>) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(A),
            AgreementCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action: AgreementActionWire::ProposeDecision {
                    topic_version: self.version().await,
                    wording: "Adopt a written-decision pilot".into(),
                    conditions: String::new(),
                    uncertainty: String::new(),
                    premises,
                },
            },
        )
        .await
        .expect("proposal");
    }

    /// `who` shares their material directly with `recipient` through the
    /// previewed sharing command; returns the share id.
    async fn share(&self, who: u128, material_id: Uuid, recipient: u128) -> Uuid {
        let sessions = Arc::new(NotificationReads::default());
        let items = vec![ShareSelectionWire::Material { material_id }];
        let preview = SharingService::new(self.store.clone(), sessions.clone(), self.store.clone())
            .preview(
                id(who),
                SharingPreviewRequestWire {
                    topic_id: self.topic,
                    items: items.clone(),
                    recipients: vec![id(recipient)],
                },
            )
            .await
            .expect("sharing preview");
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions,
                content: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            ShareItemsWire {
                command_id: self.command(),
                topic_id: self.topic,
                items,
                recipients: vec![id(recipient)],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .expect("share")[0]
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }

    async fn version(&self) -> u64 {
        self.snapshot().await.access.facts.version
    }

    fn stream_version(&self, stream: Uuid) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .count() as u64
    }

    /// The claim's record plus its reviews; relations do not count.
    fn claim_version(&self, claim: Uuid) -> u64 {
        1 + self
            .store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(&recorded.event, DomainEvent::ClaimReviewed(review) if review.claim_id == claim)
            })
            .count() as u64
    }

    fn premise_cause(&self, event_id: Uuid) -> ChangeCause {
        ChangeCause {
            kind: ChangeCauseKind::PremiseChanged,
            target: ChangeTarget::Decision {
                id: decision_stream_id(self.topic),
            },
            event_id,
        }
    }
}

/// Asserts `event` is a premise advance of `f.topic` caused by `source`.
fn assert_premise_advance(f: &Fixture, event: &DomainEvent, source: Uuid) {
    let DomainEvent::TopicContextAdvanced(advanced) = event else {
        panic!("expected a topic context advance, got {event:?}");
    };
    assert_eq!(advanced.topic_id, f.topic);
    assert_eq!(advanced.cause, Some(f.premise_cause(source)));
    assert_eq!(advanced.material_id, None);
    assert_eq!(advanced.material_version, None);
}

/// One material change of the premise matrix. Every material of this file is
/// a Markdown `memo.md` at v1, so the same action fits the Topic members memo
/// and Only-me notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MaterialChange {
    Revise,
    Withdraw,
    ReportAccessLost,
}

impl MaterialChange {
    const ALL: [Self; 3] = [Self::Revise, Self::Withdraw, Self::ReportAccessLost];

    fn action(self, material_id: Uuid) -> WorkbenchActionWire {
        match self {
            Self::Revise => WorkbenchActionWire::ReviseMaterial {
                material_id,
                version: 1,
                filename: "memo.md".into(),
                body: "Revised".into(),
                reason: "The log moved".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
            Self::Withdraw => WorkbenchActionWire::WithdrawMaterial {
                material_id,
                reason: "The memo was superseded".into(),
            },
            Self::ReportAccessLost => WorkbenchActionWire::ReportMaterialAccessLost {
                material_id,
                reason: "The shared drive moved".into(),
            },
        }
    }

    /// Whether `event` is this change's source event for `material_id`.
    fn is_source(self, event: &DomainEvent, material_id: Uuid) -> bool {
        match (self, event) {
            (Self::Revise, DomainEvent::MaterialRevised(event)) => {
                event.material_id == material_id && event.version == 2
            }
            (Self::Withdraw, DomainEvent::MaterialWithdrawn(event)) => {
                event.material_id == material_id
            }
            (Self::ReportAccessLost, DomainEvent::MaterialAccessLost(event)) => {
                event.material_id == material_id
            }
            _ => false,
        }
    }

    /// The kind of the direct material cause.
    fn cause_kind(self) -> ChangeCauseKind {
        match self {
            Self::Revise => ChangeCauseKind::MaterialRevised,
            Self::Withdraw => ChangeCauseKind::MaterialWithdrawn,
            Self::ReportAccessLost => ChangeCauseKind::MaterialAccessLost,
        }
    }

    /// The material version the direct reaction carries: a revision's new
    /// version, otherwise the current one.
    fn direct_version(self) -> u64 {
        match self {
            Self::Revise => 2,
            Self::Withdraw | Self::ReportAccessLost => 1,
        }
    }

    fn premise_source(self) -> PremiseSourceKind {
        match self {
            Self::Revise => PremiseSourceKind::MaterialRevised { version: 2 },
            Self::Withdraw => PremiseSourceKind::MaterialWithdrawn,
            Self::ReportAccessLost => PremiseSourceKind::MaterialAccessLost,
        }
    }

    /// What the premise sentence says happened to the material.
    fn sentence(self) -> &'static str {
        match self {
            Self::Revise => "changed from v1 to v2",
            Self::Withdraw => "was withdrawn",
            Self::ReportAccessLost => "has an unavailable original location",
        }
    }

    /// The existing guard rule: a Topic members revision keeps no topic
    /// guard; withdrawals, lost access and Only-me revisions keep one.
    fn topic_members_guarded(self) -> bool {
        self != Self::Revise
    }
}

#[tokio::test]
async fn an_unlinked_review_declares_the_chain_but_does_not_advance() {
    let f = Fixture::new().await;
    f.propose(vec![f.p]).await;
    let alignment = f.align().await;
    let version = f.version().await;

    let batch = f
        .run(OWNER, f.review(f.u, "Uncertainty", None, Vec::new()))
        .await;

    assert_eq!(batch.events.len(), 1, "only the review");
    assert!(matches!(
        batch.events[0].event,
        DomainEvent::ClaimReviewed(_)
    ));
    assert_eq!(f.version().await, version, "the topic did not advance");
    assert_eq!(
        f.stream_version(alignment),
        1,
        "the alignment stays current"
    );
    assert_eq!(
        expected(&batch),
        BTreeMap::from([
            (f.topic, version),
            (f.u, 1),
            (decision_stream_id(f.topic), 1),
            (f.p, 2),
            (f.q, 1),
        ]),
        "the existing streams plus the decision and every target chain claim"
    );
    assert_eq!(batch.topic_guard, None);
    assert!(recorded_changes(&f.snapshot().await).is_empty());
}

#[tokio::test]
async fn a_chain_state_change_advances_once_and_invalidates_the_alignment() {
    let f = Fixture::new().await;
    f.propose(vec![f.p]).await;
    let alignment = f.align().await;
    let version = f.version().await;

    let batch = f
        .run(OWNER, f.review(f.q, "Uncertainty", None, Vec::new()))
        .await;

    assert_eq!(batch.events.len(), 3, "{:?}", batch.events);
    let source = batch.events[0].header.event_id;
    assert!(
        matches!(&batch.events[0].event, DomainEvent::ClaimReviewed(review) if review.claim_id == f.q)
    );
    assert_premise_advance(&f, &batch.events[1].event, source);
    let DomainEvent::AlignmentInvalidated(invalidated) = &batch.events[2].event else {
        panic!("expected an alignment invalidation");
    };
    assert_eq!(invalidated.alignment_id, alignment);
    assert_eq!(invalidated.cause, Some(f.premise_cause(source)));
    assert_eq!(invalidated.material_id, None);
    assert_eq!(invalidated.material_version, None);
    assert_eq!(invalidated.topic_version, version + 1);
    for reaction in &batch.events[1..] {
        assert_eq!(reaction.header.causation_id, source);
    }
    assert_eq!(batch.events[1].header.stream_id, f.topic);
    assert_eq!(batch.events[2].header.stream_id, alignment);
    assert_eq!(
        expected(&batch),
        BTreeMap::from([
            (f.topic, version),
            (f.q, 1),
            (decision_stream_id(f.topic), 1),
            (f.p, 2),
            (alignment, 1),
            (ideapot_application::official_stream_id(f.topic), 0),
        ])
    );
    assert_eq!(batch.topic_guard, None);
    assert_eq!(f.version().await, version + 1);

    let snapshot = f.snapshot().await;
    let changes = recorded_changes(&snapshot);
    assert_eq!(changes.len(), 1);
    let change = &changes[0];
    assert_eq!(change.cause, f.premise_cause(source));
    assert_eq!(change.topic_version, version + 1);
    assert_eq!(change.hit.premise, f.p);
    assert_eq!(change.hit.path, vec![f.p, f.q]);
    assert_eq!(change.hit.wording_versions, vec![1]);
    assert_eq!(change.hit.material, None);
    assert_eq!(
        change.previous_state,
        Some(EpistemicState::ConditionalAssumption)
    );
    assert_eq!(change.state, Some(EpistemicState::Uncertainty));
    assert!(!change.corrected);
    assert_eq!(change.source, PremiseSourceKind::Review);
    assert_eq!(change.recorded_at, batch.events[0].header.recorded_at);

    let text = format!(
        "Premise changed — review needed: “{Q}”, on which decision premise “{P}” depends, changed from Conditional assumption to Uncertainty at Topic v{}.",
        version + 1
    );
    for viewer in [OWNER, A, B, C] {
        assert_eq!(
            change_text(id(viewer), &snapshot, f.store.as_ref(), change)
                .await
                .unwrap(),
            Some(text.clone())
        );
    }
    assert_eq!(
        change_text(id(OUTSIDER), &snapshot, f.store.as_ref(), change)
            .await
            .unwrap(),
        None,
        "no sentence for a non-member"
    );
    let wires = changes_wire(id(C), &snapshot, f.store.as_ref(), &changes)
        .await
        .unwrap();
    assert_eq!(wires.len(), 1);
    assert_eq!(wires[0].topic_version, version + 1);
    assert_eq!(wires[0].premise_claim_id, f.p);
    assert_eq!(wires[0].text, text);
    assert_eq!(wires[0].path, vec![P.to_string(), Q.to_string()]);
    assert!(
        changes_wire(id(OUTSIDER), &snapshot, f.store.as_ref(), &changes)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn only_a_changed_condition_text_advances_a_same_state_review() {
    let f = Fixture::new().await;
    f.propose(vec![f.p]).await;
    let version = f.version().await;

    // The same state and condition text, and an evidence-only review; each
    // is built at the claim version the previous one left.
    for (condition, evidence) in [
        (Some(Q_CONDITION), Vec::new()),
        (None, vec![cite(f.memo, 1)]),
    ] {
        let action = f.review(f.q, "Conditional assumption", condition, evidence);
        let batch = f.run(OWNER, action).await;
        assert_eq!(batch.events.len(), 1, "{:?}", batch.events);
        assert!(expected(&batch).contains_key(&decision_stream_id(f.topic)));
        assert_eq!(f.version().await, version);
    }

    let batch = f
        .run(
            OWNER,
            f.review(
                f.q,
                "Conditional assumption",
                Some("Check four team folders"),
                Vec::new(),
            ),
        )
        .await;
    assert_eq!(batch.events.len(), 2, "no alignment to invalidate");
    let source = batch.events[0].header.event_id;
    assert_premise_advance(&f, &batch.events[1].event, source);
    assert_eq!(batch.events[1].header.causation_id, source);
    assert_eq!(f.version().await, version + 1);

    let snapshot = f.snapshot().await;
    let changes = recorded_changes(&snapshot);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        change_text(id(B), &snapshot, f.store.as_ref(), &changes[0])
            .await
            .unwrap(),
        Some(format!(
            "Premise changed — review needed: the condition of “{Q}”, on which decision premise “{P}” depends, changed at Topic v{}.",
            version + 1
        ))
    );
}

#[tokio::test]
async fn a_review_without_a_linked_decision_never_advances() {
    let f = Fixture::new().await;
    let version = f.version().await;

    let batch = f
        .run(OWNER, f.review(f.p, "Uncertainty", None, Vec::new()))
        .await;

    assert_eq!(batch.events.len(), 1);
    assert_eq!(f.version().await, version);
    assert_eq!(
        expected(&batch),
        BTreeMap::from([
            (f.topic, version),
            (f.p, 2),
            (decision_stream_id(f.topic), 0)
        ]),
        "the absent decision is declared at version 0"
    );
}

#[tokio::test]
async fn an_accepted_correction_keeps_its_direct_reaction_and_adds_one_premise_advance() {
    let f = Fixture::new().await;
    f.propose(vec![f.p]).await;
    let objection = f
        .target(
            OWNER,
            WorkbenchActionWire::RaiseObjection {
                claim_id: f.p,
                version: f.claim_version(f.p),
                cited_evidence: None,
                reason: "The audit is not scheduled".into(),
            },
        )
        .await;
    let alignment = f.align().await;
    let version = f.version().await;

    let batch = f
        .run(
            OWNER,
            WorkbenchActionWire::ResolveObjection {
                objection_id: objection,
                version: 1,
                claim_version: f.claim_version(f.p),
                status: "Accepted".into(),
                known_reason: None,
                state: "Conditional assumption".into(),
                evidence: vec![cite(f.memo, 1)],
                condition: None,
                result: "The memo confirms the audit".into(),
            },
        )
        .await;

    assert_eq!(batch.events.len(), 5, "{:?}", batch.events);
    let source = batch.events[0].header.event_id;
    assert!(
        matches!(&batch.events[0].event, DomainEvent::ClaimReviewed(review) if review.claim_id == f.p)
    );
    assert!(
        matches!(&batch.events[1].event, DomainEvent::ObjectionResolved(resolved) if resolved.review_event_id == Some(source))
    );
    let correction = ChangeCause {
        kind: ChangeCauseKind::ClaimCorrected,
        target: ChangeTarget::Claim { id: f.p },
        event_id: source,
    };
    let DomainEvent::TopicContextAdvanced(direct) = &batch.events[2].event else {
        panic!("expected the direct correction advance");
    };
    assert_eq!(direct.cause, Some(correction.clone()));
    assert_eq!((direct.material_id, direct.material_version), (None, None));
    let DomainEvent::AlignmentInvalidated(invalidated) = &batch.events[3].event else {
        panic!("expected the direct alignment invalidation");
    };
    assert_eq!(invalidated.alignment_id, alignment);
    assert_eq!(invalidated.cause, Some(correction));
    assert_eq!(invalidated.topic_version, version + 1);
    assert_premise_advance(&f, &batch.events[4].event, source);
    assert_eq!(batch.events[4].header.stream_id, f.topic);
    for reaction in &batch.events[1..] {
        assert_eq!(reaction.header.causation_id, source);
    }
    let declared = expected(&batch);
    assert_eq!(declared.get(&decision_stream_id(f.topic)), Some(&1));
    assert_eq!(declared.get(&f.q), Some(&1));
    assert!(
        batch.topic_guard.is_some(),
        "objection commands keep their guard"
    );
    assert_eq!(f.version().await, version + 2, "two advances in one batch");

    let snapshot = f.snapshot().await;
    let changes = recorded_changes(&snapshot);
    assert_eq!(changes.len(), 1);
    assert!(changes[0].corrected);
    assert_eq!(changes[0].topic_version, version + 2);
    assert_eq!(changes[0].hit.path, vec![f.p]);
    assert_eq!(
        change_text(id(A), &snapshot, f.store.as_ref(), &changes[0])
            .await
            .unwrap(),
        Some(format!(
            "Premise changed — review needed: decision premise “{P}” was corrected after an objection at Topic v{}.",
            version + 2
        ))
    );
}

#[tokio::test]
async fn every_cited_topic_members_material_change_adds_one_premise_advance() {
    for change in MaterialChange::ALL {
        let f = Fixture::new().await;
        f.propose(vec![f.p]).await;
        let alignment = f.align().await;
        let version = f.version().await;
        let s1 = f.snapshot().await;
        let guard = TopicSnapshotGuard::for_topic(f.topic, s1.access.authorization_position);

        let batch = f.run(OWNER, change.action(f.memo)).await;

        assert_eq!(batch.events.len(), 4, "{change:?}: {:?}", batch.events);
        let source = batch.events[0].header.event_id;
        assert!(
            change.is_source(&batch.events[0].event, f.memo),
            "{change:?}: {:?}",
            batch.events[0].event
        );
        let direct_cause = ChangeCause {
            kind: change.cause_kind(),
            target: ChangeTarget::Material { id: f.memo },
            event_id: source,
        };
        let DomainEvent::TopicContextAdvanced(direct) = &batch.events[1].event else {
            panic!("{change:?}: expected the direct material advance");
        };
        assert_eq!(direct.topic_id, f.topic);
        assert_eq!(direct.cause, Some(direct_cause.clone()), "{change:?}");
        assert_eq!(
            (direct.material_id, direct.material_version),
            (Some(f.memo), Some(change.direct_version())),
            "{change:?}"
        );
        let DomainEvent::AlignmentInvalidated(invalidated) = &batch.events[2].event else {
            panic!("{change:?}: expected the direct alignment invalidation");
        };
        assert_eq!(invalidated.alignment_id, alignment);
        assert_eq!(
            invalidated.cause,
            Some(direct_cause),
            "{change:?}: the direct cause invalidates the alignment"
        );
        assert_eq!(
            (invalidated.material_id, invalidated.material_version),
            (Some(f.memo), Some(change.direct_version())),
            "{change:?}"
        );
        assert_eq!(invalidated.topic_version, version + 1, "{change:?}");
        assert_premise_advance(&f, &batch.events[3].event, source);
        assert_eq!(
            batch
                .events
                .iter()
                .map(|event| event.header.stream_id)
                .collect::<Vec<_>>(),
            vec![f.memo, f.topic, alignment, f.topic],
            "{change:?}"
        );
        for reaction in &batch.events[1..] {
            assert_eq!(reaction.header.causation_id, source, "{change:?}");
        }
        assert_eq!(
            expected(&batch),
            BTreeMap::from([
                (f.topic, version),
                (f.memo, 1),
                (decision_stream_id(f.topic), 1),
                (f.p, 2),
                (f.q, 1),
                (alignment, 1),
                (ideapot_application::official_stream_id(f.topic), 0),
            ]),
            "{change:?}: the existing streams plus the decision and every target chain claim"
        );
        assert_eq!(
            batch.topic_guard,
            change.topic_members_guarded().then_some(guard),
            "{change:?}: the existing guard rule is unchanged"
        );
        assert_eq!(f.version().await, version + 2, "{change:?}");

        let snapshot = f.snapshot().await;
        let changes = recorded_changes(&snapshot);
        assert_eq!(changes.len(), 1, "{change:?}");
        let recorded = &changes[0];
        assert_eq!(recorded.cause, f.premise_cause(source), "{change:?}");
        assert_eq!(recorded.topic_version, version + 2, "{change:?}");
        assert_eq!(recorded.source, change.premise_source(), "{change:?}");
        assert_eq!(recorded.hit.premise, f.p);
        assert_eq!(recorded.hit.material, Some(f.memo), "{change:?}");
        assert_eq!(recorded.hit.path, vec![f.p], "{change:?}");
        assert_eq!(
            (recorded.previous_state, recorded.state),
            (None, None),
            "{change:?}"
        );
        assert!(!recorded.corrected, "{change:?}");
        assert_eq!(recorded.recorded_at, batch.events[0].header.recorded_at);
        assert_eq!(
            change_text(id(C), &snapshot, f.store.as_ref(), recorded)
                .await
                .unwrap(),
            Some(format!(
                "Premise changed — review needed: “{MEMO}” {} at Topic v{}; it is cited by decision premise “{P}”.",
                change.sentence(),
                version + 2
            )),
            "{change:?}"
        );
    }
}

#[tokio::test]
async fn only_me_materials_and_evidence_only_reviews_never_react() {
    let f = Fixture::new().await;
    f.propose(vec![f.p]).await;
    let notes = f.material(A, "Private notes", "Only me").await;
    let version = f.version().await;

    // A cites the Only-me notes on the chain claim Q; state and condition stay.
    let batch = f
        .run(
            A,
            f.review(f.q, "Conditional assumption", None, vec![cite(notes, 1)]),
        )
        .await;
    assert_eq!(batch.events.len(), 1);
    assert_eq!(f.version().await, version);

    let batch = f
        .run(
            A,
            WorkbenchActionWire::ReviseMaterial {
                material_id: notes,
                version: 1,
                filename: "memo.md".into(),
                body: "Revised notes".into(),
                reason: "Corrected a date".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await;
    assert_eq!(batch.events.len(), 1, "{:?}", batch.events);
    assert!(
        expected(&batch).contains_key(&decision_stream_id(f.topic)),
        "declared whether or not it triggers"
    );
    assert_eq!(f.version().await, version);
    assert!(recorded_changes(&f.snapshot().await).is_empty());
}

#[tokio::test]
async fn only_me_withdrawals_and_access_losses_never_react_even_when_shared() {
    for change in [MaterialChange::Withdraw, MaterialChange::ReportAccessLost] {
        for shared in [false, true] {
            let f = Fixture::new().await;
            f.propose(vec![f.p]).await;
            let notes = f.material(A, "Private notes", "Only me").await;
            // A cites the Only-me notes on the chain claim Q; state and condition stay.
            let cited = f
                .run(
                    A,
                    f.review(f.q, "Conditional assumption", None, vec![cite(notes, 1)]),
                )
                .await;
            assert_eq!(cited.events.len(), 1, "{change:?}");
            if shared {
                f.share(A, notes, B).await;
            }
            let alignment = f.align().await;
            let version = f.version().await;

            if shared {
                // The existing rule refuses to revise an actively shared Only-me material.
                let before = f.store.event_count();
                let (result, refused) = f
                    .run_on(A, MaterialChange::Revise.action(notes), f.store.clone())
                    .await;
                assert_eq!(
                    result,
                    Err(WorkbenchError::Invalid(MessageCodeWire::StopSharingFirst)),
                    "{change:?}"
                );
                assert!(refused.is_none(), "{change:?}: nothing committed");
                assert_eq!(f.store.event_count(), before, "{change:?}");
            }

            let s1 = f.snapshot().await;
            let guard = TopicSnapshotGuard::for_topic(f.topic, s1.access.authorization_position);
            let batch = f.run(A, change.action(notes)).await;

            assert_eq!(batch.events.len(), 1, "{change:?}: {:?}", batch.events);
            assert!(
                change.is_source(&batch.events[0].event, notes),
                "{change:?}: {:?}",
                batch.events[0].event
            );
            assert_eq!(
                expected(&batch),
                BTreeMap::from([
                    (f.topic, version),
                    (notes, 1),
                    (decision_stream_id(f.topic), 1),
                    (f.p, 2),
                    (f.q, 2),
                ]),
                "{change:?}: declared whether or not it triggers"
            );
            assert_eq!(
                batch.topic_guard,
                Some(guard),
                "{change:?}: the existing guard rule is unchanged"
            );
            assert_eq!(
                f.version().await,
                version,
                "{change:?}: zero context advances"
            );
            assert_eq!(
                f.stream_version(alignment),
                1,
                "{change:?}: the alignment stays current"
            );
            assert!(
                recorded_changes(&f.snapshot().await).is_empty(),
                "{change:?}: no premise output"
            );
        }
    }
}

#[tokio::test]
async fn a_premise_linked_after_the_judgement_conflicts() {
    let f = Fixture::new().await;
    let s1 = f.snapshot().await;
    f.propose(vec![f.p]).await;
    let before = f.store.event_count();

    let (result, batch) = f
        .run_on(
            OWNER,
            f.review(f.q, "Uncertainty", None, Vec::new()),
            Arc::new(Frozen(s1)),
        )
        .await;

    assert_eq!(result, Err(WorkbenchError::Conflict));
    assert_eq!(
        batch.map(|batch| expected(&batch).get(&decision_stream_id(f.topic)).copied()),
        Some(Some(0)),
        "judged without a decision"
    );
    assert_eq!(f.store.event_count(), before, "nothing committed");
}

#[tokio::test]
async fn a_dependency_added_after_the_judgement_conflicts() {
    let f = Fixture::new().await;
    f.propose(vec![f.p]).await;
    let s1 = f.snapshot().await;
    // U joins the chain through Q after the review judged it unlinked.
    f.relate(f.q, f.u).await;
    let before = f.store.event_count();

    let (result, batch) = f
        .run_on(
            OWNER,
            f.review(f.u, "Uncertainty", None, Vec::new()),
            Arc::new(Frozen(s1)),
        )
        .await;

    assert_eq!(result, Err(WorkbenchError::Conflict));
    assert_eq!(
        batch.map(|batch| expected(&batch).get(&f.q).copied()),
        Some(Some(1)),
        "the chain claim was declared at its s1 version"
    );
    assert_eq!(f.store.event_count(), before, "nothing committed");
}

#[tokio::test]
async fn ai_derivatives_never_react_to_a_premise_advance() {
    let f = Fixture::new().await;
    f.propose(vec![f.p]).await;
    approve_data_processing(
        f.store.as_ref(),
        &f.ids,
        f.clock.as_ref(),
        &human(OWNER),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            approver_id: id(OWNER),
            criteria: Default::default(),
            approved_topic_ids: vec![f.topic],
        },
        f.command(),
    )
    .await
    .expect("approval");
    let session = open_ai_session(
        f.store.as_ref(),
        f.store.as_ref(),
        &f.ids,
        f.clock.as_ref(),
        &human(OWNER),
        f.topic,
        Some(10),
    )
    .await
    .expect("session")
    .session_id;
    ask_question(
        &AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: f.store.as_ref(),
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &Model,
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(OWNER),
        AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.command(),
            question: "Which decisions are written down?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .expect("answer");
    let view = f
        .store
        .session_content(session)
        .await
        .unwrap()
        .expect("session view");
    let answer = view.turns[0].answer_ref.content_id;

    // The premise P is corrected after an objection: one direct correction
    // advance plus one premise advance in the same batch.
    let objection = f
        .target(
            OWNER,
            WorkbenchActionWire::RaiseObjection {
                claim_id: f.p,
                version: f.claim_version(f.p),
                cited_evidence: None,
                reason: "The audit is not scheduled".into(),
            },
        )
        .await;
    let batch = f
        .run(
            OWNER,
            WorkbenchActionWire::ResolveObjection {
                objection_id: objection,
                version: 1,
                claim_version: f.claim_version(f.p),
                status: "Accepted".into(),
                known_reason: None,
                state: "Uncertainty".into(),
                evidence: vec![cite(f.memo, 1)],
                condition: None,
                result: "The memo shows no audit".into(),
            },
        )
        .await;
    let source = batch.events[0].header.event_id;
    assert_premise_advance(&f, &batch.events.last().expect("events").event, source);

    let impact = AiImpact::evaluate(id(OWNER), &f.snapshot().await, &view);
    assert_eq!(
        impact.stale(answer),
        vec![AiStaleReasonWire::ClaimCorrected],
        "only the direct correction stales the answer"
    );
    assert_eq!(
        impact.impacted_derivatives(&ChangeTarget::Claim { id: f.p }),
        BTreeSet::from([answer])
    );
    assert!(impact
        .impacted_derivatives(&ChangeTarget::Decision {
            id: decision_stream_id(f.topic)
        })
        .is_empty());
}
