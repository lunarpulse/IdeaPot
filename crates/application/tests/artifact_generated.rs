// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 generated PRD drafts (epic 7 entry 1) against the in-memory ledger:
//! any current topic member generates one draft from the current official
//! content in one atomic batch (body, one `DraftGenerated` event on the
//! topic's generated stream, receipt); the raw kind is validated before any
//! port call; replays come only after the current-member check; stale
//! expected versions and anything that changed the topic after the judgement
//! conflict; every member reads the same drafts with standing and lineage;
//! protected inputs (Only me, partially shared) never leave a trace.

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
    officialize_decision,
    ports::topic::TopicListSnapshot,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, AiSessionReadPort, ArtifactPorts, ArtifactService,
    AttentionReadPorts, AttentionService, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ContentRef, ContentStorePort, DomainEvent, DraftSection,
    GenerateArtifactRequest, GeneratedArtifactEvent, IdempotencyKey, LineageSource,
    MembershipAction, MembershipRequest, OfficializeDecisionRequest, OpenTopicRequest, PortError,
    Principal, RecordedDomainEvent, SharingService, TopicAccessSnapshot, TopicCommandPorts,
    TopicListItem, TopicListPort, TopicSnapshotGuard, UnderstandingReads, Uuid,
    WorkbenchCommandPorts, WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    artifact::{ArtifactsWire, DraftStandingWire},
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
const NO_OFFICIAL: &str = "Official content is required before generating a PRD draft.";
const NOT_PERSON: &str = "Only a person can generate an artifact draft.";
const KIND_EMPTY: &str = "Choose the kind of artifact to generate.";
const KIND_CONTROL: &str = "Remove control characters from the artifact kind.";
const KIND_UNSUPPORTED: &str = "Only a PRD draft can be generated.";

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

fn invalid(reason: &str) -> WorkbenchError {
    WorkbenchError::Invalid(reason.into())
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
                    version: snapshot.facts.version,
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
        ("ux", KIND_UNSUPPORTED),
        ("architecture", KIND_UNSUPPORTED),
        ("prd prd", KIND_UNSUPPORTED),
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
