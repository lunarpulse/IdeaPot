// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Officialization against the in-memory ledger: any current related member
//! records the wording every related member explicitly agreed to on the
//! topic's own official stream, in one guarded batch that names exactly the
//! topic, decision, official and agreeing-statement streams. Missing or stale
//! agreement, a changed topic or wording and any topic commit after the
//! judgement leave nothing behind; replays are served only after the person,
//! membership and relatedness checks; reads name current members only and
//! carry no identifiers; and nothing else in the topic changes.

use ideapot_wire::MessageCodeWire;
use std::sync::{
    atomic::{AtomicU64, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    agreement::decision_stream_id,
    canonicalize, handle_agreement, handle_membership, handle_open_topic, handle_understanding,
    handle_workbench, official_stream_id, officialize_decision,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, ClockPort, CommandExecutionGuard, CommentAdded,
    CommentVisibility, CommitBatch, CommitPort, CommitReceipt, ContentRef, ContentStorePort,
    DecisionOfficialized, DecisionPosition, DomainEvent, EventHeader, ExpectedStreamVersion,
    IdPort, IdempotencyKey, IdempotencyRecord, LedgerPosition, MembershipAction, MembershipRequest,
    OfficialAgreement, OfficialContent, OfficialContentService, OfficialMemberRecord,
    OfficializationReceipt, OfficializeDecisionRequest, OpenTopicRequest, PortError, Principal,
    RecordedDomainEvent, TopicAccessSnapshot, TopicCommandPorts, TopicSnapshotGuard,
    TopicUnderstandingService, TopicWorkbenchService, UnderstandingReads, Uuid, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire},
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
/// Related member who proposes.
const A: u128 = 2;
/// Related member.
const B: u128 = 3;
/// Member who is not related.
const C: u128 = 4;
const OUTSIDER: u128 = 99;

const NOT_RELATED: MessageCodeWire = MessageCodeWire::OfficializeOnlyRelated;
const NOT_HUMAN: MessageCodeWire = MessageCodeWire::PersonRequired;
const NO_DECISION: MessageCodeWire = MessageCodeWire::NoWordingToOfficialize;
const NOT_CONSENSUS: MessageCodeWire = MessageCodeWire::OfficializeNeedsAgreement;
const ALREADY_OFFICIAL: MessageCodeWire = MessageCodeWire::AlreadyOfficial;
const FORMER: &str = "a former member";

const WORDING: &str = "Run the bounded pilot";
const CONDITIONS: &str = "Only reversible steps";
const REVISED_WORDING: &str = "Run the two-team pilot";
const REVISED_UNCERTAINTY: &str = "Demand is unknown";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn principal(id: String, kind: ActorKind) -> Principal {
    Principal {
        actor: Actor { kind, id },
    }
}

fn human(n: u128) -> Principal {
    principal(id(n).to_string(), ActorKind::Human)
}

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

fn digest(topic: Uuid, topic_version: u64, wording_version: u64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"decision-officialize-v1");
    hasher.update(topic.as_bytes());
    hasher.update(topic_version.to_be_bytes());
    hasher.update(wording_version.to_be_bytes());
    hasher.finalize().into()
}

/// Owner `owner` (not related), related members `zara` (A) and `mina` (B) —
/// so handle order differs from member order — and the unrelated member
/// `yuna` (C); a Topic-members material for context changes and A's key
/// question for understanding checks.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    material: Uuid,
    material_version: AtomicU64,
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
            material: Uuid::nil(),
            material_version: AtomicU64::new(1),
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
                title: "Pilot".into(),
                purpose: "Decide the pilot".into(),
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
        f.material = f
            .workbench(
                OWNER,
                WorkbenchActionWire::RegisterMaterial {
                    filename: "memo.md".into(),
                    title: "Pilot memo".into(),
                    body: "Original".into(),
                    audience: "Topic members".into(),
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
            .expect("material");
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

    async fn workbench(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<Uuid, WorkbenchError> {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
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
        .map(|result| result.target_id)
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

    /// An aligned understanding check at the current topic version.
    async fn align(&self, who: u128) {
        self.understand(
            who,
            UnderstandingActionWire::RecordAlignment {
                topic_version: self.version().await,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: self.question,
                    answer: "SECRET-ALIGNMENT-ANSWER".into(),
                    meaning_unclear: false,
                }],
                reason: "SECRET-ALIGNMENT-REASON".into(),
                personal: None,
            },
        )
        .await;
    }

    async fn agreement(
        &self,
        who: u128,
        action: AgreementActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            AgreementCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    /// A proposes wording v1 with conditions and no uncertainty.
    async fn propose(&self) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: String::new(),
            premises: Vec::new(),
        };
        self.agreement(A, action).await.expect("proposal");
    }

    /// `who` revises the current wording `wording_version` into the next one.
    async fn revise(&self, who: u128, wording_version: u64) {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version,
            wording: REVISED_WORDING.into(),
            conditions: String::new(),
            uncertainty: REVISED_UNCERTAINTY.into(),
            reason: "Scope grew".into(),
            premises: Vec::new(),
        };
        self.agreement(who, action).await.expect("revision");
    }

    /// A statement at the current topic version.
    async fn state(&self, who: u128, wording_version: u64, position: &str) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.version().await,
            wording_version,
            position: position.into(),
            reason: "SECRET-STATEMENT-REASON".into(),
            audience: "RelatedMembers".into(),
        };
        self.agreement(who, action).await.expect("statement");
    }

    /// The owner revises the Topic-members material: the topic advances.
    async fn advance(&self) {
        let version = self.material_version.fetch_add(1, Ordering::SeqCst);
        let before = self.version().await;
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviseMaterial {
                material_id: self.material,
                version,
                filename: "memo.md".into(),
                body: format!("Revised {version}"),
                reason: "SECRET-REVISION-REASON".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await
        .expect("material revision");
        assert_eq!(self.version().await, before + 1, "the topic advanced");
    }

    /// Both related members check their understanding and agree on `wording`.
    async fn agree_all(&self, wording: u64) {
        for member in [A, B] {
            self.align(member).await;
        }
        for member in [A, B] {
            self.state(member, wording, "Agree").await;
        }
    }

    /// Consensus on wording v1 at the current topic version.
    async fn agreed(&self) {
        self.propose().await;
        self.agree_all(1).await;
    }

    /// A ledger commit attributed to no topic.
    async fn unrelated(&self) {
        let stream = self.command();
        let event = DomainEvent::CommentAdded(CommentAdded {
            comment_id: 1,
            author_id: id(OWNER).to_string(),
            body: "unrelated".into(),
            reputation_score: Default::default(),
            parent_id: None,
            visibility: CommentVisibility::Public,
        });
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version: 0,
                }],
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: self.ids.next_event_id(),
                        causation_id: stream,
                        correlation_id: stream,
                        actor: human(OWNER).actor,
                        recorded_at: self.clock.now_micros(),
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: vec![],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Unrelated".into(),
                        scope_marker: "unrelated".into(),
                        key: stream,
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .expect("unrelated commit");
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

    fn wording_version(&self) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::DecisionProposed(_) | DomainEvent::DecisionRevised(_)
                )
            })
            .count() as u64
    }

    /// `who`'s latest Agree on `wording`.
    fn latest_agree(&self, who: u128, wording: u64) -> Uuid {
        self.store
            .events()
            .iter()
            .rev()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::DecisionStatementRecorded(statement)
                    if statement.member == id(who)
                        && statement.wording_version == wording
                        && statement.position == DecisionPosition::Agree =>
                {
                    Some(statement.statement_id)
                }
                _ => None,
            })
            .expect("agree statement")
    }

    fn official_events(&self) -> Vec<DecisionOfficialized> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::DecisionOfficialized(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// A new command at the current topic and wording versions.
    async fn request(&self) -> OfficializeDecisionRequest {
        OfficializeDecisionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            topic_version: self.version().await,
            wording_version: self.wording_version(),
        }
    }

    async fn officialize(
        &self,
        who: u128,
        request: OfficializeDecisionRequest,
    ) -> Result<OfficializationReceipt, WorkbenchError> {
        officialize_decision(&self.ports(), &human(who), request).await
    }

    async fn officialize_now(&self, who: u128) -> Result<OfficializationReceipt, WorkbenchError> {
        let request = self.request().await;
        self.officialize(who, request).await
    }

    fn service(&self) -> OfficialContentService {
        OfficialContentService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn content(&self, viewer: u128) -> OfficialContent {
        self.service()
            .official_content(id(viewer), self.topic)
            .await
            .expect("official content")
            .0
    }
}

/// Delegates to the store, counting every port call and keeping each batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
}

impl Recording {
    fn new(store: Arc<MemoryCommitPort>) -> Self {
        Self {
            store,
            calls: AtomicUsize::new(0),
            batches: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl CommitPort for Recording {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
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
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.batches.lock().push(batch.clone());
        self.store.commit(batch).await
    }
}

#[async_trait]
impl WorkbenchReadPort for Recording {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

/// What lands between an official read's snapshot and its access recheck.
enum Change {
    Remove(u128),
    Advance,
    Unrelated,
}

/// Commits `change` when the official read rechecks access.
struct DuringRecheck {
    fixture: Arc<Fixture>,
    change: Change,
}

#[async_trait]
impl AccessReadPort for DuringRecheck {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        match self.change {
            Change::Remove(member) => {
                self.fixture.member(member, MembershipAction::Remove).await;
            }
            Change::Advance => self.fixture.advance().await,
            Change::Unrelated => self.fixture.unrelated().await,
        }
        self.fixture.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.fixture.store.topic_access_snapshots(principal).await
    }
}

/// Pauses precisely the wire-only premise hydration, not the official bodies.
struct PremiseContentGate {
    store: Arc<MemoryCommitPort>,
    premise: ContentRef,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
    hits: AtomicUsize,
}

#[async_trait]
impl ContentStorePort for PremiseContentGate {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if reference == &self.premise {
            self.hits.fetch_add(1, Ordering::SeqCst);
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

#[tokio::test]
async fn a_related_member_records_the_agreed_wording_in_one_guarded_batch() {
    let f = Fixture::new().await;
    f.agreed().await;
    let version = f.version().await;
    let position = f.snapshot().await.access.authorization_position;
    let before = f.store.event_count();
    let recording = Recording::new(f.store.clone());
    let command = f.command();
    let receipt = officialize_decision(
        &TopicCommandPorts {
            commit: &recording,
            reads: &recording,
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(A),
        OfficializeDecisionRequest {
            topic_id: f.topic,
            command_id: command,
            topic_version: version,
            wording_version: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(receipt.official_version, 1);
    assert!(!receipt.cursor.is_empty());
    assert_eq!(f.store.event_count(), before + 1);

    let batches = recording.batches.lock().clone();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    let decision = decision_stream_id(f.topic);
    let official = official_stream_id(f.topic);
    let (agree_a, agree_b) = (f.latest_agree(A, 1), f.latest_agree(B, 1));
    // Exactly the topic, decision, official and agreeing-statement streams.
    assert_eq!(
        batch.expected_versions,
        vec![
            ExpectedStreamVersion {
                stream_id: f.topic,
                version,
            },
            ExpectedStreamVersion {
                stream_id: decision,
                version: 1,
            },
            ExpectedStreamVersion {
                stream_id: official,
                version: 0,
            },
            ExpectedStreamVersion {
                stream_id: agree_a,
                version: 1,
            },
            ExpectedStreamVersion {
                stream_id: agree_b,
                version: 1,
            },
        ]
    );
    assert_eq!(
        batch.topic_guard,
        Some(TopicSnapshotGuard::for_topic(f.topic, position))
    );
    assert!(batch.content_writes.is_empty(), "no new bodies");
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(A),
            command_type: "OfficializeDecision".into(),
            scope_marker: f.topic.to_string(),
            key: command,
        }
    );
    assert_eq!(
        batch.idempotency.request_digest,
        digest(f.topic, version, 1)
    );
    assert_eq!(batch.idempotency.result_bytes, br#"{"official_version":1}"#);

    let proposed = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::DecisionProposed(event) => Some(event),
            _ => None,
        })
        .unwrap();
    assert!(proposed.conditions.is_some());
    assert!(proposed.uncertainty.is_none());
    assert_eq!(batch.events.len(), 1);
    let recorded = &batch.events[0];
    assert_eq!(
        recorded.event,
        DomainEvent::DecisionOfficialized(DecisionOfficialized {
            schema_version: 1,
            official_version: 1,
            decision_id: decision,
            topic_id: f.topic,
            wording_version: 1,
            topic_version: version,
            // The agreed references themselves, never copies.
            wording: proposed.wording,
            conditions: proposed.conditions,
            uncertainty: None,
            // Related-set order, each with the Agree that counted.
            agreements: vec![
                OfficialAgreement {
                    member: id(A),
                    statement_id: agree_a,
                },
                OfficialAgreement {
                    member: id(B),
                    statement_id: agree_b,
                },
            ],
            officialized_by: id(A),
        })
    );
    assert_eq!(recorded.header.stream_id, official);
    assert_eq!(recorded.header.causation_id, command);
    assert_eq!(recorded.header.correlation_id, command);
    assert_eq!(recorded.header.actor, human(A).actor);
    assert_eq!(recorded.header.recorded_at, f.clock.now_micros());
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    assert_eq!(f.store.events().last(), Some(recorded));
    assert_eq!(f.version().await, version, "the topic does not advance");
}

#[tokio::test]
async fn the_owner_adds_nothing_and_unrelated_members_cannot_officialize() {
    let f = Fixture::new().await;
    f.agreed().await;
    let before = f.store.event_count();
    for who in [OWNER, C] {
        assert_eq!(f.officialize_now(who).await, Err(invalid(NOT_RELATED)));
    }
    assert_eq!(f.store.event_count(), before);
    // The owner is not related, so the owner's agreement is not required.
    let receipt = f.officialize_now(B).await.unwrap();
    assert_eq!(receipt.official_version, 1);
    assert_eq!(f.official_events()[0].officialized_by, id(B));
}

#[tokio::test]
async fn missing_withheld_or_earlier_agreement_never_commits() {
    for case in 0..4 {
        let f = Fixture::new().await;
        f.propose().await;
        for member in [A, B] {
            f.align(member).await;
        }
        f.state(A, 1, "Agree").await;
        match case {
            // B has not stated.
            0 => {}
            1 => f.state(B, 1, "Hold").await,
            2 => f.state(B, 1, "Dissent").await,
            // Both agreed on v1, which is no longer the current wording.
            _ => {
                f.state(B, 1, "Agree").await;
                f.revise(A, 1).await;
                assert_eq!(f.wording_version(), 2);
            }
        }
        let before = f.store.event_count();
        assert_eq!(
            f.officialize_now(A).await,
            Err(invalid(NOT_CONSENSUS)),
            "case {case}"
        );
        assert_eq!(f.store.event_count(), before);
        assert!(f.official_events().is_empty());
    }
}

#[tokio::test]
async fn a_single_related_members_agreement_is_not_consensus() {
    let f = Fixture::new().await;
    f.member(B, MembershipAction::Remove).await;
    f.align(A).await;
    f.propose().await;
    f.state(A, 1, "Agree").await;
    let before = f.store.event_count();
    assert_eq!(f.officialize_now(A).await, Err(invalid(NOT_CONSENSUS)));
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn without_decision_wording_there_is_nothing_to_officialize() {
    let f = Fixture::new().await;
    let request = OfficializeDecisionRequest {
        wording_version: 1,
        ..f.request().await
    };
    assert_eq!(f.officialize(A, request).await, Err(invalid(NO_DECISION)));
    assert!(f.official_events().is_empty());
}

#[tokio::test]
async fn a_context_change_conflicts_and_statements_from_before_it_do_not_count() {
    let f = Fixture::new().await;
    f.agreed().await;
    let previewed = f.request().await;
    f.advance().await;
    let before = f.store.event_count();
    assert_eq!(
        f.officialize(A, previewed).await,
        Err(WorkbenchError::Conflict)
    );
    // Re-requested at the new topic version before anyone states again.
    assert_eq!(f.officialize_now(A).await, Err(invalid(NOT_CONSENSUS)));
    assert_eq!(f.store.event_count(), before);
    assert!(f.official_events().is_empty());
}

#[tokio::test]
async fn any_topic_commit_after_the_judgement_rejects_the_whole_batch() {
    // A wording revision, a new Dissent on its own new stream, a context
    // change, and even an unrelated member's understanding check: the
    // topic-wide guard rejects them all after the judged snapshot.
    for change in 0..4 {
        let f = Arc::new(Fixture::new().await);
        f.agreed().await;
        let request = f.request().await;
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move { writer.officialize(A, request).await });
        hold.wait_held().await;
        match change {
            0 => f.revise(B, 1).await,
            1 => f.state(B, 1, "Dissent").await,
            2 => f.advance().await,
            _ => f.align(C).await,
        }
        let before = f.store.event_count();
        hold.release();
        assert_eq!(
            pending.await.unwrap(),
            Err(WorkbenchError::Conflict),
            "change {change}"
        );
        assert_eq!(f.store.event_count(), before);
        assert!(f.official_events().is_empty());
    }
}

#[tokio::test]
async fn concurrent_officializations_commit_once_and_the_loser_finds_it_official() {
    let f = Arc::new(Fixture::new().await);
    f.agreed().await;
    let request = f.request().await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let first = request.clone();
    let pending = tokio::spawn(async move { writer.officialize(A, first).await });
    hold.wait_held().await;
    let winner = f.officialize_now(B).await.unwrap();
    assert_eq!(winner.official_version, 1);
    let before = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), before);
    // The loser's retry of its own command is judged again.
    assert_eq!(
        f.officialize(A, request).await,
        Err(invalid(ALREADY_OFFICIAL))
    );
    let official = f.official_events();
    assert_eq!(official.len(), 1);
    assert_eq!(official[0].officialized_by, id(B));
}

#[tokio::test]
async fn a_retry_replays_its_receipt_and_changed_or_new_requests_do_not_commit() {
    let f = Fixture::new().await;
    f.agreed().await;
    let request = f.request().await;
    let first = f.officialize(A, request.clone()).await.unwrap();
    let before = f.store.event_count();
    assert_eq!(f.officialize(A, request.clone()).await, Ok(first));
    for changed in [
        OfficializeDecisionRequest {
            topic_version: request.topic_version - 1,
            ..request.clone()
        },
        OfficializeDecisionRequest {
            wording_version: 2,
            ..request.clone()
        },
    ] {
        assert_eq!(
            f.officialize(A, changed).await,
            Err(WorkbenchError::Conflict)
        );
    }
    assert_eq!(f.officialize_now(A).await, Err(invalid(ALREADY_OFFICIAL)));
    assert_eq!(f.officialize_now(B).await, Err(invalid(ALREADY_OFFICIAL)));
    assert_eq!(f.store.event_count(), before);
    assert_eq!(f.official_events().len(), 1);
}

#[tokio::test]
async fn a_replay_is_served_only_after_membership_and_relatedness_checks() {
    let f = Fixture::new().await;
    f.agreed().await;
    let request = f.request().await;
    f.officialize(B, request.clone()).await.unwrap();
    // Removed and admitted again: a member, no longer related.
    f.member(B, MembershipAction::Remove).await;
    f.member(B, MembershipAction::Admit).await;
    let before = f.store.event_count();
    assert_eq!(
        f.officialize(B, request.clone()).await,
        Err(invalid(NOT_RELATED))
    );
    f.member(B, MembershipAction::Remove).await;
    assert_eq!(
        f.officialize(B, request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.store.event_count(), before + 1, "only the removal");
    assert_eq!(f.official_events().len(), 1);
}

#[tokio::test]
async fn outsiders_missing_topics_and_unparsable_principals_look_alike() {
    let f = Fixture::new().await;
    f.agreed().await;
    let before = f.store.event_count();
    let request = f.request().await;
    let missing = Uuid::from_u128(0xDEAD);
    for (who, topic_id) in [
        (human(OUTSIDER), f.topic),
        (human(A), missing),
        (principal("not-a-uuid".into(), ActorKind::Human), f.topic),
    ] {
        assert_eq!(
            officialize_decision(
                &f.ports(),
                &who,
                OfficializeDecisionRequest {
                    topic_id,
                    ..request.clone()
                },
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(f.store.event_count(), before);
    for (viewer, topic_id) in [(OUTSIDER, f.topic), (A, missing)] {
        assert_eq!(
            f.service().official_content(id(viewer), topic_id).await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            f.service().read_reflected(id(viewer), topic_id).await,
            Err(WorkbenchError::NotFound)
        );
    }
}

#[tokio::test]
async fn a_non_human_principal_is_refused_before_any_read_or_guard() {
    let f = Fixture::new().await;
    f.agreed().await;
    let request = f.request().await;
    let recording = Recording::new(f.store.clone());
    for kind in [ActorKind::Agent, ActorKind::System] {
        assert_eq!(
            officialize_decision(
                &TopicCommandPorts {
                    commit: &recording,
                    reads: &recording,
                    ids: &f.ids,
                    clock: f.clock.as_ref(),
                },
                &principal(id(A).to_string(), kind),
                request.clone(),
            )
            .await,
            Err(invalid(NOT_HUMAN))
        );
    }
    assert_eq!(recording.calls.load(Ordering::SeqCst), 0);
    assert!(f.official_events().is_empty());
}

#[tokio::test]
async fn a_revised_wording_becomes_the_next_official_version_and_the_earlier_stays() {
    let f = Fixture::new().await;
    f.agreed().await;
    let version = f.version().await;
    assert_eq!(f.officialize_now(A).await.unwrap().official_version, 1);
    f.revise(B, 1).await;
    for member in [A, B] {
        f.state(member, 2, "Agree").await;
    }
    assert_eq!(f.officialize_now(A).await.unwrap().official_version, 2);
    assert_eq!(f.version().await, version);

    let content = f.content(C).await;
    assert_eq!(content.current_wording_version, Some(2));
    let versions: Vec<_> = content
        .records
        .iter()
        .map(|record| {
            (
                record.official_version,
                record.wording_version,
                record.topic_version,
            )
        })
        .collect();
    assert_eq!(versions, vec![(2, 2, version), (1, 1, version)]);
    let (current, earlier) = (&content.records[0], &content.records[1]);
    assert_eq!(current.wording, REVISED_WORDING);
    assert_eq!(current.conditions, None);
    assert_eq!(current.uncertainty.as_deref(), Some(REVISED_UNCERTAINTY));
    assert_eq!(earlier.wording, WORDING);
    assert_eq!(earlier.conditions.as_deref(), Some(CONDITIONS));
    assert_eq!(earlier.uncertainty, None);

    let (wire, _) = f.service().read_reflected(id(C), f.topic).await.unwrap();
    assert_eq!(wire.schema_version, 1);
    assert_eq!(wire.current_wording_version, Some(2));
    assert_eq!(wire.current.as_ref().unwrap().official_version, 2);
    assert_eq!(wire.past.len(), 1);
    assert_eq!(wire.past[0].official_version, 1);
    assert_eq!(wire.past[0].wording, WORDING);
}

#[tokio::test]
async fn the_same_wording_is_officialized_again_at_a_new_topic_version() {
    let f = Fixture::new().await;
    f.agreed().await;
    let first_version = f.version().await;
    f.officialize_now(A).await.unwrap();
    f.advance().await;
    assert_eq!(f.officialize_now(A).await, Err(invalid(NOT_CONSENSUS)));
    f.agree_all(1).await;
    let second_version = f.version().await;
    assert_eq!(f.officialize_now(B).await.unwrap().official_version, 2);
    let official = f.official_events();
    assert_eq!(official.len(), 2);
    assert_eq!(
        (official[1].wording_version, official[1].topic_version),
        (1, second_version)
    );
    assert_eq!(official[0].topic_version, first_version);
    assert_eq!(official[1].wording, official[0].wording);
    assert_eq!(
        official[1].agreements,
        vec![
            OfficialAgreement {
                member: id(A),
                statement_id: f.latest_agree(A, 1),
            },
            OfficialAgreement {
                member: id(B),
                statement_id: f.latest_agree(B, 1),
            },
        ]
    );
    assert_ne!(official[1].agreements, official[0].agreements);
}

#[tokio::test]
async fn later_context_and_wording_changes_leave_the_official_record_current() {
    let f = Fixture::new().await;
    f.agreed().await;
    let officialized_at = f.version().await;
    f.officialize_now(A).await.unwrap();
    f.advance().await;
    let content = f.content(OWNER).await;
    assert_eq!(content.topic_version, officialized_at + 1);
    assert_eq!(content.current_wording_version, Some(1));
    // A recorded material change opens reconsideration 1 in the same commit;
    // the official record stays.
    assert_eq!(
        content.agreement,
        ideapot_application::OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: officialized_at + 1,
        }
    );
    assert_eq!(content.reconsiderations.len(), 1);
    assert_eq!(content.records[0].closed_reconsideration, None);
    f.revise(A, 1).await;
    let content = f.content(OWNER).await;
    assert_eq!(content.current_wording_version, Some(2));
    assert_eq!(content.records.len(), 1);
    assert_eq!(content.records[0].official_version, 1);
    assert_eq!(content.records[0].wording_version, 1);
    assert_eq!(content.records[0].topic_version, officialized_at);
    let (wire, _) = f
        .service()
        .read_reflected(id(OWNER), f.topic)
        .await
        .unwrap();
    assert_eq!(wire.topic_version, officialized_at + 1);
    assert_eq!(wire.current_wording_version, Some(2));
    assert_eq!(wire.current.unwrap().official_version, 1);
    assert!(wire.past.is_empty());
    assert_eq!(
        wire.agreement,
        Some(
            ideapot_wire::agreement::OfficialAgreementStateWire::UnderReconsideration {
                reconsideration: 1,
                since_topic_version: officialized_at + 1,
            }
        )
    );
    assert_eq!(wire.reconsiderations.len(), 1);
}

#[tokio::test]
async fn officializing_changes_no_claim_review_objection_alignment_or_topic_version() {
    let f = Fixture::new().await;
    let claim =
        |state: &str, body: &str, condition: Option<&str>| WorkbenchActionWire::RecordClaim {
            body: body.into(),
            form: "Insight".into(),
            state: state.into(),
            evidence: vec![],
            condition: condition.map(str::to_owned),
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        };
    let assumption = f
        .workbench(
            OWNER,
            claim(
                "Conditional assumption",
                "Most decisions are written down",
                Some("If threads are archived"),
            ),
        )
        .await
        .unwrap();
    let uncertain = f
        .workbench(OWNER, claim("Uncertainty", "Pilot covers two teams", None))
        .await
        .unwrap();
    f.workbench(
        OWNER,
        WorkbenchActionWire::RelateClaim {
            claim_id: assumption,
            related_claim_id: uncertain,
            kind: "Disputes".into(),
        },
    )
    .await
    .unwrap();
    f.workbench(
        C,
        WorkbenchActionWire::RaiseObjection {
            claim_id: uncertain,
            version: 1,
            cited_evidence: None,
            reason: "Slack threads hold decisions".into(),
        },
    )
    .await
    .unwrap();
    f.agreed().await;

    let workbench = TopicWorkbenchService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let understanding = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
        None,
    );
    let mut s02 = Vec::new();
    for viewer in [OWNER, C] {
        s02.push(workbench.read(id(viewer), f.topic).await.unwrap());
    }
    let mut s07 = Vec::new();
    for member in [A, B] {
        s07.push(understanding.read(id(member), f.topic).await.unwrap());
    }
    assert_eq!(s02[0].claims.len(), 2);
    assert_eq!(s02[0].relations.len(), 1);
    let mark = f.store.event_count();

    f.officialize_now(A).await.unwrap();

    for (viewer, before) in [OWNER, C].into_iter().zip(&s02) {
        assert_eq!(&workbench.read(id(viewer), f.topic).await.unwrap(), before);
    }
    for (member, before) in [A, B].into_iter().zip(&s07) {
        assert_eq!(
            &understanding.read(id(member), f.topic).await.unwrap(),
            before
        );
    }
    let appended = f.store.events()[mark..].to_vec();
    assert_eq!(appended.len(), 1);
    assert!(matches!(
        appended[0].event,
        DomainEvent::DecisionOfficialized(_)
    ));
}

#[tokio::test]
async fn official_reads_name_current_members_only_and_carry_no_identifiers() {
    let f = Fixture::new().await;
    f.agreed().await;
    f.officialize_now(A).await.unwrap();

    let mut views = Vec::new();
    for viewer in [OWNER, A, B, C] {
        views.push(
            f.service()
                .read_reflected(id(viewer), f.topic)
                .await
                .unwrap()
                .0,
        );
    }
    assert!(views.iter().all(|view| *view == views[0]));
    let current = views[0].current.clone().unwrap();
    assert_eq!(current.agreed_by, vec!["mina", "zara"], "ascending handles");
    assert_eq!(current.officialized_by, "zara");
    assert_eq!(current.wording, WORDING);
    assert_eq!(current.conditions.as_deref(), Some(CONDITIONS));
    assert_eq!(current.officialized_at_micros, f.clock.now_micros());
    let json = serde_json::to_string(&views[0]).unwrap();
    assert!(!has_uuid(&json), "{json}");
    assert!(!json.contains("SECRET"), "{json}");

    let content = f.content(OWNER).await;
    let record = &content.records[0];
    assert_eq!(
        record.agreements,
        vec![
            OfficialMemberRecord {
                member_id: id(B),
                statement_id: Some(f.latest_agree(B, 1)),
                handle: "mina".into(),
            },
            OfficialMemberRecord {
                member_id: id(A),
                statement_id: Some(f.latest_agree(A, 1)),
                handle: "zara".into(),
            },
        ]
    );
    assert_eq!(
        record.officialized_by,
        OfficialMemberRecord {
            member_id: id(A),
            statement_id: None,
            handle: "zara".into(),
        }
    );
    assert_eq!(
        record.event_id,
        f.store.events().last().unwrap().header.event_id
    );

    // Removed agreeing members and executors are no longer named.
    f.member(B, MembershipAction::Remove).await;
    let (view, _) = f
        .service()
        .read_reflected(id(OWNER), f.topic)
        .await
        .unwrap();
    let current = view.current.unwrap();
    assert_eq!(current.agreed_by, vec![FORMER, "zara"]);
    assert_eq!(current.officialized_by, "zara");
    f.member(A, MembershipAction::Remove).await;
    let (view, _) = f
        .service()
        .read_reflected(id(OWNER), f.topic)
        .await
        .unwrap();
    let json = serde_json::to_string(&view).unwrap();
    let current = view.current.unwrap();
    assert_eq!(current.agreed_by, vec![FORMER, FORMER]);
    assert_eq!(current.officialized_by, FORMER);
    assert!(!has_uuid(&json), "{json}");
    assert_eq!(
        f.service().read_reflected(id(B), f.topic).await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn the_access_recheck_refuses_removed_viewers_and_moved_topics_and_keeps_the_snapshot_position(
) {
    let f = Arc::new(Fixture::new().await);
    f.agreed().await;
    f.officialize_now(A).await.unwrap();
    let service = |change| {
        OfficialContentService::new(
            f.store.clone(),
            Arc::new(DuringRecheck {
                fixture: f.clone(),
                change,
            }),
            f.store.clone(),
            f.clock.clone(),
        )
    };

    let judged: LedgerPosition = f.snapshot().await.access.authorization_position;
    let (content, position) = service(Change::Unrelated)
        .official_content(id(C), f.topic)
        .await
        .unwrap();
    assert_eq!(content.records.len(), 1);
    assert_eq!(position, judged, "the position the read reflects");
    assert!(f.snapshot().await.access.authorization_position.0 > judged.0);

    assert_eq!(
        service(Change::Remove(C))
            .official_content(id(C), f.topic)
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        service(Change::Advance)
            .official_content(id(OWNER), f.topic)
            .await,
        Err(WorkbenchError::Conflict)
    );
}

#[tokio::test]
async fn official_wire_rechecks_access_after_a_paused_premise_body_fetch() {
    for remove_viewer in [true, false] {
        let f = Fixture::new().await;
        let claim = f
            .workbench(
                A,
                WorkbenchActionWire::RecordClaim {
                    body: "The pilot needs a recorded decision".into(),
                    form: "Claim".into(),
                    state: "Uncertainty".into(),
                    evidence: Vec::new(),
                    condition: None,
                    scope: None,
                    review_result: None,
                    interprets: Vec::new(),
                },
            )
            .await
            .unwrap();
        f.agreement(
            A,
            AgreementActionWire::ProposeDecision {
                topic_version: f.version().await,
                wording: WORDING.into(),
                conditions: CONDITIONS.into(),
                uncertainty: String::new(),
                premises: vec![claim],
            },
        )
        .await
        .unwrap();
        f.agree_all(1).await;
        f.officialize_now(A).await.unwrap();
        let premise = f
            .store
            .events()
            .into_iter()
            .find_map(|record| match record.event {
                DomainEvent::ClaimRecorded(event) if event.claim_id == claim => Some(event.body),
                _ => None,
            })
            .unwrap();
        let gate = Arc::new(PremiseContentGate {
            store: f.store.clone(),
            premise,
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
            hits: AtomicUsize::new(0),
        });
        let service = OfficialContentService::new(
            f.store.clone(),
            f.store.clone(),
            gate.clone(),
            f.clock.clone(),
        );
        let mutate = async {
            gate.entered.notified().await;
            if remove_viewer {
                f.member(C, MembershipAction::Remove).await;
            } else {
                f.advance().await;
            }
            gate.release.notify_one();
        };
        let (result, ()) = tokio::join!(service.read_reflected(id(C), f.topic), mutate);
        assert_eq!(
            gate.hits.load(Ordering::SeqCst),
            1,
            "wire premise was fetched"
        );
        assert_eq!(
            result,
            Err(if remove_viewer {
                WorkbenchError::NotFound
            } else {
                WorkbenchError::Conflict
            })
        );
    }
}
