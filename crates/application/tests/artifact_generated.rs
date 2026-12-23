// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 generated PRD drafts (epic 7 entry 1) against the in-memory ledger:
//! any current topic member generates one draft from the current official
//! content in one atomic batch (body, one `DraftGenerated` event on the
//! topic's generated stream, receipt); the raw kind is validated before any
//! port call; replays come only after the current-member check; stale
//! expected versions and anything that changed the topic after the judgement
//! conflict; every member reads the same drafts with standing and lineage;
//! protected inputs (Only me, partially shared) never leave a trace.

use ideapot_wire::DraftKindWire;
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    agreement::{decision_stream_id, official_stream_id},
    generate_artifact, generated_artifact_stream_id, handle_agreement, handle_membership,
    handle_open_topic, handle_share_items, handle_understanding, handle_workbench,
    mark_artifact_official, officialize_decision,
    ports::topic::TopicListSnapshot,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    update_artifact, AccessReadPort, Actor, ActorKind, AiSessionReadPort, ArtifactPorts,
    ArtifactService, AttentionReadPorts, AttentionService, CommandExecutionGuard, CommitBatch,
    CommitPort, CommitReceipt, ContentRef, ContentStorePort, DomainEvent, DraftSection,
    GenerateArtifactRequest, GeneratedArtifactEvent, IdempotencyKey, LineageSource,
    MarkArtifactRequest, MembershipAction, MembershipRequest, OfficializeDecisionRequest,
    OpenTopicRequest, PortError, Principal, RecordedDomainEvent, SharingService,
    TopicAccessSnapshot, TopicCommandPorts, TopicListItem, TopicListPort, TopicSnapshotGuard,
    UnderstandingReads, UpdateArtifactRequest, Uuid, WorkbenchCommandPorts, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    artifact::{ArtifactStatusWire, ArtifactsWire, DraftStandingWire},
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    AttentionListWire, MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire,
    WorkbenchResultWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
/// Related member `zara`.
const A: u128 = 2;
/// Related member `mina`.
const B: u128 = 3;
/// Member `yuna`, not related.
const C: u128 = 4;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, A, B, C];

/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const NO_OFFICIAL: MessageCodeWire = MessageCodeWire::DraftNeedsOfficial {
    kind: DraftKindWire::Prd,
};
const NOT_PERSON: MessageCodeWire = MessageCodeWire::PersonRequired;
const KIND_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::DraftKind,
};
const KIND_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::DraftKind,
};
const KIND_UNSUPPORTED: MessageCodeWire = MessageCodeWire::UnknownDraftKind;

const WORDING: &str = "Adopt a written-decision pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
const MATERIAL_TITLE: &str = "Pilot log";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
const U_TEXT: &str = "The office has two floors";
const CONDITIONAL: &str = "Conditional assumption";
const UNCERTAIN: &str = "Uncertainty";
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

fn handle_of(member: u128) -> &'static str {
    match member {
        OWNER => "owner",
        A => "zara",
        B => "mina",
        C => "yuna",
        _ => "ghost",
    }
}

/// The read without its read time.
fn normalized(mut read: ArtifactsWire) -> ArtifactsWire {
    read.read_at_micros = 0;
    read
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

/// Counts every port call, keeping each batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    snapshots: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
}

impl Recording {
    fn new(f: &Fixture) -> Self {
        Self {
            store: f.store.clone(),
            calls: AtomicUsize::new(0),
            snapshots: AtomicUsize::new(0),
            batches: Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn snapshots(&self) -> usize {
        self.snapshots.load(Ordering::SeqCst)
    }

    fn batch(&self) -> CommitBatch {
        let batches = self.batches.lock();
        assert_eq!(batches.len(), 1, "exactly one commit");
        batches[0].clone()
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
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

/// Counts every light access snapshot.
struct AccessCounter {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
}

#[async_trait]
impl AccessReadPort for AccessCounter {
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

/// Delegates to the store; a reference in `hidden` reads as missing.
struct GatedContent {
    store: Arc<MemoryCommitPort>,
    hidden: Mutex<BTreeSet<(Uuid, u64)>>,
    /// A reference in `failing` makes the read itself fail.
    failing: Mutex<BTreeSet<(Uuid, u64)>>,
}

#[async_trait]
impl ContentStorePort for GatedContent {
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
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if self
            .failing
            .lock()
            .contains(&(reference.content_id, reference.version))
        {
            return Err(PortError::Unavailable("injected".into()));
        }
        if self
            .hidden
            .lock()
            .contains(&(reference.content_id, reference.version))
        {
            return Ok(None);
        }
        self.store.get(reference).await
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
                    title: "Pilot".into(),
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
/// "Pilot log"; A's key question; claims P (a conditional assumption with a
/// condition citing the material), Q (an uncertainty) and U (an if premise),
/// recorded in that order, `P DependsOn Q` and `U Disputes P`.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    material: Uuid,
    question: Uuid,
    p: Uuid,
    q: Uuid,
    u: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in MEMBERS {
            store.set_handle(id(member), handle_of(member));
        }
        let mut f = Self {
            store,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            topic: Uuid::nil(),
            material: Uuid::nil(),
            question: Uuid::nil(),
            p: Uuid::nil(),
            q: Uuid::nil(),
            u: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = f.open("Pilot").await;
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
        f.material = f.register(OWNER, MATERIAL_TITLE, "Topic members").await;
        f.question = f
            .understand(
                A,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the pilot change?".into(),
                },
            )
            .await;
        f.p = f
            .record_claim(
                OWNER,
                P_TEXT,
                CONDITIONAL,
                Some(P_CONDITION),
                vec![MaterialCitationWire {
                    material_id: f.material,
                    version: 1,
                }],
            )
            .await;
        f.q = f
            .record_claim(OWNER, Q_TEXT, UNCERTAIN, None, Vec::new())
            .await;
        f.u = f
            .record_claim(OWNER, U_TEXT, IF_PREMISE, None, Vec::new())
            .await;
        f.relate(f.p, f.q, "Depends on").await;
        f.relate(f.u, f.p, "Disputes").await;
        f
    }

    /// The fixture with decision wording 1 (premise P) officialized.
    async fn officialized() -> Self {
        let f = Self::new().await;
        f.propose(vec![f.p]).await;
        f.officialize(1).await;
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

    async fn workbench(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_workbench(
            WorkbenchCommandPorts {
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
    }

    async fn register(&self, who: u128, title: &str, audience: &str) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: "notes.md".into(),
                title: title.into(),
                body: format!("Body of {title}"),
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
        .expect("material")
        .target_id
    }

    async fn record_claim(
        &self,
        who: u128,
        body: &str,
        state: &str,
        condition: Option<&str>,
        evidence: Vec<MaterialCitationWire>,
    ) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: state.into(),
                evidence,
                condition: condition.map(Into::into),
                scope: None,
                review_result: (state == "Verified fact").then(|| "Checked".into()),
                interprets: Vec::new(),
            },
        )
        .await
        .expect("claim")
        .target_id
    }

    async fn relate(&self, claim_id: Uuid, related_claim_id: Uuid, kind: &str) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::RelateClaim {
                claim_id,
                related_claim_id,
                kind: kind.into(),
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

    async fn raise_objection(&self, who: u128, claim: Uuid) -> Uuid {
        let (version, _) = self.claim_facts(claim);
        self.workbench(
            who,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version,
                cited_evidence: None,
                reason: "Secret objection reason".into(),
            },
        )
        .await
        .expect("objection")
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

    async fn agreement(&self, who: u128, action: AgreementActionWire) {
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
        .expect("agreement command");
    }

    async fn propose(&self, premises: Vec<Uuid>) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises,
        };
        self.agreement(A, action).await;
    }

    /// Both related members align and agree on wording `wording_version`; B
    /// officializes it.
    async fn officialize(&self, wording_version: u64) {
        for member in [A, B] {
            self.align(member).await;
        }
        for member in [A, B] {
            let action = AgreementActionWire::RecordDecisionStatement {
                topic_version: self.version().await,
                wording_version,
                position: "Agree".into(),
                reason: "Stated on the pilot".into(),
                audience: "RelatedMembers".into(),
            };
            self.agreement(member, action).await;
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

    /// A revised wording 2 of the same decision, officialized again.
    async fn reofficialize(&self) {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version: 1,
            wording: format!("{WORDING} v2"),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            reason: "Scope changed".into(),
            premises: vec![self.p],
        };
        self.agreement(A, action).await;
        self.officialize(2).await;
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

    fn generated_stream(&self) -> Uuid {
        generated_artifact_stream_id(self.topic)
    }

    fn events_on(&self, stream: Uuid) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .collect()
    }

    fn stream_len(&self, stream: Uuid) -> u64 {
        self.events_on(stream).len() as u64
    }

    fn draft_events(&self) -> Vec<RecordedDomainEvent> {
        self.events_on(self.generated_stream())
    }

    fn service(&self) -> ArtifactService {
        ArtifactService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn read(&self, viewer: u128) -> ArtifactsWire {
        self.read_result(viewer).await.expect("artifact read")
    }

    async fn read_result(&self, viewer: u128) -> Result<ArtifactsWire, WorkbenchError> {
        self.service()
            .read_reflected(id(viewer), self.topic)
            .await
            .map(|(read, _)| read)
    }

    /// The request a member who just read the S-10 view would send.
    async fn request(&self, kind: &str) -> GenerateArtifactRequest {
        let read = self.read(OWNER).await;
        GenerateArtifactRequest {
            topic_id: self.topic,
            command_id: self.command(),
            kind: kind.into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }
    }

    fn ports(&self) -> ArtifactPorts<'_> {
        ArtifactPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            content: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    async fn generate(
        &self,
        who: u128,
        request: GenerateArtifactRequest,
    ) -> Result<ideapot_application::GenerateArtifactReceipt, WorkbenchError> {
        generate_artifact(&self.ports(), &human(who), request).await
    }

    /// Generates a PRD as `who` from the current view.
    async fn generate_prd(&self, who: u128) -> ideapot_application::GenerateArtifactReceipt {
        let request = self.request("prd").await;
        self.generate(who, request).await.expect("generated")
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
}

/// The generated draft events of the ledger, decoded.
fn drafts_of(f: &Fixture) -> Vec<ideapot_application::DraftGenerated> {
    f.draft_events()
        .into_iter()
        .map(|recorded| match recorded.event {
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft)) => draft,
            other => panic!("not a draft: {other:?}"),
        })
        .collect()
}

const HEADER: &str = "# PRD draft\n\nDraft — not official content. Composed by a fixed template \
    from the official decision content and the inputs every topic member may see; generation \
    is not agreement or fact verification.\n\n";

/// The body of the fixture's first draft, by the template.
fn expected_body(official_topic_version: u64) -> String {
    format!(
        "{HEADER}## Official decision\n\n\
         Official version 1, wording version 1, agreed at topic version {official_topic_version}.\n\n\
         > {WORDING}\n\n\
         ## Conditions and uncertainty\n\n\
         - Official conditions:\n  > {CONDITIONS}\n\
         - Official uncertainty:\n  > {UNCERTAINTY}\n\
         - Condition [{CONDITIONAL}]:\n  > {P_TEXT}\n  Stated condition:\n  > {P_CONDITION}\n\
         - Uncertainty [{UNCERTAIN}]:\n  > {Q_TEXT}\n\n\
         ## Premises and evidence\n\n\
         - Invariants: none recorded for this topic.\n\
         - Premise [{CONDITIONAL}]:\n  > {P_TEXT}\n  - Evidence: {MATERIAL_TITLE} (version 1)\n\
         - Dependency (depth 1) [{UNCERTAIN}]:\n  > {Q_TEXT}\n  - Evidence: Unconfirmed\n\n\
         ## Open dissent and unresolved points\n\n\
         - Conditional claim [{CONDITIONAL}]:\n  > {P_TEXT}\n\
         - Conditional claim [{UNCERTAIN}]:\n  > {Q_TEXT}\n\
         - Conditional claim [{IF_PREMISE}]:\n  > {U_TEXT}\n\
         - Dispute [Unresolved]:\n  > {U_TEXT}\n  Disputes:\n  > {P_TEXT}\n\n\
         ## Unconfirmed\n\n\
         - Product requirements: Unconfirmed\n\
         - Scope: Unconfirmed\n\
         - Success measures: Unconfirmed\n"
    )
}

fn sources(entries: &[ideapot_application::LineageEntry]) -> Vec<(DraftSection, LineageSource)> {
    entries
        .iter()
        .map(|entry| (entry.section, entry.source))
        .collect()
}

#[tokio::test]
async fn a_member_generates_one_draft_with_the_exact_template_body_and_batch() {
    let f = Fixture::officialized().await;
    let read = f.read(OWNER).await;
    assert_eq!(read.generated_version, 0);
    assert!(read.drafts.is_empty());
    assert_eq!(read.official_stream_version, 1);
    let official = read.official.clone().expect("the official record");
    assert_eq!(
        (official.wording.as_str(), official.conditions.as_deref()),
        (WORDING, Some(CONDITIONS))
    );
    let events_before = f.store.event_count();
    let topic_version = f.version().await;
    let snapshot_position = f.snapshot().await.access.authorization_position;
    let others_before: Vec<_> = f
        .store
        .events()
        .into_iter()
        .map(|recorded| (recorded.header.stream_id, recorded.header.event_id))
        .collect();
    let attention_before = (f.attention(OWNER).await, f.attention(C).await);

    let recording = Recording::new(&f);
    let ports = ArtifactPorts {
        commit: &recording,
        reads: &recording,
        content: f.store.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let request = f.request("prd").await;
    let receipt = generate_artifact(&ports, &human(A), request.clone())
        .await
        .unwrap();
    assert_eq!(receipt.version, 1);
    assert_eq!(recording.snapshots(), 1, "one full snapshot");

    // One event, one body, nothing else; the topic did not move.
    assert_eq!(f.store.event_count(), events_before + 1);
    assert_eq!(f.version().await, topic_version);
    let batch = recording.batch();
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.content_writes.len(), 1);
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(
        batch.topic_guard,
        Some(TopicSnapshotGuard::for_topic(f.topic, snapshot_position))
    );
    assert_eq!(batch.events[0].header.stream_id, f.generated_stream());
    let declared: BTreeMap<Uuid, u64> = batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(
        declared.len(),
        batch.expected_versions.len(),
        "no duplicate"
    );
    let used = [
        f.topic,
        official_stream_id(f.topic),
        f.generated_stream(),
        decision_stream_id(f.topic),
        f.p,
        f.q,
        f.u,
        f.material,
    ];
    assert_eq!(
        declared.keys().copied().collect::<BTreeSet<_>>(),
        used.into()
    );
    for stream in used {
        let expected = if stream == f.topic {
            topic_version
        } else if stream == f.generated_stream() {
            0
        } else {
            f.stream_len(stream)
        };
        assert_eq!(declared[&stream], expected, "{stream}");
    }
    assert_eq!(declared[&f.generated_stream()], 0);
    assert_eq!(declared[&official_stream_id(f.topic)], 1);

    // The body is the byte-exact template; only the draft event holds a ref.
    let drafts = drafts_of(&f);
    let [draft] = drafts.as_slice() else {
        panic!("exactly one draft")
    };
    assert_eq!(batch.content_writes[0].reference, draft.body);
    assert_eq!(
        batch.content_writes[0].body,
        expected_body(official.topic_version)
    );
    assert_eq!(
        f.store.content(&draft.body),
        Some(expected_body(official.topic_version))
    );
    assert_eq!(
        (
            draft.version,
            draft.generated_by,
            draft.generated_topic_version
        ),
        (1, id(A), topic_version)
    );
    assert_eq!((draft.official_version, draft.wording_version), (1, 1));
    assert_eq!(draft.official_topic_version, official.topic_version);
    let official_event = f.events_on(official_stream_id(f.topic))[0].header.event_id;
    assert_eq!(draft.official_event_id, official_event);

    // The lineage is ordered by section then template order.
    use DraftSection::*;
    use LineageSource::*;
    assert_eq!(
        sources(&draft.lineage),
        [
            (OfficialDecision, OfficialWording),
            (OfficialDecision, OfficializedBy),
            (OfficialDecision, OfficialAgreement),
            (OfficialDecision, OfficialAgreement),
            (ConditionsAndUncertainty, OfficialConditions),
            (ConditionsAndUncertainty, OfficialUncertainty),
            (ConditionsAndUncertainty, ClaimCondition),
            (ConditionsAndUncertainty, ClaimCondition),
            (PremisesAndEvidence, ImpactBasis),
            (PremisesAndEvidence, PremiseClaim),
            (PremisesAndEvidence, Evidence),
            (PremisesAndEvidence, PremiseClaim),
            (OpenDissent, ConditionalClaim),
            (OpenDissent, ConditionalClaim),
            (OpenDissent, ConditionalClaim),
            (OpenDissent, Dispute),
        ]
    );
    let last_event_of = |stream: Uuid, from: usize| {
        f.events_on(stream)
            .into_iter()
            .rev()
            .nth(from)
            .map(|recorded| recorded.header.event_id)
            .unwrap()
    };
    assert_eq!(draft.lineage[0].event_id, official_event);
    assert_eq!(draft.lineage[9].source_id, Some(f.p));
    // P was recorded, then related twice (events on P's stream are claim
    // events and relations); the latest recording/review event is its first.
    let p_events = f.events_on(f.p);
    let p_recorded = p_events
        .iter()
        .find(|recorded| matches!(recorded.event, DomainEvent::ClaimRecorded(_)))
        .unwrap()
        .header
        .event_id;
    assert_eq!(draft.lineage[9].event_id, p_recorded);
    assert_eq!(
        draft.lineage[6].event_id, p_recorded,
        "the condition's event"
    );
    assert_eq!(draft.lineage[10].source_id, Some(f.material));
    assert_eq!(draft.lineage[10].related_id, Some(f.p));
    assert_eq!(draft.lineage[10].version, Some(1));
    assert_eq!(draft.lineage[10].event_id, last_event_of(f.material, 0));
    let dispute = draft.lineage.last().unwrap();
    assert_eq!(
        (dispute.source_id, dispute.related_id),
        (Some(f.u), Some(f.p))
    );
    assert!(f
        .events_on(f.u)
        .iter()
        .any(|recorded| recorded.header.event_id == dispute.event_id));

    // Every member reads the same drafts: related, unrelated and the
    // generator get identical JSON; people appear only as handles.
    let owner_read = normalized(f.read(OWNER).await);
    for viewer in [A, B, C] {
        assert_eq!(json(&normalized(f.read(viewer).await)), json(&owner_read));
    }
    assert_eq!(owner_read.generated_version, 1);
    assert_eq!(owner_read.topic_version, topic_version);
    let [wire] = owner_read.drafts.as_slice() else {
        panic!("one draft")
    };
    assert_eq!(wire.standing, DraftStandingWire::Current);
    assert_eq!(
        wire.body.as_deref(),
        Some(expected_body(official.topic_version).as_str())
    );
    assert_eq!(
        (wire.kind.as_str(), wire.version, wire.generated_by.as_str()),
        ("PRD", 1, "zara")
    );
    let headings: Vec<_> = wire
        .sections
        .iter()
        .map(|section| section.heading.as_str())
        .collect();
    assert_eq!(
        headings,
        [
            "Official decision",
            "Conditions and uncertainty",
            "Premises and evidence",
            "Open dissent and unresolved points",
            "Unconfirmed"
        ]
    );
    let labels: Vec<Vec<&str>> = wire
        .sections
        .iter()
        .map(|section| {
            section
                .lineage
                .iter()
                .map(|entry| entry.source.as_str())
                .collect()
        })
        .collect();
    assert_eq!(
        labels,
        [
            vec![
                "Official wording",
                "Officialized",
                "Agreed to the official wording",
                "Agreed to the official wording"
            ],
            vec![
                "Official conditions",
                "Official uncertainty",
                "Claim condition",
                "Claim condition"
            ],
            vec!["Premise claim", "Evidence", "Premise claim"],
            vec![
                "Conditional claim",
                "Conditional claim",
                "Conditional claim",
                "Dispute"
            ],
            vec![],
        ]
    );
    let officialized = &wire.sections[0].lineage[1];
    assert_eq!(officialized.member.as_deref(), Some("mina"));
    let agreed: Vec<_> = wire.sections[0].lineage[2..]
        .iter()
        .map(|entry| entry.member.as_deref().unwrap())
        .collect();
    assert_eq!(
        agreed.iter().copied().collect::<BTreeSet<_>>(),
        ["mina", "zara"].into()
    );
    assert_eq!(
        wire.sections[3].lineage[3].state.as_deref(),
        Some("Unresolved")
    );
    assert_eq!(
        wire.sections[2].lineage[0].state.as_deref(),
        Some(CONDITIONAL)
    );
    let text = json(&owner_read);
    assert!(!has_uuid(&text), "no identifier on the wire");
    assert!(!wire.body.as_deref().unwrap().contains("owner"));
    for handle in ["zara", "mina", "yuna"] {
        assert!(!wire.body.as_deref().unwrap().contains(handle), "{handle}");
    }

    // Generation changed nothing else: no event outside the generated
    // stream, no new attention item and no other topic or import stream.
    let mut after: Vec<_> = f
        .store
        .events()
        .into_iter()
        .map(|recorded| (recorded.header.stream_id, recorded.header.event_id))
        .collect();
    after.retain(|(stream, _)| *stream != f.generated_stream());
    assert_eq!(after, others_before);
    assert_eq!(
        (f.attention(OWNER).await, f.attention(C).await),
        attention_before
    );
    assert_ne!(f.generated_stream(), f.topic);
}

#[tokio::test]
async fn the_first_read_without_official_content_shows_none_and_generation_writes_nothing() {
    let f = Fixture::new().await;
    let read = f.read(C).await;
    assert!(read.official.is_none() && read.drafts.is_empty());
    assert_eq!(
        (read.official_stream_version, read.generated_version),
        (0, 0)
    );
    assert_eq!(
        json(&normalized(f.read(OWNER).await)),
        json(&normalized(read.clone()))
    );
    let events = f.store.event_count();
    let recording = Recording::new(&f);
    let ports = ArtifactPorts {
        commit: &recording,
        reads: &recording,
        content: f.store.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let request = f.request("prd").await;
    for stale in [0, request.topic_version + 5] {
        let mut attempt = request.clone();
        attempt.topic_version = stale;
        assert_eq!(
            generate_artifact(&ports, &human(A), attempt).await,
            Err(invalid(NO_OFFICIAL))
        );
    }
    assert_eq!(f.store.event_count(), events);
    assert!(recording.batches.lock().is_empty());
    assert!(f.draft_events().is_empty());
}

#[tokio::test]
async fn raw_kind_and_principal_are_refused_before_any_port_call() {
    let f = Fixture::officialized().await;
    let recording = Recording::new(&f);
    let ports = ArtifactPorts {
        commit: &recording,
        reads: &recording,
        content: f.store.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let request = f.request("prd").await;
    let cases = [
        ("", KIND_EMPTY),
        ("   ", KIND_EMPTY),
        ("\u{7}prd", KIND_CONTROL),
        ("prd\n", KIND_CONTROL),
        ("\tprd", KIND_CONTROL),
        ("pr\u{0}d", KIND_CONTROL),
        ("prd\u{85}", KIND_CONTROL),
        ("PRD", KIND_UNSUPPORTED),
        ("Ux", KIND_UNSUPPORTED),
        ("design", KIND_UNSUPPORTED),
        ("stories", KIND_UNSUPPORTED),
        ("prd prd", KIND_UNSUPPORTED),
        ("ux\u{7f}", KIND_CONTROL),
        ("epic\r", KIND_CONTROL),
    ];
    for (kind, message) in cases {
        let mut attempt = request.clone();
        attempt.kind = kind.into();
        assert_eq!(
            generate_artifact(&ports, &human(A), attempt).await,
            Err(invalid(message)),
            "{kind:?}"
        );
    }
    assert_eq!(
        generate_artifact(&ports, &principal(A, ActorKind::Agent), request.clone()).await,
        Err(invalid(NOT_PERSON))
    );
    let mut stranger = principal(A, ActorKind::Human);
    stranger.actor.id = "not-a-uuid".into();
    assert_eq!(
        generate_artifact(&ports, &stranger, request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(recording.calls(), 0, "no port was touched");
    assert!(f.draft_events().is_empty());
    // Surrounding blank space around exactly `prd` is trimmed after the raw check.
    let mut spaced = request;
    spaced.kind = "  prd ".into();
    assert_eq!(
        generate_artifact(&ports, &human(A), spaced)
            .await
            .unwrap()
            .version,
        1
    );
}

#[tokio::test]
async fn a_replay_returns_the_original_receipt_after_the_member_check_and_a_different_request_conflicts(
) {
    let f = Fixture::officialized().await;
    let request = f.request("prd").await;
    let first = f.generate(A, request.clone()).await.unwrap();
    let events = f.store.event_count();
    let batch_body = drafts_of(&f)[0].body.clone();
    // The official content and an input change afterwards: the replay still
    // returns the original receipt for a current member, and adds nothing.
    f.reofficialize().await;
    f.review(OWNER, f.q, IF_PREMISE).await;
    let events_after_changes = f.store.event_count();
    assert_eq!(f.generate(A, request.clone()).await.unwrap(), first);
    assert_eq!(f.store.event_count(), events_after_changes);
    assert!(events_after_changes > events);
    assert_eq!(f.draft_events().len(), 1);
    assert!(f.store.content(&batch_body).is_some());
    // The same command id with another request is a Conflict.
    for change in [
        |r: &mut GenerateArtifactRequest| r.topic_version += 1,
        |r: &mut GenerateArtifactRequest| r.official_version += 1,
        |r: &mut GenerateArtifactRequest| r.generated_version += 1,
    ] {
        let mut other = request.clone();
        change(&mut other);
        assert_eq!(f.generate(A, other).await, Err(WorkbenchError::Conflict));
    }
    assert_eq!(f.draft_events().len(), 1);
    // The receipt is the member's own: another member's retry of the same
    // command id is a new command and judges the stale versions.
    assert_eq!(f.generate(B, request).await, Err(WorkbenchError::Conflict));
}

#[tokio::test]
async fn stale_expected_versions_conflict_without_writing() {
    let f = Fixture::officialized().await;
    let request = f.request("prd").await;
    for change in [
        |r: &mut GenerateArtifactRequest| r.topic_version += 1,
        |r: &mut GenerateArtifactRequest| r.topic_version -= 1,
        |r: &mut GenerateArtifactRequest| r.official_version += 1,
        |r: &mut GenerateArtifactRequest| r.official_version -= 1,
        |r: &mut GenerateArtifactRequest| r.generated_version += 1,
    ] {
        let mut stale = request.clone();
        stale.command_id = f.command();
        change(&mut stale);
        let events = f.store.event_count();
        assert_eq!(f.generate(A, stale).await, Err(WorkbenchError::Conflict));
        assert_eq!(f.store.event_count(), events);
    }
    assert!(f.draft_events().is_empty());
    // After a generation the earlier view is stale.
    f.generate(A, request.clone()).await.unwrap();
    let mut again = request;
    again.command_id = f.command();
    assert_eq!(f.generate(B, again).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.draft_events().len(), 1);
}

/// Runs the generation `request` by `who` with its commit held, runs `other`
/// and releases it, returning the generation's outcome.
async fn generate_held_across<F, Fut>(
    f: &Arc<Fixture>,
    who: u128,
    request: GenerateArtifactRequest,
    other: F,
) -> Result<ideapot_application::GenerateArtifactReceipt, WorkbenchError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.generate(who, request).await });
    hold.wait_held().await;
    other().await;
    hold.release();
    pending.await.unwrap()
}

#[tokio::test]
async fn anything_the_topic_records_after_the_judgement_conflicts_the_commit() {
    // Re-officialization after the judgement.
    let f = Arc::new(Fixture::officialized().await);
    let request = f.request("prd").await;
    let outcome = generate_held_across(&f, A, request, || async {
        f.reofficialize().await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    assert!(f.draft_events().is_empty());

    // A new public objection.
    let f = Arc::new(Fixture::officialized().await);
    let request = f.request("prd").await;
    let outcome = generate_held_across(&f, A, request, || async {
        f.raise_objection(C, f.u).await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    assert!(f.draft_events().is_empty());

    // A new material, which no claim cites: no stream the batch declares
    // changed, so only the topic-wide guard can see it.
    let f = Arc::new(Fixture::officialized().await);
    let request = f.request("prd").await;
    let outcome = generate_held_across(&f, A, request, || async {
        f.register(OWNER, "Late notes", "Topic members").await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    assert!(f.draft_events().is_empty());

    // A member change.
    let f = Arc::new(Fixture::officialized().await);
    let request = f.request("prd").await;
    let outcome = generate_held_across(&f, A, request, || async {
        f.member(C, MembershipAction::Remove).await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    assert!(f.draft_events().is_empty());

    // A material withdrawal.
    let f = Arc::new(Fixture::officialized().await);
    let request = f.request("prd").await;
    let outcome = generate_held_across(&f, A, request, || async {
        f.workbench(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: f.material,
                reason: "Wrong file".into(),
            },
        )
        .await
        .unwrap();
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    assert!(f.draft_events().is_empty());

    // Unchanged, the same request commits.
    let f = Arc::new(Fixture::officialized().await);
    let request = f.request("prd").await;
    assert_eq!(
        generate_held_across(&f, A, request, || async {})
            .await
            .unwrap()
            .version,
        1
    );
}

#[tokio::test]
async fn a_removed_member_gets_not_found_for_the_replay_and_the_read() {
    let f = Fixture::officialized().await;
    let request = f.request("prd").await;
    let receipt = f.generate(C, request.clone()).await.unwrap();
    let events = f.store.event_count();
    assert_eq!(f.read(C).await.drafts[0].generated_by, "yuna");
    f.member(C, MembershipAction::Remove).await;
    let events = events + 1;
    assert_eq!(f.store.event_count(), events);
    assert_eq!(f.generate(C, request).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.read_result(C).await, Err(WorkbenchError::NotFound));
    // Current members now read the removed member as a former member.
    let read = f.read(A).await;
    assert_eq!(read.drafts[0].generated_by, "a former member");
    assert!(!json(&read).contains("yuna"));
    assert_eq!(receipt.version, 1);
    assert_eq!(f.store.event_count(), events);
}

#[tokio::test]
async fn a_non_member_and_a_missing_topic_are_the_same_not_found() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let request = f.request("prd").await;
    let missing = GenerateArtifactRequest {
        topic_id: id(0xDEAD),
        ..request.clone()
    };
    let events = f.store.event_count();
    let non_member = f.generate(OUTSIDER, request.clone()).await;
    assert_eq!(non_member, Err(WorkbenchError::NotFound));
    assert_eq!(
        generate_artifact(&f.ports(), &human(OUTSIDER), missing.clone()).await,
        non_member
    );
    assert_eq!(
        generate_artifact(&f.ports(), &human(A), missing).await,
        non_member
    );
    assert_eq!(f.store.event_count(), events);
    assert_eq!(f.read_result(OUTSIDER).await, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.service().read_reflected(id(A), id(0xDEAD)).await,
        Err(WorkbenchError::NotFound)
    );
    // A replay of the member's own request by a non-member is the same error.
    let mut replay = request;
    replay.generated_version = 0;
    assert_eq!(
        f.generate(OUTSIDER, replay).await,
        Err(WorkbenchError::NotFound)
    );
}

/// Registers Only-me materials and claims citing them: a claim of B citing
/// B's unshared material and a claim of B citing a material B shared with A
/// only, both premises of the official wording.
async fn officialized_with_protected_inputs() -> (Fixture, [Uuid; 2]) {
    let f = Fixture::new().await;
    let hidden = f.register(B, "Private notes", "Only me").await;
    let shared = f.register(B, "Shared notes", "Only me").await;
    let service = SharingService::new(
        f.store.clone(),
        f.store.clone() as Arc<dyn AiSessionReadPort>,
        f.store.clone(),
    );
    let items = vec![ShareSelectionWire::Material {
        material_id: shared,
    }];
    let preview = service
        .preview(
            id(B),
            SharingPreviewRequestWire {
                topic_id: f.topic,
                items: items.clone(),
                recipients: vec![id(A)],
            },
        )
        .await
        .expect("share preview");
    handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: f.store.as_ref(),
            reads: f.store.clone(),
            sessions: f.store.clone(),
            content: f.store.clone(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(B),
        ShareItemsWire {
            command_id: f.command(),
            topic_id: f.topic,
            items,
            recipients: vec![id(A)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("partial share");
    let cite = |material_id| {
        vec![MaterialCitationWire {
            material_id,
            version: 1,
        }]
    };
    let private_claim = f
        .record_claim(
            B,
            "Backed by private notes",
            CONDITIONAL,
            Some("Needs a check"),
            cite(hidden),
        )
        .await;
    let shared_claim = f
        .record_claim(B, "Backed by shared notes", UNCERTAIN, None, cite(shared))
        .await;
    f.propose(vec![private_claim, shared_claim, f.p]).await;
    f.officialize(1).await;
    (f, [hidden, shared])
}

#[tokio::test]
async fn only_me_and_partially_shared_inputs_leave_no_trace() {
    let (f, [hidden, shared]) = officialized_with_protected_inputs().await;
    // zara may see the material B shared with her; the draft still must not.
    let receipt = f.generate_prd(A).await;
    assert_eq!(receipt.version, 1);
    let drafts = drafts_of(&f);
    let lineage_json = json(&drafts[0].lineage);
    let body = f.store.content(&drafts[0].body).unwrap();
    for protected in [hidden, shared] {
        assert!(!lineage_json.contains(&protected.to_string()));
        assert!(
            drafts[0]
                .lineage
                .iter()
                .all(|entry| entry.source_id != Some(protected)),
            "no lineage entry for a protected material"
        );
    }
    for title in ["Private notes", "Shared notes", "Body of Private notes"] {
        assert!(!body.contains(title), "{title}");
    }
    assert_eq!(
        drafts[0]
            .lineage
            .iter()
            .filter(|entry| entry.source == LineageSource::Evidence)
            .count(),
        1,
        "only the common-visible Pilot log is evidence"
    );
    // Related, unrelated, the registrant and the recipient read the same JSON.
    let reference = json(&normalized(f.read(OWNER).await));
    for viewer in [A, B, C] {
        assert_eq!(json(&normalized(f.read(viewer).await)), reference);
    }
    for text in [&reference, &body] {
        assert!(!text.contains("Private notes") && !text.contains("Shared notes"));
        assert!(!has_uuid(text));
    }
    // The same claims still read, with their evidence shown as Unconfirmed.
    assert!(body.contains("> Backed by private notes\n  - Evidence: Unconfirmed\n"));
    assert!(body.contains("> Backed by shared notes\n  - Evidence: Unconfirmed\n"));
}

#[tokio::test]
async fn a_draft_whose_stored_evidence_is_withdrawn_or_lost_is_unavailable_with_no_body() {
    for lose_access in [false, true] {
        let f = Fixture::officialized().await;
        f.generate_prd(A).await;
        let before = f.read(C).await;
        assert_eq!(before.drafts[0].standing, DraftStandingWire::Current);
        let action = if lose_access {
            WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: f.material,
                reason: "The file moved".into(),
            }
        } else {
            WorkbenchActionWire::WithdrawMaterial {
                material_id: f.material,
                reason: "Wrong file".into(),
            }
        };
        f.workbench(OWNER, action).await.unwrap();
        for viewer in [OWNER, A, C] {
            let read = f.read(viewer).await;
            let [draft] = read.drafts.as_slice() else {
                panic!("the draft stays listed")
            };
            assert_eq!(draft.standing, DraftStandingWire::SourceUnavailable);
            assert_eq!(draft.body, None);
            assert!(draft.sections.is_empty());
            let text = json(&read);
            assert!(!text.contains(P_TEXT) || read.official.is_some());
            assert!(!text.contains(MATERIAL_TITLE));
            assert!(!has_uuid(&text));
        }
        // Generating again leaves the unavailable one listed and adds a new
        // current one without the withdrawn evidence.
        f.generate_prd(B).await;
        let read = f.read(A).await;
        assert_eq!(read.drafts.len(), 2);
        assert_eq!(read.drafts[0].version, 2);
        assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
        assert!(!read.drafts[0]
            .body
            .as_deref()
            .unwrap()
            .contains(MATERIAL_TITLE));
        assert_eq!(
            read.drafts[1].standing,
            DraftStandingWire::SourceUnavailable
        );
    }
}

#[tokio::test]
async fn a_failed_stored_body_read_is_unavailable_and_never_returns_the_body() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let body_ref = drafts_of(&f)[0].body.clone();
    let gated = Arc::new(GatedContent {
        store: f.store.clone(),
        hidden: Mutex::new(BTreeSet::new()),
        failing: Mutex::new(BTreeSet::new()),
    });
    let service = ArtifactService::new(
        f.store.clone(),
        f.store.clone(),
        gated.clone(),
        f.clock.clone(),
    );
    let current = service.read_reflected(id(C), f.topic).await.unwrap().0;
    assert_eq!(current.drafts[0].standing, DraftStandingWire::Current);
    gated
        .hidden
        .lock()
        .insert((body_ref.content_id, body_ref.version));
    let (read, _) = service.read_reflected(id(C), f.topic).await.unwrap();
    assert_eq!(
        read.drafts[0].standing,
        DraftStandingWire::SourceUnavailable
    );
    assert_eq!(read.drafts[0].body, None);
    assert!(read.drafts[0].sections.is_empty());
    assert!(!has_uuid(&json(&read)));
    // The official summary is unaffected.
    assert_eq!(read.official, current.official);
}

#[tokio::test]
async fn changed_sources_keep_the_old_draft_and_mark_it_review_needed() {
    // An input claim's state changes.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let original = f.read(OWNER).await.drafts[0].clone();
    f.review(OWNER, f.q, IF_PREMISE).await;
    let read = f.read(C).await;
    assert_eq!(read.drafts.len(), 1);
    assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    assert_eq!(read.drafts[0].body, original.body, "the old text is kept");
    assert_eq!(read.drafts[0].sections, original.sections);
    // A new draft is current again, newest first; the old one still needs review.
    f.generate_prd(B).await;
    let read = f.read(C).await;
    assert_eq!(
        read.drafts
            .iter()
            .map(|d| (d.version, d.standing))
            .collect::<Vec<_>>(),
        [
            (2, DraftStandingWire::Current),
            (1, DraftStandingWire::ReviewNeeded)
        ]
    );
    assert_ne!(read.drafts[0].body, read.drafts[1].body);

    // A new public objection is a new open point.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.raise_objection(C, f.p).await;
    let read = f.read(A).await;
    assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    assert!(!json(&read).contains("Secret objection reason"));

    // A claim the draft does not use changes nothing.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.record_claim(
        C,
        "A side remark",
        "Verified fact",
        None,
        vec![MaterialCitationWire {
            material_id: f.material,
            version: 1,
        }],
    )
    .await;
    assert_eq!(
        f.read(A).await.drafts[0].standing,
        DraftStandingWire::Current
    );

    // A cited material revision.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.workbench(
        OWNER,
        WorkbenchActionWire::ReviseMaterial {
            material_id: f.material,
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
    .unwrap();
    assert_eq!(
        f.read(A).await.drafts[0].standing,
        DraftStandingWire::ReviewNeeded
    );

    // A new official record replaces the one the draft used.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.reofficialize().await;
    let read = f.read(B).await;
    assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    assert_eq!(read.official.as_ref().unwrap().official_version, 2);
    assert_eq!(
        read.official.as_ref().unwrap().wording,
        format!("{WORDING} v2")
    );
    assert_eq!(read.drafts[0].official_version, 1);
    assert_eq!(read.official_stream_version, 2);
    // A draft of the new record is current and the earlier one is kept.
    f.generate_prd(A).await;
    let read = f.read(B).await;
    assert_eq!(read.drafts.len(), 2);
    assert_eq!(read.drafts[0].official_version, 2);
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
}

#[tokio::test]
async fn the_read_takes_one_snapshot_and_one_access_recheck() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let recording = Arc::new(Recording::new(&f));
    let access = Arc::new(AccessCounter {
        store: f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    let service = ArtifactService::new(
        recording.clone(),
        access.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    service.read_reflected(id(C), f.topic).await.unwrap();
    assert_eq!(recording.snapshots(), 1);
    assert_eq!(access.calls.load(Ordering::SeqCst), 1);
    // A non-member is refused before any body or recheck.
    let before = access.calls.load(Ordering::SeqCst);
    assert_eq!(
        service.read_reflected(id(OUTSIDER), f.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(access.calls.load(Ordering::SeqCst), before);
}

#[tokio::test]
async fn another_topic_and_its_reads_stay_untouched() {
    let f = Fixture::officialized().await;
    let other = f.open("Other").await;
    let other_read = || async {
        f.service()
            .read_reflected(id(OWNER), other)
            .await
            .map(|(read, _)| normalized(read))
            .unwrap()
    };
    let before = other_read().await;
    let other_events: Vec<_> = f
        .store
        .events()
        .into_iter()
        .filter(|recorded| recorded.header.stream_id == other)
        .collect();
    assert!(before.drafts.is_empty() && before.official.is_none());
    f.generate_prd(A).await;
    assert_eq!(json(&other_read().await), json(&before));
    assert_eq!(
        f.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == other)
            .count(),
        other_events.len()
    );
    assert!(f.events_on(generated_artifact_stream_id(other)).is_empty());
    // The other topic has no official content, so it cannot generate.
    let request = GenerateArtifactRequest {
        topic_id: other,
        command_id: f.command(),
        kind: "prd".into(),
        topic_version: before.topic_version,
        official_version: 0,
        generated_version: 0,
    };
    assert_eq!(f.generate(OWNER, request).await, Err(invalid(NO_OFFICIAL)));
}

#[tokio::test]
async fn every_failed_commit_stage_leaves_no_body_event_or_receipt() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::officialized().await;
        let request = f.request("prd").await;
        let events = f.store.event_count();
        let recording = Recording::new(&f);
        let ports = ArtifactPorts {
            commit: &recording,
            reads: &recording,
            content: f.store.as_ref(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        };
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            generate_artifact(&ports, &human(A), request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        let attempted = recording.batch();
        assert_eq!(f.store.event_count(), events, "{stage:?}");
        assert!(f.draft_events().is_empty(), "{stage:?}");
        assert_eq!(
            f.store.content(&attempted.content_writes[0].reference),
            None,
            "{stage:?}: no body"
        );
        let read = f.read(OWNER).await;
        assert!(read.drafts.is_empty(), "{stage:?}");
        assert_eq!(read.generated_version, 0, "{stage:?}");
        // No receipt remained: the same request commits exactly once, and its
        // replay then returns that receipt.
        let committed = f.generate(A, request.clone()).await.unwrap();
        assert_eq!(committed.version, 1, "{stage:?}");
        assert_eq!(f.store.event_count(), events + 1, "{stage:?}");
        assert_eq!(
            f.generate(A, request).await.unwrap(),
            committed,
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), events + 1, "{stage:?}");
        assert_eq!(f.read(C).await.drafts.len(), 1, "{stage:?}");
    }
}

#[tokio::test]
async fn open_points_beyond_the_limit_are_an_omission_with_the_exact_count() {
    let f = Fixture::officialized().await;
    // 3 conditional claims and 1 dispute already; add 34 conditional claims.
    for index in 0..34 {
        f.record_claim(
            OWNER,
            &format!("Extra uncertainty {index}"),
            UNCERTAIN,
            None,
            Vec::new(),
        )
        .await;
    }
    f.generate_prd(A).await;
    let draft = drafts_of(&f).remove(0);
    let omitted: Vec<_> = draft
        .lineage
        .iter()
        .filter(|entry| entry.source == LineageSource::Omission)
        .collect();
    assert_eq!(omitted.len(), 1);
    // 3 + 34 conditional claims and the dispute are 38 points; 32 are listed.
    assert_eq!(
        omitted[0].state,
        Some(ideapot_application::LineageState::Omitted {
            kind: ideapot_application::OmissionKind::OpenPoints,
            count: 6,
        })
    );
    let listed = draft
        .lineage
        .iter()
        .filter(|entry| entry.section == DraftSection::OpenDissent)
        .count();
    assert_eq!(listed, 32 + 1);
    let body = f.store.content(&draft.body).unwrap();
    assert!(body.contains("- Partial perspectives omitted: open points (6 not listed).\n"));
    let wire = &f.read(C).await.drafts[0];
    assert_eq!(wire.standing, DraftStandingWire::Current);
    assert!(wire.sections[3]
        .lineage
        .iter()
        .any(|entry| entry.source == "Partial perspectives omitted"
            && entry.state.as_deref() == Some("Partial perspectives omitted: open points (6)")));
}

#[tokio::test]
async fn a_shortened_dependency_chain_marks_the_draft_review_needed() {
    // P -> Q -> X: X is a depth 2 dependency when the draft is generated.
    let f = Fixture::new().await;
    let x = f
        .record_claim(OWNER, "Shared dependency", IF_PREMISE, None, Vec::new())
        .await;
    f.relate(f.q, x, "Depends on").await;
    f.propose(vec![f.p]).await;
    f.officialize(1).await;
    f.generate_prd(A).await;
    let draft = drafts_of(&f).remove(0);
    let depths: Vec<u64> = draft
        .lineage
        .iter()
        .filter(|entry| entry.source == LineageSource::PremiseClaim)
        .filter_map(|entry| match entry.state {
            Some(ideapot_application::LineageState::Premise { depth, .. }) => Some(depth),
            _ => None,
        })
        .collect();
    assert_eq!(depths, [0, 1, 2]);
    let body = f.store.content(&draft.body).unwrap();
    assert!(body.contains("Dependency (depth 2)"));
    assert_eq!(
        f.read(B).await.drafts[0].standing,
        DraftStandingWire::Current
    );
    // P -> X shortens the same chain to depth 1 without adding or removing a claim.
    f.relate(f.p, x, "Depends on").await;
    let read = f.read(B).await;
    assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    assert_eq!(read.drafts[0].body.as_deref(), Some(body.as_str()));
}

#[tokio::test]
async fn a_truncated_premise_chain_is_named_without_a_count() {
    let f = Fixture::new().await;
    // A dependency chain deeper than the premise graph follows.
    let mut previous = f.q;
    for index in 0..10 {
        let next = f
            .record_claim(
                OWNER,
                &format!("Deeper dependency {index}"),
                IF_PREMISE,
                None,
                Vec::new(),
            )
            .await;
        f.relate(previous, next, "Depends on").await;
        previous = next;
    }
    f.propose(vec![f.p]).await;
    f.officialize(1).await;
    f.generate_prd(A).await;
    let draft = drafts_of(&f).remove(0);
    let omission = draft
        .lineage
        .iter()
        .find(|entry| entry.source == LineageSource::Omission)
        .expect("the chain was cut");
    assert_eq!(omission.section, DraftSection::PremisesAndEvidence);
    assert_eq!(
        omission.state,
        Some(ideapot_application::LineageState::Omitted {
            kind: ideapot_application::OmissionKind::PremiseChain,
            count: 0,
        })
    );
    let body = f.store.content(&draft.body).unwrap();
    assert!(body.contains("- Partial perspectives omitted: premise chain (count not known).\n"));
    assert_eq!(
        f.read(B).await.drafts[0].standing,
        DraftStandingWire::Current
    );
}

#[tokio::test]
async fn open_objections_are_listed_by_status_and_handle_only() {
    let f = Fixture::officialized().await;
    f.raise_objection(C, f.q).await;
    f.raise_objection(B, f.p).await;
    f.generate_prd(A).await;
    let draft = drafts_of(&f).remove(0);
    let objections: Vec<_> = draft
        .lineage
        .iter()
        .filter(|entry| entry.source == LineageSource::Objection)
        .collect();
    assert_eq!(objections.len(), 2);
    assert_eq!(objections[0].related_id, Some(f.p));
    assert_eq!(objections[1].related_id, Some(f.q));
    let body = f.store.content(&draft.body).unwrap();
    assert!(body.contains(
        "- Objection [Under review] to the claim:\n  > Most decisions are written down\n"
    ));
    assert!(!body.contains("Secret objection reason"));
    for handle in ["yuna", "mina"] {
        assert!(!body.contains(handle));
    }
    let read = f.read(OWNER).await;
    let members: Vec<_> = read.drafts[0].sections[3]
        .lineage
        .iter()
        .filter(|entry| entry.source == "Objection")
        .map(|entry| entry.member.clone().unwrap())
        .collect();
    assert_eq!(members, ["mina", "yuna"]);
    assert!(!json(&read).contains("Secret objection reason"));
}

// ── Entry 2: recorded changes that reach a draft's parts ───────────────────

const INVARIANT_ONE: &str = "Keep a rollback path";
const INVARIANT_TWO: &str = "Spend at most the pilot budget";

impl Fixture {
    async fn propose_invariant(&self, statement: &str) -> Uuid {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ProposeInvariant {
                statement: statement.into(),
                source: "Safety review".into(),
                applicability: "Every pilot run".into(),
            },
        )
        .await
        .expect("invariant")
        .target_id
    }

    async fn revise_invariant(&self, invariant: Uuid, version: u64, statement: &str) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviseInvariant {
                invariant_id: invariant,
                version,
                statement: statement.into(),
                source: "Safety review".into(),
                applicability: "Every pilot run".into(),
                reason: "The review changed".into(),
            },
        )
        .await
        .expect("revision");
    }

    fn impact_service(&self) -> ideapot_application::ImpactReviewService {
        ideapot_application::ImpactReviewService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn impact_read(&self, viewer: u128) -> ideapot_wire::ImpactReviewWire {
        self.impact_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .expect("impact read")
            .0
    }
}

#[tokio::test]
async fn a_revised_invariant_a_draft_listed_reaches_only_its_part_on_both_screens() {
    let f = Fixture::officialized().await;
    let first = f.propose_invariant(INVARIANT_ONE).await;
    f.propose_invariant(INVARIANT_TWO).await;
    f.generate_prd(A).await;
    let draft = drafts_of(&f).remove(0);
    let body = f.store.content(&draft.body).unwrap();
    assert!(body.contains(&format!(
        "- Invariant 1 (version 1):\n  > {INVARIANT_ONE}\n- Invariant 2 (version 1):\n  > {INVARIANT_TWO}\n"
    )));
    assert_eq!(
        draft
            .lineage
            .iter()
            .filter(|entry| entry.source == LineageSource::Invariant)
            .map(|entry| (entry.section, entry.version))
            .collect::<Vec<_>>(),
        [
            (DraftSection::PremisesAndEvidence, Some(1)),
            (DraftSection::PremisesAndEvidence, Some(1))
        ]
    );
    assert!(draft
        .lineage
        .iter()
        .any(|entry| entry.source == LineageSource::ImpactBasis));
    let read = f.read(OWNER).await;
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
    assert!(read.drafts[0].impacts.is_empty());
    assert!(!json(&read).contains("impacts"), "an empty list is omitted");

    let events = f.store.event_count();
    f.revise_invariant(first, 1, "Keep a tested rollback path")
        .await;
    let events_after_revision = f.store.event_count();
    let mut reads = Vec::new();
    for viewer in [OWNER, A, B, C] {
        reads.push(f.read(viewer).await);
        assert_eq!(
            f.store.event_count(),
            events_after_revision,
            "reads write nothing"
        );
    }
    for read in &reads {
        assert_eq!(read.drafts, reads[0].drafts, "every member reads the same");
    }
    let draft_wire = &reads[0].drafts[0];
    assert_eq!(draft_wire.standing, DraftStandingWire::ReviewNeeded);
    let [impact] = draft_wire.impacts.as_slice() else {
        panic!("one recorded change: {:?}", draft_wire.impacts)
    };
    assert_eq!(impact.draft_version, 1);
    assert_eq!(impact.official_version, 1);
    assert_eq!(impact.part.as_deref(), Some("Premises and evidence"));
    assert_eq!(impact.cause, "Invariant 1 was revised: version 1 → 2.");
    assert_eq!(
        impact.generated_topic_version,
        draft.generated_topic_version
    );
    assert_eq!(impact.current_topic_version, reads[0].topic_version);
    assert!(impact.change_topic_version.is_some());
    assert!(!has_uuid(&json(&reads[0])), "no identifier on the wire");
    assert!(events < events_after_revision);

    // S-09 lists the same cause and part on the row the S-10 link names.
    let impact_read = f.impact_read(C).await;
    let row = impact_read
        .changes
        .iter()
        .find(|change| Some(change.topic_version) == impact.change_topic_version)
        .expect("the recorded change row");
    assert_eq!(row.generated_drafts, std::slice::from_ref(impact));
    assert!(row.artifacts.is_empty(), "no import link is invented");
    for other in impact_read
        .changes
        .iter()
        .filter(|change| change.topic_version != row.topic_version)
    {
        assert!(other.generated_drafts.is_empty());
    }
}

#[tokio::test]
async fn changes_before_generation_and_unrelated_invariants_name_no_part() {
    let f = Fixture::officialized().await;
    let early = f.propose_invariant(INVARIANT_ONE).await;
    // Revised before the draft: its first version is already the revised one.
    f.revise_invariant(early, 1, "Keep a tested rollback path")
        .await;
    f.generate_prd(A).await;
    let draft = drafts_of(&f).remove(0);
    assert!(draft
        .lineage
        .iter()
        .any(|entry| entry.source == LineageSource::Invariant && entry.version == Some(2)));
    let read = f.read(B).await;
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
    assert!(
        read.drafts[0].impacts.is_empty(),
        "a change before the draft is not an impact"
    );

    // An invariant proposed and revised after the draft was never listed in
    // it: no part is named. The reconsideration the revision joins reaches
    // the draft's official record, so the draft shows it undetermined.
    let late = f.propose_invariant(INVARIANT_TWO).await;
    f.revise_invariant(late, 1, "Spend at most half the pilot budget")
        .await;
    let read = f.read(OWNER).await;
    let draft_wire = &read.drafts[0];
    assert_eq!(draft_wire.standing, DraftStandingWire::ReviewNeeded);
    assert!(
        draft_wire
            .impacts
            .iter()
            .all(|impact| impact.part.is_none() && impact.reconsideration.is_some()),
        "{:?}",
        draft_wire.impacts
    );
    assert_eq!(draft_wire.impacts.len(), 1);
    let impact_read = f.impact_read(OWNER).await;
    let rows: Vec<_> = impact_read
        .changes
        .iter()
        .filter(|change| !change.generated_drafts.is_empty())
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].generated_drafts[0].part, None);

    // A draft generated afterwards is judged only against what came later.
    f.generate_prd(B).await;
    let read = f.read(OWNER).await;
    assert_eq!(read.drafts.len(), 2);
    assert!(read.drafts[0].impacts.is_empty());
    assert_eq!(
        read.drafts[1].impacts.len(),
        1,
        "the earlier draft keeps its fact"
    );
}

#[tokio::test]
async fn an_unavailable_draft_and_a_non_member_see_no_impact() {
    let f = Fixture::officialized().await;
    let invariant = f.propose_invariant(INVARIANT_ONE).await;
    f.generate_prd(A).await;
    f.revise_invariant(invariant, 1, "Keep a tested rollback path")
        .await;
    assert_eq!(f.read(OWNER).await.drafts[0].impacts.len(), 1);
    // The evidence the draft used is withdrawn: the draft is blocked and
    // the protected impact vanishes from both screens.
    f.workbench(
        OWNER,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: f.material,
            reason: "Wrong file".into(),
        },
    )
    .await
    .unwrap();
    for viewer in [OWNER, C] {
        let read = f.read(viewer).await;
        assert_eq!(
            read.drafts[0].standing,
            DraftStandingWire::SourceUnavailable
        );
        assert!(read.drafts[0].impacts.is_empty());
        assert!(!json(&read).contains("Invariant 1 was revised"));
        let impact_read = f.impact_read(viewer).await;
        assert!(impact_read
            .changes
            .iter()
            .all(|change| change.generated_drafts.is_empty()));
        assert!(!json(&impact_read).contains("generated_drafts"));
    }
    // A non-member gets the same not found on both reads.
    assert_eq!(
        f.read_result(OUTSIDER).await.unwrap_err(),
        WorkbenchError::NotFound
    );
    assert_eq!(
        f.impact_service()
            .read_reflected(id(OUTSIDER), f.topic)
            .await
            .unwrap_err(),
        WorkbenchError::NotFound
    );
}

#[tokio::test]
async fn a_failure_judging_impacts_hides_them_without_failing_the_listing() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    // An invariant the draft never listed, proposed and revised inside the
    // open reconsideration: its cause sentence needs the revised statement.
    let late = f.propose_invariant(INVARIANT_TWO).await;
    f.revise_invariant(late, 1, "Spend at most half the pilot budget")
        .await;
    let revised = f
        .store
        .events()
        .into_iter()
        .rev()
        .find_map(|recorded| match recorded.event {
            DomainEvent::TopicInvariantRevised(event) => Some(event.statement),
            _ => None,
        })
        .expect("the revision");
    let gated = Arc::new(GatedContent {
        store: f.store.clone(),
        hidden: Mutex::new(BTreeSet::new()),
        failing: Mutex::new(BTreeSet::new()),
    });
    let service = ArtifactService::new(
        f.store.clone(),
        f.store.clone(),
        gated.clone(),
        f.clock.clone(),
    );
    let (healthy, _) = service.read_reflected(id(C), f.topic).await.unwrap();
    assert_eq!(healthy.drafts[0].impacts.len(), 1);
    gated
        .failing
        .lock()
        .insert((revised.content_id, revised.version));
    let (read, _) = service
        .read_reflected(id(C), f.topic)
        .await
        .expect("the listing survives");
    assert_eq!(read.drafts.len(), 1);
    assert!(read.drafts[0].impacts.is_empty());
    assert!(
        read.drafts[0].impacts_unavailable,
        "a failed assessment is not 'no impacts'"
    );
    assert!(!healthy.drafts[0].impacts_unavailable);
    // The assessment failing leaves the lineage judgement: the parts the
    // recorded inputs name stay listed and the scope is undetermined, so the
    // screen never says that nothing is left to update.
    let pending = read.drafts[0].pending.as_ref().expect("pending");
    assert!(pending.undetermined);
    assert!(!pending.parts.is_empty());
    assert!(!json(&healthy).contains("impacts_unavailable"));
    assert_eq!(read.drafts[0].body, healthy.drafts[0].body);
    assert_eq!(read.drafts[0].standing, healthy.drafts[0].standing);
    assert_eq!(read.official, healthy.official);
}

#[tokio::test]
async fn invariants_and_citations_beyond_their_limits_are_exact_omissions_within_the_lineage_cap() {
    use ideapot_application::{LineageState, OmissionKind, RecordClientOpinionRequest};
    use ideapot_wire::ClientStatementCitationWire;
    let f = Fixture::officialized().await;
    for index in 0..17 {
        f.propose_invariant(&format!("Invariant text {index}"))
            .await;
    }
    // Thirty-three client statements, cited by five claims (at most eight each).
    for index in 0..33 {
        let ports = TopicCommandPorts {
            commit: f.store.as_ref(),
            reads: f.store.as_ref(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        };
        ideapot_application::record_client_opinion(
            &ports,
            &human(OWNER),
            RecordClientOpinionRequest {
                topic_id: f.topic,
                command_id: f.command(),
                quote: format!("Client said {index}"),
                speaker: "Client lead".into(),
                channel: ideapot_application::ClientChannel::Meeting,
                source_time_micros: 1_699_833_600_000_000,
                changes: Vec::new(),
            },
        )
        .await
        .expect("statement");
    }
    let cite = |from: u64, to: u64| -> Vec<ClientStatementCitationWire> {
        (from..=to)
            .map(|statement| ClientStatementCitationWire {
                statement,
                version: 1,
            })
            .collect()
    };
    for (claim, from, to, state, condition) in [
        (f.p, 1, 8, CONDITIONAL, Some(P_CONDITION)),
        (f.q, 9, 16, UNCERTAIN, None),
        (f.u, 17, 24, IF_PREMISE, None),
    ] {
        let (version, evidence) = f.claim_facts(claim);
        f.workbench(
            OWNER,
            WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version,
                condition: condition.map(Into::into),
                state: state.into(),
                evidence,
                result: "Cited the client".into(),
                interprets: Some(cite(from, to)),
            },
        )
        .await
        .expect("cite");
    }
    for (body, from, to) in [("Extra claim R", 25, 32), ("Extra claim S", 33, 33)] {
        f.workbench(
            OWNER,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                interprets: cite(from, to),
            },
        )
        .await
        .expect("claim");
    }
    f.generate_prd(A).await;
    let draft = drafts_of(&f).remove(0);
    let kept_invariants = draft
        .lineage
        .iter()
        .filter(|entry| entry.source == LineageSource::Invariant)
        .count();
    assert_eq!(kept_invariants, 16);
    let omitted = |wanted: OmissionKind| {
        draft
            .lineage
            .iter()
            .filter_map(|entry| match entry.state {
                Some(LineageState::Omitted { kind, count }) if kind == wanted => Some(count),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        omitted(OmissionKind::Invariants),
        [1],
        "17 invariants, 16 kept"
    );
    let kept = draft
        .lineage
        .iter()
        .filter(|entry| entry.source == LineageSource::ClientCitation)
        .count();
    assert_eq!(kept, 32);
    let cut = omitted(OmissionKind::Citations);
    assert_eq!(cut.len(), 1);
    assert!(cut[0] >= 1, "{cut:?}");
    assert!(draft.lineage.len() <= ideapot_application::MAX_LINEAGE_ENTRIES);
    // The body and the wire list the same 16 invariants by number.
    let body = f.store.content(&draft.body).unwrap();
    assert!(body.contains("- Invariant 16 (version 1):"));
    assert!(!body.contains("- Invariant 17 (version 1):"));
    assert!(body.contains("Partial perspectives omitted: invariants (1 not listed)."));
    assert!(body.contains(&format!(
        "Partial perspectives omitted: client statement citations ({} not listed).",
        cut[0]
    )));
}

// ---- Entry 3: partial update and the official-artifact mark ----

const NOTHING_TO_UPDATE: MessageCodeWire = MessageCodeWire::DraftUpToDate {
    kind: DraftKindWire::Prd,
};
const SOURCE_UNAVAILABLE: MessageCodeWire = MessageCodeWire::DraftSourceUnavailable;
const REVIEW_NEEDED: MessageCodeWire = MessageCodeWire::ReviewNeededBeforeMark;
const NOT_RELATED: MessageCodeWire = MessageCodeWire::ArtifactNotRelated;
const ALREADY_MARKED: MessageCodeWire = MessageCodeWire::ArtifactAlreadyMarked;

impl Fixture {
    /// The generated stream folded by the domain, as a replay would.
    fn folded(&self) -> ideapot_application::GeneratedArtifactState {
        let mut state = ideapot_application::GeneratedArtifactState::default();
        for recorded in self.draft_events() {
            let DomainEvent::GeneratedArtifact(event) = recorded.event else {
                panic!("a generated stream holds generated events")
            };
            ideapot_domain::artifact::generated::evolve(
                &mut state,
                recorded.header.event_id,
                &event,
            )
            .expect("the stream folds");
        }
        state
    }

    /// The text of draft `version`.
    fn body_of(&self, version: u64) -> String {
        let state = self.folded();
        let record = state
            .draft(ideapot_application::GeneratedArtifactKind::Prd, version)
            .expect("the draft exists");
        self.store.content(&record.generated.body).expect("a body")
    }

    /// The text of draft `version` of `kind`.
    fn body_of_kind(
        &self,
        kind: ideapot_application::GeneratedArtifactKind,
        version: u64,
    ) -> String {
        let state = self.folded();
        let record = state.draft(kind, version).expect("the draft exists");
        self.store.content(&record.generated.body).expect("a body")
    }

    async fn update_request(&self) -> UpdateArtifactRequest {
        self.update_request_of("PRD").await
    }

    /// The update request of a member who just read the newest draft of the
    /// kind the label names.
    async fn update_request_of(&self, label: &str) -> UpdateArtifactRequest {
        let read = self.read(OWNER).await;
        UpdateArtifactRequest {
            topic_id: self.topic,
            command_id: self.command(),
            kind: ideapot_wire::artifact::artifact_kind_value(label)
                .expect("a kind label")
                .into(),
            base_version: newest_of(&read, label),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }
    }

    async fn update(
        &self,
        who: u128,
        request: UpdateArtifactRequest,
    ) -> Result<ideapot_application::UpdateArtifactReceipt, WorkbenchError> {
        update_artifact(&self.ports(), &human(who), request).await
    }

    async fn update_as(
        &self,
        who: u128,
    ) -> Result<ideapot_application::UpdateArtifactReceipt, WorkbenchError> {
        let request = self.update_request().await;
        self.update(who, request).await
    }

    async fn update_kind(
        &self,
        who: u128,
        label: &str,
    ) -> Result<ideapot_application::UpdateArtifactReceipt, WorkbenchError> {
        let request = self.update_request_of(label).await;
        self.update(who, request).await
    }

    async fn mark_request(&self) -> MarkArtifactRequest {
        self.mark_request_of("PRD").await
    }

    async fn mark_request_of(&self, label: &str) -> MarkArtifactRequest {
        let read = self.read(OWNER).await;
        MarkArtifactRequest {
            topic_id: self.topic,
            command_id: self.command(),
            kind: ideapot_wire::artifact::artifact_kind_value(label)
                .expect("a kind label")
                .into(),
            version: newest_of(&read, label),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }
    }

    async fn mark(
        &self,
        who: u128,
        request: MarkArtifactRequest,
    ) -> Result<ideapot_application::MarkArtifactReceipt, WorkbenchError> {
        mark_artifact_official(&self.ports(), &human(who), request).await
    }

    async fn mark_as(
        &self,
        who: u128,
    ) -> Result<ideapot_application::MarkArtifactReceipt, WorkbenchError> {
        let request = self.mark_request().await;
        self.mark(who, request).await
    }

    async fn mark_kind(
        &self,
        who: u128,
        label: &str,
    ) -> Result<ideapot_application::MarkArtifactReceipt, WorkbenchError> {
        let request = self.mark_request_of(label).await;
        self.mark(who, request).await
    }

    async fn review_with_evidence(&self, claim: Uuid, evidence: Vec<MaterialCitationWire>) {
        let (version, _) = self.claim_facts(claim);
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version,
                condition: None,
                state: CONDITIONAL.into(),
                evidence,
                result: "Checked again".into(),
                interprets: None,
            },
        )
        .await
        .expect("review");
    }
}

/// The section texts of a PRD body, by splitting at the template headings.
/// The number of the newest draft of the kind `label` names in `read`.
fn newest_of(read: &ArtifactsWire, label: &str) -> u64 {
    read.drafts
        .iter()
        .find(|draft| draft.kind == label && !draft.superseded)
        .map_or(0, |draft| draft.version)
}

fn section_texts(body: &str) -> Vec<String> {
    let rest = body.strip_prefix(HEADER).expect("the fixed preamble");
    let mut sections: Vec<String> = Vec::new();
    for line in rest.split_inclusive('\n') {
        if line.starts_with("## ") {
            sections.push(String::new());
        }
        sections
            .last_mut()
            .expect("starts with a heading")
            .push_str(line);
    }
    assert_eq!(sections.len(), 5);
    sections
}

#[tokio::test]
async fn an_update_renders_only_the_reached_part_and_keeps_every_other_byte() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let first = f.body_of(1);
    // A new public objection reaches only the open points.
    f.raise_objection(C, f.p).await;
    let before = f.read(OWNER).await;
    assert_eq!(before.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    let pending = before.drafts[0].pending.as_ref().expect("pending");
    assert_eq!(
        pending
            .parts
            .iter()
            .map(|part| part.heading.as_str())
            .collect::<Vec<_>>(),
        ["Open dissent and unresolved points"]
    );
    assert!(!pending.undetermined);
    let events = f.store.event_count();
    // Any current member updates, related or not.
    let receipt = f.update_as(C).await.expect("update");
    assert_eq!(receipt.version, 2);
    assert_eq!(f.store.event_count(), events + 1, "one event");
    assert_eq!(f.body_of(1), first, "the earlier text is kept");
    let second = f.body_of(2);
    let (old, new) = (section_texts(&first), section_texts(&second));
    assert_eq!(new[..3], old[..3], "unreached parts keep their bytes");
    assert_eq!(new[4], old[4]);
    assert_ne!(new[3], old[3]);
    assert!(new[3].contains("- Objection [Under review] to the claim:\n  > Most decisions"));
    // The ledger holds the update as one event with its own basis per part.
    let state = f.folded();
    assert_eq!((state.version, state.drafts.len()), (2, 2));
    let newest = state
        .latest(ideapot_application::GeneratedArtifactKind::Prd)
        .unwrap();
    assert_eq!(newest.base_version(), Some(1));
    assert_eq!(newest.rendered_sections(), vec![DraftSection::OpenDissent]);
    assert_eq!(newest.generated.generated_by, id(C));
    for part in &newest.parts {
        let expected = if part.section == DraftSection::OpenDissent {
            2
        } else {
            1
        };
        assert_eq!(part.basis.rendered_version, expected, "{:?}", part.section);
    }
    let ideapot_application::DraftOrigin::Regenerated { causes, .. } = &newest.origin else {
        panic!("a regeneration")
    };
    assert_eq!(
        causes.iter().map(|cause| cause.section).collect::<Vec<_>>(),
        [DraftSection::OpenDissent]
    );
    // The read: the new draft is current, the base superseded with its text.
    for viewer in [OWNER, A, B, C] {
        let read = f.read(viewer).await;
        let [newest, base] = read.drafts.as_slice() else {
            panic!("two drafts")
        };
        assert_eq!(newest.standing, DraftStandingWire::Current, "{viewer}");
        assert!(newest.pending.is_none());
        assert!(!newest.superseded && base.superseded);
        assert_eq!(newest.status, ArtifactStatusWire::Draft);
        assert_eq!(newest.generated_by, "yuna");
        assert_eq!(base.body.as_deref(), Some(first.as_str()));
        let update = newest.update.as_ref().expect("the comparison");
        assert_eq!((update.base_version, update.diff_hidden), (1, false));
        assert!(base.update.is_none());
        let regenerated: Vec<_> = update
            .parts
            .iter()
            .map(|part| (part.heading.as_str(), part.regenerated, part.changed))
            .collect();
        assert_eq!(
            regenerated,
            [
                ("Official decision", false, false),
                ("Conditions and uncertainty", false, false),
                ("Premises and evidence", false, false),
                ("Open dissent and unresolved points", true, true),
                ("Unconfirmed", false, false),
            ]
        );
        let part = &update.parts[3];
        assert_eq!(part.before.as_deref(), Some(old[3].as_str()));
        assert_eq!(part.after.as_deref(), Some(new[3].as_str()));
        assert_eq!(part.causes.len(), 1);
        assert!(update.parts[0].before.is_none() && update.parts[0].causes.is_empty());
        // Each part says which draft rendered it and from what.
        assert_eq!(
            newest
                .sections
                .iter()
                .map(|s| s.basis.rendered_version)
                .collect::<Vec<_>>(),
            [1, 1, 1, 2, 1]
        );
        let text = json(&read);
        assert!(!has_uuid(&text), "no identifier on the wire");
        assert!(!text.contains("Secret objection reason"));
    }
    // Nothing is left to update.
    let events = f.store.event_count();
    assert_eq!(f.update_as(A).await, Err(invalid(NOTHING_TO_UPDATE)));
    assert_eq!(f.store.event_count(), events);
}

#[tokio::test]
async fn an_update_reaches_every_part_a_changed_source_is_consumed_by_and_no_other() {
    // A new cited material and a review of the claim that cites it: the claim
    // is a premise, a condition and an open point, so three parts are
    // reached; the official decision and the template-only part are not.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let first = f.body_of(1);
    let late = f.register(OWNER, "Late notes", "Topic members").await;
    f.review_with_evidence(
        f.p,
        vec![
            MaterialCitationWire {
                material_id: f.material,
                version: 1,
            },
            MaterialCitationWire {
                material_id: late,
                version: 1,
            },
        ],
    )
    .await;
    let pending = f.read(A).await.drafts[0].pending.clone().expect("pending");
    assert_eq!(
        pending
            .parts
            .iter()
            .map(|part| part.heading.as_str())
            .collect::<Vec<_>>(),
        [
            "Conditions and uncertainty",
            "Premises and evidence",
            "Open dissent and unresolved points"
        ]
    );
    assert!(pending.parts.iter().all(|part| !part.causes.is_empty()));
    f.update_as(B).await.expect("update");
    let (old, new) = (section_texts(&first), section_texts(&f.body_of(2)));
    assert_eq!(new[0], old[0], "the official decision is untouched");
    assert_eq!(new[4], old[4]);
    assert!(new[2].contains("Evidence: Late notes (version 1)"));
    assert!(!old[2].contains("Late notes"));
    let state = f.folded();
    let newest = state
        .latest(ideapot_application::GeneratedArtifactKind::Prd)
        .unwrap();
    // The new source was not in the earlier lineage and is now.
    assert!(newest
        .part(DraftSection::PremisesAndEvidence)
        .unwrap()
        .lineage
        .iter()
        .any(|entry| entry.source == LineageSource::Evidence && entry.source_id == Some(late)));
    assert_eq!(
        newest.part(DraftSection::OfficialDecision),
        state.drafts[0].part(DraftSection::OfficialDecision)
    );
    assert_eq!(
        f.read(C).await.drafts[0].standing,
        DraftStandingWire::Current
    );
}

#[tokio::test]
async fn an_input_no_part_consumes_is_no_update_and_a_stale_view_conflicts() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    // A claim the draft does not use.
    f.record_claim(
        C,
        "A side remark",
        "Verified fact",
        None,
        vec![MaterialCitationWire {
            material_id: f.material,
            version: 1,
        }],
    )
    .await;
    let events = f.store.event_count();
    assert_eq!(f.update_as(A).await, Err(invalid(NOTHING_TO_UPDATE)));
    assert_eq!(f.store.event_count(), events);
    assert!(f.read(A).await.drafts[0].pending.is_none());
    // Stale expected versions and a stale base are conflicts with no write.
    f.raise_objection(C, f.p).await;
    let request = f.update_request().await;
    // Each stale expected version is exactly a conflict; a base that is not
    // the newest draft the member read is a conflict when older and an
    // unknown version when ahead.
    for change in [
        |r: &mut UpdateArtifactRequest| r.topic_version += 1,
        |r: &mut UpdateArtifactRequest| r.topic_version -= 1,
        |r: &mut UpdateArtifactRequest| r.official_version += 1,
        |r: &mut UpdateArtifactRequest| r.generated_version += 1,
    ] {
        let mut stale = request.clone();
        stale.command_id = f.command();
        change(&mut stale);
        let events = f.store.event_count();
        assert_eq!(f.update(A, stale).await, Err(WorkbenchError::Conflict));
        assert_eq!(f.store.event_count(), events);
    }
    let mut ahead = request.clone();
    ahead.command_id = f.command();
    ahead.base_version += 1;
    assert_eq!(
        f.update(A, ahead).await,
        Err(invalid(MessageCodeWire::ArtifactVersionMissing))
    );
    let mut base_ahead = request.clone();
    base_ahead.command_id = f.command();
    base_ahead.base_version = 7;
    assert_eq!(
        f.update(A, base_ahead).await,
        Err(invalid(MessageCodeWire::ArtifactVersionMissing))
    );
    // After an update the earlier view is stale, and the old base conflicts.
    f.update(A, request.clone()).await.expect("update");
    let mut again = request;
    again.command_id = f.command();
    assert_eq!(f.update(B, again).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.draft_events().len(), 2);
}

#[tokio::test]
async fn a_reformulated_official_record_renders_its_parts_and_keeps_the_rest_with_their_own_basis()
{
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.reofficialize().await;
    let read = f.read(B).await;
    assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    let parts: Vec<_> = read.drafts[0]
        .pending
        .as_ref()
        .expect("pending")
        .parts
        .iter()
        .map(|part| part.heading.clone())
        .collect();
    assert!(parts.contains(&"Official decision".to_owned()), "{parts:?}");
    f.update_as(B).await.expect("update");
    let second = f.body_of(2);
    assert!(second.contains(&format!("> {WORDING} v2\n")));
    let read = f.read(OWNER).await;
    let newest = &read.drafts[0];
    assert_eq!(newest.standing, DraftStandingWire::Current);
    assert_eq!(newest.official_version, 2, "the official part's basis");
    assert!(newest.pending.is_none());
    // A part nothing reached keeps the earlier official basis: the whole
    // draft is not one single basis.
    let bases: Vec<_> = newest
        .sections
        .iter()
        .map(|s| (s.basis.rendered_version, s.basis.official_version))
        .collect();
    assert_eq!(bases[0], (2, 2));
    assert!(
        bases.iter().any(|basis| basis.0 == 1 && basis.1 == 1),
        "an untouched part keeps draft 1's basis: {bases:?}"
    );
}

#[tokio::test]
async fn a_source_that_can_no_longer_be_shown_blocks_every_update_and_leaves_nothing() {
    for lose_access in [false, true] {
        let f = Fixture::officialized().await;
        f.generate_prd(A).await;
        f.raise_objection(C, f.p).await;
        let action = if lose_access {
            WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: f.material,
                reason: "The file moved".into(),
            }
        } else {
            WorkbenchActionWire::WithdrawMaterial {
                material_id: f.material,
                reason: "Wrong file".into(),
            }
        };
        f.workbench(OWNER, action).await.unwrap();
        let events = f.store.event_count();
        assert_eq!(f.update_as(A).await, Err(invalid(SOURCE_UNAVAILABLE)));
        assert_eq!(f.mark_as(A).await, Err(invalid(SOURCE_UNAVAILABLE)));
        assert_eq!(f.store.event_count(), events);
        assert_eq!(f.draft_events().len(), 1);
        let read = f.read(C).await;
        assert_eq!(
            read.drafts[0].standing,
            DraftStandingWire::SourceUnavailable
        );
        assert!(read.drafts[0].pending.is_none() && read.drafts[0].update.is_none());
        assert!(!has_uuid(&json(&read)));
    }
    // A stored body that cannot be read blocks the same way.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.raise_objection(C, f.p).await;
    let body = drafts_of(&f)[0].body.clone();
    let gated = Arc::new(GatedContent {
        store: f.store.clone(),
        hidden: Mutex::new(BTreeSet::from([(body.content_id, body.version)])),
        failing: Mutex::new(BTreeSet::new()),
    });
    let ports = ArtifactPorts {
        commit: f.store.as_ref(),
        reads: f.store.as_ref(),
        content: gated.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let request = f.update_request().await;
    assert_eq!(
        update_artifact(&ports, &human(A), request).await,
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    assert_eq!(f.draft_events().len(), 1);
}

#[tokio::test]
async fn a_body_a_part_reads_that_is_missing_blocks_the_update_without_writing() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.raise_objection(C, f.p).await;
    // The objected claim's body is read by the open points part only.
    let claim_body = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::ClaimRecorded(event) if event.claim_id == f.p => Some(event.body),
            _ => None,
        })
        .expect("claim body");
    let gated = Arc::new(GatedContent {
        store: f.store.clone(),
        hidden: Mutex::new(BTreeSet::from([(
            claim_body.content_id,
            claim_body.version,
        )])),
        failing: Mutex::new(BTreeSet::new()),
    });
    let ports = ArtifactPorts {
        commit: f.store.as_ref(),
        reads: f.store.as_ref(),
        content: gated.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let events = f.store.event_count();
    let request = f.update_request().await;
    assert_eq!(
        update_artifact(&ports, &human(A), request.clone()).await,
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    assert_eq!(f.store.event_count(), events);
    // Reading works again: the same request then commits once.
    assert_eq!(f.update(A, request).await.unwrap().version, 2);
}

#[tokio::test]
async fn a_replay_follows_the_current_permission_and_a_different_request_conflicts() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.raise_objection(C, f.p).await;
    let request = f.update_request().await;
    let first = f.update(C, request.clone()).await.unwrap();
    let events = f.store.event_count();
    // More changes afterwards: the replay still returns the receipt.
    f.review(OWNER, f.q, IF_PREMISE).await;
    let after_change = f.store.event_count();
    assert_eq!(f.update(C, request.clone()).await.unwrap(), first);
    assert_eq!(f.store.event_count(), after_change);
    assert!(after_change > events);
    assert_eq!(f.draft_events().len(), 2);
    for change in [
        |r: &mut UpdateArtifactRequest| r.base_version += 1,
        |r: &mut UpdateArtifactRequest| r.topic_version += 1,
        |r: &mut UpdateArtifactRequest| r.official_version += 1,
        |r: &mut UpdateArtifactRequest| r.generated_version += 1,
    ] {
        let mut other = request.clone();
        change(&mut other);
        assert_eq!(f.update(C, other).await, Err(WorkbenchError::Conflict));
    }
    assert_eq!(f.draft_events().len(), 2);
    // A non-member and a removed member get the same not found, replay or not.
    assert_eq!(
        f.update(OUTSIDER, request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    f.member(C, MembershipAction::Remove).await;
    let removed = f.store.event_count();
    assert_eq!(f.update(C, request).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), removed);
    let mut missing = f.update_request().await;
    missing.topic_id = id(0xDEAD);
    assert_eq!(f.update(A, missing).await, Err(WorkbenchError::NotFound));
    // The raw principal is checked before anything is read.
    let recording = Recording::new(&f);
    let ports = ArtifactPorts {
        commit: &recording,
        reads: &recording,
        content: f.store.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let request = f.update_request().await;
    assert_eq!(
        update_artifact(&ports, &principal(A, ActorKind::Agent), request).await,
        Err(invalid(MessageCodeWire::PersonRequired))
    );
    assert_eq!(recording.calls(), 0);
}

#[tokio::test]
async fn every_failed_update_stage_leaves_no_body_event_or_receipt() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::officialized().await;
        f.generate_prd(A).await;
        f.raise_objection(C, f.p).await;
        let request = f.update_request().await;
        let events = f.store.event_count();
        let recording = Recording::new(&f);
        let ports = ArtifactPorts {
            commit: &recording,
            reads: &recording,
            content: f.store.as_ref(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        };
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            update_artifact(&ports, &human(A), request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        let attempted = recording.batch();
        assert_eq!(f.store.event_count(), events, "{stage:?}");
        assert_eq!(f.draft_events().len(), 1, "{stage:?}");
        assert_eq!(
            f.store.content(&attempted.content_writes[0].reference),
            None,
            "{stage:?}: no body"
        );
        let read = f.read(OWNER).await;
        assert_eq!(read.drafts.len(), 1, "{stage:?}: the earlier draft stays");
        assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
        // No receipt remained: the same request commits once and replays.
        let committed = f.update(A, request.clone()).await.unwrap();
        assert_eq!(committed.version, 2, "{stage:?}");
        assert_eq!(f.update(A, request).await.unwrap(), committed, "{stage:?}");
        assert_eq!(f.store.event_count(), events + 1, "{stage:?}");
    }
}

async fn update_held_across<F, Fut>(
    f: &Arc<Fixture>,
    who: u128,
    request: UpdateArtifactRequest,
    other: F,
) -> Result<ideapot_application::UpdateArtifactReceipt, WorkbenchError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.update(who, request).await });
    hold.wait_held().await;
    other().await;
    hold.release();
    pending.await.unwrap()
}

#[tokio::test]
async fn anything_recorded_after_the_update_judgement_conflicts_the_commit() {
    async fn fixture() -> Arc<Fixture> {
        let f = Arc::new(Fixture::officialized().await);
        f.generate_prd(A).await;
        f.raise_objection(C, f.p).await;
        f
    }
    // Re-officialization.
    let f = fixture().await;
    let request = f.update_request().await;
    let outcome = update_held_across(&f, A, request, || async { f.reofficialize().await }).await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    assert_eq!(f.draft_events().len(), 1);
    // A new public objection on another claim.
    let f = fixture().await;
    let request = f.update_request().await;
    let outcome = update_held_across(&f, A, request, || async {
        f.raise_objection(B, f.u).await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    // A new material no claim cites: only the topic-wide guard sees it.
    let f = fixture().await;
    let request = f.update_request().await;
    let outcome = update_held_across(&f, A, request, || async {
        f.register(OWNER, "Late notes", "Topic members").await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    // A member change.
    let f = fixture().await;
    let request = f.update_request().await;
    let outcome = update_held_across(&f, A, request, || async {
        f.member(C, MembershipAction::Remove).await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    // A concurrent update by someone else.
    let f = fixture().await;
    let request = f.update_request().await;
    let outcome = update_held_across(&f, A, request, || async {
        f.update_as(B).await.expect("the other update");
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
    assert_eq!(f.draft_events().len(), 2, "exactly one update landed");
    // Unchanged, the same request commits.
    let f = fixture().await;
    let request = f.update_request().await;
    assert_eq!(
        update_held_across(&f, A, request, || async {})
            .await
            .unwrap()
            .version,
        2
    );
}

#[tokio::test]
async fn only_a_current_related_member_marks_the_newest_unchanged_version() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.raise_objection(C, f.p).await;
    f.update_as(C).await.expect("update");
    let before = f.read(OWNER).await;
    assert_eq!(before.drafts[0].status, ArtifactStatusWire::Draft);
    assert!(before.drafts[0].mark.is_none());
    let events = f.store.event_count();
    // Unrelated members, non-members and a stale view cannot mark.
    assert_eq!(f.mark_as(C).await, Err(invalid(NOT_RELATED)));
    assert_eq!(f.mark_as(OWNER).await, Err(invalid(NOT_RELATED)));
    assert_eq!(f.mark_as(OUTSIDER).await, Err(WorkbenchError::NotFound));
    let request = f.mark_request().await;
    for change in [
        |r: &mut MarkArtifactRequest| r.topic_version += 1,
        |r: &mut MarkArtifactRequest| r.official_version += 1,
        |r: &mut MarkArtifactRequest| r.generated_version += 1,
    ] {
        let mut stale = request.clone();
        stale.command_id = f.command();
        change(&mut stale);
        assert_eq!(f.mark(A, stale).await, Err(WorkbenchError::Conflict));
    }
    let mut earlier = request.clone();
    earlier.command_id = f.command();
    earlier.version = 1;
    assert_eq!(
        f.mark(A, earlier).await,
        Err(WorkbenchError::Conflict),
        "an older version"
    );
    let mut missing = request.clone();
    missing.command_id = f.command();
    missing.version = 9;
    assert_eq!(
        f.mark(A, missing).await,
        Err(invalid(MessageCodeWire::ArtifactVersionMissing))
    );
    assert_eq!(f.store.event_count(), events, "refusals write nothing");

    let receipt = f.mark(A, request.clone()).await.expect("mark");
    assert_eq!(receipt.version, 2);
    assert_eq!(f.store.event_count(), events + 1);
    let state = f.folded();
    assert_eq!(
        (state.version, state.drafts.len()),
        (3, 2),
        "the mark is no version"
    );
    assert_eq!(
        state
            .mark_of(ideapot_application::GeneratedArtifactKind::Prd, 2)
            .map(|mark| mark.marked_by),
        Some(id(A))
    );
    // The same command id replays; another command id is a clear no-op.
    assert_eq!(f.mark(A, request.clone()).await.unwrap(), receipt);
    assert_eq!(f.store.event_count(), events + 1);
    assert_eq!(f.mark_as(B).await, Err(invalid(ALREADY_MARKED)));
    // Every member reads the same fact: status, who and when; the draft text,
    // the decision and the agreement are untouched.
    for viewer in [OWNER, A, B, C] {
        let read = f.read(viewer).await;
        let newest = &read.drafts[0];
        assert_eq!(
            newest.status,
            ArtifactStatusWire::OfficialMarked,
            "{viewer}"
        );
        assert_eq!(newest.mark.as_ref().unwrap().marked_by, "zara");
        assert_eq!(newest.standing, DraftStandingWire::Current);
        assert_eq!(read.drafts[1].status, ArtifactStatusWire::Draft);
        assert!(read.drafts[1].mark.is_none());
        assert!(!has_uuid(&json(&read)));
    }
    let official = f
        .store
        .events()
        .into_iter()
        .filter(|recorded| matches!(recorded.event, DomainEvent::DecisionOfficialized(_)))
        .count();
    assert_eq!(official, 1, "no decision, agreement or fact is written");
}

#[tokio::test]
async fn a_mark_of_a_changed_version_is_refused_and_a_past_mark_stays_a_fact() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    // A changed input: review needed, no mark.
    f.raise_objection(C, f.p).await;
    let events = f.store.event_count();
    assert_eq!(f.mark_as(A).await, Err(invalid(REVIEW_NEEDED)));
    assert_eq!(f.store.event_count(), events);
    f.update_as(B).await.expect("update");
    f.mark_as(B).await.expect("mark of the updated version");
    // The input changes again after the mark: the fact stays with the review
    // needed, the version is not marked again and is not current input.
    f.raise_objection(B, f.u).await;
    let read = f.read(A).await;
    let newest = &read.drafts[0];
    assert_eq!(newest.status, ArtifactStatusWire::OfficialMarked);
    assert_eq!(newest.standing, DraftStandingWire::ReviewNeeded);
    assert!(newest.pending.is_some());
    assert_eq!(f.mark_as(A).await, Err(invalid(ALREADY_MARKED)));
    // A new version supersedes the marked one without erasing the mark.
    f.update_as(A).await.expect("update after the mark");
    let read = f.read(A).await;
    let [third, second, _first] = read.drafts.as_slice() else {
        panic!("three drafts")
    };
    assert_eq!(third.status, ArtifactStatusWire::Draft);
    assert!(!third.superseded);
    assert_eq!(second.status, ArtifactStatusWire::OfficialMarked);
    assert!(second.superseded);
    assert_eq!(second.mark.as_ref().unwrap().marked_by, "mina");
    // Marking an older version is refused; the newest marks after review.
    let mut older = f.mark_request().await;
    older.version = 2;
    assert_eq!(f.mark(A, older).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.mark_as(A).await.unwrap().version, 3);
}

#[tokio::test]
async fn a_mark_follows_the_current_relation_before_a_replay_and_rolls_back_on_a_fault() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let request = f.mark_request().await;
    let receipt = f.mark(A, request.clone()).await.unwrap();
    let events = f.store.event_count();
    // A removed member is not found; a member who is no longer related is
    // refused as not related, both before the replay.
    f.member(B, MembershipAction::Remove).await;
    let removed = f.store.event_count();
    assert!(removed > events);
    let mut by_removed = request.clone();
    by_removed.command_id = f.command();
    assert_eq!(f.mark(B, by_removed).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.mark(A, request.clone()).await.unwrap(), receipt);
    assert_eq!(f.store.event_count(), removed);

    for stage in [
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::officialized().await;
        f.generate_prd(A).await;
        let request = f.mark_request().await;
        let events = f.store.event_count();
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.mark(A, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), events, "{stage:?}");
        assert_eq!(f.read(C).await.drafts[0].status, ArtifactStatusWire::Draft);
        let committed = f.mark(A, request.clone()).await.unwrap();
        assert_eq!(f.mark(A, request).await.unwrap(), committed, "{stage:?}");
        assert_eq!(f.store.event_count(), events + 1, "{stage:?}");
    }
}

#[tokio::test]
async fn anything_recorded_after_the_mark_judgement_conflicts_the_commit() {
    for other in 0..3 {
        let f = Arc::new(Fixture::officialized().await);
        f.generate_prd(A).await;
        let request = f.mark_request().await;
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move { writer.mark(A, request).await });
        hold.wait_held().await;
        match other {
            0 => {
                f.raise_objection(C, f.p).await;
            }
            1 => {
                f.register(OWNER, "Late notes", "Topic members").await;
            }
            _ => f.member(B, MembershipAction::Remove).await,
        }
        hold.release();
        assert_eq!(
            pending.await.unwrap(),
            Err(WorkbenchError::Conflict),
            "{other}"
        );
        assert_eq!(f.read(C).await.drafts[0].status, ArtifactStatusWire::Draft);
    }
}

#[tokio::test]
async fn updating_and_marking_leave_other_topics_decisions_and_imports_untouched() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let other = f.open("Other topic").await;
    let ledger_before: Vec<_> = f
        .store
        .events()
        .into_iter()
        .filter(|recorded| {
            recorded.header.stream_id == other
                || matches!(
                    recorded.event,
                    DomainEvent::DecisionOfficialized(_)
                        | DomainEvent::DecisionStatementRecorded(_)
                        | DomainEvent::ArtifactImported(_)
                )
        })
        .map(|recorded| recorded.header.event_id)
        .collect();
    f.raise_objection(C, f.p).await;
    f.update_as(A).await.expect("update");
    f.mark_as(B).await.expect("mark");
    let after: Vec<_> = f
        .store
        .events()
        .into_iter()
        .filter(|recorded| {
            recorded.header.stream_id == other
                || matches!(
                    recorded.event,
                    DomainEvent::DecisionOfficialized(_)
                        | DomainEvent::DecisionStatementRecorded(_)
                        | DomainEvent::ArtifactImported(_)
                )
        })
        .map(|recorded| recorded.header.event_id)
        .collect();
    assert_eq!(after, ledger_before);
    // The other topic reads no draft and the same not found for a stranger.
    assert_eq!(
        f.service()
            .read_reflected(id(OWNER), other)
            .await
            .unwrap()
            .0
            .drafts
            .len(),
        0
    );
}

#[tokio::test]
async fn a_recorded_cause_is_kept_with_the_part_it_reached_and_does_not_reach_the_new_part() {
    let f = Fixture::officialized().await;
    let first = f.propose_invariant(INVARIANT_ONE).await;
    f.generate_prd(A).await;
    f.revise_invariant(first, 1, "Keep a tested rollback path")
        .await;
    let before = f.read(C).await;
    assert_eq!(before.drafts[0].impacts.len(), 1);
    let pending = before.drafts[0].pending.as_ref().expect("pending");
    assert_eq!(pending.parts.len(), 1);
    assert_eq!(pending.parts[0].heading, "Premises and evidence");
    assert!(pending.parts[0]
        .causes
        .contains(&"Invariant 1 was revised: version 1 → 2.".to_owned()));
    f.update_as(C).await.expect("update");
    let state = f.folded();
    let newest = state
        .latest(ideapot_application::GeneratedArtifactKind::Prd)
        .unwrap();
    let ideapot_application::DraftOrigin::Regenerated { causes, .. } = &newest.origin else {
        panic!("a regeneration")
    };
    assert!(causes.iter().any(|cause| matches!(
        cause.kind,
        ideapot_application::PartCauseKind::InvariantRevised {
            ordinal: 1,
            from_version: 1,
            to_version: 2
        }
    ) && cause.event_id.is_some()));
    assert!(causes
        .iter()
        .all(|cause| cause.section == DraftSection::PremisesAndEvidence));
    assert!(f
        .body_of(2)
        .contains("- Invariant 1 (version 2):\n  > Keep a tested rollback path\n"));
    let read = f.read(A).await;
    // The new draft is judged from where its part was rendered: the revision
    // is behind it. The base still shows the change that reached it.
    assert!(
        read.drafts[0].impacts.is_empty(),
        "{:?}",
        read.drafts[0].impacts
    );
    assert!(read.drafts[0].pending.is_none());
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
    assert_eq!(read.drafts[1].impacts.len(), 1);
    let update = read.drafts[0].update.as_ref().unwrap();
    let part = &update.parts[2];
    assert!(part.regenerated && part.changed);
    assert!(part
        .causes
        .contains(&"Invariant 1 was revised: version 1 → 2.".to_owned()));
    assert!(part
        .causes
        .contains(&"What this part consumes now differs from what it recorded.".to_owned()));
    // A later revision reaches the part again.
    f.revise_invariant(first, 2, "Keep a tested rollback path, rehearsed")
        .await;
    let read = f.read(A).await;
    assert_eq!(read.drafts[0].impacts.len(), 1);
    assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    assert_eq!(f.update_as(B).await.unwrap().version, 3);
    // A copied part keeps its own basis through further updates.
    let read = f.read(A).await;
    assert_eq!(
        read.drafts[0]
            .sections
            .iter()
            .map(|section| section.basis.rendered_version)
            .collect::<Vec<_>>(),
        [1, 1, 3, 1, 1]
    );
}

/// Commits, directly, a draft `version + 1` copied from the newest draft with
/// its text and lineage changed by the caller: the way an older encoding or a
/// damaged text reaches the stream.
async fn commit_raw_draft(
    f: &Fixture,
    body: &str,
    lineage: impl FnOnce(
        Vec<ideapot_application::LineageEntry>,
    ) -> Vec<ideapot_application::LineageEntry>,
) {
    use ideapot_application::{
        canonicalize, ContentWrite, EventHeader, ExpectedStreamVersion, IdPort, IdempotencyRecord,
    };
    let mut draft = drafts_of(f).pop().expect("a generated draft");
    draft.version += 1;
    draft.body = ContentRef {
        content_id: f.ids.next_uuid(),
        version: 1,
    };
    draft.lineage = lineage(draft.lineage);
    let reference = draft.body.clone();
    let event = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft));
    let key = f.command();
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: f.generated_stream(),
                version: f.stream_len(f.generated_stream()),
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: key,
                    correlation_id: key,
                    actor: human(A).actor,
                    recorded_at: 1,
                    stream_id: f.generated_stream(),
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![ContentWrite {
                reference,
                body: body.into(),
            }],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(A),
                    command_type: "SeedRawDraft".into(),
                    scope_marker: f.topic.to_string(),
                    key,
                },
                request_digest: [7; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("the raw draft commits");
}

const BAD_BOUNDARIES: MessageCodeWire = MessageCodeWire::DraftBoundariesLost {
    kind: DraftKindWire::Prd,
};

#[tokio::test]
async fn a_stored_text_without_the_template_boundaries_is_refused_by_update_and_mark_with_no_write()
{
    // Marking: the newest draft is unchanged but its text is damaged.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    commit_raw_draft(&f, "Not a PRD at all", |lineage| lineage).await;
    let read = f.read(C).await;
    assert_eq!(read.drafts[0].version, 2);
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
    let events = f.store.event_count();
    assert_eq!(f.mark_as(A).await, Err(invalid(BAD_BOUNDARIES)));
    assert_eq!(f.store.event_count(), events);
    // Updating: the input changed, so an update would need to cut the text.
    f.raise_objection(C, f.p).await;
    let events = f.store.event_count();
    assert_eq!(f.update_as(B).await, Err(invalid(BAD_BOUNDARIES)));
    assert_eq!(f.store.event_count(), events);
    assert_eq!(f.draft_events().len(), 2, "no draft was added");
    assert!(!json(&f.read(C).await).contains("Not a PRD at all\\n"));
}

#[tokio::test]
async fn a_draft_without_the_impact_lineage_has_an_undetermined_scope_and_is_never_updated_or_marked(
) {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let body = f.body_of(1);
    // The newest draft is as an older encoding recorded it: no marker, no
    // invariant or citation entries.
    commit_raw_draft(&f, &body, |lineage| {
        lineage
            .into_iter()
            .filter(|entry| {
                !matches!(
                    entry.source,
                    LineageSource::ImpactBasis
                        | LineageSource::Invariant
                        | LineageSource::ClientCitation
                )
            })
            .collect()
    })
    .await;
    let read = f.read(C).await;
    let newest = &read.drafts[0];
    assert_eq!(newest.version, 2);
    let pending = newest.pending.as_ref().expect("the scope is unknown");
    assert!(pending.undetermined && pending.parts.is_empty());
    let events = f.store.event_count();
    assert!(matches!(
        f.update_as(A).await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::AffectedPartUndetermined
        ))
    ));
    assert!(matches!(
        f.mark_as(A).await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::AffectedPartUnmarkable
        ))
    ));
    // A new invariant the old draft never recorded cannot be ruled out either.
    f.propose_invariant(INVARIANT_ONE).await;
    let events_after = f.store.event_count();
    assert!(matches!(
        f.update_as(A).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert!(matches!(
        f.mark_as(A).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.store.event_count(), events_after);
    assert!(events < events_after);
}

#[tokio::test]
async fn a_mark_needs_every_input_body_the_draft_consumed_to_be_readable() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    let claim_body = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::ClaimRecorded(event) if event.claim_id == f.p => Some(event.body),
            _ => None,
        })
        .expect("claim body");
    let gated = Arc::new(GatedContent {
        store: f.store.clone(),
        hidden: Mutex::new(BTreeSet::from([(
            claim_body.content_id,
            claim_body.version,
        )])),
        failing: Mutex::new(BTreeSet::new()),
    });
    let ports = ArtifactPorts {
        commit: f.store.as_ref(),
        reads: f.store.as_ref(),
        content: gated.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let request = f.mark_request().await;
    let events = f.store.event_count();
    assert_eq!(
        mark_artifact_official(&ports, &human(A), request.clone()).await,
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    assert_eq!(f.store.event_count(), events);
    assert_eq!(f.mark(A, request).await.unwrap().version, 1);
}

#[tokio::test]
async fn a_withdrawn_input_only_the_base_cited_hides_the_comparison_not_the_new_draft() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    // The update drops the citation of the pilot log from the premise.
    let late = f.register(OWNER, "Late notes", "Topic members").await;
    f.review_with_evidence(
        f.p,
        vec![MaterialCitationWire {
            material_id: late,
            version: 1,
        }],
    )
    .await;
    f.update_as(B).await.expect("update");
    assert!(!f.body_of(2).contains(MATERIAL_TITLE));
    f.workbench(
        OWNER,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: f.material,
            reason: "Wrong file".into(),
        },
    )
    .await
    .unwrap();
    for viewer in [OWNER, A, C] {
        let read = f.read(viewer).await;
        let [newest, base] = read.drafts.as_slice() else {
            panic!("two drafts")
        };
        assert_eq!(newest.standing, DraftStandingWire::Current, "{viewer}");
        let update = newest.update.as_ref().expect("the comparison entry");
        assert!(update.diff_hidden && update.parts.is_empty());
        assert_eq!(base.standing, DraftStandingWire::SourceUnavailable);
        assert!(base.update.is_none() && base.body.is_none());
        let text = json(&read);
        // The base's own text and lineage are gone; the withdrawal itself is
        // the recorded change S-09 already shows every member.
        assert!(!newest.body.as_deref().unwrap().contains(MATERIAL_TITLE));
        assert!(base.sections.is_empty());
        assert!(!has_uuid(&text), "uuid {text}");
    }
}

// ---- Templates: PRD, UX, Architecture, Epic and Story on one stream ----

use ideapot_application::{GeneratedArtifactKind as Kind, GENERATED_ARTIFACT_KINDS};

const LABELS: [&str; 5] = ["PRD", "UX", "Architecture", "Epic", "Story"];
const REQUESTS: [&str; 5] = ["prd", "ux", "architecture", "epic", "story"];
/// The purpose items of each kind's `Unconfirmed` part, written out here
/// independently of the renderer.
const PURPOSE: [[&str; 3]; 5] = [
    ["Product requirements", "Scope", "Success measures"],
    [
        "Users and context of use",
        "Journeys and interactions",
        "Accessibility",
    ],
    [
        "System boundaries and components",
        "Interfaces and data flows",
        "Quality attributes and constraints",
    ],
    [
        "Goals and scope",
        "Outcomes and success criteria",
        "Dependencies",
    ],
    [
        "Users and needs",
        "Behavior and scope",
        "Acceptance criteria",
    ],
];

impl Fixture {
    /// Generates one draft of each kind, in order, as `who`.
    async fn generate_all(&self, who: u128) {
        for request in REQUESTS {
            let request = self.request(request).await;
            self.generate(who, request).await.expect("generated");
        }
    }
}

#[tokio::test]
async fn each_selection_generates_exactly_that_kind_and_numbers_count_per_kind() {
    let f = Fixture::officialized().await;
    let mut events = f.store.event_count();
    for (index, request) in REQUESTS.into_iter().enumerate() {
        let receipt = f.generate(A, f.request(request).await).await.unwrap();
        assert_eq!(receipt.version, 1, "{request} is its own number 1");
        events += 1;
        assert_eq!(f.store.event_count(), events, "one event per selection");
        let drafts = drafts_of(&f);
        assert_eq!(drafts.len(), index + 1, "only the requested kind is added");
        let draft = drafts.last().unwrap();
        assert_eq!(
            (draft.kind, draft.version),
            (GENERATED_ARTIFACT_KINDS[index], 1)
        );
        assert_eq!(draft.generated_by, id(A));
    }
    let kinds: Vec<_> = drafts_of(&f).iter().map(|draft| draft.kind).collect();
    assert_eq!(kinds, GENERATED_ARTIFACT_KINDS);
    // The stream counts events; the kinds count their own drafts.
    let read = f.read(OWNER).await;
    assert_eq!(read.generated_version, 5);
    assert_eq!(
        read.drafts
            .iter()
            .map(|draft| (draft.kind.as_str(), draft.version, draft.superseded))
            .collect::<Vec<_>>(),
        [
            ("Story", 1, false),
            ("Epic", 1, false),
            ("Architecture", 1, false),
            ("UX", 1, false),
            ("PRD", 1, false)
        ],
        "five v1 drafts, none superseding another"
    );
    // A second draft of one kind supersedes only that kind's v1.
    assert_eq!(
        f.generate(B, f.request("ux").await).await.unwrap().version,
        2
    );
    let read = f.read(OWNER).await;
    assert_eq!(
        read.drafts
            .iter()
            .map(|draft| (draft.kind.as_str(), draft.version, draft.superseded))
            .collect::<Vec<_>>(),
        [
            ("UX", 2, false),
            ("Story", 1, false),
            ("Epic", 1, false),
            ("Architecture", 1, false),
            ("UX", 1, true),
            ("PRD", 1, false)
        ]
    );
    assert!(read
        .drafts
        .iter()
        .filter(|draft| !draft.superseded)
        .all(|draft| draft.standing == DraftStandingWire::Current && draft.pending.is_none()));
}

#[tokio::test]
async fn every_kind_has_its_own_template_over_the_same_official_input_and_lineage() {
    let f = Fixture::officialized().await;
    f.generate_all(A).await;
    let drafts = drafts_of(&f);
    let prd_body = f.body_of_kind(Kind::Prd, 1);
    for (index, draft) in drafts.iter().enumerate() {
        let body = f.store.content(&draft.body).unwrap();
        let (label, purpose) = (LABELS[index], PURPOSE[index]);
        assert!(
            body.starts_with(&format!("# {label} draft\n\nDraft — not official content.")),
            "{label}: {body}"
        );
        // Official wording, its conditions and uncertainty, the premise chain
        // with its conditions and evidence, and the open points are in every
        // kind.
        for expected in [
            "## Official decision",
            &format!("> {WORDING}"),
            &format!("- Official conditions:\n  > {CONDITIONS}"),
            &format!("- Official uncertainty:\n  > {UNCERTAINTY}"),
            &format!("- Condition [{CONDITIONAL}]:\n  > {P_TEXT}\n  Stated condition:\n  > {P_CONDITION}"),
            &format!("  - Evidence: {MATERIAL_TITLE} (version 1)"),
            &format!("- Dependency (depth 1) [{UNCERTAIN}]:\n  > {Q_TEXT}"),
            &format!("- Conditional claim [{IF_PREMISE}]:\n  > {U_TEXT}"),
            &format!("- Dispute [Unresolved]:\n  > {U_TEXT}\n  Disputes:\n  > {P_TEXT}"),
        ] {
            assert!(body.contains(expected), "{label} lacks {expected:?}");
        }
        // The purpose items are all `Unconfirmed`: nothing was classified or
        // promoted into a requirement, a design, a task or an acceptance
        // statement.
        let tail = body.split("## Unconfirmed\n\n").nth(1).expect("the part");
        assert_eq!(
            tail,
            format!(
                "- {}: Unconfirmed\n- {}: Unconfirmed\n- {}: Unconfirmed\n",
                purpose[0], purpose[1], purpose[2]
            ),
            "{label}"
        );
        // Only the title and the purpose items differ from the PRD.
        let sections = |text: &str| -> Vec<String> {
            text.split("\n## ").skip(1).map(str::to_owned).collect()
        };
        assert_eq!(
            sections(&body)[..4],
            sections(&prd_body)[..4],
            "{label} shares the four input parts"
        );
        // The same inputs give the same lineage, entry for entry.
        assert_eq!(draft.lineage, drafts[0].lineage, "{label}");
        assert!(!has_uuid(&body));
    }
    let bodies: BTreeSet<String> = drafts
        .iter()
        .map(|draft| f.store.content(&draft.body).unwrap())
        .collect();
    assert_eq!(bodies.len(), 5, "five different texts");
    // The wire carries the label and the per-section lineage of each kind.
    let read = f.read(C).await;
    for draft in &read.drafts {
        let index = LABELS
            .iter()
            .position(|label| *label == draft.kind)
            .unwrap();
        assert_eq!(
            draft.body.as_deref(),
            Some(f.body_of_kind(GENERATED_ARTIFACT_KINDS[index], 1).as_str())
        );
        assert_eq!(draft.sections.len(), 5);
        assert_eq!(
            draft.sections[4].lineage.len(),
            0,
            "{}: the purpose items have no input to name",
            draft.kind
        );
    }
    assert!(!has_uuid(&json(&read)));
}

#[tokio::test]
async fn a_kind_is_generated_again_deterministically_and_a_replay_belongs_to_its_kind() {
    let f = Fixture::officialized().await;
    // The same kind twice on the same input gives the same bytes.
    f.generate(A, f.request("architecture").await)
        .await
        .unwrap();
    f.generate(B, f.request("architecture").await)
        .await
        .unwrap();
    assert_eq!(
        f.body_of_kind(Kind::Architecture, 1),
        f.body_of_kind(Kind::Architecture, 2)
    );
    // A replay of one kind's command returns its receipt; the same command id
    // for another kind is a different request.
    let request = f.request("epic").await;
    let receipt = f.generate(A, request.clone()).await.unwrap();
    let events = f.store.event_count();
    assert_eq!(f.generate(A, request.clone()).await.unwrap(), receipt);
    assert_eq!(f.store.event_count(), events);
    let mut other = request.clone();
    other.kind = "story".into();
    assert_eq!(f.generate(A, other).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), events);
    // A stale view of the stream conflicts whatever the kind: the expected
    // version is the stream's, so another kind's write counts.
    let stale = f.request("story").await;
    f.generate(B, f.request("ux").await).await.unwrap();
    assert_eq!(f.generate(A, stale).await, Err(WorkbenchError::Conflict));
    assert_eq!(
        f.generate(A, f.request("story").await)
            .await
            .unwrap()
            .version,
        1
    );
}

#[tokio::test]
async fn protected_inputs_leave_no_trace_in_any_kind() {
    let (f, [hidden, shared]) = officialized_with_protected_inputs().await;
    f.generate_all(A).await;
    let reference = json(&normalized(f.read(OWNER).await));
    for viewer in [A, B, C] {
        assert_eq!(json(&normalized(f.read(viewer).await)), reference);
    }
    assert!(!reference.contains("Private notes") && !reference.contains("Shared notes"));
    assert!(!has_uuid(&reference));
    for draft in drafts_of(&f) {
        let body = f.store.content(&draft.body).unwrap();
        for text in [body.as_str(), json(&draft.lineage).as_str()] {
            assert!(!text.contains("Private notes") && !text.contains("Shared notes"));
            assert!(!text.contains(&hidden.to_string()) && !text.contains(&shared.to_string()));
        }
        assert!(draft
            .lineage
            .iter()
            .all(|entry| entry.source_id != Some(hidden) && entry.source_id != Some(shared)));
        assert!(body.contains("> Backed by private notes\n  - Evidence: Unconfirmed\n"));
    }
}

#[tokio::test]
async fn a_withdrawn_source_blocks_every_kind_with_no_body_and_no_count() {
    let f = Fixture::officialized().await;
    f.generate_all(A).await;
    f.workbench(
        OWNER,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: f.material,
            reason: "Wrong file".into(),
        },
    )
    .await
    .unwrap();
    for viewer in [OWNER, A, C] {
        let read = f.read(viewer).await;
        assert_eq!(read.drafts.len(), 5);
        for draft in &read.drafts {
            assert_eq!(draft.standing, DraftStandingWire::SourceUnavailable);
            assert!(draft.body.is_none() && draft.sections.is_empty());
            assert!(draft.pending.is_none() && draft.impacts.is_empty() && draft.update.is_none());
        }
        let text = json(&read);
        assert!(!text.contains(MATERIAL_TITLE));
        assert!(!has_uuid(&text));
    }
    // An update or a mark of any kind is refused with the same safe line and
    // writes nothing; so is a mark by a related member.
    let events = f.store.event_count();
    for label in LABELS {
        assert_eq!(
            f.update_kind(A, label).await,
            Err(invalid(SOURCE_UNAVAILABLE)),
            "{label}"
        );
        assert_eq!(
            f.mark_kind(A, label).await,
            Err(invalid(SOURCE_UNAVAILABLE)),
            "{label}"
        );
    }
    assert_eq!(f.store.event_count(), events);
}

#[tokio::test]
async fn an_update_acts_on_its_own_kind_and_leaves_the_other_kinds_alone() {
    let f = Fixture::officialized().await;
    f.generate_all(A).await;
    let before: Vec<String> = GENERATED_ARTIFACT_KINDS
        .iter()
        .map(|kind| f.body_of_kind(*kind, 1))
        .collect();
    f.raise_objection(C, f.p).await;
    let read = f.read(OWNER).await;
    // Every kind consumed the open points, so every kind asks for the same part.
    for draft in &read.drafts {
        assert_eq!(
            draft.standing,
            DraftStandingWire::ReviewNeeded,
            "{}",
            draft.kind
        );
        let pending = draft.pending.as_ref().expect("pending");
        assert_eq!(
            pending
                .parts
                .iter()
                .map(|part| part.heading.as_str())
                .collect::<Vec<_>>(),
            ["Open dissent and unresolved points"],
            "{}",
            draft.kind
        );
    }
    // Updating UX renders only UX's open points.
    let events = f.store.event_count();
    let receipt = f.update_kind(C, "UX").await.expect("update ux");
    assert_eq!(receipt.version, 2, "UX's own next number");
    assert_eq!(f.store.event_count(), events + 1);
    let state = f.folded();
    assert_eq!(
        GENERATED_ARTIFACT_KINDS
            .iter()
            .map(|kind| state.latest(*kind).unwrap().generated.version)
            .collect::<Vec<_>>(),
        [1, 2, 1, 1, 1]
    );
    let (old, new) = (
        section_texts_of("UX", &before[1]),
        section_texts_of("UX", &f.body_of_kind(Kind::Ux, 2)),
    );
    assert_eq!(new[..3], old[..3]);
    assert_eq!(new[4], old[4]);
    assert_ne!(new[3], old[3]);
    assert!(new[3].contains("- Objection [Under review] to the claim:\n  > Most decisions"));
    for (index, kind) in GENERATED_ARTIFACT_KINDS.iter().enumerate() {
        assert_eq!(
            f.body_of_kind(*kind, 1),
            before[index],
            "v1 is never rewritten"
        );
    }
    let read = f.read(OWNER).await;
    let standing = |label: &str| {
        read.drafts
            .iter()
            .find(|draft| draft.kind == label && !draft.superseded)
            .map(|draft| (draft.version, draft.standing, draft.pending.is_some()))
            .unwrap()
    };
    assert_eq!(standing("UX"), (2, DraftStandingWire::Current, false));
    for label in ["PRD", "Architecture", "Epic", "Story"] {
        assert_eq!(
            standing(label),
            (1, DraftStandingWire::ReviewNeeded, true),
            "{label}"
        );
    }
    let update = read
        .drafts
        .iter()
        .find(|draft| draft.kind == "UX" && draft.version == 2)
        .and_then(|draft| draft.update.as_ref())
        .expect("the comparison of UX v2");
    assert_eq!((update.base_version, update.diff_hidden), (1, false));
    assert_eq!(update.parts[3].before.as_deref(), Some(old[3].as_str()));
    assert_eq!(update.parts[3].after.as_deref(), Some(new[3].as_str()));
    // The base of UX v2 is UX v1, not the PRD v1 of the same number.
    // A request naming the wrong kind or an older number of its kind is refused.
    let mut wrong = f.update_request_of("PRD").await;
    wrong.kind = "ux".into();
    assert_eq!(f.update(A, wrong).await, Err(WorkbenchError::Conflict));
    let mut missing = f.update_request_of("Epic").await;
    missing.kind = "story".into();
    missing.base_version = 2;
    assert_eq!(
        f.update(A, missing).await,
        Err(invalid(MessageCodeWire::ArtifactVersionMissing))
    );
    assert_eq!(
        f.update_kind(A, "UX").await,
        Err(invalid(NOTHING_TO_UPDATE_UX))
    );
    // The other kinds are updated by their own requests, each to its own v2.
    for label in ["PRD", "Architecture", "Epic", "Story"] {
        assert_eq!(f.update_kind(B, label).await.expect(label).version, 2);
    }
}

const NOTHING_TO_UPDATE_UX: MessageCodeWire = MessageCodeWire::DraftUpToDate {
    kind: DraftKindWire::Ux,
};

/// Splits a stored draft of the kind `label` into its five parts.
fn section_texts_of(label: &str, body: &str) -> Vec<String> {
    let rest = body
        .strip_prefix(&HEADER.replacen("PRD", label, 1))
        .expect("the kind's fixed preamble");
    let mut sections: Vec<String> = Vec::new();
    for line in rest.split_inclusive('\n') {
        if line.starts_with("## ") {
            sections.push(String::new());
        }
        sections.last_mut().expect("heading first").push_str(line);
    }
    assert_eq!(sections.len(), 5);
    sections
}

#[tokio::test]
async fn an_official_mark_is_per_kind_and_the_same_number_of_two_kinds_is_two_drafts() {
    let f = Fixture::officialized().await;
    f.generate(A, f.request("prd").await).await.unwrap();
    f.generate(A, f.request("ux").await).await.unwrap();
    f.raise_objection(C, f.p).await;
    f.update_kind(A, "PRD").await.unwrap();
    f.update_kind(A, "UX").await.unwrap();
    // PRD v2 and UX v2 are two drafts of the same number.
    let events = f.store.event_count();
    // An unrelated member, a stale kind and a kind without a draft cannot mark.
    assert_eq!(f.mark_kind(C, "UX").await, Err(invalid(NOT_RELATED)));
    let mut old = f.mark_request_of("UX").await;
    old.version = 1;
    assert_eq!(f.mark(A, old).await, Err(WorkbenchError::Conflict));
    let mut none = f.mark_request_of("PRD").await;
    none.kind = "story".into();
    assert_eq!(
        f.mark(A, none).await,
        Err(invalid(MessageCodeWire::NoDraftYet {
            kind: DraftKindWire::Story
        }))
    );
    assert_eq!(f.store.event_count(), events);
    // Marking UX v2 marks that draft only.
    assert_eq!(f.mark_kind(A, "UX").await.unwrap().version, 2);
    let state = f.folded();
    assert!(state.mark_of(Kind::Ux, 2).is_some());
    assert!(
        state.mark_of(Kind::Prd, 2).is_none(),
        "PRD v2 is not marked by it"
    );
    let read = f.read(OWNER).await;
    let status = |label: &str, version: u64| {
        read.drafts
            .iter()
            .find(|draft| draft.kind == label && draft.version == version)
            .map(|draft| draft.status)
            .unwrap()
    };
    assert_eq!(status("UX", 2), ArtifactStatusWire::OfficialMarked);
    assert_eq!(status("PRD", 2), ArtifactStatusWire::Draft);
    assert_eq!(status("UX", 1), ArtifactStatusWire::Draft);
    // PRD v2 of the same number is then marked on its own and not refused as
    // already marked.
    assert_eq!(f.mark_kind(B, "PRD").await.unwrap().version, 2);
    // Each kind's version is marked once.
    assert_eq!(f.mark_kind(A, "UX").await, Err(invalid(ALREADY_MARKED)));
    assert_eq!(f.mark_kind(A, "PRD").await, Err(invalid(ALREADY_MARKED)));
    let read = f.read(A).await;
    for (label, by) in [("UX", "zara"), ("PRD", "mina")] {
        let draft = read
            .drafts
            .iter()
            .find(|draft| draft.kind == label && draft.version == 2)
            .unwrap();
        assert_eq!(draft.status, ArtifactStatusWire::OfficialMarked);
        assert_eq!(draft.mark.as_ref().unwrap().marked_by, by);
    }
    // The decision and the agreement are untouched.
    let official = f
        .store
        .events()
        .into_iter()
        .filter(|recorded| matches!(recorded.event, DomainEvent::DecisionOfficialized(_)))
        .count();
    assert_eq!(official, 1);
}

#[tokio::test]
async fn a_marked_version_of_one_kind_is_kept_when_another_kind_gets_a_new_version() {
    let f = Fixture::officialized().await;
    f.generate(A, f.request("story").await).await.unwrap();
    assert_eq!(f.mark_kind(A, "Story").await.unwrap().version, 1);
    // A new draft of every other kind and an update of PRD change nothing
    // about the Story mark or its currency.
    f.generate(A, f.request("prd").await).await.unwrap();
    f.generate(A, f.request("epic").await).await.unwrap();
    f.raise_objection(C, f.p).await;
    f.update_kind(A, "PRD").await.unwrap();
    let read = f.read(OWNER).await;
    let story = read
        .drafts
        .iter()
        .find(|draft| draft.kind == "Story")
        .unwrap();
    assert_eq!(story.status, ArtifactStatusWire::OfficialMarked);
    assert!(!story.superseded, "a PRD update supersedes no Story");
    assert_eq!(
        story.standing,
        DraftStandingWire::ReviewNeeded,
        "its own input changed"
    );
    assert!(story.pending.is_some());
    // The review-needed Story is refused a second mark and update-then-mark
    // needs its own update first.
    assert_eq!(f.mark_kind(A, "Story").await, Err(invalid(ALREADY_MARKED)));
    assert_eq!(f.update_kind(A, "Story").await.unwrap().version, 2);
    assert_eq!(
        f.folded().mark_of(Kind::Story, 2).map(|mark| mark.version),
        None,
        "the new version is a draft, not a mark"
    );
    assert!(
        f.folded().mark_of(Kind::Story, 1).is_some(),
        "the past mark stays a fact"
    );
}

#[tokio::test]
async fn a_recorded_change_reaches_each_kind_with_its_own_kind_and_number_on_both_screens() {
    let f = Fixture::officialized().await;
    let first = f.propose_invariant(INVARIANT_ONE).await;
    f.generate(A, f.request("prd").await).await.unwrap();
    f.generate(A, f.request("ux").await).await.unwrap();
    // Revised after both drafts listed it.
    f.revise_invariant(first, 1, "Keep a tested rollback path")
        .await;
    let read = f.read(OWNER).await;
    for label in ["PRD", "UX"] {
        let draft = read
            .drafts
            .iter()
            .find(|draft| draft.kind == label)
            .unwrap();
        assert_eq!(draft.version, 1, "{label}");
        assert_eq!(draft.standing, DraftStandingWire::ReviewNeeded, "{label}");
        let [impact] = draft.impacts.as_slice() else {
            panic!("{label}: {:?}", draft.impacts)
        };
        assert_eq!((impact.kind.as_str(), impact.draft_version), (label, 1));
        assert_eq!(impact.part.as_deref(), Some("Premises and evidence"));
        assert_eq!(
            draft.pending.as_ref().map(|pending| pending
                .parts
                .iter()
                .map(|part| part.heading.as_str())
                .collect::<Vec<_>>()),
            Some(vec!["Premises and evidence"]),
            "{label}"
        );
    }
    // S-09 lists one row per kind on the same change row.
    let review = f.impact_read(C).await;
    let rows: Vec<_> = review
        .changes
        .iter()
        .flat_map(|change| &change.generated_drafts)
        .map(|impact| (impact.kind.as_str(), impact.draft_version))
        .collect();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.contains(&("PRD", 1)) && rows.contains(&("UX", 1)),
        "{rows:?}"
    );
    // Updating UX settles UX's v2 only: PRD v1 keeps its review and its impact.
    assert_eq!(f.update_kind(A, "UX").await.unwrap().version, 2);
    let read = f.read(OWNER).await;
    let ux2 = read
        .drafts
        .iter()
        .find(|draft| draft.kind == "UX" && draft.version == 2)
        .unwrap();
    assert_eq!(ux2.standing, DraftStandingWire::Current);
    assert!(ux2.impacts.is_empty() && ux2.pending.is_none());
    let prd1 = read
        .drafts
        .iter()
        .find(|draft| draft.kind == "PRD" && draft.version == 1)
        .unwrap();
    assert_eq!(prd1.standing, DraftStandingWire::ReviewNeeded);
    assert_eq!(prd1.impacts.len(), 1);
    assert!(prd1.pending.is_some());
    let ux1 = read
        .drafts
        .iter()
        .find(|draft| draft.kind == "UX" && draft.version == 1)
        .unwrap();
    assert!(ux1.superseded, "UX v1 is superseded by UX v2 only");
    assert!(!prd1.superseded);
    assert!(!has_uuid(&json(&read)));
    // The mark of PRD v1 is refused until PRD itself is updated.
    assert_eq!(f.mark_kind(A, "PRD").await, Err(invalid(REVIEW_NEEDED)));
    assert_eq!(f.mark_kind(A, "UX").await.unwrap().version, 2);
}

#[tokio::test]
async fn the_kind_of_an_update_or_a_mark_is_checked_before_any_port_call_and_binds_its_replay() {
    let f = Fixture::officialized().await;
    f.generate(A, f.request("prd").await).await.unwrap();
    f.generate(A, f.request("ux").await).await.unwrap();
    f.raise_objection(C, f.p).await;
    let recording = Recording::new(&f);
    let ports = ArtifactPorts {
        commit: &recording,
        reads: &recording,
        content: f.store.as_ref(),
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let update = f.update_request_of("UX").await;
    let mark = f.mark_request_of("UX").await;
    for (kind, message) in [
        ("", KIND_EMPTY),
        ("prd\n", KIND_CONTROL),
        ("\u{7f}ux", KIND_CONTROL),
        ("PRD", KIND_UNSUPPORTED),
        ("design", KIND_UNSUPPORTED),
        ("ux ux", KIND_UNSUPPORTED),
    ] {
        let mut changed = update.clone();
        changed.kind = kind.into();
        assert_eq!(
            update_artifact(&ports, &human(A), changed).await,
            Err(invalid(message)),
            "update {kind:?}"
        );
        let mut changed = mark.clone();
        changed.kind = kind.into();
        assert_eq!(
            mark_artifact_official(&ports, &human(A), changed).await,
            Err(invalid(message)),
            "mark {kind:?}"
        );
    }
    assert_eq!(recording.calls(), 0, "no port was touched");
    // The kind is part of the request: the same command id for another kind
    // is a different request, never the first one's receipt.
    let events = f.store.event_count();
    let receipt = f.update(A, update.clone()).await.expect("ux update");
    assert_eq!(receipt.version, 2);
    assert_eq!(f.update(A, update.clone()).await.unwrap(), receipt);
    assert_eq!(f.store.event_count(), events + 1, "a replay writes nothing");
    let mut other_kind = update.clone();
    other_kind.kind = "prd".into();
    assert_eq!(f.update(A, other_kind).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), events + 1);
    // A request naming a kind the topic has no draft of is refused in its own words.
    let mut story = f.update_request_of("PRD").await;
    story.kind = "story".into();
    story.base_version = 1;
    assert_eq!(
        f.update(A, story).await,
        Err(invalid(MessageCodeWire::NoDraftYet {
            kind: DraftKindWire::Story
        }))
    );
    let mut epic = f.mark_request_of("PRD").await;
    epic.kind = "epic".into();
    assert_eq!(
        f.mark(A, epic).await,
        Err(invalid(MessageCodeWire::NoDraftYet {
            kind: DraftKindWire::Epic
        }))
    );
    assert_eq!(f.store.event_count(), events + 1);
}

// ── concept meaning corrections (epic 7 entry 7) ─────────────────────────

impl Fixture {
    fn topic_ports(&self) -> ideapot_application::TopicCommandPorts<'_> {
        ideapot_application::TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// `who` creates concept 1 with one meaning and links it to the target
    /// `kind` (a claim by its `text`), all at version 1.
    async fn linked_concept(
        &self,
        who: u128,
        kind: ideapot_wire::LinkTargetKindWire,
        text: Option<&str>,
    ) {
        let ports = self.topic_ports();
        ideapot_application::create_concept(
            &ports,
            &human(who),
            ideapot_application::CreateConceptRequest {
                topic_id: self.topic,
                command_id: self.command(),
                term: "Account".into(),
                text: "A billing entity".into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("concept created");
        self.link_meaning(who, kind, text).await;
    }

    /// `who` links meaning 1 of concept 1 (at version 1) to the target `kind`.
    async fn link_meaning(
        &self,
        who: u128,
        kind: ideapot_wire::LinkTargetKindWire,
        text: Option<&str>,
    ) {
        let ports = self.topic_ports();
        let read = ideapot_application::ConceptService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(who), self.topic)
        .await
        .expect("concept read")
        .0;
        let target = read
            .target_candidates
            .iter()
            .find(|candidate| {
                candidate.kind == kind && (text.is_none() || candidate.text.as_deref() == text)
            })
            .expect("a link target");
        ideapot_application::record_link(
            &ports,
            &human(who),
            ideapot_application::RecordLinkRequest {
                topic_id: self.topic,
                command_id: self.command(),
                meaning: ideapot_wire::MeaningEndWire {
                    concept: 1,
                    meaning: 1,
                    version: 1,
                },
                target: ideapot_wire::LinkTargetChoiceWire {
                    kind: target.kind,
                    handle: target.handle,
                    version: target.version,
                },
                target_snapshot: read.target_snapshot,
                condition: String::new(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("link recorded");
    }

    /// `who` corrects meaning 1 of concept 1 from version `version`.
    async fn correct_concept(&self, who: u128, version: u64) {
        ideapot_application::correct_meaning(
            &self.topic_ports(),
            &human(who),
            ideapot_application::CorrectMeaningRequest {
                topic_id: self.topic,
                command_id: self.command(),
                concept: 1,
                meaning: 1,
                version,
                text: format!("A paying organisation v{}", version + 1),
                reason: "Billing is per customer".into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("meaning corrected");
    }

    fn topic_version_now(&self) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == self.topic)
            .count() as u64
    }
}

const CONCEPT_CAUSE: &str = "Concept 1, meaning 1 corrected (v1 → v2).";

#[tokio::test]
async fn a_concept_correction_reaching_the_premise_reaches_the_parts_that_use_the_claim_on_both_screens(
) {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.linked_concept(B, ideapot_wire::LinkTargetKindWire::Claim, Some(P_TEXT))
        .await;
    assert!(f.read(OWNER).await.drafts[0].impacts.is_empty());
    let topic = f.topic_version_now();
    f.correct_concept(B, 1).await;
    assert!(
        f.topic_version_now() > topic,
        "the premise is a decision reach"
    );

    let mut reads = Vec::new();
    for viewer in [OWNER, A, B, C] {
        reads.push(f.read(viewer).await);
    }
    for read in &reads {
        assert_eq!(read.drafts, reads[0].drafts, "every member reads the same");
    }
    let draft = &reads[0].drafts[0];
    // Its inputs are unchanged, but the recorded change reaches parts of it:
    // they are what an update would render again.
    let pending = draft.pending.as_ref().expect("the parts to update");
    assert!(!pending.undetermined);
    assert!(!draft.impacts.is_empty());
    let sections: BTreeSet<_> = draft
        .impacts
        .iter()
        .map(|impact| impact.part.clone().expect("a named part"))
        .collect();
    assert!(
        sections.contains("Premises and evidence"),
        "the premise's part: {sections:?}"
    );
    for impact in &draft.impacts {
        assert_eq!(impact.cause, CONCEPT_CAUSE);
        assert_eq!(impact.draft_version, 1);
        // The correction is a recorded change with its own S-09 row, and the
        // reconsideration of the official record the draft used is open.
        assert!(impact.change_topic_version.is_some());
        assert_eq!(
            impact.reconsideration.as_ref().map(|row| row.number),
            Some(1)
        );
    }
    assert!(!has_uuid(&json(&reads[0])), "no identifier on the wire");

    // S-09 lists the same parts on the row the S-10 link names.
    let review = f.impact_read(C).await;
    let row = review
        .changes
        .iter()
        .find(|change| change.concept_correction.is_some())
        .expect("the concept correction row");
    assert_eq!(
        Some(row.topic_version),
        draft.impacts[0].change_topic_version
    );
    assert_eq!(row.generated_drafts, draft.impacts);

    // Updating renders the reached parts again and clears the impact of the
    // new draft; the base keeps its fact.
    let events = f.store.event_count();
    let receipt = f.update_as(C).await.expect("update");
    assert_eq!(receipt.version, 2);
    assert_eq!(f.store.event_count(), events + 1);
    let after = f.read(OWNER).await;
    assert!(
        after.drafts[0].impacts.is_empty(),
        "the new draft is current"
    );
    assert_eq!(after.drafts[0].standing, DraftStandingWire::Current);
    assert_eq!(after.drafts[1].impacts.len(), draft.impacts.len());
}

#[tokio::test]
async fn a_correction_that_reaches_no_decision_marks_only_the_part_and_makes_no_row() {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    // U disputes P but is no premise or dependency: outside every premise chain.
    f.linked_concept(B, ideapot_wire::LinkTargetKindWire::Claim, Some(U_TEXT))
        .await;
    let topic = f.topic_version_now();
    let events = f.store.event_count();
    f.correct_concept(B, 1).await;
    assert_eq!(f.topic_version_now(), topic, "no context advance");
    assert_eq!(f.store.event_count(), events + 1, "the concept stream only");
    for viewer in [OWNER, C] {
        let read = f.read(viewer).await;
        let draft = &read.drafts[0];
        let pending = draft.pending.as_ref().expect("the part to update");
        assert_eq!(
            pending
                .parts
                .iter()
                .map(|part| part.heading.as_str())
                .collect::<Vec<_>>(),
            ["Open dissent and unresolved points"]
        );
        assert!(!pending.undetermined);
        let [impact] = draft.impacts.as_slice() else {
            panic!("one part: {:?}", draft.impacts)
        };
        assert_eq!(impact.cause, CONCEPT_CAUSE);
        assert_eq!(
            impact.part.as_deref(),
            Some("Open dissent and unresolved points")
        );
        assert_eq!(impact.change_topic_version, None, "no S-09 row");
        assert_eq!(impact.reconsideration, None);
        assert!(!has_uuid(&json(&read)));
    }
    let review = f.impact_read(OWNER).await;
    assert!(review.changes.is_empty(), "no row, no reconsideration");
    // The update renders only the reached part.
    let first = f.body_of(1);
    f.update_as(C).await.expect("update");
    let (old, new) = (section_texts(&first), section_texts(&f.body_of(2)));
    assert_eq!(new[..3], old[..3]);
    assert_eq!(new[4], old[4]);
    let read = f.read(OWNER).await;
    assert!(read.drafts[0].impacts.is_empty());
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
}

#[tokio::test]
async fn a_link_to_the_official_record_names_no_part_and_a_correction_before_the_draft_is_no_impact(
) {
    // Corrected before the draft was generated: nothing to reach.
    let f = Fixture::officialized().await;
    f.linked_concept(B, ideapot_wire::LinkTargetKindWire::Claim, Some(P_TEXT))
        .await;
    f.correct_concept(B, 1).await;
    f.generate_prd(A).await;
    let read = f.read(OWNER).await;
    assert!(read.drafts[0].impacts.is_empty());
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);

    // The official record the draft was rendered from is linked: the draft is
    // reached without a part.
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.linked_concept(B, ideapot_wire::LinkTargetKindWire::Official, None)
        .await;
    f.correct_concept(B, 1).await;
    let read = f.read(OWNER).await;
    let draft = &read.drafts[0];
    assert!(draft
        .pending
        .as_ref()
        .is_some_and(|pending| pending.undetermined));
    assert!(
        draft
            .impacts
            .iter()
            .all(|impact| impact.part.is_none() && impact.cause == CONCEPT_CAUSE),
        "{:?}",
        draft.impacts
    );
    assert!(!draft.impacts.is_empty());
    // An undetermined scope is never updated.
    let events = f.store.event_count();
    assert!(f.update_as(A).await.is_err());
    assert_eq!(f.store.event_count(), events);
}

#[tokio::test]
async fn a_claim_and_the_official_record_linked_together_name_the_part_and_leave_the_draft_undetermined(
) {
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.linked_concept(B, ideapot_wire::LinkTargetKindWire::Claim, Some(P_TEXT))
        .await;
    f.link_meaning(B, ideapot_wire::LinkTargetKindWire::Official, None)
        .await;
    f.correct_concept(B, 1).await;
    let read = f.read(OWNER).await;
    let draft = &read.drafts[0];
    // The claim names its parts; the official record the draft was rendered
    // from reaches the draft as a whole, so one undetermined row stands
    // beside them (an undetermined scope is never updated).
    assert!(draft.impacts.iter().any(|impact| impact.part.is_some()));
    assert_eq!(
        draft
            .impacts
            .iter()
            .filter(|impact| impact.part.is_none())
            .count(),
        1
    );
    assert!(draft
        .impacts
        .iter()
        .all(|impact| impact.cause == CONCEPT_CAUSE));
    assert!(draft
        .pending
        .as_ref()
        .is_some_and(|pending| pending.undetermined && !pending.parts.is_empty()));
    assert!(f.update_as(A).await.is_err());
}

#[tokio::test]
async fn a_generated_stream_that_cannot_be_folded_makes_the_assessment_unavailable_never_none() {
    use ideapot_application::{
        canonicalize, ArtifactVersionOfficialMarked, EventHeader, ExpectedStreamVersion,
        GeneratedArtifactKind, IdPort, IdempotencyRecord,
    };
    let f = Fixture::officialized().await;
    f.generate_prd(A).await;
    f.linked_concept(B, ideapot_wire::LinkTargetKindWire::Claim, Some(P_TEXT))
        .await;
    f.correct_concept(B, 1).await;
    // A mark of a version no draft has: the stored stream no longer folds.
    let event = DomainEvent::GeneratedArtifact(
        GeneratedArtifactEvent::ArtifactVersionOfficialMarked(ArtifactVersionOfficialMarked {
            topic_id: f.topic,
            kind: GeneratedArtifactKind::Prd,
            version: 9,
            marked_by: id(A),
            marked_topic_version: 1,
        }),
    );
    let key = f.command();
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: f.generated_stream(),
                version: f.stream_len(f.generated_stream()),
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: key,
                    correlation_id: key,
                    actor: human(A).actor,
                    recorded_at: 1,
                    stream_id: f.generated_stream(),
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(A),
                    command_type: "SeedRawMark".into(),
                    scope_marker: f.topic.to_string(),
                    key,
                },
                request_digest: [8; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("the raw mark commits");
    let read = ideapot_application::ConceptService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    )
    .read_reflected(id(OWNER), f.topic)
    .await
    .expect("S-06 still reads")
    .0;
    let impact = read.concepts[0].meanings[0]
        .current
        .correction_impact
        .as_ref()
        .expect("the correction impact");
    assert!(impact.generated_drafts_unavailable, "never read as none");
    assert!(impact.generated_drafts.is_empty());
    assert_eq!(impact.claims.len(), 1, "the reach itself is still derived");
}

/// Commits, directly, an online material `registrant` registered whose fetch
/// failed: registrant-only, an empty body, no source revision and only the
/// failure on its source, the way the connector records it.
async fn commit_unconfirmed_online_material(f: &Fixture, registrant: u128, title: &str) -> Uuid {
    use ideapot_application::{
        canonicalize, ConnectorIssue, ConnectorKind, ConnectorSource, ContentWrite, EventHeader,
        ExpectedStreamVersion, IdPort, IdempotencyRecord, MaterialAudience, MaterialRegistered,
        SourceBoundary,
    };
    let fresh = || ContentRef {
        content_id: f.ids.next_uuid(),
        version: 1,
    };
    let material = f.ids.next_uuid();
    let (title_ref, body_ref, location_ref, provider_ref) = (fresh(), fresh(), fresh(), fresh());
    let registration = MaterialRegistered {
        schema_version: 1,
        material_id: material,
        topic_id: f.topic,
        title: title_ref.clone(),
        body: body_ref.clone(),
        original_location: Some(location_ref.clone()),
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(registrant),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: provider_ref.clone(),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: None,
            format: None,
            body_sha256: None,
            issue: Some(ConnectorIssue::NotFound),
            revision: None,
            grant: None,
            git: None,
            conversation: None,
        }),
    };
    assert!(
        registration.connector_is_consistent(),
        "a well-formed source"
    );
    assert!(registration.is_unconfirmed());
    let event = DomainEvent::MaterialRegistered(registration);
    let key = f.command();
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: 0,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: key,
                    correlation_id: key,
                    actor: human(registrant).actor,
                    recorded_at: 1,
                    stream_id: material,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![
                ContentWrite {
                    reference: title_ref,
                    body: title.into(),
                },
                ContentWrite {
                    reference: body_ref,
                    body: String::new(),
                },
                ContentWrite {
                    reference: location_ref,
                    body: "http://connector-fake:8090/docs/missing.md".into(),
                },
                ContentWrite {
                    reference: provider_ref,
                    body: "Fake team docs".into(),
                },
            ],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(registrant),
                    command_type: "SeedOnlineMaterial".into(),
                    scope_marker: material.to_string(),
                    key,
                },
                request_digest: [9; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("the online material commits");
    material
}

#[tokio::test]
async fn unconfirmed_online_material_is_not_a_generated_artifact_input() {
    const ONLINE_TITLE: &str = "Missing web page";
    let f = Fixture::new().await;
    // zara (related) registers the failed fetch; the owner's Pilot log is the
    // confirmed Topic members control premise P cites.
    let online = commit_unconfirmed_online_material(&f, A, ONLINE_TITLE).await;
    assert!(
        f.snapshot().await.events.iter().any(|recorded| matches!(
            &recorded.event,
            DomainEvent::MaterialRegistered(event) if event.material_id == online
        )),
        "the online material is in the topic's snapshot"
    );
    f.propose(vec![f.p]).await;
    f.officialize(1).await;
    // The registrant generates: the viewer the input filter judges is the one
    // member who may see the online material.
    let receipt = f.generate_prd(A).await;
    assert_eq!(receipt.version, 1);
    let drafts = drafts_of(&f);
    let [draft] = drafts.as_slice() else {
        panic!("exactly one draft")
    };
    let body = f.store.content(&draft.body).unwrap();
    // The confirmed control is still an input: no empty evidence, no
    // "Unconfirmed" in its place.
    assert!(
        body.contains(&format!(
            "> {P_TEXT}\n  - Evidence: {MATERIAL_TITLE} (version 1)\n"
        )),
        "{body}"
    );
    let evidence: Vec<_> = draft
        .lineage
        .iter()
        .filter(|entry| entry.source == LineageSource::Evidence)
        .map(|entry| entry.source_id)
        .collect();
    assert_eq!(evidence, vec![Some(f.material)], "only the Pilot log");
    // The unconfirmed online material leaves no trace in the draft.
    assert!(draft
        .lineage
        .iter()
        .all(|entry| entry.source_id != Some(online)));
    assert!(!json(&draft.lineage).contains(&online.to_string()));
    for text in [ONLINE_TITLE, "connector-fake", "Fake team docs"] {
        assert!(!body.contains(text), "{text}");
    }
    // Neither the registrant nor another member reads it on S-10; every
    // member reads the same current draft with the control's evidence.
    let reference = json(&normalized(f.read(A).await));
    for viewer in [OWNER, B, C] {
        assert_eq!(json(&normalized(f.read(viewer).await)), reference);
    }
    let read = f.read(C).await;
    assert_eq!(read.drafts.len(), 1);
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
    assert!(read.drafts[0]
        .body
        .as_deref()
        .is_some_and(|text| text.contains(MATERIAL_TITLE)));
    assert!(!reference.contains(ONLINE_TITLE) && !reference.contains("connector-fake"));
    assert!(!has_uuid(&reference));
}

/// Commits, directly, version 2 of the Topic members material `material`
/// that `reviser` revises with a scanned PDF whose extraction is unconfirmed
/// (a page without text), the way the attachment path records it.
async fn commit_unconfirmed_pdf_revision(f: &Fixture, material: Uuid, reviser: u128) {
    use ideapot_application::{
        canonicalize, BlobKey, BlobRef, ContentWrite, EventHeader, ExpectedStreamVersion,
        ExtractionIssue, ExtractionState, IdPort, IdempotencyRecord, InputChannel,
        MaterialAttachment, MaterialRevised, PDF_MEDIA_TYPE,
    };
    let fresh = || ContentRef {
        content_id: f.ids.next_uuid(),
        version: 1,
    };
    let (body_ref, reason_ref) = (fresh(), fresh());
    let attachment = MaterialAttachment {
        channel: InputChannel::Pdf,
        blob: BlobRef::of(BlobKey(f.ids.next_uuid()), b"%PDF-1.4\n%%EOF\n"),
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::PageWithoutText),
    };
    assert!(attachment.is_unconfirmed(), "an unconfirmed extraction");
    let event = DomainEvent::MaterialRevised(MaterialRevised {
        schema_version: 1,
        material_id: material,
        topic_id: f.topic,
        version: 2,
        body: body_ref.clone(),
        reason: reason_ref.clone(),
        revised_by: id(reviser),
        attachment: Some(attachment),
        connector: None,
    });
    let key = f.command();
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: f.stream_len(material),
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: key,
                    correlation_id: key,
                    actor: human(reviser).actor,
                    recorded_at: 1,
                    stream_id: material,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![
                ContentWrite {
                    reference: body_ref,
                    body: String::new(),
                },
                ContentWrite {
                    reference: reason_ref,
                    body: "New scan".into(),
                },
            ],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(reviser),
                    command_type: "SeedUnconfirmedPdf".into(),
                    scope_marker: material.to_string(),
                    key,
                },
                request_digest: [10; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("the unconfirmed PDF revision commits");
}

#[tokio::test]
async fn unconfirmed_pdf_material_is_not_a_generated_artifact_input() {
    const SCAN_TITLE: &str = "Scanned floor plan";
    const R_TEXT: &str = "The floor plan fits the pilot";
    let f = Fixture::new().await;
    // An otherwise eligible input: the owner's Topic members material, cited
    // by premise R while its version 1 was confirmed. The Pilot log premise P
    // cites is the confirmed Topic members control.
    let scan = f.register(OWNER, SCAN_TITLE, "Topic members").await;
    let r = f
        .record_claim(
            OWNER,
            R_TEXT,
            UNCERTAIN,
            None,
            vec![MaterialCitationWire {
                material_id: scan,
                version: 1,
            }],
        )
        .await;
    f.propose(vec![f.p, r]).await;
    f.officialize(1).await;
    // Its current version becomes an unconfirmed PDF extraction; nothing else
    // about it changes (same audience, registrant, topic; not withdrawn).
    commit_unconfirmed_pdf_revision(&f, scan, OWNER).await;
    assert!(
        f.snapshot().await.events.iter().any(|recorded| matches!(
            &recorded.event,
            DomainEvent::MaterialRevised(event)
                if event.material_id == scan
                    && event.version == 2
                    && event.attachment.as_ref().is_some_and(|a| a.is_unconfirmed())
        )),
        "the unconfirmed revision is in the topic's snapshot"
    );

    let receipt = f.generate_prd(A).await;
    assert_eq!(receipt.version, 1);
    let drafts = drafts_of(&f);
    let [draft] = drafts.as_slice() else {
        panic!("exactly one draft")
    };
    let body = f.store.content(&draft.body).unwrap();
    // The control is still evidence; R, citing only the unconfirmed material,
    // has none.
    assert!(
        body.contains(&format!(
            "> {P_TEXT}\n  - Evidence: {MATERIAL_TITLE} (version 1)\n"
        )),
        "{body}"
    );
    assert!(
        body.contains(&format!("> {R_TEXT}\n  - Evidence: Unconfirmed\n")),
        "{body}"
    );
    assert!(!body.contains(SCAN_TITLE), "{body}");
    let evidence: Vec<_> = draft
        .lineage
        .iter()
        .filter(|entry| entry.source == LineageSource::Evidence)
        .map(|entry| entry.source_id)
        .collect();
    assert_eq!(evidence, vec![Some(f.material)], "only the Pilot log");
    assert!(draft
        .lineage
        .iter()
        .all(|entry| entry.source_id != Some(scan)));
    // Every member reads the same current draft without the scan.
    let reference = json(&normalized(f.read(A).await));
    for viewer in [OWNER, B, C] {
        assert_eq!(json(&normalized(f.read(viewer).await)), reference);
    }
    let read = f.read(C).await;
    assert_eq!(read.drafts.len(), 1);
    assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
    assert!(!reference.contains(SCAN_TITLE));
}

/// A draft recorded against the version of a claim that cited a connector
/// material stays unreadable after a later review dropped the citation: the
/// claim is judged as the entry recorded it, not only as it stands now.
#[tokio::test]
async fn a_historical_draft_built_on_a_connector_citing_claim_version_stays_unreadable() {
    let f = Fixture::new().await;
    let doc = Uuid::from_u128(0xC011_0003);
    ideapot_application::testkit::connector_stub::seed_connector_material(
        f.store.as_ref(),
        f.store.as_ref(),
        f.topic,
        doc,
        id(A),
        "HISTORICAL_DOC_TITLE",
        "Connector body",
    )
    .await;
    let k = f
        .record_claim(
            A,
            "HISTORICAL_CLAIM_BODY",
            UNCERTAIN,
            None,
            vec![MaterialCitationWire {
                material_id: doc,
                version: 1,
            }],
        )
        .await;
    let recorded_event = f
        .store
        .events()
        .into_iter()
        .find_map(|record| match &record.event {
            DomainEvent::ClaimRecorded(e) if e.claim_id == k => Some(record.header.event_id),
            _ => None,
        })
        .expect("the claim's recording");
    f.propose(vec![f.p]).await;
    f.officialize(1).await;
    f.generate_prd(A).await;
    let body = f.store.content(&drafts_of(&f)[0].body).unwrap();
    let (version, _) = f.claim_facts(k);
    f.workbench(
        OWNER,
        WorkbenchActionWire::ReviewClaim {
            claim_id: k,
            version,
            condition: None,
            state: UNCERTAIN.into(),
            evidence: Vec::new(),
            result: "Checked again".into(),
            interprets: None,
        },
    )
    .await
    .expect("review");
    commit_raw_draft(&f, &body, |mut lineage| {
        use ideapot_application::{DraftSection, LineageEntry};
        let at = lineage.partition_point(|entry| entry.section <= DraftSection::OpenDissent);
        lineage.insert(
            at,
            LineageEntry {
                section: DraftSection::OpenDissent,
                source: LineageSource::ConditionalClaim,
                event_id: recorded_event,
                content: None,
                source_id: Some(k),
                related_id: None,
                version: Some(1),
                state: None,
                member: None,
                statement: None,
            },
        );
        lineage
    })
    .await;
    let read = f.read(C).await;
    let newest = read
        .drafts
        .iter()
        .max_by_key(|draft| draft.version)
        .unwrap();
    assert_eq!(newest.standing, DraftStandingWire::SourceUnavailable);
    assert!(newest.body.is_none());
}

/// A claim citing the registrant's connector material, made a premise of the
/// official wording, leaves no text in the generated draft: neither its body
/// nor the material's title, and no lineage entry names either. A draft
/// recorded earlier with that material as evidence is unreadable, whatever
/// its text says.
#[tokio::test]
async fn a_draft_never_embeds_records_resting_on_a_connector_material() {
    const CONNECTOR_TITLE: &str = "CONNECTOR_DOC_TITLE";
    const K_TEXT: &str = "CONNECTOR_CLAIM_BODY";
    let f = Fixture::new().await;
    let doc = Uuid::from_u128(0xC011_0002);
    ideapot_application::testkit::connector_stub::seed_connector_material(
        f.store.as_ref(),
        f.store.as_ref(),
        f.topic,
        doc,
        id(A),
        CONNECTOR_TITLE,
        "Connector body",
    )
    .await;
    let k = f
        .record_claim(
            A,
            K_TEXT,
            UNCERTAIN,
            None,
            vec![MaterialCitationWire {
                material_id: doc,
                version: 1,
            }],
        )
        .await;
    f.propose(vec![f.p, k]).await;
    f.officialize(1).await;
    f.generate_prd(A).await;
    let drafts = drafts_of(&f);
    let [draft] = drafts.as_slice() else {
        panic!("exactly one draft")
    };
    let body = f.store.content(&draft.body).unwrap();
    assert!(body.contains(P_TEXT), "the ordinary premise stays: {body}");
    assert!(!body.contains(K_TEXT) && !body.contains(CONNECTOR_TITLE));
    assert!(draft.lineage.iter().all(|entry| {
        entry.source_id != Some(k) && entry.source_id != Some(doc) && entry.related_id != Some(k)
    }));
    let reference = json(&normalized(f.read(A).await));
    for viewer in [OWNER, B, C] {
        assert_eq!(json(&normalized(f.read(viewer).await)), reference);
    }
    assert!(!reference.contains(K_TEXT) && !reference.contains(CONNECTOR_TITLE));
    assert_eq!(
        f.read(C).await.drafts[0].standing,
        DraftStandingWire::Current
    );

    // A draft recorded before the exclusion, with the connector material as
    // evidence, is not shown to any member.
    commit_raw_draft(&f, &body, |mut lineage| {
        use ideapot_application::{DraftSection, LineageEntry};
        let event_id = lineage[0].event_id;
        let at =
            lineage.partition_point(|entry| entry.section <= DraftSection::PremisesAndEvidence);
        lineage.insert(
            at,
            LineageEntry {
                section: DraftSection::PremisesAndEvidence,
                source: LineageSource::Evidence,
                event_id,
                content: None,
                source_id: Some(doc),
                related_id: None,
                version: Some(1),
                state: None,
                member: None,
                statement: None,
            },
        );
        lineage
    })
    .await;
    for viewer in [OWNER, C] {
        let read = f.read(viewer).await;
        assert_eq!(read.drafts[0].version, 2);
        assert_eq!(
            read.drafts[0].standing,
            DraftStandingWire::SourceUnavailable,
            "viewer {viewer}"
        );
        assert!(read.drafts[0].body.is_none(), "viewer {viewer}");
    }
}
