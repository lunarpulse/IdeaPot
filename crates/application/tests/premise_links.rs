// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 5.4 decision premise links against the in-memory ledger: a person
//! links topic claims to a decision wording (validated, in claim record order,
//! never inherited by a revision, refused for non-Human principals before any
//! port is touched), and the verified premise changes appear in S-08, the
//! official view, S-07/S-08 context reasons and attention D6 for exactly the
//! viewers the plan names. Forged or unverifiable carriers explain nothing
//! specific; a source the viewer cannot read is named without its title.
//! Reaction batch shapes and declarations live in `premise_reactions.rs`.

use ideapot_wire::MessageCodeWire;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    agreement::decision_stream_id,
    canonicalize, handle_agreement, handle_membership, handle_open_topic, handle_understanding,
    handle_workbench, officialize_decision,
    ports::topic::TopicListSnapshot,
    services::premise::{change_text, changes_wire},
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        recovery_memory::MemoryRecoveryRecord,
    },
    AccessReadPort, Actor, ActorKind, AiSessionReadPort, AttentionReadPorts, AttentionService,
    ChangeCause, ChangeCauseKind, ChangeTarget, ClaimReviewed, ClockPort, CommandExecutionGuard,
    CommitBatch, CommitPort, CommitReceipt, DomainEvent, EpistemicState, EventHeader,
    ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, MembershipAction,
    MembershipRequest, OfficialContent, OfficialContentService, OfficializeDecisionRequest,
    OpenTopicRequest, PortError, PremiseHit, PremiseSourceKind, Principal, RecordedDomainEvent,
    RecordedPremiseChange, RecordingCommitPort, RecoveryRecordPort, TopicAccessSnapshot,
    TopicAgreementService, TopicCommandPorts, TopicContextAdvanced, TopicListItem, TopicListPort,
    TopicUnderstandingService, UnderstandingReads, Uuid, WorkbenchError, WorkbenchReadPort,
    WorkbenchSnapshot,
};
use ideapot_wire::{
    agreement::{
        AgreementActionWire, AgreementCommandWire, DecisionPremiseWire, OfficialAgreementStateWire,
        OfficialContentWire, PremiseCandidateWire, PremiseChangeWire, PremiseReviewWire,
        ReconsiderationCauseWire, ReconsiderationStatusWire, TopicAgreementWire,
    },
    understanding::{
        KeyQuestionAnswerInputWire, TopicUnderstandingWire, UnderstandingActionWire,
        UnderstandingCommandWire,
    },
    AttentionCategoryWire, AttentionItemWire, AttentionLinkWire, AttentionListWire,
    AttentionPremiseWire, AttentionScreenWire, MaterialCitationWire, WorkbenchActionWire,
    WorkbenchCommandWire, WorkbenchResultWire,
};

const OWNER: u128 = 1;
/// Related member who proposes.
const A: u128 = 2;
/// Related member.
const B: u128 = 3;
/// Member who is not related.
const C: u128 = 4;
const OUTSIDER: u128 = 99;
const VIEWERS: [u128; 4] = [OWNER, A, B, C];

/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const TOPIC_TITLE: &str = "Pilot";
const MATERIAL_TITLE: &str = "Pilot log";
const WORDING: &str = "Adopt a written-decision pilot";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
const U_TEXT: &str = "The office has two floors";

const INVALID_PREMISE: MessageCodeWire = MessageCodeWire::PremiseNotInTopic;
const TOO_MANY: MessageCodeWire = MessageCodeWire::TooManyPremises;
const DUPLICATE: MessageCodeWire = MessageCodeWire::DuplicatePremise;
const NOT_PERSON: MessageCodeWire = MessageCodeWire::PersonRequired;
const GENERIC: &str = "Topic context changed — review your understanding again.";
const D6_REASON: &str = "A premise of the decision changed — review needed.";
const CONDITIONAL: &str = "Conditional assumption";
const UNCERTAINTY: &str = "Uncertainty";
const IF_PREMISE: &str = "If premise";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn principal(n: u128, kind: ActorKind) -> Principal {
    Principal {
        actor: Actor {
            kind,
            id: id(n).to_string(),
        },
    }
}

fn human(n: u128) -> Principal {
    principal(n, ActorKind::Human)
}

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

fn premise(
    claim_id: Uuid,
    claim: &str,
    state: &str,
    condition: Option<&str>,
) -> DecisionPremiseWire {
    DecisionPremiseWire {
        claim_id,
        claim: claim.into(),
        state: state.into(),
        condition: condition.map(Into::into),
    }
}

fn chain_text(t: u64) -> String {
    format!(
        "Premise changed — review needed: “{Q_TEXT}”, on which decision premise “{P_TEXT}” depends, changed from Uncertainty to If premise at Topic v{t}."
    )
}

fn chain_change(f: &Fixture, t: u64) -> PremiseChangeWire {
    PremiseChangeWire {
        topic_version: t,
        premise_claim_id: f.premise,
        text: chain_text(t),
        path: vec![P_TEXT.into(), Q_TEXT.into()],
    }
}

/// The reconsideration cause line of the chain change at `t`, which opened it.
fn chain_cause(t: u64) -> ReconsiderationCauseWire {
    ReconsiderationCauseWire {
        topic_version: t,
        text: chain_text(t),
        opened: true,
    }
}

fn d6(list: &AttentionListWire) -> Vec<&AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| item.reason == D6_REASON)
        .collect()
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
                    title: TOPIC_TITLE.into(),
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

/// Owner `owner` (not related), related members `zara` (A) and `mina` (B),
/// the unrelated member `yuna` (C); the owner's Topic members material
/// "Pilot log"; A's key question; claims P (a conditional assumption citing
/// the material), Q and U, recorded in that order, and `P DependsOn Q`.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    material: Uuid,
    question: Uuid,
    premise: Uuid,
    dependency: Uuid,
    unlinked: Uuid,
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
            question: Uuid::nil(),
            premise: Uuid::nil(),
            dependency: Uuid::nil(),
            unlinked: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = f.open(TOPIC_TITLE).await;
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
                    filename: "log.md".into(),
                    title: MATERIAL_TITLE.into(),
                    body: "Day one notes".into(),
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
            .expect("material")
            .target_id;
        f.question = f
            .understand(
                A,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the pilot change?".into(),
                },
            )
            .await;
        f.premise = f
            .record_claim(
                P_TEXT,
                CONDITIONAL,
                Some(P_CONDITION),
                vec![MaterialCitationWire {
                    material_id: f.material,
                    version: 1,
                }],
            )
            .await;
        f.dependency = f.record_claim(Q_TEXT, UNCERTAINTY, None, Vec::new()).await;
        f.unlinked = f.record_claim(U_TEXT, UNCERTAINTY, None, Vec::new()).await;
        f.relate(f.premise, f.dependency).await;
        f
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn open(&self, title: &str) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: self.command(),
                title: title.into(),
                purpose: "Decide the pilot".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id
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

    async fn workbench_in(
        &self,
        topic_id: Uuid,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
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
                topic_id,
                action,
            },
        )
        .await
    }

    async fn workbench(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.workbench_in(self.topic, who, action).await
    }

    async fn record_claim(
        &self,
        body: &str,
        state: &str,
        condition: Option<&str>,
        evidence: Vec<MaterialCitationWire>,
    ) -> Uuid {
        self.workbench(
            OWNER,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: state.into(),
                evidence,
                condition: condition.map(Into::into),
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
        .expect("claim")
        .target_id
    }

    async fn relate(&self, claim_id: Uuid, related_claim_id: Uuid) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::RelateClaim {
                claim_id,
                related_claim_id,
                kind: "Depends on".into(),
            },
        )
        .await
        .expect("relation");
    }

    /// The claim's record/review count and its current citations.
    fn claim_facts(&self, claim: Uuid) -> (u64, Vec<MaterialCitationWire>) {
        let mut version = 0;
        let mut evidence = Vec::new();
        for recorded in self.store.events() {
            if recorded.header.stream_id != claim {
                continue;
            }
            let cited = match &recorded.event {
                DomainEvent::ClaimRecorded(event) => &event.evidence,
                DomainEvent::ClaimReviewed(event) => &event.evidence,
                _ => continue,
            };
            version += 1;
            evidence = cited
                .iter()
                .map(|citation| MaterialCitationWire {
                    material_id: citation.material_id,
                    version: citation.version,
                })
                .collect();
        }
        (version, evidence)
    }

    /// `who` reviews `claim` into `state`, keeping its evidence.
    async fn review(&self, who: u128, claim: Uuid, state: &str) {
        let (version, evidence) = self.claim_facts(claim);
        self.workbench(
            who,
            WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version,
                condition: None,
                state: state.into(),
                evidence,
                result: "Checked again".into(),
                interprets: None,
            },
        )
        .await
        .expect("review");
    }

    async fn revise_material(&self) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviseMaterial {
                material_id: self.material,
                version: 1,
                filename: "log.md".into(),
                body: "Day two notes".into(),
                reason: "Added day two".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await
        .expect("material revision");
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
                    answer: "A shared decision log".into(),
                    meaning_unclear: false,
                }],
                reason: "Understood the pilot".into(),
                personal: None,
            },
        )
        .await;
    }

    async fn agreement_with(
        &self,
        principal: &Principal,
        topic_id: Uuid,
        action: AgreementActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            principal,
            AgreementCommandWire {
                command_id: self.command(),
                topic_id,
                action,
            },
        )
        .await
    }

    async fn agreement(
        &self,
        who: u128,
        action: AgreementActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.agreement_with(&human(who), self.topic, action).await
    }

    async fn proposal(&self, premises: Vec<Uuid>) -> AgreementActionWire {
        AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises,
        }
    }

    async fn revision(&self, wording_version: u64, premises: Vec<Uuid>) -> AgreementActionWire {
        AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version,
            wording: format!("{WORDING} v{}", wording_version + 1),
            conditions: String::new(),
            uncertainty: String::new(),
            reason: "Scope changed".into(),
            premises,
        }
    }

    async fn propose(&self, premises: Vec<Uuid>) {
        let action = self.proposal(premises).await;
        self.agreement(A, action).await.expect("proposal");
    }

    async fn revise(&self, wording_version: u64, premises: Vec<Uuid>) {
        let action = self.revision(wording_version, premises).await;
        self.agreement(A, action).await.expect("revision");
    }

    /// A statement at the current topic version.
    async fn state(&self, who: u128, wording_version: u64, position: &str) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.version().await,
            wording_version,
            position: position.into(),
            reason: "Stated on the pilot".into(),
            audience: "RelatedMembers".into(),
        };
        self.agreement(who, action).await.expect("statement");
    }

    /// Both related members align and agree on `wording`; B officializes it.
    async fn officialize(&self, wording_version: u64) {
        for member in [A, B] {
            self.align(member).await;
        }
        for member in [A, B] {
            self.state(member, wording_version, "Agree").await;
        }
        officialize_decision(
            &TopicCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(B),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version,
            },
        )
        .await
        .expect("officialize");
    }

    /// Commits raw events, each with its given event id, on the current heads.
    async fn inject(&self, events: Vec<(Uuid, Uuid, DomainEvent)>) {
        let existing = self.store.events();
        let mut expected = BTreeMap::new();
        for (stream, _, _) in &events {
            expected.entry(*stream).or_insert_with(|| {
                existing
                    .iter()
                    .filter(|recorded| recorded.header.stream_id == *stream)
                    .count() as u64
            });
        }
        let key = self.command();
        let recorded_at = self.clock.now_micros();
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: expected
                    .into_iter()
                    .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
                    .collect(),
                events: events
                    .into_iter()
                    .map(|(stream_id, event_id, event)| RecordedDomainEvent {
                        header: EventHeader {
                            schema_version: 1,
                            event_id,
                            causation_id: key,
                            correlation_id: key,
                            actor: human(OWNER).actor,
                            recorded_at,
                            stream_id,
                            payload: canonicalize(&event),
                        },
                        event,
                    })
                    .collect(),
                content_writes: vec![],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "InjectedPremiseFacts".into(),
                        scope_marker: "premise".into(),
                        key,
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .expect("injected commit");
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

    fn agreement_service(&self) -> TopicAgreementService {
        TopicAgreementService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn view(&self, viewer: u128) -> TopicAgreementWire {
        self.agreement_service()
            .read(id(viewer), self.topic)
            .await
            .expect("agreement read")
    }

    async fn candidates_view(&self, viewer: u128) -> TopicAgreementWire {
        self.agreement_service()
            .read_reflected_with_premise_candidates(id(viewer), self.topic)
            .await
            .expect("agreement read with candidates")
            .0
    }

    fn official_service(&self) -> OfficialContentService {
        OfficialContentService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn official(&self, viewer: u128) -> OfficialContentWire {
        self.official_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .expect("official view")
            .0
    }

    async fn official_content(&self, viewer: u128) -> OfficialContent {
        self.official_service()
            .official_content(id(viewer), self.topic)
            .await
            .expect("official content")
            .0
    }

    async fn understanding(&self, viewer: u128) -> TopicUnderstandingWire {
        TopicUnderstandingService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
            None,
        )
        .read(id(viewer), self.topic)
        .await
        .expect("understanding read")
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

    /// The header event id of the newest event on `stream`.
    fn last_event_id(&self, stream: Uuid) -> Uuid {
        self.store
            .events()
            .iter()
            .rev()
            .find(|recorded| recorded.header.stream_id == stream)
            .expect("stream event")
            .header
            .event_id
    }

    fn last_recorded_at(&self, stream: Uuid) -> i64 {
        self.store
            .events()
            .iter()
            .rev()
            .find(|recorded| recorded.header.stream_id == stream)
            .expect("stream event")
            .header
            .recorded_at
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

    fn p_wire(&self) -> DecisionPremiseWire {
        premise(self.premise, P_TEXT, CONDITIONAL, Some(P_CONDITION))
    }
}

/// Delegates to the store and counts every port call.
struct Counting {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
}

#[async_trait]
impl CommitPort for Counting {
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
        self.store.commit(batch).await
    }
}

#[async_trait]
impl WorkbenchReadPort for Counting {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Counting {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshots(principal).await
    }
}

#[tokio::test]
async fn premises_are_stored_in_claim_record_order_and_never_inherited() {
    let f = Fixture::new().await;
    // Requested out of order: stored in topic claim record order.
    f.propose(vec![f.unlinked, f.premise]).await;
    let u_wire = premise(f.unlinked, U_TEXT, UNCERTAINTY, None);
    let q_wire = premise(f.dependency, Q_TEXT, UNCERTAINTY, None);
    assert_eq!(f.stored_premises(), [Some(vec![f.premise, f.unlinked])]);
    let view = f.view(A).await;
    let current = view.decision.clone().expect("wording v1");
    assert_eq!(current.premises, [f.p_wire(), u_wire.clone()]);
    assert_eq!(current.premise_review, None);
    assert!(!current.premise_chain_truncated);
    for viewer in VIEWERS {
        assert_eq!(f.view(viewer).await.decision, Some(current.clone()));
    }

    // A revision carries its full set; nothing is inherited.
    f.revise(1, vec![f.dependency]).await;
    f.revise(2, Vec::new()).await;
    assert_eq!(
        f.stored_premises(),
        [
            Some(vec![f.premise, f.unlinked]),
            Some(vec![f.dependency]),
            None
        ]
    );
    let current = f.view(B).await.decision.expect("wording v3");
    assert_eq!(current.wording_version, 3);
    assert!(current.premises.is_empty());
    assert_eq!(
        current
            .earlier_versions
            .iter()
            .map(|earlier| (earlier.wording_version, earlier.premises.clone()))
            .collect::<Vec<_>>(),
        [(2, vec![q_wire]), (1, vec![f.p_wire(), u_wire])]
    );
    // A wording without premises keeps the pre-premise key set and bytes.
    let json = serde_json::to_string(&current).unwrap();
    for key in ["\"premises\"", "premise_review", "premise_chain_truncated"] {
        assert_eq!(
            json.matches(key).count(),
            usize::from(key == "\"premises\"") * 2,
            "{key} appears only in the two earlier versions with premises"
        );
    }
    let revised = f
        .store
        .events()
        .into_iter()
        .rev()
        .find(|recorded| matches!(recorded.event, DomainEvent::DecisionRevised(_)))
        .unwrap();
    let DomainEvent::DecisionRevised(event) = &revised.event else {
        unreachable!()
    };
    assert!(!serde_json::to_string(event).unwrap().contains("premises"));
    assert_eq!(revised.header.payload, canonicalize(&revised.event));
}

#[tokio::test]
async fn requests_without_premises_keep_their_bytes() {
    let f = Fixture::new().await;
    let without = f.proposal(Vec::new()).await;
    let json = serde_json::to_string(&without).unwrap();
    assert!(!json.contains("premises"), "{json}");
    let decoded: AgreementActionWire = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, without);
    let with = f.proposal(vec![f.premise]).await;
    assert!(serde_json::to_string(&with)
        .unwrap()
        .contains(&format!("\"premises\":[\"{}\"]", f.premise)));
    let revision = f.revision(1, Vec::new()).await;
    assert!(!serde_json::to_string(&revision)
        .unwrap()
        .contains("premises"));

    // The same command without premises replays its receipt.
    let command = AgreementCommandWire {
        command_id: f.command(),
        topic_id: f.topic,
        action: without,
    };
    let proposer = human(A);
    let propose = || {
        handle_agreement(
            f.store.as_ref(),
            f.store.clone(),
            f.store.clone(),
            &f.ids,
            f.clock.as_ref(),
            &proposer,
            command.clone(),
        )
    };
    let first = propose().await.unwrap();
    let events = f.store.event_count();
    assert_eq!(propose().await.unwrap(), first);
    assert_eq!(f.store.event_count(), events);
    assert_eq!(f.stored_premises(), [None]);
    assert!(f.view(A).await.decision.unwrap().premises.is_empty());
}

#[tokio::test]
async fn invalid_premise_sets_are_refused_with_one_message_each_and_write_nothing() {
    let f = Fixture::new().await;
    let other_topic = f.open("Another topic").await;
    let foreign = f
        .workbench_in(
            other_topic,
            OWNER,
            WorkbenchActionWire::RecordClaim {
                body: "A claim of another topic".into(),
                form: "Claim".into(),
                state: UNCERTAINTY.into(),
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
        .unwrap()
        .target_id;
    let mut extra = Vec::new();
    for index in 0..6 {
        extra.push(
            f.record_claim(
                &format!("Extra claim {index}"),
                UNCERTAINTY,
                None,
                Vec::new(),
            )
            .await,
        );
    }
    let mut nine = vec![f.premise, f.dependency, f.unlinked];
    nine.extend(&extra);
    let unknown = id(0xdead_5401);
    let unknowns: Vec<Uuid> = (0..9).map(|index| id(0xdead_5500 + index)).collect();
    let not_related = MessageCodeWire::RelatedMembersOnly;
    let cases = [
        (A, vec![unknown], INVALID_PREMISE),
        // A claim of another topic reads exactly like an unknown id.
        (A, vec![foreign], INVALID_PREMISE),
        (A, vec![f.premise, f.premise], DUPLICATE),
        (A, vec![f.premise, unknown, f.premise], DUPLICATE),
        (A, unknowns.clone(), INVALID_PREMISE),
        (A, nine.clone(), TOO_MANY),
        // The existing relatedness check is judged first.
        (C, vec![unknown], not_related),
    ];
    let before = f.store.event_count();
    for (who, premises, message) in cases.clone() {
        let action = f.proposal(premises.clone()).await;
        assert_eq!(
            f.agreement(who, action).await,
            Err(invalid(message)),
            "{premises:?}"
        );
        assert_eq!(f.store.event_count(), before);
    }
    // Eight distinct claims are allowed.
    f.propose(nine[..8].to_vec()).await;
    assert_eq!(f.stored_premises(), [Some(nine[..8].to_vec())]);

    let before = f.store.event_count();
    for (who, premises, message) in cases {
        let action = f.revision(1, premises.clone()).await;
        assert_eq!(
            f.agreement(who, action).await,
            Err(invalid(message)),
            "revision {premises:?}"
        );
        assert_eq!(f.store.event_count(), before);
    }
}

#[tokio::test]
async fn only_a_person_links_premises_and_is_refused_before_any_port_call() {
    let f = Fixture::new().await;
    let counting = Arc::new(Counting {
        store: f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    let send = |principal: Principal, action: AgreementActionWire| {
        let counting = counting.clone();
        let command = f.command();
        let topic = f.topic;
        let ids = &f.ids;
        let clock = f.clock.clone();
        async move {
            handle_agreement(
                counting.as_ref(),
                counting.clone(),
                counting.clone(),
                ids,
                clock.as_ref(),
                &principal,
                AgreementCommandWire {
                    command_id: command,
                    topic_id: topic,
                    action,
                },
            )
            .await
        }
    };
    let before = f.store.event_count();
    for kind in [ActorKind::Agent, ActorKind::System] {
        let proposal = f.proposal(vec![f.premise]).await;
        assert_eq!(
            send(principal(A, kind.clone()), proposal).await,
            Err(invalid(NOT_PERSON))
        );
        let revision = f.revision(1, vec![f.premise]).await;
        assert_eq!(
            send(principal(A, kind), revision).await,
            Err(invalid(NOT_PERSON))
        );
    }
    assert_eq!(counting.calls.load(Ordering::SeqCst), 0, "no port call");
    assert_eq!(f.store.event_count(), before);

    // Without premises the refusal is not this one: the ports are consulted
    // (an outsider, so nothing is written).
    let proposal = f.proposal(Vec::new()).await;
    assert_eq!(
        send(principal(OUTSIDER, ActorKind::Agent), proposal).await,
        Err(WorkbenchError::NotFound)
    );
    assert!(counting.calls.load(Ordering::SeqCst) > 0);
    assert_eq!(f.store.event_count(), before);

    // A person links premises through the same ports.
    let proposal = f.proposal(vec![f.premise]).await;
    send(human(A), proposal).await.expect("a person links");
    assert_eq!(f.stored_premises(), [Some(vec![f.premise])]);
}

#[tokio::test]
async fn outsiders_and_missing_topics_look_alike() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    let before = f.store.event_count();
    let service = f.agreement_service();
    for (viewer, topic) in [(OUTSIDER, f.topic), (A, id(0x5404_0404))] {
        assert_eq!(
            service.read(id(viewer), topic).await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            service
                .read_reflected_with_premise_candidates(id(viewer), topic)
                .await,
            Err(WorkbenchError::NotFound)
        );
        let action = f.revision(1, vec![f.dependency]).await;
        assert_eq!(
            f.agreement_with(&human(viewer), topic, action).await,
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn candidates_reach_related_members_only_through_the_candidate_read() {
    let f = Fixture::new().await;
    let expected = vec![
        PremiseCandidateWire {
            claim_id: f.premise,
            claim: P_TEXT.into(),
            state: CONDITIONAL.into(),
        },
        PremiseCandidateWire {
            claim_id: f.dependency,
            claim: Q_TEXT.into(),
            state: UNCERTAINTY.into(),
        },
        PremiseCandidateWire {
            claim_id: f.unlinked,
            claim: U_TEXT.into(),
            state: UNCERTAINTY.into(),
        },
    ];
    for viewer in [A, B] {
        let with = f.candidates_view(viewer).await;
        assert_eq!(with.premise_candidates, expected, "viewer {viewer}");
        let plain = f.view(viewer).await;
        assert!(plain.premise_candidates.is_empty());
        assert_eq!(
            TopicAgreementWire {
                premise_candidates: Vec::new(),
                read_at_micros: plain.read_at_micros,
                ..with
            },
            plain,
            "the candidate read differs only by its candidates"
        );
    }
    for viewer in [OWNER, C] {
        let with = f.candidates_view(viewer).await;
        assert!(with.premise_candidates.is_empty(), "viewer {viewer}");
        assert!(!serde_json::to_string(&with)
            .unwrap()
            .contains("premise_candidates"));
    }
    // A reviewed claim is offered with its current state.
    f.review(B, f.dependency, IF_PREMISE).await;
    assert_eq!(
        f.candidates_view(A).await.premise_candidates[1].state,
        IF_PREMISE
    );
}

#[tokio::test]
async fn a_chain_change_needs_review_until_every_related_member_states_again() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    for member in [A, B] {
        f.state(member, 1, "Hold").await;
    }
    let t0 = f.version().await;
    let view = f.view(A).await;
    assert_eq!(view.decision.as_ref().unwrap().premises, [f.p_wire()]);
    assert_eq!(view.decision.as_ref().unwrap().premise_review, None);

    // An unlinked claim's review advances nothing and explains nothing.
    f.review(B, f.unlinked, IF_PREMISE).await;
    assert_eq!(f.version().await, t0);
    for viewer in VIEWERS {
        let view = f.view(viewer).await;
        assert_eq!(view.decision.unwrap().premise_review, None);
        assert_eq!(view.context_change, None);
        assert!(d6(&f.attention(viewer).await).is_empty());
    }

    // Q, on which P depends, changes: one advance and a review for everyone.
    f.review(B, f.dependency, IF_PREMISE).await;
    let t = f.version().await;
    assert_eq!(t, t0 + 1);
    let review_needed = PremiseReviewWire {
        review_needed: true,
        changes: vec![chain_change(&f, t)],
    };
    let decision = f.view(A).await.decision.unwrap();
    assert_eq!(decision.premise_review, Some(review_needed.clone()));
    for viewer in VIEWERS {
        assert_eq!(
            f.view(viewer).await.decision,
            Some(decision.clone()),
            "viewer {viewer}"
        );
    }
    // The stale statements explain the change with the premise sentence.
    let context = f
        .view(A)
        .await
        .context_change
        .expect("statements not current");
    assert_eq!(context.since_topic_version, t0);
    assert_eq!(context.reasons, [chain_text(t)]);
    assert!(context.changes.is_empty());
    assert!(context.other_topic_changes);

    let since = f.last_recorded_at(f.dependency);
    let premise_attention = AttentionPremiseWire {
        state: CONDITIONAL.into(),
        previous_state: None,
        condition: Some(P_CONDITION.into()),
    };
    let mut keys = BTreeMap::new();
    for viewer in VIEWERS {
        let list = f.attention(viewer).await;
        let items = d6(&list);
        assert_eq!(items.len(), 1, "viewer {viewer}");
        let item = items[0];
        assert_eq!(item.category, AttentionCategoryWire::DissentAndPremises);
        assert_eq!(item.topic_id, f.topic);
        assert_eq!(
            item.impact,
            format!(
                "Decision wording v1 depends on “{P_TEXT}”. Statements recorded before Topic v{t} do not count."
            )
        );
        assert_eq!(
            item.action,
            if matches!(viewer, A | B) {
                "Review the premise change and state your position again."
            } else {
                "Review the premise change."
            }
        );
        assert_eq!(item.premise, Some(premise_attention.clone()));
        assert_eq!(item.conditions, None);
        // The existing links stay first; the S-09 row of this change follows.
        assert_eq!(
            item.links,
            [
                AttentionLinkWire {
                    label: "Open decision and consensus".into(),
                    anchor: "decision".into(),
                    screen: AttentionScreenWire::Topic,
                },
                AttentionLinkWire {
                    label: "Open the premise".into(),
                    anchor: format!("claim-{}", f.premise),
                    screen: AttentionScreenWire::Topic,
                },
                AttentionLinkWire {
                    label: "Review the impact".into(),
                    anchor: format!("impact-change-v{t}"),
                    screen: AttentionScreenWire::Impact,
                },
            ]
        );
        assert_eq!(item.since_micros, since);
        // The key is stable across reads.
        assert_eq!(d6(&f.attention(viewer).await)[0].item_key, item.item_key);
        keys.insert(viewer, item.item_key.clone());
    }

    // A states again: only A's own item ends; B still has to.
    f.state(A, 1, "Hold").await;
    let decision = f.view(C).await.decision.unwrap();
    assert_eq!(decision.premise_review, Some(review_needed));
    assert!(d6(&f.attention(A).await).is_empty());
    for viewer in [OWNER, B, C] {
        let list = f.attention(viewer).await;
        assert_eq!(d6(&list)[0].item_key, keys[&viewer], "viewer {viewer}");
    }

    // Every related member stated again: the change stays listed, resolved.
    f.state(B, 1, "Hold").await;
    for viewer in VIEWERS {
        assert_eq!(
            f.view(viewer).await.decision.unwrap().premise_review,
            Some(PremiseReviewWire {
                review_needed: false,
                changes: vec![chain_change(&f, t)],
            })
        );
        assert!(d6(&f.attention(viewer).await).is_empty(), "viewer {viewer}");
    }
}

#[tokio::test]
async fn a_change_of_the_premise_itself_reports_its_previous_state() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    f.review(B, f.premise, UNCERTAINTY).await;
    let t = f.version().await;
    let text = format!(
        "Premise changed — review needed: decision premise “{P_TEXT}” changed from Conditional assumption to Uncertainty at Topic v{t}."
    );
    let review = f
        .view(C)
        .await
        .decision
        .unwrap()
        .premise_review
        .expect("premise review");
    assert_eq!(
        review.changes,
        [PremiseChangeWire {
            topic_version: t,
            premise_claim_id: f.premise,
            text,
            path: vec![P_TEXT.into()],
        }]
    );
    let first = d6(&f.attention(C).await)[0].clone();
    assert_eq!(
        first.premise,
        Some(AttentionPremiseWire {
            state: UNCERTAINTY.into(),
            previous_state: Some(CONDITIONAL.into()),
            condition: Some(P_CONDITION.into()),
        })
    );

    // A later change is a new item revision.
    f.review(B, f.premise, IF_PREMISE).await;
    let second = d6(&f.attention(C).await)[0].clone();
    assert_ne!(second.item_key, first.item_key);
    assert_eq!(
        second.premise,
        Some(AttentionPremiseWire {
            state: IF_PREMISE.into(),
            previous_state: Some(UNCERTAINTY.into()),
            condition: Some(P_CONDITION.into()),
        })
    );
    assert_eq!(
        f.view(C)
            .await
            .decision
            .unwrap()
            .premise_review
            .unwrap()
            .changes
            .len(),
        2
    );
}

#[tokio::test]
async fn a_cited_material_change_gives_the_direct_and_the_premise_reason_in_topic_order() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    f.align(A).await;
    for member in [A, B] {
        f.state(member, 1, "Hold").await;
    }
    let t0 = f.version().await;
    f.revise_material().await;
    assert_eq!(f.version().await, t0 + 2);
    let direct = format!(
        "No longer current: “{MATERIAL_TITLE}” changed from v1 to v2 at Topic v{}. Reason: Added day two.",
        t0 + 1
    );
    let premise_text = format!(
        "Premise changed — review needed: “{MATERIAL_TITLE}” changed from v1 to v2 at Topic v{}; it is cited by decision premise “{P_TEXT}”.",
        t0 + 2
    );
    let view = f.view(A).await;
    let context = view.context_change.expect("statements not current");
    assert_eq!(context.reasons, [direct.clone(), premise_text.clone()]);
    assert_eq!(context.changes.len(), 1, "the material change itself");
    assert_eq!(
        view.decision.unwrap().premise_review,
        Some(PremiseReviewWire {
            review_needed: true,
            changes: vec![PremiseChangeWire {
                topic_version: t0 + 2,
                premise_claim_id: f.premise,
                text: premise_text.clone(),
                path: vec![P_TEXT.into()],
            }],
        })
    );
    // S-07: A's invalidated check names both causes, in topic order.
    let understanding = f.understanding(A).await;
    let check = understanding
        .my_checks
        .iter()
        .find(|check| check.topic_version == t0)
        .expect("A's check");
    assert!(check.context_changed);
    assert_eq!(check.invalidation_reasons, [direct, premise_text]);
}

/// A material whose deletion was requested is named to nobody, and its change
/// neither leaks the title nor fails the reads it invalidated statements in.
#[tokio::test]
async fn a_cited_materials_deletion_request_drops_its_title_from_every_context_reason() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    f.align(A).await;
    for member in [A, B] {
        f.state(member, 1, "Hold").await;
    }
    f.revise_material().await;
    let named = serde_json::to_string(&f.view(A).await).unwrap();
    assert!(
        named.contains(MATERIAL_TITLE),
        "the title is named before the request"
    );

    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder.init(id(0x5001)).await.unwrap();
    let recording = RecordingCommitPort::new(f.store.clone(), recorder);
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: &recording,
            reads: f.store.clone(),
            access: f.store.clone(),
            blobs: &MemoryBlobStore::new(),
            content_store: f.store.as_ref(),
            extraction: &StubExtractionPort::new(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(OWNER),
        WorkbenchCommandWire {
            command_id: f.command(),
            topic_id: f.topic,
            action: WorkbenchActionWire::RequestMaterialDeletion {
                material_id: f.material,
            },
        },
    )
    .await
    .expect("deletion request");

    for viewer in VIEWERS {
        let agreement = serde_json::to_string(&f.view(viewer).await).unwrap();
        assert!(
            !agreement.contains(MATERIAL_TITLE),
            "agreement read of {viewer} names the title"
        );
        let understanding = serde_json::to_string(&f.understanding(viewer).await).unwrap();
        assert!(
            !understanding.contains(MATERIAL_TITLE),
            "understanding read of {viewer} names the title"
        );
    }
    // The premise change is still reported, as a change of a source nobody can see.
    let review = f.view(A).await.decision.unwrap().premise_review.unwrap();
    assert!(review.review_needed);
    assert_eq!(review.changes.len(), 1);
    assert!(review.changes[0]
        .text
        .contains("a source cited in the chain of decision premise"));
}

#[tokio::test]
async fn s07_names_the_premise_change_that_invalidated_a_check() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    f.align(A).await;
    let t0 = f.version().await;
    f.review(B, f.dependency, IF_PREMISE).await;
    let understanding = f.understanding(A).await;
    let check = understanding
        .my_checks
        .iter()
        .find(|check| check.topic_version == t0)
        .expect("A's check");
    assert!(check.context_changed);
    // The topic and alignment carriers of one cause give one reason.
    assert_eq!(check.invalidation_reasons, [chain_text(t0 + 1)]);
    assert_eq!(
        check.invalidation, None,
        "a premise cause carries no material"
    );
}

#[tokio::test]
async fn the_official_view_lists_premise_changes_as_causes_of_the_reconsideration_they_open() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    f.officialize(1).await;
    let before_view = f.official(C).await;
    let before = before_view.current.clone().expect("official v1");
    assert_eq!(before.premises, [f.p_wire()]);
    assert_eq!(before_view.agreement, None);
    assert!(before_view.reconsiderations.is_empty());
    let t0 = before.topic_version;

    f.review(B, f.dependency, IF_PREMISE).await;
    let t = f.version().await;
    let official = f.official(A).await;
    let current = official.current.clone().expect("official v1");
    // The official record itself is unchanged; the premise change is a
    // cause of the reconsideration it opened.
    assert_eq!(current, before);
    assert_eq!(
        official.agreement,
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: t,
        })
    );
    let [reconsideration] = official.reconsiderations.as_slice() else {
        panic!("one reconsideration");
    };
    assert_eq!(reconsideration.causes, [chain_cause(t)]);
    assert!(t > t0);
    for viewer in VIEWERS {
        let read = f.official(viewer).await;
        assert_eq!(read.current, Some(current.clone()), "viewer {viewer}");
        assert_eq!(
            read.reconsiderations[0].causes,
            [chain_cause(t)],
            "viewer {viewer}"
        );
    }
    let content = f.official_content(OWNER).await;
    let record = &content.records[0];
    assert_eq!(record.premises, [f.premise]);
    assert_eq!(record.premise_changes.len(), 1);
    let change = &record.premise_changes[0];
    assert_eq!(change.topic_version, t);
    assert_eq!(change.hit.wording_versions, [1]);
    assert_eq!(change.hit.path, [f.premise, f.dependency]);
    assert_eq!(
        change.cause,
        ChangeCause {
            kind: ChangeCauseKind::PremiseChanged,
            target: ChangeTarget::Decision {
                id: decision_stream_id(f.topic),
            },
            event_id: f.last_event_id(f.dependency),
        }
    );
    // The current wording is the official one: S-08 shows the change too.
    assert_eq!(
        f.view(A)
            .await
            .decision
            .unwrap()
            .premise_review
            .unwrap()
            .changes,
        [chain_change(&f, t)]
    );

    // A newer official version replaces it and closes the reconsideration.
    f.revise(1, vec![f.premise]).await;
    f.officialize(2).await;
    let official = f.official(C).await;
    assert_eq!(official.agreement, None);
    assert_eq!(
        official
            .reconsiderations
            .iter()
            .map(|item| (item.reconsideration, item.status, item.reofficialized_as))
            .collect::<Vec<_>>(),
        [(1, ReconsiderationStatusWire::Reofficialized, Some(2))]
    );
    let current = official.current.expect("official v2");
    assert_eq!(current.wording_version, 2);
    assert_eq!(current.premises, [f.p_wire()]);
    assert_eq!(current.closed_reconsideration, Some(1));
    assert_eq!(official.past.len(), 1);
    assert_eq!(official.past[0].closed_reconsideration, None);
    assert_eq!(official.past[0].premises, [f.p_wire()]);
}

#[tokio::test]
async fn an_official_only_target_shows_only_in_the_official_view() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    f.officialize(1).await;
    // The current wording no longer depends on P; official v1 still does.
    f.revise(1, vec![f.unlinked]).await;
    let t0 = f.version().await;
    f.review(B, f.dependency, IF_PREMISE).await;
    let t = f.version().await;
    assert_eq!(t, t0 + 1, "one advance for the official target");
    for viewer in VIEWERS {
        let decision = f.view(viewer).await.decision.unwrap();
        assert_eq!(decision.wording_version, 2);
        assert_eq!(
            decision.premises,
            [premise(f.unlinked, U_TEXT, UNCERTAINTY, None)]
        );
        assert_eq!(decision.premise_review, None, "viewer {viewer}");
        assert!(d6(&f.attention(viewer).await).is_empty(), "viewer {viewer}");
        let official = f.official(viewer).await;
        assert_eq!(official.current.unwrap().wording_version, 1);
        assert_eq!(
            official.reconsiderations[0].causes,
            [chain_cause(t)],
            "viewer {viewer}"
        );
    }
    let content = f.official_content(A).await;
    assert_eq!(
        content.records[0].premise_changes[0].hit.wording_versions,
        [1]
    );
}

#[tokio::test]
async fn an_overlapping_target_is_explained_by_each_view_s_own_wording() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    f.officialize(1).await;
    // Official v1 reaches Q through P; the current v2 reaches it through U.
    f.relate(f.unlinked, f.dependency).await;
    f.revise(1, vec![f.unlinked]).await;
    f.review(B, f.dependency, IF_PREMISE).await;
    let t = f.version().await;
    let s08 = f
        .view(A)
        .await
        .decision
        .unwrap()
        .premise_review
        .unwrap()
        .changes;
    for viewer in VIEWERS {
        let official = f.official(viewer).await;
        assert_eq!(official.current.expect("official v1").wording_version, 1);
        // The reconsideration cause reads the shared context sentence; the
        // application record keeps the official wording's own explanation.
        assert_eq!(
            official.reconsiderations[0].causes,
            [ReconsiderationCauseWire {
                topic_version: t,
                text: s08[0].text.clone(),
                opened: true,
            }],
            "viewer {viewer}"
        );
    }
    let content = f.official_content(OWNER).await;
    assert_eq!(content.records[0].premise_changes.len(), 1);
    let change = &content.records[0].premise_changes[0];
    assert_eq!(change.topic_version, t);
    assert_eq!(change.hit.wording_versions, [1, 2]);
    assert_eq!(change.hit.premise, f.premise);
    assert_eq!(change.hit.path, [f.premise, f.dependency]);
    // S-08 explains the same change with the current wording's premise.
    assert_eq!(
        f.view(A)
            .await
            .decision
            .unwrap()
            .premise_review
            .unwrap()
            .changes,
        [PremiseChangeWire {
            topic_version: t,
            premise_claim_id: f.unlinked,
            text: format!(
                "Premise changed — review needed: “{Q_TEXT}”, on which decision premise “{U_TEXT}” depends, changed from Uncertainty to If premise at Topic v{t}."
            ),
            path: vec![U_TEXT.into(), Q_TEXT.into()],
        }]
    );
}

#[tokio::test]
async fn a_dependency_cycle_is_followed_once() {
    let f = Fixture::new().await;
    f.relate(f.dependency, f.premise).await;
    f.propose(vec![f.premise]).await;
    let t0 = f.version().await;
    f.review(B, f.dependency, IF_PREMISE).await;
    assert_eq!(f.version().await, t0 + 1);
    assert_eq!(
        f.view(A)
            .await
            .decision
            .unwrap()
            .premise_review
            .unwrap()
            .changes,
        [chain_change(&f, t0 + 1)]
    );
}

#[tokio::test]
async fn dependencies_beyond_eight_steps_are_not_followed() {
    let f = Fixture::new().await;
    // P → Q → c1 → … → c8: c7 is eight steps from P, c8 nine.
    let mut previous = f.dependency;
    let mut steps = Vec::new();
    for index in 1..=8 {
        let claim = f
            .record_claim(&format!("Step {index}"), UNCERTAINTY, None, Vec::new())
            .await;
        f.relate(previous, claim).await;
        steps.push(claim);
        previous = claim;
    }
    f.propose(vec![f.premise]).await;
    let decision = f.view(A).await.decision.unwrap();
    assert!(decision.premise_chain_truncated);
    assert!(serde_json::to_string(&decision)
        .unwrap()
        .contains("\"premise_chain_truncated\":true"));

    let t0 = f.version().await;
    f.review(B, steps[7], IF_PREMISE).await;
    assert_eq!(f.version().await, t0, "nine steps away is not followed");
    assert_eq!(f.view(A).await.decision.unwrap().premise_review, None);

    f.review(B, steps[6], IF_PREMISE).await;
    assert_eq!(f.version().await, t0 + 1, "eight steps away is followed");
    let change = &f
        .view(A)
        .await
        .decision
        .unwrap()
        .premise_review
        .unwrap()
        .changes[0];
    let mut path = vec![P_TEXT.to_string(), Q_TEXT.to_string()];
    path.extend((1..=7).map(|index| format!("Step {index}")));
    assert_eq!(change.path, path);
    assert_eq!(
        change.text,
        format!(
            "Premise changed — review needed: “Step 7”, on which decision premise “{P_TEXT}” depends, changed from Uncertainty to If premise at Topic v{}.",
            t0 + 1
        )
    );
}

/// Which part of an injected `PremiseChanged` advance is forged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Forgery {
    None,
    OtherDecision,
    ClaimTarget,
    CarriesMaterial,
    UnlinkedSource,
    UnchangedSource,
}

#[tokio::test]
async fn forged_or_unverifiable_premise_carriers_explain_nothing_specific() {
    for forgery in [
        Forgery::None,
        Forgery::OtherDecision,
        Forgery::ClaimTarget,
        Forgery::CarriesMaterial,
        Forgery::UnlinkedSource,
        Forgery::UnchangedSource,
    ] {
        let f = Fixture::new().await;
        f.propose(vec![f.premise]).await;
        f.state(A, 1, "Hold").await;
        let t = f.version().await + 1;
        let reviewed = if forgery == Forgery::UnlinkedSource {
            f.unlinked
        } else {
            f.dependency
        };
        let review_id = f.ids.next_event_id();
        let advance_id = f.ids.next_event_id();
        let cause = ChangeCause {
            kind: ChangeCauseKind::PremiseChanged,
            target: match forgery {
                Forgery::OtherDecision => ChangeTarget::Decision {
                    id: id(0x5404_d0d0),
                },
                Forgery::ClaimTarget => ChangeTarget::Claim { id: reviewed },
                _ => ChangeTarget::Decision {
                    id: decision_stream_id(f.topic),
                },
            },
            event_id: review_id,
        };
        let carries_material = forgery == Forgery::CarriesMaterial;
        let result = f
            .store
            .events()
            .into_iter()
            .find_map(|record| match record.event {
                DomainEvent::ClaimRecorded(event) if event.claim_id == reviewed => Some(event.body),
                _ => None,
            })
            .expect("reviewed claim has stored content");
        f.inject(vec![
            (
                reviewed,
                review_id,
                DomainEvent::ClaimReviewed(ClaimReviewed {
                    schema_version: 1,
                    claim_id: reviewed,
                    topic_id: f.topic,
                    state: if forgery == Forgery::UnchangedSource {
                        EpistemicState::Uncertainty
                    } else {
                        EpistemicState::IfPremise
                    },
                    evidence: Vec::new(),
                    condition: None,
                    result,
                    reviewer: id(B),
                    interprets: None,
                }),
            ),
            (
                f.topic,
                advance_id,
                DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                    schema_version: 1,
                    topic_id: f.topic,
                    material_id: carries_material.then_some(f.material),
                    material_version: carries_material.then_some(1),
                    cause: Some(cause),
                    advanced_by: id(B),
                }),
            ),
        ])
        .await;
        assert_eq!(f.version().await, t);
        let view = f.view(A).await;
        let review = view.decision.unwrap().premise_review;
        let reasons = view.context_change.expect("statement not current").reasons;
        if forgery == Forgery::None {
            assert_eq!(
                review,
                Some(PremiseReviewWire {
                    review_needed: true,
                    changes: vec![chain_change(&f, t)],
                })
            );
            assert_eq!(reasons, [chain_text(t)]);
            assert_eq!(d6(&f.attention(C).await).len(), 1);
        } else {
            assert_eq!(review, None, "{forgery:?}");
            if forgery != Forgery::CarriesMaterial {
                assert_eq!(reasons, [GENERIC], "{forgery:?}");
            }
            for reason in &reasons {
                assert!(!reason.starts_with("Premise changed"), "{forgery:?}");
            }
            assert!(d6(&f.attention(C).await).is_empty(), "{forgery:?}");
        }
    }
}

/// The hidden branch is not reachable through a verified ledger change (every
/// Topic members material is visible to every current member), so the
/// sentence is checked on a change literal citing a real Only-me material.
#[tokio::test]
async fn a_source_the_viewer_cannot_read_is_named_without_its_title() {
    let f = Fixture::new().await;
    f.propose(vec![f.premise]).await;
    let private = f
        .workbench(
            B,
            WorkbenchActionWire::RegisterMaterial {
                filename: "notes.md".into(),
                title: "Private notes".into(),
                body: "Only mine".into(),
                audience: "Only me".into(),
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
        .expect("Only-me material")
        .target_id;
    let snapshot = f.snapshot().await;
    let t = snapshot.access.facts.version;
    let change = RecordedPremiseChange {
        cause: ChangeCause {
            kind: ChangeCauseKind::PremiseChanged,
            target: ChangeTarget::Decision {
                id: decision_stream_id(f.topic),
            },
            event_id: f.last_event_id(private),
        },
        topic_version: t,
        hit: PremiseHit {
            wording_versions: vec![1],
            premise: f.premise,
            path: vec![f.premise],
            material: Some(private),
        },
        previous_state: None,
        state: None,
        corrected: false,
        source: PremiseSourceKind::MaterialRevised { version: 2 },
        recorded_at: f.last_recorded_at(private),
    };
    let changes = std::slice::from_ref(&change);
    let hidden_text = format!(
        "Premise changed — review needed: a source cited in the chain of decision premise “{P_TEXT}” changed at Topic v{t}."
    );
    for viewer in [OWNER, A, C] {
        assert_eq!(
            change_text(id(viewer), &snapshot, f.store.as_ref(), &change).await,
            Ok(Some(hidden_text.clone())),
            "viewer {viewer}"
        );
        let wires = changes_wire(id(viewer), &snapshot, f.store.as_ref(), changes)
            .await
            .unwrap();
        assert_eq!(
            wires,
            [PremiseChangeWire {
                topic_version: t,
                premise_claim_id: f.premise,
                text: hidden_text.clone(),
                path: vec![P_TEXT.into()],
            }],
            "viewer {viewer}"
        );
        let json = serde_json::to_string(&wires).unwrap();
        assert!(!json.contains("Private notes"), "viewer {viewer}");
        assert!(!json.contains(&private.to_string()), "viewer {viewer}");
    }
    // The registrant reads the material and gets its title.
    let titled = format!(
        "Premise changed — review needed: “Private notes” changed from v1 to v2 at Topic v{t}; it is cited by decision premise “{P_TEXT}”."
    );
    assert_eq!(
        change_text(id(B), &snapshot, f.store.as_ref(), &change).await,
        Ok(Some(titled.clone()))
    );
    assert_eq!(
        changes_wire(id(B), &snapshot, f.store.as_ref(), changes)
            .await
            .unwrap(),
        [PremiseChangeWire {
            topic_version: t,
            premise_claim_id: f.premise,
            text: titled,
            path: vec![P_TEXT.into()],
        }]
    );
    // Someone who is not a current member gets no sentence at all.
    assert_eq!(
        change_text(id(OUTSIDER), &snapshot, f.store.as_ref(), &change).await,
        Ok(None)
    );
    assert!(
        changes_wire(id(OUTSIDER), &snapshot, f.store.as_ref(), changes)
            .await
            .unwrap()
            .is_empty()
    );
}
