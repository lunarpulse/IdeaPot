// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 5.5 wording refinement against the in-memory ledger. A refinement is
//! the ordinary 1.10 revision: one guarded `DecisionRevised` batch with the
//! same streams, digest and validation, stored byte for byte (only blank
//! optional fields become absent), with no same-content exemption. It voids
//! the consensus on the agreed wording, cannot be officialized before every
//! related member states on it again, keeps the earlier wording, statements
//! and official record, carries the 5.4 premises it is given, and adds no
//! attention item beyond the existing D5 conditions item.

use ideapot_wire::MessageCodeWire;
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    agreement::decision_stream_id,
    handle_agreement, handle_membership, handle_open_topic, handle_understanding, handle_workbench,
    officialize_decision,
    ports::topic::TopicListSnapshot,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    AccessReadPort, Actor, ActorKind, AiSessionReadPort, AttentionReadPorts, AttentionService,
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, DecisionOfficialized,
    DomainEvent, ExpectedStreamVersion, IdempotencyKey, MembershipAction, MembershipRequest,
    OfficialContentService, OfficializationReceipt, OfficializeDecisionRequest, OpenTopicRequest,
    PortError, Principal, TopicAgreementService, TopicCommandPorts, TopicListItem, TopicListPort,
    TopicSnapshotGuard, TopicSnapshotGuardScope, UnderstandingReads, Uuid, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{
        AgreementActionWire, AgreementCommandWire, OfficialContentWire, TopicAgreementWire,
    },
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire},
    AttentionListWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
/// Related member who proposes.
const A: u128 = 2;
/// Related member.
const B: u128 = 3;
/// Member who is not related.
const C: u128 = 4;
const VIEWERS: [u128; 4] = [OWNER, A, B, C];

const NOT_CONSENSUS: MessageCodeWire = MessageCodeWire::OfficializeNeedsAgreement;
const D5_REASON_V3: &str = "The conditions of decision wording v3 changed.";

const TITLE: &str = "Pilot";
const WORDING: &str = "Officialize a bounded pilot";
/// One letter differs from `WORDING`.
const TYPO_FIX: &str = "Officialise a bounded pilot";
const CONDITIONS: &str = "Only reversible operations";
const UNCERTAINTY: &str = "Pilot duration under review";
const REASON: &str = "Fix the spelling";
/// "Café pilot" precomposed (U+00E9) and decomposed (e + U+0301).
const NFC: &str = "Caf\u{e9} pilot";
const NFD: &str = "Cafe\u{301} pilot";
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

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

/// The revision a refinement submits: the edited fields as typed, the reason
/// and the observed premises.
struct Refined<'a> {
    wording: &'a str,
    conditions: &'a str,
    uncertainty: &'a str,
    premises: Vec<Uuid>,
}

impl Refined<'_> {
    fn action(self, topic_version: u64, wording_version: u64) -> AgreementActionWire {
        AgreementActionWire::ReviseDecision {
            topic_version,
            wording_version,
            wording: self.wording.into(),
            conditions: self.conditions.into(),
            uncertainty: self.uncertainty.into(),
            reason: REASON.into(),
            premises: self.premises,
        }
    }
}

/// The agreed v1 with only the wording edited by one letter.
fn typo_fix() -> Refined<'static> {
    Refined {
        wording: TYPO_FIX,
        conditions: CONDITIONS,
        uncertainty: UNCERTAINTY,
        premises: Vec::new(),
    }
}

/// Every topic the store holds; the service decides what the viewer may list.
struct Topics {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(&self, _principal: Uuid) -> Result<TopicListSnapshot, PortError> {
        let mut listed = Vec::new();
        if let Some(snapshot) = self.store.topic_access_snapshot(self.topic).await? {
            listed.push((
                TopicListItem {
                    topic_id: self.topic,
                    title: TITLE.into(),
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((
            listed,
            ideapot_application::LedgerPosition(self.store.event_count() as u64),
        ))
    }
}

/// Delegates to the store, keeping each committed batch.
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

/// Owner `owner` (not related), related members `zara` (A) and `mina` (B),
/// the unrelated member `yuna` (C), and A's key question for understanding
/// checks.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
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
                title: TITLE.into(),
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

    /// The owner records an Uncertainty claim that a wording can link as a premise.
    async fn claim(&self, body: &str) -> Uuid {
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
            &human(OWNER),
            WorkbenchCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action: WorkbenchActionWire::RecordClaim {
                    body: body.into(),
                    form: "Claim".into(),
                    state: "Uncertainty".into(),
                    evidence: Vec::new(),
                    condition: None,
                    scope: None,
                    review_result: None,
                    interprets: Vec::new(),
                },
            },
        )
        .await
        .expect("claim")
        .target_id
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

    fn request(&self, action: AgreementActionWire) -> AgreementCommandWire {
        AgreementCommandWire {
            command_id: self.command(),
            topic_id: self.topic,
            action,
        }
    }

    async fn submit(
        &self,
        who: u128,
        request: AgreementCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            request,
        )
        .await
    }

    /// A proposes v1 with conditions, uncertainty and the given premises.
    async fn propose(&self, premises: Vec<Uuid>) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises,
        };
        self.submit(A, self.request(action))
            .await
            .expect("proposal");
    }

    /// `who` submits `refined` as the revision of `wording_version`.
    async fn refine(&self, who: u128, wording_version: u64, refined: Refined<'_>) {
        let action = refined.action(self.version().await, wording_version);
        self.submit(who, self.request(action))
            .await
            .expect("refinement");
    }

    /// Both related members check their understanding and agree on `wording`.
    async fn agree_all(&self, wording_version: u64) {
        for member in [A, B] {
            self.align(member).await;
        }
        for member in [A, B] {
            let action = AgreementActionWire::RecordDecisionStatement {
                topic_version: self.version().await,
                wording_version,
                position: "Agree".into(),
                reason: "SECRET-STATEMENT-REASON".into(),
                audience: "RelatedMembers".into(),
            };
            self.submit(member, self.request(action))
                .await
                .expect("statement");
        }
    }

    /// Consensus on wording v1 at the current topic version.
    async fn agreed(&self, premises: Vec<Uuid>) {
        self.propose(premises).await;
        self.agree_all(1).await;
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .expect("snapshot")
            .expect("topic")
    }

    async fn version(&self) -> u64 {
        self.snapshot().await.access.facts.version
    }

    async fn officialize(
        &self,
        who: u128,
        wording_version: u64,
    ) -> Result<OfficializationReceipt, WorkbenchError> {
        let request = OfficializeDecisionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            topic_version: self.version().await,
            wording_version,
        };
        officialize_decision(
            &TopicCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            request,
        )
        .await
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

    fn revisions(&self) -> usize {
        self.store
            .events()
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::DecisionRevised(_)))
            .count()
    }

    /// The stored premises of every wording version, in version order.
    fn stored_premises(&self) -> Vec<Option<Vec<Uuid>>> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::DecisionProposed(event) => Some(event.premises),
                DomainEvent::DecisionRevised(event) => Some(event.premises),
                _ => None,
            })
            .collect()
    }

    /// The S-08 read.
    async fn view(&self, viewer: u128) -> TopicAgreementWire {
        TopicAgreementService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read(id(viewer), self.topic)
        .await
        .expect("agreement read")
    }

    /// The S-02 official read.
    async fn official(&self, viewer: u128) -> OfficialContentWire {
        OfficialContentService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(viewer), self.topic)
        .await
        .expect("official read")
        .0
    }

    async fn attention(&self, viewer: u128) -> AttentionListWire {
        AttentionService {
            ports: AttentionReadPorts {
                topic_list: Arc::new(Topics {
                    store: self.store.clone(),
                    topic: self.topic,
                }),
                access: self.store.clone(),
                workbench: self.store.clone(),
                sessions: Some(self.store.clone() as Arc<dyn AiSessionReadPort>),
                content: self.store.clone(),
                ledger: self.store.as_ref(),
                clock: self.clock.clone(),
            },
        }
        .read_reflected(&human(viewer), None)
        .await
        .expect("attention list")
        .0
    }

    /// Every viewer's attention reasons.
    async fn reasons(&self) -> Vec<BTreeSet<String>> {
        let mut all = Vec::new();
        for viewer in VIEWERS {
            all.push(
                self.attention(viewer)
                    .await
                    .items
                    .into_iter()
                    .map(|item| item.reason)
                    .collect(),
            );
        }
        all
    }
}

#[tokio::test]
async fn a_typo_fix_is_one_ordinary_revision_that_voids_the_consensus() {
    let f = Fixture::new().await;
    f.agreed(Vec::new()).await;
    let version = f.version().await;
    let position = f.snapshot().await.access.authorization_position;
    let mark = f.store.event_count();
    let recording = Recording {
        store: f.store.clone(),
        batches: Mutex::new(Vec::new()),
    };
    let request = f.request(typo_fix().action(version, 1));
    handle_agreement(
        &recording,
        f.store.clone(),
        f.store.clone(),
        &f.ids,
        f.clock.as_ref(),
        &human(B),
        request.clone(),
    )
    .await
    .expect("refinement");

    // Exactly the 1.10 revision batch: topic and decision streams, the
    // topic-wide guard, the request digest and one `DecisionRevised`.
    let batches = recording.batches.lock().clone();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    let decision = decision_stream_id(f.topic);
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
        ]
    );
    assert_eq!(
        batch.topic_guard,
        Some(TopicSnapshotGuard::for_topic(f.topic, position))
    );
    assert!(matches!(
        batch.topic_guard.as_ref().map(|guard| &guard.scope),
        Some(TopicSnapshotGuardScope::All)
    ));
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(B),
            command_type: "ReviseDecision".into(),
            scope_marker: f.topic.to_string(),
            key: request.command_id,
        }
    );
    let digest: [u8; 32] =
        Sha256::digest(serde_json::to_vec(&request).expect("request bytes")).into();
    assert_eq!(batch.idempotency.request_digest, digest);
    // The bodies are stored as typed: wording, conditions, uncertainty, reason.
    assert_eq!(
        batch
            .content_writes
            .iter()
            .map(|write| write.body.as_str())
            .collect::<Vec<_>>(),
        [TYPO_FIX, CONDITIONS, UNCERTAINTY, REASON]
    );
    assert_eq!(batch.events.len(), 1);
    let DomainEvent::DecisionRevised(revised) = &batch.events[0].event else {
        panic!("a refinement is a DecisionRevised")
    };
    assert_eq!(revised.wording_version, 2);
    assert_eq!(revised.topic_version, version);
    assert_eq!(revised.revised_by, id(B));
    assert_eq!(revised.premises, None);
    assert_eq!(batch.events[0].header.stream_id, decision);
    let appended = f.store.events()[mark..].to_vec();
    assert_eq!(appended.len(), 1, "one event and nothing else");
    assert_eq!(appended[0], batch.events[0]);
    assert_eq!(f.version().await, version, "the topic does not advance");

    for viewer in VIEWERS {
        let view = f.view(viewer).await;
        let current = view.decision.expect("decision");
        assert_eq!(current.wording_version, 2, "viewer {viewer}");
        assert_eq!(current.wording, TYPO_FIX);
        assert_eq!(current.conditions.as_deref(), Some(CONDITIONS));
        assert_eq!(current.uncertainty.as_deref(), Some(UNCERTAINTY));
        assert_eq!(current.revision_reason.as_deref(), Some(REASON));
        assert_eq!(current.recorded_by, "mina");
        // The agreed wording stays, byte for byte, as the earlier version.
        assert_eq!(current.earlier_versions.len(), 1);
        let earlier = &current.earlier_versions[0];
        assert_eq!(earlier.wording_version, 1);
        assert_eq!(earlier.wording.as_bytes(), WORDING.as_bytes());
        assert_eq!(earlier.conditions.as_deref(), Some(CONDITIONS));
        assert_eq!(earlier.uncertainty.as_deref(), Some(UNCERTAINTY));
        // The consensus on v1 does not carry over.
        assert_eq!(view.consensus.outcome, "NotConsensus");
        assert_eq!(
            view.consensus.block_reason.as_deref(),
            Some("AgreementMissing")
        );
        assert_eq!((view.consensus.agree, view.consensus.not_stated), (0, 2));
        assert!(view
            .related_members
            .iter()
            .all(|member| member.statement.is_none()));
        // Both v1 Agree statements remain in the history.
        let mut agreed_v1: Vec<_> = view
            .history
            .iter()
            .filter(|entry| entry.wording_version == 1 && entry.position == "Agree")
            .map(|entry| entry.handle.as_str())
            .collect();
        agreed_v1.sort_unstable();
        assert_eq!(agreed_v1, ["mina", "zara"], "viewer {viewer}");
        assert_eq!(view.history.len(), 2);
    }
}

#[tokio::test]
async fn after_a_refinement_neither_wording_version_can_be_officialized() {
    let f = Fixture::new().await;
    f.agreed(Vec::new()).await;
    f.refine(B, 1, typo_fix()).await;
    let before = f.store.event_count();
    // The agreed wording is no longer current ...
    assert_eq!(f.officialize(A, 1).await, Err(WorkbenchError::Conflict));
    // ... and the refinement has no statements yet.
    assert_eq!(f.officialize(A, 2).await, Err(invalid(NOT_CONSENSUS)));
    assert_eq!(f.officialize(B, 2).await, Err(invalid(NOT_CONSENSUS)));
    assert_eq!(f.store.event_count(), before);
    assert!(f.official_events().is_empty());
}

#[tokio::test]
async fn the_official_version_stays_until_everyone_restates_the_refinement() {
    let f = Fixture::new().await;
    f.agreed(Vec::new()).await;
    assert_eq!(
        f.officialize(A, 1).await.expect("first").official_version,
        1
    );
    let first = f.official_events();
    f.refine(A, 1, typo_fix()).await;

    let official = f.official(C).await;
    assert_eq!(official.current_wording_version, Some(2));
    let current = official.current.expect("official record");
    assert_eq!((current.official_version, current.wording_version), (1, 1));
    assert_eq!(current.wording, WORDING);
    assert!(official.past.is_empty());
    assert_eq!(f.officialize(B, 2).await, Err(invalid(NOT_CONSENSUS)));

    f.agree_all(2).await;
    assert_eq!(
        f.officialize(B, 2).await.expect("second").official_version,
        2
    );
    for viewer in VIEWERS {
        let official = f.official(viewer).await;
        assert_eq!(official.current_wording_version, Some(2));
        let current = official.current.expect("official record");
        assert_eq!((current.official_version, current.wording_version), (2, 2));
        assert_eq!(current.wording, TYPO_FIX);
        assert_eq!(official.past.len(), 1);
        let past = &official.past[0];
        assert_eq!((past.official_version, past.wording_version), (1, 1));
        assert_eq!(past.wording.as_bytes(), WORDING.as_bytes());
        assert_eq!(past.conditions.as_deref(), Some(CONDITIONS));
        assert_eq!(past.uncertainty.as_deref(), Some(UNCERTAINTY));
        assert_eq!(past.agreed_by, ["mina", "zara"]);
    }
    // The first official record is untouched by the later one.
    let records = f.official_events();
    assert_eq!(records.len(), 2);
    assert_eq!(records[..1], first[..]);
}

#[tokio::test]
async fn refinements_are_stored_byte_for_byte_and_only_blank_optional_fields_are_absent() {
    let f = Fixture::new().await;
    f.agreed(Vec::new()).await;
    let trailing = format!("{WORDING} ");
    let leading = format!("  {UNCERTAINTY}");
    f.refine(
        A,
        1,
        Refined {
            wording: &trailing,
            conditions: "   ",
            uncertainty: &leading,
            premises: Vec::new(),
        },
    )
    .await;
    let current = f.view(C).await.decision.expect("decision");
    assert_eq!(current.wording_version, 2);
    assert_eq!(current.wording, trailing, "a trailing space is kept");
    assert_eq!(current.conditions, None, "blank conditions are absent");
    assert_eq!(current.uncertainty.as_deref(), Some(leading.as_str()));

    f.refine(
        A,
        2,
        Refined {
            wording: NFD,
            conditions: CONDITIONS,
            uncertainty: "",
            premises: Vec::new(),
        },
    )
    .await;
    let current = f.view(C).await.decision.expect("decision");
    assert_eq!(current.wording_version, 3);
    // No Unicode normalization: the decomposed form is what is stored.
    assert_eq!(current.wording.as_bytes(), NFD.as_bytes());
    assert_ne!(current.wording.as_bytes(), NFC.as_bytes());
    assert_eq!(current.uncertainty, None);
    assert_eq!(current.earlier_versions[0].wording, trailing);
    assert_eq!(current.earlier_versions[1].wording, WORDING);
}

#[tokio::test]
async fn an_identical_revision_is_still_a_new_version_that_needs_restatement() {
    let f = Fixture::new().await;
    f.agreed(Vec::new()).await;
    f.refine(
        B,
        1,
        Refined {
            wording: WORDING,
            conditions: CONDITIONS,
            uncertainty: UNCERTAINTY,
            premises: Vec::new(),
        },
    )
    .await;
    assert_eq!(f.revisions(), 1, "the server has no same-content exemption");
    for viewer in VIEWERS {
        let view = f.view(viewer).await;
        let current = view.decision.expect("decision");
        assert_eq!(current.wording_version, 2);
        let earlier = &current.earlier_versions[0];
        assert_eq!(
            (&current.wording, &current.conditions, &current.uncertainty),
            (&earlier.wording, &earlier.conditions, &earlier.uncertainty)
        );
        assert_eq!(
            view.consensus.block_reason.as_deref(),
            Some("AgreementMissing")
        );
        assert_eq!(view.consensus.not_stated, 2);
        assert!(view
            .related_members
            .iter()
            .all(|member| member.statement.is_none()));
    }
}

#[tokio::test]
async fn a_lost_reply_retry_replays_its_receipt_and_changed_text_conflicts() {
    let f = Fixture::new().await;
    f.agreed(Vec::new()).await;
    let request = f.request(typo_fix().action(f.version().await, 1));
    let first = f.submit(B, request.clone()).await.expect("refinement");
    let after = f.store.event_count();
    assert_eq!(f.submit(B, request.clone()).await, Ok(first));
    assert_eq!(f.store.event_count(), after);
    let mut changed = request;
    if let AgreementActionWire::ReviseDecision { wording, .. } = &mut changed.action {
        wording.push('!');
    }
    assert_eq!(f.submit(B, changed).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), after);
    assert_eq!(f.revisions(), 1);
    assert_eq!(
        f.view(A).await.decision.expect("decision").wording,
        TYPO_FIX
    );
}

#[tokio::test]
async fn a_refinement_carries_the_premises_it_is_given_and_nothing_is_inherited() {
    let f = Fixture::new().await;
    let premise = f.claim("Most decisions are written down").await;
    f.agreed(vec![premise]).await;
    f.refine(
        A,
        1,
        Refined {
            premises: vec![premise],
            ..typo_fix()
        },
    )
    .await;
    assert_eq!(
        f.stored_premises(),
        [Some(vec![premise]), Some(vec![premise])]
    );
    let current = f.view(C).await.decision.expect("decision");
    assert_eq!(
        current
            .premises
            .iter()
            .map(|linked| linked.claim_id)
            .collect::<Vec<_>>(),
        [premise]
    );
    assert_eq!(
        current.earlier_versions[0]
            .premises
            .iter()
            .map(|linked| linked.claim_id)
            .collect::<Vec<_>>(),
        [premise]
    );
    // Omitting them is a version without premises: the editor must send them.
    f.refine(A, 2, typo_fix()).await;
    assert_eq!(f.stored_premises()[2], None);
    assert!(f
        .view(C)
        .await
        .decision
        .expect("decision")
        .premises
        .is_empty());
}

#[tokio::test]
async fn only_a_conditions_change_adds_the_existing_d5_attention_item() {
    let f = Fixture::new().await;
    f.agreed(Vec::new()).await;
    let before = f.reasons().await;
    assert!(before.iter().all(|reasons| !reasons.contains(D5_REASON_V3)));

    // A wording-only refinement adds no attention item for anyone.
    f.refine(A, 1, typo_fix()).await;
    assert_eq!(f.reasons().await, before);

    // A conditions refinement adds exactly the existing D5 item.
    let weekly = format!("{CONDITIONS} Weekly check");
    f.refine(
        A,
        2,
        Refined {
            conditions: &weekly,
            ..typo_fix()
        },
    )
    .await;
    let after = f.reasons().await;
    for (viewer, (now, earlier)) in VIEWERS.into_iter().zip(after.iter().zip(&before)) {
        assert_eq!(
            now.difference(earlier).collect::<Vec<_>>(),
            [D5_REASON_V3],
            "viewer {viewer}"
        );
        assert!(earlier.is_subset(now), "viewer {viewer}");
    }
}
