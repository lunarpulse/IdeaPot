// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Artifact and handoff attention (epic 7 entry 11) against the in-memory
//! ledger: the latest draft that needs review (K-A), an export whose delivery
//! is not recorded (K-P) and a delivered version that no longer matches the
//! topic (K-D) are derived on every read from one authorized snapshot, never
//! stored, never clock-driven, and never carry a title, a purpose, a reason,
//! an excerpt or an identifier. The expected keys, sentences and links are
//! written independently of the service; the judgements are compared with the
//! S-10 reads of the same ledger.
//!
//! The fixture is a copy of the helpers of `tests/delivery_export.rs` so the
//! targets stay independent.

use async_trait::async_trait;
use ideapot_application::ports::topic::TopicListSnapshot;
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    inspection::contains_uuid as has_uuid,
};
use ideapot_application::*;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    artifact::{artifact_kind_value, ArtifactsWire, DraftStandingWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    AttentionCategoryWire as Category, AttentionImportanceWire as Importance, AttentionItemWire,
    AttentionLinkWire, AttentionListWire, AttentionScreenWire as Screen, BundleArtifactKindV1,
    ConceptSourceChoiceWire, HandoffItemWire, HandoffMeaningWire, HandoffPreviewRequestWire,
    HandoffPreviewWire, HandoffSelectionWire, ImpactReviewWire, MaterialCitationWire,
    MeaningEndWire, NotificationDeliveryWire as Delivery, RelationTypeWire, WorkbenchActionWire,
    WorkbenchCommandWire,
};
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

const OWNER: u128 = 1;
/// Related member `zara`; exports.
const A: u128 = 2;
/// Related member `mina`.
const B: u128 = 3;
/// Member `yuna`, not related; confirms a delivery.
const C: u128 = 4;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, A, B, C];
const NOW_MS: i64 = 1_700_000_000_000;
const DAY_MS: i64 = 86_400_000;
/// The UTC midnight starting the day of `NOW_MS`, in microseconds.
const TODAY: i64 = 1_699_920_000_000_000;

const WORDING: &str = "Adopt a written-decision pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
const MATERIAL_TITLE: &str = "Pilot log";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
const U_TEXT: &str = "The office has two floors";
const TARGET: &str = "Implementation agent";
const PURPOSE: &str = "Plan the first slice\nKeep it small";
const INVARIANT: &str = "Keep a rollback path";
const SECRETS: [&str; 12] = [
    WORDING,
    CONDITIONS,
    UNCERTAINTY,
    MATERIAL_TITLE,
    P_TEXT,
    P_CONDITION,
    Q_TEXT,
    U_TEXT,
    TARGET,
    "Plan the first slice",
    INVARIANT,
    "A billing entity",
];

const REVIEW: &str = "artifact_draft_review_needed";
const CHANGED: &str = "delivered_version_changed";
const PENDING: &str = "delivery_confirmation_pending";
const REVIEW_IMPACT: &str = "It is the latest PRD draft of this topic. It is a draft, not the team's agreement or the official content, and it describes an earlier context until it is updated.";
const REVIEW_ACTION: &str = "Compare the affected parts with the current context, then update the draft or generate a new one.";
const CHANGED_IMPACT: &str = "The recipient still has the delivered version. IdeaPot did not notify anyone outside and cannot recall or change copies already given.";
const CHANGED_ACTION: &str = "Review the changes in the delivery record. If the recipient needs the current version, prepare a re-delivery; nothing is sent automatically.";
const PENDING_IMPACT: &str = "Exported is not delivered. IdeaPot does not send the file and does not know whether the recipient has it.";
const PENDING_ACTION: &str = "If you gave this file to the recipient, record its delivery. If you did not, nothing else is needed.";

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

fn handle_of(member: u128) -> &'static str {
    match member {
        OWNER => "owner",
        A => "zara",
        B => "mina",
        C => "yuna",
        _ => "ghost",
    }
}

fn official(version: u64) -> HandoffItemWire {
    HandoffItemWire::OfficialRecord {
        official_version: version,
    }
}

fn prd(version: u64) -> HandoffItemWire {
    HandoffItemWire::ArtifactDraft {
        artifact_kind: BundleArtifactKindV1::Prd,
        version,
    }
}

fn concept(concept: u64, meanings: &[(u64, u64)]) -> HandoffItemWire {
    HandoffItemWire::Concept {
        concept,
        meanings: meanings
            .iter()
            .map(|(meaning, version)| HandoffMeaningWire {
                meaning: *meaning,
                version: *version,
            })
            .collect(),
    }
}

fn relation(relation: u64, version: u64) -> HandoffItemWire {
    HandoffItemWire::Relation { relation, version }
}

fn yes(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: true,
    }
}

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

fn mine(list: &AttentionListWire) -> Vec<AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| {
            item.links
                .iter()
                .any(|link| matches!(link.screen, Screen::Artifacts | Screen::Handoff))
        })
        .cloned()
        .collect()
}

/// The independent item key oracle (`attention-item-v1`).
fn key(kind: &str, topic: Uuid, subject: Uuid, revision: Uuid) -> String {
    let mut hash = Sha256::new();
    hash.update(b"attention-item-v1");
    hash.update(kind.as_bytes());
    hash.update([0]);
    hash.update(topic.as_bytes());
    hash.update(subject.as_bytes());
    hash.update(revision.as_bytes());
    AttentionItemKey(hash.finalize().into()).to_hex()
}

/// A related member's draft items are exactly what S-10 asks of the newest
/// draft of each kind: its standing says review needed or it has pending parts
/// (S-10's own reading; a draft whose source is unavailable asks nothing).
async fn assert_parity(f: &Fixture, viewer: u128) {
    let wire = f.artifacts(viewer).await;
    let asked: BTreeSet<String> = wire
        .drafts
        .iter()
        .filter(|draft| !draft.superseded)
        .filter(|draft| draft.standing != DraftStandingWire::SourceUnavailable)
        .filter(|draft| {
            draft.standing == DraftStandingWire::ReviewNeeded || draft.pending.is_some()
        })
        .map(|draft| draft.kind.clone())
        .collect();
    let told: BTreeSet<String> = f
        .items(viewer)
        .await
        .iter()
        .filter(|item| {
            item.links
                .iter()
                .any(|link| link.screen == Screen::Artifacts)
        })
        .map(|item| item.reason.split(' ').next().unwrap().to_string())
        .collect();
    assert_eq!(told, asked);
}

fn artifacts_link(label: &str, anchor: &str) -> AttentionLinkWire {
    AttentionLinkWire {
        label: label.into(),
        anchor: anchor.into(),
        screen: Screen::Artifacts,
    }
}

fn handoff_link(label: &str, export: u64) -> AttentionLinkWire {
    AttentionLinkWire {
        label: label.into(),
        anchor: format!("handoff-record-{export}"),
        screen: Screen::Handoff,
    }
}

fn impact_link(topic_version: u64) -> AttentionLinkWire {
    AttentionLinkWire {
        label: "Review the impact (S-09)".into(),
        anchor: format!("impact-change-v{topic_version}"),
        screen: Screen::Impact,
    }
}

fn assert_item(
    item: &AttentionItemWire,
    expected_key: &str,
    since: i64,
    links: &[AttentionLinkWire],
) {
    assert_eq!(item.item_key, expected_key);
    assert_eq!(item.category, Category::ChangesAffectingMe);
    assert_eq!(item.importance, Importance::Normal);
    assert_eq!(item.since_micros, since);
    assert_eq!(item.topic_title, "Pilot");
    assert_eq!(item.links, links);
    assert!(item.premise.is_none() && item.conditions.is_none());
    assert!(!item.read);
    assert!(item.announce);
}

/// No identifier but the topic's, and none of the topic's private or derived
/// texts, in any item of this entry.
fn assert_private(list: &AttentionListWire) {
    for item in mine(list) {
        let json = serde_json::to_string(&item)
            .unwrap()
            .replace(&item.topic_id.to_string(), "TOPIC");
        assert!(!has_uuid(&json), "{json}");
        for secret in SECRETS {
            assert!(!json.contains(secret), "{secret}: {json}");
        }
    }
}

fn expected_parts(wire: &ArtifactsWire, kind: &str, version: u64) -> Option<String> {
    let draft = wire
        .drafts
        .iter()
        .find(|draft| draft.kind == kind && draft.version == version)
        .expect("the draft");
    if draft.impacts.is_empty() {
        return None;
    }
    let order = [
        "Official decision",
        "Conditions and uncertainty",
        "Premises and evidence",
        "Open dissent and unresolved points",
        "Unconfirmed",
    ];
    let mut named: Vec<&str> = draft
        .impacts
        .iter()
        .filter_map(|impact| impact.part.as_deref())
        .collect();
    named.sort_by_key(|heading| order.iter().position(|known| known == heading).unwrap());
    named.dedup();
    if draft.impacts.iter().any(|impact| impact.part.is_none()) {
        named.push("an undetermined part");
    }
    Some(named.join(", "))
}

fn review_reason(kind: &str, version: u64, parts: Option<&str>) -> String {
    match parts {
        Some(parts) => format!(
            "{kind} draft v{version} needs review. Recorded changes since it was generated reach: {parts}."
        ),
        None => format!(
            "{kind} draft v{version} needs review. A source it was generated from changed since."
        ),
    }
}

fn everything_at(meaning_version: u64) -> Vec<HandoffSelectionWire> {
    vec![
        yes(official(1)),
        yes(prd(1)),
        yes(concept(1, &[(1, meaning_version)])),
        yes(concept(2, &[(2, 1)])),
        yes(relation(1, 1)),
    ]
}

fn without_concepts() -> Vec<HandoffSelectionWire> {
    vec![yes(official(1)), yes(prd(1))]
}

// ── Ports ─────────────────────────────────────────────────────────────────

struct Topics {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(&self, _viewer: Uuid) -> Result<TopicListSnapshot, PortError> {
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
        Ok((listed, LedgerPosition(self.store.event_count() as u64)))
    }
}

/// Counts every full snapshot and light access snapshot of one read.
struct Reads {
    store: Arc<MemoryCommitPort>,
    snapshots: AtomicUsize,
    access: AtomicUsize,
}

impl Reads {
    fn new(store: &Arc<MemoryCommitPort>) -> Arc<Self> {
        Arc::new(Self {
            store: store.clone(),
            snapshots: AtomicUsize::new(0),
            access: AtomicUsize::new(0),
        })
    }

    fn counts(&self) -> (usize, usize) {
        (
            self.snapshots.load(Ordering::SeqCst),
            self.access.load(Ordering::SeqCst),
        )
    }
}

#[async_trait]
impl WorkbenchReadPort for Reads {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic).await
    }
}

#[async_trait]
impl AccessReadPort for Reads {
    async fn topic_access_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.access.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic).await
    }

    async fn topic_access_snapshots(
        &self,
        viewer: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(viewer).await
    }
}

/// Reads through, except one reference whose read fails.
struct Failing {
    store: Arc<MemoryCommitPort>,
    failing: ContentRef,
}

#[async_trait]
impl ContentStorePort for Failing {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if *reference == self.failing {
            return Err(PortError::Unavailable("injected".into()));
        }
        self.store.get(reference).await
    }
    async fn attachment(
        &self,
        material: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.store.attachment(material, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.store.claim_expired_reservations(now, limit).await
    }
    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
}

// ── The fixture ──────────────────────────────────────────────────────────

/// Owner (not related), related members A and B, member C (not related); the
/// owner's Topic members material "Pilot log"; claims P (a conditional
/// assumption citing the material), Q and U, `P DependsOn Q`, `U Disputes P`;
/// wording 1 with premise P officialized. `seed` adds the owner's concepts and
/// relation.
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
        f.topic = f.open().await;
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
                "Conditional assumption",
                Some(P_CONDITION),
                vec![MaterialCitationWire {
                    material_id: f.material,
                    version: 1,
                }],
            )
            .await;
        f.q = f
            .record_claim(OWNER, Q_TEXT, "Uncertainty", None, Vec::new())
            .await;
        f.u = f
            .record_claim(OWNER, U_TEXT, "If premise", None, Vec::new())
            .await;
        f.relate(f.p, f.q, "Depends on").await;
        f.relate(f.u, f.p, "Disputes").await;
        f.propose(vec![f.p]).await;
        f.officialize(1).await;
        f
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn open(&self) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: self.command(),
                title: "Pilot".into(),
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
    ) -> ideapot_wire::WorkbenchResultWire {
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
        .expect("workbench command")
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
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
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
        .await;
    }

    async fn withdraw_material(&self, material: Uuid) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: material,
                reason: "Wrong file".into(),
            },
        )
        .await;
    }

    async fn understand(&self, who: u128, action: UnderstandingActionWire) -> Uuid {
        handle_understanding(
            self.store.as_ref(),
            ideapot_application::UnderstandingReads {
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
            &self.ports(),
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

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    async fn generate(&self, who: u128, kind: &str) {
        let read = self.artifacts(who).await;
        generate_artifact(
            &ArtifactPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            GenerateArtifactRequest {
                topic_id: self.topic,
                command_id: self.command(),
                kind: kind.into(),
                topic_version: read.topic_version,
                official_version: read.official_stream_version,
                generated_version: read.generated_version,
            },
        )
        .await
        .expect("generated");
    }

    async fn create(
        &self,
        who: u128,
        term: &str,
        text: &str,
        sources: Vec<ConceptSourceChoiceWire>,
        candidate_snapshot: u64,
    ) {
        create_concept(
            &self.ports(),
            &human(who),
            CreateConceptRequest {
                topic_id: self.topic,
                command_id: self.command(),
                term: term.into(),
                text: text.into(),
                candidate_snapshot,
                sources,
            },
        )
        .await
        .expect("concept created");
    }

    async fn correct(&self, who: u128, target: (u64, u64, u64), text: &str) {
        correct_meaning(
            &self.ports(),
            &human(who),
            CorrectMeaningRequest {
                topic_id: self.topic,
                command_id: self.command(),
                concept: target.0,
                meaning: target.1,
                version: target.2,
                text: text.into(),
                reason: "Clearer".into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("meaning corrected");
    }

    async fn relate_meanings(&self, from: MeaningEndWire, to: MeaningEndWire) {
        record_relation(
            &self.ports(),
            &human(OWNER),
            RecordRelationRequest {
                topic_id: self.topic,
                command_id: self.command(),
                from,
                to,
                relation_type: RelationTypeWire::DependsOn,
                condition: String::new(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("relation recorded");
    }

    fn handoff(&self) -> HandoffService {
        HandoffService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn preview(
        &self,
        viewer: u128,
        items: Vec<HandoffSelectionWire>,
    ) -> Result<HandoffPreviewWire, WorkbenchError> {
        self.handoff()
            .preview(
                id(viewer),
                HandoffPreviewRequestWire {
                    topic_id: self.topic,
                    target: TARGET.into(),
                    purpose: PURPOSE.into(),
                    items,
                    redelivers: None,
                },
            )
            .await
    }

    fn export_request(&self, items: Vec<HandoffSelectionWire>, sha: &str) -> ExportHandoffRequest {
        ExportHandoffRequest {
            topic_id: self.topic,
            command_id: self.command(),
            target: TARGET.into(),
            purpose: PURPOSE.into(),
            items,
            bundle_sha256: sha.into(),
            redelivers: None,
        }
    }

    fn handoff_ports(&self) -> HandoffPorts<'_> {
        HandoffPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            access: self.store.as_ref(),
            content: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    async fn export(
        &self,
        who: u128,
        request: ExportHandoffRequest,
    ) -> Result<HandoffExportReceipt, WorkbenchError> {
        export_handoff(&self.handoff_ports(), &human(who), request).await
    }

    fn confirm_request(&self, export: u64, day: i64) -> ConfirmHandoffDeliveryRequest {
        ConfirmHandoffDeliveryRequest {
            topic_id: self.topic,
            command_id: self.command(),
            export,
            delivered_on_micros: day,
            acknowledged: true,
        }
    }

    async fn confirm(
        &self,
        who: u128,
        request: ConfirmHandoffDeliveryRequest,
    ) -> Result<HandoffDeliveryReceipt, WorkbenchError> {
        confirm_handoff_delivery(&self.handoff_ports(), &human(who), request).await
    }
}

impl Fixture {
    /// The owner's concept 1 "Account" (meaning 1), concept 2 "Customer"
    /// (meaning 2) and relation 1 (1 depends on 2).
    async fn seed(&self) {
        self.create(OWNER, "Account", "A billing entity", Vec::new(), 0)
            .await;
        self.create(OWNER, "Customer", "A person who pays", Vec::new(), 0)
            .await;
        self.relate_meanings(end(1, 1, 1), end(2, 2, 1)).await;
    }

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
        .await;
    }

    fn artifact_service(&self) -> ArtifactService {
        ArtifactService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn artifacts(&self, viewer: u128) -> ArtifactsWire {
        self.artifact_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .expect("artifact read")
            .0
    }

    async fn impact(&self, viewer: u128) -> ImpactReviewWire {
        ImpactReviewService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(viewer), self.topic)
        .await
        .expect("impact read")
        .0
    }

    /// Updates the newest draft of the kind `label` names, as `who`.
    async fn update(&self, who: u128, label: &str) {
        let read = self.artifacts(who).await;
        let base_version = read
            .drafts
            .iter()
            .filter(|draft| draft.kind == label)
            .map(|draft| draft.version)
            .max()
            .expect("a draft");
        update_artifact(
            &ArtifactPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            UpdateArtifactRequest {
                topic_id: self.topic,
                command_id: self.command(),
                kind: artifact_kind_value(label).expect("a kind").into(),
                base_version,
                topic_version: read.topic_version,
                official_version: read.official_stream_version,
                generated_version: read.generated_version,
            },
        )
        .await
        .expect("updated");
    }

    /// `who` links meaning 1 of concept 1 (at version 1) to the target `kind`
    /// (a claim by its `text`).
    async fn link_meaning(
        &self,
        who: u128,
        kind: ideapot_wire::LinkTargetKindWire,
        text: Option<&str>,
    ) {
        let read = ConceptService::new(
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
        record_link(
            &self.ports(),
            &human(who),
            RecordLinkRequest {
                topic_id: self.topic,
                command_id: self.command(),
                meaning: end(1, 1, 1),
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

    /// Marks the newest draft of the kind `label` names as an official
    /// artifact, as `who`.
    async fn mark_official(&self, who: u128, label: &str) {
        let read = self.artifacts(who).await;
        let version = read
            .drafts
            .iter()
            .filter(|draft| draft.kind == label)
            .map(|draft| draft.version)
            .max()
            .expect("a draft");
        mark_artifact_official(
            &ArtifactPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            MarkArtifactRequest {
                topic_id: self.topic,
                command_id: self.command(),
                kind: artifact_kind_value(label).expect("a kind").into(),
                version,
                topic_version: read.topic_version,
                official_version: read.official_stream_version,
                generated_version: read.generated_version,
            },
        )
        .await
        .expect("marked");
    }

    /// `who` confirms that reconsideration `number` needs no change, which
    /// closes it.
    async fn close_reconsideration(&self, who: u128, number: u64) {
        confirm_no_change_needed(
            &self.ports(),
            &human(who),
            ConfirmNoChangeRequest {
                topic_id: self.topic,
                command_id: self.command(),
                reconsideration: number,
                topic_version: self.version().await,
                reason: "The decision still holds".into(),
            },
        )
        .await
        .expect("closed");
    }

    fn personal(&self) -> AttentionCommandPorts<'_> {
        AttentionCommandPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    fn read_ports(
        &self,
        reads: &Arc<Reads>,
        content: Arc<dyn ContentStorePort>,
    ) -> AttentionReadPorts<'_> {
        AttentionReadPorts {
            topic_list: Arc::new(Topics {
                store: self.store.clone(),
                topic: self.topic,
            }),
            access: reads.clone(),
            workbench: reads.clone(),
            sessions: Some(self.store.clone() as Arc<dyn AiSessionReadPort>),
            content,
            ledger: self.store.as_ref(),
            clock: self.clock.clone(),
        }
    }

    async fn list_scoped(
        &self,
        viewer: u128,
        scope: Option<Uuid>,
        reads: &Arc<Reads>,
        content: Arc<dyn ContentStorePort>,
    ) -> Result<AttentionListWire, AttentionError> {
        AttentionService {
            ports: self.read_ports(reads, content),
        }
        .read_reflected(&human(viewer), scope)
        .await
        .map(|read| read.0)
    }

    async fn try_list(&self, viewer: u128) -> Result<AttentionListWire, AttentionError> {
        let reads = Reads::new(&self.store);
        self.list_scoped(viewer, Some(self.topic), &reads, self.store.clone())
            .await
    }

    async fn list(&self, viewer: u128) -> AttentionListWire {
        self.try_list(viewer).await.expect("attention list")
    }

    /// The items of this entry the viewer reads, read without any write.
    async fn items(&self, viewer: u128) -> Vec<AttentionItemWire> {
        let events = self.store.event_count();
        let list = self.list(viewer).await;
        assert_eq!(self.store.event_count(), events, "a read writes nothing");
        assert_private(&list);
        mine(&list)
    }

    async fn mark(&self, viewer: u128, keys: Vec<String>) {
        mark_attention_read(
            self.personal(),
            self.read_ports(&Reads::new(&self.store), self.store.clone()),
            &human(viewer),
            Some(self.topic),
            keys,
            self.command(),
        )
        .await
        .expect("marked");
    }

    fn events_where(&self, keep: impl Fn(&DomainEvent) -> bool) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| keep(&recorded.event))
            .collect()
    }

    fn draft_event(&self, number: usize) -> RecordedDomainEvent {
        self.events_where(|event| {
            matches!(
                event,
                DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(_))
            )
        })
        .remove(number)
    }

    fn draft_body(&self, number: usize) -> ContentRef {
        match self.draft_event(number).event {
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft)) => {
                draft.body
            }
            _ => unreachable!("a draft event"),
        }
    }

    fn last_event(&self, keep: impl Fn(&DomainEvent) -> bool) -> RecordedDomainEvent {
        self.events_where(keep).pop().expect("an event")
    }

    /// The export event of `export` and what it recorded.
    fn export_event(&self, export: u64) -> (RecordedDomainEvent, HandoffExported) {
        self.events_where(|event| {
            matches!(
                event,
                DomainEvent::Delivery(DeliveryEvent::HandoffExported(_))
            )
        })
        .into_iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported))
                if exported.export == export =>
            {
                let exported = exported.clone();
                Some((recorded, exported))
            }
            _ => None,
        })
        .expect("the export")
    }

    /// Previews `items` as `who` and exports them (as a re-delivery of
    /// `redelivers`).
    async fn export_items(
        &self,
        who: u128,
        items: Vec<HandoffSelectionWire>,
        redelivers: Option<u64>,
    ) -> u64 {
        let (_, sha) = self.previewed(who, items.clone()).await;
        let mut request = self.export_request(items, &sha);
        request.redelivers = redelivers;
        self.export(who, request).await.expect("export").export
    }

    async fn deliver(
        &self,
        who: u128,
        export: u64,
    ) -> Result<HandoffDeliveryReceipt, WorkbenchError> {
        let request = self.confirm_request(export, TODAY);
        self.confirm(who, request).await
    }

    /// The bytes and digest the preview of `items` shows `viewer`.
    async fn previewed(&self, viewer: u128, items: Vec<HandoffSelectionWire>) -> (String, String) {
        let read = self.preview(viewer, items).await.expect("preview");
        assert!(read.exportable, "the previewed selection is exportable");
        (
            read.bundle_json.expect("bundle"),
            read.bundle_sha256.expect("digest"),
        )
    }
}

fn review_impact(kind: &str) -> String {
    REVIEW_IMPACT.replace("PRD", kind)
}

fn pending_reason(export: u64, topic_version: u64, previous: Option<u64>) -> String {
    match previous {
        Some(previous) => format!(
            "You exported Export {export}, a re-delivery of Export {previous}, at Topic v{topic_version}; its delivery is not recorded."
        ),
        None => format!(
            "You exported Export {export} at Topic v{topic_version}; its delivery is not recorded."
        ),
    }
}

fn changed_reason(export: u64, labels: &str) -> String {
    format!(
        "Export {export}, delivered on 2023-11-14, no longer matches the topic: {labels} changed since delivery."
    )
}

#[tokio::test]
async fn a_changed_source_makes_each_kinds_latest_draft_an_item_for_related_members_only() {
    let f = Fixture::new().await;
    let invariant = f.propose_invariant(INVARIANT).await;
    f.generate(OWNER, "prd").await;
    f.generate(OWNER, "ux").await;
    for viewer in MEMBERS {
        assert!(
            f.items(viewer).await.is_empty(),
            "current drafts make no item"
        );
    }

    f.revise_invariant(invariant, 1, "Keep a tested rollback path")
        .await;
    let revised = f.last_event(|event| matches!(event, DomainEvent::TopicInvariantRevised(_)));
    let (prd, ux) = (f.draft_event(0), f.draft_event(1));
    // S-10 and S-09 say the same of the same ledger.
    assert_parity(&f, A).await;
    let wire = f.artifacts(A).await;
    for label in ["PRD", "UX"] {
        let draft = wire
            .drafts
            .iter()
            .find(|draft| draft.kind == label)
            .unwrap();
        assert_eq!(draft.standing, DraftStandingWire::ReviewNeeded, "{label}");
    }
    assert_eq!(
        expected_parts(&wire, "PRD", 1).as_deref(),
        Some("Premises and evidence")
    );
    let row = wire
        .drafts
        .iter()
        .find(|draft| draft.kind == "PRD")
        .unwrap()
        .impacts[0]
        .change_topic_version
        .expect("an S-09 row");
    assert!(f
        .impact(A)
        .await
        .changes
        .iter()
        .any(|change| change.topic_version == row));

    let reads = Reads::new(&f.store);
    let list = f
        .list_scoped(A, Some(f.topic), &reads, f.store.clone())
        .await
        .unwrap();
    assert_eq!(reads.counts(), (1, 1), "one snapshot and one recheck");
    let items = mine(&list);
    assert_eq!(items.len(), 2);
    for (label, anchor, draft) in [
        ("PRD", "artifact-draft-1", &prd),
        ("UX", "artifact-draft-ux-1", &ux),
    ] {
        let expected = key(
            REVIEW,
            f.topic,
            draft.header.event_id,
            revised.header.event_id,
        );
        let item = items
            .iter()
            .find(|item| item.item_key == expected)
            .unwrap_or_else(|| panic!("{label}: {items:?}"));
        assert_item(
            item,
            &expected,
            revised.header.recorded_at,
            &[
                artifacts_link("Open the draft (S-10)", anchor),
                impact_link(row),
            ],
        );
        assert_eq!(
            item.reason,
            review_reason(label, 1, expected_parts(&wire, label, 1).as_deref())
        );
        assert_eq!(item.impact, review_impact(label));
        assert_eq!(item.action, REVIEW_ACTION);
    }
    // The same items for every related member, a whole-account read and none
    // for a member the topic does not relate.
    assert_eq!(f.items(B).await, items);
    let all = f
        .list_scoped(A, None, &Reads::new(&f.store), f.store.clone())
        .await
        .unwrap();
    assert_eq!(all.scope_topic_id, None);
    assert_eq!(mine(&all), items);
    for viewer in [OWNER, C] {
        assert!(f.items(viewer).await.is_empty(), "{viewer} is not related");
    }

    // A newer cause is a new item (unread again); a read mark settles only
    // the item it names.
    let first_keys: BTreeSet<_> = items.iter().map(|item| item.item_key.clone()).collect();
    f.mark(A, first_keys.iter().cloned().collect()).await;
    assert!(f.items(A).await.iter().all(|item| item.read));
    assert!(f.items(B).await.iter().all(|item| !item.read));
    f.revise_invariant(invariant, 2, "Keep a tested, documented rollback path")
        .await;
    let second = f.last_event(|event| matches!(event, DomainEvent::TopicInvariantRevised(_)));
    let after = f.items(A).await;
    let expected_keys: BTreeSet<_> = [&prd, &ux]
        .iter()
        .map(|draft| {
            key(
                REVIEW,
                f.topic,
                draft.header.event_id,
                second.header.event_id,
            )
        })
        .collect();
    assert_eq!(
        after
            .iter()
            .map(|item| item.item_key.clone())
            .collect::<BTreeSet<_>>(),
        expected_keys
    );
    assert!(expected_keys.is_disjoint(&first_keys));
    assert!(after.iter().all(|item| !item.read));
    assert!(after
        .iter()
        .all(|item| item.since_micros == second.header.recorded_at));

    // An update of a kind ends its item only; read marks, official marks and
    // a closed reconsideration end nothing.
    f.update(A, "PRD").await;
    assert_parity(&f, A).await;
    let rest = f.items(A).await;
    assert_eq!(rest.len(), 1);
    assert_eq!(
        rest[0].item_key,
        key(REVIEW, f.topic, ux.header.event_id, second.header.event_id)
    );
    f.update(A, "UX").await;
    assert_parity(&f, A).await;
    for viewer in MEMBERS {
        assert!(f.items(viewer).await.is_empty(), "{viewer}");
    }
    let wire = f.artifacts(A).await;
    assert!(wire
        .drafts
        .iter()
        .filter(|draft| !draft.superseded)
        .all(|draft| draft.standing == DraftStandingWire::Current));
}

#[tokio::test]
async fn a_standing_without_a_named_part_and_an_unavailable_source_follow_s10() {
    let f = Fixture::new().await;
    f.generate(OWNER, "prd").await;
    f.reofficialize().await;
    let wire = f.artifacts(A).await;
    assert_eq!(wire.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    let prd = f.draft_event(0);
    let parts = expected_parts(&wire, "PRD", 1);
    assert_eq!(parts, None, "a replaced official record names no part");
    assert_parity(&f, A).await;
    let items = f.items(A).await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].reason, review_reason("PRD", 1, parts.as_deref()));
    assert_eq!(
        items[0].links[0],
        artifacts_link("Open the draft (S-10)", "artifact-draft-1")
    );
    assert_eq!(items[0].links.len(), 1, "no impact row, no S-09 link");
    assert_eq!(
        items[0].item_key,
        key(REVIEW, f.topic, prd.header.event_id, prd.header.event_id)
    );
    assert_eq!(items[0].since_micros, prd.header.recorded_at);
    assert_eq!(f.items(B).await, items);

    // A source it was generated from is withdrawn: S-10 says it cannot be
    // shown and attention has no item (and says nothing of the source).
    let g = Fixture::new().await;
    g.generate(OWNER, "prd").await;
    g.withdraw_material(g.material).await;
    assert_eq!(
        g.artifacts(A).await.drafts[0].standing,
        DraftStandingWire::SourceUnavailable
    );
    for viewer in MEMBERS {
        assert!(g.items(viewer).await.is_empty(), "{viewer}");
    }
}

#[tokio::test]
async fn an_export_is_pending_for_its_exporter_alone_until_any_member_records_its_delivery() {
    let f = Fixture::new().await;
    f.seed().await;
    f.generate(OWNER, "prd").await;
    assert_eq!(f.export_items(A, everything_at(1), None).await, 1);
    let (event, exported) = f.export_event(1);
    let expected = key(
        PENDING,
        f.topic,
        event.header.event_id,
        event.header.event_id,
    );
    let reads = Reads::new(&f.store);
    let list = f
        .list_scoped(A, Some(f.topic), &reads, f.store.clone())
        .await
        .unwrap();
    assert_eq!(reads.counts(), (1, 1));
    assert_private(&list);
    let [item] = mine(&list).try_into().expect("one item");
    assert_item(
        &item,
        &expected,
        event.header.recorded_at,
        &[handoff_link("Record the delivery (S-10)", 1)],
    );
    assert_eq!(item.reason, pending_reason(1, exported.topic_version, None));
    assert_eq!(item.impact, PENDING_IMPACT);
    assert_eq!(item.action, PENDING_ACTION);
    for viewer in [OWNER, B, C] {
        assert!(f.items(viewer).await.is_empty(), "{viewer} did not export");
    }
    // Delivering is a record, not a clock: the same item a month later.
    f.clock.set_time(NOW_MS + 30 * DAY_MS);
    assert_eq!(f.items(A).await, vec![item.clone()]);
    f.clock.set_time(NOW_MS);

    f.deliver(C, 1).await.expect("delivered");
    for viewer in MEMBERS {
        assert!(f.items(viewer).await.is_empty(), "{viewer}");
    }
}

#[tokio::test]
async fn a_delivered_version_that_changed_is_an_item_for_related_members_the_exporter_and_the_confirmer(
) {
    let f = Fixture::new().await;
    f.seed().await;
    f.generate(OWNER, "prd").await;
    f.export_items(A, everything_at(1), None).await;
    let (event, _) = f.export_event(1);
    f.deliver(C, 1).await.expect("delivered");
    for viewer in MEMBERS {
        assert!(f.items(viewer).await.is_empty(), "nothing changed yet");
    }

    f.correct(OWNER, (1, 1, 1), "A billing entity for invoices")
        .await;
    let correction = f.last_event(|event| matches!(event, DomainEvent::Concept(_)));
    let rows = [(
        "Concept 1 (1 meanings)",
        "Concept 1 meaning 1 was corrected from v1 to v2.".to_string(),
    )];
    // The comparison is dated by the event of its latest change.
    let expected = key(
        CHANGED,
        f.topic,
        event.header.event_id,
        correction.header.event_id,
    );
    let reads = Reads::new(&f.store);
    let list = f
        .list_scoped(C, Some(f.topic), &reads, f.store.clone())
        .await
        .unwrap();
    assert_eq!(reads.counts(), (1, 1));
    let [item] = mine(&list).try_into().expect("one item");
    assert_item(
        &item,
        &expected,
        correction.header.recorded_at,
        &[handoff_link("Open the delivery record (S-10)", 1)],
    );
    assert_eq!(item.reason, changed_reason(1, "Concept 1 (1 meanings)"));
    assert_eq!(item.impact, CHANGED_IMPACT);
    assert_eq!(item.action, CHANGED_ACTION);
    // The records list says the same of the same ledger.
    let records = f
        .handoff()
        .candidates_reflected(id(A), f.topic)
        .await
        .unwrap()
        .0
        .records;
    let comparison = records[0].comparison.as_ref().expect("a comparison");
    assert_eq!(
        comparison
            .changes
            .iter()
            .map(|change| (change.item_title.as_str(), change.text.clone()))
            .collect::<Vec<_>>(),
        rows
    );
    // The exporter, the confirmer and every related member read the same
    // item; the owner (not related, not involved) reads none.
    assert_eq!(f.items(A).await, vec![item.clone()]);
    assert_eq!(f.items(B).await, vec![item.clone()]);
    assert!(f.items(OWNER).await.is_empty());

    // A newer change is a new item, unread again.
    f.mark(A, vec![expected.clone()]).await;
    assert!(f.items(A).await[0].read);
    f.correct(
        OWNER,
        (1, 1, 2),
        "A billing entity for invoices and credits",
    )
    .await;
    let again = f.last_event(|event| matches!(event, DomainEvent::Concept(_)));
    let later = f.items(A).await;
    assert_eq!(later.len(), 1);
    assert_eq!(
        later[0].item_key,
        key(
            CHANGED,
            f.topic,
            event.header.event_id,
            again.header.event_id
        )
    );
    assert_eq!(later[0].since_micros, again.header.recorded_at);
    assert!(!later[0].read);
}

#[tokio::test]
async fn a_re_delivery_replaces_the_item_of_the_export_it_re_delivers_and_a_confirmed_sibling_ends_the_other(
) {
    let f = Fixture::new().await;
    f.seed().await;
    f.generate(OWNER, "prd").await;
    f.export_items(A, everything_at(1), None).await;
    f.deliver(C, 1).await.expect("delivered");
    f.correct(OWNER, (1, 1, 1), "A billing entity for invoices")
        .await;
    assert_eq!(f.export_items(A, everything_at(2), Some(1)).await, 2);
    assert_eq!(f.export_items(A, everything_at(2), Some(1)).await, 3);
    let (second, second_exported) = f.export_event(2);
    let (third, third_exported) = f.export_event(3);
    let items = f.items(A).await;
    let by_key = |expected: String| items.iter().find(|item| item.item_key == expected);
    let pending_two = by_key(key(
        PENDING,
        f.topic,
        second.header.event_id,
        second.header.event_id,
    ))
    .expect("export 2 is pending");
    assert_eq!(
        pending_two.reason,
        pending_reason(2, second_exported.topic_version, Some(1))
    );
    let pending_three = by_key(key(
        PENDING,
        f.topic,
        third.header.event_id,
        third.header.event_id,
    ))
    .expect("export 3 is pending");
    assert_eq!(
        pending_three.reason,
        pending_reason(3, third_exported.topic_version, Some(1))
    );
    assert_eq!(
        items.len(),
        3,
        "the delivered export 1 keeps its changed item until a re-delivery is confirmed"
    );
    assert!(items
        .iter()
        .any(|item| item.reason == changed_reason(1, "Concept 1 (1 meanings)")));

    f.deliver(B, 2).await.expect("the re-delivery is delivered");
    assert!(
        f.deliver(C, 3).await.is_err(),
        "the sibling can no longer be confirmed"
    );
    for viewer in MEMBERS {
        assert!(
            f.items(viewer).await.is_empty(),
            "export 3 is no longer pending, export 1 is replaced and export 2 matches: {viewer}"
        );
    }

    // The head moved: a change after export 2 is export 2's item, for its
    // confirmer too.
    f.correct(OWNER, (2, 2, 1), "A person who pays monthly")
        .await;
    let customer = f.last_event(|event| matches!(event, DomainEvent::Concept(_)));
    for viewer in [A, B] {
        let items = f.items(viewer).await;
        assert_eq!(items.len(), 1, "{viewer}");
        assert_eq!(
            items[0].reason,
            "Export 2, delivered on 2023-11-14, no longer matches the topic: Concept 2 (1 meanings) changed since delivery."
        );
        assert_eq!(
            items[0].links,
            [handoff_link("Open the delivery record (S-10)", 2)]
        );
        assert_eq!(
            items[0].item_key,
            key(
                CHANGED,
                f.topic,
                second.header.event_id,
                customer.header.event_id
            )
        );
    }
    assert!(f.items(C).await.is_empty(), "C confirmed export 1 only");
}

#[tokio::test]
async fn a_removed_member_a_non_member_and_a_missing_topic_read_nothing_and_the_rest_are_unchanged()
{
    let f = Fixture::new().await;
    f.seed().await;
    f.generate(OWNER, "prd").await;
    f.export_items(A, everything_at(1), None).await;
    f.deliver(C, 1).await.expect("delivered");
    f.correct(OWNER, (1, 1, 1), "A billing entity for invoices")
        .await;
    let related = f.items(B).await;
    assert_eq!(related.len(), 1);
    assert_eq!(
        f.items(C).await,
        related,
        "the confirmer reads the same item"
    );

    f.member(C, MembershipAction::Remove).await;
    assert_eq!(f.try_list(C).await, Err(AttentionError::NotFound));
    assert_eq!(
        f.list_scoped(
            OUTSIDER,
            Some(f.topic),
            &Reads::new(&f.store),
            f.store.clone()
        )
        .await,
        Err(AttentionError::NotFound)
    );
    assert_eq!(
        f.list_scoped(OWNER, Some(id(999)), &Reads::new(&f.store), f.store.clone())
            .await,
        Err(AttentionError::NotFound)
    );
    assert_eq!(f.items(B).await, related);
    // A removed exporter reads nothing and the item of the others stays.
    f.member(A, MembershipAction::Remove).await;
    assert_eq!(f.try_list(A).await, Err(AttentionError::NotFound));
    assert_eq!(f.items(B).await, related);
    // An all-topics read lists the topic for B and not for the removed.
    let all = f
        .list_scoped(B, None, &Reads::new(&f.store), f.store.clone())
        .await
        .unwrap();
    assert_eq!(mine(&all), related);
}

#[tokio::test]
async fn settings_and_the_clock_only_word_the_item_and_never_change_which_items_exist() {
    let f = Fixture::new().await;
    let invariant = f.propose_invariant(INVARIANT).await;
    f.generate(OWNER, "prd").await;
    f.revise_invariant(invariant, 1, "Keep a tested rollback path")
        .await;
    let today = f.items(A).await;
    assert_eq!(today.len(), 1);
    assert!(today[0].announce);

    set_notification_settings(
        f.personal(),
        &human(A),
        Delivery::Immediate,
        Delivery::DailySummary,
        f.command(),
    )
    .await
    .unwrap();
    let batched = f.list(A).await;
    assert!(mine(&batched).iter().all(|item| !item.announce));
    assert!(batched.summaries.is_empty(), "the same day has no summary");
    assert!(f.items(B).await[0].announce, "other members keep theirs");

    f.clock.set_time(NOW_MS + DAY_MS);
    let tomorrow = f.list(A).await;
    let count = u32::try_from(
        tomorrow
            .items
            .iter()
            .filter(|item| item.category == Category::ChangesAffectingMe)
            .count(),
    )
    .unwrap();
    assert!(count >= 1);
    let [summary] = tomorrow
        .summaries
        .iter()
        .filter(|summary| summary.category == Category::ChangesAffectingMe)
        .collect::<Vec<_>>()
        .try_into()
        .expect("one summary line");
    assert_eq!((summary.day.as_str(), summary.count), ("2023-11-14", count));
    assert_eq!(
        mine(&tomorrow)
            .iter()
            .map(|item| (&item.item_key, &item.reason))
            .collect::<Vec<_>>(),
        mine(&batched)
            .iter()
            .map(|item| (&item.item_key, &item.reason))
            .collect::<Vec<_>>()
    );
    f.clock.set_time(NOW_MS + 400 * DAY_MS);
    let future = f.list(A).await;
    assert_eq!(mine(&future), mine(&batched));
}

#[tokio::test]
async fn a_failed_judgement_fails_the_read_and_never_reads_as_no_item() {
    let f = Fixture::new().await;
    f.generate(OWNER, "prd").await;
    f.export_items(A, without_concepts(), None).await;
    f.deliver(C, 1).await.expect("delivered");
    let body = f.draft_body(0);
    let failing = || -> Arc<dyn ContentStorePort> {
        Arc::new(Failing {
            store: f.store.clone(),
            failing: body.clone(),
        })
    };
    // A related member's standing and a confirmer's comparison both read the
    // stored draft; neither failure is an empty list.
    for viewer in [A, B, C] {
        assert_eq!(
            f.list_scoped(viewer, Some(f.topic), &Reads::new(&f.store), failing())
                .await,
            Err(AttentionError::Storage),
            "{viewer}"
        );
    }
    // The owner has nothing to be told and reads no draft.
    assert!(mine(
        &f.list_scoped(OWNER, Some(f.topic), &Reads::new(&f.store), failing())
            .await
            .unwrap()
    )
    .is_empty());
}

#[tokio::test]
async fn a_topic_without_drafts_or_exports_costs_one_snapshot_and_one_recheck() {
    let f = Fixture::new().await;
    for viewer in MEMBERS {
        let reads = Reads::new(&f.store);
        let list = f
            .list_scoped(viewer, Some(f.topic), &reads, f.store.clone())
            .await
            .unwrap();
        assert_eq!(reads.counts(), (1, 1));
        assert!(mine(&list).is_empty());
    }
}

#[tokio::test]
async fn a_concept_correction_that_reaches_a_draft_is_the_draft_item_with_an_undetermined_part() {
    let f = Fixture::new().await;
    f.seed().await;
    f.generate(OWNER, "prd").await;
    f.link_meaning(OWNER, ideapot_wire::LinkTargetKindWire::Official, None)
        .await;
    assert!(f.items(A).await.is_empty(), "a link is no cause");
    f.correct(OWNER, (1, 1, 1), "A billing entity for invoices")
        .await;
    let correction = f.last_event(|event| matches!(event, DomainEvent::Concept(_)));
    let prd = f.draft_event(0);
    // S-10 shows the draft's standing as current and still lists what the
    // correction reaches; attention follows what S-10 asks of the draft.
    assert_parity(&f, A).await;
    let wire = f.artifacts(B).await;
    assert_eq!(wire.drafts[0].standing, DraftStandingWire::Current);
    assert!(wire.drafts[0].pending.is_some());
    assert_eq!(
        expected_parts(&wire, "PRD", 1).as_deref(),
        Some("an undetermined part")
    );
    for viewer in [A, B] {
        let items = f.items(viewer).await;
        let [item] = items.as_slice() else {
            panic!("{viewer}: {items:?}")
        };
        assert_eq!(
            item.reason,
            "PRD draft v1 needs review. Recorded changes since it was generated reach: an undetermined part."
        );
        assert_eq!(
            item.item_key,
            key(
                REVIEW,
                f.topic,
                prd.header.event_id,
                correction.header.event_id
            )
        );
        assert_eq!(item.since_micros, correction.header.recorded_at);
        assert_eq!(
            item.links[0],
            artifacts_link("Open the draft (S-10)", "artifact-draft-1")
        );
    }
    for viewer in [OWNER, C] {
        assert!(f.items(viewer).await.is_empty(), "{viewer}");
    }
}

/// The summary line of the previous UTC day for "Changes that affect you".
fn daily_line(list: &AttentionListWire) -> Option<(String, u32)> {
    list.summaries
        .iter()
        .find(|summary| summary.category == Category::ChangesAffectingMe)
        .map(|summary| (summary.day.clone(), summary.count))
}

async fn daily(f: &Fixture, who: u128) {
    set_notification_settings(
        f.personal(),
        &human(who),
        Delivery::Immediate,
        Delivery::DailySummary,
        f.command(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_withdrawal_dates_the_delivered_item_and_a_later_change_is_a_new_item() {
    let f = Fixture::new().await;
    let invariant = f.propose_invariant(INVARIANT).await;
    f.generate(OWNER, "prd").await;
    f.export_items(A, without_concepts(), None).await;
    let (export, _) = f.export_event(1);
    f.deliver(C, 1).await.expect("delivered");
    daily(&f, A).await;
    // The source is withdrawn a day after the delivery.
    f.clock.set_time(NOW_MS + DAY_MS);
    f.withdraw_material(f.material).await;
    // The withdrawal also opens a reconsideration of the official record the
    // export carried, in the same batch: the latest event of the change.
    let withdrawal = f.last_event(|event| {
        matches!(
            event,
            DomainEvent::MaterialWithdrawn(_) | DomainEvent::Reconsideration(_)
        )
    });
    assert!(withdrawal.header.recorded_at > export.header.recorded_at);
    // S-10 says which items changed (with no title); attention says the same
    // labels, dated by the withdrawal and keyed by its event.
    let records = f
        .handoff()
        .candidates_reflected(id(A), f.topic)
        .await
        .unwrap()
        .0
        .records;
    let mut labels: Vec<&str> = Vec::new();
    for change in &records[0].comparison.as_ref().unwrap().changes {
        if !labels.contains(&change.item_title.as_str()) {
            labels.push(&change.item_title);
        }
    }
    let first = f.items(A).await;
    let [item] = first.as_slice() else {
        panic!("one item: {first:?}")
    };
    assert_eq!(item.reason, changed_reason(1, &labels.join(", ")));
    assert_eq!(
        item.item_key,
        key(
            CHANGED,
            f.topic,
            export.header.event_id,
            withdrawal.header.event_id
        )
    );
    assert_eq!(item.since_micros, withdrawal.header.recorded_at);
    assert!(!item.announce);
    // B reads the same item, announced (only A chose Once a day).
    let mut other = f.items(B).await;
    assert!(other[0].announce);
    other[0].announce = false;
    assert_eq!(other, first);
    assert!(
        f.items(OWNER).await.is_empty(),
        "the draft's source is unavailable and the owner is not involved"
    );
    // Once a day: the item belongs to the day of the withdrawal, not of the
    // delivery.
    f.clock.set_time(NOW_MS + 2 * DAY_MS);
    let tomorrow = f.list(A).await;
    let day_two = (NOW_MS + DAY_MS) * 1_000;
    let counted = u32::try_from(
        tomorrow
            .items
            .iter()
            .filter(|entry| {
                entry.category == Category::ChangesAffectingMe
                    && (day_two..day_two + DAY_MS * 1_000).contains(&entry.since_micros)
            })
            .count(),
    )
    .unwrap();
    assert!(counted >= 1);
    assert_eq!(
        daily_line(&tomorrow),
        Some(("2023-11-15".to_string(), counted))
    );

    // A later change is a new item, unread again.
    f.clock.set_time(NOW_MS + DAY_MS + 1_000);
    f.mark(A, vec![item.item_key.clone()]).await;
    assert!(f.items(A).await[0].read);
    f.revise_invariant(invariant, 1, "Keep a tested rollback path")
        .await;
    let latest = f.last_event(|event| {
        matches!(
            event,
            DomainEvent::TopicInvariantRevised(_) | DomainEvent::Reconsideration(_)
        )
    });
    let after = f.items(A).await;
    let [next] = after.as_slice() else {
        panic!("one item: {after:?}")
    };
    assert_eq!(
        next.item_key,
        key(
            CHANGED,
            f.topic,
            export.header.event_id,
            latest.header.event_id
        )
    );
    assert_ne!(next.item_key, item.item_key);
    assert_eq!(next.since_micros, latest.header.recorded_at);
    assert!(!next.read);
}

#[tokio::test]
async fn a_reopened_reconsideration_is_a_new_item_even_when_it_reads_the_same() {
    let f = Fixture::new().await;
    let invariant = f.propose_invariant(INVARIANT).await;
    f.generate(OWNER, "prd").await;
    f.export_items(A, without_concepts(), None).await;
    f.deliver(C, 1).await.expect("delivered");
    f.revise_invariant(invariant, 1, "Keep a tested rollback path")
        .await;
    let first = only_one(f.items(A).await);
    f.mark(A, vec![first.item_key.clone()]).await;
    // The reconsideration closes without a change; the recorded change to
    // the draft stays, and the item is dated by the change that is left.
    f.close_reconsideration(A, 1).await;
    f.close_reconsideration(B, 1).await;
    let closed = only_one(f.items(A).await);
    assert_ne!(closed.item_key, first.item_key);
    // The invariant is revised again: reconsideration 2 opens. The sentence
    // is the first one's, the item is new and unread.
    f.revise_invariant(invariant, 2, "Keep a documented rollback path")
        .await;
    let reopened = only_one(f.items(A).await);
    assert_eq!(reopened.reason, first.reason);
    assert_ne!(reopened.item_key, first.item_key);
    assert_ne!(reopened.item_key, closed.item_key);
    assert!(!reopened.read);
    assert!(reopened.since_micros >= first.since_micros);
}

fn only_one(items: Vec<AttentionItemWire>) -> AttentionItemWire {
    let delivered: Vec<_> = items
        .into_iter()
        .filter(|item| item.links.iter().any(|link| link.screen == Screen::Handoff))
        .collect();
    assert_eq!(delivered.len(), 1, "{delivered:?}");
    delivered.into_iter().next().unwrap()
}

#[tokio::test]
async fn an_official_mark_and_a_closed_reconsideration_do_not_end_a_draft_item() {
    let f = Fixture::new().await;
    let invariant = f.propose_invariant(INVARIANT).await;
    f.generate(OWNER, "prd").await;
    // The draft is marked while it is current.
    f.mark_official(A, "PRD").await;
    f.revise_invariant(invariant, 1, "Keep a tested rollback path")
        .await;
    let wire = f.artifacts(A).await;
    assert_eq!(wire.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    let before = f.items(A).await;
    assert_eq!(before.len(), 1, "{before:?}");
    // Closing the reconsideration the revision opened is not a review of the
    // draft: the same item stays.
    f.close_reconsideration(A, 1).await;
    f.close_reconsideration(B, 1).await;
    assert_eq!(f.items(A).await, before);
    assert_eq!(
        f.artifacts(A).await.drafts[0].standing,
        DraftStandingWire::ReviewNeeded
    );
}

#[tokio::test]
async fn an_unconfirmed_export_follows_the_once_a_day_setting_and_is_counted_the_next_day() {
    let f = Fixture::new().await;
    f.generate(OWNER, "prd").await;
    daily(&f, A).await;
    f.export_items(A, without_concepts(), None).await;
    let (event, _) = f.export_event(1);
    let today = f.list(A).await;
    let [item] = mine(&today).try_into().expect("one item");
    assert_eq!(
        item.item_key,
        key(
            PENDING,
            f.topic,
            event.header.event_id,
            event.header.event_id
        )
    );
    assert!(!item.announce);
    assert_eq!(daily_line(&today), None, "the same day has no summary");
    f.clock.set_time(NOW_MS + DAY_MS);
    let tomorrow = f.list(A).await;
    assert_eq!(mine(&tomorrow).len(), 1);
    let counted = u32::try_from(
        tomorrow
            .items
            .iter()
            .filter(|entry| entry.category == Category::ChangesAffectingMe)
            .count(),
    )
    .unwrap();
    assert_eq!(daily_line(&tomorrow), Some(("2023-11-14".into(), counted)));
    assert!(f.items(B).await.is_empty(), "only the exporter");
}

#[tokio::test]
async fn only_the_exports_the_records_list_shows_make_items() {
    let f = Fixture::new().await;
    f.generate(OWNER, "prd").await;
    for _ in 0..21 {
        f.export_items(A, without_concepts(), None).await;
    }
    let records = f
        .handoff()
        .candidates_reflected(id(A), f.topic)
        .await
        .unwrap()
        .0;
    assert_eq!(records.records_total, 21);
    assert_eq!(records.records.len(), 20);
    assert_eq!(records.records.last().map(|record| record.export), Some(2));
    let items = f.items(A).await;
    let anchors: BTreeSet<String> = items
        .iter()
        .flat_map(|item| item.links.iter().map(|link| link.anchor.clone()))
        .collect();
    let shown: BTreeSet<String> = (2..=21).map(|n| format!("handoff-record-{n}")).collect();
    assert_eq!(items.len(), 20);
    assert_eq!(anchors, shown, "Export 1 has no record on S-10");
}

#[tokio::test]
async fn one_read_derives_the_shared_impacts_once_for_the_draft_and_the_delivered_items() {
    use ideapot_application::testkit::inspection::common_impact_passes;
    let f = Fixture::new().await;
    let invariant = f.propose_invariant(INVARIANT).await;
    f.generate(OWNER, "prd").await;
    f.export_items(A, without_concepts(), None).await;
    f.deliver(C, 1).await.expect("delivered");
    f.revise_invariant(invariant, 1, "Keep a tested rollback path")
        .await;
    let before = common_impact_passes();
    let list = f.list(A).await;
    // A related exporter reads both kinds, from one derivation.
    assert_eq!(mine(&list).len(), 2, "{:?}", mine(&list));
    assert_eq!(common_impact_passes() - before, 1);
    // A confirmer who is not related reads the delivered item only: also one.
    let before = common_impact_passes();
    assert_eq!(f.items(C).await.len(), 1);
    assert_eq!(common_impact_passes() - before, 1);
    // A member with nothing to be told derives nothing.
    let before = common_impact_passes();
    assert!(f.items(OWNER).await.is_empty());
    assert_eq!(common_impact_passes() - before, 0);
}
